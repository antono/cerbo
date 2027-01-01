//! The vaults Cerbo knows: reading the list, adding a folder to it, taking
//! vaults out of it.

use std::path::{Path, PathBuf};

use cerbo_core::layout::{self, Layout};
use cerbo_core::vault::{self, Vault};
use cerbo_core::{state, storage, vault_folder};
use cerbruno_shell::{Backend, Confirm, Lane, Shell};
use rune::Tx;

use crate::{import, parts, slot};

/// How many names a question lists before "and N more".
const NAMES: usize = 5;

#[derive(Default)]
pub(crate) struct Vaults {
    pub list: Vec<Vault>,
    /// The ids of those whose folder is gone.
    pub missing: Vec<String>,
    /// The vault that opens next time, here and in the other Cerbo apps.
    pub active: Option<String>,
    /// Where vaults without a folder of their own are kept.
    pub storage: String,
    /// A folder is being added to the list.
    pub adding: bool,
}

impl Vaults {
    pub fn find(&self, id: &str) -> Option<&Vault> {
        self.list.iter().find(|v| v.id == id)
    }

    pub fn is_missing(&self, id: &str) -> bool {
        self.missing.iter().any(|m| m == id)
    }
}

struct Read {
    list: Vec<Vault>,
    missing: Vec<String>,
    active: Option<String>,
    storage: Result<String, String>,
}

fn read(b: &Backend) -> Result<Read, String> {
    let list = b.vaults()?;
    let missing = list.iter().filter(|v| vault::is_missing(v));
    Ok(Read {
        missing: missing.map(|v| v.id.clone()).collect(),
        active: state::load_state(b.dirs())?.active_vault_id,
        storage: storage::storage_dir(b.dirs()).map(|dir| dir.display().to_string()),
        list,
    })
}

pub(crate) fn reload(s: &mut Shell) {
    reload_then(s, |_, _| {});
}

/// Read the list again, then go on. An unreadable list stays as it was.
pub(crate) fn reload_then(s: &mut Shell, then: impl FnOnce(&mut Shell, &mut Tx) + Send + 'static) {
    s.spawn(Lane::Files, read, |s, read, tx| {
        match read {
            Ok(read) => {
                let vaults = s.get_mut::<Vaults>();
                vaults.list = read.list;
                vaults.missing = read.missing;
                vaults.active = read.active;
                match read.storage {
                    Ok(storage) => vaults.storage = storage,
                    Err(e) => s.fail("Could not find the vault storage", e),
                }
            }
            Err(e) => s.fail("Could not read the list of vaults", e),
        }
        then(s, tx);
    });
}

/// Ask for a folder, put it in the list and open it.
pub(crate) fn add(s: &mut Shell, tx: &mut Tx) {
    if s.get::<Vaults>().adding || !slot::free(s, tx) {
        return;
    }
    parts::choose_folder("Add vault", |s, folder, _| register(s, folder), tx);
}

fn register(s: &mut Shell, folder: PathBuf) {
    s.get_mut::<Vaults>().adding = true;
    s.spawn(
        Lane::Files,
        move |b| {
            // Else a folder with the right name stays in the list although
            // nothing in it can be opened, and any other one is told to get
            // the right name, which does not make it a vault.
            if layout::detect(&folder) == Layout::None
                && layout::not_fetched_message(&folder).is_none()
            {
                return Ok(Added::NoVault(folder));
            }
            let path = folder.display().to_string();
            vault::vault_add(b.dirs(), name_of(&folder), path).map(Added::Vault)
        },
        |s, added: Result<Added, String>, tx| {
            s.get_mut::<Vaults>().adding = false;
            match added {
                Ok(Added::Vault(vault)) => open_new(s, vault.id, tx),
                Ok(Added::NoVault(folder)) => offer_import(s, folder),
                Err(e) => s.fail("Could not add the vault", e),
            }
        },
    );
}

enum Added {
    Vault(Vault),
    /// A folder without a vault in it.
    NoVault(PathBuf),
}

fn offer_import(s: &mut Shell, folder: PathBuf) {
    let ask = Confirm {
        title: "Not a Cerbo vault".into(),
        text: format!(
            "There is no Cerbo vault in {}. If it has your notes, Import vault copies them into a vault; the folder itself is not changed.",
            folder.display()
        ),
        yes: "Import vault".into(),
        danger: false,
    };
    s.confirm(ask, move |s, tx| import::show_for(s, folder, tx));
}

/// The name of a vault in this folder: `notes` for `notes.cerbo`.
pub(crate) fn name_of(folder: &Path) -> String {
    vault_folder::stem(folder)
        .or_else(|| folder.file_name()?.to_str())
        .unwrap_or_default()
        .to_owned()
}

/// Open a vault that was just put in the list.
pub(crate) fn open_new(s: &mut Shell, id: String, tx: &mut Tx) {
    reload(s);
    s.open_vault(id, None, tx);
}

/// Open the folder of the open vault in the file manager.
pub(crate) fn show_folder(s: &mut Shell, tx: &mut Tx) {
    let Some(root) = s.vault().map(|v| v.root.clone()) else {
        return;
    };
    if let Err(e) = tx.open_path(root) {
        s.fail("Could not open the folder", e);
    }
}

/// Ask, then take these vaults out of the list. Their files stay.
pub(crate) fn ask_remove(s: &mut Shell, ids: Vec<String>) {
    let vaults = s.get::<Vaults>();
    let asked: Vec<&Vault> = ids.iter().filter_map(|id| vaults.find(id)).collect();
    if asked.is_empty() {
        return;
    }
    let title = match asked.len() {
        1 => "Remove vault from list?".to_owned(),
        n => format!("Remove {n} vaults from list?"),
    };
    let missing = asked.iter().all(|v| vaults.is_missing(&v.id));
    let ask = Confirm {
        title,
        text: remove_text(&asked, missing),
        yes: "Remove".into(),
        danger: true,
    };
    s.confirm(ask, move |s, tx| remove(s, ids, missing, tx));
}

fn remove_text(vaults: &[&Vault], missing: bool) -> String {
    if let [vault] = vaults {
        let (name, path) = (&vault.name, vault.path.display());
        return if missing {
            format!(
                "\"{name}\" will be removed from Cerbo's list. Its folder {path} no longer exists."
            )
        } else {
            format!(
                "\"{name}\" will be removed from Cerbo's list. Its files stay in {path}; Add vault brings it back."
            )
        };
    }
    let names: Vec<_> = vaults.iter().map(|v| format!("\"{}\"", v.name)).collect();
    let names = shorten(&names, NAMES);
    if missing {
        format!(
            "These vaults' folders no longer exist; they will be removed from Cerbo's list: {names}."
        )
    } else {
        format!(
            "These vaults will be removed from Cerbo's list: {names}. Their files stay where they are."
        )
    }
}

/// "a, b and 3 more"
pub(crate) fn shorten(names: &[String], shown: usize) -> String {
    let head = names[..names.len().min(shown)].join(", ");
    match names.len().saturating_sub(shown) {
        0 => head,
        more => format!("{head} and {more} more"),
    }
}

/// With `missing`, a vault whose folder came back meanwhile stays.
fn remove(s: &mut Shell, ids: Vec<String>, missing: bool, tx: &mut Tx) {
    // Without an open vault, the last one may be what could not be opened.
    let last = s.get::<Vaults>().active.as_ref();
    let open = s.vault().map(|v| &v.id).or(last);
    let closes = open.is_some_and(|id| ids.contains(id));
    let work = move |b: &Backend| {
        let gone = vault::missing_vaults(b.dirs())?;
        for id in ids {
            if !missing || gone.iter().any(|v| v.id == id) {
                vault::vault_remove(b.dirs(), id)?;
            }
        }
        Ok(())
    };
    let unregister = move |s: &mut Shell, _: &mut Tx| {
        s.spawn(
            Lane::Files,
            work,
            move |s, removed: Result<(), String>, _| {
                if let Err(e) = removed {
                    s.fail("Could not remove the vault", e);
                }
                reload_then(s, move |s, tx| {
                    if closes {
                        open_next(s, tx);
                    }
                });
            },
        );
    };
    if closes {
        // Its edits are saved while Cerbo still knows it.
        s.after_flush(unregister, tx);
    } else {
        unregister(s, tx);
    }
}

/// The open vault may be gone from the list: open the one that is active now.
fn open_next(s: &mut Shell, tx: &mut Tx) {
    let vaults = s.get::<Vaults>();
    let open = s.vault().map(|v| v.id.as_str());
    if open.is_some_and(|id| vaults.find(id).is_some()) {
        return;
    }
    match vaults.active.clone() {
        Some(next) => s.open_vault(next, None, tx),
        None => s.close_vault(tx),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault(name: &str) -> Vault {
        Vault {
            id: name.to_owned(),
            name: name.to_owned(),
            path: format!("/vaults/{name}.cerbo").into(),
            is_auto: false,
        }
    }

    #[test]
    fn a_question_about_many_vaults_names_five_of_them() {
        let vaults: Vec<_> = ["a", "b", "c", "d", "e", "f", "g"].map(vault).into();
        let all: Vec<_> = vaults.iter().collect();
        assert_eq!(
            remove_text(&all, true),
            "These vaults' folders no longer exist; they will be removed from Cerbo's list: \
             \"a\", \"b\", \"c\", \"d\", \"e\" and 2 more."
        );
        assert_eq!(
            remove_text(&all[..2], false),
            "These vaults will be removed from Cerbo's list: \"a\", \"b\". Their files stay where \
             they are."
        );
    }
}
