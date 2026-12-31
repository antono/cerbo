mod agent;
mod canvas;
mod clone_progress;
mod database;
#[cfg(target_os = "android")]
mod android;
mod git;
mod git_commit;
mod git_setup;
mod git_sync;
mod index;
mod info;
mod link_handler;
mod navigation;
mod object;
mod ontology;
mod page;
mod paths;
#[cfg(target_os = "linux")]
mod pinch;
mod remote_notification;
mod search_history;
mod semantic;
mod storage;
mod temporary;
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

/// The shared app lock, held for the app's whole life so that no bulk vault
/// rewrite runs while this app may be saving files. `None` when the lock could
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

/// Returns a CerboContext scoped to the active vault: its `config_dir` is the vault root.
/// Page operations (create/read/write/delete/list) must use this so they
/// operate on the current vault rather than the global config dir.
pub fn get_vault_ctx(app: &tauri::AppHandle) -> Result<CerboContext, String> {
    let global = get_context(app)?;
    let state = app.state::<ActiveVaultState>();
    let lock = state.0.lock().map_err(|_| "vault state lock poisoned".to_string())?;
    let vault_path = lock.as_ref().ok_or("No vault is open")?;
    Ok(CerboContext {
        config_dir: vault_path.clone(),
        cache_dir: global.cache_dir,
    })
}

/// The event that carries the guide-file warnings of a change (a `README.md`
/// or `AGENTS.md` whose Cerbo markers are broken, spec `vault-guide-files`) to
/// the window, as a list of messages naming the file.
pub const GUIDE_WARNING_EVENT: &str = "guide-warning";

/// Run a command that changes vault files off the main thread (see
/// `page::off_main`), and show the window any guide-file warning the change
/// raised: those go nowhere a user would see them otherwise.
pub(crate) async fn off_main_reporting<T: Send + 'static>(
    app: tauri::AppHandle,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (out, warnings) = cerbo_core::guide::collecting_warnings(work);
        if !warnings.is_empty() {
            for warning in &warnings {
                eprintln!("Warning: {warning}");
            }
            use tauri::Emitter;
            if let Err(e) = app.emit(GUIDE_WARNING_EVENT, &warnings) {
                eprintln!("Warning: cannot show a guide-file warning: {e}");
            }
        }
        out
    })
    .await
    .map_err(|e| e.to_string())?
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

/// Object types the sidebar tree hides in a vault (spec `object-tree`);
/// attachments until the person changes the filter.
#[tauri::command]
#[allow(non_snake_case)]
fn ui_tree_filter_get(app: tauri::AppHandle, vaultId: String) -> Result<Vec<String>, String> {
    let ctx = get_context(&app)?;
    let settings = cerbo_core::ui_settings::load_ui_settings(&ctx)?;
    Ok(cerbo_core::ui_settings::tree_hidden_types(&settings, &vaultId))
}

/// Remember which object types the sidebar tree hides in a vault; an empty
/// list shows every type.
#[tauri::command]
#[allow(non_snake_case)]
fn ui_tree_filter_set(app: tauri::AppHandle, vaultId: String, types: Vec<String>) -> Result<(), String> {
    let ctx = get_context(&app)?;
    cerbo_core::ui_settings::set_tree_hidden_types(&ctx, &vaultId, types)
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

/// The builder with the app's own native plugins: on Android the file
/// opener, elsewhere none.
fn app_builder() -> tauri::Builder<tauri::Wry> {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android::file_opener());
    builder
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    run_with_link(None)
}

/// Hand `link` (a `cerbo:` link from the command line) to a running app.
/// True when one took it, and this process has nothing left to do (spec
/// `os-link-handler`).
pub fn hand_off_link(link: &str) -> bool {
    CoreContext::new().map(|core| link_handler::hand_off(&core.cache_dir, link)).unwrap_or(false)
}

/// Run the app; `link` is a `cerbo:` link to open once it has loaded.
pub fn run_with_link(link: Option<String>) {
    app_builder()
        .plugin(tauri_plugin_opener::init())
        .plugin(navigation::guard())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(link_handler::PendingLink::new(link))
        .manage(WatcherState::default())
        .manage(ActiveVaultState::default())
        .manage(IndexGate::default())
        .manage(remote_notification::RemoteNotifications::default())
        // The window manager's close (Alt+F4) never runs `app_exit`: keep the
        // size before the window goes.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                if let Err(e) = window::save_size_for(window) {
                    eprintln!("Warning: could not save the window size: {e}");
                }
            }
        })
        .setup(|app| {
            #[cfg(target_os = "android")]
            android::use_app_dirs(app.handle());
            #[cfg(target_os = "android")]
            android::start_daemon(app.handle());
            // Vault folders an earlier build named by their id in the vault
            // storage become `<slug>.cerbo` before a vault opens (spec
            // `vault-storage`). On Android the in-process daemon does it.
            #[cfg(desktop)]
            if let Ok(ctx) = get_context(app.handle()) {
                storage::rename_id_folders(&ctx);
            }
            // Links from other applications (spec `os-link-handler`).
            #[cfg(all(unix, desktop))]
            if let Ok(core) = CoreContext::new() {
                link_handler::start(app.handle(), &core.cache_dir);
            }
            let presence = CoreContext::new()
                .and_then(|core| cerbo_core::app_lock::AppLock::shared(&core.cache_dir))
                .inspect_err(|e| eprintln!("Warning: could not take the app lock: {e}"))
                .ok();
            app.manage(AppPresence(presence));
            // What an earlier run left of its temporary objects goes before
            // anything is shown (spec `temporary-objects`).
            temporary::clear(app.handle());
            agent::start(app.handle());
            #[cfg(target_os = "linux")]
            if let Some(window) = app.get_webview_window("main") {
                if let Err(e) = pinch::hand_to_page(&window) {
                    eprintln!("Warning: could not take over the touchpad pinch: {e}");
                }
            }
            // A missing or unreadable size only means the default one. A phone
            // has no window size to restore.
            #[cfg(desktop)]
            if let Err(e) = window::restore_size(app.handle()) {
                eprintln!("Warning: could not restore the window size: {e}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // cerbo: links from other applications
            link_handler::link_take,
            // agent sessions (daemon link)
            agent::agent_list,
            agent::session_create,
            agent::session_send,
            agent::agent_read_files,
            agent::agent_clipboard_files,
            agent::session_cancel,
            agent::session_option_set,
            agent::agent_options,
            agent::agent_defaults_set,
            agent::session_end,
            agent::session_list,
            agent::session_delete,
            agent::session_events,
            agent::approval_list,
            agent::approval_answer,
            agent::vault_agent_permission_get,
            agent::vault_agent_permission_set,
            agent::agilo_settings_get,
            agent::agilo_settings_set,
            agent::vault_agent_host_get,
            agent::vault_agent_mcp_list,
            agent::vault_agent_mcp_set,
            agent::vault_agent_host_set_enabled,
            agent::vault_agent_host_path_add,
            agent::vault_agent_host_path_remove,
            agent::daemon_status,
            agent::daemon_retry,
            // git credentials (settings)
            git::git_credentials_overview,
            git::git_logout,
            git::git_identity,
            git::git_identity_set,
            git::vault_clone,
            // git status, Commit dialog, commit at exit
            git_commit::git_status,
            info::app_about,
            info::vault_info,
            info::git_log,
            info::git_show,
            info::object_types,
            info::git_object_versions,
            info::git_restore,
            info::git_discard,
            info::trash_empty,
            page::trash_list,
            page::trash_restore,
            git_commit::git_draft_request,
            git_commit::git_draft_body,
            git_commit::git_commit,
            git_commit::git_exit_commit,
            temporary::temporary_list,
            temporary::temporary_save,
            temporary::temporary_discard,
            temporary::temporary_gone,
            // remote changes, sync and its conflicts
            git_sync::git_watch_remote_changes,
            git_sync::git_remote_notification,
            git_sync::git_clear_remote_notification,
            git_sync::git_sync,
            git_sync::git_resolve,
            git_sync::git_abort,
            git_sync::git_conflicts,
            git_sync::vault_fetch,
            // git setup in Vault info
            git_setup::git_init,
            git_setup::git_set_remote,
            // vault
            vault::vault_add,
            vault::vault_remove,
            vault::vault_missing,
            vault::vault_remove_missing,
            vault::vault_list,
            vault::vault_migration_check,
            vault::vault_fetch_check,
            vault::vault_migrate,
            vault::vault_set_active,
            vault::vault_relocate,
            vault::vault_update_last_page,
            vault::vault_objects_list,
            storage::vault_storage_dir,
            storage::vault_create,
            storage::vault_folder_check,
            storage::vault_folder_rename,
            storage::vault_rename,
            storage::vault_move_pending,
            storage::vault_move,
            storage::vault_show_folder,
            vault::vault_import_detect,
            vault::vault_import_plan,
            vault::vault_import_run,
            // index
            index::backlinks_get,
            index::outgoing_links_get,
            // semantic
            semantic::similar_get,
            semantic::search_text_hybrid,
            search_history::search_history_read,
            search_history::search_history_record,
            search_history::search_history_clear,
            semantic::embeddings_refresh,
            semantic::prefix_map_get,
            semantic::sparql_query,
            semantic::pages_of_class,
            vault_open,
            // page
            page::page_create,
            page::page_create_of_class,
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
            // databases
            database::database_read,
            database::database_edit,
            // canvases
            canvas::canvas_read,
            canvas::canvas_create,
            canvas::canvas_edit,
            ontology::ontology_read,
            ontology::ontology_usage,
            ontology::ontology_add_type,
            page::cursor_position_save,
            page::cursor_position_load,
            object::object_list,
            object::object_create,
            object::object_move,
            object::object_rename,
            page::attachment_list,
            page::attachment_add,
            page::attachment_upload,
            page::attachment_fetch,
            page::clipboard_file_paths,
            page::attachment_delete,
            page::attachment_bytes,
            page::attachment_open,
            ui_settings_load,
            ui_settings_save,
            ui_settings_set_collapsed_folders,
            ui_settings_set_active_view,
            ui_tree_filter_get,
            ui_tree_filter_set,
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
    // Temporary objects that were not saved go with the app.
    temporary::clear(&app);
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
    // An old-layout vault is left untouched until `cerbo migrate`: starting the
    // watcher would create `vault/` in it, and the next vault listing would
    // then give it a `cerbo.toml` and hide its `.cerbo/objects/`.
    cerbo_core::layout::require_vault(&vault_path)?;

    // After a Cerbo upgrade the AGENTS block is replaced on open, so a vault
    // that is only read still gets the new guide. Written only on change.
    if let Some(warning) = cerbo_core::guide::refresh_on_open(&vault_path) {
        eprintln!("Warning: {warning}");
    }

    // Undo what an interrupted `cerbo import-vault` left live, before the page
    // list is read. A running import is left alone; a failure is only logged.
    let vault_ctx = cerbo_core::VaultContext { vault_path: vault_path.clone(), global: ctx.clone() };
    // A `tree.toml` left at the root by an earlier build becomes the default
    // view object (spec `vault-tree-view`, "No tree.toml"); only logged.
    match cerbo_core::layout_migration::move_flat_tree_file(&vault_ctx.page_ctx()) {
        Ok(None) => {}
        Ok(Some(warning)) | Err(warning) => eprintln!("Warning: {warning}"),
    }
    // Ontologies of the old shape keep their vocabulary in `ontology.ttl`
    // (spec `ontology-management`); only logged.
    for warning in cerbo_core::ontology::migrate_storage(&vault_ctx.page_ctx()) {
        eprintln!("Warning: {warning}");
    }
    match cerbo_core::vault_import::finish_interrupted_import(&vault_ctx) {
        Ok(0) => {}
        Ok(n) => eprintln!("Took back {n} objects left by an interrupted import into {}", vault_path.display()),
        Err(e) => eprintln!("Warning: could not clean up an interrupted import into {}: {e}", vault_path.display()),
    }

    // Record the active vault path so page commands use the right vault/ dir.
    *active_vault.0.lock().map_err(|_| "vault state lock poisoned")? = Some(vault_path.clone());

    // Attachment files live under `vault/`; allow it so the preview can show
    // dropped images even when the vault root itself sits below a dot folder.
    if let Err(e) = app
        .asset_protocol_scope()
        .allow_directory(cerbo_core::layout::objects_dir(&vault_path), true)
    {
        eprintln!("Warning: attachment images will not load in the preview: {e}");
    }

    // Start FS watcher
    index::start_watcher(&app, &vaultId, vault_path, &watcher_state)?;
    Ok(())
}
