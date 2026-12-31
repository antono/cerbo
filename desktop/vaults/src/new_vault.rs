//! The New Vault dialog.

use crate::forms;
use crate::names::{folder_of, new_vault_check, storage_hint, typed_path};
use adw::prelude::*;
use cerbo_core::vault::Vault;
use cerbo_ui::AreaCx;
use cerbo_ui::widgets::{Check, Form};
use gtk::glib;
use std::path::PathBuf;

/// The new vault, made and registered; none when the person cancelled.
pub async fn ask(cx: &AreaCx) -> Option<Vault> {
    // Without it the hint only says less.
    let storage = cx.wait(|s| s.storage_dir()).await.ok();
    let form = Form::new("new-vault", "New Vault", "_Create");
    let name = adw::EntryRow::builder().name("new-vault-name").title("Name").build();
    let typed = name.downgrade();
    let folder = forms::folder_row(cx, "new-vault-path", "Folder (Optional)", "Choose Where to Create the Vault", {
        move |parent| in_folder(parent, &typed.upgrade().map(|n| n.text().to_string()).unwrap_or_default())
    });
    form.entry(&name, Check::filled);
    let group = adw::PreferencesGroup::builder().name("new-vault-storage").build();
    group.add(&folder);
    form.group(&group);
    form.watch(&folder, {
        let name = name.downgrade();
        move |folder| new_vault_check(&name.upgrade().map(|n| n.text().to_string()).unwrap_or_default(), folder)
    });
    let hint = {
        let (name, folder, group) = (name.downgrade(), folder.downgrade(), group.downgrade());
        move || {
            let (Some(name), Some(folder), Some(group)) = (name.upgrade(), folder.upgrade(), group.upgrade()) else {
                return;
            };
            let text = folder.text().trim().is_empty().then(|| {
                let hint = storage_hint(storage.as_deref(), folder_of(&name.text()).as_deref());
                glib::markup_escape_text(&hint).to_string()
            });
            group.set_description(text.as_deref());
        }
    };
    hint();
    for row in [&name, &folder] {
        let hint = hint.clone();
        row.connect_changed(move |_| hint());
    }
    let app = cx.clone();
    forms::run(cx, &form, move || {
        let (app, name, path) = (app.clone(), name.text().trim().to_owned(), typed_path(&folder.text()));
        async move { app.wait(move |s| s.vault_create(&name, path.as_deref())).await.map_err(|e| e.to_string()) }
    })
    .await
}

/// `<parent>/<slug>.cerbo`; a folder already named like a vault stays.
fn in_folder(parent: PathBuf, name: &str) -> String {
    if cerbo_core::vault_folder::has_suffix(&parent) {
        return parent.display().to_string();
    }
    let folder = folder_of(name).unwrap_or_else(|| "vault.cerbo".into());
    parent.join(folder).display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_folder_in_the_one_that_was_chosen() {
        assert_eq!(in_folder("/home/ann".into(), "My Notes"), "/home/ann/my-notes.cerbo");
        assert_eq!(in_folder("/home/ann".into(), ""), "/home/ann/vault.cerbo");
        assert_eq!(in_folder("/home/ann/empty.cerbo".into(), "My Notes"), "/home/ann/empty.cerbo");
    }
}
