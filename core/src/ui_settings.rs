use crate::paths;
use crate::CerboContext;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub struct UiSettings {
    pub theme: Option<String>,
    pub font_size: Option<u8>,
    pub sidebar_width: Option<u16>,
    pub right_sidebar_visible: Option<bool>,
    /// Whether the page tree is docked in the wide layout (spec
    /// `desktop-window-toolbar`, "Panel toggles"). Absent in a `ui.toml`
    /// written before the toolbar existed, which means "shown".
    #[serde(default)]
    pub left_sidebar_visible: Option<bool>,
    pub window_bounds: Option<WindowBounds>,
    /// The last query run in the desktop SPARQL console; one per app, not per
    /// vault. Absent in a `ui.toml` written before the console existed.
    #[serde(default)]
    pub last_sparql_query: Option<String>,
    /// The selected sub-panel of the desktop right panel (`links`,
    /// `attachments`, `outline`, `agent`; spec `desktop-right-panel`). Kept as
    /// a plain string: an unknown value is the desktop's to fall back from.
    /// Absent in a `ui.toml` written before the tabs existed.
    #[serde(default)]
    pub right_panel_tab: Option<String>,
    /// Folders of the desktop sidebar tree the user collapsed, per vault id
    /// (spec `desktop-page-tree`, "Folders expand and collapse"). Only
    /// collapsed folders are listed, so a new folder starts expanded. Absent
    /// in a `ui.toml` written before the tree existed.
    #[serde(default)]
    pub collapsed_folders: BTreeMap<String, Vec<String>>,
    /// The sidebar view (spec `desktop-view-switcher`) the user last chose, per
    /// vault id. A vault on the default view "All notes" has no entry. Absent
    /// in a `ui.toml` written before views existed.
    #[serde(default)]
    pub active_views: BTreeMap<String, String>,
    /// The desktop interface zoom factor (1.0 = 100%), kept within 0.5..=2.0
    /// by the desktop. Absent in a `ui.toml` written before zoom existed,
    /// which means 100%.
    #[serde(default)]
    pub zoom: Option<f64>,
    /// Vault ids whose offer to move into Cerbo's storage the user answered
    /// with "Never" (spec `vault-storage`, "Desktop move offer"). Absent in a
    /// `ui.toml` written before the offer existed.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub move_offer_never: BTreeSet<String>,
    /// Object types the sidebar tree hides, per vault id (spec `object-tree`,
    /// "Type filter"). A vault with no entry hides [`DEFAULT_HIDDEN_TYPES`];
    /// an empty list shows every type. Absent in a `ui.toml` written before
    /// the filter existed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tree_hidden_types: BTreeMap<String, Vec<String>>,
}

/// The object types the sidebar tree hides in a vault the user never filtered.
pub const DEFAULT_HIDDEN_TYPES: &[&str] = &["Attachment", "Memory"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowBounds {
    pub width: f64,
    pub height: f64,
}


fn ui_settings_path(ctx: &CerboContext) -> Result<PathBuf, String> {
    Ok(paths::config_dir(ctx.config_dir.clone())?.join("ui.toml"))
}

pub fn load_ui_settings(ctx: &CerboContext) -> Result<UiSettings, String> {
    let p = ui_settings_path(ctx)?;
    if !p.exists() {
        return Ok(UiSettings::default());
    }
    let raw = std::fs::read_to_string(&p).map_err(|e| format!("load_ui_settings read: {e}"))?;
    toml::from_str(&raw).map_err(|e| format!("load_ui_settings parse: {e}"))
}

pub fn save_ui_settings(ctx: &CerboContext, settings: &UiSettings) -> Result<(), String> {
    let p = ui_settings_path(ctx)?;
    let raw =
        toml::to_string_pretty(settings).map_err(|e| format!("save_ui_settings serialize: {e}"))?;
    crate::fsio::write_atomic_str(&p, &raw).map_err(|e| format!("save_ui_settings write: {e}"))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn merge_ui_settings(
    base: &UiSettings,
    theme: Option<String>,
    font_size: Option<u8>,
    sidebar_width: Option<u16>,
    right_sidebar_visible: Option<bool>,
    left_sidebar_visible: Option<bool>,
    window_bounds: Option<WindowBounds>,
    last_sparql_query: Option<String>,
    right_panel_tab: Option<String>,
) -> UiSettings {
    UiSettings {
        theme: theme.or_else(|| base.theme.clone()),
        font_size: font_size.or(base.font_size),
        sidebar_width: sidebar_width.or(base.sidebar_width),
        right_sidebar_visible: right_sidebar_visible.or(base.right_sidebar_visible),
        left_sidebar_visible: left_sidebar_visible.or(base.left_sidebar_visible),
        window_bounds: window_bounds.or_else(|| base.window_bounds.clone()),
        last_sparql_query: last_sparql_query.or_else(|| base.last_sparql_query.clone()),
        right_panel_tab: right_panel_tab.or_else(|| base.right_panel_tab.clone()),
        collapsed_folders: base.collapsed_folders.clone(),
        active_views: base.active_views.clone(),
        zoom: base.zoom,
        move_offer_never: base.move_offer_never.clone(),
        tree_hidden_types: base.tree_hidden_types.clone(),
    }
}

/// Never offer again to move `vault_id` into Cerbo's storage ("Never" in the
/// desktop move offer).
pub fn set_move_offer_never(ctx: &CerboContext, vault_id: &str) -> Result<(), String> {
    let mut settings = load_ui_settings(ctx)?;
    if settings.move_offer_never.insert(vault_id.to_string()) {
        save_ui_settings(ctx, &settings)?;
    }
    Ok(())
}

/// Remember which folders of `vault_id`'s sidebar tree are collapsed. An
/// empty list removes the vault's entry, so `ui.toml` never grows a table for
/// a vault whose folders are all expanded.
pub fn set_collapsed_folders(ctx: &CerboContext, vault_id: &str, paths: Vec<String>) -> Result<(), String> {
    let mut settings = load_ui_settings(ctx)?;
    if paths.is_empty() {
        settings.collapsed_folders.remove(vault_id);
    } else {
        settings.collapsed_folders.insert(vault_id.to_string(), paths);
    }
    save_ui_settings(ctx, &settings)
}

/// The object types the sidebar tree of `vault_id` hides: the stored list, or
/// [`DEFAULT_HIDDEN_TYPES`] when there is none.
pub fn tree_hidden_types(settings: &UiSettings, vault_id: &str) -> Vec<String> {
    settings
        .tree_hidden_types
        .get(vault_id)
        .cloned()
        .unwrap_or_else(|| DEFAULT_HIDDEN_TYPES.iter().map(|t| t.to_string()).collect())
}

/// Remember the object types the sidebar tree of `vault_id` hides. The list is
/// kept even when empty, since that means "show every type", not the default.
/// Types are stored sorted and once each.
pub fn set_tree_hidden_types(ctx: &CerboContext, vault_id: &str, types: Vec<String>) -> Result<(), String> {
    let mut settings = load_ui_settings(ctx)?;
    let types: Vec<String> = types.into_iter().filter(|t| !t.is_empty()).collect::<BTreeSet<_>>().into_iter().collect();
    settings.tree_hidden_types.insert(vault_id.to_string(), types);
    save_ui_settings(ctx, &settings)
}

/// Remember the sidebar view of `vault_id`; `None` (the default view) removes
/// the vault's entry.
pub fn set_active_view(ctx: &CerboContext, vault_id: &str, view: Option<String>) -> Result<(), String> {
    let mut settings = load_ui_settings(ctx)?;
    match view.filter(|v| !v.is_empty()) {
        Some(view) => settings.active_views.insert(vault_id.to_string(), view),
        None => settings.active_views.remove(vault_id),
    };
    save_ui_settings(ctx, &settings)
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn save_ui_settings_writes_ui_toml_in_config_dir() {
        let tmp = TempDir::new().unwrap();
        let config_dir = tmp.path().join("config");
        let ctx = CerboContext {
            config_dir: config_dir.clone(),
            cache_dir: tmp.path().join("cache"),
        };

        save_ui_settings(&ctx, &UiSettings::default()).unwrap();

        assert!(config_dir.join("ui.toml").exists());
    }

    #[test]
    fn save_ui_settings_persists_sidebar_width() {
        let tmp = TempDir::new().unwrap();
        let config_dir = tmp.path().join("config");
        let ctx = CerboContext {
            config_dir: config_dir.clone(),
            cache_dir: tmp.path().join("cache"),
        };

        let settings = UiSettings {
            theme: Some("dark".into()),
            font_size: Some(16),
            sidebar_width: Some(320),
            right_sidebar_visible: Some(false),
            left_sidebar_visible: None,
            window_bounds: None,
            last_sparql_query: None,
            right_panel_tab: None,
            collapsed_folders: BTreeMap::new(),
            active_views: BTreeMap::new(),
            zoom: None,
            move_offer_never: BTreeSet::new(),
            tree_hidden_types: BTreeMap::new(),
        };
        save_ui_settings(&ctx, &settings).unwrap();

        let loaded = load_ui_settings(&ctx).unwrap();
        assert_eq!(loaded.sidebar_width, Some(320));
        assert_eq!(loaded.right_sidebar_visible, Some(false));
    }

    #[test]
    fn load_ui_settings_reads_old_file_without_last_sparql_query() {
        let tmp = TempDir::new().unwrap();
        let config_dir = tmp.path().join("config");
        let ctx = CerboContext {
            config_dir: config_dir.clone(),
            cache_dir: tmp.path().join("cache"),
        };
        std::fs::create_dir_all(&config_dir).unwrap();
        std::fs::write(config_dir.join("ui.toml"), "theme = \"dark\"\nsidebarWidth = 137\n").unwrap();

        let loaded = load_ui_settings(&ctx).unwrap();
        assert_eq!(loaded.sidebar_width, Some(137));
        assert_eq!(loaded.last_sparql_query, None);
    }

    #[test]
    fn save_ui_settings_persists_last_sparql_query() {
        let tmp = TempDir::new().unwrap();
        let ctx = CerboContext {
            config_dir: tmp.path().join("config"),
            cache_dir: tmp.path().join("cache"),
        };
        let query = "SELECT ?p ?t WHERE {\n  ?p schema:name ?t\n} LIMIT 137";
        let merged = merge_ui_settings(&UiSettings::default(), None, None, None, None, None, None, Some(query.into()), None);
        save_ui_settings(&ctx, &merged).unwrap();

        let loaded = load_ui_settings(&ctx).unwrap();
        assert_eq!(loaded.last_sparql_query.as_deref(), Some(query));
        // Saving other settings keeps the query.
        let kept = merge_ui_settings(&loaded, Some("light".into()), None, None, None, None, None, None, None);
        assert_eq!(kept.last_sparql_query.as_deref(), Some(query));
    }

    #[test]
    fn move_offer_never_is_remembered_per_vault_and_survives_other_saves() {
        // Spec `vault-storage`, "Desktop move offer", scenario "Never".
        let tmp = TempDir::new().unwrap();
        let config_dir = tmp.path().join("config");
        let ctx = CerboContext { config_dir: config_dir.clone(), cache_dir: tmp.path().join("cache") };
        std::fs::create_dir_all(&config_dir).unwrap();
        // A file written before the offer existed.
        std::fs::write(config_dir.join("ui.toml"), "theme = \"dark\"\n[windowBounds]\nwidth = 137.0\nheight = 137.0\n").unwrap();
        assert!(load_ui_settings(&ctx).unwrap().move_offer_never.is_empty());

        set_move_offer_never(&ctx, "vault-a").unwrap();
        set_move_offer_never(&ctx, "vault-a").unwrap();
        let loaded = load_ui_settings(&ctx).unwrap();
        assert_eq!(loaded.move_offer_never.iter().collect::<Vec<_>>(), ["vault-a"]);
        assert_eq!(loaded.theme.as_deref(), Some("dark"), "other settings survive");
        assert!(loaded.window_bounds.is_some());

        // Saving other settings through the merge keeps the answer.
        let merged = merge_ui_settings(&loaded, Some("light".into()), None, None, None, None, None, None, None);
        save_ui_settings(&ctx, &merged).unwrap();
        assert!(load_ui_settings(&ctx).unwrap().move_offer_never.contains("vault-a"));
        // An empty set is not written.
        save_ui_settings(&ctx, &UiSettings::default()).unwrap();
        assert!(!std::fs::read_to_string(config_dir.join("ui.toml")).unwrap().contains("moveOfferNever"));
    }

    #[test]
    fn collapsed_folders_round_trip_and_old_file_without_them() {
        let tmp = TempDir::new().unwrap();
        let config_dir = tmp.path().join("config");
        let ctx = CerboContext {
            config_dir: config_dir.clone(),
            cache_dir: tmp.path().join("cache"),
        };
        std::fs::create_dir_all(&config_dir).unwrap();
        std::fs::write(config_dir.join("ui.toml"), "theme = \"dark\"\nsidebarWidth = 137\n").unwrap();

        let loaded = load_ui_settings(&ctx).unwrap();
        assert!(loaded.collapsed_folders.is_empty());

        set_collapsed_folders(&ctx, "vault-a", vec!["notes".into(), "archive/2025".into()]).unwrap();
        set_collapsed_folders(&ctx, "vault-b", vec!["notes".into()]).unwrap();
        let loaded = load_ui_settings(&ctx).unwrap();
        assert_eq!(loaded.collapsed_folders["vault-a"], vec!["notes", "archive/2025"]);
        assert_eq!(loaded.collapsed_folders["vault-b"], vec!["notes"]);
        assert_eq!(loaded.sidebar_width, Some(137), "other settings survive");

        // Saving through the merge keeps the folders.
        let merged = merge_ui_settings(&loaded, Some("light".into()), None, None, None, None, None, None, None);
        save_ui_settings(&ctx, &merged).unwrap();
        let loaded = load_ui_settings(&ctx).unwrap();
        assert_eq!(loaded.theme.as_deref(), Some("light"));
        assert_eq!(loaded.collapsed_folders.len(), 2);

        // An empty list drops the vault's entry.
        set_collapsed_folders(&ctx, "vault-a", vec![]).unwrap();
        let loaded = load_ui_settings(&ctx).unwrap();
        assert!(!loaded.collapsed_folders.contains_key("vault-a"));
        assert!(!std::fs::read_to_string(config_dir.join("ui.toml")).unwrap().contains("vault-a"));
    }
    #[test]
    fn left_sidebar_visible_round_trip_and_old_file_without_it() {
        let tmp = TempDir::new().unwrap();
        let config_dir = tmp.path().join("config");
        let ctx = CerboContext {
            config_dir: config_dir.clone(),
            cache_dir: tmp.path().join("cache"),
        };
        std::fs::create_dir_all(&config_dir).unwrap();
        // A file written before the toolbar existed: no `leftSidebarVisible`.
        std::fs::write(
            config_dir.join("ui.toml"),
            "theme = \"dark\"\nsidebarWidth = 137\nrightSidebarVisible = false\n",
        )
        .unwrap();

        let loaded = load_ui_settings(&ctx).unwrap();
        assert_eq!(loaded.left_sidebar_visible, None, "missing field means shown");
        assert_eq!(loaded.right_sidebar_visible, Some(false));

        let hidden = merge_ui_settings(&loaded, None, None, None, None, Some(false), None, None, None);
        save_ui_settings(&ctx, &hidden).unwrap();
        let loaded = load_ui_settings(&ctx).unwrap();
        assert_eq!(loaded.left_sidebar_visible, Some(false));
        assert_eq!(loaded.sidebar_width, Some(137), "other settings survive");
        assert!(std::fs::read_to_string(config_dir.join("ui.toml")).unwrap().contains("leftSidebarVisible = false"));

        // Saving other settings keeps the tree state.
        let kept = merge_ui_settings(&loaded, Some("light".into()), None, None, None, None, None, None, None);
        assert_eq!(kept.left_sidebar_visible, Some(false));
    }

    #[test]
    fn right_panel_tab_round_trip_and_old_file_without_it() {
        let tmp = TempDir::new().unwrap();
        let config_dir = tmp.path().join("config");
        let ctx = CerboContext {
            config_dir: config_dir.clone(),
            cache_dir: tmp.path().join("cache"),
        };
        std::fs::create_dir_all(&config_dir).unwrap();
        std::fs::write(config_dir.join("ui.toml"), "theme = \"dark\"\nsidebarWidth = 137\n").unwrap();

        let loaded = load_ui_settings(&ctx).unwrap();
        assert_eq!(loaded.right_panel_tab, None, "missing field means the default tab");

        let picked = merge_ui_settings(&loaded, None, None, None, None, None, None, None, Some("outline".into()));
        save_ui_settings(&ctx, &picked).unwrap();
        let loaded = load_ui_settings(&ctx).unwrap();
        assert_eq!(loaded.right_panel_tab.as_deref(), Some("outline"));
        assert_eq!(loaded.sidebar_width, Some(137), "other settings survive");
        assert!(std::fs::read_to_string(config_dir.join("ui.toml")).unwrap().contains("rightPanelTab = \"outline\""));

        // Saving other settings keeps the tab.
        let kept = merge_ui_settings(&loaded, Some("light".into()), None, None, None, None, None, None, None);
        assert_eq!(kept.right_panel_tab.as_deref(), Some("outline"));
    }

    #[test]
    fn zoom_round_trip_and_old_file_without_it() {
        let tmp = TempDir::new().unwrap();
        let config_dir = tmp.path().join("config");
        let ctx = CerboContext { config_dir: config_dir.clone(), cache_dir: tmp.path().join("cache") };
        std::fs::create_dir_all(&config_dir).unwrap();
        std::fs::write(config_dir.join("ui.toml"), "theme = \"dark\"\nsidebarWidth = 137\n").unwrap();
        assert_eq!(load_ui_settings(&ctx).unwrap().zoom, None, "missing field means 100%");

        let mut zoomed = load_ui_settings(&ctx).unwrap();
        zoomed.zoom = Some(1.25);
        save_ui_settings(&ctx, &zoomed).unwrap();
        let loaded = load_ui_settings(&ctx).unwrap();
        assert_eq!(loaded.zoom, Some(1.25));
        assert_eq!(loaded.sidebar_width, Some(137), "other settings survive");

        // Saving other settings keeps the zoom.
        let kept = merge_ui_settings(&loaded, Some("light".into()), None, None, None, None, None, None, None);
        assert_eq!(kept.zoom, Some(1.25));
    }

    #[test]
    fn active_view_round_trips_per_vault_and_clears() {
        let tmp = TempDir::new().unwrap();
        let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
        assert!(load_ui_settings(&ctx).unwrap().active_views.is_empty());

        set_active_view(&ctx, "vault-a", Some("view-1".into())).unwrap();
        set_active_view(&ctx, "vault-b", Some("view-2".into())).unwrap();
        let loaded = load_ui_settings(&ctx).unwrap();
        assert_eq!((loaded.active_views["vault-a"].as_str(), loaded.active_views["vault-b"].as_str()), ("view-1", "view-2"));

        set_active_view(&ctx, "vault-a", None).unwrap();
        assert!(!load_ui_settings(&ctx).unwrap().active_views.contains_key("vault-a"));
        assert_eq!(load_ui_settings(&ctx).unwrap().active_views.len(), 1);
    }

    #[test]
    fn tree_filter_defaults_to_hiding_attachments_and_round_trips() {
        let tmp = TempDir::new().unwrap();
        let ctx = CerboContext { config_dir: tmp.path().join("config"), cache_dir: tmp.path().join("cache") };
        assert_eq!(tree_hidden_types(&load_ui_settings(&ctx).unwrap(), "vault-a"), ["Attachment", "Memory"]);

        set_tree_hidden_types(&ctx, "vault-a", vec!["Ontology".into(), "Attachment".into(), "Ontology".into()]).unwrap();
        set_tree_hidden_types(&ctx, "vault-b", vec![]).unwrap();
        let loaded = load_ui_settings(&ctx).unwrap();
        assert_eq!(tree_hidden_types(&loaded, "vault-a"), ["Attachment", "Ontology"], "sorted, once each");
        assert!(tree_hidden_types(&loaded, "vault-b").is_empty(), "an empty list shows every type");
        assert_eq!(tree_hidden_types(&loaded, "vault-c"), ["Attachment", "Memory"]);

        let kept = merge_ui_settings(&loaded, Some("light".into()), None, None, None, None, None, None, None);
        assert_eq!(kept.tree_hidden_types, loaded.tree_hidden_types, "saving other settings keeps the filter");
    }
}
