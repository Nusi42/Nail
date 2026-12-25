//! Which rules an account's Sieve server ran, and when (ADR 0285).
//!
//! A message is handled by the script that was active when the server
//! **delivered** it, not by the one active when Nail fetches it. So the store
//! keeps the last scripts with the time each became active, and the arrival
//! rules leave out a rule that may have run on the server for the message at
//! hand ([`SieveHistory::ran_at`]). An upload whose answer never came is kept
//! as unconfirmed: its script may be active or not.

use nail_api::RuleId;
use nail_api::rules::Rule;
use nail_api::sieve::{StaleRuleChange, StaleServerRule};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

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
    /// How the rule on disk differs from this uploaded form; `None` when it
    /// does the same (a new name or place is no difference).
    fn stale(&self, rules: &[Rule]) -> Option<StaleServerRule> {
        let now = rules.iter().find(|r| r.id == self.id);
        let change = match now {
            None => StaleRuleChange::Deleted,
            Some(rule) if !rule.enabled => StaleRuleChange::Disabled,
            Some(rule)
                if self
                    .digest
                    .as_ref()
                    .is_some_and(|d| *d != rule_digest(rule)) =>
            {
                StaleRuleChange::Edited
            }
            Some(_) => return None,
        };
        Some(StaleServerRule {
            rule_id: self.id.clone(),
            name: now
                .map(|r| r.name.clone())
                .or_else(|| self.name.clone())
                .unwrap_or_else(|| self.id.to_string()),
            change,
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

    /// The rules of [`Self::active`] that the server runs in another form
    /// than `rules` (the rules on disk) say.
    pub fn stale(&self, rules: &[Rule]) -> Vec<StaleServerRule> {
        self.active()
            .iter()
            .filter_map(|r| r.stale(rules))
            .collect()
    }

    /// Whether `rule` ran, or may have run, on the server for a message it
    /// delivered at `delivered` (Unix seconds; `None` = not known, taken as
    /// just now). The arrival rules leave such a rule out, whatever its form
    /// on disk is now.
    pub fn ran_at(&self, rule: &RuleId, delivered: Option<i64>) -> bool {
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
            script.from <= last && until >= first && script.rules.iter().any(|r| r.id == *rule)
        })
    }

    /// An upload of a script with `rules` starts at `now`: until its answer
    /// is known the script may be active. A further attempt joins an
    /// unconfirmed one.
    pub(crate) fn start(&mut self, rules: Vec<UploadedRule>, now: i64) {
        if let Some(open) = self.0.last_mut().filter(|s| !s.confirmed) {
            for rule in rules {
                if !open.rules.iter().any(|r| r.id == rule.id) {
                    open.rules.push(rule);
                }
            }
            return;
        }
        self.push(SieveScript {
            from: now,
            confirmed: false,
            rules,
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

    /// The server confirmed a script with `rules` at `now`.
    pub(crate) fn confirm(&mut self, rules: Vec<UploadedRule>, now: i64) {
        // An attempt that just started is this one.
        if self
            .unconfirmed()
            .is_some_and(|s| now.saturating_sub(s.from) <= SIEVE_CLOCK_SLACK_SECS)
        {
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
    use nail_api::rules::{Condition, RuleAction, RuleTrigger};

    use super::*;

    fn rule(id: &str) -> Rule {
        Rule {
            id: id.into(),
            name: format!("Rule {id}"),
            enabled: true,
            triggers: vec![RuleTrigger::Arrival],
            scope: Vec::new(),
            conditions: Condition::always(),
            actions: vec![RuleAction::Stop],
            source: None,
        }
    }

    fn uploaded(ids: &[&str]) -> Vec<UploadedRule> {
        ids.iter().map(|id| (&rule(id)).into()).collect()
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
        let stale = history.stale(&[off, edited, renamed]);
        let named: Vec<(&str, &str, StaleRuleChange)> = stale
            .iter()
            .map(|s| (s.rule_id.as_str(), s.name.as_str(), s.change))
            .collect();
        assert_eq!(
            named,
            [
                ("b", "Rule b", StaleRuleChange::Edited),
                ("c", "Rule c", StaleRuleChange::Disabled),
                ("d", "Rule d", StaleRuleChange::Deleted),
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
        assert_eq!(old.stale(&[rule("a")]), None);
        let gone = old.stale(&[]).unwrap();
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
        let ran = |rule: &str, at| history.ran_at(&rule.into(), at);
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
        assert!(!history.ran_at(&"c".into(), Some(35_000)));
        assert_eq!(history.active(), []);
    }

    #[test]
    fn an_unconfirmed_upload_counts_beside_the_old_script() {
        let mut history = SieveHistory::default();
        history.confirm(uploaded(&["a"]), 10_000);
        history.start(uploaded(&["b"]), 20_000);
        history.start(uploaded(&["b", "c"]), 21_000);
        assert_eq!(history.active(), uploaded(&["a"]));
        assert_eq!(history.unconfirmed().unwrap().from, 20_000);
        for rule in ["a", "b", "c"] {
            assert!(history.ran_at(&rule.into(), Some(25_000)), "{rule}");
        }
        let mut refused = history.clone();
        refused.drop_unconfirmed();
        assert!(!refused.ran_at(&"b".into(), Some(25_000)));
        // Confirmed much later: mail delivered in between stays uncertain.
        history.confirm(uploaded(&["c"]), 30_000);
        assert!(history.ran_at(&"b".into(), Some(25_000)));
        assert!(!history.ran_at(&"b".into(), Some(35_000)));
        assert_eq!(history.unconfirmed(), None);
        // Also after a later upload was refused.
        history.start(uploaded(&["d"]), 35_500);
        history.drop_unconfirmed();
        history.drop_unconfirmed();
        assert!(!history.ran_at(&"d".into(), Some(36_000)));
        assert!(history.ran_at(&"b".into(), Some(25_000)));
        // Confirmed at once: the attempt is the script.
        history.start(uploaded(&["d"]), 40_000);
        history.confirm(uploaded(&["d"]), 40_001);
        assert_eq!(history.0.len(), 4);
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
