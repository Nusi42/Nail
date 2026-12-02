//! System keywords are never tags (R11, ADR 0269): the core's side of
//! [`nail_api::keywords`].
//!
//! The store keeps a message's keywords as they arrive (system keywords
//! such as `$Junk` beside the user's tags); the core's own readers (the
//! junk classifier and run, sync, undo, export) read that raw set. What
//! leaves the core as a tag is filtered here, in one place each:
//!
//! * [`strip_response`]: every answer of [`crate::Service::handle`] that
//!   carries message summaries (lists, threads, conversations, search,
//!   rule tests, snoozed mail, imports), of `Service::handle_remote` and of
//!   MCP's local search. The UI, MCP and remote sessions all read through
//!   it.
//! * [`user_tags`]: the other reads (tag suggestions, rule values, plug-in
//!   message views, MCP's summary reads).
//! * [`drop_system_keywords`]: tag writes of the user, an agent or a
//!   plug-in (`UpdateFlags`, the `tags` mail action) never add or remove a
//!   system keyword; the core's own actions set them on their own paths.

use nail_api::ops::FlagChange;
use nail_api::{MessageSummary, Response};

/// The tags among `keywords` (owned, in order).
pub(crate) fn user_tags(keywords: &[String]) -> Vec<String> {
    nail_api::keywords::user_tags(keywords).cloned().collect()
}

/// Drops the system keywords from `summary.tags`.
pub(crate) fn strip_summary(summary: &mut MessageSummary) {
    summary
        .tags
        .retain(|tag| !nail_api::keywords::is_system_keyword(tag));
}

/// Drops the system keywords from every message summary `response`
/// carries.
pub(crate) fn strip_response(response: &mut Response) {
    match response {
        Response::Messages { messages, .. } => messages.iter_mut().for_each(strip_summary),
        Response::Threads { threads, .. } => threads
            .iter_mut()
            .for_each(|t| strip_summary(&mut t.latest_message)),
        Response::Thread { thread, messages } => {
            strip_summary(&mut thread.latest_message);
            messages.iter_mut().for_each(strip_summary);
        }
        Response::Conversation { thread, messages } => {
            strip_summary(&mut thread.latest_message);
            for m in messages {
                strip_summary(&mut m.message);
            }
        }
        Response::SearchResults { hits, .. } => {
            for h in hits {
                strip_summary(&mut h.message);
            }
        }
        Response::RuleTested { matches, .. } => {
            for m in matches {
                strip_summary(&mut m.message);
            }
        }
        Response::MessageImported { message } => strip_summary(message),
        Response::Snoozed { messages } => {
            for m in messages {
                strip_summary(&mut m.message);
            }
        }
        _ => {}
    }
}

/// Removes the system keywords a client's tag change names: it neither
/// adds nor removes them.
pub(crate) fn drop_system_keywords(change: &mut FlagChange) {
    for list in [&mut change.add_tags, &mut change.remove_tags] {
        list.retain(|tag| !nail_api::keywords::is_system_keyword(tag));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nail_api::testing::summary;

    fn tagged(tags: &[&str]) -> MessageSummary {
        MessageSummary {
            tags: tags.iter().map(|t| (*t).to_owned()).collect(),
            ..summary("m1", "a1", "inbox")
        }
    }

    const RAW: &[&str] = &["$Forwarded", "$Junk", "$NotJunk", "NonJunk", "work"];

    #[test]
    fn summaries_keep_only_user_tags() {
        let mut message = tagged(RAW);
        strip_summary(&mut message);
        assert_eq!(message.tags, ["work"]);
        let raw: Vec<String> = RAW.iter().map(|t| (*t).to_owned()).collect();
        assert_eq!(user_tags(&raw), ["work"]);
    }

    #[test]
    fn responses_with_summaries_are_filtered() {
        let mut response = Response::Messages {
            folder_id: "f".into(),
            offset: 0,
            total: 1,
            messages: vec![tagged(RAW)],
        };
        strip_response(&mut response);
        let Response::Messages { messages, .. } = response else {
            unreachable!()
        };
        assert_eq!(messages[0].tags, ["work"]);
        let mut imported = Response::MessageImported {
            message: Box::new(tagged(RAW)),
        };
        strip_response(&mut imported);
        let Response::MessageImported { message } = imported else {
            unreachable!()
        };
        assert_eq!(message.tags, ["work"]);
    }

    #[test]
    fn tag_writes_never_name_system_keywords() {
        let mut change = FlagChange {
            add_tags: vec!["$junk".into(), "later".into()],
            remove_tags: vec!["NonJunk".into(), "$MDNSent".into(), "old".into()],
            ..FlagChange::default()
        };
        drop_system_keywords(&mut change);
        assert_eq!(change.add_tags, ["later"]);
        assert_eq!(change.remove_tags, ["old"]);
    }
}
