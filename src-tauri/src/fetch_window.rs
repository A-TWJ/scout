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

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use tauri::webview::{DownloadEvent, PageLoadEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use url::Url;

use crate::core::{docs, Core};
use crate::models::ItemId;

const LABEL: &str = "document-fetch";
/// How long the window waits for the file: long enough to pass a check or to sign in.
const WAIT: Duration = Duration::from_secs(180);
/// A page that has shown no sign of the script for this long after loading is one it does not
/// run in (the browser's own view of a PDF): the window goes back to a page of the site.
const SILENCE: Duration = Duration::from_secs(8);
const MAX_RETURNS: u32 = 3;

/// Runs in every page the window loads. On the site of the PDF it asks for the file every few
/// seconds; once the answer is a PDF, it saves it, which is what Scout is waiting for. When
/// the site refuses the page's request, the window itself is sent to the PDF, once, so that a
/// check the site runs on visitors can run; after it, the request goes through. Each try
/// changes the page's title, which tells Scout that the script is at work in this page.
const SCRIPT: &str = r#"
(() => {
  const want = __PDF__;
  if (window.top !== window || location.origin !== new URL(want).origin) return;
  const sent = "scout-sent-to-the-file";
  let done = false;
  let tries = 0;
  const isPdf = (bytes) => {
    const head = String.fromCharCode(...bytes);
    const at = head.indexOf("%PDF");
    return at >= 0 && !head.slice(0, at).includes("<");
  };
  const attempt = async () => {
    if (done) return;
    try {
      document.title = "Getting the document" + ".".repeat(++tries % 4);
    } catch (e) {}
    try {
      const answer = await fetch(want, { credentials: "include", headers: { Accept: "application/pdf,*/*;q=0.8" } });
      if (answer.ok) {
        const file = await answer.blob();
        if (isPdf(new Uint8Array(await file.slice(0, 1024).arrayBuffer()))) {
          done = true;
          const link = document.createElement("a");
          link.href = URL.createObjectURL(new Blob([file], { type: "application/octet-stream" }));
          link.download = "document.pdf";
          (document.body || document.documentElement).appendChild(link);
          link.click();
          return;
        }
      } else if ((answer.status === 403 || answer.headers.get("cf-mitigated")) && location.href !== want && !sessionStorage.getItem(sent)) {
        sessionStorage.setItem(sent, "1");
        location.href = want;
        return;
      }
    } catch (e) {}
    setTimeout(attempt, 3000);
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

/// How the wait in the window ended.
enum Outcome {
    Saved(bool),
    Closed,
}

/// Fetches an item's PDF through a browser window and keeps it as the item's document.
pub async fn fetch(app: &AppHandle, core: &Arc<Core>, id: ItemId) -> Result<()> {
    let wanted = docs::wanted(core, id).await?;
    let pdf = Url::parse(&wanted.url).ok().filter(|u| matches!(u.scheme(), "http" | "https"));
    let pdf = pdf.ok_or_else(|| anyhow!("Not a link a browser can open: {}", wanted.url))?;
    let site = pdf.host_str().unwrap_or_default().to_string();
    tokio::fs::create_dir_all(&wanted.folder)
        .await
        .with_context(|| format!("cannot create the folder {}", wanted.folder.display()))?;
    // Rebuilt from its parts: the web view wants the path with the system's own separators.
    let part: std::path::PathBuf =
        wanted.folder.join(format!("{}.{}.part", wanted.stem, uuid::Uuid::new_v4().simple())).components().collect();

    // One at a time: a window left from before makes way.
    if let Some(old) = app.get_webview_window(LABEL) {
        let _ = old.destroy();
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let script = SCRIPT.replace("__PDF__", &serde_json::to_string(pdf.as_str())?);
    let home = start_page(&pdf, &wanted.item.url);
    // When the script last showed that it is at work, and how often the window was sent back.
    let heard = Arc::new(Mutex::new(Instant::now()));
    let returns = Arc::new(AtomicU32::new(0));
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(home.clone()))
        .title(format!("Scout is getting the document from {site}. This window closes by itself."))
        .inner_size(620.0, 720.0)
        .initialization_script(&script)
        .on_navigation(|url| matches!(url.scheme(), "http" | "https" | "about" | "blob"))
        .on_document_title_changed({
            let heard = heard.clone();
            move |_window, _title| *heard.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now()
        })
        .on_page_load({
            let (heard, returns, home) = (heard.clone(), returns.clone(), home.clone());
            move |window, payload| {
                if payload.event() != PageLoadEvent::Finished {
                    return;
                }
                let (heard, returns, home) = (heard.clone(), returns.clone(), home.clone());
                let loaded = Instant::now();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(SILENCE).await;
                    let silent = *heard.lock().unwrap_or_else(|e| e.into_inner()) < loaded;
                    if silent && returns.fetch_add(1, Ordering::SeqCst) < MAX_RETURNS {
                        let _ = window.navigate(home);
                    }
                });
            }
        })
        .on_download({
            let (part, tx) = (part.clone(), tx.clone());
            move |_webview, event| {
                match event {
                    // Whatever the window is given to save goes where Scout says, and nowhere else.
                    DownloadEvent::Requested { destination, .. } => *destination = part.clone(),
                    DownloadEvent::Finished { success, .. } => {
                        let _ = tx.send(Outcome::Saved(success));
                    }
                    _ => {}
                }
                true
            }
        })
        .build()
        .map_err(|e| anyhow!("Couldn't open a browser window: {e}"))?;
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed) {
            let _ = tx.send(Outcome::Closed);
        }
    });
    core.info(
        Some(wanted.item.topic_id),
        format!("Opened a browser window on {site} to get the document of \"{}\".", wanted.item.title),
    );

    let outcome = tokio::time::timeout(WAIT, rx.recv()).await;
    // No more returns to the site's page once the wait is over.
    returns.store(MAX_RETURNS, Ordering::SeqCst);
    let _ = window.destroy();
    let failed = match outcome {
        Ok(Some(Outcome::Saved(true))) => {
            let path = docs::adopt(core, &wanted, &part).await?;
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
            core.info(Some(wanted.item.topic_id), format!("Got {name} from {site} through a browser window."));
            return Ok(());
        }
        Ok(Some(Outcome::Saved(false))) => anyhow!("The download from {site} did not finish."),
        Ok(Some(Outcome::Closed)) | Ok(None) => anyhow!("The window was closed before the document arrived."),
        Err(_) => anyhow!(
            "{site} did not give the PDF to the browser window either (it may need a sign-in or a subscription)."
        ),
    };
    let _ = tokio::fs::remove_file(&part).await;
    bail!(failed)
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
