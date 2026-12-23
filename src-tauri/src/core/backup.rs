//! Backup and restore of everything Scout keeps: the database and, when asked, the documents
//! folder, in one zip file. API keys and other secrets live in the OS keychain and are never
//! part of it.
//!
//! A restore is unpacked beside the live data (`restore-pending`) and swapped in at the next
//! start, before the database is opened. What was there before is moved to a folder beside it.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, bail, Context, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::app::{now, Core};
use super::db::{config, schema_version};
use super::paths::Paths;
use crate::models::BackupInfo;

const FORMAT: &str = "scout-backup";
const VERSION: u32 = 1;
const MANIFEST: &str = "backup.json";
const DB_NAME: &str = "scout.db";
const DOCS_DIR: &str = "documents";
const PENDING_DIR: &str = "restore-pending";
/// Written last into the pending folder: a restore that never finished unpacking is not applied.
const READY: &str = "READY";
/// How many starts try to swap a restore in before it is given up.
const MAX_ATTEMPTS: u32 = 3;
/// A pending folder without `READY` this old was abandoned; a younger one may still be unpacking.
const ABANDONED_AFTER: std::time::Duration = std::time::Duration::from_secs(15 * 60);
/// How long a move waits for a Scout that is still closing to let go of its files.
const MOVE_PATIENCE: std::time::Duration = std::time::Duration::from_secs(8);
/// Set in a restored database until the first start with it has tidied up.
const META_RESTORED: &str = "restored_from_backup";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Manifest {
    format: String,
    version: u32,
    app_version: String,
    /// `PRAGMA user_version` of the database inside.
    schema_version: i64,
    /// Unix seconds.
    created_at: i64,
    /// Where the documents were when the backup was made: the paths in the database start with it.
    documents_root: String,
    with_documents: bool,
    topics: u32,
    items: u32,
    documents: u32,
}

impl Manifest {
    fn info(&self, path: &Path) -> BackupInfo {
        BackupInfo {
            path: path.display().to_string(),
            created_at: self.created_at,
            app_version: self.app_version.clone(),
            topics: self.topics,
            items: self.items,
            documents: self.documents,
            with_documents: self.with_documents,
            bytes: fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        }
    }
}

fn count(c: &Connection, sql: &str) -> u32 {
    c.query_row(sql, [], |r| r.get(0)).unwrap_or(0)
}

/// Every file under `dir`, with its path relative to it.
fn files_under(dir: &Path) -> Vec<(PathBuf, PathBuf)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, PathBuf)>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            // Links are not followed: a backup holds what is in the folder.
            match entry.file_type() {
                Ok(t) if t.is_dir() => walk(root, &path, out),
                Ok(t) if t.is_file() => {
                    if let Ok(rel) = path.strip_prefix(root) {
                        out.push((path.clone(), rel.to_path_buf()));
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = vec![];
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// Writes a backup to `dest` (a `.zip` is added when it has no extension).
pub async fn create(core: &Arc<Core>, dest: PathBuf, with_documents: bool) -> Result<BackupInfo> {
    let mut dest = dest;
    if dest.extension().is_none() {
        dest.set_extension("zip");
    }
    // A consistent copy of the database, taken while Scout keeps running.
    let snapshot = core.paths.data.join("backup-snapshot.db");
    let _ = fs::remove_file(&snapshot);
    let target = snapshot.to_string_lossy().to_string();
    core.db
        .call(move |c| {
            c.execute("VACUUM INTO ?1", [target])?;
            Ok(())
        })
        .await
        .context("cannot copy the database")?;
    let docs_root = core.documents_dir();
    let written = tokio::task::spawn_blocking({
        let (snapshot, dest) = (snapshot.clone(), dest.clone());
        move || write_backup(&snapshot, &docs_root, &dest, with_documents)
    })
    .await
    .context("backup task failed");
    let _ = fs::remove_file(&snapshot);
    let manifest = match written.and_then(|r| r) {
        Ok(m) => m,
        Err(e) => {
            let _ = fs::remove_file(&dest);
            return Err(e);
        }
    };
    let info = manifest.info(&dest);
    core.info(
        None,
        format!("Backup written to {} ({} items, {} documents).", dest.display(), info.items, info.documents),
    );
    Ok(info)
}

fn write_backup(snapshot: &Path, docs_root: &Path, dest: &Path, with_documents: bool) -> Result<Manifest> {
    let mut manifest = Manifest {
        format: FORMAT.into(),
        version: VERSION,
        app_version: env!("CARGO_PKG_VERSION").into(),
        created_at: now(),
        documents_root: docs_root.to_string_lossy().to_string(),
        with_documents,
        ..Default::default()
    };
    {
        // Secrets kept in the database (when there was no keychain) stay on this computer.
        let c = Connection::open(snapshot)?;
        c.execute("DELETE FROM secrets", [])?;
        manifest.schema_version = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        manifest.topics =
            count(&c, "SELECT COUNT(*) FROM topics WHERE COALESCE(json_extract(json, '$.kind'), 'topic') = 'topic'");
        manifest.items = count(&c, "SELECT COUNT(*) FROM items WHERE duplicate_of IS NULL");
        // One file, without the write-ahead log beside it.
        let _: String = c.query_row("PRAGMA journal_mode = DELETE", [], |r| r.get(0))?;
        c.execute_batch("VACUUM")?;
    }
    let docs = if with_documents { files_under(docs_root) } else { vec![] };
    manifest.documents = docs.len() as u32;

    let file = File::create(dest).with_context(|| format!("cannot write {}", dest.display()))?;
    let mut zip = ZipWriter::new(io::BufWriter::new(file));
    let packed = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).large_file(true);
    // PDFs are compressed already.
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored).large_file(true);
    zip.start_file(MANIFEST, packed)?;
    zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes())?;
    zip.start_file(DB_NAME, packed)?;
    io::copy(&mut File::open(snapshot)?, &mut zip)?;
    for (path, rel) in docs {
        let name: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
        let Ok(mut src) = File::open(&path) else { continue };
        zip.start_file(format!("{DOCS_DIR}/{}", name.join("/")), stored)?;
        io::copy(&mut src, &mut zip)?;
    }
    zip.finish()?.flush()?;
    Ok(manifest)
}

fn read_manifest<R: Read + io::Seek>(zip: &mut ZipArchive<R>) -> Result<Manifest> {
    let mut text = String::new();
    zip.by_name(MANIFEST)
        .map_err(|_| anyhow!("This file is not a Scout backup."))?
        .take(1024 * 1024)
        .read_to_string(&mut text)?;
    let m: Manifest = serde_json::from_str(&text).map_err(|_| anyhow!("This file is not a Scout backup."))?;
    if m.format != FORMAT {
        bail!("This file is not a Scout backup.");
    }
    if m.version > VERSION || m.schema_version > schema_version() {
        bail!(
            "This backup was made by a newer Scout ({}). Update Scout first, then restore it.",
            if m.app_version.is_empty() { "unknown version" } else { &m.app_version }
        );
    }
    Ok(m)
}

fn open_zip(path: &Path) -> Result<ZipArchive<io::BufReader<File>>> {
    let file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    ZipArchive::new(io::BufReader::new(file)).map_err(|_| anyhow!("This file is not a Scout backup."))
}

/// What a backup file holds, without changing anything.
pub fn inspect(path: &Path) -> Result<BackupInfo> {
    Ok(read_manifest(&mut open_zip(path)?)?.info(path))
}

/// `path` moved from under `old_root` to under `new_root`, when it was under it. Separators and,
/// as on Windows, letter case are not what tells two folders apart here.
fn rebase(path: &str, old_root: &str, new_root: &Path) -> Option<PathBuf> {
    let slashes = |s: &str| s.replace('\\', "/");
    let (path, root) = (slashes(path), slashes(old_root).trim_end_matches('/').to_string());
    let head = path.get(..root.len()).filter(|h| !root.is_empty() && h.eq_ignore_ascii_case(&root))?;
    let rest = path[head.len()..].strip_prefix('/').filter(|r| !r.is_empty())?;
    Some(
        rest.split('/')
            .filter(|p| !p.is_empty() && *p != "." && *p != "..")
            .fold(new_root.to_path_buf(), |dir, p| dir.join(p)),
    )
}

/// Unpacks a backup beside the live data and readies it for this computer. The swap happens
/// at the next start (see [`apply_pending`]); until then nothing Scout uses has changed.
pub async fn prepare_restore(core: &Arc<Core>, path: PathBuf) -> Result<BackupInfo> {
    let paths = core.paths.clone();
    let info = tokio::task::spawn_blocking(move || {
        let pending = paths.data.join(PENDING_DIR);
        let res = unpack(&paths, &path, &pending);
        if res.is_err() {
            let _ = fs::remove_dir_all(&pending);
        }
        res
    })
    .await
    .context("restore task failed")??;
    core.info(None, format!("Backup from {} unpacked: it replaces the current data when Scout restarts.", info.path));
    Ok(info)
}

fn unpack(paths: &Paths, path: &Path, pending: &Path) -> Result<BackupInfo> {
    let mut zip = open_zip(path)?;
    let manifest = read_manifest(&mut zip)?;
    let _ = fs::remove_dir_all(pending);
    fs::create_dir_all(pending).with_context(|| format!("cannot create {}", pending.display()))?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        // Only names that stay inside the folder, and only what a backup holds.
        let Some(rel) = entry.enclosed_name().filter(|_| entry.is_file()) else { continue };
        let wanted = rel == Path::new(DB_NAME) || (manifest.with_documents && rel.starts_with(DOCS_DIR));
        if !wanted {
            continue;
        }
        let out = pending.join(&rel);
        if let Some(dir) = out.parent() {
            fs::create_dir_all(dir)?;
        }
        io::copy(&mut entry, &mut File::create(&out).with_context(|| format!("cannot write {}", out.display()))?)?;
    }
    let db = pending.join(DB_NAME);
    if !db.is_file() {
        bail!("This backup has no database in it.");
    }
    {
        let c = Connection::open(&db)?;
        let ok: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        let version: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if ok != "ok" || version < 1 || version > schema_version() {
            bail!("The database in this backup is damaged or from another version of Scout.");
        }
        if manifest.with_documents {
            // The documents come back into Scout's own folder, wherever they were before.
            let new_root = paths.data.join(DOCS_DIR);
            let moved: Vec<(i64, String)> = {
                let mut st = c.prepare("SELECT id, doc_path FROM items WHERE doc_path IS NOT NULL")?;
                let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
                rows.filter_map(|r| r.ok())
                    .filter_map(|(id, p)| Some((id, rebase(&p, &manifest.documents_root, &new_root)?)))
                    .map(|(id, p)| (id, p.to_string_lossy().to_string()))
                    .collect()
            };
            for (id, doc) in moved {
                c.execute("UPDATE items SET doc_path = ?2 WHERE id = ?1", rusqlite::params![id, doc])?;
            }
            let mut settings = config::load_settings(&c)?;
            settings.download_dir = String::new();
            config::save_settings(&c, &settings)?;
        }
        c.execute("DELETE FROM secrets", [])?;
        config::set_meta(&c, META_RESTORED, "1")?;
        let _: String = c.query_row("PRAGMA journal_mode = DELETE", [], |r| r.get(0))?;
    }
    fs::write(pending.join(READY), b"")?;
    Ok(manifest.info(path))
}

/// Swaps in a restore that is waiting. Called before the database is opened. Returns what to
/// tell the reader, if there was one: where the earlier data went (Ok), or why nothing changed.
pub fn apply_pending(paths: &Paths) -> Option<Result<String, String>> {
    let pending = paths.data.join(PENDING_DIR);
    let ready = pending.join(READY);
    if !ready.is_file() {
        // Still being unpacked by a running Scout, unless it has sat there for a while.
        let age = fs::metadata(&pending).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if age.is_some_and(|a| a > ABANDONED_AFTER) {
            let _ = fs::remove_dir_all(&pending);
        }
        return None;
    }
    // Nothing to put in place (the swap was done and only the clean-up was left): never move
    // the live data aside for nothing.
    if !pending.join(DB_NAME).is_file() {
        let _ = fs::remove_dir_all(&pending);
        return None;
    }
    match swap_in(paths, &pending) {
        Ok(kept) => {
            // First of all, so the swap can never run a second time.
            let _ = fs::remove_file(&ready);
            let _ = fs::remove_dir_all(&pending);
            Some(Ok(format!(
                "Backup restored. What Scout held before is in {}: delete that folder once you no longer need it.",
                kept.display()
            )))
        }
        Err(e) => {
            // Another Scout may have held the files: the next start tries again, a few times.
            let tries = pending.join("ATTEMPTS");
            let n = fs::read_to_string(&tries).ok().and_then(|s| s.trim().parse::<u32>().ok()).unwrap_or(0) + 1;
            let again = n < MAX_ATTEMPTS && fs::write(&tries, n.to_string()).is_ok();
            if !again {
                let _ = fs::remove_dir_all(&pending);
            }
            let then =
                if again { "Scout tries again the next time it starts" } else { "Restore it again from Settings" };
            Some(Err(format!("The backup could not be restored, nothing was changed: {e:#}. {then}.")))
        }
    }
}

/// Renames, waiting a little while a process that is closing still holds the file.
fn patient_rename(from: &Path, to: &Path) -> io::Result<()> {
    let started = std::time::Instant::now();
    loop {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if started.elapsed() < MOVE_PATIENCE && e.kind() != io::ErrorKind::NotFound => {
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            Err(e) => return Err(e),
        }
    }
}

fn swap_in(paths: &Paths, pending: &Path) -> Result<PathBuf> {
    let kept = paths.data.join(format!("before-restore-{}", chrono::Local::now().format("%Y%m%d-%H%M%S")));
    fs::create_dir_all(&kept).with_context(|| format!("cannot create {}", kept.display()))?;
    let (db, docs) = (paths.db_file(), paths.data.join(DOCS_DIR));
    let (new_db, new_docs) = (pending.join(DB_NAME), pending.join(DOCS_DIR));
    let side = |file: &Path, ext: &str| PathBuf::from(format!("{}{ext}", file.display()));

    // Out with the old (kept beside), in with the new; any failure puts the old back.
    let mut moved: Vec<(PathBuf, PathBuf)> = vec![];
    let step = |from: PathBuf, to: PathBuf, moved: &mut Vec<(PathBuf, PathBuf)>| -> Result<()> {
        if !from.exists() {
            return Ok(());
        }
        patient_rename(&from, &to)
            .with_context(|| format!("cannot move {} (is another Scout running?)", from.display()))?;
        moved.push((from, to));
        Ok(())
    };
    let swap = (|| {
        step(db.clone(), kept.join(DB_NAME), &mut moved)?;
        for ext in ["-wal", "-shm"] {
            step(side(&db, ext), side(&kept.join(DB_NAME), ext), &mut moved)?;
        }
        if new_docs.is_dir() {
            step(docs.clone(), kept.join(DOCS_DIR), &mut moved)?;
        }
        step(new_db.clone(), db.clone(), &mut moved)?;
        step(new_docs.clone(), docs.clone(), &mut moved)
    })();
    if let Err(e) = swap {
        for (from, to) in moved.into_iter().rev() {
            let _ = fs::rename(to, from);
        }
        let _ = fs::remove_dir(&kept);
        return Err(e);
    }
    Ok(kept)
}

/// First start with a restored database: keys the keychain of this computer does not hold are
/// no longer shown as stored.
pub fn after_restore(core: &Core) {
    let restored = core.db.with(|c| config::get_meta(c, META_RESTORED)).ok().flatten().as_deref() == Some("1");
    if !restored {
        return;
    }
    let mut missing = 0;
    for key in core.secrets.keys_with_prefix("").unwrap_or_default() {
        if matches!(core.secrets.get(&key), Ok(None)) && core.secrets.delete(&key).is_ok() {
            missing += 1;
        }
    }
    let _ = core.db.with(|c| config::set_meta(c, META_RESTORED, "0"));
    if missing > 0 {
        core.warn(
            None,
            format!(
                "{missing} API key(s) or channel secret(s) are not on this computer: enter them again in Settings."
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_document_paths_to_the_new_folder() {
        let new_root = Path::new("/data/Scout/documents");
        let at = |p: &str, root: &str| rebase(p, root, new_root);
        let want = |rel: &[&str]| Some(rel.iter().fold(new_root.to_path_buf(), |d, p| d.join(p)));
        assert_eq!(
            at(r"C:\Users\A\Scout\documents\Topic\x.pdf", r"C:\Users\A\Scout\documents"),
            want(&["Topic", "x.pdf"])
        );
        assert_eq!(
            at(r"c:\users\a\scout\DOCUMENTS\Topic\x.pdf", r"C:\Users\A\Scout\documents\"),
            want(&["Topic", "x.pdf"])
        );
        assert_eq!(at("/home/a/docs/T/x.pdf", "/home/a/docs"), want(&["T", "x.pdf"]));
        assert_eq!(at("/home/a/docs-old/T/x.pdf", "/home/a/docs"), None, "another folder that starts the same");
        assert_eq!(at("/elsewhere/x.pdf", "/home/a/docs"), None);
        assert_eq!(at("/home/a/docs", "/home/a/docs"), None);
        assert_eq!(at("/home/a/docs/../../etc/x", "/home/a/docs"), want(&["etc", "x"]), "never out of the folder");
        assert_eq!(at("/x.pdf", ""), None);
    }
}
