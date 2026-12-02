//! The shell's [`DesktopHost`] (M4b WP113, ADR 0087): what the core asks
//! the desktop app about itself — installation facts, the updater, the
//! Run key, the `nail plugin dev` endpoint, default apps — passed to the
//! core as `ServiceOptions::desktop`.
//!
//! Methods are quick (registry reads, state snapshots); the updater and
//! the dev endpoint run in tasks on the shell's runtime and report through
//! the core's notifier.
//!
//! M5c (WP173): pop-out windows ([`crate::popout`]) — `open_pop_out` /
//! `close_pop_out` / `focus_pop_out`, reported as `DesktopChange::PopOut`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use nail_api::desktop::{
    DefaultAppsStatus, DesktopChange, DesktopHost, DesktopNotifier, DesktopSettings,
    HostUpdateState, InstallationInfo, PathPick, UpdateSettings, default_apps_settings_uri,
};
use nail_api::engine::BoxFuture;
use nail_api::platform::{PlatformFeature, PlatformInfo};
#[cfg(windows)]
use nail_api::print::PrintJob;
use nail_api::windows::{PopOutOpen, window_kind};
use nail_api::{ApiError, ErrorCode, LocalizedMessage, PrintJobId};
use nail_core::Service;

use crate::dev_endpoint::DevEndpoint;
use crate::popout::{PopOutManager, PopOutWindows, TauriPopOuts};
use crate::registry::Registry;
use crate::updater::Updater;

/// Opens a URI with the system (the real ones:
/// [`crate::win::open_settings_uri`], [`crate::win::open_link`]).
pub type Opener = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

/// Opens a file with the system's handler for its type
/// ([`crate::win::open_file`]).
pub type FileOpener = Arc<dyn Fn(&Path) -> Result<(), String> + Send + Sync>;

/// The desktop shell's host.
pub struct ShellHost {
    registry: Arc<dyn Registry>,
    installation: InstallationInfo,
    updater: Updater,
    exe: PathBuf,
    data_dir: PathBuf,
    runtime: tokio::runtime::Handle,
    opener: Opener,
    link_opener: Opener,
    file_opener: FileOpener,
    folder_opener: FileOpener,
    notify: OnceLock<DesktopNotifier>,
    service: OnceLock<Service>,
    dev: Mutex<Option<DevEndpoint>>,
    close_to_tray: AtomicBool,
    /// Settings → Default apps was opened: re-read when the user comes back.
    awaiting_default_apps: AtomicBool,
    /// M4c: the app (file dialogs' owner, hidden print windows) and the
    /// WebView2 data folder its windows share.
    app: OnceLock<(tauri::AppHandle, Option<PathBuf>)>,
    /// Print views waiting for `PrintViewReady`.
    print_ready: crate::printing::ReadySignals,
    /// M5c: pop-out windows.
    pop_outs: Arc<PopOutManager>,
}

impl std::fmt::Debug for ShellHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShellHost")
            .field("installation", &self.installation)
            .field("updater", &self.updater)
            .finish_non_exhaustive()
    }
}

/// What the host is built from.
pub struct HostParts {
    /// The registry (real, test root or memory).
    pub registry: Arc<dyn Registry>,
    /// The installation facts (read once at start).
    pub installation: InstallationInfo,
    /// The updater.
    pub updater: Updater,
    /// The executable the Run key starts.
    pub exe: PathBuf,
    /// Where `ui-endpoint.json` goes.
    pub data_dir: PathBuf,
    /// The shell's async runtime.
    pub runtime: tokio::runtime::Handle,
    /// Opens Settings URIs.
    pub opener: Opener,
    /// Opens links clicked in mail (ADR 0206).
    pub link_opener: Opener,
    /// Opens attachments the user clicked (ADR 0211).
    pub file_opener: FileOpener,
    /// Shows one of Nail's own folders in the file manager (R11, ADR 0269:
    /// About's Open buttons; [`crate::win::open_folder`]).
    pub folder_opener: FileOpener,
}

impl std::fmt::Debug for HostParts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostParts")
            .field("exe", &self.exe)
            .field("data_dir", &self.data_dir)
            .finish_non_exhaustive()
    }
}

impl ShellHost {
    /// A new host.
    pub fn new(parts: HostParts) -> Self {
        Self {
            registry: parts.registry,
            installation: parts.installation,
            updater: parts.updater,
            exe: parts.exe,
            data_dir: parts.data_dir,
            pop_outs: PopOutManager::new(parts.runtime.clone()),
            runtime: parts.runtime,
            opener: parts.opener,
            link_opener: parts.link_opener,
            file_opener: parts.file_opener,
            folder_opener: parts.folder_opener,
            notify: OnceLock::new(),
            service: OnceLock::new(),
            dev: Mutex::new(None),
            close_to_tray: AtomicBool::new(DesktopSettings::default().close_to_tray),
            awaiting_default_apps: AtomicBool::new(false),
            app: OnceLock::new(),
            print_ready: crate::printing::ReadySignals::default(),
        }
    }

    /// The app, once built (`webview_dir` = the WebView2 data folder of
    /// its windows, `None` = the default).
    pub fn bind_app(&self, app: tauri::AppHandle, webview_dir: Option<PathBuf>) {
        self.bind_pop_out_windows(Arc::new(TauriPopOuts::new(
            app.clone(),
            webview_dir.clone(),
        )));
        drop(self.app.set((app, webview_dir)));
    }

    /// The OS windows pop-outs open in (the app's, [`Self::bind_app`]; a
    /// fake in tests).
    pub fn bind_pop_out_windows(&self, windows: Arc<dyn PopOutWindows>) {
        self.pop_outs.bind(windows);
    }

    /// The pop-out windows.
    pub fn pop_outs(&self) -> &PopOutManager {
        &self.pop_outs
    }

    /// The main window closes (to the tray or for good): its pop-outs
    /// close with it.
    pub fn main_window_closing(&self) {
        self.pop_outs.close_all();
    }

    /// The main window (the owner of file dialogs): its handle on Windows.
    fn main_window_owner(&self) -> Option<crate::dialog::Owner> {
        use tauri::Manager as _;
        let (app, _) = self.app.get()?;
        let window = app.get_webview_window(crate::shell::MAIN_WINDOW)?;
        #[cfg(windows)]
        {
            window.hwnd().ok().map(|h| h.0 as isize)
        }
        #[cfg(not(windows))]
        {
            Some(window)
        }
    }

    fn localize(&self, id: &str) -> String {
        match self.service.get() {
            Some(service) => service.render_localized(&LocalizedMessage::new(id)),
            None => id.to_owned(),
        }
    }

    /// Loads the print view in a hidden window and writes it as PDF
    /// (WebView2 only; elsewhere the trait's default answers `unsupported`).
    #[cfg(windows)]
    async fn write_pdf(&self, job: &PrintJob, path: &str) -> Result<u64, ApiError> {
        use crate::printing::{PDF_TIMEOUT, READY_TIMEOUT, pdf_error};
        let target = crate::printing::check_target(path)?;
        let (app, webview_dir) =
            self.app.get().cloned().ok_or_else(|| {
                ApiError::new(ErrorCode::Unavailable, "the app is not running yet")
            })?;
        let label = crate::printing::window_label(&job.job_id);
        let ready = self.print_ready.expect(&job.job_id);
        let url = tauri::WebviewUrl::App(crate::printing::view_url(job).into());
        let mut builder =
            crate::background::prepare(tauri::WebviewWindowBuilder::new(&app, &label, url))
                .visible(false)
                .focused(false)
                .skip_taskbar(true);
        if let Some(dir) = webview_dir {
            builder = builder.data_directory(dir);
        }
        let window = builder.build().map_err(pdf_error)?;
        crate::background::conceal(&window);
        let outcome: Result<(), ApiError> = async {
            tokio::time::timeout(READY_TIMEOUT, ready)
                .await
                .map_err(|_| pdf_error("the print view did not finish loading"))?
                .map_err(|_| pdf_error("the print view went away"))?;
            let (tx, rx) = tokio::sync::oneshot::channel();
            let options = job.options.clone();
            let file = target.clone();
            window
                .with_webview(move |webview| {
                    crate::printing::print_webview_to_pdf(&webview, &file, &options, tx);
                })
                .map_err(pdf_error)?;
            tokio::time::timeout(PDF_TIMEOUT, rx)
                .await
                .map_err(|_| pdf_error("WebView2 did not finish the PDF"))?
                .map_err(|_| pdf_error("WebView2 went away"))?
                .map_err(pdf_error)?;
            Ok(())
        }
        .await;
        self.print_ready.forget(&job.job_id);
        if let Err(err) = window.destroy() {
            tracing::warn!(%err, "cannot close the print window");
        }
        outcome?;
        std::fs::metadata(&target)
            .map(|m| m.len())
            .map_err(pdf_error)
    }

    /// The service, once opened (the dev endpoint serves it).
    pub fn bind_service(&self, service: Service) {
        drop(self.service.set(service));
    }

    /// The updater.
    pub fn updater(&self) -> &Updater {
        &self.updater
    }

    /// Whether closing the window keeps Nail in the tray.
    pub fn close_to_tray(&self) -> bool {
        self.close_to_tray.load(Ordering::Relaxed)
    }

    /// The main window got the focus: after Settings → Default apps, tell
    /// the UI to re-read the registration.
    pub fn window_focused(&self) {
        if self.awaiting_default_apps.swap(false, Ordering::Relaxed) {
            self.changed(DesktopChange::DefaultApps);
        }
    }

    fn changed(&self, change: DesktopChange) {
        if let Some(notify) = self.notify.get() {
            notify(change);
        }
    }

    fn lock_dev(&self) -> std::sync::MutexGuard<'_, Option<DevEndpoint>> {
        self.dev
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn set_dev_endpoint(&self, on: bool) -> Result<(), ApiError> {
        let mut dev = self.lock_dev();
        match (on, dev.is_some()) {
            (true, false) => {
                let service = self.service.get().cloned().ok_or_else(|| {
                    ApiError::new(ErrorCode::Unavailable, "the service is not open yet")
                })?;
                let endpoint =
                    DevEndpoint::start(service, &self.data_dir, &self.runtime).map_err(|e| {
                        ApiError::internal(format!("cannot start the plug-in dev endpoint: {e}"))
                    })?;
                *dev = Some(endpoint);
            }
            (false, true) => *dev = None,
            _ => {}
        }
        Ok(())
    }
}

impl DesktopHost for ShellHost {
    fn attach(&self, notify: DesktopNotifier) {
        self.updater.attach(Arc::clone(&notify));
        self.pop_outs.attach(Arc::clone(&notify));
        drop(self.notify.set(notify));
    }

    fn installation(&self) -> InstallationInfo {
        let mut info = self.installation.clone();
        // R11 (ADR 0269): Simple MAPI as Settings → Default apps reads it,
        // now (the user may change the default mail program while Nail
        // runs); nothing where the platform has no Simple MAPI.
        info.mapi = PlatformInfo::current(true)
            .has(PlatformFeature::SimpleMapi)
            .then(|| crate::default_apps::mapi_status(&*self.registry));
        info
    }

    fn update_state(&self) -> HostUpdateState {
        self.updater.state()
    }

    fn apply_update_settings(&self, settings: &UpdateSettings) {
        self.updater.apply_settings(settings);
    }

    fn check_for_updates(&self) -> Result<(), ApiError> {
        self.updater.check()
    }

    fn download_update(&self) -> Result<(), ApiError> {
        self.updater.download()
    }

    fn install_update(&self) -> Result<(), ApiError> {
        self.updater.install()
    }

    fn start_with_windows(&self) -> Option<bool> {
        crate::startup::is_enabled(&*self.registry)
    }

    fn start_with_windows_managed(&self) -> bool {
        crate::startup::machine_enabled(&*self.registry)
    }

    fn apply_desktop_settings(&self, settings: &DesktopSettings) -> Result<(), ApiError> {
        self.close_to_tray
            .store(settings.close_to_tray, Ordering::Relaxed);
        let run_key =
            crate::startup::set_enabled(&*self.registry, &self.exe, settings.start_with_windows)
                .map_err(|e| {
                    ApiError::internal(format!("cannot change the Run key: {e}"))
                        .with_localized(LocalizedMessage::new("desktop-run-key-failed"))
                });
        let dev = self.set_dev_endpoint(settings.plugin_dev_endpoint);
        run_key.and(dev)
    }

    fn dev_endpoint_url(&self) -> Option<String> {
        self.lock_dev().as_ref().map(|d| d.url().to_owned())
    }

    // The system's file dialog exists on every desktop system (Windows: the
    // common item dialog, elsewhere `rfd`, ADR 0211). PDF printing is
    // Windows only (ADR 0202): elsewhere the trait's default answers
    // `unsupported`, and the UI falls back to a browser download.
    fn pick_path<'a>(
        &'a self,
        pick: &'a PathPick,
    ) -> BoxFuture<'a, Result<Option<String>, ApiError>> {
        Box::pin(async move {
            // Test runs (ADR 0146): no file dialog on the user's screen;
            // the pick is cancelled.
            if crate::background::active() {
                tracing::info!("test run: file dialog cancelled");
                return Ok(None);
            }
            let spec = crate::dialog::spec(pick, |id| self.localize(id));
            let owner = self.main_window_owner();
            let (tx, rx) = tokio::sync::oneshot::channel();
            std::thread::Builder::new()
                .name("nail-file-dialog".into())
                .spawn(move || {
                    drop(tx.send(crate::dialog::show(&spec, owner)));
                })
                .map_err(|e| ApiError::internal(format!("cannot open the file dialog: {e}")))?;
            rx.await
                .map_err(|_| ApiError::internal("the file dialog went away"))?
                .map_err(|e| ApiError::internal(format!("the file dialog failed: {e}")))
        })
    }

    #[cfg(windows)]
    fn print_to_pdf<'a>(
        &'a self,
        job: &'a PrintJob,
        path: &'a str,
    ) -> BoxFuture<'a, Result<u64, ApiError>> {
        Box::pin(self.write_pdf(job, path))
    }

    fn print_view_ready(&self, job_id: &PrintJobId) {
        self.print_ready.ready(job_id);
    }

    fn default_apps(&self) -> DefaultAppsStatus {
        crate::default_apps::status(&*self.registry)
    }

    fn open_default_apps_settings(&self) -> Result<(), ApiError> {
        let uri = default_apps_settings_uri(self.installation.scope);
        (self.opener)(&uri).map_err(|e| {
            ApiError::internal(format!("cannot open {uri}: {e}"))
                .with_localized(LocalizedMessage::new("desktop-open-settings-failed"))
        })?;
        self.awaiting_default_apps.store(true, Ordering::Relaxed);
        Ok(())
    }

    fn open_pop_out(&self, open: &PopOutOpen) -> Result<(), ApiError> {
        // Without the UI's title: the window kind's name (`window-<kind>`).
        let title = open
            .title
            .as_deref()
            .and_then(crate::popout::taskbar_title)
            .unwrap_or_else(|| self.localize(&format!("window-{}", window_kind(&open.window))));
        self.pop_outs.open(open, title)
    }

    fn close_pop_out(&self, window: &str) -> Result<(), ApiError> {
        self.pop_outs.close(window)
    }

    fn focus_pop_out(&self, window: &str) -> Result<(), ApiError> {
        self.pop_outs.focus(window)
    }

    fn open_link(&self, url: &str) -> Result<(), ApiError> {
        (self.link_opener)(url).map_err(|e| ApiError::internal(format!("cannot open {url}: {e}")))
    }

    fn open_file(&self, path: &Path) -> Result<(), ApiError> {
        (self.file_opener)(path)
            .map_err(|e| ApiError::internal(format!("cannot open {}: {e}", path.display())))
    }

    fn open_folder(&self, path: &Path) -> Result<(), ApiError> {
        (self.folder_opener)(path)
            .map_err(|e| ApiError::internal(format!("cannot open {}: {e}", path.display())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::{Hive, MemoryRegistry};
    use crate::updater::testing::{FakeBackend, FakeUpdate};
    use nail_api::desktop::{
        InstallKind, InstallScope, UpdateDisabledReason, UpdateState, WindowsArch, registry as keys,
    };
    use nail_api::{Event, Request, Response};
    use pretty_assertions::assert_eq;

    fn installation(disabled: Option<UpdateDisabledReason>) -> InstallationInfo {
        InstallationInfo {
            version: "1.0.0".into(),
            kind: InstallKind::Nsis,
            scope: Some(InstallScope::PerUser),
            architecture: WindowsArch::X64,
            install_dir: Some(r"C:\Nail".into()),
            updates_disabled: disabled,
            mapi: None,
            webview_version: None,
        }
    }

    struct Fixture {
        service: Service,
        host: Arc<ShellHost>,
        registry: Arc<MemoryRegistry>,
        backend: Arc<FakeBackend>,
        opened: Arc<Mutex<Vec<String>>>,
        links: Arc<Mutex<Vec<String>>>,
        files: Arc<Mutex<Vec<PathBuf>>>,
        folders: Arc<Mutex<Vec<PathBuf>>>,
        data: tempfile::TempDir,
        _config: tempfile::TempDir,
    }

    fn fixture(disabled: Option<UpdateDisabledReason>) -> Fixture {
        let data = tempfile::tempdir().unwrap();
        let config = tempfile::tempdir().unwrap();
        let registry = Arc::new(MemoryRegistry::new());
        let backend = Arc::new(FakeBackend::default());
        let opened = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&opened);
        let links = Arc::new(Mutex::new(Vec::new()));
        let link_sink = Arc::clone(&links);
        let files = Arc::new(Mutex::new(Vec::new()));
        let file_sink = Arc::clone(&files);
        let folders = Arc::new(Mutex::new(Vec::new()));
        let folder_sink = Arc::clone(&folders);
        let runtime = tokio::runtime::Handle::current();
        let host = Arc::new(ShellHost::new(HostParts {
            registry: registry.clone(),
            installation: installation(disabled),
            updater: Updater::new(backend.clone(), runtime.clone(), disabled.is_none()),
            exe: PathBuf::from(r"C:\Nail\Nail.exe"),
            data_dir: data.path().to_path_buf(),
            runtime,
            opener: Arc::new(move |uri| {
                sink.lock().unwrap().push(uri.to_owned());
                Ok(())
            }),
            link_opener: Arc::new(move |url| {
                if url.contains("refused.example") {
                    return Err("no browser".into());
                }
                link_sink.lock().unwrap().push(url.to_owned());
                Ok(())
            }),
            file_opener: Arc::new(move |path| {
                if path.extension().is_some_and(|e| e == "refused") {
                    return Err("no handler".into());
                }
                file_sink.lock().unwrap().push(path.to_path_buf());
                Ok(())
            }),
            folder_opener: Arc::new(move |path| {
                if path.ends_with("refused") {
                    return Err("no file manager".into());
                }
                folder_sink.lock().unwrap().push(path.to_path_buf());
                Ok(())
            }),
        }));
        let args = crate::AppArgs::in_dirs(data.path(), config.path(), Some("demo"));
        let mut options = args.service_options().unwrap();
        options.desktop = Some(host.clone());
        let service = Service::open(options).unwrap();
        host.bind_service(service.clone());
        Fixture {
            service,
            host,
            registry,
            backend,
            opened,
            links,
            files,
            folders,
            data,
            _config: config,
        }
    }

    async fn status(service: &Service) -> nail_api::desktop::UpdateStatus {
        match service.handle(Request::GetUpdateStatus).await {
            Response::UpdateStatus { status } => *status,
            other => panic!("{other:?}"),
        }
    }

    /// The core serves the desktop requests through this host: update
    /// check → download → ready, with events.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_core_drives_the_updater_through_the_host() {
        let f = fixture(None);
        f.backend.answer(Ok(Some(FakeUpdate::new("1.1.0"))));
        let mut events = f.service.subscribe();
        let Response::Installation { info } = f.service.handle(Request::GetInstallation).await
        else {
            panic!()
        };
        assert_eq!(info.kind, InstallKind::Nsis);
        let response = f.service.handle(Request::CheckForUpdates).await;
        assert!(
            matches!(response, Response::UpdateStatus { .. }),
            "{response:?}"
        );
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                if matches!(
                    status(&f.service).await.state,
                    UpdateState::ReadyToInstall { .. }
                ) {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        // The host's changes became events.
        let mut saw = false;
        while let Ok(event) = events.try_recv() {
            saw |= matches!(event, Event::UpdateStatusChanged { .. });
        }
        assert!(saw);
        f.service.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_disabled_installation_is_reported_and_refused() {
        let f = fixture(Some(UpdateDisabledReason::MsiManaged));
        assert_eq!(
            status(&f.service).await.state,
            UpdateState::Disabled {
                reason: UpdateDisabledReason::MsiManaged
            }
        );
        let response = f.service.handle(Request::CheckForUpdates).await;
        assert!(
            matches!(
                response,
                Response::Error {
                    code: ErrorCode::Forbidden,
                    ..
                }
            ),
            "{response:?}"
        );
        assert_eq!(*f.backend.asked.lock().unwrap(), 0);
        f.service.shutdown().await;
    }

    /// Settings: the Run key is written and read back, close to tray is
    /// applied, the dev endpoint starts and stops.
    #[tokio::test(flavor = "multi_thread")]
    async fn desktop_settings_reach_the_run_key_and_the_dev_endpoint() {
        let f = fixture(None);
        let settings = DesktopSettings {
            close_to_tray: false,
            start_hidden: true,
            start_with_windows: true,
            plugin_dev_endpoint: true,
        };
        let response = f
            .service
            .handle(Request::SetDesktopSettings {
                settings: settings.clone(),
            })
            .await;
        let Response::DesktopSettings {
            settings: stored,
            dev_endpoint_url,
            start_with_windows_managed,
        } = response
        else {
            panic!("{response:?}")
        };
        assert_eq!(stored, settings);
        assert!(!start_with_windows_managed);
        assert!(!f.host.close_to_tray());
        assert_eq!(
            f.registry
                .string(Hive::CurrentUser, keys::RUN_KEY, keys::RUN_VALUE)
                .as_deref(),
            Some(r#""C:\Nail\Nail.exe" --autostart"#)
        );
        let url = dev_endpoint_url.unwrap();
        assert!(url.starts_with("http://127.0.0.1:"));
        assert!(
            f.data
                .path()
                .join(nail_api::desktop::UI_ENDPOINT_FILE)
                .exists()
        );

        // The user removed the Run entry elsewhere: the Run key wins.
        f.registry
            .delete_value(Hive::CurrentUser, keys::RUN_KEY, keys::RUN_VALUE)
            .unwrap();
        let Response::DesktopSettings { settings: read, .. } =
            f.service.handle(Request::GetDesktopSettings).await
        else {
            panic!()
        };
        assert!(!read.start_with_windows);

        // The MSI's machine-wide Run key: on, and reported as managed.
        f.registry
            .set_string(
                Hive::LocalMachine,
                keys::RUN_KEY,
                keys::RUN_VALUE,
                r#""C:\Program Files\Nail\Nail.exe" --autostart"#,
            )
            .unwrap();
        let Response::DesktopSettings {
            settings: read,
            start_with_windows_managed,
            ..
        } = f.service.handle(Request::GetDesktopSettings).await
        else {
            panic!()
        };
        assert!(read.start_with_windows);
        assert!(start_with_windows_managed);
        f.registry
            .delete_value(Hive::LocalMachine, keys::RUN_KEY, keys::RUN_VALUE)
            .unwrap();

        let response = f
            .service
            .handle(Request::SetDesktopSettings {
                settings: DesktopSettings::default(),
            })
            .await;
        let Response::DesktopSettings {
            dev_endpoint_url, ..
        } = response
        else {
            panic!("{response:?}")
        };
        assert_eq!(dev_endpoint_url, None);
        assert!(
            !f.data
                .path()
                .join(nail_api::desktop::UI_ENDPOINT_FILE)
                .exists()
        );
        assert!(f.host.close_to_tray());
        f.service.shutdown().await;
    }

    async fn window_states(service: &Service) -> nail_api::windows::WindowStates {
        match service.handle(Request::GetWindowStates).await {
            Response::WindowStates { states } => states,
            other => panic!("{other:?}"),
        }
    }

    fn pop_outs(response: Response) -> Vec<nail_api::windows::PopOut> {
        match response {
            Response::PopOuts { pop_outs } => pop_outs,
            other => panic!("{other:?}"),
        }
    }

    /// Waits until the remembered state of `kind` passes `check`.
    async fn wait_for_state(
        service: &Service,
        kind: &str,
        check: impl Fn(&nail_api::windows::WindowState) -> bool,
    ) -> nail_api::windows::WindowState {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                if let Some(state) = window_states(service).await.get(kind)
                    && check(state)
                {
                    return *state;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the state arrives")
    }

    fn pop_out_request(window: &str, title: Option<&str>) -> Request {
        Request::PopOutWindow {
            window: window.into(),
            title: title.map(str::to_owned),
            context: None,
            size: None,
            min_size: None,
        }
    }

    /// The core drives the pop-outs through this host: opened where the
    /// shell placed them, moves remembered per kind, the OS close button
    /// reported, reopened at the remembered place with the kind's title,
    /// returned to the page, and all closed with the main window.
    #[tokio::test(flavor = "multi_thread")]
    async fn pop_outs_round_trip_through_the_core() {
        use crate::popout::testing::FakeWindows;
        use nail_api::windows::{PopOutChange, WindowGeometry, WindowRect};

        let f = fixture(None);
        let fake = FakeWindows::single_monitor();
        f.host.bind_pop_out_windows(fake.clone());
        let mut events = f.service.subscribe();

        let list = pop_outs(
            f.service
                .handle(Request::PopOutWindow {
                    window: "composer:d1".into(),
                    title: Some("Lunch on Friday".into()),
                    context: Some(serde_json::json!({ "draft": "d1" })),
                    size: None,
                    min_size: None,
                })
                .await,
        );
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].context, Some(serde_json::json!({ "draft": "d1" })));
        assert_eq!(fake.labels(), ["popout-composer:d1"]);
        assert_eq!(fake.title_of("popout-composer:d1"), "Lunch on Friday");
        // Where it opened is remembered for the kind.
        let placed = fake.geometry_of("popout-composer:d1");
        let state = wait_for_state(&f.service, "composer", |s| s.pop_out.is_some()).await;
        assert_eq!(state.pop_out, Some(placed));
        assert!(state.popped_out);

        // The user drags it elsewhere.
        let moved = WindowRect {
            x: 1000,
            y: 200,
            width: 800,
            height: 700,
        };
        fake.user_moves("popout-composer:d1", moved, false);
        let state = wait_for_state(&f.service, "composer", |s| {
            s.pop_out.is_some_and(|g| g.rect == moved)
        })
        .await;
        assert_eq!(state.pop_out, Some(WindowGeometry::at(moved)));

        // The OS close button: closed, the kind stays popped out.
        fake.user_closes("popout-composer:d1");
        assert_eq!(
            pop_outs(f.service.handle(Request::ListPopOuts).await).len(),
            0
        );
        assert!(window_states(&f.service).await["composer"].popped_out);

        // Reopened (no title from the UI): the remembered place, the
        // kind's name.
        pop_outs(f.service.handle(pop_out_request("composer:d2", None)).await);
        assert_eq!(
            fake.geometry_of("popout-composer:d2"),
            WindowGeometry::at(moved)
        );
        assert_eq!(fake.title_of("popout-composer:d2"), "New message");
        // Focus from the UI.
        pop_outs(
            f.service
                .handle(Request::FocusPopOut {
                    window: "composer:d2".into(),
                })
                .await,
        );

        // Back into the page.
        let list = pop_outs(
            f.service
                .handle(Request::ReturnPopOut {
                    window: "composer:d2".into(),
                })
                .await,
        );
        assert!(list.is_empty(), "{list:?}");
        assert_eq!(fake.labels().len(), 0);
        assert!(!window_states(&f.service).await["composer"].popped_out);

        // The main window closes: every pop-out goes with it.
        for window in ["settings", "rules"] {
            pop_outs(f.service.handle(pop_out_request(window, None)).await);
        }
        assert_eq!(fake.labels(), ["popout-rules", "popout-settings"]);
        f.host.main_window_closing();
        assert_eq!(fake.labels().len(), 0);
        assert_eq!(
            pop_outs(f.service.handle(Request::ListPopOuts).await).len(),
            0
        );

        let mut changes = Vec::new();
        while let Ok(event) = events.try_recv() {
            if let Event::PopOutChanged { window, change, .. } = event {
                changes.push((window, change));
            }
        }
        for expected in [
            ("composer:d1".to_owned(), PopOutChange::Opened),
            ("composer:d1".to_owned(), PopOutChange::Moved),
            ("composer:d1".to_owned(), PopOutChange::Closed),
            ("composer:d2".to_owned(), PopOutChange::Focused),
            ("composer:d2".to_owned(), PopOutChange::Returned),
            ("settings".to_owned(), PopOutChange::Closed),
            ("rules".to_owned(), PopOutChange::Closed),
        ] {
            assert!(changes.contains(&expected), "{expected:?} in {changes:?}");
        }
        f.service.shutdown().await;
    }

    /// Without the app (or before it runs) pop-outs are unavailable.
    #[tokio::test(flavor = "multi_thread")]
    async fn pop_outs_need_the_app() {
        let f = fixture(None);
        let response = f.service.handle(pop_out_request("settings", None)).await;
        assert!(
            matches!(
                response,
                Response::Error {
                    code: ErrorCode::Unavailable,
                    ..
                }
            ),
            "{response:?}"
        );
        assert_eq!(
            pop_outs(f.service.handle(Request::ListPopOuts).await).len(),
            0
        );
        f.service.shutdown().await;
    }

    /// R11 (ADR 0269): About's "Send to" facts are Settings → Default
    /// apps' check, read live; absent where Simple MAPI does not exist.
    #[tokio::test(flavor = "multi_thread")]
    async fn about_reports_the_mapi_registration_of_default_apps() {
        use crate::registry::{Hive, RegValue};
        use nail_api::mapi::registry as mapi_keys;
        let f = fixture(None);
        let about = async || match f.service.handle(Request::GetAbout).await {
            Response::About { facts } => facts.installation.unwrap().mapi,
            other => panic!("{other:?}"),
        };
        let default_apps = async || match f.service.handle(Request::GetDefaultApps).await {
            Response::DefaultApps { status, .. } => status.mapi,
            other => panic!("{other:?}"),
        };
        let has_mapi = PlatformInfo::current(true).has(PlatformFeature::SimpleMapi);
        assert_eq!(about().await, has_mapi.then_some(default_apps().await));
        f.registry.put(
            Hive::LocalMachine,
            mapi_keys::NAIL_MAIL_CLIENT_KEY,
            mapi_keys::DLL_PATH_EX_VALUE,
            RegValue::Str(r"C:\Nail\mapi\x64\NailMapi.dll".into()),
        );
        f.registry.put(
            Hive::CurrentUser,
            mapi_keys::MAIL_CLIENTS_KEY,
            "",
            RegValue::Str(mapi_keys::CLIENT_NAME.into()),
        );
        let now = default_apps().await;
        assert!(now.registered);
        assert_eq!(now.state, nail_api::desktop::DefaultAppState::Default);
        assert_eq!(
            about().await,
            has_mapi.then_some(now),
            "read live, not at start"
        );
        f.service.shutdown().await;
    }

    /// R11 (ADR 0269): the installer's `Mapi` flag is not the
    /// registration: without the DLL registered About says "not
    /// registered", like Settings → Default apps.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_installers_mapi_flag_does_not_count_as_registered() {
        use crate::registry::{Hive, RegValue};
        let f = fixture(None);
        f.registry.put(
            Hive::LocalMachine,
            keys::INSTALL_KEY,
            keys::MAPI_VALUE,
            RegValue::Num(1),
        );
        let mapi = match f.service.handle(Request::GetAbout).await {
            Response::About { facts } => facts.installation.unwrap().mapi,
            other => panic!("{other:?}"),
        };
        if PlatformInfo::current(true).has(PlatformFeature::SimpleMapi) {
            let mapi = mapi.expect("Simple MAPI facts on Windows");
            assert!(!mapi.registered);
        } else {
            assert_eq!(mapi, None);
        }
        f.service.shutdown().await;
    }

    /// R11 (ADR 0269): About's Open buttons reach the shell's folder opener
    /// with the folder the core resolved; a failing opener is reported.
    #[tokio::test(flavor = "multi_thread")]
    async fn known_folders_open_in_the_file_manager() {
        use nail_api::desktop::KnownFolder;
        let f = fixture(None);
        let open = |folder| Request::OpenKnownFolder { folder };
        assert_eq!(
            f.service.handle(open(KnownFolder::Data)).await,
            Response::Done
        );
        assert_eq!(
            *f.folders.lock().unwrap(),
            [f.data.path().to_path_buf()],
            "the data folder, nothing else"
        );
        // The fixture's install folder does not exist on this machine.
        match f.service.handle(open(KnownFolder::Install)).await {
            Response::Error { code, .. } => assert_eq!(code, ErrorCode::NotFound),
            other => panic!("{other:?}"),
        }
        let refused = f.data.path().join("refused");
        std::fs::create_dir_all(&refused).unwrap();
        assert_eq!(
            f.host.open_folder(&refused).unwrap_err().code,
            ErrorCode::Internal
        );
        f.service.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn default_apps_open_settings_and_refresh_on_return() {
        let f = fixture(None);
        let response = f.service.handle(Request::GetDefaultApps).await;
        let Response::DefaultApps {
            status,
            settings_uri,
        } = response
        else {
            panic!("{response:?}")
        };
        assert!(!status.registered);
        assert_eq!(
            settings_uri,
            "ms-settings:defaultapps?registeredAppUser=Nail"
        );
        let mut events = f.service.subscribe();
        // Coming back without having opened Settings changes nothing.
        f.host.window_focused();
        assert!(matches!(
            f.service.handle(Request::OpenDefaultAppsSettings).await,
            Response::Done
        ));
        assert_eq!(
            *f.opened.lock().unwrap(),
            ["ms-settings:defaultapps?registeredAppUser=Nail"]
        );
        f.host.window_focused();
        f.host.window_focused();
        let mut changes = 0;
        while let Ok(event) = events.try_recv() {
            changes += usize::from(event == Event::DefaultAppsChanged);
        }
        assert_eq!(changes, 1);
        f.service.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn files_go_to_the_systems_handler_and_a_failure_is_reported() {
        let f = fixture(None);
        let path = f
            .data
            .path()
            .join("opened-attachments")
            .join("1")
            .join("a.pdf");
        f.host.open_file(&path).unwrap();
        assert_eq!(*f.files.lock().unwrap(), [path]);
        let error = f
            .host
            .open_file(&f.data.path().join("a.refused"))
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::Internal);
        assert_eq!(f.files.lock().unwrap().len(), 1);
        f.service.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn links_open_with_the_system_and_mailto_goes_to_the_composer() {
        use nail_api::LinkOutcome;
        let f = fixture(None);
        let open = |url: &str| {
            f.service.handle(Request::OpenLink {
                url: url.to_owned(),
            })
        };
        let response = open("https://track.example.net/e/1/click").await;
        assert!(
            matches!(
                &response,
                Response::LinkOpened {
                    outcome: LinkOutcome::Opened
                }
            ),
            "{response:?}"
        );
        assert_eq!(
            *f.links.lock().unwrap(),
            ["https://track.example.net/e/1/click"]
        );
        let response = open("mailto:ada@example.org").await;
        assert!(
            matches!(&response, Response::LinkOpened { outcome: LinkOutcome::Compose { mailto } } if mailto.to == ["ada@example.org"]),
            "{response:?}"
        );
        // Refused schemes never reach the system; a failing system is reported.
        let Response::Error { code, .. } = open("file:///C:/Windows/notepad.exe").await else {
            panic!("a file link was accepted");
        };
        assert_eq!(code, ErrorCode::InvalidRequest);
        let Response::Error { localized, .. } = open("https://refused.example/").await else {
            panic!("a failure was hidden");
        };
        assert_eq!(localized.map(|l| l.id), Some("link-open-failed".to_owned()));
        assert_eq!(f.links.lock().unwrap().len(), 1);
        f.service.shutdown().await;
    }
}
