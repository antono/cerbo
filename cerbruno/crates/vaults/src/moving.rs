//! Moving the folder of a vault: renaming the vault, and finishing a move that
//! was cut short.

use cerbo_core::CerboContext;
use cerbo_core::daemon_paths::DaemonPaths;
use cerbo_core::vault_move::{self, Progress};
use cerbruno_shell::{Backend, Lane, Shell, icons, widgets};
use rune::{Cx, El, Tx, col, icon, row};
use rune_kit::KitCx;

use crate::list::{self, Vaults};
use crate::parts;

/// A move that was cut short. Until it is finished its vault may not open.
#[derive(Default)]
pub(crate) struct Pending {
    of: Option<Progress>,
    busy: bool,
    error: Option<String>,
}

/// Look for a move that was cut short, to offer finishing it.
pub(crate) fn look(s: &mut Shell) {
    s.spawn(
        Lane::Files,
        |b| vault_move::pending(b.dirs()),
        |s, found, _| match found {
            Ok(of) => s.get_mut::<Pending>().of = of,
            Err(e) => s.fail("Could not look for an unfinished move", e),
        },
    );
}

pub(crate) fn is_pending(s: &Shell) -> bool {
    s.get::<Pending>().of.is_some()
}

/// The daemon lets go of the vault for as long as the answer lives.
pub(crate) fn close_in_daemon(
    dirs: &CerboContext,
    id: &str,
) -> Result<Option<cerbo_core::rpc::client::Client>, String> {
    vault_move::close_in_daemon(&DaemonPaths::for_user(&dirs.cache_dir), id)
}

/// Run `work` on the folder of the vault `id`, which is not open meanwhile. If
/// it was, it is opened again whatever came of it, where the person left it.
/// Call it from [`Shell::after_flush`]: no edit may still be on its way.
fn while_closed<T: Send + 'static>(
    s: &mut Shell,
    id: String,
    work: impl FnOnce(&Backend, &str) -> Result<T, String> + Send + 'static,
    done: impl FnOnce(&mut Shell, Result<T, String>, &mut Tx) + Send + 'static,
    tx: &mut Tx,
) {
    let open = s.vault().is_some_and(|v| v.id == id);
    let place = s.target().uuid().map(|_| s.target().clone());
    if open {
        s.close_vault(tx);
    }
    let for_work = id.clone();
    s.spawn(
        // After every other job that still has the vault.
        Lane::Files,
        move |b| work(b, &for_work),
        move |s, result, tx| {
            let failed = result.is_err();
            done(s, result, tx);
            if failed {
                look(s);
            }
            list::reload(s);
            if open {
                s.open_vault(id, place, tx);
            }
        },
    );
}

/// Give the vault another name, and its folder with it. Call it from
/// [`Shell::after_flush`].
pub(crate) fn rename(
    s: &mut Shell,
    id: String,
    name: String,
    done: impl FnOnce(&mut Shell, Result<(), String>, &mut Tx) + Send + 'static,
    tx: &mut Tx,
) {
    let work = move |b: &Backend, id: &str| {
        let close = |id: &str, _: &std::path::Path| close_in_daemon(b.dirs(), id);
        vault_move::rename_vault(b.dirs(), id, &name, close).map(|_| ())
    };
    while_closed(s, id, work, done, tx);
}

fn finish(s: &mut Shell, tx: &mut Tx) {
    s.after_flush(finish_now, tx);
}

fn finish_now(s: &mut Shell, tx: &mut Tx) {
    let pending = s.get_mut::<Pending>();
    let Some(id) = pending.of.as_ref().map(|p| p.id.clone()) else {
        return;
    };
    if std::mem::replace(&mut pending.busy, true) {
        return;
    }
    pending.error = None;
    let work = |b: &Backend, id: &str| {
        let close = |id: &str, _: &std::path::Path| close_in_daemon(b.dirs(), id);
        vault_move::move_vault(b.dirs(), id, None, close)
    };
    let done = |s: &mut Shell, moved: Result<vault_move::MoveReport, String>, tx: &mut Tx| {
        let pending = s.get_mut::<Pending>();
        pending.busy = false;
        match moved {
            Ok(report) => {
                pending.of = None;
                // It could not open before.
                if report.active && s.vault().is_none() {
                    s.open_vault(report.id, None, tx);
                }
            }
            Err(e) => pending.error = Some(e),
        }
    };
    while_closed(s, id, work, done, tx);
}

/// The bar above the main area.
pub(crate) fn bar(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let pending = s.get::<Pending>();
    let Some(cut) = &pending.of else {
        return col();
    };
    let vault = s.get::<Vaults>().find(&cut.id);
    let name = vault.map_or(cut.id.as_str(), |v| &v.name);
    let title = format!("The move of “{name}” was cut short");
    let button = if pending.busy {
        "Moving…"
    } else {
        "Finish move"
    };
    row()
        .key("vaults-move")
        .role("status")
        .label(title.clone())
        .w_full()
        .flex_wrap()
        .px(16.0)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .fill(k.c.bg_base)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base)
        .child(
            icon(&icons::HARD_DRIVE, 16.0)
                .color(k.c.icon_muted)
                .a11y_hidden(),
        )
        .child(
            col()
                .grow(1.0)
                // With less than that the button goes below.
                .min_w(200.0)
                .gap(2.0)
                .child(parts::heading(&k, &title))
                .child(parts::hint(
                    &k,
                    format!(
                        "It goes from {} to {}. Finish it here or with cerbo vault move {}.",
                        cut.from.display(),
                        cut.to.display(),
                        cut.id
                    ),
                ))
                .children(pending.error.as_ref().map(|e| parts::error(&k, e))),
        )
        .child(
            widgets::primary(button)
                .disabled(pending.busy)
                .on_press(finish)
                .build(&k)
                .key("vaults-move-finish"),
        )
}
