//! Drafts and the outbox: undo-send delay, send later, submission through
//! the account's SMTP server, the Sent copy and `SendStatus` events.
//!
//! `SendDraft` schedules the draft (`now + delay`, or `send_at`); until the
//! sender claims it, `CancelSend` turns it back into a draft (undo send).
//! The sender task wakes for the next due entry, builds the message with
//! `nail-compose` (plain, HTML or Markdown, attachments; ADR 0023), submits
//! it and records the outcome:
//!
//! * accepted: `sent`; the draft is deleted; a copy goes to the local Sent
//!   folder at once and, for IMAP accounts, to the server's Sent folder
//!   through the operation queue (`AppendMessage`, replayed like every
//!   other write, so it survives being offline) — unless
//!   `save-sent-copy=#false` or the provider files sent mail itself, like
//!   Gmail and Outlook.com; a reply marks the original answered through
//!   the operation queue; the draft's autosave copy in the server's Drafts
//!   folder is deleted, the recipients are recorded for autocomplete and
//!   the on-send rules run on the Sent copy (not for mail a rule sent);
//! * a temporary failure: back to `scheduled` with a growing delay (at
//!   most five attempts);
//! * a permanent failure: `failed` until the user retries or edits it.
//!
//! A message goes out as one or more copies (R12, ADR 0272;
//! `send_copies.rs`): each attempt sends only the copies that did not go
//! out, records each copy's fate at once, and runs the steps above once,
//! after the first attempt that ends with any copy out; when an attempt is
//! cut short they stay owed for the retry or `DismissSend` (store
//! `outbox.side_effects_done`). The draft is deleted when no copy is
//! missing.

use std::sync::Arc;
use std::time::Duration;

use nail_api::compose::{SendCopy, SendCopyKind, SendCopyState};
use nail_api::connlog::{ErrorDetails, ErrorStep, WireProtocol};
use nail_api::engine::{EngineError, OutgoingTransport};
use nail_api::{
    AccountConfig, ApiError, AutomaticMail, Draft, DraftId, ErrorCode, Event, Flags, FolderRole,
    Identity, IncomingServer, OutboxEntry, OutboxId, OutboxState, OutgoingServer, SendCrypto,
};
use nail_proto_smtp::{SendOptions, SmtpAuth, SmtpConfig, SmtpTransport};
use nail_store::{Operation, SendOutcome};

use crate::error::Result;
use crate::ids;
use crate::ingest::{IncomingMessage, ingest};
use crate::service::Service;
use nail_util::time::unix_now;

/// Attempts before a temporarily failing send is given up.
pub(crate) const MAX_SEND_ATTEMPTS: u32 = 5;

/// Providers that file submitted mail in Sent themselves (and API
/// accounts that send through their API, like Gmail; M3b).
fn saves_sent_automatically(account: &AccountConfig) -> bool {
    if account.incoming.sends_itself() {
        return true;
    }
    let hosts = [
        Some(account.incoming.server().host.as_str()),
        account.outgoing.as_ref().map(|o| o.server().host.as_str()),
    ];
    // Google's and Microsoft's servers file the Sent copy themselves.
    hosts.into_iter().flatten().any(|host| {
        nail_api::hosts::is_google_mail_host(host) || nail_api::hosts::is_microsoft_mail_host(host)
    })
}

/// Whether the Sent copy is uploaded by Nail.
pub(crate) fn wants_sent_copy(account: &AccountConfig) -> bool {
    account
        .save_sent_copy
        .unwrap_or_else(|| !saves_sent_automatically(account))
}

/// Broadcasts an entry's state (with its copies) as `SendStatus`.
pub(crate) fn send_status(service: &Service, entry: &OutboxEntry, details: Option<ErrorDetails>) {
    service.broadcast(Event::SendStatus {
        outbox_id: entry.id.clone(),
        state: entry.state,
        error: entry.error,
        message: entry.message.clone(),
        localized: None,
        details: details.map(Box::new),
        copies: entry.copies.clone(),
    });
}

/// The connection log protocol of an account's outgoing mail.
fn send_protocol(account: &AccountConfig) -> WireProtocol {
    match &account.incoming {
        IncomingServer::Gmail { .. } => WireProtocol::Gmail,
        IncomingServer::Exchange { .. } => crate::exchange::wire_protocol(account),
        _ => WireProtocol::Smtp,
    }
}

impl Service {
    pub(crate) fn identity(&self, id: &nail_api::IdentityId) -> Result<(AccountConfig, Identity)> {
        let config = self.inner.accounts.config();
        let identity = config
            .identity(id)
            .cloned()
            .ok_or_else(|| ApiError::invalid_request(format!("unknown identity {id}")))?;
        let account = config
            .account(&identity.account_id)
            .cloned()
            .ok_or_else(|| {
                ApiError::invalid_request(format!("unknown account {}", identity.account_id))
            })?;
        Ok((account, identity))
    }

    /// `SaveDraft`: HTML is sanitized before it is stored; attachments must
    /// be uploaded blobs. Schedules the autosave copy in the server's Drafts
    /// folder.
    pub(crate) async fn save_draft(&self, draft: Draft) -> Result<DraftId> {
        self.store_draft(draft, true).await
    }

    /// Stores a draft; `upload`: schedule the copy in the server's Drafts
    /// folder (not for rule mail, which is sent at once).
    pub(crate) async fn store_draft(&self, draft: Draft, upload: bool) -> Result<DraftId> {
        let draft = self.checked_draft(draft)?;
        let id = self.inner.store.call(move |s| s.save_draft(&draft)).await?;
        if upload {
            self.schedule_draft_upload(&id);
        }
        Ok(id)
    }

    /// [`Service::store_draft`] (no upload) for a stored draft still at
    /// revision `expected` (check and write in one store transaction);
    /// returns the new revision (ADR 0086).
    pub(crate) async fn store_draft_at(&self, draft: Draft, expected: String) -> Result<String> {
        let draft = self.checked_draft(draft)?;
        Ok(self
            .inner
            .store
            .call(move |s| s.save_draft_at(&draft, &expected))
            .await?)
    }

    /// A draft ready to store: its identity exists, its HTML is sanitized
    /// and its attachments are uploaded blobs.
    pub(crate) fn checked_draft(&self, mut draft: Draft) -> Result<Draft> {
        self.identity(&draft.identity_id)?;
        if let Some(html) = &draft.html {
            draft.html = Some(nail_compose::sanitize_outgoing(html));
        }
        for attachment in &draft.attachments {
            let known = nail_store::BlobHash::parse(&attachment.blob)
                .is_ok_and(|hash| self.inner.blobs.contains(&hash));
            if !known {
                return Err(ApiError::not_found(format!(
                    "attachment {:?}: upload it first (unknown blob {})",
                    attachment.filename, attachment.blob
                ))
                .into());
            }
        }
        Ok(draft)
    }

    /// `GetDraftAttachment`: the content of a blob the draft lists in its
    /// attachments (never any other blob, so a draft id cannot be used to
    /// read arbitrary stored mail).
    pub(crate) async fn draft_attachment(
        &self,
        draft_id: DraftId,
        blob: String,
    ) -> Result<nail_api::Response> {
        use base64::Engine as _;
        let draft = self
            .inner
            .store
            .call(move |s| s.get_draft(&draft_id))
            .await?;
        let attachment = draft
            .attachments
            .iter()
            .find(|a| a.blob == blob)
            .ok_or_else(|| ApiError::not_found(format!("the draft has no attachment {blob}")))?;
        let hash = nail_store::BlobHash::parse(&attachment.blob)?;
        let bytes = self.inner.blobs.get(&hash)?;
        Ok(nail_api::Response::AttachmentData {
            mime: attachment.mime.clone(),
            data: base64::engine::general_purpose::STANDARD.encode(bytes),
        })
    }

    /// `ListDrafts`: saved drafts that are not waiting in the outbox.
    pub(crate) async fn list_drafts(&self) -> Result<Vec<Draft>> {
        Ok(self
            .inner
            .store
            .call(|s| {
                let queued: Vec<DraftId> =
                    s.list_outbox()?.into_iter().map(|e| e.draft_id).collect();
                Ok(s.list_drafts()?
                    .into_iter()
                    .filter(|d| d.id.as_ref().is_none_or(|id| !queued.contains(id)))
                    .collect())
            })
            .await?)
    }

    /// `DeleteDraft`: the draft and its server copy.
    pub(crate) async fn delete_draft(&self, draft_id: &DraftId) -> Result<()> {
        // Waits for a running upload, so its copy is the one deleted here.
        let _upload = self.cancel_draft_upload(draft_id).await;
        let id = draft_id.clone();
        let copy = self
            .inner
            .store
            .call(move |s| s.draft_server_copy(&id))
            .await
            .ok()
            .flatten();
        let id = draft_id.clone();
        if !self.inner.store.call(move |s| s.delete_draft(&id)).await? {
            return Err(ApiError::not_found(format!("draft {draft_id}")).into());
        }
        self.remove_draft_copy(copy).await;
        Ok(())
    }

    /// `SendDraft`.
    pub(crate) async fn send_draft(
        &self,
        draft_id: DraftId,
        delay_secs: Option<u32>,
        send_at: Option<String>,
        crypto: Option<SendCrypto>,
    ) -> Result<OutboxEntry> {
        self.send_draft_at(draft_id, delay_secs, send_at, crypto, None)
            .await
    }

    /// `SendDraft` of the draft at revision `expected` only (`None` = as
    /// it is): the crypto choice written into the draft and the outbox
    /// entry each check the revision in their store transaction, so a
    /// draft edited after a confirmation's approval is never queued
    /// (`DraftChanged`; ADR 0086).
    pub(crate) async fn send_draft_at(
        &self,
        draft_id: DraftId,
        delay_secs: Option<u32>,
        send_at: Option<String>,
        crypto: Option<SendCrypto>,
        expected: Option<String>,
    ) -> Result<OutboxEntry> {
        let mut expected = expected;
        let draft = {
            let id = draft_id.clone();
            self.inner.store.call(move |s| s.get_draft(&id)).await?
        };
        nail_store::check_revision(&draft, expected.as_deref())?;
        let (account, identity) = self.identity(&draft.identity_id)?;
        // Sign / encrypt: the request's choice, else the draft's, else the
        // identity's defaults (ADR 0029). Checked now (`no_key`, `locked`)
        // and applied when the message is sent; never sent plain instead.
        let mut crypto = crate::crypto::effective_crypto(crypto, draft.crypto.as_ref(), &identity);
        if crypto.is_active() {
            let (checked_identity, checked_draft, checked_crypto) =
                (identity.clone(), draft.clone(), crypto.clone());
            crypto.technology = Some(
                self.blocking(move |s| {
                    crate::crypto::check_send(s, &checked_identity, &checked_draft, &checked_crypto)
                })
                .await?,
            );
        }
        if draft.crypto.as_ref() != Some(&crypto) {
            // The sender applies what was checked here.
            let mut updated = draft.clone();
            updated.crypto = Some(crypto.clone());
            match expected {
                Some(revision) => {
                    expected = Some(
                        self.inner
                            .store
                            .call(move |s| s.save_draft_at(&updated, &revision))
                            .await?,
                    );
                }
                None => {
                    self.inner
                        .store
                        .call(move |s| s.save_draft(&updated))
                        .await?;
                }
            }
        }
        if !account.can_send() {
            return Err(ApiError::invalid_request(format!(
                "account {} has no outgoing server",
                account.id
            ))
            .into());
        }
        if draft.to.is_empty() && draft.cc.is_empty() && draft.bcc.is_empty() {
            return Err(ApiError::invalid_request("the message has no recipients").into());
        }
        let now = unix_now();
        let at = if let Some(text) = send_at {
            chrono::DateTime::parse_from_rfc3339(&text)
                .map_err(|e| ApiError::invalid_request(format!("send_at {text:?}: {e}")))?
                .timestamp()
        } else {
            let delay = delay_secs
                .unwrap_or_else(|| self.inner.accounts.config().effective_undo_send_secs());
            now + i64::from(delay)
        };
        let account_id = account.id.clone();
        // The draft is about to go; an upload now would only leave a copy
        // behind. A running upload finishes first, so the sender deletes
        // the copy it made.
        let _upload = self.cancel_draft_upload(&draft_id).await;
        let entry = self
            .inner
            .store
            .call(move |s| s.schedule_send_at(&draft_id, &account_id, at, expected.as_deref()))
            .await?;
        send_status(self, &entry, None);
        self.inner.outbox_wake.notify_one();
        Ok(entry)
    }

    /// `CancelSend`.
    /// An entry with a copy out answers `conflict` (`outbox-partly-sent`,
    /// R12): it can no longer become a draft.
    pub(crate) async fn cancel_send(&self, outbox_id: OutboxId) -> Result<DraftId> {
        let id = outbox_id.clone();
        let draft = match self.inner.store.call(move |s| s.cancel_send(&id)).await {
            Ok(draft) => draft,
            Err(err @ nail_store::Error::Conflict(_)) => {
                return Err(self
                    .partly_sent_refusal(&outbox_id)
                    .await
                    .unwrap_or_else(|| err.into()));
            }
            Err(err) => return Err(err.into()),
        };
        self.broadcast(Event::SendStatus {
            outbox_id,
            state: OutboxState::Cancelled,
            error: None,
            message: None,
            localized: None,
            details: None,
            copies: Vec::new(),
        });
        Ok(draft)
    }

    /// The transport of an account's outgoing server: SMTP, the Gmail API
    /// for Gmail accounts (M3b; `messages.send`), or the Graph / EWS
    /// engine for Exchange accounts (M3c; the server files the Sent copy).
    pub(crate) fn transport(&self, account: &AccountConfig) -> Result<Arc<dyn OutgoingTransport>> {
        if let IncomingServer::Gmail { .. } = &account.incoming {
            return Ok(Arc::new(crate::gmail::engine_for(self, account)?));
        }
        if let IncomingServer::Exchange { .. } = &account.incoming {
            let engine = crate::exchange::engine_of(self, account)?;
            return Ok(engine);
        }
        Ok(Arc::new(self.smtp_transport(account)?))
    }

    /// The SMTP transport of an account's outgoing server.
    fn smtp_transport(&self, account: &AccountConfig) -> Result<SmtpTransport> {
        let Some(OutgoingServer::Smtp { server, options }) = &account.outgoing else {
            return Err(ApiError::invalid_request(format!(
                "account {} has no outgoing server",
                account.id
            ))
            .into());
        };
        let auth = SmtpAuth::from_config(
            &account.id,
            &server.auth,
            Arc::clone(&self.inner.secrets),
            self.inner.tokens.clone(),
        )?;
        let config = SmtpConfig::from_endpoint(server)
            .with_timeout(crate::creds::NETWORK_TIMEOUT)
            .with_tap(self.account_tap(&account.id));
        Ok(SmtpTransport::new(config, auth, SendOptions::from(options)))
    }

    /// Submits one claimed entry and records the outcome.
    /// Only the copies that did not go out are sent (R12, ADR 0272); the
    /// Sent copy, the answered flag and the on-send rules run once, after
    /// the first attempt that ends with a copy out ([`Self::run_side_effects`]).
    async fn send_entry(&self, entry: OutboxEntry) {
        let attempt = match self.submit(&entry).await {
            Ok(attempt) => attempt,
            // Nothing was sent: the message could not be built.
            Err(error) => Attempt {
                copies: entry.copies.clone(),
                sent: None,
                error: Some(error),
            },
        };
        let Attempt {
            mut copies,
            sent,
            error,
        } = attempt;
        let outcome = match &error {
            None => SendOutcome::Sent,
            Some(err) if err.retryable && entry.attempts < MAX_SEND_ATTEMPTS => {
                let base = self.inner.timing.send_retry.as_secs().max(1);
                let factor = 1u64 << entry.attempts.saturating_sub(1).min(6);
                // Refused copies wait for the retry.
                for copy in &mut copies {
                    if copy.state == SendCopyState::Failed {
                        copy.state = SendCopyState::Pending;
                    }
                }
                SendOutcome::Retry {
                    error: err.code,
                    message: crate::send_copies::partial_message(&copies, &err.message),
                    retry_at: unix_now() + i64::try_from((base * factor).min(3600)).unwrap_or(3600),
                }
            }
            Some(err) => SendOutcome::Failed {
                error: err.code,
                message: crate::send_copies::partial_message(&copies, &err.message),
            },
        };
        // ADR 0190: what failed, for "Show details".
        let details = error.as_ref().map(|err| {
            let protocol = self
                .inner
                .accounts
                .config()
                .account(&entry.account_id)
                .map_or(WireProtocol::Smtp, send_protocol);
            self.account_error_details(
                &entry.account_id,
                err.code,
                &err.message,
                crate::connlog::ErrorContext {
                    protocol: Some(protocol),
                    step: Some(if err.code == ErrorCode::AuthFailed {
                        ErrorStep::Login
                    } else {
                        ErrorStep::Send
                    }),
                    ..crate::connlog::ErrorContext::default()
                },
            )
        });
        let id = entry.id.clone();
        let finished = self
            .inner
            .store
            .call(move |s| s.finish_send_with_copies(&id, &outcome, &copies))
            .await;
        match finished {
            Ok(updated) => {
                tracing::info!(outbox = %updated.id, state = ?updated.state, "send finished");
                send_status(self, &updated, details);
                if updated.state == OutboxState::Scheduled {
                    // A retry: the sender must wake for its new time.
                    self.inner.outbox_wake.notify_one();
                }
            }
            Err(err) => tracing::error!(%err, "cannot record a send result"),
        }
        if error.is_none() {
            self.forget_plugin_headers(&entry.draft_id);
        }
        if let Some(sent) = sent {
            self.run_side_effects(&entry.id, sent).await;
        }
    }

    /// Runs the side effects of a sent message ([`Self::after_send`]) when
    /// they are still owed: once per entry, in the attempt (or the
    /// `DismissSend`) after which a copy is known to have gone out, also
    /// when the attempt that sent it was cut short (R12 review, ADR 0273).
    pub(crate) async fn run_side_effects(&self, outbox: &OutboxId, sent: Sent) {
        let id = outbox.clone();
        match self
            .inner
            .store
            .call(move |s| s.claim_send_side_effects(&id))
            .await
        {
            Ok(true) => self.after_send(outbox, sent).await,
            Ok(false) => {}
            Err(err) => {
                tracing::warn!(%outbox, %err, "cannot record a sent message's side effects");
            }
        }
    }

    /// Builds an entry's message: its copies (`crypto::secure_outgoing`)
    /// and what its side effects need.
    pub(crate) async fn build_copies(&self, entry: &OutboxEntry) -> Result<Built, EngineError> {
        let draft = {
            let id = entry.draft_id.clone();
            self.inner
                .store
                .call(move |s| s.get_draft(&id))
                .await
                .map_err(|e| EngineError::from(crate::CoreError::from(e)))?
        };
        let (account, identity) = self
            .identity(&draft.identity_id)
            .map_err(EngineError::from)?;
        let message = match &draft.automatic {
            Some(AutomaticMail::Redirect { message_id }) => {
                let own_id = self.entry_message_id(entry, &identity).await?;
                self.redirect_message(&draft, &identity, message_id, &own_id)
                    .await
            }
            Some(AutomaticMail::AutocryptSetup | AutomaticMail::Itip) => {
                self.prepared_message(&draft, &identity).await
            }
            // Headers the plug-ins' before-send hooks added (M4a).
            _ => {
                let own_id = self.entry_message_id(entry, &identity).await?;
                self.build_draft_message(&draft, &identity, &own_id)
                    .await
                    .map(|mut message| {
                        let headers = self.plugin_headers(&entry.draft_id);
                        if !headers.is_empty() {
                            message.raw = crate::agents::add_headers(&message.raw, &headers);
                        }
                        message
                    })
            }
        }
        .map_err(EngineError::from)?;
        // The Autocrypt header, signing and encryption (M2a). Redirects,
        // setup messages and iMIP mail (M3b) go out unchanged.
        let messages = if draft.automatic.as_ref().is_some_and(|a| {
            matches!(
                a,
                AutomaticMail::Redirect { .. }
                    | AutomaticMail::AutocryptSetup
                    | AutomaticMail::Itip
            )
        }) {
            vec![(SendCopyKind::Visible, message)]
        } else {
            let crypto = draft.crypto.clone().unwrap_or_else(SendCrypto::none);
            let (secure_identity, secure_draft) = (identity.clone(), draft.clone());
            self.blocking(move |s| {
                crate::crypto::secure_outgoing(s, &secure_identity, &secure_draft, message, &crypto)
            })
            .await
            .map_err(EngineError::from)?
        };
        let server_copy = {
            let id = entry.draft_id.clone();
            self.inner
                .store
                .call(move |s| s.draft_server_copy(&id))
                .await
                .ok()
                .flatten()
        };
        Ok(Built {
            account,
            draft,
            messages,
            server_copy,
        })
    }

    /// The `Message-ID` of an entry's message (R14, ADR 0278): the one the
    /// first build stored with the entry, else a new one, which is stored;
    /// so every copy and every retry of the entry carries one id.
    async fn entry_message_id(
        &self,
        entry: &OutboxEntry,
        identity: &Identity,
    ) -> Result<String, EngineError> {
        let candidate = nail_compose::new_message_id(&identity.email, entry.id.as_str().as_bytes());
        let id = entry.id.clone();
        self.inner
            .store
            .call(move |s| s.claim_outbox_message_id(&id, &candidate))
            .await
            .map_err(|e| EngineError::from(crate::CoreError::from(e)))
    }

    /// Builds the message and submits the copies of it that did not go out
    /// yet, recording each one's fate; `Err` when nothing could be sent
    /// (the message could not be built).
    async fn submit(&self, entry: &OutboxEntry) -> Result<Attempt, EngineError> {
        let built = self.build_copies(entry).await?;
        let account = &built.account;
        let transport = self.transport(account).map_err(EngineError::from)?;
        // M4c: upload progress (Graph upload sessions for large messages)
        // as `SendProgress`, at most a few per second.
        let events = self.inner.events.clone();
        let outbox_id = entry.id.clone();
        let last = std::sync::Mutex::new(None::<std::time::Instant>);
        let progress = move |sent_bytes: u64, total_bytes: u64| {
            let mut last = crate::service::lock(&last);
            let due = sent_bytes >= total_bytes
                || last.is_none_or(|at| at.elapsed() >= Duration::from_millis(250));
            if due {
                *last = Some(std::time::Instant::now());
                drop(events.send(Event::SendProgress {
                    outbox_id: outbox_id.clone(),
                    sent_bytes,
                    total_bytes,
                }));
            }
        };
        // R12 (ADR 0272): the copies of this attempt, the ones that went
        // out before marked sent; recorded before the first one goes out.
        let mut copies = crate::send_copies::plan_copies(
            &entry.copies,
            built
                .messages
                .iter()
                .map(|(kind, m)| SendCopy::pending(*kind, &m.envelope.to))
                .collect(),
        );
        self.record_copies(entry, &copies).await?;
        let mut error = None;
        for (index, (_, message)) in built.messages.iter().enumerate() {
            if copies[index].state == SendCopyState::Sent {
                continue;
            }
            let result = transport
                .send_with_progress(&message.envelope, &message.raw, &progress)
                .await;
            let copy = &mut copies[index];
            match result {
                Ok(_) => {
                    copy.state = SendCopyState::Sent;
                    copy.error = None;
                    copy.message = None;
                }
                Err(err) => {
                    copy.state = SendCopyState::Failed;
                    copy.error = Some(err.code);
                    copy.message = Some(err.message.clone());
                    // A refused copy does not stop the others; a failure of
                    // the connection or the account does.
                    let stop = err.retryable || err.code != ErrorCode::Rejected;
                    error.get_or_insert(err);
                    if stop {
                        break;
                    }
                }
            }
            // Recorded at once: a copy that went out is never sent again,
            // even when Nail stops before the attempt ends. The attempt's
            // end records them again, so a failed write here only logs.
            if let Err(err) = self.record_copies(entry, &copies).await {
                tracing::warn!(outbox = %entry.id, %err, "cannot record a sent copy");
            }
        }
        // The side effects are owed once any copy went out (R12 review,
        // ADR 0273); the sender claims them after the attempt.
        let sent = copies
            .iter()
            .any(|c| c.state == SendCopyState::Sent)
            .then(|| built.into_sent());
        Ok(Attempt {
            copies,
            sent,
            error,
        })
    }

    /// Records the copies of an entry being sent.
    async fn record_copies(
        &self,
        entry: &OutboxEntry,
        copies: &[SendCopy],
    ) -> Result<(), EngineError> {
        let (id, copies) = (entry.id.clone(), copies.to_vec());
        self.inner
            .store
            .call(move |s| s.record_send_copies(&id, &copies))
            .await
            .map(drop)
            .map_err(|e| EngineError::from(crate::CoreError::from(e)))
    }

    /// The Sent copy, the answered flag, the draft's server copy, collected
    /// addresses and on-send rules of a sent message. On-send rules do not
    /// run for mail a rule sent (a forward on send would forward its own
    /// forward without end).
    async fn after_send(&self, outbox: &OutboxId, sent: Sent) {
        self.remove_draft_copy(sent.server_copy.clone()).await;
        self.record_recipients(&sent.draft).await;
        if let Some(parent) = sent.in_reply_to {
            let op = Operation::UpdateFlags {
                message_id: parent,
                change: nail_store::FlagChange {
                    answered: Some(true),
                    ..nail_store::FlagChange::default()
                },
            };
            if let Err(err) = self.enqueue(vec![op]).await {
                tracing::debug!(%err, "cannot mark the original answered");
            }
        }
        let mut copies = Vec::new();
        if wants_sent_copy(&sent.account) {
            match self.file_sent_copy(&sent.account, outbox, &sent.raw).await {
                Ok(Some(copy)) if sent.draft.automatic.is_none() => {
                    self.run_on_send_rules(&copy).await;
                    copies.push(copy);
                }
                Ok(_) => {}
                Err(err) => {
                    tracing::warn!(account = %sent.account.id, %err, "cannot file the Sent copy");
                }
            }
        }
        // Plug-in jobs subscribed to `message.sent` (M4a): the Sent copy's
        // id when Nail filed one.
        if sent.draft.automatic.is_none()
            && let Some(host) = self.inner.plugins.existing_host()
        {
            host.deliver_event(
                nail_api::plugins::jobs::PluginEventName::MessageSent,
                &copies,
            );
        }
    }

    async fn file_sent_copy(
        &self,
        account: &AccountConfig,
        outbox: &OutboxId,
        raw: &[u8],
    ) -> Result<Option<nail_api::MessageId>> {
        let account_id = account.id.clone();
        let sent_folder = {
            let id = account_id.clone();
            self.inner
                .store
                .call(move |s| {
                    Ok(match s.folder_with_role(&id, FolderRole::Sent)? {
                        Some(f) => Some(s.get_folder(&f)?),
                        None => None,
                    })
                })
                .await?
        };
        let Some(folder) = sent_folder else {
            tracing::info!(account = %account_id, "no Sent folder; not keeping a copy");
            return Ok(None);
        };
        // The copy is stored locally at once (so it survives being
        // offline); an IMAP account files it on the server through the
        // operation queue (`AppendMessage`), POP3 accounts keep it local.
        let id = ids::local_message_id(&folder.id, outbox.as_str());
        let incoming = IncomingMessage {
            id: Some(id.clone()),
            flags: Flags {
                seen: true,
                ..Flags::default()
            },
            raw: raw.to_vec(),
            ..IncomingMessage::default()
        };
        let blobs = self.inner.blobs.clone();
        let index = self.inner.search.get();
        let target = folder.clone();
        self.inner
            .store
            .call(move |s| ingest(s, &blobs, Some(&index), &target, 0, &[incoming]))
            .await?;
        match &account.incoming {
            IncomingServer::Imap { .. } => {
                let op = Operation::AppendMessage {
                    message_id: id.clone(),
                    folder_id: folder.id.clone(),
                };
                // Broadcasts the change and wakes the account's replay.
                self.enqueue(vec![op]).await?;
            }
            // POP3 has no server folder; Gmail files sent mail itself
            // (`messages.send` labels it SENT; M3b), so does Exchange
            // (Sent Items; M3c).
            IncomingServer::Pop3 { .. }
            | IncomingServer::Gmail { .. }
            | IncomingServer::Exchange { .. } => {
                self.broadcast(Event::MailChanged {
                    folder_ids: vec![folder.id.clone()],
                });
            }
        }
        Ok(Some(id))
    }
}

/// What one attempt did (R12, ADR 0272).
struct Attempt {
    /// Every copy and what became of it.
    copies: Vec<SendCopy>,
    /// What the side effects need, when a copy has gone out.
    sent: Option<Sent>,
    /// The first failure, when a copy did not go out.
    error: Option<EngineError>,
}

/// An entry's message as built for sending.
pub(crate) struct Built {
    account: AccountConfig,
    draft: Draft,
    /// Its copies; the first is the one to the visible recipients (for an
    /// encrypted message also encrypted to the sender).
    messages: Vec<(SendCopyKind, nail_compose::OutgoingMessage)>,
    /// The draft's autosave copy on the server.
    server_copy: Option<nail_store::DraftServerCopy>,
}

impl Built {
    /// What the side effects need: the first copy is the Sent copy.
    pub(crate) fn into_sent(self) -> Sent {
        Sent {
            raw: self
                .messages
                .into_iter()
                .next()
                .map(|(_, m)| m.raw)
                .unwrap_or_default(),
            in_reply_to: self.draft.replied_message().cloned(),
            account: self.account,
            server_copy: self.server_copy,
            draft: self.draft,
        }
    }
}

/// A submitted message.
pub(crate) struct Sent {
    account: AccountConfig,
    raw: Vec<u8>,
    in_reply_to: Option<nail_api::MessageId>,
    /// The draft's autosave copy on the server, to delete.
    server_copy: Option<nail_store::DraftServerCopy>,
    /// The draft as sent.
    draft: Draft,
}

/// The sender: sends due entries, sleeps until the next one (or a wake-up).
pub(crate) async fn run_sender(service: Service) {
    loop {
        let now = unix_now();
        let claimed = service
            .inner
            .store
            .call(move |s| s.claim_due_sends(now))
            .await;
        match claimed {
            Ok(entries) => {
                for entry in entries {
                    send_status(&service, &entry, None);
                    let service = service.clone();
                    tokio::spawn(async move { service.send_entry(entry).await });
                }
            }
            Err(err) => tracing::error!(%err, "cannot read the outbox"),
        }
        let next = service
            .inner
            .store
            .call(nail_store::Store::next_send_due)
            .await
            .ok()
            .flatten();
        let wait = match next {
            Some(at) => Duration::from_secs(u64::try_from((at - unix_now()).max(0)).unwrap_or(0))
                .max(Duration::from_millis(100))
                .min(Duration::from_mins(1)),
            None => Duration::from_mins(1),
        };
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            () = service.inner.outbox_wake.notified() => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(kdl: &str) -> AccountConfig {
        nail_config::parse_accounts(kdl, "accounts.kdl")
            .unwrap()
            .accounts
            .remove(0)
    }

    #[test]
    fn sent_copies_skip_providers_that_file_them() {
        let gmail = account(
            "account \"g\" email=\"a@gmail.com\" { imap host=\"imap.gmail.com\"; smtp host=\"smtp.gmail.com\" }",
        );
        assert!(!wants_sent_copy(&gmail));
        let own = account(
            "account \"o\" email=\"a@own.example\" { imap host=\"imap.own.example\"; smtp host=\"smtp.own.example\" }",
        );
        assert!(wants_sent_copy(&own));
        let forced = account(
            "account \"f\" email=\"a@gmail.com\" save-sent-copy=#true { imap host=\"imap.gmail.com\" }",
        );
        assert!(wants_sent_copy(&forced));
    }
}
