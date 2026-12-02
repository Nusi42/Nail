//! Values for the shared pickers (R2, ADR 0222): the tags in use and the
//! newest stored raw messages (whose `List-Id`s and header names the core
//! reads).

use rusqlite::params;

use crate::addresses::MAX_PREFIX;
use crate::blob::BlobHash;
use crate::error::Result;
use crate::store::Store;

impl Store {
    /// Up to `limit` tags that start with `prefix` (case-insensitive; empty
    /// = every tag), with how many messages carry each; most used first.
    /// System keywords (`$Junk`, `$Forwarded`, …) are never tags (R11, ADR
    /// 0269: [`nail_api::keywords`]) and are left out.
    pub fn suggest_tags(&self, prefix: &str, limit: u32) -> Result<Vec<(String, u32)>> {
        let prefix: String = prefix.trim().chars().take(MAX_PREFIX).collect();
        if limit == 0 {
            return Ok(Vec::new());
        }
        let pattern = format!("{}%", crate::util::escape_like(&prefix));
        self.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT tag, COUNT(*) AS uses FROM message_tags
                 WHERE tag LIKE ?1 ESCAPE '\\'
                 GROUP BY tag ORDER BY uses DESC, tag",
            )?;
            let rows = stmt.query_map(params![pattern], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?))
            })?;
            // Read in order until `limit` tags are found (system keywords
            // do not take a place).
            let mut out = Vec::new();
            for row in rows {
                let (tag, uses) = row?;
                if !nail_api::keywords::is_system_keyword(&tag) {
                    out.push((tag, uses));
                    if out.len() >= limit as usize {
                        break;
                    }
                }
            }
            Ok(out)
        })
    }

    /// The blob hashes of the `limit` newest messages whose raw form is
    /// stored, newest first.
    pub fn recent_blob_hashes(&self, limit: u32) -> Result<Vec<BlobHash>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare_cached(
                "SELECT blob_hash FROM messages WHERE blob_hash IS NOT NULL
                 ORDER BY date_sort DESC, id DESC LIMIT ?1",
            )?;
            let rows = stmt
                .query_map([limit], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows.iter().map(|h| BlobHash::parse(h)).collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use nail_api::testing;
    use nail_api::{AccountKind, FolderRole, MessageSummary};

    use crate::store::Store;
    use crate::test_store::{add, store_with};

    /// A store whose inbox holds one message per `(id, tags)`.
    fn tagged(messages: &[(&str, &[&str])]) -> Store {
        let store = store_with(
            &testing::account("a1", AccountKind::Imap),
            &[testing::folder("inbox", "a1", "INBOX", FolderRole::Inbox)],
        );
        for (id, tags) in messages {
            add(
                &store,
                MessageSummary {
                    tags: tags.iter().map(|t| (*t).to_owned()).collect(),
                    ..testing::summary(id, "a1", "inbox")
                },
            );
        }
        store
    }

    #[test]
    fn tags_are_ranked_by_use_and_filtered_by_prefix() {
        let store = tagged(&[
            ("m1", &["work", "Project"]),
            ("m2", &["project"]),
            ("m3", &["project", "home"]),
        ]);
        let all = store.suggest_tags("", 10).unwrap();
        assert_eq!(all[0], ("project".to_owned(), 2));
        assert_eq!(all.len(), 4);
        let p = store.suggest_tags("PRO", 10).unwrap();
        assert_eq!(
            p.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(),
            ["project", "Project"]
        );
        assert_eq!(store.suggest_tags("x", 10).unwrap(), Vec::new());
        assert_eq!(store.suggest_tags("", 0).unwrap(), Vec::new());
        assert_eq!(store.recent_blob_hashes(5).unwrap(), Vec::new());
    }

    /// R11 (ADR 0269): system keywords are stored with the tags but never
    /// suggested as tags, and do not take a place in the limit.
    #[test]
    fn system_keywords_are_not_suggested() {
        let store = tagged(&[
            ("m1", &["$Junk", "$Forwarded", "NonJunk", "work"]),
            ("m2", &["$Junk", "$NotJunk", "$forwarded"]),
            ("m3", &["$Junk", "Junk", "later"]),
        ]);
        let all = store.suggest_tags("", 10).unwrap();
        let names: Vec<&str> = all.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(names, ["later", "work"]);
        assert_eq!(store.suggest_tags("", 1).unwrap().len(), 1);
        assert_eq!(store.suggest_tags("$", 10).unwrap(), Vec::new());
        assert_eq!(store.suggest_tags("jun", 10).unwrap(), Vec::new());
        // The raw keywords stay stored for the core's own readers.
        let raw = store.get_message(&"m2".into()).unwrap().summary.tags;
        assert!(raw.iter().any(|t| t == "$Junk"));
    }
}
