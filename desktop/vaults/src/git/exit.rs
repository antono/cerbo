//! Quitting commits what is not committed yet. When that fails nothing is
//! lost, the changes are saved in the vault: quitting goes on, and the next
//! start tells of it.

use super::message::exit_failure;
use super::status::change_count;
use super::{Git, commit as commit_dialog};
use adw::prelude::*;
use cerbo_ui::widgets::{Notice, NoticeKind};
use cerbo_ui::{AreaCx, LeaveReason};
use gtk::glib;
use relm4::tokio::sync::oneshot;
use std::time::Duration;

const NAME: &str = "exit-commit-dialog";
/// A commit that is quicker than this needs no words.
const QUICK: Duration = Duration::from_millis(200);
/// The notice about the last quit.
const NOTICE: &str = "exit-commit";
/// Our part of `gtk.toml`.
const AREA: &str = "vaults";

/// Where `gtk.toml` keeps why the commit of this vault failed.
fn key(vault: &str) -> String {
    format!("exit-commit-failed-{vault}")
}

pub(super) fn hook(git: &Git) {
    let weak = git.downgrade();
    git.cx().leave.add("commit the vault’s changes", move |reason| {
        let git = weak.upgrade().filter(|_| reason == LeaveReason::Quit);
        async move {
            match git {
                Some(git) => commit(&git).await,
                None => {}
            }
            Ok(())
        }
    });
}

async fn commit(git: &Git) {
    let cx = git.cx();
    let Some(vault) = git.vault() else { return };
    let dialog = waiting();
    let (dialogs, shown) = (cx.dialogs.clone(), dialog.clone());
    let timer = glib::spawn_future_local(async move {
        glib::timeout_future(QUICK).await;
        dialogs.present_blocking(NAME, &shown);
    });
    let id = vault.clone();
    let answer = cx.wait(move |s| s.git_exit_commit(&id)).await;
    timer.abort();
    dialog.set_can_close(true);
    cx.dialogs.close(NAME);
    if let Err(error) = answer {
        eprintln!("Error: could not commit at quit: {error}");
        remember(cx, &vault, exit_failure(&error)).await;
    }
}

/// Keep it for the next start.
async fn remember(cx: &AreaCx, vault: &str, why: String) {
    let key = key(vault);
    let (tx, rx) = oneshot::channel();
    cx.write(
        move |s| {
            let mut settings = s.gtk_settings()?;
            settings.areas.entry(AREA.into()).or_default().insert(key, why.into());
            s.gtk_settings_save(&settings)
        },
        move |result| drop(tx.send(result)),
    );
    if let Ok(Err(e)) = rx.await {
        eprintln!("Error: could not save gtk.toml: {e}");
    }
}

/// A vault was opened: say once that the last quit left it uncommitted.
pub(super) fn tell_last(git: &Git) {
    let Some(vault) = git.vault() else { return };
    let (me, id, key) = (git.clone(), vault.clone(), key(&vault));
    git.cx().write(
        move |s| {
            let mut settings = s.gtk_settings()?;
            let Some(why) = settings.areas.get_mut(AREA).and_then(|ours| ours.remove(&key)) else { return Ok(None) };
            s.gtk_settings_save(&settings)?;
            Ok(why.as_str().map(str::to_owned))
        },
        move |answer| match answer {
            Ok(Some(why)) => drop(relm4::spawn_local(async move { tell(&me, &id, why).await })),
            Ok(None) => {}
            Err(e) => eprintln!("Error: cannot tell whether the last quit committed: {e}"),
        },
    );
}

async fn tell(git: &Git, vault: &str, why: String) {
    git.refreshed().await;
    if !git.is_open(vault) {
        return remember(git.cx(), vault, why).await;
    }
    // It may have been committed after all, or by another program since.
    if git.status().is_some_and(|s| change_count(&s) == 0) {
        return;
    }
    git.0.exit_told.replace(Some(vault.into()));
    let weak = git.downgrade();
    let notice = Notice::new(NOTICE, "Changes are not committed").kind(NoticeKind::Warning).line(why);
    git.cx().notices.show(notice.button("exit-commit-again", "Commit…", move || {
        if let Some(git) = weak.upgrade() {
            commit_dialog::toggle(&git);
        }
    }));
}

/// The notice goes with the vault it is about, and with the changes.
pub(super) fn follow(git: &Git) {
    let Some(vault) = git.0.exit_told.borrow().clone() else { return };
    if !git.is_open(&vault) || git.status().is_some_and(|s| change_count(&s) == 0) {
        git.0.exit_told.replace(None);
        git.cx().notices.remove(NOTICE);
    }
}

/// It goes by itself; there is nothing to press.
fn waiting() -> adw::Dialog {
    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(18).build();
    for set in
        [gtk::Box::set_margin_top, gtk::Box::set_margin_bottom, gtk::Box::set_margin_start, gtk::Box::set_margin_end]
    {
        set(&content, 24);
    }
    content.append(&adw::Spinner::builder().height_request(32).width_request(32).build());
    let label = gtk::Label::builder()
        .name("exit-commit-text")
        .label("Committing the vault’s uncommitted changes…")
        .wrap(true)
        .justify(gtk::Justification::Center)
        .build();
    content.append(&label);
    adw::Dialog::builder()
        .title("Quitting…")
        .can_close(false)
        .content_width(320)
        .presentation_mode(adw::DialogPresentationMode::Floating)
        .child(&content)
        .build()
}
