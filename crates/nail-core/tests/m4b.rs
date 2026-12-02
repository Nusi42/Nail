//! Wave M4b contract (ADR 0087): the desktop requests are served from the
//! store plus the shell's `DesktopHost` (here a fake): installation facts,
//! the updater (policy wins, state checks, settings stored and applied,
//! host changes broadcast), tray / startup settings with the Run key,
//! default apps, the first run; `unsupported` without a host. Simple MAPI:
//! a program's message becomes a saved draft with its files that the UI
//! opens; nothing is sent; errors map to MAPI codes.

#![cfg(test)]

#[expect(dead_code, reason = "each test crate uses part of the shared helpers")]
mod common;
use common::{desktop_service, next_event};
use nail_core::testing::error_of;

use std::sync::{Arc, Mutex};

use nail_api::desktop::{
    DefaultAppState, DefaultAppsStatus, DesktopChange, DesktopHost, DesktopNotifier,
    DesktopSettings, HostUpdateState, InstallKind, InstallScope, InstallationInfo,
    UpdateDisabledReason, UpdateInfo, UpdateSettings, UpdateState, WindowsArch,
};
use nail_api::mapi::{
    MapiAttachment, MapiMessage, MapiRecipient, MapiRecipientClass, MapiResult, MapiUi,
};
use nail_api::{ApiError, ErrorCode, Event, Request, Response};
use nail_core::demo::start_demo_multi;
use nail_core::{Service, ServiceOptions};
use pretty_assertions::assert_eq;

#[derive(Debug, Default)]
struct FakeState {
    installation: Option<InstallationInfo>,
    update: HostUpdateState,
    applied_updates: Vec<UpdateSettings>,
    applied_desktop: Vec<DesktopSettings>,
    run_key: Option<bool>,
    run_key_managed: bool,
    calls: Vec<&'static str>,
    opened_folders: Vec<std::path::PathBuf>,
    refuse_folders: bool,
}

#[derive(Default)]
struct FakeHost {
    state: Mutex<FakeState>,
    notify: Mutex<Option<DesktopNotifier>>,
}

impl std::fmt::Debug for FakeHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FakeHost")
    }
}

impl FakeHost {
    fn with(installation: InstallationInfo) -> Arc<Self> {
        let host = Self::default();
        host.state.lock().unwrap().installation = Some(installation);
        Arc::new(host)
    }
    fn set_update(&self, state: UpdateState) {
        self.state.lock().unwrap().update.state = state;
    }
    fn fire(&self, change: DesktopChange) {
        let notify = self.notify.lock().unwrap().clone().expect("attached");
        notify(change);
    }
    fn calls(&self) -> Vec<&'static str> {
        self.state.lock().unwrap().calls.clone()
    }
}

impl DesktopHost for FakeHost {
    fn attach(&self, notify: DesktopNotifier) {
        *self.notify.lock().unwrap() = Some(notify);
    }
    fn installation(&self) -> InstallationInfo {
        self.state.lock().unwrap().installation.clone().unwrap()
    }
    fn update_state(&self) -> HostUpdateState {
        self.state.lock().unwrap().update.clone()
    }
    fn apply_update_settings(&self, settings: &UpdateSettings) {
        self.state
            .lock()
            .unwrap()
            .applied_updates
            .push(settings.clone());
    }
    fn check_for_updates(&self) -> Result<(), ApiError> {
        let mut state = self.state.lock().unwrap();
        state.calls.push("check");
        state.update.state = UpdateState::Checking;
        Ok(())
    }
    fn download_update(&self) -> Result<(), ApiError> {
        self.state.lock().unwrap().calls.push("download");
        Ok(())
    }
    fn install_update(&self) -> Result<(), ApiError> {
        self.state.lock().unwrap().calls.push("install");
        Ok(())
    }
    fn start_with_windows(&self) -> Option<bool> {
        self.state.lock().unwrap().run_key
    }
    fn start_with_windows_managed(&self) -> bool {
        self.state.lock().unwrap().run_key_managed
    }
    fn apply_desktop_settings(&self, settings: &DesktopSettings) -> Result<(), ApiError> {
        let mut state = self.state.lock().unwrap();
        state.run_key = Some(settings.start_with_windows);
        state.applied_desktop.push(settings.clone());
        Ok(())
    }
    fn dev_endpoint_url(&self) -> Option<String> {
        let state = self.state.lock().unwrap();
        state
            .applied_desktop
            .last()
            .filter(|s| s.plugin_dev_endpoint)
            .map(|_| "http://127.0.0.1:5123/".to_owned())
    }
    fn default_apps(&self) -> DefaultAppsStatus {
        let mut status = DefaultAppsStatus::unregistered();
        status.registered = true;
        status.associations[0].registered = true;
        status.associations[0].state = DefaultAppState::Default;
        status
    }
    fn open_default_apps_settings(&self) -> Result<(), ApiError> {
        self.state.lock().unwrap().calls.push("open-settings");
        Ok(())
    }
    fn open_folder(&self, path: &std::path::Path) -> Result<(), ApiError> {
        let mut state = self.state.lock().unwrap();
        if state.refuse_folders {
            return Err(ApiError::internal("no file manager"));
        }
        state.opened_folders.push(path.to_path_buf());
        Ok(())
    }
}

fn nsis() -> InstallationInfo {
    InstallationInfo {
        version: "1.0.0".into(),
        kind: InstallKind::Nsis,
        scope: Some(InstallScope::PerUser),
        architecture: WindowsArch::X64,
        install_dir: None,
        updates_disabled: None,
        mapi: Some(nail_api::desktop::MapiClientStatus {
            registered: true,
            state: DefaultAppState::Default,
        }),
        webview_version: None,
    }
}

fn msi() -> InstallationInfo {
    InstallationInfo {
        kind: InstallKind::Msi,
        scope: Some(InstallScope::PerMachine),
        updates_disabled: Some(UpdateDisabledReason::MsiManaged),
        ..nsis()
    }
}

fn update() -> UpdateInfo {
    UpdateInfo {
        version: "1.1.0".into(),
        published_at: None,
        notes: Some("Faster search".into()),
        size_bytes: None,
    }
}

fn status_of(response: Response) -> nail_api::UpdateStatus {
    match response {
        Response::UpdateStatus { status } => *status,
        other => panic!("status expected, got {other:?}"),
    }
}

#[tokio::test]
async fn without_the_desktop_only_the_first_run_is_served() {
    let (service, _d, _c) = desktop_service::<FakeHost>(None);
    for request in [
        Request::GetInstallation,
        Request::GetUpdateStatus,
        Request::CheckForUpdates,
        Request::GetDesktopSettings,
        Request::GetDefaultApps,
        Request::OpenDefaultAppsSettings,
    ] {
        assert_eq!(
            error_of(service.handle(request).await),
            (ErrorCode::Unsupported, Some("desktop-unavailable".into()))
        );
    }
    let Response::FirstRun { state } = service.handle(Request::GetFirstRun).await else {
        panic!()
    };
    assert!(!state.completed);
    let Response::FirstRun { state } = service.handle(Request::CompleteFirstRun).await else {
        panic!()
    };
    assert!(state.completed && state.completed_at.is_some());
    let Response::FirstRun { state: again } = service.handle(Request::GetFirstRun).await else {
        panic!()
    };
    assert_eq!(again, state);
}

/// R9 (ADR 0259): About Nail is answered with and without the desktop
/// shell; its desktop facts only with it.
#[tokio::test]
async fn about_nail_names_the_build_with_and_without_the_desktop() {
    use nail_api::about::{AboutHost, BuildChannel, BuildInfo, NAIL_LICENCE};
    async fn about(service: &Service) -> nail_api::about::AboutFacts {
        match service.handle(Request::GetAbout).await {
            Response::About { facts } => *facts,
            other => panic!("{other:?}"),
        }
    }
    let (served, _d, _c) = nail_core::testing::TempService::quiet_with(&[], |o| {
        o.build = BuildInfo::new(
            "0.8.14",
            Some("0123456789abcdef"),
            Some("2026-12-01T09:00:00Z"),
            false,
        );
    })
    .into_parts();
    let facts = about(&served).await;
    assert_eq!(facts.host, AboutHost::Server);
    assert_eq!(facts.build.commit.as_deref(), Some("0123456789abcdef"));
    assert_eq!(facts.build.channel, BuildChannel::Stable);
    assert_eq!(facts.installation, None);
    assert_eq!(facts.licence, NAIL_LICENCE);
    assert!(facts.data_dir.is_some());
    // The system and the core's own components (P4).
    assert!(facts.os.as_deref().is_some_and(|os| !os.trim().is_empty()));
    let components: Vec<_> = facts.components.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(components, ["Nail Client API", "Nail database"]);

    let (desktop, _d2, _c2) = desktop_service(Some(FakeHost::with(nsis())));
    let facts = about(&desktop).await;
    assert_eq!(facts.host, AboutHost::Desktop);
    assert_eq!(facts.installation, Some(nsis()));
    assert_eq!(facts.build, BuildInfo::unknown());
}

/// R11 (ADR 0269): the third-party licences are the list the binary
/// passes, in every mode; a build without one answers `null`. Known folders
/// need the desktop shell.
#[tokio::test]
async fn third_party_licences_and_known_folders() {
    use nail_api::about::{PackageEcosystem, ThirdPartyLicences, ThirdPartyPackage};
    use nail_api::desktop::KnownFolder;
    let list = ThirdPartyLicences {
        packages: vec![ThirdPartyPackage {
            name: "serde".into(),
            version: "1.0.0".into(),
            licence: Some("MIT OR Apache-2.0".into()),
            url: Some("https://github.com/serde-rs/serde".into()),
            ecosystem: PackageEcosystem::Cargo,
        }],
    };
    let (with_list, _d, _c) = nail_core::testing::TempService::quiet_with(&[], |o| {
        o.third_party_licences = Some(Arc::new(list.clone()));
    })
    .into_parts();
    match with_list.handle(Request::GetThirdPartyLicences).await {
        Response::ThirdPartyLicences { licences } => assert_eq!(licences.as_deref(), Some(&list)),
        other => panic!("{other:?}"),
    }
    let (development, _d2, _c2) = desktop_service::<FakeHost>(None);
    assert!(matches!(
        development.handle(Request::GetThirdPartyLicences).await,
        Response::ThirdPartyLicences { licences: None }
    ));
    let refused = development
        .handle(Request::OpenKnownFolder {
            folder: KnownFolder::Data,
        })
        .await;
    assert_eq!(
        error_of(refused),
        (ErrorCode::Unsupported, Some("desktop-unavailable".into()))
    );
}

/// R11 (ADR 0269): `OpenKnownFolder` opens only the install, data and log
/// folders the core resolves; an unknown or missing one is `not_found`, a
/// failing file manager `unavailable`.
#[tokio::test]
async fn known_folders_open_only_nails_own_folders() {
    use nail_api::desktop::KnownFolder;
    let install = tempfile::tempdir().unwrap();
    let host = FakeHost::with(InstallationInfo {
        install_dir: Some(install.path().display().to_string()),
        ..nsis()
    });
    let (service, data, _c) = desktop_service(Some(host.clone()));
    let open = |folder| Request::OpenKnownFolder { folder };
    assert_eq!(
        service.handle(open(KnownFolder::Install)).await,
        Response::Done
    );
    assert_eq!(
        service.handle(open(KnownFolder::Data)).await,
        Response::Done
    );
    // No log file yet: the log folder is not there.
    let logs = data.path().join(nail_api::connlog::LOG_DIR);
    if !logs.exists() {
        assert_eq!(
            error_of(service.handle(open(KnownFolder::Logs)).await),
            (ErrorCode::NotFound, Some("known-folder-missing".into()))
        );
        std::fs::create_dir_all(&logs).unwrap();
    }
    assert_eq!(
        service.handle(open(KnownFolder::Logs)).await,
        Response::Done
    );
    assert_eq!(
        host.state.lock().unwrap().opened_folders,
        [
            install.path().to_path_buf(),
            data.path().to_path_buf(),
            logs
        ]
    );
    // A build without an install folder (development) or one that is gone.
    let gone = install.path().join("gone").display().to_string();
    for install_dir in [None, Some(gone)] {
        host.state.lock().unwrap().installation = Some(InstallationInfo {
            install_dir,
            ..nsis()
        });
        assert_eq!(
            error_of(service.handle(open(KnownFolder::Install)).await),
            (ErrorCode::NotFound, Some("known-folder-missing".into()))
        );
    }
    host.state.lock().unwrap().refuse_folders = true;
    assert_eq!(
        error_of(service.handle(open(KnownFolder::Data)).await),
        (
            ErrorCode::Unavailable,
            Some("known-folder-open-failed".into())
        )
    );
    assert_eq!(host.state.lock().unwrap().opened_folders.len(), 3);
}

/// ADR 0202: the desktop app's features (start with the system, default
/// apps, Simple MAPI) are reported only with a desktop host, and only where
/// the system has them.
#[tokio::test]
async fn the_platform_reports_desktop_features_with_a_host() {
    use nail_api::platform::{PlatformFeature, PlatformInfo};
    async fn platform(service: &Service) -> PlatformInfo {
        match service.handle(Request::GetConfig).await {
            Response::Config { platform, .. } => platform,
            other => panic!("{other:?}"),
        }
    }
    let (with_host, _d, _c) = desktop_service(Some(FakeHost::with(nsis())));
    let (without, _d2, _c2) = desktop_service::<FakeHost>(None);
    let desktop = platform(&with_host).await;
    let served = platform(&without).await;
    assert_eq!(desktop, PlatformInfo::current(true));
    assert_eq!(served, PlatformInfo::current(false));
    assert_eq!(desktop.has(PlatformFeature::StartWithSystem), cfg!(windows));
    assert!(!served.has(PlatformFeature::DefaultApps));
}

#[tokio::test]
async fn the_updater_follows_settings_and_states() {
    let host = FakeHost::with(nsis());
    let (service, _d, _c) = desktop_service(Some(host.clone()));
    // The stored (default) settings reach the host when the core opens.
    assert_eq!(
        host.state.lock().unwrap().applied_updates,
        vec![UpdateSettings::default()]
    );
    let Response::Installation { info } = service.handle(Request::GetInstallation).await else {
        panic!()
    };
    assert_eq!(*info, nsis());

    let status = status_of(service.handle(Request::GetUpdateStatus).await);
    assert_eq!(status.state, UpdateState::Idle);
    assert_eq!(status.current_version, "1.0.0");

    let mut events = service.subscribe();
    let manual = UpdateSettings {
        auto_download: false,
        ..UpdateSettings::default()
    };
    let status = status_of(
        service
            .handle(Request::SetUpdateSettings {
                settings: manual.clone(),
            })
            .await,
    );
    assert_eq!(status.settings, manual);
    assert!(matches!(
        next_event(&mut events).await,
        Event::UpdateStatusChanged { .. }
    ));
    assert_eq!(
        host.state.lock().unwrap().applied_updates.last(),
        Some(&manual)
    );

    // Nothing to download or install yet.
    assert_eq!(
        error_of(service.handle(Request::DownloadUpdate).await).0,
        ErrorCode::Conflict
    );
    assert_eq!(
        error_of(service.handle(Request::InstallUpdate).await).0,
        ErrorCode::Conflict
    );
    let status = status_of(service.handle(Request::CheckForUpdates).await);
    assert_eq!(status.state, UpdateState::Checking);
    assert_eq!(
        error_of(service.handle(Request::CheckForUpdates).await).0,
        ErrorCode::Conflict
    );

    // The host found one and reports it.
    host.set_update(UpdateState::Available { update: update() });
    host.fire(DesktopChange::Update);
    let Event::UpdateStatusChanged { status } = next_event(&mut events).await else {
        panic!()
    };
    assert_eq!(status.state, UpdateState::Available { update: update() });
    assert_eq!(status.settings, manual);
    status_of(service.handle(Request::DownloadUpdate).await);
    host.set_update(UpdateState::ReadyToInstall { update: update() });
    assert_eq!(service.handle(Request::InstallUpdate).await, Response::Done);
    assert_eq!(host.calls(), ["check", "download", "install"]);
}

#[tokio::test]
async fn policy_disables_the_updater() {
    let host = FakeHost::with(msi());
    host.set_update(UpdateState::Available { update: update() });
    let (service, _d, _c) = desktop_service(Some(host.clone()));
    let status = status_of(service.handle(Request::GetUpdateStatus).await);
    assert_eq!(
        status.state,
        UpdateState::Disabled {
            reason: UpdateDisabledReason::MsiManaged
        }
    );
    for request in [
        Request::CheckForUpdates,
        Request::DownloadUpdate,
        Request::InstallUpdate,
    ] {
        assert_eq!(
            error_of(service.handle(request).await),
            (
                ErrorCode::Forbidden,
                Some("update-disabled-msi-managed".into())
            )
        );
    }
    // The settings are still stored; the updater stays off.
    let quiet = UpdateSettings {
        auto_check: false,
        ..UpdateSettings::default()
    };
    let status = status_of(
        service
            .handle(Request::SetUpdateSettings {
                settings: quiet.clone(),
            })
            .await,
    );
    assert_eq!(status.settings, quiet);
    assert!(matches!(status.state, UpdateState::Disabled { .. }));
    assert_eq!(host.calls().len(), 0);
}

#[tokio::test]
async fn desktop_settings_are_stored_and_applied() {
    let host = FakeHost::with(nsis());
    let (service, _d, _c) = desktop_service(Some(host.clone()));
    let Response::DesktopSettings {
        settings,
        dev_endpoint_url,
        start_with_windows_managed,
    } = service.handle(Request::GetDesktopSettings).await
    else {
        panic!()
    };
    assert_eq!(settings, DesktopSettings::default());
    assert_eq!(dev_endpoint_url, None);
    assert!(!start_with_windows_managed);
    // The MSI's machine-wide Run key: the UI learns why the switch stays on.
    host.state.lock().unwrap().run_key_managed = true;
    let Response::DesktopSettings {
        start_with_windows_managed,
        ..
    } = service.handle(Request::GetDesktopSettings).await
    else {
        panic!()
    };
    assert!(start_with_windows_managed);
    host.state.lock().unwrap().run_key_managed = false;

    // The installer's Run key wins over the stored value.
    host.state.lock().unwrap().run_key = Some(true);
    assert!(service.desktop_settings().await.unwrap().start_with_windows);

    let mut events = service.subscribe();
    let wanted = DesktopSettings {
        close_to_tray: false,
        start_hidden: false,
        start_with_windows: false,
        plugin_dev_endpoint: true,
    };
    let Response::DesktopSettings {
        settings,
        dev_endpoint_url,
        ..
    } = service
        .handle(Request::SetDesktopSettings {
            settings: wanted.clone(),
        })
        .await
    else {
        panic!()
    };
    assert_eq!(settings, wanted);
    assert_eq!(dev_endpoint_url.as_deref(), Some("http://127.0.0.1:5123/"));
    assert_eq!(next_event(&mut events).await, Event::DesktopSettingsChanged);
    assert_eq!(host.state.lock().unwrap().applied_desktop, vec![wanted]);

    host.fire(DesktopChange::DefaultApps);
    assert_eq!(next_event(&mut events).await, Event::DefaultAppsChanged);
    host.fire(DesktopChange::Settings);
    assert_eq!(next_event(&mut events).await, Event::DesktopSettingsChanged);
}

#[tokio::test]
async fn default_apps_come_from_the_host() {
    let host = FakeHost::with(msi());
    let (service, _d, _c) = desktop_service(Some(host.clone()));
    let Response::DefaultApps {
        status,
        settings_uri,
    } = service.handle(Request::GetDefaultApps).await
    else {
        panic!()
    };
    assert!(status.registered && status.is_default_mail_app());
    assert_eq!(
        settings_uri,
        "ms-settings:defaultapps?registeredAppMachine=Nail"
    );
    assert_eq!(
        service.handle(Request::OpenDefaultAppsSettings).await,
        Response::Done
    );
    assert_eq!(host.calls(), ["open-settings"]);
}

fn mapi_message(attachments: Vec<MapiAttachment>) -> MapiMessage {
    MapiMessage {
        subject: Some("Quarterly report".into()),
        body: Some("Please find the report attached.".into()),
        recipients: vec![
            MapiRecipient {
                class: MapiRecipientClass::To,
                name: Some("Ada".into()),
                address: Some("SMTP:ada@example.org".into()),
            },
            MapiRecipient {
                class: MapiRecipientClass::Bcc,
                name: None,
                address: Some("boss@example.org".into()),
            },
        ],
        attachments,
        ui: MapiUi::None,
        program: Some("EXCEL.EXE".into()),
    }
}

#[tokio::test]
async fn a_mapi_message_becomes_a_draft_the_ui_opens() {
    let demo = start_demo_multi().await.unwrap();
    let data = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    demo.write_config(config.path()).unwrap();
    let mut options = demo.service_options(ServiceOptions::new(data.path(), config.path()));
    options.start_engines = false;
    let service = Service::open(options).unwrap();

    let files = tempfile::tempdir().unwrap();
    let path = files.path().join("~report.tmp");
    std::fs::write(&path, b"col1,col2\n1,2\n").unwrap();
    let message = mapi_message(vec![MapiAttachment {
        path: path.display().to_string(),
        file_name: Some("Report.csv".into()),
    }]);
    let mut events = service.subscribe();
    assert_eq!(service.submit_mapi(message).await, MapiResult::Success);
    // The caller may delete its file now: the draft has the content.
    std::fs::remove_file(&path).unwrap();
    assert_eq!(next_event(&mut events).await, Event::LaunchRequested);
    let (draft, program) = nail_core::demo::take_program_draft(&service).await.unwrap();
    assert_eq!(program.as_deref(), Some("EXCEL.EXE"));
    assert_eq!(draft.subject, "Quarterly report");
    assert_eq!(draft.to[0].email, "ada@example.org");
    assert_eq!(draft.to[0].name.as_deref(), Some("Ada"));
    assert_eq!(draft.bcc[0].email, "boss@example.org");
    assert!(draft.text.starts_with("Please find the report attached."));
    assert_eq!(draft.attachments.len(), 1);
    assert_eq!(draft.attachments[0].filename, "Report.csv");
    assert_ne!(draft.identity_id.as_str().len(), 0);
    // Nothing was queued for sending.
    let Response::Outbox { entries } = service.handle(Request::ListOutbox).await else {
        panic!()
    };
    assert!(entries.is_empty(), "{entries:?}");
}

#[tokio::test]
async fn mapi_errors_map_to_mapi_codes() {
    let (service, _d, _c) = desktop_service::<FakeHost>(None);
    let files = tempfile::tempdir().unwrap();
    let missing = files.path().join("gone.pdf");
    assert_eq!(
        service
            .submit_mapi(mapi_message(vec![MapiAttachment {
                path: missing.display().to_string(),
                file_name: None,
            }]))
            .await,
        MapiResult::AttachmentNotFound
    );
    assert_eq!(
        service
            .submit_mapi(mapi_message(vec![MapiAttachment {
                path: files.path().display().to_string(),
                file_name: None,
            }]))
            .await,
        MapiResult::AttachmentOpenFailure
    );
    let mut bad = mapi_message(vec![]);
    bad.recipients[0].address = Some("not an address".into());
    bad.recipients[0].name = None;
    assert_eq!(service.submit_mapi(bad).await, MapiResult::InvalidRecips);
    // No account to write from.
    assert_eq!(
        service.submit_mapi(mapi_message(vec![])).await,
        MapiResult::LoginFailure
    );
    assert_eq!(
        service.handle(Request::TakeLaunchRequests).await,
        Response::LaunchRequests { requests: vec![] }
    );
}
