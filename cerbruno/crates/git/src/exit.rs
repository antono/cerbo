//! The commit before the app ends, so that nothing stays uncommitted. It asks
//! no agent and pushes nothing.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cerbo_core::git;
use cerbo_core::rpc::{CODE_CLIENT_TIMEOUT, CODE_TIMED_OUT, Call, RpcError};
use cerbruno_backend::{Backend, no_panic};
use cerbruno_shell::{Lane, QuitCheck, Shell, VaultSession, widgets};
use rune::{Align, Cx, El, Tx, col};
use rune_kit::KitCx;
use serde_json::Value;

use crate::{status, ui};

/// The daemon begins no commit after this time.
const BUDGET: Duration = Duration::from_secs(10);
/// Its answer is waited for a little longer: only it knows what it did.
const GRACE: Duration = Duration::from_secs(2);

#[derive(Default)]
pub enum Exit {
    #[default]
    No,
    Committing,
    Failed {
        error: String,
        /// No answer came, so the commit may still be made.
        uncertain: bool,
    },
}

/// Closing the window asks first while there is something to commit.
pub const CHECK: QuitCheck = QuitCheck {
    applies: may_commit,
    view: |_, cx| {
        let k = cx.kit();
        // As the rest of the question.
        ui::hint(&k, "The vault’s uncommitted changes are committed first.")
            .align(Align::Center)
            .key("git-quit-note")
    },
};

/// Whether there is something to commit, or nobody could find out.
fn may_commit(s: &Shell) -> bool {
    status::is_backed(s) && (status::known(s).is_none() || status::is_dirty(s))
}

/// The person chose to quit and everything is saved. The daemon says whether
/// there is something to commit: what was saved a moment ago is in no status
/// yet.
pub fn quit(s: &mut Shell, tx: &mut Tx) {
    let vault = s.vault().filter(|_| !status::is_not_in_git(s)).cloned();
    let Some(vault) = vault else {
        tx.close_window();
        return;
    };
    if matches!(s.get::<Exit>(), Exit::No) {
        s.blocking_modal(true);
    }
    s.insert(Exit::Committing);
    let hold = s.hold_saves("exit");
    // Not `spawn_vault`: another vault may be open when the answer comes, and
    // the app ends all the same.
    s.spawn(
        Lane::Free,
        move |b| {
            let _hold = hold;
            let sent = no_panic(|| Ok(commit(b, &vault)));
            sent.unwrap_or_else(|why| Err(RpcError::new("failed", why)))
        },
        |s, sent, tx| match sent {
            Ok(_) => tx.close_window(),
            Err(e) => s.insert(failure(&e)),
        },
    );
}

fn commit(b: &Backend, vault: &VaultSession) -> Result<Value, RpcError> {
    if !git::is_git_backed(&vault.root) {
        return Ok(Value::Null);
    }
    let deadline = SystemTime::now() + BUDGET;
    let deadline = deadline.duration_since(UNIX_EPOCH).unwrap_or_default();
    let call = Call::GitCommit {
        vault: vault.id.clone(),
        body: None,
        exit: true,
        expected: None,
        deadline_ms: u64::try_from(deadline.as_millis()).ok(),
    };
    b.daemon().call_slow(call, BUDGET + GRACE)
}

/// The daemon went away after it got the call, so nobody knows what it did.
fn is_lost(e: &RpcError) -> bool {
    e.message == "the daemon closed the connection" || e.message.starts_with("Connection reset")
}

fn failure(e: &RpcError) -> Exit {
    let seconds = BUDGET.as_secs();
    let error = match e.code.as_str() {
        CODE_TIMED_OUT => format!(
            "the commit did not start within {seconds} seconds; the changes are not committed"
        ),
        CODE_CLIENT_TIMEOUT => {
            format!("the commit did not finish within {seconds} seconds and may still complete")
        }
        _ if is_lost(e) => "the background service stopped before it answered".to_owned(),
        _ => e.message.trim().trim_end_matches('.').to_owned(),
    };
    Exit::Failed {
        error,
        uncertain: e.code == CODE_CLIENT_TIMEOUT || is_lost(e),
    }
}

fn cancel(s: &mut Shell, _: &mut Tx) {
    s.insert(Exit::No);
    s.blocking_modal(false);
    status::refresh(s);
}

pub fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let k = cx.kit();
    let (title, body, buttons) = match s.get::<Exit>() {
        Exit::No => return,
        Exit::Committing => (
            // Not the title of the question: nothing is asked any more.
            "Quitting Cerbo",
            "Committing the vault’s uncommitted changes…".to_owned(),
            vec![
                widgets::danger(&k, "Quitting…")
                    .disabled(true)
                    .build(&k)
                    .key("git-exit-wait"),
            ],
        ),
        Exit::Failed { error, uncertain } => {
            let (title, body) = if *uncertain {
                (
                    "Commit not confirmed",
                    format!(
                        "Cerbo could not confirm the commit of the vault’s changes: {error}. \
                         Cancel to see the vault’s git status before quitting."
                    ),
                )
            } else {
                (
                    "Changes not committed",
                    format!(
                        "Cerbo could not commit the vault’s changes: {error}. They stay \
                         uncommitted in the vault."
                    ),
                )
            };
            let cancel = widgets::secondary("Cancel")
                .on_press(cancel)
                .build(&k)
                .key("git-exit-cancel")
                .autofocus();
            let anyway = widgets::danger(&k, "Quit anyway")
                .on_press(|_: &mut Shell, tx: &mut Tx| tx.close_window())
                .build(&k)
                .key("git-exit-anyway");
            (title, body, vec![cancel, anyway])
        }
    };
    let waits = matches!(s.get::<Exit>(), Exit::Committing);
    widgets::dialog("git-exit", title)
        .child(col().w_full().child(ui::plain(&k, body)))
        .body_scrollable(true)
        .footer(widgets::footer(&k, "", buttons))
        .close_button(false)
        .click_outside(false)
        .close_disabled(waits)
        .on_close_tx(move |s: &mut Shell, tx: &mut Tx| {
            if !waits {
                cancel(s, tx);
            }
        })
        .build(&k, layer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_answer_is_uncertain() {
        let of = |code, message| match failure(&RpcError::new(code, message)) {
            Exit::Failed { error, uncertain } => (error, uncertain),
            _ => unreachable!(),
        };
        let late = of(CODE_CLIENT_TIMEOUT, "");
        assert!(late.0.contains("may still complete") && late.1);
        let refused = of(CODE_TIMED_OUT, "");
        assert!(refused.0.contains("did not start within 10 seconds") && !refused.1);
        let gone = of("failed", "the daemon closed the connection");
        assert!(gone.0.contains("stopped before it answered") && gone.1);
        assert!(of("failed", "Connection reset by peer (os error 104)").1);
        assert!(!of("failed", "send: Broken pipe (os error 32)").1);
        assert_eq!(of("failed", "No name."), ("No name".to_owned(), false));
    }
}
