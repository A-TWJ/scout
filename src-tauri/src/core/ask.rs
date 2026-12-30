//! "Ask about this": questions about one item, answered from its document with the deep model.
//!
//! An answer comes from the item alone unless the reader says otherwise for that one question:
//! they may attach the passage they selected, have related papers looked up in OpenAlex, or let
//! the AI provider search the web. The last two leave the computer's usual paths, so each needs
//! its own setting turned on first (both are off by default) and is then chosen per question.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};

use super::app::{now, Core};
use super::db::{chat, items, page_text, topics};
use super::{docs, papers, providers};
use crate::ai::{self, AskExtra};
use crate::models::{AskContext, AskOptions, ChatMessage, DocAction, Item, ItemId, LookupSource, Paper, ReaderView};

const ASK_TIMEOUT: Duration = Duration::from_secs(420);
const LOOK_TIMEOUT: Duration = Duration::from_secs(150);
/// The largest picture of a diagram that is sent to the model.
const MAX_PICTURE_BYTES: usize = 6 * 1024 * 1024;
pub const MAX_QUESTION_CHARS: usize = 4000;
/// Searches of OpenAlex one question may run.
pub const MAX_LOOKUPS: usize = 3;
const MAX_LOOKUP_CHARS: usize = 200;

pub async fn history(core: &Arc<Core>, id: ItemId) -> Result<Vec<ChatMessage>> {
    core.db.call(move |c| chat::list(c, id)).await
}

pub async fn clear(core: &Arc<Core>, id: ItemId) -> Result<()> {
    core.db.call(move |c| chat::clear(c, id)).await
}

/// The trimmed question, or why it cannot be sent.
pub fn check_question(question: &str) -> Result<&str> {
    let q = question.trim();
    if q.is_empty() {
        return Err(anyhow!("Type a question first."));
    }
    if q.chars().count() > MAX_QUESTION_CHARS {
        return Err(anyhow!("Keep the question under {MAX_QUESTION_CHARS} characters."));
    }
    Ok(q)
}

/// The search terms to send, as the reader left them: trimmed, without repeats, a few at most.
pub fn check_lookups(queries: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for q in queries {
        let q: String = q.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_LOOKUP_CHARS).collect();
        if !q.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&q)) {
            out.push(q);
        }
    }
    out.truncate(MAX_LOOKUPS);
    out
}

fn selection(context: Option<AskContext>) -> Option<AskContext> {
    context
        .map(|c| AskContext { page: c.page.filter(|p| *p > 0), quote: c.quote.trim().to_string() })
        .filter(|c| !c.quote.is_empty())
}

/// Where the reader is in the open document, as far as it makes sense: a page of the document.
fn reader_view(view: Option<ReaderView>) -> Option<ReaderView> {
    view.filter(|v| v.pages > 0).map(|v| ReaderView { page: v.page.clamp(1, v.pages), pages: v.pages })
}

/// Searches of OpenAlex that would help answer a question, proposed by the quick model of the
/// provider that answers questions, for the reader to check, change or drop before anything is
/// sent. Nothing is searched here: the only thing leaving the computer is a request to that
/// same provider (the item's title and abstract, the selection, the question). Never the
/// provider chosen for triage alone, which the reader did not pick for their questions.
pub async fn plan_lookup(
    core: &Arc<Core>,
    id: ItemId,
    question: &str,
    context: Option<AskContext>,
) -> Result<Vec<String>> {
    if !core.settings().assistant_scholar_lookup {
        bail!("Looking up related papers is turned off. Turn it on in Settings → AI providers.");
    }
    let question = check_question(question)?.to_string();
    let context = selection(context);
    let client = providers::active_client(core).await?;
    let item = core.db.call(move |c| items::require(c, id)).await?;
    let _permit = core.ai_limit.acquire().await;
    let (queries, usage) = ai::lookup_queries(&client, &item, &question, context.as_ref()).await?;
    providers::record_usage(core, Some(item.topic_id), &client.config, "ask", &usage).await;
    Ok(check_lookups(&queries))
}

/// Runs the reader's searches on OpenAlex. Each one is written to the activity log.
async fn look_up(core: &Arc<Core>, item: &Item, queries: &[String]) -> Result<Vec<(String, Vec<Paper>)>> {
    let mut found = vec![];
    for q in queries {
        core.info(Some(item.topic_id), format!("Assistant looked up \"{q}\" on OpenAlex (for \"{}\").", item.title));
        let papers = papers::search(core, q, 1).await.map_err(|e| anyhow!("The lookup of \"{q}\" failed: {e:#}"))?;
        // Not the paper being read itself.
        let papers = papers.into_iter().filter(|p| p.item.external_id != item.external_id).collect();
        found.push((q.clone(), papers));
    }
    Ok(found)
}

/// Asks one question about the item, downloading its document first if needed, and stores
/// the exchange. Returns the whole conversation. Nothing is stored when the call fails.
pub async fn ask(core: &Arc<Core>, id: ItemId, question: &str, options: AskOptions) -> Result<Vec<ChatMessage>> {
    let question = check_question(question)?.to_string();
    let settings = core.settings();
    let context = selection(options.context);
    let lookups = check_lookups(&options.lookups);
    if !lookups.is_empty() && !settings.assistant_scholar_lookup {
        bail!("Looking up related papers is turned off. Turn it on in Settings → AI providers.");
    }
    if options.web_search && !settings.assistant_web_search {
        bail!("Web search for the assistant is turned off. Turn it on in Settings → AI providers.");
    }
    let client = providers::active_client(core).await?;
    if options.web_search && !ai::can_web_search(&client) {
        bail!("{} cannot search the web from Scout: only Anthropic's own API can.", client.config.name);
    }
    let item = core.db.call(move |c| items::require(c, id)).await?;
    let tid = item.topic_id;
    let topic = core.db.call(move |c| topics::require(c, tid)).await?;

    let had_doc = item.doc_path.as_ref().map(PathBuf::from).filter(|p| p.is_file());
    let doc = match docs::ensure(core, &topic, &item).await {
        Ok(p) => p,
        Err(e) => {
            core.warn(Some(tid), format!("Document download failed, answering from the abstract: {e:#}"));
            None
        }
    };
    if doc.is_some() && doc != had_doc {
        core.sink.items_changed(Some(tid));
    }

    let found = look_up(core, &item, &lookups).await?;
    let recognised = core.db.call(move |c| page_text::plain(c, id)).await?;
    if options.web_search {
        core.info(
            Some(tid),
            format!("Assistant may search the web through {} (for \"{}\").", client.config.name, item.title),
        );
    }
    let extra = AskExtra {
        context: context.as_ref(),
        lookups: &found,
        web_search: if options.web_search { ai::MAX_WEB_SEARCHES } else { 0 },
        view: reader_view(options.view),
        recognised: &recognised,
    };
    let earlier = history(core, id).await?;
    let _permit = core.ai_limit.acquire().await;
    let fut = ai::ask(&client, &topic, &item, doc.as_deref(), &earlier, &question, &extra);
    let answer = match tokio::time::timeout(ASK_TIMEOUT, fut).await {
        Ok(r) => r?,
        Err(_) => return Err(anyhow!("no answer within {} s", ASK_TIMEOUT.as_secs())),
    };
    providers::record_usage(core, Some(tid), &client.config, "ask", &answer.usage).await;

    // What the answer was given from outside the item, for the reader to see with it.
    let mut sources: Vec<LookupSource> = found
        .iter()
        .flat_map(|(q, papers)| papers.iter().take(5).map(move |p| (q, p)))
        .map(|(q, p)| LookupSource {
            service: "OpenAlex".into(),
            query: q.clone(),
            title: p.item.title.clone(),
            url: p.item.url.clone(),
        })
        .collect();
    for q in found.iter().filter(|(_, papers)| papers.is_empty()).map(|(q, _)| q) {
        sources.push(LookupSource { service: "OpenAlex".into(), query: q.clone(), ..Default::default() });
    }
    // One line in the log for every search the provider ran, with the pages taken from it.
    let mut searched: Vec<&str> = vec![];
    for s in &answer.web_sources {
        if !searched.contains(&s.query.as_str()) {
            searched.push(&s.query);
        }
    }
    for q in searched {
        let pages: Vec<&str> =
            answer.web_sources.iter().filter(|s| s.query == q && !s.url.is_empty()).map(|s| s.url.as_str()).collect();
        let read = if pages.is_empty() { String::new() } else { format!(" and read {}", pages.join(", ")) };
        core.info(
            Some(tid),
            format!(
                "Assistant searched the web for \"{q}\" through {}{read} (for \"{}\").",
                client.config.name, item.title
            ),
        );
    }
    sources.extend(answer.web_sources.iter().cloned());
    // Searched the web without saying for what: the reader still sees that the web was used.
    if options.web_search && answer.usage.web_searches > 0 && answer.web_sources.is_empty() {
        core.info(
            Some(tid),
            format!(
                "Assistant searched the web {} time(s) through {} (for \"{}\").",
                answer.usage.web_searches, client.config.name, item.title
            ),
        );
        sources.push(LookupSource { service: "Web search".into(), ..Default::default() });
    }

    core.db
        .call(move |c| {
            let exchange = chat::Exchange {
                question: &question,
                context: context.as_ref(),
                answer: &answer.text,
                based_on: &answer.based_on,
                sources: &sources,
                actions: &answer.actions,
            };
            chat::add_exchange(c, id, &exchange, now(), chat::MAX_STORED_MESSAGES)?;
            chat::list(c, id)
        })
        .await
}

/// Shows the model a diagram of one of its answers as Scout drew it on the page (`png`: a
/// picture of that part of the page), once, and keeps what it made of it with the answer:
/// confirmed, or described again and drawn again. Returns the action as it is now; its
/// `drawing.looked` says which. Does nothing when the reader turned this off.
pub async fn look_at_diagram(
    core: &Arc<Core>,
    id: ItemId,
    chat_id: i64,
    index: usize,
    png: Vec<u8>,
) -> Result<DocAction> {
    let history = history(core, id).await?;
    let mut actions = history.into_iter().find(|m| m.id == chat_id).map(|m| m.actions).unwrap_or_default();
    let action =
        actions.get(index).filter(|a| a.drawing.is_some()).cloned().ok_or_else(|| anyhow!("That diagram is gone."))?;
    let seen = action.drawing.as_ref().is_some_and(|d| !d.looked.is_empty());
    if seen || !core.settings().assistant_diagram_look {
        return Ok(action);
    }
    if !png.starts_with(b"\x89PNG") || png.len() > MAX_PICTURE_BYTES {
        bail!("That is no picture of the diagram.");
    }
    let client = providers::active_client(core).await?;
    let item = core.db.call(move |c| items::require(c, id)).await?;
    let _permit = core.ai_limit.acquire().await;
    let looked = match tokio::time::timeout(LOOK_TIMEOUT, ai::review_diagram(&client, &action, &png)).await {
        Ok(Ok((looked, usage))) => {
            providers::record_usage(core, Some(item.topic_id), &client.config, "ask", &usage).await;
            looked
        }
        // A model that takes no pictures, or no answer: the diagram stands as Scout checked it.
        Ok(Err(e)) => {
            core.info(Some(item.topic_id), format!("The model did not look at the diagram it drew: {e:#}"));
            ai::Looked::Unclear
        }
        Err(_) => ai::Looked::Unclear,
    };
    let (mut now, said) = match looked {
        ai::Looked::Confirmed => (action, "confirmed"),
        ai::Looked::Corrected(better) => (*better, "corrected"),
        ai::Looked::Unclear => (action, "unclear"),
    };
    if let Some(d) = now.drawing.as_mut() {
        d.looked = said.into();
    }
    if said == "corrected" {
        core.info(
            Some(item.topic_id),
            format!("The model looked at its diagram for \"{}\" and described it again.", item.title),
        );
    }
    actions[index] = now.clone();
    core.db.call(move |c| chat::set_actions(c, chat_id, &actions)).await?;
    Ok(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_are_checked() {
        assert_eq!(check_question("  Is the code public?\n").unwrap(), "Is the code public?");
        assert_eq!(check_question(" \n ").unwrap_err().to_string(), "Type a question first.");
        assert!(check_question(&"x".repeat(MAX_QUESTION_CHARS + 1)).is_err());
        assert!(check_question(&"é".repeat(MAX_QUESTION_CHARS)).is_ok());
    }

    #[test]
    fn lookups_are_tidied_and_capped() {
        let q = |v: &[&str]| check_lookups(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(
            q(&["  sparse   attention ", "", "Sparse Attention", "b", "c", "d"]),
            ["sparse attention", "b", "c"]
        );
        assert_eq!(q(&[&"x".repeat(500)])[0].len(), MAX_LOOKUP_CHARS);
        assert!(q(&[]).is_empty());
    }

    #[test]
    fn the_readers_place_is_a_page_of_the_document() {
        assert_eq!(reader_view(None), None);
        assert_eq!(reader_view(Some(ReaderView { page: 3, pages: 0 })), None);
        assert_eq!(reader_view(Some(ReaderView { page: 0, pages: 12 })), Some(ReaderView { page: 1, pages: 12 }));
        assert_eq!(reader_view(Some(ReaderView { page: 40, pages: 12 })), Some(ReaderView { page: 12, pages: 12 }));
    }

    #[test]
    fn an_empty_selection_is_no_context() {
        assert_eq!(selection(Some(AskContext { page: Some(3), quote: "  \n".into() })), None);
        let kept = selection(Some(AskContext { page: Some(0), quote: " a passage ".into() })).unwrap();
        assert_eq!((kept.page, kept.quote.as_str()), (None, "a passage"));
    }
}
