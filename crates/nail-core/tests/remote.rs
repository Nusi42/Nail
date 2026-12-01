//! M2b integration in the core (ADR 0041): remote content through the
//! proxy, the admin requests routed to `nail-remote-auth`, requests from
//! remote sessions (authorization, grant narrowing) and the remote-UI
//! host link.

#![cfg(test)]

#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod common;
use common::{body, remote_session, request};
use nail_core::testing::TempService;

use std::sync::Arc;
use std::time::Duration;

use nail_api::engine::{MemorySecretStore, SecretStore};
use nail_api::mcp::McpScope;
use nail_api::remote::{
    RemoteAccessPreset, RemoteGrant, RemoteUiSettings, RemoteUiState, RemoteUiStatus,
};
use nail_api::remote_content::{PROXY_URL_SCHEME, RemoteContentScope};
use nail_api::{AccountId, ErrorCode, MessageId, MessageSummary, Request, Response, UiContext};
use nail_core::demo::{DEMO_ACCOUNT_ID, demo_options, seed_demo};
use nail_core::{RemoteUiCommand, Service, ServiceOptions};
use nail_remote_auth::RemoteSessionCtx;
use pretty_assertions::assert_eq;

type Fixture = TempService;

fn setup() -> Fixture {
    TempService::seeded()
}

fn error_code(response: &Response) -> Option<ErrorCode> {
    match response {
        Response::Error { code, .. } => Some(*code),
        _ => None,
    }
}

fn demo_messages(f: &Fixture) -> Vec<MessageSummary> {
    let store = f.service.store();
    let mut all = Vec::new();
    for folder in store
        .list_folders(&AccountId::new(DEMO_ACCOUNT_ID))
        .unwrap()
    {
        all.extend(store.list_messages(&folder.id, 0, 1000).unwrap().messages);
    }
    all
}

/// The demo message with blocked remote content (the garden newsletter).
async fn remote_message(f: &Fixture) -> MessageSummary {
    for message in demo_messages(f) {
        if body(&f.service, &message.id).await.remote_content.is_some() {
            return message;
        }
    }
    panic!("no demo message has remote content");
}

fn proxy_tokens(html: &str) -> Vec<String> {
    html.split(PROXY_URL_SCHEME)
        .skip(1)
        .map(|rest| {
            rest.chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                .collect()
        })
        .collect()
}

/// A read-only session over everything and one whose grant names another
/// account only.
async fn reader_and_narrow(f: &Fixture) -> (RemoteSessionCtx, RemoteSessionCtx) {
    let reader = remote_session(&f.service, "reader", RemoteAccessPreset::ReadOnly.grant()).await;
    let narrow = remote_session(&f.service, "narrow", elsewhere(&[])).await;
    (reader, narrow)
}

/// A full session with administration.
async fn admin_session(f: &Fixture) -> RemoteSessionCtx {
    let mut grant = RemoteAccessPreset::Full.grant();
    grant.admin = true;
    remote_session(&f.service, "admin", grant).await
}

/// `event` reaches the reader's socket, not the narrow one's.
async fn reaches_reader_only(
    service: &Service,
    reader: &RemoteSessionCtx,
    narrow: &RemoteSessionCtx,
    event: nail_api::Event,
) {
    assert_eq!(service.remote_event(narrow, event.clone()).await, None);
    assert_eq!(
        service.remote_event(reader, event.clone()).await,
        Some(event)
    );
}

#[tokio::test]
async fn remote_content_is_blocked_until_allowed_then_proxied() {
    let f = setup();
    let message = remote_message(&f).await;
    let blocked = body(&f.service, &message.id).await;
    let info = blocked.remote_content.clone().unwrap();
    assert!(info.resources > 0);
    assert_eq!(info.allowed_by, None);
    let sender = message.from.clone().unwrap().email.to_lowercase();
    assert_eq!(info.sender.as_deref(), Some(sender.as_str()));
    assert!(blocked.remote_content_blocked);
    let html = blocked.sanitized_html.clone().unwrap();
    assert!(!html.contains(PROXY_URL_SCHEME));
    assert!(!html.contains("src=\"http"));

    let allowed = request(
        &f.service,
        Request::AllowRemoteContent {
            message_id: message.id.clone(),
            scope: RemoteContentScope::Sender,
        },
    )
    .await;
    assert!(
        matches!(allowed, Response::RemoteContentAllowed { .. }),
        "{allowed:?}"
    );
    let shown = body(&f.service, &message.id).await;
    let info = shown.remote_content.clone().unwrap();
    assert_eq!(info.allowed_by, Some(RemoteContentScope::Sender));
    assert!(!shown.remote_content_blocked);
    let html = shown.sanitized_html.unwrap();
    let tokens = proxy_tokens(&html);
    assert_eq!(
        u32::try_from(tokens.len()).unwrap(),
        info.resources,
        "{html}"
    );
    assert!(!html.contains("src=\"http"));

    // Seeded runs never reach the internet: the proxy verifies the token,
    // asks the core, and cannot resolve the name.
    let proxy = f.service.remote_proxy().expect("a proxy in seeded runs");
    let err = proxy.serve(&tokens[0]).await.unwrap_err();
    assert_eq!(err.status(), 502, "{err}");
    // A forged token is a 404; nothing is fetched.
    assert_eq!(proxy.serve("abc.def").await.unwrap_err().status(), 404);

    // Removing the entry stops tokens already handed out.
    request(
        &f.service,
        Request::RemoveRemoteContentAllow {
            scope: RemoteContentScope::Sender,
            value: sender,
        },
    )
    .await;
    assert_eq!(proxy.serve(&tokens[0]).await.unwrap_err().status(), 403);
    let again = body(&f.service, &message.id).await;
    assert!(again.remote_content_blocked);
    assert_eq!(again.remote_content.unwrap().allowed_by, None);
}

#[tokio::test]
async fn stale_message_allows_are_purged_with_the_history() {
    let f = setup();
    let message = remote_message(&f).await;
    request(
        &f.service,
        Request::AllowRemoteContent {
            message_id: message.id.clone(),
            scope: RemoteContentScope::Message,
        },
    )
    .await;
    f.service
        .store()
        .allow_remote_content(RemoteContentScope::Message, "gone-message", None, 0)
        .unwrap();
    f.service.purge_history(2_000_000_000).await.unwrap();
    let left = f.service.store().list_remote_content_allows().unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].value, message.id.as_str());
}

#[tokio::test]
async fn admin_requests_are_served_by_remote_auth() {
    let f = setup();
    let user = match request(
        &f.service,
        Request::CreateRemoteUser {
            name: "ada".into(),
            display_name: None,
            grant: RemoteAccessPreset::ReadOnly.grant(),
        },
    )
    .await
    {
        Response::RemoteUserSaved { user } => user,
        other => panic!("{other:?}"),
    };
    let saved = request(
        &f.service,
        Request::SetRemotePassword {
            user_id: user.id.clone(),
            password: Some("a long enough password".into()),
        },
    )
    .await;
    match saved {
        Response::RemoteUserSaved { user } => assert!(user.has_password),
        other => panic!("{other:?}"),
    }
    let short = request(
        &f.service,
        Request::SetRemotePassword {
            user_id: user.id.clone(),
            password: Some("short".into()),
        },
    )
    .await;
    assert_eq!(error_code(&short), Some(ErrorCode::InvalidRequest));
    let enrollment = request(
        &f.service,
        Request::StartTotpEnrollment {
            user_id: user.id.clone(),
        },
    )
    .await;
    assert!(
        matches!(enrollment, Response::TotpEnrollment { .. }),
        "{enrollment:?}"
    );
    match request(
        &f.service,
        Request::CreatePairingCode {
            user_id: user.id.clone(),
            device_name: None,
            grant: None,
            ttl_minutes: Some(5),
        },
    )
    .await
    {
        Response::PairingCodeCreated { code, url, .. } => {
            assert_eq!(code.len(), 9, "{code}");
            // Not running: no address to open yet.
            assert_eq!(url, None);
        }
        other => panic!("{other:?}"),
    }
    // Stored secrets are hashes only.
    let credentials = f.service.store().remote_credentials(&user.id).unwrap();
    assert!(credentials.password_hash.unwrap().starts_with("$argon2id$"));
}

#[tokio::test]
async fn remote_sessions_are_authorized_and_narrowed() {
    let f = setup();
    let ctx = remote_session(&f.service, "reader", RemoteAccessPreset::ReadOnly.grant()).await;
    let service = &f.service;
    let message = remote_message(&f).await;

    match service.handle_remote(&ctx, Request::ListAccounts).await {
        Response::Accounts { accounts } => assert!(!accounts.is_empty(), "{accounts:?}"),
        other => panic!("{other:?}"),
    }
    // R9: About Nail without the machine's folders (web mode).
    match service.handle_remote(&ctx, Request::GetAbout).await {
        Response::About { facts } => {
            assert_eq!(facts.host, nail_api::about::AboutHost::Server);
            assert_eq!((facts.data_dir, facts.installation), (None, None));
        }
        other => panic!("{other:?}"),
    }
    match service.handle(Request::GetAbout).await {
        Response::About { facts } => assert!(facts.data_dir.is_some()),
        other => panic!("{other:?}"),
    }
    match service
        .handle_remote(
            &ctx,
            Request::GetMessage {
                id: message.id.clone(),
            },
        )
        .await
    {
        Response::Message { message } => {
            // No sandbox origin while the remote UI is not running.
            assert_eq!(message.render_url, None);
        }
        other => panic!("{other:?}"),
    }
    // No `organize` scope, no admin, and desktop-only requests.
    let flag = service
        .handle_remote(
            &ctx,
            Request::DeleteMessages {
                message_ids: vec![message.id.clone()],
                permanent: false,
            },
        )
        .await;
    assert_eq!(error_code(&flag), Some(ErrorCode::Forbidden));
    let users = service.handle_remote(&ctx, Request::ListRemoteUsers).await;
    assert_eq!(error_code(&users), Some(ErrorCode::Forbidden));
    let context = service
        .handle_remote(
            &ctx,
            Request::ReportUiContext {
                context: UiContext::default(),
            },
        )
        .await;
    // Desktop-only: `unsupported`, so the remote UI takes the browser path.
    assert_eq!(error_code(&context), Some(ErrorCode::Unsupported));
    let opened = service
        .handle_remote(
            &ctx,
            Request::OpenAttachment {
                message_id: message.id.clone(),
                index: 0,
            },
        )
        .await;
    assert_eq!(error_code(&opened), Some(ErrorCode::Unsupported));
    // Self-service: the session's own sessions.
    let own = service
        .handle_remote(
            &ctx,
            Request::ListRemoteSessions {
                filter: nail_api::remote::RemoteSessionFilter {
                    user_id: Some(ctx.session.user_id.clone()),
                    ..Default::default()
                },
            },
        )
        .await;
    assert!(matches!(own, Response::RemoteSessions { .. }), "{own:?}");

    // A grant for another account only: the demo account disappears.
    let mut narrow = RemoteAccessPreset::ReadOnly.grant();
    narrow.mail.all_accounts = false;
    narrow.mail.accounts = vec![AccountId::new("somewhere-else")];
    let narrow = remote_session(&f.service, "narrow", narrow).await;
    match service.handle_remote(&narrow, Request::ListAccounts).await {
        Response::Accounts { accounts } => assert_eq!(accounts, vec![]),
        other => panic!("{other:?}"),
    }
    let read = service
        .handle_remote(
            &narrow,
            Request::GetMessage {
                id: message.id.clone(),
            },
        )
        .await;
    assert_eq!(error_code(&read), Some(ErrorCode::Forbidden));
    let folders = service
        .handle_remote(
            &narrow,
            Request::ListFolders {
                account_id: AccountId::new(DEMO_ACCOUNT_ID),
            },
        )
        .await;
    assert_eq!(error_code(&folders), Some(ErrorCode::Forbidden));

    // Every denial is in the security log.
    let audit = service.store().list_remote_audit(None, None, 100).unwrap();
    assert!(
        audit
            .iter()
            .filter(|e| e.outcome == nail_api::remote::RemoteAuditOutcome::Denied)
            .count()
            >= 3
    );
    assert!(ctx.grant().mail.has(McpScope::Read));
}

#[tokio::test]
async fn admin_sessions_change_credentials_as_themselves() {
    let f = setup();
    let mut grant = RemoteAccessPreset::Full.grant();
    grant.admin = true;
    let admin = remote_session(&f.service, "admin", grant).await;
    // Paired just now: counts as a fresh login.
    let users = f
        .service
        .handle_remote(&admin, Request::ListRemoteUsers)
        .await;
    assert!(matches!(users, Response::RemoteUsers { .. }), "{users:?}");
    let saved = f
        .service
        .handle_remote(
            &admin,
            Request::SetRemotePassword {
                user_id: admin.session.user_id.clone(),
                password: Some("another long password".into()),
            },
        )
        .await;
    assert!(
        matches!(saved, Response::RemoteUserSaved { .. }),
        "{saved:?}"
    );
    // The actor's own session survives its password change.
    assert!(f.service.remote_auth().refresh(&admin).is_some());
}

#[tokio::test]
async fn the_remote_ui_host_receives_settings_and_reports_status() {
    let f = setup();
    // Without a host: stored, stopped; no certificate to make.
    let regenerate = request(&f.service, Request::RegenerateRemoteCertificate).await;
    assert_eq!(error_code(&regenerate), Some(ErrorCode::Unsupported));

    let mut commands = f.service.attach_remote_ui();
    let mut events = f.service.subscribe();
    let settings = RemoteUiSettings {
        enabled: true,
        host_name: Some("nail.local".into()),
        ..RemoteUiSettings::default()
    };
    match request(
        &f.service,
        Request::UpdateRemoteUiSettings {
            settings: settings.clone(),
        },
    )
    .await
    {
        Response::RemoteUi { status, .. } => assert_eq!(status.state, RemoteUiState::Starting),
        other => panic!("{other:?}"),
    }
    match commands.recv().await.unwrap() {
        RemoteUiCommand::Apply(applied) => assert_eq!(*applied, settings),
        other => panic!("{other:?}"),
    }
    let mut running = RemoteUiStatus::stopped();
    running.state = RemoteUiState::Running;
    running.urls = vec!["https://nail.local:4780/".into()];
    f.service
        .report_remote_ui(Some(running), Some("https://nail.local:50000".into()));
    let changed = loop {
        match tokio::time::timeout(Duration::from_secs(5), events.recv())
            .await
            .unwrap()
            .unwrap()
        {
            nail_api::Event::RemoteUiStatusChanged { status }
                if status.state != RemoteUiState::Starting =>
            {
                break status;
            }
            _ => {}
        }
    };
    assert_eq!(changed.state, RemoteUiState::Running);

    // Remote readers now get the sandbox document's address.
    let ctx = remote_session(&f.service, "reader", RemoteAccessPreset::ReadOnly.grant()).await;
    let message = remote_message(&f).await;
    match f
        .service
        .handle_remote(
            &ctx,
            Request::GetMessage {
                id: message.id.clone(),
            },
        )
        .await
    {
        Response::Message { message } => {
            let url = message.render_url.unwrap();
            assert!(url.starts_with("https://nail.local:50000/render/"), "{url}");
            // The token is bound to the reader's session (M2b follow-up).
            let token = url.rsplit('/').next().unwrap();
            let grant = f
                .service
                .remote_proxy()
                .unwrap()
                .signer()
                .verify(token, nail_proxy::Purpose::Render)
                .unwrap();
            assert_eq!(grant.session.as_deref(), Some(ctx.session.id.as_str()));
        }
        other => panic!("{other:?}"),
    }
    // The desktop's own reader keeps rendering the HTML itself.
    assert_eq!(body(&f.service, &message.id).await.render_url, None);

    // Certificate regeneration is the host's.
    let service = f.service.clone();
    let asked =
        tokio::spawn(async move { service.handle(Request::RegenerateRemoteCertificate).await });
    match commands.recv().await.unwrap() {
        RemoteUiCommand::RegenerateCertificate(reply) => reply.send(Ok(())).unwrap(),
        other => panic!("{other:?}"),
    }
    assert!(matches!(asked.await.unwrap(), Response::RemoteUi { .. }));

    // Internet mode stays locked.
    let internet = request(
        &f.service,
        Request::UpdateRemoteUiSettings {
            settings: RemoteUiSettings {
                internet_mode: true,
                ..settings
            },
        },
    )
    .await;
    assert_eq!(error_code(&internet), Some(ErrorCode::Forbidden));
}

#[tokio::test]
async fn proxy_keys_live_in_the_keychain_and_survive_restarts() {
    let data = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::new());
    let open = || {
        let mut options = ServiceOptions::new(data.path(), config.path());
        options.watch_config = false;
        options.start_engines = false;
        options.secrets = Some(Arc::clone(&secrets));
        Service::open(demo_options(options)).unwrap()
    };
    let first = open();
    seed_demo(first.store(), first.blobs()).unwrap();
    let signer_token = first
        .remote_proxy()
        .unwrap()
        .signer()
        .sign_resource("m-1", "https://images.example.org/a.png")
        .unwrap();
    drop(first);
    let second = open();
    let grant = second
        .remote_proxy()
        .unwrap()
        .signer()
        .verify(&signer_token, nail_proxy::Purpose::Resource)
        .unwrap();
    assert_eq!(grant.message_id, "m-1");
}

// ---------------------------------------------------------------------------
// Review fixes (M2b): every request is checked against the grant, drafts
// and searches respect the `encrypted` gate, events are filtered.
// ---------------------------------------------------------------------------

fn grant_with(preset: RemoteAccessPreset, extra: &[McpScope]) -> RemoteGrant {
    let mut grant = preset.grant();
    grant.mail.scopes.extend_from_slice(extra);
    grant
}

/// The Full preset, but for another account only.
fn elsewhere(extra: &[McpScope]) -> RemoteGrant {
    let mut grant = grant_with(RemoteAccessPreset::Full, extra);
    grant.mail.all_accounts = false;
    grant.mail.accounts = vec![AccountId::new("somewhere-else")];
    grant
}

/// Marks a message as end-to-end encrypted (what the reader records after
/// decrypting it).
fn mark_encrypted(f: &Fixture, id: &MessageId) {
    let status: nail_api::security::SecurityStatus = serde_json::from_value(serde_json::json!({
        "technology": "openpgp",
        "encryption": { "state": "decrypted" },
    }))
    .unwrap();
    f.service
        .store()
        .put_message_security(&nail_store::MessageSecurityRecord {
            message_id: id.clone(),
            status: Some(status),
            auth_results: None,
            checked_at: 1,
        })
        .unwrap();
}

/// The demo data with an `accounts.kdl` naming the demo account, so it
/// has an identity to compose with (no servers are contacted).
fn setup_with_identity() -> Fixture {
    let temp = TempService::quiet_with(
        &[(
            "accounts.kdl",
            &format!(
                "account \"{DEMO_ACCOUNT_ID}\" email=\"ada@demo.example\" name=\"Demo\" {{
                 imap host=\"127.0.0.1\" port=1 tls=\"plaintext\"
                 smtp host=\"127.0.0.1\" port=1 tls=\"plaintext\"
                 identity \"ada@demo.example\" name=\"Ada\"
}}
"
            ),
        )],
        |_| {},
    );
    seed_demo(temp.service.store(), temp.service.blobs()).unwrap();
    temp
}

async fn demo_identity(f: &Fixture) -> nail_api::IdentityId {
    match request(&f.service, Request::ListIdentities { account_id: None }).await {
        Response::Identities { identities } => identities[0].id.clone(),
        other => panic!("{other:?}"),
    }
}

fn reply_draft(identity: nail_api::IdentityId, original: &MessageId) -> nail_api::Draft {
    nail_api::Draft {
        id: None,
        identity_id: identity,
        to: vec![nail_api::Address {
            name: None,
            email: "someone@example.org".into(),
        }],
        cc: vec![],
        bcc: vec![],
        subject: "Re: secret".into(),
        mode: nail_api::accounts::ComposerMode::Plain,
        text: "> the decrypted text".into(),
        html: None,
        markdown: None,
        attachments: vec![],
        context: Some(nail_api::DraftContext {
            mode: nail_api::DraftContextMode::Reply,
            message_id: original.clone(),
        }),
        signature: nail_api::SignatureChoice::Identity,
        markdown_part: false,
        automatic: None,
        crypto: None,
    }
}

fn new_draft(mode: nail_api::DraftContextMode, message_id: &MessageId) -> Request {
    Request::NewDraft {
        identity_id: None,
        account_id: None,
        mode: None,
        context: Some(nail_api::DraftContext {
            mode,
            message_id: message_id.clone(),
        }),
    }
}

#[tokio::test]
async fn drafts_and_the_composer_respect_the_encrypted_gate() {
    let f = setup_with_identity();
    let service = &f.service;
    let messages = demo_messages(&f);
    let secret = messages[0].id.clone();
    mark_encrypted(&f, &secret);
    let identity = demo_identity(&f).await;
    // A reply draft made on the desktop quotes the decrypted text.
    let Response::DraftSaved { draft_id } = request(
        &f.service,
        Request::SaveDraft {
            draft: reply_draft(identity.clone(), &secret),
        },
    )
    .await
    else {
        panic!("draft not saved")
    };

    let plain = remote_session(
        &f.service,
        "plain",
        grant_with(RemoteAccessPreset::Full, &[]),
    )
    .await;
    // Forwarding (or replying to) the encrypted message would copy its
    // decrypted body and attachments into the answer.
    for mode in [
        nail_api::DraftContextMode::Forward,
        nail_api::DraftContextMode::Reply,
    ] {
        let forward = service
            .handle_remote(&plain, new_draft(mode, &secret))
            .await;
        assert_eq!(
            error_code(&forward),
            Some(ErrorCode::Forbidden),
            "{forward:?}"
        );
    }
    // The desktop's reply draft is hidden, and cannot be read or sent.
    match service.handle_remote(&plain, Request::ListDrafts).await {
        Response::Drafts { drafts } => {
            assert!(drafts.iter().all(|d| d.id.as_ref() != Some(&draft_id)));
        }
        other => panic!("{other:?}"),
    }
    let mut redirect = reply_draft(identity.clone(), &secret);
    redirect.context = None;
    redirect.automatic = Some(nail_api::AutomaticMail::Redirect {
        message_id: secret.clone(),
    });
    for denied in [
        Request::GetDraft {
            draft_id: draft_id.clone(),
        },
        Request::SendDraft {
            draft_id: draft_id.clone(),
            delay_secs: None,
            send_at: None,
            crypto: None,
            expected_revision: None,
        },
        Request::SaveDraft {
            draft: reply_draft(identity.clone(), &secret),
        },
        // A redirect sends the stored message itself.
        Request::SaveDraft { draft: redirect },
    ] {
        let name = format!("{denied:?}");
        let response = service.handle_remote(&plain, denied).await;
        assert_eq!(
            error_code(&response),
            Some(ErrorCode::Forbidden),
            "{name}: {response:?}"
        );
    }

    // Replying to a plain message still works.
    let reply = service
        .handle_remote(
            &plain,
            new_draft(nail_api::DraftContextMode::Reply, &messages[1].id),
        )
        .await;
    assert!(matches!(reply, Response::Draft { .. }), "{reply:?}");

    // With the `encrypted` scope the draft is there.
    let trusted = remote_session(
        &f.service,
        "trusted",
        grant_with(RemoteAccessPreset::Full, &[McpScope::Encrypted]),
    )
    .await;
    match service.handle_remote(&trusted, Request::ListDrafts).await {
        Response::Drafts { drafts } => {
            assert!(drafts.iter().any(|d| d.id.as_ref() == Some(&draft_id)));
        }
        other => panic!("{other:?}"),
    }
    let read = service
        .handle_remote(&trusted, Request::GetDraft { draft_id })
        .await;
    assert!(matches!(read, Response::Draft { .. }), "{read:?}");
}

#[tokio::test]
async fn requests_naming_data_outside_the_grant_are_refused() {
    let f = setup_with_identity();
    let service = &f.service;
    let messages = demo_messages(&f);
    let message = messages[0].clone();
    let identity = demo_identity(&f).await;
    // Desktop state the narrow session must not see.
    let Response::DraftSaved { draft_id } = request(
        &f.service,
        Request::SaveDraft {
            draft: reply_draft(identity.clone(), &message.id),
        },
    )
    .await
    else {
        panic!("draft not saved")
    };
    request(
        &f.service,
        Request::AllowRemoteContent {
            message_id: message.id.clone(),
            scope: RemoteContentScope::Message,
        },
    )
    .await;

    let narrow = remote_session(&f.service, "narrow", elsewhere(&[McpScope::Encrypted])).await;
    let mut own_draft = reply_draft(identity.clone(), &message.id);
    own_draft.context = None;
    let mut forbidden = vec![
        // A draft forwarding a message of another account.
        new_draft(nail_api::DraftContextMode::Forward, &message.id),
        // Composing as another account's identity.
        Request::NewDraft {
            identity_id: Some(identity.clone()),
            account_id: None,
            mode: None,
            context: None,
        },
        Request::SaveDraft { draft: own_draft },
        Request::GetDraft {
            draft_id: draft_id.clone(),
        },
        Request::DeleteDraft {
            draft_id: draft_id.clone(),
        },
        Request::SendDraft {
            draft_id: draft_id.clone(),
            delay_secs: None,
            send_at: None,
            crypto: None,
            expected_revision: None,
        },
        Request::CheckRecipientKeys {
            identity_id: identity.clone(),
            recipients: vec!["someone@example.org".into()],
            lookup: false,
        },
        // Rules span every account; runs on named messages are checked.
        Request::ListRules,
        Request::RunRule {
            rule_id: nail_api::RuleId::from("any"),
            message_ids: vec![message.id.clone()],
            folder_id: None,
        },
        Request::RunRule {
            rule_id: nail_api::RuleId::from("any"),
            message_ids: vec![],
            folder_id: None,
        },
        Request::RunRules {
            rule_ids: vec![nail_api::RuleId::from("any")],
            message_ids: vec![message.id.clone()],
            folder_id: None,
            list: None,
        },
        Request::RunRules {
            rule_ids: vec![nail_api::RuleId::from("any")],
            message_ids: vec![],
            folder_id: Some(message.folder_id.clone()),
            list: None,
        },
        // A dry run on named messages is checked like a run on them.
        Request::TestRule {
            rule: Box::new(common::subject_rule("any", vec![], "any", vec![])),
            message_ids: vec![message.id.clone()],
            folder_id: None,
            limit: 10,
        },
        // The folder belongs to an account outside the grant.
        Request::ListMessages {
            folder_id: message.folder_id.clone(),
            offset: 0,
            limit: 10,
        },
        Request::RemoveRemoteContentAllow {
            scope: RemoteContentScope::Message,
            value: message.id.as_str().to_owned(),
        },
    ];
    if let Some(thread_id) = message.thread_id.clone() {
        forbidden.push(Request::GetThread { thread_id });
    }
    for request in forbidden {
        let name = format!("{request:?}");
        let response = service.handle_remote(&narrow, request).await;
        assert_eq!(
            error_code(&response),
            Some(ErrorCode::Forbidden),
            "{name}: {response:?}"
        );
    }
    // Lists leave the other account's entries out.
    match service.handle_remote(&narrow, Request::ListDrafts).await {
        Response::Drafts { drafts } => assert_eq!(drafts, vec![]),
        other => panic!("{other:?}"),
    }
    match service.handle_remote(&narrow, Request::ListOutbox).await {
        Response::Outbox { entries } => assert_eq!(entries, vec![]),
        other => panic!("{other:?}"),
    }
    match service
        .handle_remote(&narrow, Request::ListRemoteContentAllows)
        .await
    {
        Response::RemoteContentAllows { entries } => assert!(
            entries
                .iter()
                .all(|e| e.scope != RemoteContentScope::Message)
        ),
        other => panic!("{other:?}"),
    }
    match service
        .handle_remote(&narrow, Request::ListIdentities { account_id: None })
        .await
    {
        Response::Identities { identities } => assert_eq!(identities, vec![]),
        other => panic!("{other:?}"),
    }
    // Collected addresses are not per account.
    match service
        .handle_remote(
            &narrow,
            Request::SuggestAddresses {
                prefix: String::new(),
                limit: 10,
            },
        )
        .await
    {
        Response::AddressSuggestions { addresses } => assert_eq!(addresses, vec![]),
        other => panic!("{other:?}"),
    }
    // The UI context names nothing outside the grant.
    request(
        &f.service,
        Request::ReportUiContext {
            context: UiContext {
                account_id: Some(message.account_id.clone()),
                folder_id: Some(message.folder_id.clone()),
                message_id: Some(message.id.clone()),
                selected_text: Some("private words".into()),
                selected_message_ids: vec![message.id.clone()],
                draft_id: Some(draft_id.clone()),
                ..UiContext::default()
            },
        },
    )
    .await;
    let watcher = remote_session(
        &f.service,
        "watcher",
        elsewhere(&[McpScope::Context, McpScope::Encrypted]),
    )
    .await;
    match service.handle_remote(&watcher, Request::GetUiContext).await {
        Response::UiContext { context } => assert_eq!(context, UiContext::default()),
        other => panic!("{other:?}"),
    }

    // The same requests with a full grant go through.
    let full = remote_session(
        &f.service,
        "full",
        grant_with(
            RemoteAccessPreset::Full,
            &[McpScope::Encrypted, McpScope::Context],
        ),
    )
    .await;
    match service.handle_remote(&full, Request::GetUiContext).await {
        Response::UiContext { context } => {
            assert_eq!(context.message_id, Some(message.id.clone()));
            assert_eq!(context.selected_text.as_deref(), Some("private words"));
            assert_eq!(context.draft_id, Some(draft_id.clone()));
        }
        other => panic!("{other:?}"),
    }
    let get = service
        .handle_remote(&full, Request::GetDraft { draft_id })
        .await;
    assert!(matches!(get, Response::Draft { .. }), "{get:?}");
    let rules = service.handle_remote(&full, Request::ListRules).await;
    assert!(matches!(rules, Response::Rules { .. }), "{rules:?}");
}

#[tokio::test]
async fn remote_search_hides_encrypted_mail_while_the_index_holds_decrypted_text() {
    let f = setup();
    let service = &f.service;
    service.rebuild_search_index().unwrap();
    let messages = demo_messages(&f);
    let secret = messages[0].clone();
    mark_encrypted(&f, &secret.id);
    let query = |text: &str| Request::Search {
        query: nail_api::SearchQuery::new(text, 50),
    };
    let ids = |response: Response| match response {
        Response::SearchResults { hits, total, .. } => {
            assert!(total as usize >= hits.len());
            hits.into_iter().map(|h| h.message.id).collect::<Vec<_>>()
        }
        other => panic!("{other:?}"),
    };
    let text = format!("from:{}", secret.from.clone().unwrap().email);
    let plain = remote_session(&f.service, "plain", RemoteAccessPreset::ReadOnly.grant()).await;
    let trusted = remote_session(
        &f.service,
        "trusted",
        grant_with(RemoteAccessPreset::ReadOnly, &[McpScope::Encrypted]),
    )
    .await;
    // Decrypted indexing off: the index holds no decrypted text.
    assert!(ids(service.handle_remote(&plain, query(&text)).await).contains(&secret.id));

    f.service
        .store()
        .set_setting(
            nail_store::SECURITY_SETTINGS_KEY,
            &nail_api::security::SecuritySettings {
                index_decrypted: vec![AccountId::new(DEMO_ACCOUNT_ID)],
                ..Default::default()
            },
        )
        .unwrap();
    let hidden = ids(service.handle_remote(&plain, query(&text)).await);
    assert!(!hidden.contains(&secret.id), "{hidden:?}");
    assert!(ids(service.handle_remote(&trusted, query(&text)).await).contains(&secret.id));

    // A narrowed grant pages over what it may see only.
    let narrow = remote_session(&f.service, "narrow", elsewhere(&[])).await;
    match service.handle_remote(&narrow, query("")).await {
        Response::SearchResults { total, hits, .. } => {
            assert_eq!((total, hits.len()), (0, 0));
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn remote_sockets_get_only_the_events_their_grant_covers() {
    let f = setup();
    let service = &f.service;
    let message = demo_messages(&f)[0].clone();
    let (reader, narrow) = reader_and_narrow(&f).await;
    let admin = admin_session(&f).await;

    let alert = nail_api::Event::RemoteSecurityAlert {
        alert: nail_api::remote::RemoteAlert::Lockout {
            user_name: Some("ada".into()),
            ip: Some("192.168.1.9".into()),
            until: "2026-01-01T00:00:00Z".into(),
        },
    };
    let status = nail_api::Event::RemoteUiStatusChanged {
        status: RemoteUiStatus::stopped(),
    };
    for admin_only in [
        alert,
        status,
        nail_api::Event::RemoteAccessChanged,
        nail_api::Event::McpClientsChanged,
    ] {
        assert_eq!(
            service.remote_event(&reader, admin_only.clone()).await,
            None
        );
        assert_eq!(
            service.remote_event(&admin, admin_only.clone()).await,
            Some(admin_only)
        );
    }
    let new_mail = nail_api::Event::NewMail {
        account_id: message.account_id.clone(),
        folder_id: message.folder_id.clone(),
        message_ids: vec![message.id.clone()],
    };
    let changed = nail_api::Event::MailChanged {
        folder_ids: vec![message.folder_id.clone()],
    };
    let failed = nail_api::Event::SyncFailed {
        account_id: message.account_id.clone(),
        code: ErrorCode::Network,
        message: "connection refused".into(),
        localized: None,
        details: None,
    };
    for mail in [new_mail, changed, failed] {
        assert_eq!(service.remote_event(&narrow, mail.clone()).await, None);
        assert_eq!(
            service.remote_event(&reader, mail.clone()).await,
            Some(mail)
        );
    }
    // Notifications (M2c review fix): only for granted accounts and
    // folders; one naming messages without an account or folder only for
    // sessions that see everything.
    let notification = |account: Option<AccountId>, folder: Option<nail_api::FolderId>| {
        nail_api::Event::NotificationRequested {
            notification: nail_api::triage::MailNotification {
                id: "snooze-woke:1".into(),
                tag: "snooze-woke".into(),
                kind: nail_api::triage::NotificationKind::SnoozeWoke,
                account_id: account,
                folder_id: folder,
                message_ids: vec![message.id.clone()],
                title: nail_api::LocalizedMessage::new("notification-snooze-woke-title"),
                body: None,
                sound: false,
            },
        }
    };
    let granted_elsewhere = notification(Some(AccountId::new("somewhere-else")), None);
    let here = notification(
        Some(message.account_id.clone()),
        Some(message.folder_id.clone()),
    );
    let anonymous = notification(None, None);
    assert_eq!(service.remote_event(&narrow, here.clone()).await, None);
    assert_eq!(service.remote_event(&narrow, anonymous.clone()).await, None);
    assert_eq!(
        service
            .remote_event(&narrow, granted_elsewhere.clone())
            .await,
        None,
        "messages without a folder to check"
    );
    assert_eq!(
        service.remote_event(&reader, here.clone()).await,
        Some(here)
    );
    assert_eq!(
        service.remote_event(&reader, anonymous.clone()).await,
        Some(anonymous)
    );
    let test = nail_api::Event::NotificationRequested {
        notification: nail_api::triage::MailNotification {
            id: "test:1".into(),
            tag: "test".into(),
            kind: nail_api::triage::NotificationKind::Test,
            account_id: None,
            folder_id: None,
            message_ids: vec![],
            title: nail_api::LocalizedMessage::new("notification-test-title"),
            body: None,
            sound: false,
        },
    };
    assert_eq!(
        service.remote_event(&narrow, test.clone()).await,
        Some(test)
    );

    // Only the session's own end.
    let ended = |session_id| nail_api::Event::RemoteSessionEnded {
        session_id,
        reason: nail_api::remote::SessionEndReason::Revoked,
    };
    assert_eq!(
        service
            .remote_event(&reader, ended(narrow.session.id.clone()))
            .await,
        None
    );
    let own = ended(reader.session.id.clone());
    assert_eq!(service.remote_event(&reader, own.clone()).await, Some(own));
    assert_eq!(
        service
            .remote_event(&reader, nail_api::Event::LaunchRequested)
            .await,
        None
    );
}

/// M2c (ADR 0043): the new requests are checked against the grant like the
/// others: rule placements need every account, messages must be granted,
/// settings are administration, and a narrowed session sees only its own
/// notification overrides.
#[tokio::test]
async fn m2c_requests_respect_the_grant() {
    let f = setup();
    let service = &f.service;
    let message = demo_messages(&f)[0].id.clone();
    let full = remote_session(
        &f.service,
        "full",
        grant_with(RemoteAccessPreset::Full, &[]),
    )
    .await;
    let narrow = remote_session(&f.service, "narrow", elsewhere(&[])).await;

    // Rule placements span every account.
    let status = Request::GetSieveStatus { account_id: None };
    assert!(matches!(
        service.handle_remote(&full, status.clone()).await,
        Response::SieveStatus { .. }
    ));
    assert_eq!(
        error_code(&service.handle_remote(&narrow, status).await),
        Some(ErrorCode::Forbidden)
    );
    // Messages outside the grant.
    for request in [
        Request::FetchMessageBodies {
            message_ids: vec![message.clone()],
        },
        Request::RuleFromMessage {
            message_id: message.clone(),
        },
        Request::MarkJunk {
            message_ids: vec![message.clone()],
            junk: true,
        },
    ] {
        assert_eq!(
            error_code(&service.handle_remote(&narrow, request).await),
            Some(ErrorCode::Forbidden)
        );
    }
    assert!(matches!(
        service
            .handle_remote(
                &full,
                Request::FetchMessageBodies {
                    message_ids: vec![message.clone()],
                },
            )
            .await,
        Response::BodiesFetched { .. }
    ));
    // Accounts outside the grant.
    assert_eq!(
        error_code(
            &service
                .handle_remote(
                    &narrow,
                    Request::GetJunkStatus {
                        account_id: DEMO_ACCOUNT_ID.into(),
                    },
                )
                .await
        ),
        Some(ErrorCode::Forbidden)
    );
    // Administration needs `admin` (and a fresh login).
    for request in [
        Request::GetMcpSettings,
        Request::UpdateNotificationSettings {
            settings: nail_api::triage::NotificationSettings::default(),
        },
    ] {
        assert!(error_code(&service.handle_remote(&full, request).await).is_some());
    }
    // Notification overrides are narrowed to the grant.
    let settings = nail_api::triage::NotificationSettings {
        overrides: vec![nail_api::triage::NotificationOverride {
            scope: nail_api::triage::NotificationScope::Account {
                account_id: DEMO_ACCOUNT_ID.into(),
            },
            notify: false,
        }],
        ..Default::default()
    };
    assert!(matches!(
        request(&f.service, Request::UpdateNotificationSettings { settings }).await,
        Response::NotificationSettings { .. }
    ));
    match service
        .handle_remote(&narrow, Request::GetNotificationSettings)
        .await
    {
        Response::NotificationSettings { settings } => {
            assert!(settings.overrides.is_empty(), "{:?}", settings.overrides);
        }
        other => panic!("{other:?}"),
    }
    match service
        .handle_remote(&full, Request::GetNotificationSettings)
        .await
    {
        Response::NotificationSettings { settings } => assert_eq!(settings.overrides.len(), 1),
        other => panic!("{other:?}"),
    }
}

/// M2b follow-up: "load once" allows a message's remote content for this
/// viewing only; it is never stored in the allow-lists.
#[tokio::test]
async fn remote_content_can_be_loaded_once() {
    let f = setup();
    let message = remote_message(&f).await;
    let allowed = request(
        &f.service,
        Request::AllowRemoteContent {
            message_id: message.id.clone(),
            scope: RemoteContentScope::Once,
        },
    )
    .await;
    let Response::RemoteContentAllowed { entry } = allowed else {
        panic!("{allowed:?}")
    };
    assert_eq!(entry.scope, RemoteContentScope::Once);
    let shown = body(&f.service, &message.id).await;
    assert_eq!(
        shown.remote_content.unwrap().allowed_by,
        Some(RemoteContentScope::Once)
    );
    assert!(!shown.remote_content_blocked);
    let tokens = proxy_tokens(&shown.sanitized_html.unwrap());
    assert!(!tokens.is_empty(), "{tokens:?}");
    let proxy = f.service.remote_proxy().unwrap();
    // The proxy's check lets it through (the fetch itself fails offline).
    assert_eq!(proxy.serve(&tokens[0]).await.unwrap_err().status(), 502);
    assert!(
        f.service
            .store()
            .list_remote_content_allows()
            .unwrap()
            .is_empty(),
        "not remembered"
    );
    request(
        &f.service,
        Request::RemoveRemoteContentAllow {
            scope: RemoteContentScope::Once,
            value: message.id.to_string(),
        },
    )
    .await;
    assert!(body(&f.service, &message.id).await.remote_content_blocked);
    assert_eq!(proxy.serve(&tokens[0]).await.unwrap_err().status(), 403);
}

/// M2b follow-up: the remote security log is kept as long as its setting
/// says (purged at start and daily).
#[tokio::test]
async fn the_remote_audit_log_follows_its_retention_setting() {
    use nail_api::remote::{RemoteAuditKind, RemoteAuditOutcome};
    let f = setup();
    let now = 2_000_000_000;
    for age_days in [2, 20] {
        f.service
            .store()
            .append_remote_audit(&nail_store::RemoteAuditRecord {
                at: now - age_days * 86_400,
                kind: RemoteAuditKind::Login,
                outcome: RemoteAuditOutcome::Failure,
                user_id: None,
                user_name: Some("ada".into()),
                device_id: None,
                session_id: None,
                ip: None,
                user_agent: None,
                method: None,
                name: None,
                error: None,
                detail: None,
            })
            .unwrap();
    }
    let count = |f: &Fixture| {
        f.service
            .store()
            .list_remote_audit(None, None, 100)
            .unwrap()
            .len()
    };
    f.service.purge_history(now).await.unwrap();
    assert_eq!(count(&f), 2, "the default keeps 90 days");
    let settings = RemoteUiSettings {
        audit_retention_days: 7,
        ..RemoteUiSettings::default()
    };
    assert!(matches!(
        request(&f.service, Request::UpdateRemoteUiSettings { settings }).await,
        Response::RemoteUi { .. }
    ));
    f.service.purge_history(now).await.unwrap();
    assert_eq!(count(&f), 1, "entries older than 7 days are gone");
    let invalid = RemoteUiSettings {
        audit_retention_days: 0,
        ..RemoteUiSettings::default()
    };
    assert!(matches!(
        request(
            &f.service,
            Request::UpdateRemoteUiSettings { settings: invalid }
        )
        .await,
        Response::Error { .. }
    ));
}

/// M2d (ADR 0050): plug-ins read mail with their own grants, so remote
/// sessions need a grant for every account to see or use them, and
/// administration needs `admin`.
#[tokio::test]
async fn plugins_need_full_grants_remotely() {
    use nail_api::plugins::{PluginCommandSurface, PluginManifest, PluginPackageSource};
    let f = setup();
    let manifest = PluginManifest::parse(
        br#"{"id": "x", "name": "X", "version": "1.0.0", "apiVersion": "1", "main": "i.js"}"#,
    )
    .unwrap();
    f.service
        .store()
        .install_plugin(&nail_store::PluginInstall {
            manifest: &manifest,
            source: &PluginPackageSource::Dev {
                folder: "C:/dev/x".into(),
            },
            package_sha256: None,
            grants: &[],
            enabled: true,
        })
        .unwrap();
    let service = &f.service;
    let run = || Request::RunPluginCommand {
        command: "plugin.x.y".into(),
        surface: PluginCommandSurface::List,
        context: UiContext::default(),
        client_id: None,
    };

    let mut narrow = RemoteAccessPreset::ReadOnly.grant();
    narrow.mail.all_accounts = false;
    narrow.mail.accounts = vec![AccountId::new(DEMO_ACCOUNT_ID)];
    let narrow = remote_session(&f.service, "narrow", narrow).await;
    assert_eq!(
        service.handle_remote(&narrow, Request::ListPlugins).await,
        Response::Plugins { plugins: vec![] }
    );
    for request in [
        Request::GetPlugin {
            plugin_id: "x".into(),
        },
        run(),
    ] {
        let response = service.handle_remote(&narrow, request).await;
        assert_eq!(
            error_code(&response),
            Some(ErrorCode::Forbidden),
            "{response:?}"
        );
    }

    let full = remote_session(&f.service, "full", RemoteAccessPreset::ReadOnly.grant()).await;
    match service.handle_remote(&full, Request::ListPlugins).await {
        Response::Plugins { plugins } => assert_eq!(plugins.len(), 1),
        other => panic!("{other:?}"),
    }
    // Allowed through; the host has not loaded it (its dev folder does
    // not exist).
    assert_eq!(
        error_code(&service.handle_remote(&full, run()).await),
        Some(ErrorCode::NotFound)
    );
    // A dev folder is the desktop's own: `unsupported`, like a core
    // without a desktop host.
    assert_eq!(
        error_code(
            &service
                .handle_remote(
                    &full,
                    Request::LoadDevPlugin {
                        folder: "C:/dev/x".into(),
                        grants: vec![],
                    },
                )
                .await
        ),
        Some(ErrorCode::Unsupported)
    );
    for request in [
        Request::EnablePlugin {
            plugin_id: "x".into(),
        },
        Request::InstallPlugin {
            source: PluginPackageSource::File {
                path: "C:/x.nailplugin".into(),
            },
            package_sha256: "a".repeat(64),
            grants: vec![],
            enable: true,
        },
    ] {
        let response = service.handle_remote(&full, request).await;
        assert_eq!(
            error_code(&response),
            Some(ErrorCode::Forbidden),
            "{response:?}"
        );
    }
}

/// M3a (ADRs 0058, 0063): remote sessions reach calendars, contacts and
/// tasks only with a grant for every account (answers are not narrowed per
/// source yet); desktop files are never imported for them; PIM events and
/// reminder notifications go to full grants only.
#[tokio::test]
async fn remote_pim_needs_a_full_grant() {
    use nail_api::pim::PimImportSource;
    let f = setup();
    let service = &f.service;
    let message = demo_messages(&f)[0].clone();
    let (reader, narrow) = reader_and_narrow(&f).await;

    let list = || Request::ListEventInstances {
        from: "2026-10-01T00:00:00Z".into(),
        to: "2026-10-08T00:00:00Z".into(),
        calendar_ids: None,
        tz: "UTC".into(),
    };
    assert_eq!(
        error_code(&service.handle_remote(&narrow, list()).await),
        Some(ErrorCode::Forbidden)
    );
    // A full read grant passes the checks.
    assert_eq!(
        error_code(&service.handle_remote(&reader, list()).await),
        None
    );
    // Writes need their scope.
    let create = Request::CreateTask {
        calendar_id: "c1".into(),
        fields: Box::new(nail_api::pim::TaskFields::titled("Pay rent")),
        recurrence: None,
    };
    assert_eq!(
        error_code(&service.handle_remote(&reader, create).await),
        Some(ErrorCode::Forbidden)
    );
    // Desktop files are never read for a remote session.
    let file = Request::PreviewPimImport {
        source: PimImportSource::File {
            path: r"C:\Users\ada\cal.ics".into(),
        },
    };
    assert_eq!(
        error_code(&service.handle_remote(&reader, file).await),
        Some(ErrorCode::Forbidden)
    );
    let data = Request::PreviewPimImport {
        source: PimImportSource::Data {
            file_name: None,
            content: "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n".into(),
        },
    };
    assert_eq!(
        error_code(&service.handle_remote(&reader, data).await),
        None
    );
    // "Create event from email" checks the message like any read.
    let from_message = Request::EventFromMessage {
        message_id: message.id.clone(),
    };
    assert_eq!(
        error_code(&service.handle_remote(&narrow, from_message.clone()).await),
        Some(ErrorCode::Forbidden)
    );
    assert_eq!(
        error_code(&service.handle_remote(&reader, from_message).await),
        None
    );

    // Events.
    let changed = nail_api::Event::EventsChanged {
        calendar_ids: vec!["c1".into()],
    };
    reaches_reader_only(service, &reader, &narrow, changed).await;
    let reminder = nail_api::Event::NotificationRequested {
        notification: nail_api::triage::MailNotification {
            id: "reminder:r1".into(),
            tag: "reminder:r1".into(),
            kind: nail_api::triage::NotificationKind::Reminder,
            account_id: None,
            folder_id: None,
            message_ids: vec![],
            title: nail_api::LocalizedMessage::new("notification-reminder-title"),
            body: None,
            sound: true,
        },
    };
    assert_eq!(service.remote_event(&narrow, reminder.clone()).await, None);
    assert_eq!(
        service.remote_event(&reader, reminder.clone()).await,
        Some(reminder)
    );
    let due = nail_api::Event::ReminderDue {
        reminder: Box::new(nail_api::testing::reminder("r1")),
    };
    assert_eq!(service.remote_event(&narrow, due).await, None);
}

/// M3b contract (ADR 0065): invitation cards and scheduling follow the PIM
/// rule (a grant for every account) plus the message they came in; Gmail
/// labels follow their account; the events likewise.
#[tokio::test]
async fn remote_scheduling_and_gmail_labels_follow_grants() {
    use nail_api::scheduling::{InvitationResponse, InvitationTarget};
    let f = setup();
    let service = &f.service;
    let message = demo_messages(&f)[0].clone();
    let (reader, narrow) = reader_and_narrow(&f).await;

    let card = Request::GetInvitation {
        message_id: message.id.clone(),
    };
    assert_eq!(
        error_code(&service.handle_remote(&narrow, card.clone()).await),
        Some(ErrorCode::Forbidden)
    );
    // A full read grant passes the checks (a message without an iTIP
    // part has no card).
    assert_eq!(
        error_code(&service.handle_remote(&reader, card).await),
        None
    );
    // Answering writes the calendar: the read-only grant lacks the scope,
    // the narrow one the accounts.
    let answer = Request::RespondToInvitation {
        target: InvitationTarget::Message {
            message_id: message.id.clone(),
        },
        response: InvitationResponse::Accept,
        comment: None,
        send: true,
        calendar_id: None,
    };
    assert_eq!(
        error_code(&service.handle_remote(&reader, answer.clone()).await),
        Some(ErrorCode::Forbidden)
    );
    assert_eq!(
        error_code(&service.handle_remote(&narrow, answer).await),
        Some(ErrorCode::Forbidden)
    );
    let free_busy = Request::QueryFreeBusy {
        attendees: vec!["bob@example.org".into()],
        from: "2026-10-05T00:00:00Z".into(),
        to: "2026-10-06T00:00:00Z".into(),
        identity_id: None,
        ignore_event_id: None,
    };
    assert_eq!(
        error_code(&service.handle_remote(&narrow, free_busy.clone()).await),
        Some(ErrorCode::Forbidden)
    );
    assert_eq!(
        error_code(&service.handle_remote(&reader, free_busy).await),
        None
    );
    // Gmail labels: the account must be granted.
    let labels = Request::ListGmailLabels {
        account_id: message.account_id.clone(),
    };
    assert_eq!(
        error_code(&service.handle_remote(&narrow, labels.clone()).await),
        Some(ErrorCode::Forbidden)
    );
    // Granted; the local demo account is no configured Gmail account.
    assert_eq!(
        error_code(&service.handle_remote(&reader, labels).await),
        Some(ErrorCode::NotFound)
    );

    // Events.
    let cards = nail_api::Event::InvitationsChanged {
        message_ids: vec![message.id.clone()],
    };
    assert_eq!(service.remote_event(&narrow, cards.clone()).await, None);
    assert_eq!(
        service.remote_event(&reader, cards.clone()).await,
        Some(cards)
    );
    let changed = nail_api::Event::GmailLabelsChanged {
        account_id: message.account_id.clone(),
    };
    reaches_reader_only(service, &reader, &narrow, changed).await;
}

#[tokio::test]
async fn remote_scheduling_mail_needs_the_send_scope() {
    // Review M3b: requests that mail iTIP messages from the user's
    // identities need `send`, not just `calendar`.
    use nail_api::scheduling::{CancelScope, InvitationResponse, InvitationTarget};
    let f = setup();
    let service = &f.service;
    let message = demo_messages(&f)[0].clone();
    let no_send = remote_session(&f.service, "no-send", RemoteAccessPreset::NoSend.grant()).await;
    let full = remote_session(&f.service, "full", RemoteAccessPreset::Full.grant()).await;
    let event = InvitationTarget::Event {
        event_id: "no-such-event".into(),
        recurrence_id: None,
    };
    let mailing = [
        Request::ForwardInvitation {
            target: event.clone(),
            to: vec![nail_api::Address {
                name: None,
                email: "someone@example.org".into(),
            }],
            comment: None,
        },
        Request::ProposeNewTime {
            target: event.clone(),
            start: nail_api::pim::PimTime::utc("2026-10-05T09:00:00"),
            end: nail_api::pim::PimTime::utc("2026-10-05T10:00:00"),
            comment: None,
        },
        Request::RefreshInvitation {
            target: event.clone(),
        },
        Request::RespondToInvitation {
            target: event.clone(),
            response: InvitationResponse::Accept,
            comment: None,
            send: true,
            calendar_id: None,
        },
        Request::SendInvitations {
            event_id: "no-such-event".into(),
            recurrence_id: None,
            attendees: Vec::new(),
            comment: None,
        },
        Request::CancelMeeting {
            event_id: "no-such-event".into(),
            scope: CancelScope::Meeting,
            recurrence_id: None,
            attendees: Vec::new(),
            comment: None,
        },
        Request::RespondToCounter {
            message_id: message.id.clone(),
            accept: false,
            comment: None,
        },
    ];
    for request in mailing {
        assert_eq!(
            error_code(&service.handle_remote(&no_send, request.clone()).await),
            Some(ErrorCode::Forbidden),
            "{request:?}"
        );
        // With `send`, the checks pass (the request then fails on the
        // unknown event / the message without an invitation).
        assert_ne!(
            error_code(&service.handle_remote(&full, request.clone()).await),
            Some(ErrorCode::Forbidden),
            "{request:?}"
        );
    }
    // Answering without mailing needs only `calendar`.
    let quiet = Request::RespondToInvitation {
        target: event,
        response: InvitationResponse::Accept,
        comment: None,
        send: false,
        calendar_id: None,
    };
    assert_ne!(
        error_code(&service.handle_remote(&no_send, quiet).await),
        Some(ErrorCode::Forbidden)
    );
    // Applying a message that is no REFRESH mails nothing.
    let apply = Request::ApplyInvitation {
        message_id: message.id.clone(),
        calendar_id: None,
    };
    assert_ne!(
        error_code(&service.handle_remote(&no_send, apply).await),
        Some(ErrorCode::Forbidden)
    );
}

/// M3c contract (ADR 0072): Exchange requests need their account in the
/// grant (Focused Inbox moves: their messages), and administration where
/// they change account settings; Exchange events follow the account.
#[tokio::test]
async fn remote_exchange_requests_follow_grants() {
    use nail_api::exchange::{
        AutomaticRepliesSettings, ExchangeArea, ExchangeCategorySettings, InferenceClassification,
    };
    let f = setup();
    let service = &f.service;
    let message = demo_messages(&f)[0].clone();
    let (reader, narrow) = reader_and_narrow(&f).await;
    let full = remote_session(&f.service, "full", RemoteAccessPreset::Full.grant()).await;
    let status = Request::GetExchangeStatus {
        account_id: message.account_id.clone(),
    };
    assert_eq!(
        error_code(&service.handle_remote(&narrow, status.clone()).await),
        Some(ErrorCode::Forbidden)
    );
    // Granted: the request reaches the core (which refuses it for an
    // account that is not an Exchange account).
    let reached = |code: Option<ErrorCode>| {
        matches!(code, Some(ErrorCode::NotFound | ErrorCode::InvalidRequest))
    };
    assert!(reached(error_code(
        &service.handle_remote(&reader, status).await
    )));
    // Categories and Focused Inbox need `organize`.
    let category = Request::CreateExchangeCategory {
        account_id: message.account_id.clone(),
        settings: ExchangeCategorySettings::named("Red"),
    };
    assert_eq!(
        error_code(&service.handle_remote(&reader, category.clone()).await),
        Some(ErrorCode::Forbidden)
    );
    assert!(reached(error_code(
        &service.handle_remote(&full, category).await
    )));
    let focus = Request::ClassifyFocused {
        message_ids: vec![message.id.clone()],
        classification: InferenceClassification::Other,
        always: false,
    };
    assert_eq!(
        error_code(&service.handle_remote(&narrow, focus.clone()).await),
        Some(ErrorCode::Forbidden)
    );
    assert!(reached(error_code(
        &service.handle_remote(&full, focus).await
    )));
    // Automatic replies are administration.
    let oof = Request::SetAutomaticReplies {
        account_id: message.account_id.clone(),
        settings: AutomaticRepliesSettings::default(),
    };
    assert_eq!(
        error_code(&service.handle_remote(&reader, oof).await),
        Some(ErrorCode::Forbidden)
    );
    // Events follow the account.
    let changed = nail_api::Event::ExchangeChanged {
        account_id: message.account_id.clone(),
        areas: vec![ExchangeArea::Categories],
    };
    reaches_reader_only(service, &reader, &narrow, changed).await;
}

/// M4a contract (ADR 0079): confirmations and policies are administration
/// over every account; plug-in extensions need full grants; "Send anyway"
/// needs `send`; the events follow.
#[tokio::test]
async fn remote_agent_requests_follow_grants() {
    use nail_api::agents::{ActionActor, ConfirmationFilter};
    let f = setup();
    let service = &f.service;
    let (reader, narrow) = reader_and_narrow(&f).await;
    let admin = admin_session(&f).await;
    let list = Request::ListConfirmations {
        filter: ConfirmationFilter::Pending,
        actor: None,
        before: None,
        limit: 10,
    };
    assert_eq!(
        error_code(&service.handle_remote(&reader, list.clone()).await),
        Some(ErrorCode::Forbidden)
    );
    let answer = service.handle_remote(&admin, list).await;
    assert!(
        matches!(&answer, Response::Confirmations { .. })
            || error_code(&answer) == Some(ErrorCode::ReauthRequired),
        "{answer:?}"
    );
    let annotations = Request::GetMessagePluginAnnotations {
        message_id: demo_messages(&f)[0].id.clone(),
        client_id: None,
    };
    assert_eq!(
        error_code(&service.handle_remote(&narrow, annotations.clone()).await),
        Some(ErrorCode::Forbidden)
    );
    assert!(matches!(
        service.handle_remote(&reader, annotations).await,
        Response::MessagePluginAnnotations { .. }
    ));
    let anyway = Request::OverrideSendVeto {
        veto_id: "v1".into(),
    };
    assert_eq!(
        error_code(&service.handle_remote(&reader, anyway).await),
        Some(ErrorCode::Forbidden)
    );
    let changed = nail_api::Event::ActionPoliciesChanged {
        actor: ActionActor::mcp_client("mcp-1"),
    };
    assert_eq!(service.remote_event(&reader, changed.clone()).await, None);
    assert_eq!(
        service.remote_event(&admin, changed.clone()).await,
        Some(changed)
    );
}

/// M5b (ADR 0109): a remote browser session follows its own light / dark
/// mode instead of the host OS; the host and other sessions keep theirs.
#[tokio::test]
async fn remote_sessions_follow_their_own_browser_appearance() {
    use nail_api::appearance::{Appearance, SystemAppearance};
    use nail_api::{Event, ResolvedTheme};

    fn themes(response: Response) -> Appearance {
        match response {
            Response::Themes { appearance } => *appearance,
            other => panic!("{other:?}"),
        }
    }
    fn theme(response: Response) -> ResolvedTheme {
        match response {
            Response::Config { theme, .. } => *theme,
            other => panic!("{other:?}"),
        }
    }

    let f = setup();
    let service = &f.service;
    let dark = remote_session(&f.service, "dark", RemoteAccessPreset::ReadOnly.grant()).await;
    let other = remote_session(&f.service, "other", RemoteAccessPreset::ReadOnly.grant()).await;

    // Seeded runs see a light host OS: Follow Windows shows Frost.
    let host = themes(request(&f.service, Request::ListThemes).await);
    assert_eq!(host.active, "frost");
    assert_eq!(host.system, Some(SystemAppearance::LIGHT));
    let host_theme = theme(request(&f.service, Request::GetConfig).await);

    // A session that has not reported sees the host's theme, but no OS
    // state of its own (so its UI reports at start).
    let before = themes(service.handle_remote(&dark, Request::ListThemes).await);
    assert_eq!(before.active, "frost");
    assert_eq!(before.system, None);

    let reported = themes(
        service
            .handle_remote(
                &dark,
                Request::ReportSystemAppearance {
                    system: SystemAppearance::DARK,
                },
            )
            .await,
    );
    assert_eq!(reported.active, "graphite");
    assert_eq!(reported.system, Some(SystemAppearance::DARK));
    let dark_theme = theme(service.handle_remote(&dark, Request::GetConfig).await);
    assert_ne!(dark_theme, host_theme);

    // The host and the other session are unchanged.
    assert_eq!(themes(request(&f.service, Request::ListThemes).await), host);
    assert_eq!(
        theme(request(&f.service, Request::GetConfig).await),
        host_theme
    );
    let theirs = themes(service.handle_remote(&other, Request::ListThemes).await);
    assert_eq!(theirs.active, "frost");
    assert_eq!(
        theme(service.handle_remote(&other, Request::GetConfig).await),
        host_theme
    );

    // Theme events are rewritten for the session that sees them.
    let changed = Event::ThemeChanged {
        appearance: Box::new(host.clone()),
    };
    match service.remote_event(&dark, changed.clone()).await {
        Some(Event::ThemeChanged { appearance }) => assert_eq!(appearance.active, "graphite"),
        other => panic!("{other:?}"),
    }
    match service.remote_event(&other, changed).await {
        Some(Event::ThemeChanged { appearance }) => assert_eq!(appearance.active, "frost"),
        other => panic!("{other:?}"),
    }
    let layout = nail_config::default_layout();
    let config_changed = Event::ConfigChanged {
        theme: Box::new(host_theme.clone()),
        layout: Box::new(layout.clone()),
    };
    match service.remote_event(&dark, config_changed).await {
        Some(Event::ConfigChanged { theme, layout: l }) => {
            assert_eq!(*theme, dark_theme);
            assert_eq!(*l, layout);
        }
        other => panic!("{other:?}"),
    }

    // UI-state changes reach every session.
    let ui = Event::UiStateChanged {
        key: "shell.view".into(),
        value: Some(serde_json::json!("calendar")),
    };
    assert_eq!(service.remote_event(&other, ui.clone()).await, Some(ui));
}

/// ADR 0230: a remote session sees the queues of its granted accounts
/// only, in the summary it asks for and in `OpsChanged`; `Resync` reaches
/// every session.
#[tokio::test]
async fn the_queue_summary_is_narrowed_to_granted_accounts() {
    let f = setup();
    let service = &f.service;
    let (reader, narrow) = reader_and_narrow(&f).await;
    // A queued write of the demo account, without waking the engines.
    let message = demo_messages(&f).remove(0);
    service
        .store()
        .enqueue(&nail_store::Operation::UpdateFlags {
            message_id: message.id,
            change: nail_api::FlagChange {
                flagged: Some(true),
                ..nail_api::FlagChange::default()
            },
        })
        .unwrap();
    let summary = service.ops_summary().await.unwrap();
    assert_eq!(summary.waiting(), 1);

    let asked = |ctx| service.handle_remote(ctx, Request::GetOpsSummary);
    assert_eq!(
        asked(&reader).await,
        Response::OpsSummary {
            summary: summary.clone()
        }
    );
    assert_eq!(
        asked(&narrow).await,
        Response::OpsSummary {
            summary: nail_api::OpsSummary::default()
        }
    );

    let event = nail_api::Event::OpsChanged {
        summary: summary.clone(),
    };
    assert_eq!(
        service.remote_event(&reader, event.clone()).await,
        Some(event.clone())
    );
    assert_eq!(
        service.remote_event(&narrow, event).await,
        Some(nail_api::Event::OpsChanged {
            summary: nail_api::OpsSummary::default()
        })
    );
    for ctx in [&reader, &narrow] {
        assert_eq!(
            service.remote_event(ctx, nail_api::Event::Resync).await,
            Some(nail_api::Event::Resync)
        );
    }
}
