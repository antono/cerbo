//! What the person can do with whole vaults. Each flow asks, calls the
//! services and has the app open what comes out of it.

use crate::unfinished::Unfinished;
use crate::{clone, import, info, names, new_vault, opening, selector};
use cerbo_core::vault::Vault;
use cerbo_services::ServiceError;
use cerbo_ui::pick::{Pick, What};
use cerbo_ui::{AppMsg, AreaCx, LeaveReason, Question};
use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

/// More names than this become "and 137 more".
const NAMES_SHOWN: usize = 5;

/// All clones are the same.
#[derive(Clone)]
pub struct Vaults(Rc<Inner>);

struct Inner {
    cx: AreaCx,
    unfinished: Unfinished,
    /// Counts the requests to open a vault; only the last one goes through.
    turn: Rc<Cell<u64>>,
}

impl Vaults {
    pub fn new(cx: &AreaCx) -> Self {
        let me = Self(Rc::new(Inner { cx: cx.clone(), unfinished: Unfinished::new(cx), turn: Rc::default() }));
        let task = me.clone();
        relm4::spawn_local(async move { task.look_for_unfinished(None).await });
        me
    }

    pub fn unfinished(&self) -> &adw::Banner {
        self.0.unfinished.widget()
    }

    pub fn cx(&self) -> &AreaCx {
        &self.0.cx
    }

    /// The requests of this area that are not about git.
    pub fn handle(&self, msg: AppMsg) {
        let me = self.clone();
        match msg {
            AppMsg::OpenVault { vault } => self.open(vault),
            AppMsg::ToggleVaultSelector => selector::toggle(self.cx()),
            AppMsg::AddVault => self.flow(async move { me.add().await }),
            AppMsg::NewVault => self.dialog("new-vault-dialog", async move {
                if let Some(vault) = new_vault::ask(me.cx()).await {
                    me.open_new(vault);
                }
            }),
            AppMsg::CloneVault => self.dialog("clone-vault-dialog", async move { clone::ask(&me).await }),
            AppMsg::ImportVault => self.dialog("import-vault-dialog", async move { import::ask(&me).await }),
            AppMsg::VaultInfo { vault } => {
                let Some(vault) = self.named(vault) else { return };
                self.dialog(info::NAME, async move { info::show(&me, vault).await });
            }
            AppMsg::ShowVaultFolder { vault } => {
                if let Some(vault) = self.named(vault) {
                    let cx = self.cx().clone();
                    cx.clone().ask_always(
                        move |s| s.vault_show_folder(&vault),
                        move |r| {
                            if let Err(e) = r {
                                cx.failed("show the folder", &e);
                            }
                        },
                    );
                }
            }
            AppMsg::AskRemoveVaults { vaults } => self.flow(async move { me.remove(vaults).await }),
            AppMsg::FinishMove => self.flow(async move { me.finish_move().await }),
            other => debug_assert!(false, "not for the vaults area: {other:?}"),
        }
    }

    fn flow(&self, work: impl Future<Output = ()> + 'static) {
        relm4::spawn_local(work);
    }

    /// Run a flow that shows the dialog `name`, or close it when it is open.
    fn dialog(&self, name: &str, work: impl Future<Output = ()> + 'static) {
        if !self.cx().dialogs.close(name) && self.cx().dialogs.close_all() {
            self.flow(work);
        }
    }

    fn named(&self, vault: Option<String>) -> Option<String> {
        vault.or_else(|| self.cx().state.read().vault.clone())
    }

    pub fn vault(&self, id: &str) -> Option<Vault> {
        self.cx().state.read().vaults.iter().find(|v| v.id == id).cloned()
    }

    // ── Open ───────────────────────────────────────────────────────────────

    /// Open a vault once nothing stands in the way.
    pub fn open(&self, vault: String) {
        let (cx, turn) = (self.cx().clone(), self.0.turn.clone());
        turn.set(turn.get() + 1);
        let mine = turn.get();
        let me = self.clone();
        self.flow(async move {
            match opening::prepare(&me, vault, move || turn.get() == mine).await {
                Ok(Some(vault)) => cx.send(AppMsg::EnterVault { vault }),
                Ok(None) => {}
                Err(e) => cx.failed("open the vault", &e),
            }
        });
    }

    /// Open a vault that is not in the state's list yet.
    pub fn open_new(&self, vault: Vault) {
        self.cx().send(AppMsg::ReloadVaults);
        self.open(vault.id);
    }

    /// Save everything before the open vault's folder changes; says why when
    /// that does not work.
    pub async fn saved(&self, vault: &str) -> Result<(), String> {
        let open = self.cx().state.read().vault.as_deref() == Some(vault);
        if open { self.cx().leave.run(LeaveReason::SwitchVault).await } else { Ok(()) }
    }

    async fn add(&self) {
        let cx = self.cx();
        let pick = Pick::new(What::Folder, "Add Vault").start(gtk::glib::home_dir());
        let Some(path) = cx.pick(pick).await.pop() else { return };
        cx.send(AppMsg::Busy(Some("Adding Vault…".into())));
        let name = names::added_name(&path);
        let added = cx.wait(move |s| s.vault_add(&name, &path)).await;
        cx.send(AppMsg::Busy(None));
        match added {
            Ok(vault) => self.open_new(vault),
            Err(e) => cx.failed("add the vault", &ServiceError::new(&e.code, add_problem(&e.message))),
        }
    }

    // ── Remove ─────────────────────────────────────────────────────────────

    async fn remove(&self, ids: Vec<String>) {
        let cx = self.cx();
        let (vaults, missing) = {
            let state = cx.state.read();
            let vaults: Vec<Vault> = state.vaults.iter().filter(|v| ids.contains(&v.id)).cloned().collect();
            (vaults, state.missing_vaults.iter().cloned().collect::<HashSet<_>>())
        };
        if vaults.is_empty() {
            return;
        }
        let heading = match vaults.len() {
            1 => "Remove Vault From List?".to_owned(),
            n => format!("Remove {n} Vaults From List?"),
        };
        let question =
            Question::new("vault-remove", heading, "_Remove").destructive().body(removal_text(&vaults, &missing));
        if !cx.dialogs.ask(question).await {
            return;
        }
        let open = cx.state.read().vault.clone().filter(|open| ids.contains(open));
        if open.is_some()
            && let Err(e) = cx.leave.run(LeaveReason::SwitchVault).await
        {
            if !e.is_empty() {
                cx.failed("remove the vault", &ServiceError::failed(e));
            }
            return;
        }
        let removed = cx.wait(move |s| vaults.iter().try_for_each(|v| s.vault_remove(&v.id))).await;
        if let Err(e) = &removed {
            cx.failed("remove the vault", e);
        }
        cx.send(AppMsg::ReloadVaults);
        if open.is_none() {
            return;
        }
        let left = cx.wait(|s| Ok((s.vault_active()?, s.vault_list()?.vaults.is_empty()))).await;
        let (next, none) = left.unwrap_or_default();
        if none {
            cx.dialogs.close(selector::NAME);
        }
        cx.send(AppMsg::LeaveVault);
        if let Some(next) = next {
            self.open(next);
        }
    }

    // ── Move ───────────────────────────────────────────────────────────────

    /// Show or hide the bar about a move that was cut short, with what went
    /// wrong when it was tried just now.
    pub async fn look_for_unfinished(&self, problem: Option<String>) {
        let bar = &self.0.unfinished;
        let pending = self.cx().wait(|s| {
            let pending = s.vault_move_pending()?;
            let vaults = s.vault_list()?.vaults;
            Ok(pending.map(|p| (vaults.into_iter().find(|v| v.id == p.id), p)))
        });
        match pending.await {
            Ok(Some((vault, pending))) => {
                let name = vault.map_or_else(|| names::added_name(&pending.from), |v| v.name);
                bar.show(&name, &pending, problem.as_deref());
            }
            Ok(None) => bar.hide(),
            Err(e) => eprintln!("Error: cannot tell whether a vault move was cut short: {e}"),
        }
    }

    async fn finish_move(&self) {
        let cx = self.cx();
        let Ok(Some(pending)) = cx.wait(|s| s.vault_move_pending()).await else {
            return self.0.unfinished.hide();
        };
        let id = pending.id;
        if let Err(e) = self.saved(&id).await {
            return self.look_for_unfinished(Some(e).filter(|e| !e.is_empty())).await;
        }
        let name = self.vault(&id).map_or_else(|| names::added_name(&pending.from), |v| v.name);
        self.0.unfinished.moving(&name);
        cx.send(AppMsg::Busy(Some("Moving Vault…".into())));
        let vault = id.clone();
        let moved = cx.wait(move |s| s.vault_move(&vault)).await;
        cx.send(AppMsg::Busy(None));
        self.look_for_unfinished(moved.err().map(|e| e.to_string())).await;
        self.moved(&id);
    }

    /// The vault may be at another place or have another name now; the move
    /// closed it, so it is opened again whether it worked or not.
    pub fn moved(&self, vault: &str) {
        self.cx().send(AppMsg::ReloadVaults);
        if self.cx().state.read().vault.as_deref() == Some(vault) {
            self.open(vault.into());
        }
    }
}

/// Why a folder was not added, without the command that a terminal needs.
fn add_problem(message: &str) -> String {
    match message.split_once("; rename it with") {
        Some((why, _)) => format!("{why}. Rename the folder, then add it again."),
        None => message.into(),
    }
}

/// What will happen to these vaults; `missing` holds the ids whose folder is
/// gone.
fn removal_text(vaults: &[Vault], missing: &HashSet<String>) -> String {
    if let [vault] = vaults {
        let (name, path) = (&vault.name, vault.path.display());
        return if missing.contains(&vault.id) {
            format!("“{name}” will be removed from Cerbo’s list. Its folder {path} no longer exists.")
        } else {
            format!("“{name}” will be removed from Cerbo’s list. Its files stay in {path}; Add Vault brings it back.")
        };
    }
    let names = vaults.iter().take(NAMES_SHOWN).map(|v| format!("“{}”", v.name)).collect::<Vec<_>>().join(", ");
    let list = match vaults.len().saturating_sub(NAMES_SHOWN) {
        0 => names,
        more => format!("{names} and {more} more"),
    };
    if vaults.iter().all(|v| missing.contains(&v.id)) {
        format!("These vaults’ folders no longer exist; they will be removed from Cerbo’s list: {list}.")
    } else {
        format!("These vaults will be removed from Cerbo’s list: {list}. Their files stay where they are.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault(n: usize) -> Vault {
        Vault { id: format!("id-{n}"), name: format!("Vault {n}"), path: format!("/vaults/{n}").into(), is_auto: false }
    }

    #[test]
    fn a_folder_with_a_wrong_name_points_at_no_command() {
        let core = "the vault folder /v/137 must end in .cerbo; rename it with `cerbo vault move /v/137 /v/137.cerbo`";
        let said = add_problem(core);
        assert_eq!(said, "the vault folder /v/137 must end in .cerbo. Rename the folder, then add it again.");
        assert_eq!(add_problem("no vault there"), "no vault there");
    }

    #[test]
    fn says_what_happens_to_the_files() {
        let text = removal_text(&[vault(137)], &HashSet::new());
        assert!(text.contains("“Vault 137”") && text.contains("Its files stay in /vaults/137"));
        let text = removal_text(&[vault(137)], &HashSet::from(["id-137".into()]));
        assert!(text.contains("/vaults/137 no longer exists"));
        let many: Vec<Vault> = (0..NAMES_SHOWN + 2).map(vault).collect();
        let missing = many.iter().map(|v| v.id.clone()).collect();
        let text = removal_text(&many, &missing);
        assert!(
            text.contains("folders no longer exist") && text.contains("“Vault 0”") && text.ends_with("and 2 more.")
        );
        assert!(!text.contains(&format!("“Vault {NAMES_SHOWN}”")));
        assert!(removal_text(&many, &HashSet::new()).contains("Their files stay where they are"));
    }
}
