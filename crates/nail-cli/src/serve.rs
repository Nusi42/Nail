//! `nail serve`.

use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nail_api::LocalizedMessage;
use nail_core::demo::DemoMulti;
use nail_core::{Service, ServiceOptions, paths};
use nail_server::{
    RemoteUiHost, RemoteUiOptions, Server, ServerOptions, TestControl, TransportOptions,
};
use nail_store::DataDirLock;

use crate::cli::{DEFAULT_PORT, Seed, ServeArgs};
use crate::messages::{self, Localized};

/// Environment variable naming the UI directory.
pub(crate) const UI_DIR_ENV: &str = "NAIL_UI_DIR";

/// The directories of a run. A seeded (demo) run never falls back to the
/// real data and config directories: missing ones are temporary and go
/// away with this value.
pub(crate) struct Dirs {
    pub data: PathBuf,
    pub config: PathBuf,
    _temp: Option<tempfile::TempDir>,
}

/// `--data-dir` / `--config-dir`, else temporary directories for a demo
/// seed, else the platform defaults.
pub(crate) fn resolve_dirs(
    data_dir: Option<PathBuf>,
    config_dir: Option<PathBuf>,
    seed: Option<Seed>,
) -> anyhow::Result<Dirs> {
    let temp = if seed.is_some() && (data_dir.is_none() || config_dir.is_none()) {
        let dir = tempfile::Builder::new()
            .prefix("nail-demo-")
            .tempdir()
            .localized(|| LocalizedMessage::new("cli-demo-temp-dir"))?;
        tracing::info!(dir = %dir.path().display(), "demo run in a temporary directory");
        Some(dir)
    } else {
        None
    };
    // The portable zip keeps everything beside the app (`bin\nail.exe`
    // next to the `portable` marker's directory).
    let portable = std::env::current_exe()
        .ok()
        .and_then(|exe| portable_root_beside(&exe));
    let pick =
        |given: Option<PathBuf>, sub: &str, default: fn() -> Option<PathBuf>, flag: &str| match (
            given, &temp, &portable,
        ) {
            (Some(dir), _, _) => Ok(dir),
            (None, Some(temp), _) => Ok(temp.path().join(sub)),
            (None, None, Some(root)) => Ok(root.join(sub)),
            (None, None, None) => default()
                .localized(|| LocalizedMessage::new("cli-no-default-dir").arg("flag", flag)),
        };
    Ok(Dirs {
        data: pick(data_dir, "data", paths::default_data_dir, "--data-dir")?,
        config: pick(
            config_dir,
            "config",
            paths::default_config_dir,
            "--config-dir",
        )?,
        _temp: temp,
    })
}

/// Name of the portable build's marker file (as the desktop app's
/// `portable::MARKER`).
pub(crate) const PORTABLE_MARKER: &str = "portable";

/// The portable build's root for `nail` at `exe`: in the portable zip the
/// CLI is `<root>\bin\nail.exe` and the marker is `<root>\portable`; data
/// and config then default to `<root>\data` and `<root>\config`, like the
/// desktop app's.
pub(crate) fn portable_root_beside(exe: &Path) -> Option<PathBuf> {
    let root = exe.parent()?.parent()?;
    root.join(PORTABLE_MARKER)
        .is_file()
        .then(|| root.to_path_buf())
}

/// Writes the demo-multi `accounts.kdl` into `config_dir`. Refuses a
/// directory whose `accounts.kdl` is not a demo one: the run would replace
/// its accounts' secrets with the demo keychain and write demo
/// state next to real accounts. An earlier demo file is replaced (its mock
/// server ports are gone).
pub(crate) fn write_demo_multi_config(demo: &DemoMulti, config_dir: &Path) -> anyhow::Result<()> {
    let path = config_dir.join("accounts.kdl");
    if let Ok(existing) = std::fs::read_to_string(&path)
        && !existing.starts_with(nail_core::demo::MULTI_CONFIG_MARKER)
    {
        return Err(messages::error(
            LocalizedMessage::new("cli-demo-real-accounts").arg("path", path.display().to_string()),
        ));
    }
    std::fs::create_dir_all(config_dir)
        .and_then(|()| std::fs::write(&path, demo.accounts_kdl()))
        .localized(|| {
            LocalizedMessage::new("cli-cannot-write").arg("path", path.display().to_string())
        })
}

/// What a `nail serve` session may start on this machine. Seeded (demo,
/// test) runs open no browser. No run opens an editor: the UI runs in a
/// browser that may be on another machine, so `OpenConfigFile` answers
/// `unsupported` there (ADR 0026, userDocs "customization").
fn browser_mode(options: &mut ServiceOptions, seed: Option<Seed>) {
    options.open_browser = seed.is_none();
    options.open_editor = false;
}

pub(crate) async fn run(args: ServeArgs) -> anyhow::Result<()> {
    let dirs = resolve_dirs(args.data_dir, args.config_dir, args.seed)?;
    let (data_dir, config_dir) = (dirs.data.clone(), dirs.config.clone());
    // One process per data directory (a headless `nail mcp` included).
    let lock = DataDirLock::acquire(&data_dir, "serve")?;
    // ADR 0190: the application log (redacted) next to the data.
    match nail_core::logs::attach_file(&data_dir) {
        Ok(path) => tracing::info!(log = %path.display(), "writing the application log"),
        Err(err) => tracing::warn!(%err, "cannot write the application log"),
    }
    let ui_dir = resolve_ui_dir(
        args.ui_dir,
        std::env::var_os(UI_DIR_ENV).map(PathBuf::from),
        std::env::current_exe().ok().as_deref(),
    );
    tracing::info!(data = %data_dir.display(), config = %config_dir.display(), ui = ?ui_dir, "starting");

    let mut options = ServiceOptions::new(&data_dir, &config_dir);
    options.build = nail_build_info::build_info!();
    options.third_party_licences =
        nail_core::third_party_licences_from_json(nail_build_info::third_party_licences!());
    options.locale = args.locale;
    options.watch_config = !args.no_watch;
    browser_mode(&mut options, args.seed);

    // Seeded runs keep secrets in the data directory's demo keychain file,
    // trust only the test CA and look up no keys online.
    if args.seed.is_some() {
        // Kept in the (temporary or given) data directory so a restart of
        // a seeded run finds them again (M4c recovery-key scenario); never
        // the OS keychain.
        options.secrets = Some(Arc::new(nail_core::demo::FileSecretStore::open(
            data_dir.join(nail_core::demo::DEMO_KEYCHAIN_FILE),
        )));
        options = nail_core::demo::demo_options(options);
    }
    // demo-multi: mock servers first, the service is pointed at them.
    let mut demo_multi = None;
    if args.seed == Some(Seed::DemoMulti) {
        // P2: the seeds show the demo conversations too.
        let demo = Box::pin(nail_core::demo::start_demo_multi_with(
            nail_core::demo::DemoMail::WithConversations,
        ))
        .await?;
        write_demo_multi_config(&demo, &config_dir)?;
        options = demo.service_options(options);
        tracing::info!(
            imap = %demo.work.addr(),
            pop3 = %demo.home.addr(),
            smtp = %demo.smtp.addr(),
            "demo-multi mock servers running"
        );
        demo_multi = Some(Arc::new(demo));
    }
    let service = Service::open(options).localized(|| {
        LocalizedMessage::new("cli-cannot-open-data-dir").arg("dir", data_dir.display().to_string())
    })?;

    if let Some(demo) = &demo_multi {
        demo.seed_security(&service).await?;
    }
    // Files and links to open, as the desktop shell hands them over (M3a).
    service.push_launch_requests(nail_core::launch_args::from_args(&args.launch));

    // Keeps the mock IMAP server alive for the lifetime of `serve`.
    let mut _demo_imap = None;
    match args.seed {
        Some(Seed::Demo) => {
            let seed = {
                let service = service.clone();
                tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
                    let seed = nail_core::demo::seed_demo_with(
                        service.store(),
                        service.blobs(),
                        nail_core::demo::DemoMail::WithConversations,
                    )?;
                    // The seed goes straight into the store: index it too.
                    service.rebuild_search_index()?;
                    Ok(seed)
                })
                .await??
            };
            tracing::info!(messages = seed.messages, "demo data loaded");
        }
        Some(Seed::DemoImap) => {
            let demo =
                nail_core::demo::start_demo_imap_with(nail_core::demo::DemoMail::WithConversations)
                    .await?;
            tracing::info!(addr = %demo.server.addr(), "demo IMAP server running");
            let id = demo.account.id.clone();
            service
                .add_imap_account(demo.account.clone(), demo.settings.clone())
                .await?;
            service.start_sync(Some(id)).await?;
            _demo_imap = Some(demo);
        }
        Some(Seed::DemoMulti) | None => {}
    }

    // The MCP server (ADR 0025), with the core as its data provider; agents
    // find it through the endpoint file in the data directory.
    let mcp = if args.no_mcp {
        None
    } else {
        let endpoint = nail_mcp::endpoint::endpoint_path(&data_dir);
        let settings = service
            .store()
            .call(nail_store::Store::mcp_settings)
            .await?;
        let port = nail_mcp::configured_port(&settings, args.mcp_port);
        let running = service
            .start_mcp_server(port, Some(endpoint))
            .await
            .map_err(|err| messages::mcp_start_failed(port, err.into()))?;
        tracing::info!(url = %running.url(), "MCP server running");
        Some(running)
    };

    let test_control = demo_multi
        .clone()
        .map(|demo| -> Arc<dyn TestControl> { Arc::new(DemoControl(demo, service.clone())) });
    // The local UI: loopback, no login, with the remote-content proxy.
    // No fixed development ports: without `--port`, a taken 4780 falls back
    // to a free port (the printed URL and the endpoint file name it).
    let server = bind_with_fallback(args.port, DEFAULT_PORT, |port| {
        Server::bind_with(
            service.clone(),
            ServerOptions {
                addr: SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
                ui_dir: ui_dir.clone(),
                test_control: test_control.clone(),
            },
            TransportOptions {
                proxy: service.remote_proxy(),
                ..TransportOptions::default()
            },
        )
    })
    .await?;
    // The remote UI (TLS + login), when enabled in the settings; the
    // desktop's settings start, restart and stop it (ADR 0041).
    let remote_ui = RemoteUiHost::start(service.clone(), RemoteUiOptions::new(ui_dir));
    let url = server.url();
    // `nail plugin dev` finds this Nail through the data directory.
    let _endpoint = match crate::plugin::UiEndpoint::write(&data_dir, &url) {
        Ok(endpoint) => Some(endpoint),
        Err(err) => {
            tracing::warn!(%err, "cannot write the UI endpoint file");
            None
        }
    };
    // The URL is the only thing written to stdout, so scripts (and the
    // Playwright harness) can read it.
    {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{url}")?;
        out.flush()?;
    }
    if args.open
        && let Err(err) = open::that_detached(&url)
    {
        tracing::warn!(%err, "cannot open the browser");
    }

    server
        .run_until(async {
            match tokio::signal::ctrl_c().await {
                Ok(()) => tracing::info!("shutting down"),
                Err(err) => tracing::error!(%err, "cannot listen for Ctrl+C"),
            }
        })
        .await?;
    drop(remote_ui);
    if let Some(mcp) = mcp {
        mcp.shutdown().await;
    }
    service.shutdown().await;
    drop(demo_multi);
    drop(lock);
    drop(dirs);
    Ok(())
}

/// Ports `nail serve` tries in order: only an explicit `--port`; else the
/// default port, then any free port (0).
pub(crate) fn port_candidates(explicit: Option<u16>, default: u16) -> Vec<u16> {
    match explicit {
        Some(port) => vec![port],
        None => vec![default, 0],
    }
}

/// Whether a failed bind means "this port is taken" (or reserved, which
/// Windows reports as access denied), so the next candidate may be tried.
pub(crate) fn is_port_taken(err: &nail_server::ServerError) -> bool {
    matches!(
        err,
        nail_server::ServerError::Bind { source, .. }
            if matches!(
                source.kind(),
                std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied
            )
    )
}

/// Binds the first free candidate of [`port_candidates`]. Only a taken
/// default port falls back; every other error (and a taken explicit port)
/// is returned.
pub(crate) async fn bind_with_fallback<T, F, Fut>(
    explicit: Option<u16>,
    default: u16,
    mut bind: F,
) -> Result<T, nail_server::ServerError>
where
    F: FnMut(u16) -> Fut,
    Fut: Future<Output = Result<T, nail_server::ServerError>>,
{
    let candidates = port_candidates(explicit, default);
    let last = candidates.len() - 1;
    for (index, port) in candidates.into_iter().enumerate() {
        match bind(port).await {
            Ok(bound) => return Ok(bound),
            Err(err) if index < last && is_port_taken(&err) => {
                tracing::warn!(port, %err, "port taken; using a free port");
            }
            Err(err) => return Err(err),
        }
    }
    unreachable!("port_candidates is never empty")
}

/// The demo-multi mock servers as the server's test hooks.
struct DemoControl(Arc<DemoMulti>, Service);

impl TestControl for DemoControl {
    fn control(
        &self,
        command: &str,
        args: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let answer = self.0.control(command, args)?;
        if matches!(command, "clock-set" | "clock-advance") {
            // Plug-in jobs due at the new time run now (M4a).
            self.1.clock_moved();
        }
        Ok(answer)
    }
}

/// The UI directory: `--ui-dir`, else `$NAIL_UI_DIR`, else `ui` next to the
/// executable, else `ui` in its parent directory (the installed and
/// portable layouts: `<Nail>\bin\nail.exe` beside `<Nail>\ui`), else the
/// repository's `ui/dist` (development builds). Candidates without an
/// `index.html` are skipped (except an explicit `--ui-dir`, which is used
/// as given).
pub(crate) fn resolve_ui_dir(
    arg: Option<PathBuf>,
    env: Option<PathBuf>,
    exe: Option<&Path>,
) -> Option<PathBuf> {
    if arg.is_some() {
        return arg;
    }
    let exe_dir = exe.and_then(Path::parent);
    let beside_exe = exe_dir.map(|dir| dir.join("ui"));
    let install_root = exe_dir.and_then(Path::parent).map(|dir| dir.join("ui"));
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/dist");
    env.into_iter()
        .chain(beside_exe)
        .chain(install_root)
        .chain(std::iter::once(repo))
        .find(|dir| dir.join("index.html").is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn bind_listener(port: u16) -> Result<tokio::net::TcpListener, nail_server::ServerError> {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .await
            .map_err(|source| nail_server::ServerError::Bind { addr, source })
    }

    #[test]
    fn port_candidates_fall_back_only_without_an_explicit_port() {
        assert_eq!(port_candidates(None, 4780), vec![4780, 0]);
        assert_eq!(port_candidates(Some(4780), 4780), vec![4780]);
        assert_eq!(port_candidates(Some(0), 4780), vec![0]);
    }

    #[test]
    fn only_taken_ports_count_as_taken() {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 1));
        let bind = |kind| nail_server::ServerError::Bind {
            addr,
            source: std::io::Error::from(kind),
        };
        assert!(is_port_taken(&bind(std::io::ErrorKind::AddrInUse)));
        assert!(is_port_taken(&bind(std::io::ErrorKind::PermissionDenied)));
        assert!(!is_port_taken(&bind(std::io::ErrorKind::InvalidInput)));
        assert!(!is_port_taken(&nail_server::ServerError::NotLoopback(addr)));
    }

    #[tokio::test]
    async fn a_taken_default_port_falls_back_to_a_free_one() {
        // A free port taken by this test plays the default port.
        let held = bind_listener(0).await.unwrap();
        let taken = held.local_addr().unwrap().port();
        let listener = bind_with_fallback(None, taken, bind_listener)
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        assert_ne!(port, taken);
        assert_ne!(port, 0);
        // A free default port is used as is.
        drop(listener);
        let free = bind_listener(0).await.unwrap();
        let wanted = free.local_addr().unwrap().port();
        drop(free);
        let listener = bind_with_fallback(None, wanted, bind_listener)
            .await
            .unwrap();
        assert_eq!(listener.local_addr().unwrap().port(), wanted);
    }

    #[tokio::test]
    async fn a_taken_explicit_port_is_an_error() {
        let held = bind_listener(0).await.unwrap();
        let taken = held.local_addr().unwrap().port();
        let err = bind_with_fallback(Some(taken), 4780, bind_listener)
            .await
            .unwrap_err();
        assert!(is_port_taken(&err), "{err}");
    }

    #[test]
    fn the_portable_zip_keeps_data_beside_the_app() {
        let root = tempfile::tempdir().unwrap();
        let exe = root.path().join("bin").join("nail.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        assert_eq!(portable_root_beside(&exe), None);
        std::fs::write(root.path().join(PORTABLE_MARKER), "").unwrap();
        assert_eq!(portable_root_beside(&exe), Some(root.path().to_path_buf()));
    }

    /// Review M1a: a seeded run without directories must not touch the
    /// real data and config directories.
    #[test]
    fn seeded_runs_default_to_temporary_directories() {
        for seed in [Seed::Demo, Seed::DemoImap, Seed::DemoMulti] {
            let dirs = resolve_dirs(None, None, Some(seed)).unwrap();
            assert_ne!(Some(&dirs.data), paths::default_data_dir().as_ref());
            assert_ne!(Some(&dirs.config), paths::default_config_dir().as_ref());
            assert!(
                dirs.data.starts_with(std::env::temp_dir()),
                "{:?}",
                dirs.data
            );
            let root = dirs.data.parent().unwrap().to_path_buf();
            assert!(root.is_dir());
            drop(dirs);
            assert!(!root.exists(), "the temporary directory is removed");
        }
        // Explicit directories are used as given; only the missing one is
        // temporary.
        let dirs = resolve_dirs(Some("d".into()), None, Some(Seed::Demo)).unwrap();
        assert_eq!(dirs.data, PathBuf::from("d"));
        assert!(dirs.config.starts_with(std::env::temp_dir()));
        let dirs = resolve_dirs(Some("d".into()), Some("c".into()), Some(Seed::Demo)).unwrap();
        assert_eq!((dirs.data, dirs.config), ("d".into(), "c".into()));
        // Without a seed: the platform defaults.
        let dirs = resolve_dirs(None, None, None).unwrap();
        assert_eq!(Some(dirs.data), paths::default_data_dir());
    }

    #[tokio::test]
    async fn demo_multi_refuses_real_accounts() {
        let demo = nail_core::demo::start_demo_multi().await.unwrap();
        let config = tempfile::tempdir().unwrap();
        let path = config.path().join("accounts.kdl");
        // Empty directory: written.
        write_demo_multi_config(&demo, config.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), demo.accounts_kdl());
        // An earlier demo file: replaced (new ports).
        std::fs::write(
            &path,
            format!("{}\nold", nail_core::demo::MULTI_CONFIG_MARKER),
        )
        .unwrap();
        write_demo_multi_config(&demo, config.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), demo.accounts_kdl());
        // Real accounts: refused and left alone.
        let real = "account \"me\" email=\"me@example.org\" { imap host=\"imap.example.org\" }\n";
        std::fs::write(&path, real).unwrap();
        let err = write_demo_multi_config(&demo, config.path()).unwrap_err();
        assert!(err.to_string().contains("real accounts"), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), real);
    }

    #[test]
    fn serve_never_opens_an_editor() {
        for seed in [None, Some(Seed::Demo)] {
            let mut options = ServiceOptions::new("d", "c");
            options.open_editor = true;
            browser_mode(&mut options, seed);
            assert!(!options.open_editor, "{seed:?}");
            assert_eq!(options.open_browser, seed.is_none());
        }
    }

    #[test]
    fn explicit_ui_dir_wins() {
        assert_eq!(
            resolve_ui_dir(Some("x".into()), Some("y".into()), None),
            Some(PathBuf::from("x"))
        );
    }

    /// `<Nail>\bin\nail.exe` of the installer and the portable zip finds
    /// `<Nail>\ui`.
    #[test]
    fn the_installed_cli_finds_the_ui_of_its_install_root() {
        let root = tempfile::tempdir().unwrap();
        let exe = root.path().join("bin").join("nail.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::create_dir(root.path().join("ui")).unwrap();
        std::fs::write(root.path().join("ui").join("index.html"), "x").unwrap();
        assert_eq!(
            resolve_ui_dir(None, None, Some(&exe)),
            Some(root.path().join("ui"))
        );
    }

    #[test]
    fn env_and_exe_dirs_need_an_index() {
        let env = tempfile::tempdir().unwrap();
        let exe_dir = tempfile::tempdir().unwrap();
        let exe = exe_dir.path().join("nail.exe");
        std::fs::create_dir(exe_dir.path().join("ui")).unwrap();
        std::fs::write(exe_dir.path().join("ui/index.html"), "x").unwrap();

        // The env dir has no index.html: the one beside the executable wins.
        assert_eq!(
            resolve_ui_dir(None, Some(env.path().into()), Some(&exe)),
            Some(exe_dir.path().join("ui"))
        );
        std::fs::write(env.path().join("index.html"), "x").unwrap();
        assert_eq!(
            resolve_ui_dir(None, Some(env.path().into()), Some(&exe)),
            Some(env.path().to_path_buf())
        );
    }
}
