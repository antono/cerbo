//! Git for a vault from its info: making a repository, and naming the remote
//! it syncs with.

use std::time::Duration;

use cerbo_core::rpc::Call;
use cerbruno_shell::{Backend, Event, Lane, Shell, widgets};
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, row};
use rune_kit::Kit;

use crate::info::{self, Info};
use crate::remote::{Look, Remote};
use crate::{identity, parts, slot};

/// The first commit takes the whole vault.
const LIMIT: Duration = Duration::from_secs(600);
const FORM: &str = "vaults-setup";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// The vault is not in git.
    Enable,
    /// There is no `origin`.
    Add,
    Change,
}

impl Step {
    fn label(self) -> &'static str {
        match self {
            Step::Enable => "Enable git",
            Step::Add => "Add remote",
            Step::Change => "Change remote",
        }
    }
}

/// The step the person takes now.
pub(crate) struct Setup {
    step: Step,
    remote: Remote,
    pub busy: bool,
    error: Option<String>,
}

fn setup(s: &mut Shell) -> Option<&mut Setup> {
    slot::get_mut::<Info>(s)?.setup.as_mut()
}

/// Ask for the address. The form is the last thing in the dialog, so all of it
/// is brought on screen.
pub(crate) fn start(s: &mut Shell, step: Step, url: &str, tx: &mut Tx) {
    let Some(info) = slot::get_mut::<Info>(s) else {
        return;
    };
    let mut remote = Remote::new(url);
    remote.url = selected(url);
    info.setup = Some(Setup {
        step,
        remote,
        busy: false,
        error: None,
    });
    tx.scroll_into_view(FORM);
}

/// A text that typing replaces.
pub(crate) fn selected(text: &str) -> TextEdit {
    let mut edit = TextEdit::new(text);
    edit.set_selection(0, text.len());
    edit
}

pub(crate) fn cancel(s: &mut Shell, _: &mut Tx) {
    if let Some(info) = slot::get_mut::<Info>(s)
        && info.setup.as_ref().is_some_and(|setup| !setup.busy)
    {
        info.setup = None;
    }
}

fn ready(setup: &Setup) -> bool {
    !setup.busy
        && (setup.step == Step::Enable || !setup.remote.url.text_with_preedit().trim().is_empty())
}

/// Everything is saved before git looks at the vault, so that the first commit
/// has it.
fn confirm(s: &mut Shell, tx: &mut Tx) {
    let Some(setup) = setup(s).filter(|setup| ready(setup)) else {
        return;
    };
    if setup.step == Step::Enable {
        identity::ensure(s, "first commit", "Save and commit", |s, tx| {
            s.after_flush(run, tx);
        });
    } else {
        s.after_flush(run, tx);
    }
}

fn run(s: &mut Shell, _: &mut Tx) {
    let Some(info) = slot::get_mut::<Info>(s) else {
        return;
    };
    let vault = info.vault.clone();
    let Some(setup) = info.setup.as_mut().filter(|setup| ready(setup)) else {
        return;
    };
    setup.busy = true;
    setup.error = None;
    let step = setup.step;
    let url = setup.remote.url.text_with_preedit().trim().to_owned();
    let of = vault.clone();
    s.spawn(
        Lane::Free,
        move |b| set(b, of, step, url),
        move |s, done, tx| {
            match done {
                Ok(sync) => {
                    if let Some(info) = slot::get_mut::<Info>(s) {
                        info.setup = None;
                    }
                    if s.vault().is_some_and(|v| v.id == vault) {
                        // What shows the state of git looks again.
                        s.reload_objects();
                        if sync {
                            s.emit(Event::SyncNow, tx);
                        }
                    }
                }
                Err(e) => {
                    if let Some(setup) = self::setup(s) {
                        setup.busy = false;
                        setup.error = Some(e);
                        // It takes more room now.
                        tx.scroll_into_view(FORM);
                    }
                }
            }
            info::count(s);
        },
    );
}

/// Whether there is something to sync with that was not there before.
fn set(b: &Backend, vault: String, step: Step, url: String) -> Result<bool, String> {
    let (call, news) = if step == Step::Enable {
        let remote = (!url.is_empty()).then_some(url);
        (Call::GitInit { vault, remote }, "remote")
    } else {
        (Call::GitRemote { vault, url }, "changed")
    };
    let answer = b.daemon().call_slow(call, LIMIT).map_err(|e| e.message)?;
    Ok(answer[news].as_bool().unwrap_or(false))
}

pub(crate) fn view(setup: &Setup, k: &Kit) -> El {
    let label = match setup.step {
        Step::Enable => "Remote URL (optional)",
        _ => "Remote URL",
    };
    let hint = match setup.step {
        Step::Enable => {
            "Makes a git repository in the vault folder and commits the vault. With a URL, the vault syncs with it right away."
        }
        _ => {
            "An https URL without a user name or token (Cerbo asks for credentials when the remote needs them), or an SSH URL that signs in with your SSH key. The vault syncs right away."
        }
    };
    let look = Look {
        key: "vaults-setup-url",
        label,
        disabled: setup.busy,
        invalid: setup.error.is_some(),
        of: |s| self::setup(s).map(|setup| &mut setup.remote),
        changed: |s, _| {
            if let Some(setup) = self::setup(s) {
                setup.error = None;
            }
        },
        submit: confirm,
    };
    let error = setup.error.as_ref().map(|e| parts::error(k, e));
    let below = error.into_iter().chain([parts::hint(k, hint)]);
    let yes = if setup.busy {
        "Working…"
    } else {
        setup.step.label()
    };
    let buttons = row()
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(parts::cancel(k, setup.busy, cancel).key("vaults-setup-cancel"))
        .child(
            widgets::primary(yes)
                .disabled(!ready(setup))
                .on_press(confirm)
                .build(k)
                .key("vaults-setup-confirm"),
        );
    col()
        .key(FORM)
        .w_full()
        .gap(10.0)
        // The field itself would let Esc through to the dialog.
        .on_key_preview(on_key)
        .child(parts::field(k, label, setup.remote.field(look, k), below))
        .child(buttons)
}

/// Esc leaves the field first and the dialog second.
pub(crate) fn on_key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let open = setup(s).is_some();
    if ev.key == Key::Escape && open {
        cancel(s, tx);
        return true;
    }
    false
}
