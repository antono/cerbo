//! A vault with the old layout, where everything was in `.cerbo/`, is migrated
//! before it opens.

use super::migration_text::{GitOffer, root_files_text, warnings};
use crate::forms;
use crate::git::identity;
use adw::prelude::*;
use cerbo_core::layout_migration::MigrationCheck;
use cerbo_ui::AreaCx;
use cerbo_ui::widgets::{Check, Form};
use gtk::glib::markup_escape_text;

/// Whether the vault has the new layout now.
pub async fn ask(cx: &AreaCx, vault: &str, name: &str, check: MigrationCheck) -> bool {
    if let Some(reason) = &check.too_old {
        refuse(cx, name, &check, reason);
        return false;
    }
    let form = Form::new("migration", "Update Vault Layout", "_Migrate");
    let mut text = format!(
        "“{name}” uses the old layout, where Cerbo kept everything in a hidden .cerbo/ folder. This version keeps \
         vault data at the vault root, so other tools and a git host can read it.\n\n{}",
        root_files_text(&check)
    );
    if check.resuming {
        text.push_str("\n\nAn earlier migration of this vault was interrupted; Migrate finishes it.");
    }
    form.describe(&markup_escape_text(&text));
    form.row(&forms::text_row("migration-path", "Folder", &check.path.display().to_string()));

    let git = GitOffer::of(&check).map(|offer| {
        let row = adw::SwitchRow::builder()
            .name("migration-git")
            .title(offer.title())
            .subtitle(offer.text())
            .active(true)
            .build();
        form.row(&row);
        row
    });
    forms::start_on_submit(&form);
    let warnings = warnings(&check);
    if !warnings.is_empty() {
        let group = adw::PreferencesGroup::builder().name("migration-notices").title("Before You Migrate").build();
        for (kind, text) in warnings {
            let row = adw::ActionRow::builder()
                .name(format!("migration-{kind}"))
                .title(text)
                .use_markup(false)
                .focusable(false)
                .build();
            group.add(&row);
        }
        let read = adw::SwitchRow::builder()
            .name("migration-confirm")
            .title("I have read this and want to migrate the vault where it is")
            .build();
        group.add(&read);
        form.dialog().set_focus(Some(&read));
        form.group(&group);
        let confirmed = read.downgrade();
        form.check(
            move || {
                if confirmed.upgrade().is_none_or(|r| r.is_active()) { Check::Fine } else { Check::Missing }
            },
        );
        let refresh = forms::refresher(&form);
        read.connect_active_notify(move |_| refresh());
    }

    let (app, id) = (cx.clone(), vault.to_owned());
    let done = forms::run_blocking(cx, &form, move || {
        let (cx, id, git) = (app.clone(), id.clone(), git.as_ref().is_some_and(|g| g.is_active()));
        async move {
            if git && !identity::ensure(&cx, "migration", "Migrate").await {
                return Err("The commits need a name and email. Give them, or migrate without git.".into());
            }
            cx.wait(move |s| s.vault_migrate(&id, git)).await.map_err(|e| e.to_string())
        }
    })
    .await;
    let Some(done) = done else { return false };
    for warning in done.guide_warnings {
        cx.toast(format!("Warning: {warning}"));
    }
    true
}

/// Nothing can be done here but to read why.
fn refuse(cx: &AreaCx, name: &str, check: &MigrationCheck, reason: &str) {
    // hig: `Question` has a button that does something, and there is nothing to do
    let dialog = adw::AlertDialog::new(
        Some("Vault Cannot Be Opened"),
        Some(&format!(
            "“{name}” in {} uses an old layout. This vault cannot be migrated: {}.",
            check.path.display(),
            without_command(reason)
        )),
    );
    dialog.add_response("close", "_Close");
    dialog.set_close_response("close");
    cx.dialogs.present_blocking("migration-dialog", &dialog);
}

/// The window has Import Vault where the terminal has a command.
fn without_command(reason: &str) -> String {
    reason.replace("again with 'cerbo import-vault' into a new vault", "again into a new vault with Import Vault")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vault_that_is_too_old_points_at_no_command() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".cerbo")).unwrap();
        std::fs::write(dir.path().join(".cerbo/ontology-map.json"), "{}").unwrap();
        let reason = without_command(&cerbo_core::layout_migration::too_old(dir.path()).unwrap());
        assert!(reason.contains("into a new vault with Import Vault") && !reason.contains("cerbo import"), "{reason}");
    }
}
