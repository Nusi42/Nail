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

#[cfg(test)]
mod tests {
    use super::*;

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
