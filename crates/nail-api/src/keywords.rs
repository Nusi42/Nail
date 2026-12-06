//! IMAP system and client keywords (R11, ADR 0269): flags that mail
//! programs and servers set for their own bookkeeping (junk verdicts,
//! forwarded, read receipts sent, submission state, …). They travel in the
//! same keyword set as the user's tags, so the store keeps them with the
//! tags, but they are **never tags**: no list row, reader, tag picker,
//! search suggestion, rule value or MCP / plug-in tag read shows or offers
//! them. They keep working internally (the junk classifier, the junk run,
//! sync and the mail actions that set them read the raw keyword set).
//!
//! [`SYSTEM_KEYWORDS`] is the one list; [`is_system_keyword`] the one rule
//! (IMAP keywords compare ASCII case-insensitively, RFC 9051 §2.3.2);
//! [`user_tags`] filters a keyword set down to the tags the user sees.
//! Tag reads filter when they read, so stores written before R11 need no
//! migration. Tag writes of the user, an agent, a plug-in or a rule never
//! add or remove a system keyword: a write naming one ignores that name, and
//! replacing a message's tags keeps its system keywords.
//!
//! Sources: the IANA "IMAP and JMAP Keywords" registry (RFC 5788 and its
//! updates: RFC 8457, RFC 8621, RFC 9590 and the registrations since) and
//! the legacy names older clients still write (`Junk`, `NonJunk`,
//! `NotJunk`). The list is generated for the UI (`SYSTEM_KEYWORDS` in
//! `ui/src/api/generated/constants.ts`) and the rule pinned by the
//! ts-vectors file `keywords.json`.

use crate::triage::{JUNK_KEYWORD, NOT_JUNK_KEYWORD, SNOOZE_KEYWORD, SNOOZE_UNTIL_KEYWORD_PREFIX};

/// Keywords that are never shown or offered as tags.
pub const SYSTEM_KEYWORDS: &[&str] = &[
    // Junk verdicts (RFC 5788 registry).
    JUNK_KEYWORD,
    NOT_JUNK_KEYWORD,
    "$Phishing",
    // Legacy junk verdicts of older clients (Thunderbird, Apple Mail).
    "Junk",
    "NonJunk",
    "NotJunk",
    // State of a message (RFC 5788 / RFC 3503 / RFC 5550).
    "$Forwarded",
    "$MDNSent",
    "$SubmitPending",
    "$Submitted",
    // Registrations since (RFC 8457, RFC 9590 and the registry's list).
    "$Important",
    "$AutoSent",
    "$CanUnsubscribe",
    "$Unsubscribed",
    "$Muted",
    "$Followed",
    "$Notify",
    "$Imported",
    "$IsTrusted",
    "$Memo",
    "$HasMemo",
    "$HasAttachment",
    "$HasNoAttachment",
    SNOOZE_KEYWORD,
    // Apple Mail's flag colour bits.
    "$MailFlagBit0",
    "$MailFlagBit1",
    "$MailFlagBit2",
];

/// Prefixes of keyword families that are never tags (R12, ADR 0272): the
/// snooze wake time (`$NailSnoozeUntil-<seconds>`,
/// [`crate::triage::snooze_until_keyword`]).
pub const SYSTEM_KEYWORD_PREFIXES: &[&str] = &[SNOOZE_UNTIL_KEYWORD_PREFIX];

/// Whether `keyword` is a system or client keyword (never a tag): one of
/// [`SYSTEM_KEYWORDS`] or starting with one of [`SYSTEM_KEYWORD_PREFIXES`],
/// compared ASCII case-insensitively.
#[must_use]
pub fn is_system_keyword(keyword: &str) -> bool {
    SYSTEM_KEYWORDS
        .iter()
        .any(|system| system.eq_ignore_ascii_case(keyword))
        || SYSTEM_KEYWORD_PREFIXES.iter().any(|prefix| {
            keyword
                .get(..prefix.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
        })
}

/// The tags among `keywords`: everything but the system keywords, in order.
pub fn user_tags<'a, I, S>(keywords: I) -> impl Iterator<Item = S> + 'a
where
    I: IntoIterator<Item = S>,
    I::IntoIter: 'a,
    S: AsRef<str> + 'a,
{
    keywords
        .into_iter()
        .filter(|keyword| !is_system_keyword(keyword.as_ref()))
}

/// Drops the system keywords from `tags` in place, keeping the order: the
/// in-place form of [`user_tags`] for a summary's tags or a tag change.
pub fn retain_user_tags(tags: &mut Vec<String>) {
    tags.retain(|tag| !is_system_keyword(tag));
}

/// Whether `name` can be sent as an IMAP keyword: a non-empty atom of
/// printable ASCII without the characters IMAP reserves, not a system flag
/// (`flag-keyword`, RFC 9051 §9). The one rule for the IMAP client's
/// keyword checks and for [`carried_tags`].
#[must_use]
pub fn is_imap_keyword(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('\\')
        && name.bytes().all(|b| {
            b.is_ascii_graphic()
                && !matches!(b, b'(' | b')' | b'{' | b'%' | b'*' | b'"' | b'\\' | b']')
        })
}

/// How the account a message is copied or moved into stores its tags (R15,
/// ADR 0281), for [`carried_tags`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagTarget {
    /// An IMAP folder: the tags travel as keywords of the `APPEND`.
    /// `keeps_keywords` is the target folder's recorded keyword support
    /// (`nail_store` `folder_keeps_keywords`; `None` = not known, which
    /// counts as keeping them, as RFC 3501 assumes without `PERMANENTFLAGS`).
    Imap {
        /// `Some(false)`: only the keywords the server listed persist.
        keeps_keywords: Option<bool>,
    },
    /// A Gmail account: each tag becomes a user label of that name.
    Gmail,
    /// An Exchange account: each tag becomes a category of that name.
    Exchange,
}

/// The tags a message takes along into another account (R15, ADR 0281):
/// its user tags (never a system keyword, [`is_system_keyword`]), each once
/// (ASCII case-insensitively, the first spelling wins), in order, as the
/// target can store them: an IMAP target only takes valid keywords
/// ([`is_imap_keyword`]) and none where it keeps only the keywords it
/// listed (`keeps_keywords: Some(false)`); a Gmail target only valid label
/// names ([`crate::gmail::is_label_name`]); an Exchange target only valid
/// category names ([`crate::exchange::is_category_name`]).
pub fn carried_tags<I, S>(keywords: I, target: TagTarget) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    if target
        == (TagTarget::Imap {
            keeps_keywords: Some(false),
        })
    {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    for tag in user_tags(keywords) {
        let tag = tag.as_ref();
        let storable = match target {
            TagTarget::Imap { .. } => is_imap_keyword(tag),
            TagTarget::Gmail => crate::gmail::is_label_name(tag),
            TagTarget::Exchange => crate::exchange::is_category_name(tag),
        };
        if storable && !out.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
            out.push(tag.to_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imap_keywords_are_atoms_and_never_system_flags() {
        assert!(is_imap_keyword("$Label1"));
        assert!(is_imap_keyword("project-x"));
        for bad in [
            "",
            "two words",
            "(x",
            "a\"b",
            "\\Seen",
            "ümlaut",
            "x]",
            "a*",
            "a%",
            "{1}",
        ] {
            assert!(!is_imap_keyword(bad), "{bad}");
        }
    }

    #[test]
    fn carried_tags_drop_system_keywords_and_repeats() {
        let keywords = [
            "work",
            "$Junk",
            "Later",
            "$NailSnoozeUntil-1767225600",
            "$Snoozed",
            "WORK",
            "$Forwarded",
        ];
        for target in [
            TagTarget::Imap {
                keeps_keywords: Some(true),
            },
            TagTarget::Imap {
                keeps_keywords: None,
            },
            TagTarget::Gmail,
            TagTarget::Exchange,
        ] {
            assert_eq!(
                carried_tags(keywords, target),
                ["work", "Later"],
                "{target:?}"
            );
        }
    }

    #[test]
    fn carried_tags_follow_what_the_target_stores() {
        let keywords = ["two words", "inbox", "Starred", "Team", " "];
        assert_eq!(
            carried_tags(
                keywords,
                TagTarget::Imap {
                    keeps_keywords: Some(true)
                }
            ),
            ["inbox", "Starred", "Team"]
        );
        assert_eq!(
            carried_tags(
                keywords,
                TagTarget::Imap {
                    keeps_keywords: Some(false)
                }
            ),
            Vec::<String>::new()
        );
        assert_eq!(
            carried_tags(keywords, TagTarget::Gmail),
            ["two words", "Team"]
        );
        assert_eq!(
            carried_tags(keywords, TagTarget::Exchange),
            ["two words", "inbox", "Starred", "Team"]
        );
    }

    /// Regression (R15 review): the carried tags follow the targets' own
    /// name rules, so a move never carries a tag the target refuses when it
    /// is set there directly.
    #[test]
    fn carried_tags_use_the_targets_own_name_rules() {
        let long = "x".repeat(300);
        let keywords = ["$label1", "a,b", "a;b", "a//b", "/top", long.as_str(), "ok"];
        let exchange = carried_tags(keywords, TagTarget::Exchange);
        assert_eq!(exchange, ["a//b", "/top", "ok"]);
        let gmail = carried_tags(keywords, TagTarget::Gmail);
        assert_eq!(gmail, ["$label1", "a,b", "a;b", "ok"]);
        for tag in keywords {
            assert_eq!(
                exchange.iter().any(|t| t == tag),
                crate::exchange::is_category_name(tag),
                "{tag}"
            );
            assert_eq!(
                gmail.iter().any(|t| t == tag),
                crate::gmail::is_label_name(tag),
                "{tag}"
            );
        }
    }

    #[test]
    fn junk_verdicts_and_message_state_are_system_keywords() {
        for keyword in [
            "$Junk",
            "$NotJunk",
            "Junk",
            "NonJunk",
            "$Phishing",
            "$Forwarded",
            "$MDNSent",
            "$SubmitPending",
            "$Submitted",
        ] {
            assert!(is_system_keyword(keyword), "{keyword}");
        }
    }

    #[test]
    fn the_comparison_ignores_ascii_case_only() {
        assert!(is_system_keyword("$junk"));
        assert!(is_system_keyword("$NOTJUNK"));
        assert!(is_system_keyword("nonjunk"));
        assert!(!is_system_keyword("$Junk "));
        assert!(!is_system_keyword("work"));
        assert!(!is_system_keyword("$label1"));
        assert!(!is_system_keyword(""));
        assert!(is_system_keyword("$NailSnoozeUntil-1767225600"));
        assert!(is_system_keyword("$nailsnoozeuntil-1"));
        assert!(!is_system_keyword("$NailSnooze"));
        assert!(!is_system_keyword("NailSnoozeUntil-1"));
    }

    #[test]
    fn the_list_is_unique_and_holds_the_shared_constants() {
        let mut seen = std::collections::HashSet::new();
        for keyword in SYSTEM_KEYWORDS {
            assert!(seen.insert(keyword.to_ascii_lowercase()), "{keyword} twice");
        }
        assert!(SYSTEM_KEYWORDS.contains(&JUNK_KEYWORD));
        assert!(SYSTEM_KEYWORDS.contains(&NOT_JUNK_KEYWORD));
        assert!(SYSTEM_KEYWORDS.contains(&SNOOZE_KEYWORD));
    }

    #[test]
    fn retain_user_tags_drops_system_keywords_in_place() {
        let mut tags = vec![
            "work".to_owned(),
            "$junk".to_owned(),
            SNOOZE_KEYWORD.to_owned(),
            "Later".to_owned(),
        ];
        retain_user_tags(&mut tags);
        assert_eq!(tags, ["work", "Later"]);
    }

    #[test]
    fn user_tags_keep_order_and_drop_system_keywords() {
        let keywords = ["work", "$Junk", "Later", "$forwarded", "NonJunk"];
        assert_eq!(user_tags(keywords).collect::<Vec<_>>(), ["work", "Later"]);
        let owned = vec!["$NotJunk".to_owned(), "family".to_owned()];
        assert_eq!(user_tags(owned).collect::<Vec<_>>(), ["family"]);
    }
}
