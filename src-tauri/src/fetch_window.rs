//! Getting a PDF through a window of the system's web view, for sites that give it to nothing
//! but a browser (a check that only a browser passes, as on IACR ePrint, or a plain refusal).
//!
//! The window is a browser in every way that matters: it loads the site, the site's check runs
//! in it, and if the site wants something of the reader (a box to tick, a sign-in) the reader
//! sees it and does it there. A small script waits in the page until the PDF can be fetched
//! from it, and hands it over as a download, which Scout keeps as the item's document. Nothing
//! is forged or skipped: when the site does not give the file to this browser either, nothing
//! arrives and the reader is told so.
//!
//! The page in that window is the site's, not Scout's: it cannot call any of Scout's commands
//! (only the main window may, see `capabilities/`), and the one file taken from it is checked
//! to be a PDF before it is kept.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use tauri::webview::{DownloadEvent, PageLoadEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tokio::sync::mpsc::UnboundedSender;
use url::Url;

use crate::core::{docs, Core};
use crate::models::ItemId;
use crate::sources;

const LABEL: &str = "document-fetch";
/// How long the window waits for the file: long enough to pass a check or to sign in.
const WAIT: Duration = Duration::from_secs(180);
/// A page that has shown no sign of the script for this long after loading is one it does not
/// work in (the web view's own view of a PDF): the window goes back to a page of the site.
const SILENCE: Duration = Duration::from_secs(8);
const MAX_RETURNS: u32 = 3;
/// The title the script gives a page it is at work in. A title of the page's own (the web view's
/// view of a PDF names itself after the document) is no sign of the script.
const AT_WORK: &str = "Getting the document";

/// Runs in every page the window loads. On the site of the PDF it asks for the file every few
/// seconds; once the answer is a PDF, it saves it, which is what Scout is waiting for. When
/// the site refuses the page's request, the window itself is sent to the PDF, once, so that a
/// check the site runs on visitors can run; after it, the request goes through. Each try
/// changes the page's title, which tells Scout that the script is at work in this page.
///
/// Web views differ in which way of saving they take, so the script has two: the file it has
/// fetched, and a plain link to the file. It tries one, then the other, and stops as soon as
/// Scout says that something is being saved (`__scoutSaving`). In a page that is the PDF itself
/// it asks for the link once and gives no sign of work: if nothing comes of it, Scout takes the
/// window back to the site's page, where the first way is open.
const SCRIPT: &str = r#"
(() => {
  const want = __PDF__;
  if (window.top !== window || location.origin !== new URL(want).origin) return;
  const sent = "scout-sent-to-the-file";
  let tries = 0;
  let asked = 0;
  let held = null;
  const isPdf = (bytes) => {
    const head = String.fromCharCode(...bytes);
    const at = head.indexOf("%PDF");
    return at >= 0 && !head.slice(0, at).includes("<");
  };
  const save = (href) => {
    const link = document.createElement("a");
    link.href = href;
    link.download = "document.pdf";
    (document.body || document.documentElement).appendChild(link);
    link.click();
  };
  const attempt = async () => {
    if (window.__scoutSaving) return void setTimeout(attempt, 3000);
    if (document.contentType === "application/pdf") {
      if (!asked++) save(want);
      return;
    }
    let wait = 3000;
    try {
      document.title = "__AT_WORK__" + ".".repeat(++tries % 4);
    } catch (e) {}
    try {
      if (!held) {
        const answer = await fetch(want, { credentials: "include", headers: { Accept: "application/pdf,*/*;q=0.8" } });
        if (answer.ok) {
          const file = await answer.blob();
          if (isPdf(new Uint8Array(await file.slice(0, 1024).arrayBuffer()))) {
            held = URL.createObjectURL(new Blob([file], { type: "application/octet-stream" }));
          }
        } else if ((answer.status === 403 || answer.headers.get("cf-mitigated")) && location.href !== want && !sessionStorage.getItem(sent)) {
          sessionStorage.setItem(sent, "1");
          location.href = want;
          return;
        }
      }
      if (held && asked < 4 && !window.__scoutSaving) {
        save(asked++ % 2 ? want : held);
        wait = 5000;
      }
    } catch (e) {}
    setTimeout(attempt, wait);
  };
  setTimeout(attempt, 1000);
})();
"#;

/// The page the window opens, and returns to: the item's own page when it is on the site of
/// the PDF (the script must run on that site to fetch from it), else the front page of that site.
fn start_page(pdf: &Url, item_page: &str) -> Url {
    let same_site = |p: &Url| p.scheme() == pdf.scheme() && p.host_str() == pdf.host_str() && p.port() == pdf.port();
    Url::parse(item_page).ok().filter(same_site).unwrap_or_else(|| {
        let mut front = pdf.clone();
        front.set_path("/");
        front.set_query(None);
        front.set_fragment(None);
        front
    })
}

/// What the window tells the wait.
enum Signal {
    Started,
    Finished { path: Option<PathBuf>, success: bool },
    Closed,
}

/// How the wait in the window ended.
enum End {
    Saved(PathBuf),
    Closed,
    TimedOut,
}

/// The fetch under way. There is one for the whole app and not one for each window, because
/// on Linux a download is announced to the handlers of every window there has been, and the
/// first of them decides where it goes: they must all mean the same fetch.
struct Fetching {
    id: String,
    folder: PathBuf,
    stem: String,
    /// Where the downloads of this fetch were told to go, one file each.
    files: Vec<PathBuf>,
    tx: UnboundedSender<Signal>,
}

static NOW: Mutex<Option<Fetching>> = Mutex::new(None);

fn now() -> MutexGuard<'static, Option<Fetching>> {
    NOW.lock().unwrap_or_else(|e| e.into_inner())
}

impl Fetching {
    /// A file of its own for the next download. Rebuilt from its parts: the web view wants the
    /// path with the system's own separators.
    fn next_file(&mut self) -> PathBuf {
        let name = format!("{}.{}.{}.part", self.stem, self.id, self.files.len() + 1);
        let file: PathBuf = self.folder.join(name).components().collect();
        self.files.push(file.clone());
        file
    }
}

fn is_pdf(file: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 1024];
    let read = std::fs::File::open(file).and_then(|mut f| f.read(&mut head));
    read.is_ok_and(|n| sources::looks_like_pdf(&head[..n]))
}

/// Fetches an item's PDF through a browser window and keeps it as the item's document.
pub async fn fetch(app: &AppHandle, core: &Arc<Core>, id: ItemId) -> Result<()> {
    let wanted = docs::wanted(core, id).await?;
    let pdf = Url::parse(&wanted.url).ok().filter(|u| matches!(u.scheme(), "http" | "https"));
    let pdf = pdf.ok_or_else(|| anyhow!("Not a link a browser can open: {}", wanted.url))?;
    let site = pdf.host_str().unwrap_or_default().to_string();
    let topic = Some(wanted.item.topic_id);
    tokio::fs::create_dir_all(&wanted.folder)
        .await
        .with_context(|| format!("cannot create the folder {}", wanted.folder.display()))?;

    // One at a time: a window left from before makes way.
    if let Some(old) = app.get_webview_window(LABEL) {
        let _ = old.destroy();
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let fetch_id = uuid::Uuid::new_v4().simple().to_string();
    *now() = Some(Fetching {
        id: fetch_id.clone(),
        folder: wanted.folder.clone(),
        stem: wanted.stem.clone(),
        files: Vec::new(),
        tx: tx.clone(),
    });
    let script = SCRIPT.replace("__PDF__", &serde_json::to_string(pdf.as_str())?).replace("__AT_WORK__", AT_WORK);
    let home = start_page(&pdf, &wanted.item.url);
    // When the script last showed that it is at work, how often the window was sent back, and
    // whether a download is under way.
    let heard = Arc::new(Mutex::new(Instant::now()));
    let returns = Arc::new(AtomicU32::new(0));
    let saving = Arc::new(AtomicBool::new(false));
    let built = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(home.clone()))
        .title(format!("Scout is getting the document from {site}. This window closes by itself."))
        .inner_size(620.0, 720.0)
        .initialization_script(&script)
        .on_navigation(|url| matches!(url.scheme(), "http" | "https" | "about" | "blob" | "webkit-pdfjs-viewer"))
        .on_document_title_changed({
            let heard = heard.clone();
            move |_window, title| {
                if title.starts_with(AT_WORK) {
                    *heard.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
                }
            }
        })
        .on_page_load({
            let (heard, returns, saving, home) = (heard.clone(), returns.clone(), saving.clone(), home.clone());
            let (core, site) = (core.clone(), site.clone());
            move |window, payload| {
                if payload.event() != PageLoadEvent::Finished {
                    return;
                }
                let (heard, returns, saving, home) = (heard.clone(), returns.clone(), saving.clone(), home.clone());
                let (core, site) = (core.clone(), site.clone());
                let loaded = Instant::now();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(SILENCE).await;
                    let silent = *heard.lock().unwrap_or_else(|e| e.into_inner()) < loaded;
                    if silent && !saving.load(Ordering::SeqCst) && returns.fetch_add(1, Ordering::SeqCst) < MAX_RETURNS {
                        core.info(topic, format!("The window on {site} shows a page it cannot take the document from: back to the site's page."));
                        let _ = window.navigate(home);
                    }
                });
            }
        })
        .on_download(|_webview, event| match event {
            // Whatever the window is given to save goes where Scout says, and nowhere else.
            DownloadEvent::Requested { destination, .. } => match now().as_mut() {
                Some(fetching) => {
                    *destination = fetching.next_file();
                    let _ = fetching.tx.send(Signal::Started);
                    true
                }
                None => false,
            },
            DownloadEvent::Finished { path, success, .. } => {
                if let Some(fetching) = now().as_ref() {
                    let _ = fetching.tx.send(Signal::Finished { path, success });
                }
                true
            }
            _ => true,
        })
        .build();
    let window = match built {
        Ok(window) => window,
        Err(e) => {
            now().take_if(|f| f.id == fetch_id);
            bail!("Couldn't open a browser window: {e}");
        }
    };
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed) {
            let _ = tx.send(Signal::Closed);
        }
    });
    core.info(topic, format!("Opened a browser window on {site} to get the document of \"{}\".", wanted.item.title));

    let deadline = tokio::time::Instant::now() + WAIT;
    let mut running = 0u32;
    let end = loop {
        let signal = match tokio::time::timeout_at(deadline, rx.recv()).await {
            Err(_) => break End::TimedOut,
            Ok(None) | Ok(Some(Signal::Closed)) => break End::Closed,
            Ok(Some(signal)) => signal,
        };
        match signal {
            Signal::Started => {
                running += 1;
                saving.store(true, Ordering::SeqCst);
                // The script stops asking while something is being saved.
                let _ = window.eval("window.__scoutSaving = true");
                core.info(topic, format!("The window on {site} is saving a file."));
            }
            Signal::Finished { path, success } => {
                running = running.saturating_sub(1);
                // The web view does not always say where the file went: Scout knows where it sent it.
                let told = now().as_ref().filter(|f| f.id == fetch_id).map(|f| f.files.clone()).unwrap_or_default();
                if let Some(file) = path.into_iter().chain(told).find(|file| success && is_pdf(file)) {
                    break End::Saved(file);
                }
                let what = if success { "is not a PDF" } else { "did not arrive whole" };
                core.warn(topic, format!("What the window on {site} saved {what}: trying again."));
                if running == 0 {
                    saving.store(false, Ordering::SeqCst);
                    let _ = window.eval("window.__scoutSaving = false");
                }
            }
            Signal::Closed => break End::Closed,
        }
    };
    // No more returns to the site's page once the wait is over.
    returns.store(MAX_RETURNS, Ordering::SeqCst);
    let files = now().take_if(|f| f.id == fetch_id).map(|f| f.files).unwrap_or_default();
    let _ = window.destroy();
    let result = match end {
        End::Saved(file) => docs::adopt(core, &wanted, &file).await.map(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
            core.info(topic, format!("Got {name} from {site} through a browser window."));
        }),
        End::Closed => Err(anyhow!("The window was closed before the document arrived.")),
        End::TimedOut => Err(anyhow!(
            "{site} did not give the PDF to the browser window either (it may need a sign-in or a subscription)."
        )),
    };
    // Whatever else was saved on the way is not kept.
    for file in files {
        let _ = tokio::fs::remove_file(&file).await;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_opens_on_the_site_of_the_pdf() {
        let pdf = Url::parse("https://papers.example.org/2024/17.pdf?download=1").unwrap();
        // The item's own page, when it is there.
        assert_eq!(
            start_page(&pdf, "https://papers.example.org/2024/17").as_str(),
            "https://papers.example.org/2024/17"
        );
        // A page elsewhere (a DOI link, an index) is no place to fetch from: the site's front page.
        assert_eq!(start_page(&pdf, "https://doi.org/10.5555/17").as_str(), "https://papers.example.org/");
        assert_eq!(start_page(&pdf, "http://papers.example.org/2024/17").as_str(), "https://papers.example.org/");
        assert_eq!(start_page(&pdf, "").as_str(), "https://papers.example.org/");
        // The link goes into the page's script as a string, whatever is in it.
        let odd = serde_json::to_string("https://x.example/a\"b</script>.pdf").unwrap();
        assert!(SCRIPT.replace("__PDF__", &odd).contains(r#"const want = "https://x.example/a\"b</script>.pdf";"#));
    }
}
