//! Android: an app gets no home directory and no XDG variables, and
//! `cerbo_core::context::CoreContext` finds config and cache through XDG.
//! Point the variables at the app's private storage before anything reads
//! them. Vaults live there too and sync with other devices through git.

use tauri::Manager;

/// Sets `HOME` and the XDG base directories to the app's own storage.
/// Runs first in `setup`, before the app lock and any command.
pub fn use_app_dirs(app: &tauri::AppHandle) {
    let path = app.path();
    let (data, cache) = match (path.app_data_dir(), path.app_cache_dir()) {
        (Ok(data), Ok(cache)) => (data, cache),
        (data, cache) => {
            eprintln!("Warning: no app storage directories: {data:?} {cache:?}");
            return;
        }
    };
    // Runs on the main thread before any other thread starts, so changing
    // the environment is safe even though `set_var` is `unsafe` since
    // Rust 1.86.
    unsafe {
        std::env::set_var("HOME", &data);
        std::env::set_var("XDG_CONFIG_HOME", data.join("config"));
        std::env::set_var("XDG_DATA_HOME", data.join("data"));
        std::env::set_var("XDG_STATE_HOME", data.join("state"));
        std::env::set_var("XDG_CACHE_HOME", &cache);
    }
    use_system_certificates();
}

/// The daemon this process runs; dropping it stops the daemon.
struct EmbeddedDaemon(#[allow(dead_code)] Option<cerboid::Running>);

/// Starts cerboid on a thread of this process. Git status, commit and sync,
/// among others, go through the daemon, and an APK carries no `cerboid`
/// binary to start. Runs after [`use_app_dirs`], before the app connects
/// (`agent::start`), so it finds the daemon already listening.
pub fn start_daemon(app: &tauri::AppHandle) {
    use cerbo_core::{context::CoreContext, daemon_paths::DaemonPaths, CerboContext};
    let started = CoreContext::new().and_then(|core| {
        let ctx: CerboContext = core.into();
        let paths = DaemonPaths::for_user(&ctx.cache_dir);
        cerboid::spawn(cerboid::Config::new(ctx, paths))
    });
    match started {
        Ok(running) => {
            app.manage(EmbeddedDaemon(running));
        }
        Err(e) => eprintln!("Warning: the daemon did not start; git sync is unavailable: {e}"),
    }
}

/// The vendored OpenSSL under libgit2 finds no certificates on Android, so
/// every https clone failed before it could ask for credentials. Hand it the
/// system's.
fn use_system_certificates() {
    use cerbo_core::git::tls;
    let dirs: Vec<&std::path::Path> = tls::ANDROID_CA_DIRS.iter().map(std::path::Path::new).collect();
    match tls::add_ca_dir(&dirs) {
        Ok((dir, count)) => eprintln!("Using {count} certificates from {}", dir.display()),
        Err(e) => eprintln!("Warning: https remotes will fail: {e}"),
    }
}

/// The app's own Android plugin (`FileOpenerPlugin.kt`).
struct FileOpener(tauri::plugin::PluginHandle<tauri::Wry>);

/// Registers `FileOpenerPlugin.kt`, which opens vault files in other apps.
pub fn file_opener() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("cerbo-file-opener")
        .setup(|app, api| {
            let handle = api.register_android_plugin("info.antono.cerbo.app", "FileOpenerPlugin")?;
            app.manage(FileOpener(handle));
            Ok(())
        })
        .build()
}

/// Opens `path`, a file in a vault, in the app the phone picks for it.
/// `tauri-plugin-opener` hands Android a bare path, which its own Kotlin
/// side cannot parse, and another app may not read a `file://` path from
/// this app's storage anyway.
pub fn open_file(app: &tauri::AppHandle, path: &std::path::Path) -> Result<(), String> {
    #[derive(serde::Serialize)]
    struct Args<'a> {
        path: &'a std::path::Path,
    }
    let opener = app.try_state::<FileOpener>().ok_or("The file opener is not running")?;
    opener
        .0
        .run_mobile_plugin::<()>("openFile", Args { path })
        .map_err(|e| e.to_string())
}
