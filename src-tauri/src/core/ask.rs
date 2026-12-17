//! "Ask about this": questions about one item, answered from its document with the deep model.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Result};

use super::app::{now, Core};
use super::db::{chat, items, topics};
use super::{docs, providers};
use crate::ai;
use crate::models::{ChatMessage, ItemId};

const ASK_TIMEOUT: Duration = Duration::from_secs(420);
pub const MAX_QUESTION_CHARS: usize = 4000;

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

/// Asks one question about the item, downloading its document first if needed, and stores
/// the exchange. Returns the whole conversation. Nothing is stored when the call fails.
pub async fn ask(core: &Arc<Core>, id: ItemId, question: &str) -> Result<Vec<ChatMessage>> {
    let question = check_question(question)?.to_string();
    let client = providers::active_client(core).await?;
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

    let earlier = history(core, id).await?;
    let _permit = core.ai_limit.acquire().await;
    let fut = ai::ask(&client, &topic, &item, doc.as_deref(), &earlier, &question);
    let answer = match tokio::time::timeout(ASK_TIMEOUT, fut).await {
        Ok(r) => r?,
        Err(_) => return Err(anyhow!("no answer within {} s", ASK_TIMEOUT.as_secs())),
    };
    providers::record_usage(core, Some(tid), &client.config, "ask", &answer.usage).await;
    core.db
        .call(move |c| {
            chat::add_exchange(c, id, &question, &answer.text, &answer.based_on, now(), chat::MAX_STORED_MESSAGES)?;
            chat::list(c, id)
        })
        .await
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
}
