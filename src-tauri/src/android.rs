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
}
