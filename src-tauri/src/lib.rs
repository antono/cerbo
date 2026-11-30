mod agent;
#[cfg(target_os = "android")]
mod android;
mod index;
mod page;
mod paths;
mod semantic;
mod vault;
mod view;
mod window;

use cerbo_core::context::CoreContext;
use cerbo_core::CerboContext;
use index::WatcherState;
use semantic::IndexGate;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::Manager;

/// Holds the active vault's filesystem path. Set on vault_open, used by page commands.
pub struct ActiveVaultState(pub Mutex<Option<PathBuf>>);

impl Default for ActiveVaultState {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

/// The shared app lock, held for the app's whole life so that no automatic
/// vault rewrite (`cerbo migrate vocabulary`, the CLI's migration before a
/// write) runs while this app may be saving files. `None` when the lock could
/// not be taken; the app still runs.
pub struct AppPresence(#[allow(dead_code)] Option<cerbo_core::app_lock::AppLock>);

pub fn get_context(_app: &tauri::AppHandle) -> Result<CerboContext, String> {
    let core = CoreContext::new()?;
    let ctx = CerboContext {
        config_dir: core.config_dir,
        cache_dir: core.cache_dir,
    };
    let _ = cerbo_core::migration::migrate_if_needed(&ctx)?;
    if !ctx.config_dir.join("vaults.toml").exists() {
        cerbo_core::config::save_config(&ctx, &cerbo_core::config::Config::default())?;
    }
    if !ctx.config_dir.join("ui.toml").exists() {
        cerbo_core::ui_settings::save_ui_settings(
            &ctx,
            &cerbo_core::ui_settings::UiSettings::default(),
        )?;
    }
    if !ctx.cache_dir.join("state.toml").exists() {
        cerbo_core::state::save_state(&ctx, &cerbo_core::state::State::default())?;
    }
    Ok(ctx)
}

/// Returns a CerboContext scoped to the active vault's .cerbo/ directory.
/// Page operations (create/read/write/delete/list) must use this so they
/// operate on the current vault rather than the global config dir.
pub fn get_vault_ctx(app: &tauri::AppHandle) -> Result<CerboContext, String> {
    let global = get_context(app)?;
    let state = app.state::<ActiveVaultState>();
    let lock = state.0.lock().map_err(|_| "vault state lock poisoned".to_string())?;
    let vault_path = lock.as_ref().ok_or("No vault is open")?;
    Ok(CerboContext {
        config_dir: vault_path.join(".cerbo"),
        cache_dir: global.cache_dir,
    })
}

#[tauri::command]
#[allow(non_snake_case)]
fn ui_settings_load(app: tauri::AppHandle) -> Result<cerbo_core::ui_settings::UiSettings, String> {
    let ctx = get_context(&app)?;
    cerbo_core::ui_settings::load_ui_settings(&ctx)
}

#[tauri::command]
#[allow(non_snake_case, clippy::too_many_arguments)]
fn ui_settings_save(
    app: tauri::AppHandle,
    theme: Option<String>,
    fontSize: Option<u8>,
    sidebarWidth: Option<u16>,
    rightSidebarVisible: Option<bool>,
    leftSidebarVisible: Option<bool>,
    windowBounds: Option<cerbo_core::ui_settings::WindowBounds>,
    lastSparqlQuery: Option<String>,
    rightPanelTab: Option<String>,
    zoom: Option<f64>,
) -> Result<(), String> {
    let ctx = get_context(&app)?;
    let current = cerbo_core::ui_settings::load_ui_settings(&ctx)?;
    let mut merged = cerbo_core::ui_settings::merge_ui_settings(
        &current,
        theme,
        fontSize,
        sidebarWidth,
        rightSidebarVisible,
        leftSidebarVisible,
        windowBounds,
        lastSparqlQuery,
        rightPanelTab,
    );
    if zoom.is_some() {
        merged.zoom = zoom;
    }
    cerbo_core::ui_settings::save_ui_settings(&ctx, &merged)
}

#[tauri::command]
#[allow(non_snake_case)]
fn ui_settings_set_collapsed_folders(
    app: tauri::AppHandle,
    vaultId: String,
    paths: Vec<String>,
) -> Result<(), String> {
    let ctx = get_context(&app)?;
    cerbo_core::ui_settings::set_collapsed_folders(&ctx, &vaultId, paths)
}

/// Remember the sidebar view of a vault (`None`: the default view).
#[tauri::command]
#[allow(non_snake_case)]
fn ui_settings_set_active_view(
    app: tauri::AppHandle,
    vaultId: String,
    viewId: Option<String>,
) -> Result<(), String> {
    let ctx = get_context(&app)?;
    cerbo_core::ui_settings::set_active_view(&ctx, &vaultId, viewId)
}

#[tauri::command]
fn window_bounds_load(
    app: tauri::AppHandle,
) -> Result<Option<cerbo_core::ui_settings::WindowBounds>, String> {
    let ctx = get_context(&app)?;
    Ok(cerbo_core::ui_settings::load_ui_settings(&ctx)?.window_bounds)
}

#[tauri::command]
fn window_bounds_save(app: tauri::AppHandle, width: f64, height: f64) -> Result<(), String> {
    let ctx = get_context(&app)?;
    let current = cerbo_core::ui_settings::load_ui_settings(&ctx)?;
    let merged = cerbo_core::ui_settings::merge_ui_settings(
        &current,
        None,
        None,
        None,
        None,
        None,
        Some(cerbo_core::ui_settings::WindowBounds { width, height }),
        None,
        None,
    );
    cerbo_core::ui_settings::save_ui_settings(&ctx, &merged)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(WatcherState::default())
        .manage(ActiveVaultState::default())
        .manage(IndexGate::default())
        .setup(|app| {
            #[cfg(target_os = "android")]
            android::use_app_dirs(app.handle());
            let presence = CoreContext::new()
                .and_then(|core| cerbo_core::app_lock::AppLock::shared(&core.cache_dir))
                .inspect_err(|e| eprintln!("Warning: could not take the app lock: {e}"))
                .ok();
            app.manage(AppPresence(presence));
            agent::start(app.handle());
            // A missing or unreadable size only means the default one.
            if let Err(e) = window::restore_size(app.handle()) {
                eprintln!("Warning: could not restore the window size: {e}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // agent sessions (daemon link)
            agent::agent_list,
            agent::session_create,
            agent::session_send,
            agent::session_cancel,
            agent::session_end,
            agent::session_list,
            agent::session_delete,
            agent::session_events,
            agent::approval_list,
            agent::approval_answer,
            agent::vault_agent_permission_get,
            agent::vault_agent_permission_set,
            agent::vault_agent_host_get,
            agent::vault_agent_host_set_enabled,
            agent::vault_agent_host_path_add,
            agent::vault_agent_host_path_remove,
            agent::daemon_status,
            agent::daemon_retry,
            // vault
            vault::vault_add,
            vault::vault_create_in_app_storage,
            vault::vault_remove,
            vault::vault_list,
            vault::vault_set_active,
            vault::vault_relocate,
            vault::vault_update_last_page,
            vault::vault_objects_list,
            vault::vault_import_detect,
            vault::vault_import_plan,
            vault::vault_import_run,
            // index
            index::backlinks_get,
            index::outgoing_links_get,
            // semantic
            semantic::similar_get,
            semantic::embeddings_refresh,
            semantic::prefix_map_get,
            semantic::sparql_query,
            vault_open,
            // page
            page::page_create,
            page::page_read,
            page::page_write,
            page::page_delete,
            page::page_list,
            page::page_update_title,
            page::page_move,
            page::folder_rename,
            page::tree_layout,
            page::folder_create,
            page::folder_delete,
            page::folder_set_order,
            // views
            view::view_list,
            view::view_get,
            view::view_create,
            view::view_update,
            view::view_delete,
            view::view_nodes,
            page::cursor_position_save,
            page::cursor_position_load,
            page::attachment_list,
            page::attachment_add,
            page::attachment_upload,
            page::attachment_fetch,
            page::clipboard_file_paths,
            page::attachment_delete,
            page::attachment_open,
            ui_settings_load,
            ui_settings_save,
            ui_settings_set_collapsed_folders,
            ui_settings_set_active_view,
            window_bounds_load,
            window_bounds_save,
            state_load,
            app_exit,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// The one exit path of the close button and `Ctrl+Q`, after the frontend
/// saved its UI settings: keep the window size, then end the process.
#[tauri::command]
fn app_exit(app: tauri::AppHandle) {
    if let Err(e) = window::save_size(&app) {
        eprintln!("Warning: could not save the window size: {e}");
    }
    app.exit(0);
}

#[tauri::command]
fn state_load(app: tauri::AppHandle) -> Result<cerbo_core::state::State, String> {
    let ctx = get_context(&app)?;
    cerbo_core::state::load_state(&ctx)
}

#[tauri::command]
#[allow(non_snake_case)]
fn vault_open(
    app: tauri::AppHandle,
    vaultId: String,
    active_vault: tauri::State<ActiveVaultState>,
    watcher_state: tauri::State<WatcherState>,
) -> Result<(), String> {
    let ctx = get_context(&app)?;
    let vault_path = cerbo_core::vault::get_vault_path(&ctx, &vaultId)
        .ok_or_else(|| format!("vault_open: vault not found: {}", vaultId))?;

    // Undo what an interrupted `cerbo import-vault` left live, before the page
    // list is read. A running import is left alone; a failure is only logged.
    let vault_ctx = cerbo_core::VaultContext { vault_path: vault_path.clone(), global: ctx.clone() };
    match cerbo_core::vault_import::finish_interrupted_import(&vault_ctx) {
        Ok(0) => {}
        Ok(n) => eprintln!("Took back {n} objects left by an interrupted import into {}", vault_path.display()),
        Err(e) => eprintln!("Warning: could not clean up an interrupted import into {}: {e}", vault_path.display()),
    }

    // Record the active vault path so page commands use the right .cerbo/objects/ dir.
    *active_vault.0.lock().map_err(|_| "vault state lock poisoned")? = Some(vault_path.clone());

    // Attachment files live under the hidden `.cerbo/objects`, which the
    // asset protocol's `**` scope does not match on Unix (dot components need
    // a literal dot); allow it so the preview can show dropped images.
    if let Err(e) = app
        .asset_protocol_scope()
        .allow_directory(vault_path.join(".cerbo").join("objects"), true)
    {
        eprintln!("Warning: attachment images will not load in the preview: {e}");
    }

    // Start FS watcher
    index::start_watcher(&app, &vaultId, vault_path, &watcher_state)?;
    Ok(())
}
