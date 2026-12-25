//! Which rules an account's Sieve server ran, and when (ADR 0285).
//!
//! A message is handled by the script that was active when the server
//! **delivered** it, not by the one active when Nail fetches it. So the store
//! keeps the last scripts with the time each became active, and the arrival
//! rules leave out a rule that may have run on the server for the message at
//! hand ([`SieveHistory::ran_at`]). An upload whose answer never came is kept
//! as unconfirmed: its script may be active or not.
//!
//! A rule is known by its id, and by what it does ([`rule_digest`]): a rule
//! renamed by hand in `rules.kdl` without an `id` gets a new id with its new
//! name, but the server still runs it.

use nail_api::RuleId;
use nail_api::rules::Rule;
use nail_api::sieve::{StaleRuleChange, StaleServerRule};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::triage::SieveLocation;

/// How far the clocks of the mail server and of this computer may differ
/// (seconds): a message delivered this close to a change of scripts counts
/// for both.
pub const SIEVE_CLOCK_SLACK_SECS: i64 = 120;

/// Most scripts kept per account.
const MAX_SCRIPTS: usize = 32;

/// A rule of an uploaded script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadedRule {
    /// The rule.
    pub id: RuleId,
    /// Its name when it was uploaded (`None`: uploaded before schema v36).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// [`rule_digest`] of the uploaded form (`None`: uploaded before schema
    /// v36).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

/// SHA-256 (hex) of what a rule does: its triggers, scope, conditions and
/// actions. The id, the name, the switch and the place in `rules.kdl` do not
/// count.
pub fn rule_digest(rule: &Rule) -> String {
    let form = (&rule.triggers, &rule.scope, &rule.conditions, &rule.actions);
    let json = serde_json::to_vec(&form).unwrap_or_default();
    hex::encode(Sha256::digest(json))
}

impl From<&Rule> for UploadedRule {
    fn from(rule: &Rule) -> Self {
        Self {
            id: rule.id.clone(),
            name: Some(rule.name.clone()),
            digest: Some(rule_digest(rule)),
        }
    }
}

impl UploadedRule {
    /// Whether both forms do the same (unknown for a form without digest).
    fn same_form(&self, other: &Self) -> bool {
        self.digest.is_some() && self.digest == other.digest
    }
}

/// A rule of the active script and what became of it on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveRule<'a> {
    /// The form the server runs.
    pub uploaded: &'a UploadedRule,
    /// The rule on disk: the one with its id, else a renamed one that does
    /// the same; `None` = deleted.
    pub now: Option<&'a Rule>,
    /// How the rule on disk differs; `None` when it does the same (a new
    /// name or place is no difference).
    pub change: Option<StaleRuleChange>,
}

impl ActiveRule<'_> {
    fn stale(&self) -> Option<StaleServerRule> {
        let id = self.now.map_or(&self.uploaded.id, |r| &r.id);
        Some(StaleServerRule {
            rule_id: id.clone(),
            name: self
                .now
                .map(|r| r.name.clone())
                .or_else(|| self.uploaded.name.clone())
                .unwrap_or_else(|| id.to_string()),
            change: self.change?,
        })
    }
}

/// One script the server ran or may have run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SieveScript {
    /// Active from this time on (Unix seconds, this computer's clock).
    pub from: i64,
    /// Whether the server confirmed it; `false` = the upload started and its
    /// answer is not known.
    pub confirmed: bool,
    /// The rules the server runs with it (none: Nail's script was removed).
    pub rules: Vec<UploadedRule>,
    /// Where an unconfirmed upload went (more than one place when the
    /// settings changed between the attempts): the script has to be removed
    /// there like a confirmed one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<SieveLocation>,
}

/// The scripts of one account, oldest first. At most the last one is
/// followed by an unconfirmed upload.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SieveHistory(Vec<SieveScript>);

impl SieveHistory {
    /// The rules of the last script the server confirmed.
    pub fn active(&self) -> &[UploadedRule] {
        self.0
            .iter()
            .rev()
            .find(|s| s.confirmed)
            .map_or(&[], |s| &s.rules)
    }

    /// The upload whose answer is not known, if any.
    pub fn unconfirmed(&self) -> Option<&SieveScript> {
        self.0.last().filter(|s| !s.confirmed)
    }

    /// The rules of [`Self::active`] with the rules on disk (`rules`) they
    /// are now.
    pub fn active_now<'a>(&'a self, rules: &'a [Rule]) -> Vec<ActiveRule<'a>> {
        let active = self.active();
        // The rules on disk whose id the script does not know.
        let mut unknown: Vec<(&Rule, UploadedRule)> = rules
            .iter()
            .filter(|r| !active.iter().any(|a| a.id == r.id))
            .map(|r| (r, r.into()))
            .collect();
        active
            .iter()
            .map(|uploaded| {
                let now = rules.iter().find(|r| r.id == uploaded.id).or_else(|| {
                    let renamed = unknown.iter().position(|(_, f)| f.same_form(uploaded))?;
                    Some(unknown.remove(renamed).0)
                });
                let change = match now {
                    None => Some(StaleRuleChange::Deleted),
                    Some(rule) if !rule.enabled => Some(StaleRuleChange::Disabled),
                    Some(rule) => uploaded
                        .digest
                        .as_ref()
                        .is_some_and(|d| *d != rule_digest(rule))
                        .then_some(StaleRuleChange::Edited),
                };
                ActiveRule {
                    uploaded,
                    now,
                    change,
                }
            })
            .collect()
    }

    /// The rules of [`Self::active`] that the server runs in another form
    /// than `rules` (the rules on disk) say.
    pub fn stale(&self, rules: &[Rule]) -> Vec<StaleServerRule> {
        self.active_now(rules)
            .iter()
            .filter_map(ActiveRule::stale)
            .collect()
    }

    /// Whether `rule` (its form on disk) ran, or may have run, on the server
    /// for a message it delivered at `delivered` (Unix seconds; `None` = not
    /// known, taken as just now). The arrival rules leave such a rule out,
    /// whatever its form is now; a rule under another id counts when it does
    /// the same.
    pub fn ran_at(&self, rule: &UploadedRule, delivered: Option<i64>) -> bool {
        let (first, last) = delivered.map_or((i64::MAX, i64::MAX), |at| {
            (
                at.saturating_sub(SIEVE_CLOCK_SLACK_SECS),
                at.saturating_add(SIEVE_CLOCK_SLACK_SECS),
            )
        });
        self.0.iter().enumerate().any(|(index, script)| {
            // Active until the next confirmed script; an unconfirmed one may
            // not have replaced it.
            let until = self.0[index + 1..]
                .iter()
                .find(|s| s.confirmed)
                .map_or(i64::MAX, |s| s.from);
            script.from <= last
                && until >= first
                && script
                    .rules
                    .iter()
                    .any(|r| r.id == rule.id || r.same_form(rule))
        })
    }

    /// An upload of a script with `rules` to `place` starts at `now`: until
    /// its answer is known the script may be active. A further attempt joins
    /// an unconfirmed one.
    pub(crate) fn start(&mut self, rules: Vec<UploadedRule>, place: &SieveLocation, now: i64) {
        if let Some(open) = self.0.last_mut().filter(|s| !s.confirmed) {
            for rule in rules {
                if !open.rules.contains(&rule) {
                    open.rules.push(rule);
                }
            }
            if !open.places.contains(place) {
                open.places.push(place.clone());
            }
            return;
        }
        self.push(SieveScript {
            from: now,
            confirmed: false,
            rules,
            places: vec![place.clone()],
        });
    }

    /// The unconfirmed upload did not change the server's script. Earlier
    /// ones that a confirmed script followed stay: they may have handled
    /// mail delivered in between.
    pub(crate) fn drop_unconfirmed(&mut self) {
        if self.unconfirmed().is_some() {
            self.0.pop();
        }
    }

    /// Nail's script was removed from `place` (`None`: not one an upload
    /// recorded). Returns whether an unconfirmed upload may still have put it
    /// in another place.
    pub(crate) fn leave(&mut self, place: Option<&SieveLocation>) -> bool {
        self.0
            .last_mut()
            .filter(|s| !s.confirmed)
            .is_some_and(|open| {
                open.places.retain(|p| Some(p) != place);
                !open.places.is_empty()
            })
    }

    /// The server confirmed a script with `rules` at `now`.
    pub(crate) fn confirm(&mut self, rules: Vec<UploadedRule>, now: i64) {
        // An attempt that just started is this one, unless it joined an
        // earlier one with rules this script does not have: those may have
        // handled mail meanwhile.
        if self.unconfirmed().is_some_and(|s| {
            now.saturating_sub(s.from) <= SIEVE_CLOCK_SLACK_SECS
                && s.rules.iter().all(|r| rules.contains(r))
        }) {
            self.0.pop();
        }
        if self
            .0
            .last()
            .is_some_and(|s| s.confirmed && s.rules == rules)
        {
            return;
        }
        self.push(SieveScript {
            from: now,
            confirmed: true,
            rules,
            places: Vec::new(),
        });
    }

    fn push(&mut self, script: SieveScript) {
        self.0.push(script);
        if self.0.len() > MAX_SCRIPTS {
            // The oldest kept one stands for those before it.
            let from = self.0.remove(0).from;
            if let Some(oldest) = self.0.first_mut() {
                oldest.from = from;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use nail_api::testing::tag_rule;

    use super::*;

    fn rule(id: &str) -> Rule {
        tag_rule(id, id)
    }

    /// The ids and names of the stale rules, with what changed.
    fn stale(history: &SieveHistory, rules: &[Rule]) -> Vec<(String, String, StaleRuleChange)> {
        let stale = history.stale(rules).into_iter();
        stale
            .map(|s| (s.rule_id.to_string(), s.name, s.change))
            .collect()
    }

    fn uploaded(ids: &[&str]) -> Vec<UploadedRule> {
        ids.iter().map(|id| form(id)).collect()
    }

    fn form(id: &str) -> UploadedRule {
        (&rule(id)).into()
    }

    fn place(script_name: &str) -> SieveLocation {
        SieveLocation {
            host: "sieve.example.org".into(),
            port: 4190,
            tls: nail_api::accounts::TlsMode::Starttls,
            script_name: script_name.into(),
        }
    }

    #[test]
    fn changed_rules_are_named_with_what_changed() {
        let mut history = SieveHistory::default();
        assert_eq!(history.stale(&[rule("a")]), []);
        history.confirm(uploaded(&["a", "b", "c", "d"]), 1_000);
        // A new name, a new place in the file and a new order change nothing.
        let renamed = Rule {
            name: "New name".into(),
            source: None,
            ..rule("a")
        };
        let edited = Rule {
            actions: Vec::new(),
            ..rule("b")
        };
        let off = Rule {
            enabled: false,
            ..rule("c")
        };
        let named = stale(&history, &[off, edited, renamed]);
        assert_eq!(
            named,
            [
                ("b".into(), "Rule b".into(), StaleRuleChange::Edited),
                ("c".into(), "Rule c".into(), StaleRuleChange::Disabled),
                ("d".into(), "Rule d".into(), StaleRuleChange::Deleted),
            ]
        );
    }

    #[test]
    fn ids_from_before_the_digest_are_never_called_edited() {
        let old = UploadedRule {
            id: "a".into(),
            name: None,
            digest: None,
        };
        let mut history = SieveHistory::default();
        history.confirm(vec![old], 1_000);
        assert_eq!(history.stale(&[rule("a")]), []);
        let gone = history.stale(&[]).remove(0);
        assert_eq!(
            (gone.name.as_str(), gone.change),
            ("a", StaleRuleChange::Deleted)
        );
    }

    #[test]
    fn the_script_active_at_delivery_decides() {
        let mut history = SieveHistory::default();
        history.confirm(uploaded(&["a", "b"]), 10_000);
        history.confirm(uploaded(&["b", "c"]), 20_000);
        let ran = |rule: &str, at| history.ran_at(&form(rule), at);
        // Before the first script Nail ran every rule itself.
        assert!(!ran("a", Some(5_000)));
        // Delivered under the first script, fetched after the second upload:
        // the server ran `a`, and Nail has to run `c`.
        assert!(ran("a", Some(15_000)) && ran("b", Some(15_000)));
        assert!(!ran("c", Some(15_000)));
        assert!(!ran("a", Some(25_000)));
        assert!(ran("c", Some(25_000)));
        // Too close to the change to tell: both scripts count.
        assert!(ran("a", Some(20_060)) && ran("c", Some(19_940)));
        // No delivery time: now.
        assert!(!ran("a", None));
        assert!(ran("c", None));
        // Script removed: Nail runs everything again.
        history.confirm(Vec::new(), 30_000);
        assert!(!history.ran_at(&form("c"), Some(35_000)));
        assert_eq!(history.active(), []);
    }

    #[test]
    fn an_unconfirmed_upload_counts_beside_the_old_script() {
        let mut history = SieveHistory::default();
        history.confirm(uploaded(&["a"]), 10_000);
        history.start(uploaded(&["b"]), &place("a"), 20_000);
        history.start(uploaded(&["b", "c"]), &place("a"), 21_000);
        assert_eq!(history.active(), uploaded(&["a"]));
        assert_eq!(history.unconfirmed().unwrap().from, 20_000);
        for rule in ["a", "b", "c"] {
            assert!(history.ran_at(&form(rule), Some(25_000)), "{rule}");
        }
        let mut refused = history.clone();
        refused.drop_unconfirmed();
        assert!(!refused.ran_at(&form("b"), Some(25_000)));
        // Confirmed much later: mail delivered in between stays uncertain.
        history.confirm(uploaded(&["c"]), 30_000);
        assert!(history.ran_at(&form("b"), Some(25_000)));
        assert!(!history.ran_at(&form("b"), Some(35_000)));
        assert_eq!(history.unconfirmed(), None);
        // Also after a later upload was refused.
        history.start(uploaded(&["d"]), &place("a"), 35_500);
        history.drop_unconfirmed();
        history.drop_unconfirmed();
        assert!(!history.ran_at(&form("d"), Some(36_000)));
        assert!(history.ran_at(&form("b"), Some(25_000)));
        // Confirmed at once: the attempt is the script.
        history.start(uploaded(&["d"]), &place("a"), 40_000);
        history.confirm(uploaded(&["d"]), 40_001);
        assert_eq!(history.0.len(), 4);
    }

    /// A rule renamed by hand without an `id` has a new id, and the server
    /// still runs it: it acts once, and is no deleted rule.
    #[test]
    fn a_renamed_rule_with_a_new_id_is_the_same_rule() {
        let renamed = |by: &str, enabled| Rule {
            id: format!("{by}-new").into(),
            name: format!("New {by}"),
            enabled,
            ..rule(by)
        };
        let mut history = SieveHistory::default();
        history.confirm(uploaded(&["a", "b"]), 1_000);
        assert_eq!(history.stale(&[renamed("a", true), rule("b")]), []);
        assert!(history.ran_at(&(&renamed("a", true)).into(), None));
        // Its old name in use again for something else: that one was edited.
        let reused = Rule {
            id: "a".into(),
            ..rule("c")
        };
        let named = stale(&history, &[renamed("a", true), reused, renamed("b", false)]);
        assert_eq!(
            named,
            [
                ("a".into(), "Rule c".into(), StaleRuleChange::Edited),
                ("b-new".into(), "New b".into(), StaleRuleChange::Disabled),
            ]
        );
    }

    /// An attempt that joined an earlier lost one and is confirmed at once
    /// does not forget the earlier one's rules.
    #[test]
    fn a_confirmed_attempt_keeps_what_an_earlier_lost_one_ran() {
        let mut history = SieveHistory::default();
        history.confirm(uploaded(&["a"]), 0);
        history.start(uploaded(&["a", "b"]), &place("a"), 10_000);
        history.start(uploaded(&["a"]), &place("a"), 10_060);
        history.confirm(uploaded(&["a"]), 10_061);
        assert!(history.ran_at(&form("b"), Some(10_030)));
        assert!(!history.ran_at(&form("b"), Some(20_000)));
        assert_eq!(history.active(), uploaded(&["a"]));
    }

    #[test]
    fn a_lost_upload_knows_every_place_it_went_to() {
        let mut history = SieveHistory::default();
        history.start(uploaded(&["a"]), &place("a"), 1_000);
        history.start(uploaded(&["a"]), &place("b"), 2_000);
        history.start(uploaded(&["a"]), &place("b"), 3_000);
        assert_eq!(
            history.unconfirmed().unwrap().places,
            [place("a"), place("b")]
        );
        assert!(history.leave(Some(&place("a"))));
        assert!(!history.leave(Some(&place("b"))));
    }

    #[test]
    fn the_history_stays_short() {
        let mut history = SieveHistory::default();
        history.confirm(uploaded(&["a"]), 1_000);
        history.confirm(uploaded(&["a"]), 2_000);
        assert_eq!(history.0.len(), 1, "the same rules are one script");
        for n in 0..100_i64 {
            let id = format!("r{n}");
            history.confirm(uploaded(&[&id]), 10_000 + n * 1_000);
        }
        assert_eq!(history.0.len(), MAX_SCRIPTS);
        assert_eq!(history.0[0].from, 1_000);
    }
}
