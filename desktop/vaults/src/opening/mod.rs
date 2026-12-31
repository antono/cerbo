//! What may have to be done before a vault can be opened: an old layout to
//! migrate, data to fetch, a folder to rename. Each asks in a dialog; when the
//! person cancels, the vault stays closed and the one before stays open.

mod folder;
mod migration;
mod migration_text;
mod not_fetched;

use crate::vaults::Vaults;
use cerbo_services::ServiceResult;

const DIALOGS: [&str; 3] = ["migration-dialog", "not-fetched-dialog", "folder-rename-dialog"];

/// The vault to open now, which has another id than `vault` after a fetch.
/// None when it stays closed. `wanted` turns false when another vault was
/// asked for meanwhile.
pub async fn prepare(vaults: &Vaults, vault: String, wanted: impl Fn() -> bool) -> ServiceResult<Option<String>> {
    let cx = vaults.cx();
    // Questions about another vault are not worth an answer any more.
    for name in DIALOGS {
        cx.dialogs.close(name);
    }
    let id = vault.clone();
    let name = cx.wait(move |s| {
        let vaults = s.vault_list()?.vaults;
        Ok(vaults.into_iter().find(|v| v.id == id).map_or(id, |v| v.name))
    });
    let name = name.await?;

    let id = vault.clone();
    if let Some(check) = cx.wait(move |s| s.vault_migration_check(&id)).await?
        && (!wanted() || !migration::ask(cx, &vault, &name, check).await)
    {
        return Ok(None);
    }
    let mut vault = vault;
    let id = vault.clone();
    if let Some(found) = cx.wait(move |s| s.vault_fetch_check(&id)).await? {
        if !wanted() {
            return Ok(None);
        }
        match not_fetched::ask(cx, &vault, &name, found).await {
            Some(id) => vault = id,
            None => return Ok(None),
        }
    }
    let id = vault.clone();
    if let Some(check) = cx.wait(move |s| s.vault_folder_check(&id)).await?
        && (!wanted() || !folder::ask(vaults, &name, check).await)
    {
        return Ok(None);
    }
    Ok(wanted().then_some(vault))
}
