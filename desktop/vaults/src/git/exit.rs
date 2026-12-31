//! Quitting commits what is not committed yet.

use super::Git;
use super::message::exit_failure;
use adw::prelude::*;
use cerbo_ui::{LeaveReason, Question};
use gtk::glib;
use std::time::Duration;

const NAME: &str = "exit-commit-dialog";
/// A commit that is quicker than this needs no words.
const QUICK: Duration = Duration::from_millis(200);

pub(super) fn hook(git: &Git) {
    let weak = git.downgrade();
    git.cx().leave.add("commit the vault’s changes", move |reason| {
        let git = weak.upgrade().filter(|_| reason == LeaveReason::Quit);
        async move {
            match git {
                Some(git) => commit(&git).await,
                None => Ok(()),
            }
        }
    });
}

/// `Err` with nothing in it when the person stays.
async fn commit(git: &Git) -> Result<(), String> {
    let cx = git.cx();
    let Some(vault) = git.vault() else { return Ok(()) };
    let dialog = waiting();
    let (dialogs, shown) = (cx.dialogs.clone(), dialog.clone());
    let timer = glib::spawn_future_local(async move {
        glib::timeout_future(QUICK).await;
        dialogs.present_blocking(NAME, &shown);
    });
    let answer = cx.wait(move |s| s.git_exit_commit(&vault)).await;
    timer.abort();
    dialog.set_can_close(true);
    cx.dialogs.close(NAME);
    let Err(error) = answer else { return Ok(()) };
    let (heading, text) = exit_failure(&error);
    let question = Question::new("quit-uncommitted", heading, "_Quit Anyway").destructive().body(text);
    if cx.dialogs.ask(question).await {
        return Ok(());
    }
    git.refresh();
    Err(String::new())
}

/// It goes by itself; there is nothing to press.
fn waiting() -> adw::Dialog {
    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(18).build();
    for set in [
        gtk::Box::set_margin_top,
        gtk::Box::set_margin_bottom,
        gtk::Box::set_margin_start,
        gtk::Box::set_margin_end,
    ] {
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
