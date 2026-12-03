//! The label / category window's tag states over a set of messages (R12,
//! ADR 0272): the tags of every message in one query, counted by the one
//! rule (`nail_api::mail_actions::TagStateCounts::count`).

use nail_api::MessageId;
use nail_api::mail_actions::TagStateCounts;

use crate::error::Result;
use crate::store::Store;

impl Store {
    /// The tag states of `messages` (each given once; the core resolves a
    /// tag change's targets to them), with `as_of` as given. Every
    /// message's tags come from one query over the id list, so a whole list
    /// of 100 000 messages costs one statement, not one per message.
    /// Unknown ids count as messages without tags.
    pub fn tag_state_counts(
        &self,
        messages: &[MessageId],
        as_of: Option<String>,
    ) -> Result<TagStateCounts> {
        let ids =
            serde_json::to_string(&messages.iter().map(MessageId::as_str).collect::<Vec<_>>())?;
        self.with_conn(|conn| {
            let mut tags: Vec<Vec<String>> = vec![Vec::new(); messages.len()];
            let mut stmt = conn.prepare_cached(
                "SELECT j.key, t.tag FROM json_each(?1) j
                 JOIN message_tags t ON t.message_id = j.value",
            )?;
            let rows =
                stmt.query_map([ids], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows {
                let (index, tag) = row?;
                if let Some(slot) = usize::try_from(index).ok().and_then(|i| tags.get_mut(i)) {
                    slot.push(tag);
                }
            }
            Ok(TagStateCounts::count(
                tags.iter().map(|t| t.iter().map(String::as_str)),
                as_of,
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use nail_api::mail_actions::{TagMark, TagState, TagStateCounts};
    use nail_api::{AccountKind, FolderRole, MessageId, testing};

    use crate::test_store::{add_tagged, store_with};

    #[test]
    fn tag_states_count_every_message_once_in_one_query() {
        let store = store_with(
            &testing::account("a", AccountKind::Imap),
            &[testing::folder("f", "a", "INBOX", FolderRole::Inbox)],
        );
        add_tagged(
            &store,
            "a",
            "f",
            &[
                ("m1", false, &["Work", "$Junk"]),
                ("m2", true, &["work", "later"]),
                ("m3", false, &[]),
            ],
        );
        let ids: Vec<MessageId> = ["m1", "m2", "m3", "gone"]
            .into_iter()
            .map(MessageId::from)
            .collect();
        let counts = store.tag_state_counts(&ids, Some("mark-7".into())).unwrap();
        assert_eq!(counts.messages, 4);
        assert_eq!(counts.as_of.as_deref(), Some("mark-7"));
        assert_eq!(
            counts.tags,
            vec![
                TagState {
                    tag: "later".into(),
                    spellings: vec!["later".into()],
                    messages: 1,
                    mark: TagMark::Some,
                },
                TagState {
                    tag: "work".into(),
                    spellings: vec!["Work".into(), "work".into()],
                    messages: 2,
                    mark: TagMark::Some,
                },
            ]
        );
        let both = store
            .tag_state_counts(&[MessageId::from("m1"), MessageId::from("m2")], None)
            .unwrap();
        assert_eq!(both.mark("WORK"), TagMark::All);
        assert_eq!(both.as_of, None);
        assert_eq!(
            store.tag_state_counts(&[], None).unwrap(),
            TagStateCounts::default()
        );
    }
}
