//! Views of the sidebar.

use crate::{ServiceResult, Services};
use cerbo_core::VaultContext;
use cerbo_core::semantic::{self, IndexOptions, QueryOutput};
use cerbo_core::uri;
use cerbo_core::view::{self, ViewMeta, ViewNode, ViewTree};

/// Runs a query node's SELECT. The caller holds the index gate around the whole
/// call, so this does not take it.
pub(super) fn queries(index: &VaultContext) -> impl Fn(&str) -> Result<Vec<String>, String> + '_ {
    move |sparql| {
        let output = semantic::query(index, sparql, IndexOptions::default()).map_err(|e| e.to_string())?;
        // Core's reader checks the shape, but takes only `cerbo:///<uuid>`,
        // while the index answers `cerbo://<vault>/<uuid>`.
        view::pages_from_output(&output)?;
        let QueryOutput::Solutions { variables, rows } = output else { return Ok(Vec::new()) };
        let vault = cerbo_core::vault_identity::read(&index.vault_path)?.unwrap_or_default();
        let column = variables.iter().position(|v| v == "page").unwrap_or_default();
        let page = |row: &Vec<Option<_>>| {
            let term = row.get(column)?.as_ref().map(ToString::to_string)?;
            uri::object_uuid_in(term.strip_prefix('<')?.strip_suffix('>')?, &vault)
        };
        Ok(rows.iter().filter_map(page).collect())
    }
}

impl Services {
    /// Every view, the default one included.
    pub fn view_list(&self, vault: &str) -> ServiceResult<Vec<ViewMeta>> {
        let ctx = self.vault_ctx(vault)?;
        self.changing(|| view::view_list(&ctx))
    }

    /// A view with its queries run.
    pub fn view_get(&self, vault: &str, view: &str) -> ServiceResult<ViewTree> {
        let (ctx, index) = (self.vault_ctx(vault)?, self.index_ctx(vault)?);
        let _turn = self.local.gate.hold();
        self.changing(|| view::view_get(&ctx, view, &queries(&index)))
    }

    /// A view's nodes as stored.
    pub fn view_nodes(&self, vault: &str, view: &str) -> ServiceResult<Vec<ViewNode>> {
        Ok(view::view_nodes(&self.vault_ctx(vault)?, view)?)
    }

    /// A new view; answers its uuid.
    pub fn view_create(&self, vault: &str, title: &str, nodes: &[ViewNode]) -> ServiceResult<String> {
        let (ctx, index) = (self.vault_ctx(vault)?, self.index_ctx(vault)?);
        let _turn = self.local.gate.hold();
        self.changing(|| view::view_create(&ctx, title, nodes, &queries(&index)))
    }

    /// Replace a view's nodes and, with `title`, its title.
    pub fn view_update(&self, vault: &str, view: &str, title: Option<&str>, nodes: &[ViewNode]) -> ServiceResult<()> {
        let (ctx, index) = (self.vault_ctx(vault)?, self.index_ctx(vault)?);
        let _turn = self.local.gate.hold();
        self.changing(|| view::view_update(&ctx, view, title, nodes, &queries(&index)))
    }

    /// Move a view to the trash.
    pub fn view_delete(&self, vault: &str, view: &str) -> ServiceResult<()> {
        let ctx = self.vault_ctx(vault)?;
        self.changing(|| view::view_delete(&ctx, view))
    }
}
