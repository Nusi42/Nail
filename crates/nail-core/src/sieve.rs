//! Server-side rules and vacation replies (ADR 0043 contract, ADR 0044
//! `nail-sieve`, wiring ADR 0048): `GetSieveStatus`, `SyncSieve`,
//! `PreviewSieveScript`, `GetVacation`, `UpdateVacation`, and the upload
//! task.
//!
//! * Every IMAP account with an enabled `sieve` node owns one script on
//!   its ManageSieve server. It is compiled from all of `rules.kdl` plus
//!   the account's vacation reply and uploaded by the upload task whenever
//!   an input changed: rules (saved or edited by hand), the vacation
//!   reply, the account settings, the folders — and at start-up. An upload
//!   is skipped while the inputs match the last successful upload.
//! * Uploading is not an operation-queue write: the user's write is the
//!   rule / vacation change (local first); the upload replays it to the
//!   server, retried after failures (`timing.reconnect_max`), visible as
//!   [`SieveState`].
//! * A rule that ran, or may have run, on the server for a message is left
//!   out by the arrival rules, whatever its form on disk is now (manual
//!   runs still work), so a rule never runs twice on a message. The store
//!   keeps which scripts the server ran and when (`sieve_state.history`,
//!   ADR 0285), across restarts and failed uploads. An upload is recorded
//!   before the first command that may change the server's script, so a
//!   lost answer or a crash leaves it known as unconfirmed.
//! * While the server still holds an older script, the status names the
//!   rules it runs in their old form (`stale_rules`).
//! * The store also keeps where the script was uploaded (host, port, TLS,
//!   script name). Switching ManageSieve off (or removing the node, or the
//!   account) removes Nail's script from that place and re-activates the
//!   user's previous one; a changed host, port or script name removes the
//!   script from the old place before uploading to the new one.
//! * Servers without the `date` extension get the vacation dates applied
//!   by Nail: the script is recompiled on the day the compiler names.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use nail_api::accounts::{AccountConfig, IncomingServer, ServerEndpoint};
use nail_api::rules::Rule;
use nail_api::sieve::{
    ManageSieveConfig, RulePlacement, RuleSieveStatus, SieveAccountStatus, SieveState,
    StaleRuleChange, VacationSettings,
};
use nail_api::{
    AccountId, ApiError, Event, FolderRole, LocalizedMessage, Request, Response, RuleId,
};
use nail_sieve::{
    CompileOptions, CompiledScript, FolderMap, FolderResolver, SieveAuth, SieveConfig, SieveError,
    SieveSession, reasons,
};
use nail_store::{SieveHistory, SieveLocation, SieveRecord, SieveUpload, UploadedRule};
use sha2::{Digest, Sha256};
use tokio::sync::Notify;

use crate::error::Result;
use crate::service::{Service, lock};

/// What the last successful upload of an account put on the server. Kept
/// in memory for the upload decisions of this run and in the store (an app
/// setting, [`uploaded_key`]) for the status after a restart (R8): an
/// account whose inputs did not change shows `in-sync` at once instead of
/// `pending` until the start-up upload.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Uploaded {
    /// Digest of the inputs it was compiled from ([`Inputs::digest`]).
    digest: String,
    /// Placement of every rule, as uploaded.
    rules: Vec<RuleSieveStatus>,
    /// Whether the script has an active vacation reply.
    vacation_active: bool,
    /// The day the script must be recompiled (vacation dates applied by
    /// Nail), `YYYY-MM-DD`.
    recompile_on: Option<String>,
}

/// The app setting that keeps an account's last [`Uploaded`] (`null` once
/// it no longer describes the server).
fn uploaded_key(account: &AccountId) -> String {
    format!("sieve.uploaded.{account}")
}

/// In-memory Sieve state of the core.
#[derive(Default)]
pub(crate) struct SieveCtl {
    uploaded: Mutex<HashMap<AccountId, Uploaded>>,
    /// Accounts whose upload runs now.
    uploading: Mutex<HashSet<AccountId>>,
    /// Accounts with a forced upload (`SyncSieve`) the upload task has not
    /// started yet. Kept apart from `uploading`: an earlier upload that
    /// ends meanwhile must not drop the request (R8: it did, and the
    /// forced upload never ran).
    forced: Mutex<HashSet<AccountId>>,
    /// Accounts whose ManageSieve service is missing (last attempt).
    unavailable: Mutex<HashSet<AccountId>>,
    /// Accounts waiting for the upload task (`None` entries: all).
    queued: Mutex<HashSet<AccountId>>,
    /// Accounts whose last attempt failed, with the time to retry.
    retry_at: Mutex<HashMap<AccountId, i64>>,
    wake: Notify,
}

impl SieveCtl {
    /// Asks for an upload even when the inputs did not change.
    fn force(&self, id: &AccountId) {
        lock(&self.uploaded).remove(id);
        lock(&self.retry_at).remove(id);
        lock(&self.forced).insert(id.clone());
    }

    /// Takes a forced upload's request (the upload starts now).
    fn take_forced(&self, id: &AccountId) -> bool {
        lock(&self.forced).remove(id)
    }

    /// Whether an upload runs or a forced one waits.
    fn busy(&self, id: &AccountId) -> bool {
        lock(&self.uploading).contains(id) || lock(&self.forced).contains(id)
    }

    /// Starts an upload.
    fn start(&self, id: &AccountId) {
        lock(&self.uploading).insert(id.clone());
    }

    /// Ends an upload (a forced one asked for meanwhile still waits).
    fn finish(&self, id: &AccountId) {
        lock(&self.uploading).remove(id);
    }
}

/// Handles one of this module's requests.
pub(crate) async fn handle(service: &Service, request: Request) -> Result<Response> {
    Ok(match request {
        Request::GetSieveStatus { account_id } => {
            let config = service.inner.accounts.config();
            let accounts: Vec<AccountConfig> = match account_id {
                Some(id) => vec![imap_account(&config, &id)?.clone()],
                None => config
                    .accounts
                    .iter()
                    .filter(|a| a.sieve.is_some())
                    .cloned()
                    .collect(),
            };
            let mut statuses = Vec::with_capacity(accounts.len());
            for account in accounts {
                statuses.push(service.sieve_status(&account).await?);
            }
            Response::SieveStatus { accounts: statuses }
        }
        Request::SyncSieve { account_id } => {
            let config = service.inner.accounts.config();
            let account = sieve_account(&config, &account_id)?.clone();
            if !sieve_enabled(&account) {
                return Err(ApiError::unsupported(format!(
                    "ManageSieve is switched off for account {account_id}"
                ))
                .into());
            }
            // Forced: also when the inputs did not change.
            service.forget_sieve_upload(&account_id).await;
            service.inner.sieve.force(&account_id);
            // Read before the upload task wakes: a fast upload could end
            // first, and the answer would not say `uploading`.
            let status = service.sieve_status(&account).await;
            service.queue_sieve(Some(&account_id));
            service.broadcast(Event::SieveStatusChanged {
                account_id: account_id.clone(),
            });
            Response::SieveStatus {
                accounts: vec![status?],
            }
        }
        Request::PreviewSieveScript { account_id } => {
            let config = service.inner.accounts.config();
            let account = sieve_account(&config, &account_id)?.clone();
            let compiled = service.compile_sieve(&account).await?.1;
            Response::SieveScript {
                account_id,
                script: compiled.script,
                rules: compiled.rules,
            }
        }
        Request::GetVacation { account_id } => {
            // M3c: an Exchange account's automatic replies.
            if crate::exchange::exchange_account(service, &account_id).is_ok() {
                return Ok(Response::Vacation {
                    settings: crate::exchange::settings::vacation(service, &account_id).await?,
                    account_id,
                });
            }
            let config = service.inner.accounts.config();
            imap_account(&config, &account_id)?;
            let id = account_id.clone();
            let record = service.store().call(move |s| s.sieve_record(&id)).await?;
            Response::Vacation {
                account_id,
                settings: record.vacation,
            }
        }
        Request::UpdateVacation {
            account_id,
            settings,
        } => {
            if crate::exchange::exchange_account(service, &account_id).is_ok() {
                check_vacation(&settings)?;
                crate::exchange::settings::set_vacation(service, &account_id, &settings).await?;
                return Ok(Response::Vacation {
                    settings: crate::exchange::settings::vacation(service, &account_id).await?,
                    account_id,
                });
            }
            let config = service.inner.accounts.config();
            sieve_account(&config, &account_id)?;
            check_vacation(&settings)?;
            let (id, saved) = (account_id.clone(), settings.clone());
            service
                .store()
                .call(move |s| s.set_vacation(&id, &saved))
                .await?;
            service.queue_sieve(Some(&account_id));
            service.broadcast(Event::SieveStatusChanged {
                account_id: account_id.clone(),
            });
            Response::Vacation {
                account_id,
                settings,
            }
        }
        other => {
            return Err(ApiError::internal(format!(
                "{} is not a Sieve request",
                other.wire_type()
            ))
            .into());
        }
    })
}

/// A configured IMAP account (`not_found` / `unsupported` otherwise).
fn imap_account<'a>(
    config: &'a nail_api::AccountsConfig,
    id: &AccountId,
) -> Result<&'a AccountConfig> {
    let account = config
        .account(id)
        .ok_or_else(|| ApiError::not_found(format!("account {id}")))?;
    if !matches!(account.incoming, IncomingServer::Imap { .. }) {
        return Err(ApiError::unsupported(format!(
            "account {id} is not an IMAP account; Sieve needs IMAP"
        ))
        .into());
    }
    Ok(account)
}

/// An IMAP account with a `sieve` node (`unsupported` otherwise).
fn sieve_account<'a>(
    config: &'a nail_api::AccountsConfig,
    id: &AccountId,
) -> Result<&'a AccountConfig> {
    let account = imap_account(config, id)?;
    if account.sieve.is_none() {
        return Err(ApiError::unsupported(format!(
            "account {id} has no ManageSieve settings (`sieve` in accounts.kdl)"
        ))
        .into());
    }
    Ok(account)
}

/// Whether an account uploads a script.
fn sieve_enabled(account: &AccountConfig) -> bool {
    account.enabled
        && matches!(account.incoming, IncomingServer::Imap { .. })
        && account
            .sieve
            .as_ref()
            .is_some_and(ManageSieveConfig::is_enabled)
}

/// Refuses vacation settings with an issue (the first one named).
fn check_vacation(settings: &VacationSettings) -> Result<()> {
    match settings.issues().first() {
        Some(issue) => Err(ApiError::invalid_localized(
            format!("invalid vacation settings ({})", issue.message_id()),
            issue.message_id(),
        )
        .into()),
        None => Ok(()),
    }
}

/// The account's IMAP server.
fn imap_server(account: &AccountConfig) -> Option<&ServerEndpoint> {
    match &account.incoming {
        IncomingServer::Imap { server, .. } => Some(server),
        IncomingServer::Pop3 { .. }
        | IncomingServer::Gmail { .. }
        | IncomingServer::Exchange { .. } => None,
    }
}

/// Mailbox names from the account's stored folders: paths to the stored
/// folder with that path (the server's own spelling), else `map` (roles to
/// the folder that has them, other paths with `/` as the delimiter).
struct StoreFolders {
    paths: HashSet<String>,
    map: FolderMap,
}

impl FolderResolver for StoreFolders {
    fn mailbox(&self, folder: &nail_api::rules::FolderRef) -> Option<String> {
        match folder {
            nail_api::rules::FolderRef::Path { path, .. } if self.paths.contains(path) => {
                Some(path.clone())
            }
            other => self.map.mailbox(other),
        }
    }
}

/// Everything a script is compiled from.
struct Inputs {
    rules: Vec<Rule>,
    vacation: VacationSettings,
    folders: StoreFolders,
    aliases: Vec<AccountId>,
    own_addresses: Vec<String>,
    utc_offset_minutes: i32,
    today: String,
    endpoint: ServerEndpoint,
    script_name: String,
}

impl Inputs {
    fn options(&self, account: &AccountId, extensions: Vec<String>) -> CompileOptions<'_> {
        CompileOptions {
            account_id: account.clone(),
            account_aliases: self.aliases.clone(),
            extensions,
            folders: &self.folders,
            own_addresses: self.own_addresses.clone(),
            utc_offset_minutes: self.utc_offset_minutes,
            today: Some(self.today.clone()),
            max_redirects: None,
            previous_active: None,
        }
    }

    /// Where the script goes.
    fn place(&self) -> SieveLocation {
        SieveLocation {
            host: self.endpoint.host.clone(),
            port: self.endpoint.port,
            tls: self.endpoint.tls,
            script_name: self.script_name.clone(),
        }
    }

    /// The rules of `compiled` that run on the server, as uploaded.
    fn uploaded_rules(&self, compiled: &CompiledScript) -> Vec<UploadedRule> {
        let placed = compiled.server_rules();
        self.rules
            .iter()
            .filter(|r| placed.contains(&r.id.as_str()))
            .map(UploadedRule::from)
            .collect()
    }

    /// A digest of the inputs: an upload is due when it changes.
    fn digest(&self) -> String {
        let mut hash = Sha256::new();
        for part in [
            serde_json::to_string(&self.rules).unwrap_or_default(),
            serde_json::to_string(&self.vacation).unwrap_or_default(),
            format!("{:?}", sorted(&self.folders.map.roles)),
            format!("{:?}", {
                let mut p: Vec<&String> = self.folders.paths.iter().collect();
                p.sort();
                p
            }),
            format!("{:?}", self.aliases),
            format!("{:?}", self.own_addresses),
            format!("{:?}", self.endpoint),
            self.script_name.clone(),
        ] {
            hash.update(part.as_bytes());
            hash.update([0]);
        }
        hex::encode(hash.finalize())
    }
}

fn sorted(roles: &HashMap<FolderRole, String>) -> Vec<(String, &String)> {
    let mut out: Vec<(String, &String)> =
        roles.iter().map(|(r, n)| (format!("{r:?}"), n)).collect();
    out.sort();
    out
}

/// The rules an account's server runs on arriving mail.
pub(crate) enum ServerRules {
    /// Exchange inbox rules placed now.
    Placed(Vec<RuleId>),
    /// The Sieve scripts of an IMAP account (none for other accounts).
    Scripts(SieveHistory),
    /// They cannot be read: any rule may have run.
    Unknown,
}

impl ServerRules {
    /// Whether `rule` (its form on disk) ran, or may have run, on the
    /// server for a message delivered at `delivered` (Unix seconds; `None` =
    /// not known).
    pub(crate) fn ran(&self, rule: &UploadedRule, delivered: Option<i64>) -> bool {
        match self {
            Self::Placed(rules) => rules.contains(&rule.id),
            Self::Scripts(history) => history.ran_at(rule, delivered),
            Self::Unknown => true,
        }
    }
}

/// Where every rule runs while the server's last confirmed script is an
/// older one: `compiled` (what the next upload would place) with the rules
/// the server runs, in whatever form, placed there. An upload that is still
/// due does not stop them, and Nail does not run them. The rows are in the
/// order of `rules` (the rules on disk); a deleted rule has none.
fn active_placements(
    mut compiled: Vec<RuleSieveStatus>,
    history: &SieveHistory,
    rules: &[Rule],
) -> Vec<RuleSieveStatus> {
    let active = history.active_now(rules);
    rules
        .iter()
        .filter_map(|rule| {
            let next = compiled.iter().position(|r| r.rule_id == rule.id);
            let next = next.map(|at| compiled.remove(at));
            let Some(running) = active.iter().find(|a| a.now == Some(rule)) else {
                return next;
            };
            let reason = match running.change {
                Some(StaleRuleChange::Edited) => Some(reasons::STALE_EDITED),
                Some(StaleRuleChange::Disabled) => Some(reasons::STALE_DISABLED),
                Some(StaleRuleChange::Deleted) | None => None,
            };
            Some(RuleSieveStatus {
                rule_id: rule.id.clone(),
                placement: RulePlacement::Server,
                reasons: reason.map(LocalizedMessage::new).into_iter().collect(),
            })
        })
        .collect()
}

/// Whether the server answered and refused: its active script is the one
/// from before the command. After any other error (connection lost,
/// timeout) that is not known.
fn refused(err: &SieveError) -> bool {
    matches!(
        err,
        SieveError::ScriptRejected(_)
            | SieveError::Quota(_)
            | SieveError::TryLater(_)
            | SieveError::Refused { .. }
            | SieveError::NotManaged(_)
    )
}

impl Service {
    /// Marks accounts for the upload task (`None`: every account).
    pub(crate) fn queue_sieve(&self, account: Option<&AccountId>) {
        let config = self.inner.accounts.config();
        {
            let mut queued = lock(&self.inner.sieve.queued);
            for a in &config.accounts {
                if matches!(a.incoming, IncomingServer::Imap { .. })
                    && account.is_none_or(|id| id == &a.id)
                {
                    queued.insert(a.id.clone());
                }
            }
        }
        self.inner.sieve.wake.notify_one();
        // M3c: Exchange accounts place rules as inbox rules.
        if tokio::runtime::Handle::try_current().is_ok() {
            crate::exchange::settings::queue_rules(self, account);
        }
    }

    /// What an account's server does with arriving mail by itself (the
    /// arrival rules leave that out).
    pub(crate) async fn server_rules(&self, account: &AccountId) -> ServerRules {
        // M3c: rules placed as Exchange inbox rules.
        if crate::exchange::exchange_account(self, account).is_ok() {
            return ServerRules::Placed(
                crate::exchange::settings::placed_rules(self, account).await,
            );
        }
        let id = account.clone();
        match self.store().call(move |s| s.sieve_record(&id)).await {
            Ok(record) => ServerRules::Scripts(record.history),
            Err(err) => {
                tracing::warn!(%account, %err, "cannot read the Sieve state; no arrival rule runs");
                ServerRules::Unknown
            }
        }
    }

    /// Loads the compile inputs of an account.
    async fn sieve_inputs(&self, account: &AccountConfig) -> Result<(Inputs, SieveRecord)> {
        let server = imap_server(account)
            .ok_or_else(|| ApiError::unsupported("Sieve needs an IMAP account"))?;
        let sieve = account.sieve.clone().unwrap_or_default();
        let config = self.inner.accounts.config();
        let id = account.id.clone();
        let (folders, record) = self
            .store()
            .call(move |s| Ok((s.list_folders(&id)?, s.sieve_record(&id)?)))
            .await?;
        let mut roles = HashMap::new();
        let mut paths = HashSet::new();
        for folder in folders {
            if folder.role != FolderRole::Other && folder.role != FolderRole::Inbox {
                roles
                    .entry(folder.role)
                    .or_insert_with(|| folder.path.clone());
            }
            paths.insert(folder.path);
        }
        let mut aliases: Vec<AccountId> = config
            .virtual_accounts
            .iter()
            .filter(|v| v.members.contains(&account.id))
            .map(|v| v.id.clone())
            .collect();
        aliases.push(AccountId::all());
        let mut own_addresses = vec![account.email.clone()];
        for identity in &account.identities {
            if !own_addresses
                .iter()
                .any(|a| a.eq_ignore_ascii_case(&identity.email))
            {
                own_addresses.push(identity.email.clone());
            }
        }
        let local = nail_triage::Clock::now(&*self.inner.clock).with_timezone(&chrono::Local);
        Ok((
            Inputs {
                rules: self.inner.rules.rules(),
                vacation: record.vacation.clone(),
                folders: StoreFolders {
                    paths,
                    map: FolderMap {
                        roles,
                        delimiter: None,
                    },
                },
                aliases,
                own_addresses,
                utc_offset_minutes: local.offset().local_minus_utc() / 60,
                today: local.format("%Y-%m-%d").to_string(),
                endpoint: sieve.endpoint(server),
                script_name: sieve.effective_script_name().to_owned(),
            },
            record,
        ))
    }

    /// Compiles an account's script against the extensions last seen on
    /// its server (the common ones before the first connection).
    async fn compile_sieve(&self, account: &AccountConfig) -> Result<(Inputs, CompiledScript)> {
        let (inputs, record) = self.sieve_inputs(account).await?;
        let extensions = if record.extensions.is_empty() {
            nail_sieve::COMMON_EXTENSIONS
                .iter()
                .map(|e| (*e).to_owned())
                .collect()
        } else {
            record.extensions.clone()
        };
        let compiled = nail_sieve::compile(
            &inputs.rules,
            &inputs.vacation,
            &inputs.options(&account.id, extensions),
        );
        Ok((inputs, compiled))
    }

    /// The Sieve state of an account.
    async fn sieve_status(&self, account: &AccountConfig) -> Result<SieveAccountStatus> {
        let (inputs, compiled) = if matches!(account.incoming, IncomingServer::Imap { .. }) {
            let (inputs, compiled) = self.compile_sieve(account).await?;
            (Some(inputs), Some(compiled))
        } else {
            (None, None)
        };
        let id = account.id.clone();
        let record = self.store().call(move |s| s.sieve_record(&id)).await?;
        let history = record.history.clone();
        let mut status = account_status(account, record);
        let uploaded = self.last_sieve_upload(&account.id).await;
        let current = match (&inputs, &uploaded) {
            (Some(inputs), Some(uploaded)) => uploaded.digest == inputs.digest(),
            _ => false,
        };
        if self.inner.sieve.busy(&account.id) {
            status.state = SieveState::Uploading;
        } else if status.state != SieveState::Disabled
            && lock(&self.inner.sieve.unavailable).contains(&account.id)
        {
            status.state = SieveState::Unavailable;
        } else if status.state == SieveState::InSync && !current {
            status.state = SieveState::Pending;
        }
        status.vacation_active = status.state == SieveState::InSync
            && uploaded.as_ref().is_some_and(|u| u.vacation_active);
        status.rules = match (status.state, uploaded) {
            (SieveState::InSync, Some(uploaded)) => uploaded.rules,
            (state, _) => {
                let mut rules = compiled.map(|c| c.rules).unwrap_or_default();
                let reason = match state {
                    SieveState::Disabled => reasons::SIEVE_OFF,
                    SieveState::Unavailable => reasons::UNAVAILABLE,
                    _ => reasons::PENDING,
                };
                nail_sieve::demote_server_rules(&mut rules, reason);
                match &inputs {
                    Some(inputs) => active_placements(rules, &history, &inputs.rules),
                    None => rules,
                }
            }
        };
        if status.state != SieveState::InSync
            && let Some(inputs) = &inputs
        {
            status.stale_rules = history.stale(&inputs.rules);
        }
        Ok(status)
    }

    /// Uploads (or removes) one account's script when needed. Returns
    /// whether the server was contacted.
    async fn sync_sieve_account(&self, account: &AccountConfig) -> bool {
        let id = account.id.clone();
        if !sieve_enabled(account) {
            self.inner.sieve.take_forced(&id);
            let recorded = {
                let lookup = id.clone();
                self.store()
                    .call(move |s| s.sieve_record(&lookup))
                    .await
                    .ok()
            };
            self.forget_sieve_upload(&id).await;
            let places = recorded.map(|r| r.places()).unwrap_or_default();
            if !places.is_empty() && account.enabled {
                if !self.remove_sieve_scripts(account, places).await {
                    let retry = self.triage_now()
                        + i64::try_from(self.inner.timing.reconnect_max.as_secs()).unwrap_or(300);
                    lock(&self.inner.sieve.retry_at).insert(id, retry);
                }
                return true;
            }
            return false;
        }
        let (inputs, record) = match self.sieve_inputs(account).await {
            Ok(loaded) => loaded,
            Err(err) => {
                tracing::warn!(account = %id, %err, "cannot prepare the Sieve script");
                self.inner.sieve.take_forced(&id);
                return false;
            }
        };
        let here = inputs.place();
        let digest = inputs.digest();
        let forced = self.inner.sieve.take_forced(&id);
        let unchanged = lock(&self.inner.sieve.uploaded)
            .get(&id)
            .is_some_and(|u| u.digest == digest);
        let today = inputs.today.clone();
        let recompile_due = lock(&self.inner.sieve.uploaded)
            .get(&id)
            .and_then(|u| u.recompile_on.clone())
            .is_some_and(|day| day <= today);
        if unchanged && !forced && !recompile_due {
            return false;
        }
        self.inner.sieve.start(&id);
        self.broadcast(Event::SieveStatusChanged {
            account_id: id.clone(),
        });
        // A place that holds Nail's script has the service, also while it
        // refuses connections.
        let (holding, old): (Vec<_>, Vec<_>) = record
            .places()
            .into_iter()
            .flatten()
            .partition(|place| *place == here);
        let holds_script = !holding.is_empty();
        // The host, port or script name changed since the last upload:
        // Nail's script leaves the old place first (best effort; an old
        // server that is gone for good must not block the new one).
        if !old.is_empty() {
            tracing::info!(account = %id, ?old, new = ?here, "the Sieve script moves");
            let old = old.into_iter().map(Some).collect();
            self.remove_sieve_scripts(account, old).await;
        }
        let outcome = self.upload_sieve(account, &inputs).await;
        let now = self.triage_now();
        match outcome {
            Ok(report) => {
                lock(&self.inner.sieve.unavailable).remove(&id);
                lock(&self.inner.sieve.retry_at).remove(&id);
                tracing::info!(
                    account = %id,
                    server_rules = report.compiled.server_rules().len(),
                    activated = report.activated,
                    "Sieve script uploaded"
                );
                let (script, extensions, others) = (
                    report.compiled.script.clone(),
                    report.extensions.clone(),
                    report.other_scripts.clone(),
                );
                let server_rules = inputs.uploaded_rules(&report.compiled);
                let account_id = id.clone();
                if let Err(err) = self
                    .store()
                    .call(move |s| {
                        s.record_sieve_upload(
                            &account_id,
                            &SieveUpload {
                                script: &script,
                                extensions: &extensions,
                                other_scripts: &others,
                                location: &here,
                                server_rules: &server_rules,
                                now,
                            },
                        )
                    })
                    .await
                {
                    tracing::warn!(%err, "cannot record the Sieve upload");
                }
                self.remember_sieve_upload(
                    &id,
                    Uploaded {
                        digest,
                        rules: report.compiled.rules.clone(),
                        vacation_active: report.compiled.vacation.in_script(),
                        recompile_on: report.compiled.vacation.recompile_on.clone(),
                    },
                )
                .await;
            }
            Err(err) => {
                tracing::warn!(account = %id, %err, "Sieve upload failed");
                let unavailable = err.is_unavailable() && !holds_script;
                if unavailable {
                    lock(&self.inner.sieve.unavailable).insert(id.clone());
                } else {
                    lock(&self.inner.sieve.unavailable).remove(&id);
                }
                self.forget_sieve_upload(&id).await;
                let retry =
                    now + i64::try_from(self.inner.timing.reconnect_max.as_secs()).unwrap_or(300);
                lock(&self.inner.sieve.retry_at).insert(id.clone(), retry);
                let api = ApiError::from(nail_api::engine::EngineError::from(err));
                let account_id = id.clone();
                if let Err(err) = self
                    .store()
                    .call(move |s| s.record_sieve_error(&account_id, Some(&api)))
                    .await
                {
                    tracing::warn!(%err, "cannot record the Sieve failure");
                }
            }
        }
        // Only now: until the outcome is recorded, the status would call
        // the account `pending`.
        self.inner.sieve.finish(&id);
        self.broadcast(Event::SieveStatusChanged { account_id: id });
        true
    }

    /// Logs in to an account's ManageSieve server (a rejected OAuth2
    /// token is refreshed once).
    async fn sieve_login(
        &self,
        account: &AccountConfig,
        endpoint: &ServerEndpoint,
    ) -> std::result::Result<SieveSession, SieveError> {
        let server = imap_server(account)
            .ok_or_else(|| SieveError::NotManageSieve("not an IMAP account".to_owned()))?;
        let auth = SieveAuth::from_config(
            &account.id,
            &server.auth,
            std::sync::Arc::clone(&self.inner.secrets),
            self.inner.tokens.clone(),
        )
        .map_err(|e| SieveError::AuthUnsupported(e.message))?;
        let config = SieveConfig::from_endpoint(endpoint).with_tap(self.account_tap(&account.id));
        let credentials = auth
            .credentials(false)
            .await
            .map_err(|e| SieveError::AuthFailed(e.message))?;
        match SieveSession::login(&config, &credentials).await {
            Err(SieveError::AuthFailed(reason))
                if matches!(credentials, nail_sieve::SieveCredentials::OAuth2 { .. }) =>
            {
                tracing::info!(%reason, "ManageSieve rejected the access token; refreshing it once");
                let credentials = auth
                    .credentials(true)
                    .await
                    .map_err(|e| SieveError::AuthFailed(e.message))?;
                SieveSession::login(&config, &credentials).await
            }
            other => other,
        }
    }

    async fn upload_sieve(
        &self,
        account: &AccountConfig,
        inputs: &Inputs,
    ) -> std::result::Result<nail_sieve::UploadReport, SieveError> {
        let mut session = self.sieve_login(account, &inputs.endpoint).await?;
        let report = self
            .upload_in_session(&mut session, &account.id, inputs)
            .await;
        if let Err(err) = session.logout().await {
            tracing::debug!(%err, "ManageSieve logout failed");
        }
        report
    }

    /// The upload of a logged-in session, recorded as unconfirmed before
    /// it starts (the caller confirms it) and forgotten when the server is
    /// known to still run the script from before.
    async fn upload_in_session(
        &self,
        session: &mut SieveSession,
        account: &AccountId,
        inputs: &Inputs,
    ) -> std::result::Result<nail_sieve::UploadReport, SieveError> {
        let earlier = self.settle_unconfirmed(session, account, inputs).await?;
        // What the server's own extensions let it run (as `upload` compiles).
        let mut options = inputs.options(account, session.capabilities().extensions.clone());
        options.max_redirects = session.capabilities().max_redirects;
        let compiled = nail_sieve::compile(&inputs.rules, &inputs.vacation, &options);
        // A script the server refuses is never recorded as possibly active:
        // the rules new in it go on running in Nail during every retry.
        session.check_script(&compiled.script).await?;
        let (id, rules, place, now) = (
            account.clone(),
            inputs.uploaded_rules(&compiled),
            inputs.place(),
            self.triage_now(),
        );
        // Not recorded, not sent: a lost answer would go unnoticed.
        self.store()
            .call(move |s| s.start_sieve_upload(&id, &rules, &place, now))
            .await
            .map_err(|err| SieveError::Io(err.to_string()))?;
        let report = nail_sieve::upload(
            session,
            &inputs.script_name,
            &inputs.rules,
            &inputs.vacation,
            inputs.options(account, Vec::new()),
        )
        .await;
        // An earlier upload that may be active stays recorded.
        if !earlier && report.as_ref().is_err_and(refused) {
            self.drop_unconfirmed(account).await?;
        }
        report
    }

    /// Looks up whether an earlier upload without an answer took effect.
    /// Returns whether it still may have.
    async fn settle_unconfirmed(
        &self,
        session: &mut SieveSession,
        account: &AccountId,
        inputs: &Inputs,
    ) -> std::result::Result<bool, SieveError> {
        let id = account.clone();
        let record = self
            .store()
            .call(move |s| s.sieve_record(&id))
            .await
            .map_err(|err| SieveError::Io(err.to_string()))?;
        let Some(open) = record.history.unconfirmed() else {
            return Ok(false);
        };
        // It may also be on a server that cannot be asked here.
        if open.places != [inputs.place()] {
            return Ok(true);
        }
        let active = session.list_scripts().await?.into_iter().find(|s| s.active);
        let before = match active {
            Some(script) if script.name == inputs.script_name => {
                let content = session.get_script(&script.name).await?;
                record.script_hash == Some(nail_sieve::script_hash(&content))
            }
            _ => true,
        };
        if before {
            self.drop_unconfirmed(account).await?;
        }
        Ok(!before)
    }

    /// Forgets an upload that did not change the server's script.
    async fn drop_unconfirmed(&self, account: &AccountId) -> std::result::Result<(), SieveError> {
        let id = account.clone();
        self.store()
            .call(move |s| s.drop_sieve_upload(&id))
            .await
            .map_err(|err| SieveError::Io(err.to_string()))
    }

    /// Removes Nail's script from every one of `places`
    /// ([`SieveRecord::places`]). Returns whether it is gone from all.
    async fn remove_sieve_scripts(
        &self,
        account: &AccountConfig,
        places: Vec<Option<SieveLocation>>,
    ) -> bool {
        let mut gone = true;
        for place in places {
            gone &= self.remove_sieve_script(account, place).await;
        }
        gone
    }

    /// Removes Nail's script from where it was uploaded (`location`, as
    /// recorded; the current settings for uploads recorded before schema
    /// v8). Returns whether it is gone.
    async fn remove_sieve_script(
        &self,
        account: &AccountConfig,
        location: Option<SieveLocation>,
    ) -> bool {
        let Some(server) = imap_server(account) else {
            return false;
        };
        let (endpoint, script_name) = if let Some(at) = location.clone() {
            (
                ServerEndpoint {
                    host: at.host,
                    port: at.port,
                    tls: at.tls,
                    auth: server.auth.clone(),
                },
                at.script_name,
            )
        } else {
            let sieve = account.sieve.clone().unwrap_or_default();
            (
                sieve.endpoint(server),
                sieve.effective_script_name().to_owned(),
            )
        };
        let result = async {
            let mut session = self.sieve_login(account, &endpoint).await?;
            let restored = nail_sieve::remove(&mut session, &script_name).await;
            drop(session.logout().await);
            match restored {
                // The script of that name is the user's: Nail's is not there.
                Err(SieveError::NotManaged(_)) => Ok(None),
                other => other,
            }
        }
        .await;
        let removed = match result {
            Ok(restored) => {
                tracing::info!(account = %account.id, ?restored, "Sieve script removed");
                let (id, now) = (account.id.clone(), self.triage_now());
                if let Err(err) = self
                    .store()
                    .call(move |s| s.clear_sieve_upload(&id, location.as_ref(), now))
                    .await
                {
                    tracing::warn!(%err, "cannot record the removed Sieve script");
                }
                true
            }
            Err(err) => {
                tracing::warn!(account = %account.id, %err, "cannot remove the Sieve script");
                false
            }
        };
        self.broadcast(Event::SieveStatusChanged {
            account_id: account.id.clone(),
        });
        removed
    }

    /// Before an account is deleted: removes Nail's script from its server
    /// (bounded; a failure is logged and does not stop the deletion).
    pub(crate) async fn remove_sieve_before_delete(&self, account: &AccountConfig) {
        if !matches!(account.incoming, IncomingServer::Imap { .. }) {
            return;
        }
        let id = account.id.clone();
        let Ok(record) = self.store().call(move |s| s.sieve_record(&id)).await else {
            return;
        };
        let places = record.places();
        if places.is_empty() {
            return;
        }
        let limit = std::time::Duration::from_secs(20);
        if tokio::time::timeout(limit, self.remove_sieve_scripts(account, places))
            .await
            .is_err()
        {
            tracing::warn!(account = %account.id, "removing the Sieve script timed out");
        }
        self.forget_sieve_upload(&account.id).await;
    }

    /// The last upload of an account: this run's, else the one kept in the
    /// store (the status right after a restart).
    async fn last_sieve_upload(&self, id: &AccountId) -> Option<Uploaded> {
        if let Some(uploaded) = lock(&self.inner.sieve.uploaded).get(id).cloned() {
            return Some(uploaded);
        }
        let key = uploaded_key(id);
        self.store()
            .call(move |s| s.setting::<Option<Uploaded>>(&key))
            .await
            .inspect_err(|err| tracing::debug!(%err, "cannot read the last Sieve upload"))
            .ok()
            .flatten()
            .flatten()
    }

    /// Records a successful upload (memory and store).
    async fn remember_sieve_upload(&self, id: &AccountId, uploaded: Uploaded) {
        lock(&self.inner.sieve.uploaded).insert(id.clone(), uploaded.clone());
        self.keep_sieve_upload(id, Some(uploaded)).await;
    }

    /// Forgets the last upload (memory and store): it no longer describes
    /// the server.
    async fn forget_sieve_upload(&self, id: &AccountId) {
        lock(&self.inner.sieve.uploaded).remove(id);
        self.keep_sieve_upload(id, None).await;
    }

    async fn keep_sieve_upload(&self, id: &AccountId, uploaded: Option<Uploaded>) {
        let key = uploaded_key(id);
        if let Err(err) = self
            .store()
            .call(move |s| s.set_setting(&key, &uploaded))
            .await
        {
            tracing::warn!(%err, "cannot keep the Sieve upload");
        }
    }
}

/// The upload task: uploads queued accounts, retries failures, and
/// recompiles vacation scripts on their day.
pub(crate) async fn run_sieve(service: Service) {
    service.queue_sieve(None);
    let tick = std::time::Duration::from_mins(1).min(service.inner.timing.reconnect_max);
    loop {
        let now = service.triage_now();
        let mut due: HashSet<AccountId> = std::mem::take(&mut *lock(&service.inner.sieve.queued));
        {
            let mut retry = lock(&service.inner.sieve.retry_at);
            let ready: Vec<AccountId> = retry
                .iter()
                .filter(|(_, at)| **at <= now)
                .map(|(id, _)| id.clone())
                .collect();
            for id in ready {
                retry.remove(&id);
                due.insert(id);
            }
        }
        // Vacation dates applied by Nail: recompile on the named day.
        let today = nail_triage::Clock::now(&*service.inner.clock)
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d")
            .to_string();
        for (id, uploaded) in lock(&service.inner.sieve.uploaded).iter() {
            if uploaded.recompile_on.as_ref().is_some_and(|d| *d <= today) {
                due.insert(id.clone());
            }
        }
        let config = service.inner.accounts.config();
        for account in config.accounts.iter().filter(|a| due.contains(&a.id)) {
            service.sync_sieve_account(account).await;
        }
        // Forced uploads of accounts that vanished meanwhile end.
        lock(&service.inner.sieve.uploading).retain(|id| config.account(id).is_some());
        lock(&service.inner.sieve.forced).retain(|id| config.account(id).is_some());
        tokio::select! {
            () = tokio::time::sleep(tick) => {}
            () = service.inner.sieve.wake.notified() => {}
        }
    }
}

/// Pure part of the status: the state from the settings and the store.
pub(crate) fn account_status(account: &AccountConfig, record: SieveRecord) -> SieveAccountStatus {
    let config = account.sieve.clone().unwrap_or_default();
    let enabled = sieve_enabled(account);
    let state = if !enabled {
        SieveState::Disabled
    } else if record.last_error.is_some() {
        SieveState::Failed
    } else if record.script_hash.is_some() {
        SieveState::InSync
    } else {
        SieveState::Pending
    };
    let error = if enabled {
        record.last_error.clone()
    } else {
        None
    };
    SieveAccountStatus {
        account_id: account.id.clone(),
        state,
        script_name: config.effective_script_name().to_owned(),
        uploaded_at: record.uploaded_at.map(nail_util::time::rfc3339_utc),
        extensions: record.extensions,
        other_scripts: record.other_scripts,
        rules: Vec::new(),
        stale_rules: Vec::new(),
        vacation_active: record.script_hash.is_some() && record.vacation.enabled,
        error: error.as_ref().map(|e| e.code),
        message: error.as_ref().map(|e| e.message.clone()),
        localized: error.and_then(|e| e.localized).map(|l| *l),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nail_api::ErrorCode;
    use nail_api::testing::tag_rule as rule;

    /// Regression (R8, ADR 0213's race): a forced upload asked for while
    /// an earlier upload runs survives that upload's end, shows as
    /// uploading meanwhile and is taken once by the next pass.
    #[test]
    fn a_forced_upload_survives_an_earlier_upload_ending() {
        let ctl = SieveCtl::default();
        let id = AccountId::new("work");
        ctl.start(&id);
        ctl.force(&id);
        ctl.finish(&id);
        assert!(ctl.busy(&id), "the forced upload still waits");
        assert!(ctl.take_forced(&id));
        assert!(!ctl.busy(&id));
        assert!(!ctl.take_forced(&id), "taken once");
    }

    fn account(sieve: Option<ManageSieveConfig>) -> AccountConfig {
        AccountConfig {
            sieve,
            ..nail_api::testing::imap_account()
        }
    }

    #[test]
    fn states_follow_settings_and_records() {
        let off = account_status(&account(None), SieveRecord::default());
        assert_eq!(off.state, SieveState::Disabled);
        assert_eq!(off.script_name, "nail");

        let on = account(Some(ManageSieveConfig::default()));
        assert_eq!(
            account_status(&on, SieveRecord::default()).state,
            SieveState::Pending
        );
        let uploaded = SieveRecord {
            script_hash: Some("0".repeat(64)),
            uploaded_at: Some(1_790_000_000),
            vacation: VacationSettings {
                enabled: true,
                body: "Away".into(),
                ..VacationSettings::default()
            },
            ..SieveRecord::default()
        };
        let status = account_status(&on, uploaded.clone());
        assert_eq!(status.state, SieveState::InSync);
        assert_eq!(status.uploaded_at.as_deref(), Some("2026-09-21T14:13:20Z"));

        let failed = SieveRecord {
            last_error: Some(
                ApiError::new(ErrorCode::Network, "refused")
                    .with_localized(LocalizedMessage::new("sieve-error-connect")),
            ),
            ..uploaded
        };
        let status = account_status(&on, failed);
        assert_eq!(status.state, SieveState::Failed);
        assert_eq!(status.error, Some(ErrorCode::Network));
        assert_eq!(
            status.localized.map(|l| l.id).as_deref(),
            Some("sieve-error-connect")
        );

        let disabled = account(Some(ManageSieveConfig {
            enabled: Some(false),
            script_name: Some("mine".into()),
            ..ManageSieveConfig::default()
        }));
        let status = account_status(&disabled, SieveRecord::default());
        assert_eq!(status.state, SieveState::Disabled);
        assert_eq!(status.script_name, "mine");
    }

    /// The history of an account whose server confirmed a script with
    /// `confirmed` at 1,000 and then got one with `open`, without an answer,
    /// at 2,000.
    fn history(confirmed: &[&str], open: &[&str]) -> SieveHistory {
        let rules = |ids: &[&str]| -> Vec<serde_json::Value> {
            ids.iter()
                .map(|id| serde_json::json!({ "id": id }))
                .collect()
        };
        serde_json::from_value(serde_json::json!([
            { "from": 1_000, "confirmed": true, "rules": rules(confirmed) },
            { "from": 2_000, "confirmed": false, "rules": rules(open) },
        ]))
        .unwrap()
    }

    #[test]
    fn a_rule_that_may_have_run_on_the_server_counts_as_run() {
        let ran = |server: &ServerRules, id: &str, at| {
            let rule = UploadedRule {
                id: id.into(),
                name: None,
                digest: None,
            };
            server.ran(&rule, at)
        };
        let scripts = ServerRules::Scripts(history(&["a"], &["b"]));
        assert!(ran(&scripts, "a", None) && ran(&scripts, "b", None));
        assert!(!ran(&scripts, "c", None));
        assert!(!ran(&scripts, "b", Some(1_500)), "delivered before it");
        let placed = ServerRules::Placed(vec!["a".into()]);
        assert!(ran(&placed, "a", Some(0)) && !ran(&placed, "b", None));
        assert!(ran(&ServerRules::Unknown, "a", None));
    }

    /// The history of an account whose server runs a script with `uploaded`.
    fn runs(uploaded: &[Rule]) -> SieveHistory {
        let rules: Vec<UploadedRule> = uploaded.iter().map(Into::into).collect();
        serde_json::from_value(serde_json::json!([
            { "from": 1_000, "confirmed": true, "rules": rules },
        ]))
        .unwrap()
    }

    fn next_placement(id: &str) -> RuleSieveStatus {
        RuleSieveStatus {
            rule_id: id.into(),
            placement: RulePlacement::Client,
            reasons: vec![LocalizedMessage::new(reasons::PENDING)],
        }
    }

    #[test]
    fn rules_of_the_active_script_stay_placed_on_the_server() {
        let off = Rule {
            enabled: false,
            ..rule("off", "off")
        };
        let uploaded = ["kept", "edited", "off", "gone"].map(|id| rule(id, id));
        let now = [
            rule("new", "new"),
            off,
            rule("edited", "other"),
            rule("kept", "kept"),
        ];
        let rows = active_placements(
            ["new", "edited", "kept"].map(next_placement).into(),
            &runs(&uploaded),
            &now,
        );
        let server = |id: &str, reason: Option<&str>| RuleSieveStatus {
            rule_id: id.into(),
            placement: RulePlacement::Server,
            reasons: reason.map(LocalizedMessage::new).into_iter().collect(),
        };
        assert_eq!(
            rows,
            [
                next_placement("new"),
                server("off", Some(reasons::STALE_DISABLED)),
                server("edited", Some(reasons::STALE_EDITED)),
                server("kept", None),
            ],
            "in the order on disk, without the deleted rule"
        );
    }

    /// The answers the mock core's port must give
    /// (`ui/src/features/sieve/mock.ts`; `NAIL_UPDATE_SNAPSHOTS=1`
    /// regenerates them).
    #[test]
    fn ts_vectors() {
        use serde_json::json;
        let renamed = Rule {
            name: "New name".into(),
            ..rule("a-new", "a")
        };
        let off = |rule: Rule| Rule {
            enabled: false,
            ..rule
        };
        let uploaded = ["a", "b", "c", "d"].map(|id| rule(id, id));
        let mut v = nail_api::ts_vectors::Vectors::default();
        for now in [
            uploaded.to_vec(),
            vec![
                off(rule("c", "c")),
                rule("b", "other"),
                Rule {
                    name: "New name".into(),
                    ..rule("a", "a")
                },
                rule("e", "e"),
            ],
            vec![renamed.clone(), rule("b", "b")],
            vec![rule("a", "e"), renamed.clone(), off(rule("d-new", "d"))],
            vec![rule("twin", "a"), renamed],
            Vec::new(),
        ] {
            let history = runs(&uploaded);
            let next: Vec<RuleSieveStatus> = now
                .iter()
                .filter(|r| r.enabled)
                .map(|r| next_placement(r.id.as_str()))
                .collect();
            v.case("staleRules", json!([uploaded, now]), history.stale(&now));
            v.case(
                "activePlacements",
                json!([next, uploaded, now]),
                active_placements(next.clone(), &history, &now),
            );
        }
        v.check("sieve-active");
    }

    #[test]
    fn only_an_answer_says_that_the_script_did_not_change() {
        assert!(refused(&SieveError::ScriptRejected("line 1".into())));
        assert!(refused(&SieveError::Quota("full".into())));
        assert!(!refused(&SieveError::ConnectionLost(String::new())));
        assert!(!refused(&SieveError::Timeout(
            std::time::Duration::from_secs(1)
        )));
    }

    #[test]
    fn folders_resolve_to_the_stored_names() {
        use nail_api::rules::FolderRef;
        let folders = StoreFolders {
            paths: HashSet::from(["Lists.Rust".to_owned()]),
            map: FolderMap::new(None, &[(FolderRole::Junk, "Spam")]),
        };
        let role = |role| FolderRef::Role {
            account_id: None,
            role,
        };
        let path = |p: &str| FolderRef::Path {
            account_id: None,
            path: p.into(),
        };
        assert_eq!(
            folders.mailbox(&role(FolderRole::Inbox)).as_deref(),
            Some("INBOX")
        );
        assert_eq!(
            folders.mailbox(&role(FolderRole::Junk)).as_deref(),
            Some("Spam")
        );
        assert_eq!(folders.mailbox(&role(FolderRole::Archive)), None);
        assert_eq!(
            folders.mailbox(&path("Lists.Rust")).as_deref(),
            Some("Lists.Rust")
        );
        assert_eq!(
            folders.mailbox(&path("Receipts/2026")).as_deref(),
            Some("Receipts/2026")
        );
    }
}
