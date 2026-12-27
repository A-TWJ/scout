//! Reading the text of scanned pages (text recognition), on this computer.
//!
//! The reader draws a page and hands over its pixels; the words come back with their places and
//! are kept with the item, so a scan can be searched, selected and quoted like any other
//! document. Nothing of the document leaves the computer for this.
//!
//! The two files the recognition needs (12 MB) are not part of Scout's installer. They are
//! fetched once, when the reader asks for it, and checked against the sums below.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, bail, Context, Result};
use ocrs::{ImageSource, OcrEngine, OcrEngineParams, TextItem};
use rten_imageproc::{Point, RotatedRect};
use sha2::{Digest, Sha256};

use super::app::{now, Core};
use super::db::page_text;
use crate::models::{ItemId, OcrState, PageText, PageWord};

struct ModelFile {
    name: &'static str,
    sha256: &'static str,
    bytes: u64,
}

/// The models of the `ocrs` project (CC BY-SA 4.0), from where its own tool fetches them.
const SOURCE: &str = "https://ocrs-models.s3-accelerate.amazonaws.com";
const FILES: [ModelFile; 2] = [
    ModelFile {
        name: "text-detection.onnx",
        sha256: "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe",
        bytes: 2_499_479,
    },
    ModelFile {
        name: "text-recognition.onnx",
        sha256: "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5",
        bytes: 9_713_177,
    },
];

/// The longest side of a page image taken, in pixels.
const MAX_SIDE: u32 = 6000;
/// The search for words takes an image of this width and height, and shrinks a larger one to
/// it: a whole page at once would leave its text too small to find. So a page is searched in
/// pieces of this size, which overlap by more than a long word is wide and a line is high.
const PIECE: (usize, usize) = (600, 800);
const OVERLAP: (usize, usize) = (160, 80);

fn dir(core: &Core) -> PathBuf {
    core.paths.data.join("models")
}

fn present(dir: &Path, f: &ModelFile) -> bool {
    std::fs::metadata(dir.join(f.name)).is_ok_and(|m| m.len() == f.bytes)
}

pub fn state(core: &Core) -> OcrState {
    let dir = dir(core);
    OcrState { ready: FILES.iter().all(|f| present(&dir, f)), download_bytes: FILES.iter().map(|f| f.bytes).sum() }
}

/// Fetches the recognition files that are missing. Each is kept only if it is the file expected.
pub async fn prepare(core: &Arc<Core>) -> Result<OcrState> {
    let dir = dir(core);
    tokio::fs::create_dir_all(&dir).await.with_context(|| format!("cannot create the folder {}", dir.display()))?;
    let mut fetched = 0;
    for f in FILES.iter().filter(|f| !present(&dir, f)) {
        let url = format!("{SOURCE}/{}", f.name);
        let response = core.http.get(&url).send().await.and_then(|r| r.error_for_status());
        let bytes = match response {
            Ok(r) => r.bytes().await.map_err(|e| anyhow!("The download of {} stopped: {e}", f.name))?,
            Err(e) => bail!("Couldn't download {}: {e}", f.name),
        };
        let sum = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
        if sum != f.sha256 {
            bail!("{} is not the file Scout expects, so it was not kept.", f.name);
        }
        let part = dir.join(format!("{}.part", f.name));
        tokio::fs::write(&part, &bytes).await.with_context(|| format!("cannot write {}", part.display()))?;
        tokio::fs::rename(&part, dir.join(f.name)).await?;
        fetched += bytes.len();
    }
    if fetched > 0 {
        let mb = fetched as f64 / 1_048_576.0;
        core.info(None, format!("Downloaded the text recognition files ({mb:.0} MB) from {SOURCE}."));
    }
    Ok(state(core))
}

/// The engine, loaded on first use and kept.
static ENGINE: Mutex<Option<Arc<OcrEngine>>> = Mutex::new(None);

fn engine(dir: &Path) -> Result<Arc<OcrEngine>> {
    let mut kept = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = kept.as_ref() {
        return Ok(e.clone());
    }
    let load =
        |f: &ModelFile| rten::Model::load_file(dir.join(f.name)).map_err(|e| anyhow!("Couldn't load {}: {e}", f.name));
    let params = OcrEngineParams {
        detection_model: Some(load(&FILES[0])?),
        recognition_model: Some(load(&FILES[1])?),
        ..Default::default()
    };
    let made = Arc::new(OcrEngine::new(params).map_err(|e| anyhow!("Couldn't start the text recognition: {e}"))?);
    *kept = Some(made.clone());
    Ok(made)
}

/// Where the pieces of a side start, and for each the stretch that is its own: up to the middle
/// of what it shares with its neighbours. As (start, own from, own to).
fn pieces(len: usize, piece: usize, overlap: usize) -> Vec<(usize, usize, usize)> {
    if len <= piece {
        return vec![(0, 0, len)];
    }
    let count = (len - overlap).div_ceil(piece - overlap);
    let start = |i: usize| ((len - piece) as f64 * i as f64 / (count - 1) as f64).round() as usize;
    (0..count)
        .map(|i| {
            let from = if i == 0 { 0 } else { (start(i - 1) + piece + start(i)) / 2 };
            let to = if i + 1 == count { len } else { (start(i) + piece + start(i + 1)) / 2 };
            (start(i), from, to)
        })
        .collect()
}

/// The words of a page image, line by line in reading order. `grey`: one byte for each pixel,
/// row after row.
fn read(engine: &OcrEngine, grey: &[u8], width: u32, height: u32) -> Result<Vec<Vec<PageWord>>> {
    let failed = |e: &dyn std::fmt::Display| anyhow!("The text recognition failed: {e}");
    let (wide, high) = (width as usize, height as usize);
    // Where the words are, piece by piece: a word counts in the piece whose own part its
    // middle is in, so one that two pieces see is taken once, and from the piece that sees it whole.
    let mut words: Vec<RotatedRect> = vec![];
    for &(top, own_top, own_bottom) in &pieces(high, PIECE.1, OVERLAP.1) {
        for &(left, own_left, own_right) in &pieces(wide, PIECE.0, OVERLAP.0) {
            let (w, h) = (PIECE.0.min(wide - left), PIECE.1.min(high - top));
            let mut part = Vec::with_capacity(w * h);
            for row in top..top + h {
                part.extend_from_slice(&grey[row * wide + left..row * wide + left + w]);
            }
            let source = ImageSource::from_bytes(&part, (w as u32, h as u32)).map_err(|e| failed(&e))?;
            let input = engine.prepare_input(source).map_err(|e| failed(&e))?;
            for word in engine.detect_words(&input).map_err(|e| failed(&e))? {
                let at = Point::from_yx(word.center().y + top as f32, word.center().x + left as f32);
                let own = |v: f32, from: usize, to: usize| v >= from as f32 && v < to as f32;
                if own(at.x, own_left, own_right) && own(at.y, own_top, own_bottom) {
                    words.push(RotatedRect::new(at, word.up_axis(), word.width(), word.height()));
                }
            }
        }
    }
    let source = ImageSource::from_bytes(grey, (width, height)).map_err(|e| failed(&e))?;
    let input = engine.prepare_input(source).map_err(|e| failed(&e))?;
    let lines = engine.find_text_lines(&input, &words);
    let texts = engine.recognize_text(&input, &lines).map_err(|e| failed(&e))?;
    let (w, h) = (f64::from(width), f64::from(height));
    let mut out = vec![];
    for line in texts.into_iter().flatten() {
        let words: Vec<PageWord> = line
            .words()
            .map(|word| {
                let r = word.bounding_rect();
                PageWord {
                    text: word.to_string(),
                    x: (f64::from(r.left()) / w).clamp(0.0, 1.0),
                    y: (f64::from(r.top()) / h).clamp(0.0, 1.0),
                    w: (f64::from(r.width()) / w).clamp(0.0, 1.0),
                    h: (f64::from(r.height()) / h).clamp(0.0, 1.0),
                }
            })
            .filter(|word| word.w > 0.0 && word.h > 0.0)
            .collect();
        // A lone character is more often a speck than a word.
        if words.iter().map(|w| w.text.chars().count()).sum::<usize>() > 1 {
            out.push(words);
        }
    }
    Ok(out)
}

/// Reads one page of an item's document from its image and keeps what was read.
pub async fn recognize(
    core: &Arc<Core>,
    item: ItemId,
    page: u32,
    width: u32,
    height: u32,
    grey: Vec<u8>,
) -> Result<PageText> {
    if page == 0 || width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        bail!("That is no page image.");
    }
    if grey.len() as u64 != u64::from(width) * u64::from(height) {
        bail!("The page image is not the size it says.");
    }
    if !state(core).ready {
        bail!("The text recognition files are not on this computer yet.");
    }
    let dir = dir(core);
    let lines = tokio::task::spawn_blocking(move || read(engine(&dir)?.as_ref(), &grey, width, height))
        .await
        .map_err(|e| anyhow!("The text recognition stopped: {e}"))??;
    let read = PageText { page, lines };
    let kept = read.clone();
    core.db.call(move |c| page_text::save(c, item, &kept, now())).await?;
    Ok(read)
}

/// What was read of an item's pages so far.
pub async fn pages(core: &Arc<Core>, item: ItemId) -> Result<Vec<PageText>> {
    core.db.call(move |c| page_text::list(c, item)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_searched_in_pieces_that_share_their_edges() {
        assert_eq!(pieces(500, 600, 160), [(0, 0, 500)]);
        assert_eq!(pieces(600, 600, 160), [(0, 0, 600)]);
        // Two pieces: each owns up to the middle of what they share.
        assert_eq!(pieces(1000, 600, 160), [(0, 0, 500), (400, 500, 1000)]);
        let three = pieces(1584, 800, 80);
        assert_eq!(three.len(), 3);
        for pair in three.windows(2) {
            assert_eq!(pair[0].2, pair[1].1, "nothing between two pieces is left out or taken twice");
            assert!(pair[0].0 + 800 >= pair[1].0 + 80, "they overlap enough");
        }
        assert_eq!((three[0].1, three[2].0 + 800, three[2].2), (0, 1584, 1584));
    }

    /// Run with the files in place: `SCOUT_OCR_MODELS=<folder> cargo test --lib ocr -- --ignored`.
    #[test]
    #[ignore]
    fn reads_a_page_image() {
        let dir = PathBuf::from(std::env::var("SCOUT_OCR_MODELS").expect("SCOUT_OCR_MODELS"));
        let image = std::fs::read(dir.join("page.grey")).expect("page.grey: width and height as u32 LE, then pixels");
        let width = u32::from_le_bytes(image[0..4].try_into().unwrap());
        let height = u32::from_le_bytes(image[4..8].try_into().unwrap());
        let started = std::time::Instant::now();
        let lines = read(engine(&dir).unwrap().as_ref(), &image[8..], width, height).unwrap();
        let text: Vec<String> =
            lines.iter().map(|l| l.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")).collect();
        println!("{} lines in {:?}\n{}", lines.len(), started.elapsed(), text.join("\n"));
        assert!(lines.len() > 5);
    }
}
