//! `ui.toml`, shared with the Tauri desktop, and `gtk.toml`, this app's own.

use super::lock;
use crate::{ServiceResult, Services};
use cerbo_core::ui_settings::{self, UiSettings};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// What only the native desktop keeps (`gtk.toml` in the config directory).
/// Areas add their own keys to `areas`, under their area's name.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GtkSettings {
    pub right_panel_width: Option<u32>,
    pub maximized: bool,
    pub areas: BTreeMap<String, toml::Table>,
}

impl Services {
    fn gtk_settings_path(&self) -> PathBuf {
        self.context().config_dir.join("gtk.toml")
    }

    /// The shared settings.
    pub fn ui_settings(&self) -> ServiceResult<UiSettings> {
        Ok(ui_settings::load_ui_settings(self.context())?)
    }

    /// Change the fields that are set; the others stay. What is kept per vault
    /// (folded folders, views, hidden types) has methods of its own.
    pub fn ui_settings_save(&self, change: &UiSettings) -> ServiceResult<()> {
        let _turn = lock(&self.local.settings);
        let change = change.clone();
        let current = ui_settings::load_ui_settings(self.context())?;
        let mut merged = ui_settings::merge_ui_settings(
            &current,
            change.theme,
            change.font_size,
            change.sidebar_width,
            change.right_sidebar_visible,
            change.left_sidebar_visible,
            change.window_bounds,
            change.last_sparql_query,
            change.right_panel_tab,
        );
        merged.zoom = change.zoom.or(current.zoom);
        Ok(ui_settings::save_ui_settings(self.context(), &merged)?)
    }

    /// The folders a person collapsed in a vault's tree.
    pub fn set_collapsed_folders(&self, vault: &str, folders: Vec<String>) -> ServiceResult<()> {
        let _turn = lock(&self.local.settings);
        Ok(ui_settings::set_collapsed_folders(self.context(), vault, folders)?)
    }

    /// The view the sidebar shows; `None` is the default one.
    pub fn set_active_view(&self, vault: &str, view: Option<&str>) -> ServiceResult<()> {
        let _turn = lock(&self.local.settings);
        Ok(ui_settings::set_active_view(self.context(), vault, view.map(str::to_string))?)
    }

    /// Object types the tree hides.
    pub fn tree_hidden_types(&self, vault: &str) -> ServiceResult<Vec<String>> {
        Ok(ui_settings::tree_hidden_types(&self.ui_settings()?, vault))
    }

    /// Set the object types the tree hides.
    pub fn set_tree_hidden_types(&self, vault: &str, types: Vec<String>) -> ServiceResult<()> {
        let _turn = lock(&self.local.settings);
        Ok(ui_settings::set_tree_hidden_types(self.context(), vault, types)?)
    }

    /// This app's own settings; the defaults when there is no file.
    pub fn gtk_settings(&self) -> ServiceResult<GtkSettings> {
        let path = self.gtk_settings_path();
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok(toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(GtkSettings::default()),
            Err(e) => Err(format!("{}: {e}", path.display()).into()),
        }
    }

    /// Replace this app's own settings.
    pub fn gtk_settings_save(&self, settings: &GtkSettings) -> ServiceResult<()> {
        let path = self.gtk_settings_path();
        let text = toml::to_string_pretty(settings).map_err(|e| format!("gtk.toml: {e}"))?;
        Ok(cerbo_core::fsio::write_atomic_str(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?)
    }
}
