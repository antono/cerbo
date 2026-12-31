//! A vault folder without its `.cerbo` ending is renamed before it opens.

use crate::forms;
use crate::vaults::Vaults;
use cerbo_services::local::FolderRename;
use cerbo_ui::AppMsg;
use cerbo_ui::widgets::Form;
use gtk::glib::markup_escape_text;

/// Whether the folder has its ending now.
pub async fn ask(vaults: &Vaults, name: &str, check: FolderRename) -> bool {
    let form = Form::new("folder-rename", "Rename Folder", "_Rename");
    form.describe(&markup_escape_text(&format!(
        "Every Cerbo vault folder ends in .cerbo, so you and other programs can tell it is a vault. The folder of \
         “{name}” does not, so it is renamed before the vault opens. Its pages and git history stay as they are."
    )));
    form.row(&forms::text_row("folder-rename-from", "From", &check.from.display().to_string()));
    form.row(&forms::text_row("folder-rename-to", "To", &check.to.display().to_string()));
    forms::start_on_submit(&form);
    let (me, vault) = (vaults.clone(), check.vault);
    let renamed = forms::run_blocking(vaults.cx(), &form, move || {
        let (me, vault) = (me.clone(), vault.clone());
        async move {
            let done = me.cx().wait(move |s| s.vault_folder_rename(&vault)).await;
            // It may have been cut short half-way.
            me.look_for_unfinished(None).await;
            done.map(drop).map_err(|e| e.to_string())
        }
    })
    .await
    .is_some();
    if renamed {
        vaults.cx().send(AppMsg::ReloadVaults);
    }
    renamed
}
