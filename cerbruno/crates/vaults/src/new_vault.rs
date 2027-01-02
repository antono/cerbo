//! Making an empty vault.

use std::path::Path;

use cerbo_core::vault::{self, Vault};
use cerbo_core::vault_folder;
use cerbruno_backend::Notice;
use cerbruno_shell::{Backend, Lane, Shell, widgets};
use rune::{Cx, El, TextEdit, Tx};
use rune_kit::{Kit, KitCx};

use crate::list::{self, Vaults};
use crate::{parts, slot};

#[derive(Default)]
pub(crate) struct NewVault {
    name: TextEdit,
    folder: TextEdit,
    busy: bool,
    error: Option<String>,
}

const NO_SUFFIX: &str = "The folder name must end in .cerbo.";
/// The key of the dialog; every element of it starts with that.
const KEY: &str = "vaults-new";

pub(crate) fn show(s: &mut Shell, tx: &mut Tx) {
    slot::show(s, NewVault::default(), tx);
    list::reload(s);
}

pub(crate) fn close(s: &mut Shell, _: &mut Tx) {
    if slot::get::<NewVault>(s).is_some_and(|d| !d.busy) {
        slot::hide::<NewVault>(s);
    }
}

/// Why a folder the person typed cannot be the folder of a vault.
pub(crate) fn folder_problem(folder: &str) -> Option<&'static str> {
    let folder = folder.trim();
    (!folder.is_empty() && !vault_folder::has_suffix(Path::new(folder))).then_some(NO_SUFFIX)
}

fn problem(name: &str, folder: &str) -> Option<&'static str> {
    if name.trim().is_empty() {
        Some("Enter a name for the vault.")
    } else if vault_folder::slug(name).is_err() {
        Some("The name needs a letter or a digit.")
    } else {
        folder_problem(folder)
    }
}

/// The hint of an empty folder field: where a vault named `name` goes.
pub(crate) fn storage_hint(s: &Shell, name: &str) -> Option<String> {
    let storage = &s.get::<Vaults>().storage;
    if storage.is_empty() {
        return None;
    }
    let folder = vault_folder::folder_name(name).map(|f| format!(", as {f}"));
    let folder = folder.unwrap_or_default();
    Some(format!(
        "Leave empty to keep the vault in {storage}{folder}"
    ))
}

/// The folder field, with a button to choose one. The chosen folder gets a new
/// one for the vault in it.
pub(crate) fn folder_field(k: &Kit, input: El, choose: El, hints: Vec<El>) -> El {
    let line = parts::with_button(input, choose);
    parts::field(k, "Folder (optional)", line, hints)
}

fn choose(_: &mut Shell, tx: &mut Tx) {
    let chosen = |s: &mut Shell, folder: std::path::PathBuf, _: &mut Tx| {
        if let Some(dialog) = slot::get_mut::<NewVault>(s) {
            dialog.folder = TextEdit::new(in_folder(&folder, &dialog.name.text_with_preedit()));
        }
    };
    parts::choose_folder("Folder for the vault", chosen, tx);
}

/// `<folder>/<slug>.cerbo` for a vault with this name.
pub(crate) fn in_folder(folder: &Path, name: &str) -> String {
    let path = match vault_folder::folder_name(name) {
        Ok(name) => folder.join(name),
        Err(_) => folder.to_owned(),
    };
    path.display().to_string()
}

fn create(s: &mut Shell, _: &mut Tx) {
    let Some(dialog) = slot::get_mut::<NewVault>(s) else {
        return;
    };
    let (name, folder) = (
        dialog.name.text_with_preedit().into_owned(),
        dialog.folder.text_with_preedit().into_owned(),
    );
    if dialog.busy || problem(&name, &folder).is_some() {
        return;
    }
    dialog.busy = true;
    dialog.error = None;
    s.spawn(
        // It downloads the ontologies every vault starts with.
        Lane::Free,
        move |b| make(b, name.trim(), folder.trim()),
        |s, made, tx| match made {
            Ok(vault) => {
                slot::hide::<NewVault>(s);
                list::open_new(s, vault.id, tx);
            }
            Err(e) => {
                if let Some(dialog) = slot::get_mut::<NewVault>(s) {
                    dialog.busy = false;
                    dialog.error = Some(e);
                }
            }
        },
    );
}

/// Without a folder, the vault goes into Cerbo's storage.
pub(crate) fn make(b: &Backend, name: &str, folder: &str) -> Result<Vault, String> {
    let folder = (!folder.is_empty()).then(|| Path::new(folder));
    let (vault, made) = vault::vault_create_named(b.dirs(), name.to_owned(), folder, true)?;
    // Without a network the vault is as good; the ontologies can come later.
    for (name, bundled) in made.bundled {
        if let Err(e) = bundled {
            eprintln!("cerbruno: {name} was not added to the new vault: {e}");
        }
    }
    if !made.guide_warnings.is_empty() {
        b.notify(Notice::Warnings(made.guide_warnings));
    }
    Ok(vault)
}

pub(crate) fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(dialog) = slot::get::<NewVault>(s) else {
        return;
    };
    let k = cx.kit();
    let busy = dialog.busy;
    let problem = problem(
        &dialog.name.text_with_preedit(),
        &dialog.folder.text_with_preedit(),
    );
    let name = parts::input(&dialog.name, "Name")
        .placeholder("Notes")
        .disabled(busy)
        .autofocus()
        .on_edit_opt(|s: &mut Shell| slot::get_mut::<NewVault>(s).map(|d| &mut d.name))
        .on_submit(create)
        .build(&k)
        .key("vaults-new-name");
    let folder = parts::input(&dialog.folder, "Folder (optional)")
        .placeholder("Cerbo's vault storage")
        .disabled(busy)
        .on_edit_opt(|s: &mut Shell| slot::get_mut::<NewVault>(s).map(|d| &mut d.folder))
        .on_submit(create)
        .build(&k)
        .key("vaults-new-folder");
    let choose = widgets::secondary("Choose…")
        .disabled(busy)
        .on_press(choose)
        .build(&k)
        .key("vaults-new-choose");
    let hint = if dialog.folder.text_with_preedit().trim().is_empty() {
        storage_hint(s, &dialog.name.text_with_preedit())
    } else {
        Some("The folder must be missing or empty, and its name must end in .cerbo.".to_owned())
    };
    let hint = hint.map(|h| parts::hint(&k, h));
    let shown = problem.filter(|_| !dialog.name.text_with_preedit().trim().is_empty());
    let body = parts::body(
        [
            Some(parts::field(&k, "Name", name, None)),
            (!s.is_mobile()).then(|| folder_field(&k, folder, choose, hint.into_iter().collect())),
        ]
        .into_iter()
        .flatten()
        .chain(shown.map(|p| parts::hint(&k, p)))
        .chain(dialog.error.as_ref().map(|e| parts::error(&k, e))),
    );
    let buttons = [
        parts::cancel(&k, busy, close).key("vaults-new-cancel"),
        widgets::primary(if busy { "Creating…" } else { "Create" })
            .disabled(busy || problem.is_some())
            .on_press(create)
            .build(&k)
            .key("vaults-new-create"),
    ];
    widgets::dialog(KEY, "New vault")
        .child(body)
        .footer(widgets::footer(&k, "Esc to cancel", buttons))
        .body_scrollable(true)
        .close_disabled(busy)
        .click_outside(!busy)
        .on_close_tx(close)
        .build(&k, layer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_form_says_what_is_wrong_with_it() {
        assert_eq!(problem(" ", ""), Some("Enter a name for the vault."));
        let no_letter = Some("The name needs a letter or a digit.");
        assert_eq!(problem("…", ""), no_letter);
        assert_eq!(problem("Notes", "/a/notes"), Some(NO_SUFFIX));
        assert_eq!(problem("Notes", "/a/.cerbo"), Some(NO_SUFFIX));
        assert_eq!(problem("Notes", "/a/notes.cerbo"), None);
        assert_eq!(problem("Notes", " "), None);
    }
}
