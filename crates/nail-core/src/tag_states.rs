//! `GetTagStates` (R12, ADR 0272): the label / category window's checked,
//! mixed and unchecked tags over its targets, a whole list included,
//! counted in the core (`nail_api::mail_actions::TagStateCounts::count`)
//! over the messages a tag change on the same targets reaches.
//!
//! The targets resolve like `ResolveMailTargets` for a tag change (a
//! conversation counts every message a tag change reaches, a list its rows
//! minus its exceptions, up to its `as_of` mark or the store's mark now);
//! the store then reads every message's tags in one query
//! (`Store::tag_state_counts`). With a list among the targets the answer
//! carries the `as_of` mark the window applies its change with.

use nail_api::mail_actions::{MessageTarget, TagStateCounts};

use crate::conversations::FolderFilter;
use crate::error::Result;
use crate::service::Service;

impl Service {
    /// The tag states of `targets` (`filter`: a remote session's grant).
    pub(crate) async fn tag_states(
        &self,
        targets: &[MessageTarget],
        filter: Option<&FolderFilter>,
    ) -> Result<TagStateCounts> {
        let (messages, as_of) = self.resolve_tag_reach(targets, filter).await?;
        Ok(self
            .store()
            .call(move |s| s.tag_state_counts(&messages, as_of))
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::TempService;
    use nail_api::mail_actions::{MailList, TagMark, TagStateCounts};
    use nail_api::{
        AccountKind, ErrorCode, FolderRole, ListTarget, MessageTarget, Request, Response, testing,
    };
    use nail_store::StoredMessage;

    const ACCOUNT: &str = "tags";
    const INBOX: &str = "tags-In";

    /// The account `tags` with its inbox holding `messages` `(id, tags)`.
    fn with_mail(t: &TempService, messages: &[(&str, &[&str])]) {
        let store = t.service.store();
        store
            .upsert_account(&testing::account(ACCOUNT, AccountKind::Local))
            .unwrap();
        store
            .upsert_folder(&testing::folder(INBOX, ACCOUNT, "INBOX", FolderRole::Inbox))
            .unwrap();
        add(t, messages);
    }

    fn add(t: &TempService, messages: &[(&str, &[&str])]) {
        let rows: Vec<StoredMessage> = messages
            .iter()
            .map(|(id, tags)| {
                let mut summary = testing::summary(id, ACCOUNT, INBOX);
                summary.tags = tags.iter().map(|t| (*t).to_owned()).collect();
                StoredMessage::new(summary)
            })
            .collect();
        t.service.store().upsert_messages(&rows).unwrap();
    }

    fn message(id: &str) -> MessageTarget {
        MessageTarget::Message {
            message_id: id.into(),
        }
    }

    fn list(except: Vec<MessageTarget>, as_of: Option<String>) -> MessageTarget {
        MessageTarget::List(ListTarget {
            list: MailList::Messages {
                folder_id: INBOX.into(),
            },
            except,
            as_of,
        })
    }

    async fn states(t: &TempService, targets: Vec<MessageTarget>) -> TagStateCounts {
        match t.service.handle(Request::GetTagStates { targets }).await {
            Response::TagStates { counts } => counts,
            other => panic!("TagStates expected: {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_whole_list_is_counted_minus_its_exceptions_up_to_its_mark() {
        let t = TempService::quiet();
        with_mail(
            &t,
            &[
                ("t-1", &["Work", "$Forwarded"]),
                ("t-2", &["work", "later"]),
                ("t-3", &[]),
            ],
        );

        let all = states(&t, vec![list(Vec::new(), None)]).await;
        assert_eq!(all.messages, 3);
        assert_eq!(all.mark("work"), TagMark::Some);
        assert_eq!(all.mark("later"), TagMark::Some);
        assert_eq!(all.mark("$Forwarded"), TagMark::None, "system keyword");
        let as_of = all.as_of.clone().expect("a list is marked");

        // The deselected row is left out: every counted message has "work".
        let except = states(&t, vec![list(vec![message("t-3")], None)]).await;
        assert_eq!(except.messages, 2);
        assert_eq!(except.mark("WORK"), TagMark::All);
        let work = except.tags.iter().find(|s| s.tag == "work").unwrap();
        assert_eq!(work.spellings, ["Work", "work"]);

        // Mail stored after the mark is not counted with the mark…
        add(&t, &[("t-4", &["late"])]);
        let marked = states(&t, vec![list(Vec::new(), Some(as_of.clone()))]).await;
        assert_eq!(marked.messages, 3);
        assert_eq!(marked.mark("late"), TagMark::None);
        assert_eq!(marked.as_of.as_deref(), Some(as_of.as_str()), "kept");
        // …but is without one.
        let now = states(&t, vec![list(Vec::new(), None)]).await;
        assert_eq!(now.messages, 4);
        assert_eq!(now.mark("late"), TagMark::Some);
        assert_ne!(now.as_of, Some(as_of));
    }

    #[tokio::test]
    async fn named_messages_are_counted_without_a_mark() {
        let t = TempService::quiet();
        with_mail(&t, &[("n-1", &["Family"]), ("n-2", &["family"])]);
        let counts = states(&t, vec![message("n-1"), message("n-2"), message("n-1")]).await;
        assert_eq!(counts.messages, 2, "each message once");
        assert_eq!(counts.mark("family"), TagMark::All);
        assert_eq!(counts.as_of, None);
    }

    #[tokio::test]
    async fn targets_are_checked_like_a_mail_actions() {
        let t = TempService::quiet();
        with_mail(&t, &[("c-1", &[])]);
        for targets in [
            Vec::new(),
            vec![list(vec![list(Vec::new(), None)], None)],
            vec![list(Vec::new(), Some("not-a-mark".into()))],
        ] {
            let answer = t.service.handle(Request::GetTagStates { targets }).await;
            assert!(
                matches!(
                    answer,
                    Response::Error {
                        code: ErrorCode::InvalidRequest,
                        ..
                    }
                ),
                "{answer:?}"
            );
        }
        let answer = t
            .service
            .handle(Request::GetTagStates {
                targets: vec![message("gone")],
            })
            .await;
        assert!(
            matches!(
                answer,
                Response::Error {
                    code: ErrorCode::NotFound,
                    ..
                }
            ),
            "{answer:?}"
        );
    }
}
