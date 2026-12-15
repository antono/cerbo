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
    std::env::set_var("HOME", &data);
    std::env::set_var("XDG_CONFIG_HOME", data.join("config"));
    std::env::set_var("XDG_DATA_HOME", data.join("data"));
    std::env::set_var("XDG_STATE_HOME", data.join("state"));
    std::env::set_var("XDG_CACHE_HOME", &cache);
    use_system_certificates();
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
