//! What the window shows without a vault, or without a page.

use cerbo_core::state;
use cerbruno_shell::{Lane, Shell, Target, message, widgets};
use rune::{Cx, El, TextStyle, Tx, col, row, text};
use rune_kit::{Callout, KitCx};

use crate::list::{self, Vaults};
use crate::{clone, new_vault, selector};

/// Whether the window stays without a vault.
#[derive(Default)]
pub(crate) struct Empty {
    now: bool,
    /// Why the vault that should be open is not.
    why: Option<String>,
}

/// A vault was opened, or none.
pub(crate) fn opened(s: &mut Shell, target: &Target) {
    if s.vault().is_some() {
        return s.insert(Empty::default());
    }
    let why = match target {
        Target::Failed(why) => Some(why.clone()),
        _ => None,
    };
    s.insert(Empty { now: true, why });
    if s.gate().is_none() {
        look_for_a_first_one(s);
    }
}

/// Cerbo may have no vault that was open last. That is no failure, and the
/// first vault of the list opens then.
fn look_for_a_first_one(s: &mut Shell) {
    s.spawn(
        Lane::Files,
        |b| {
            let why = b.last_vault().err()?;
            let never = state::load_state(b.dirs()).ok()?.active_vault_id.is_none();
            let first = b.vaults().ok()?.into_iter().next();
            Some((why, first.filter(|_| never)))
        },
        |s, found, tx| {
            let Some((why, first)) = found else { return };
            if s.vault().is_some() || s.get::<Empty>().why.as_ref() != Some(&why) {
                return;
            }
            s.get_mut::<Empty>().why = None;
            if let Some(first) = first {
                s.open_vault(first.id, None, tx);
            }
        },
    );
}

pub(crate) fn fits(s: &Shell, target: &Target) -> Option<u8> {
    let shown = match target {
        Target::Nothing => s.vault().is_some() || s.get::<Empty>().now,
        Target::Failed(_) => s.vault().is_none() && s.get::<Empty>().now,
        _ => false,
    };
    shown.then_some(1)
}

pub(crate) fn view(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    if s.vault().is_some() {
        let words = "Select a page from the sidebar, or create a new one.";
        return message(&k, words, "");
    }
    let why = s.get::<Empty>().why.as_ref();
    let vaults = s.get::<Vaults>();
    let known = !vaults.list.is_empty();
    let gone = vaults.active.as_ref().filter(|id| vaults.is_missing(id));
    let (words, add) = if known {
        ("Welcome to Cerbo. Choose a vault to open.", "Add vault")
    } else {
        (
            "Welcome to Cerbo. Add a vault to begin.",
            "Add vault to begin",
        )
    };
    let button = |label: &str, key: &str, run: fn(&mut Shell, &mut Tx)| {
        widgets::secondary(label)
            .on_press(run)
            .build(&k)
            .key(key.to_owned())
    };
    let mut buttons = row().flex_wrap().center().gap(8.0);
    if known {
        buttons = buttons.child(
            widgets::primary("Switch vault")
                .on_press(selector::toggle)
                .build(&k)
                .key("vaults-welcome-switch"),
        );
    }
    if let Some(gone) = gone.cloned() {
        let remove = move |s: &mut Shell| list::ask_remove(s, vec![gone.clone()]);
        buttons = buttons.child(
            widgets::secondary("Remove the missing vault")
                .on_press(remove)
                .build(&k)
                .key("vaults-welcome-remove"),
        );
    }
    let add = if known {
        widgets::secondary(add)
    } else {
        widgets::primary(add)
    };
    let buttons = buttons
        .children((!s.is_mobile()).then(|| {
            add.disabled(vaults.adding)
                .on_press(list::add)
                .build(&k)
                .key("vaults-welcome-add")
        }))
        .child(button("New vault", "vaults-welcome-new", new_vault::show))
        .child(button(
            "Add vault from git",
            "vaults-welcome-clone",
            clone::show,
        ));
    col()
        .key("vaults-welcome")
        .w_full()
        .h_full()
        .center()
        .gap(18.0)
        .padding(32.0)
        .children(why.map(|why| {
            Callout::danger()
                .title("Could not open the vault")
                .description(why.clone())
                .wrap_anywhere()
                .build(&k)
                .max_w(560.0)
        }))
        .child(
            text(words)
                .font(TextStyle::new(15.0, 500.0).lh(22.0))
                .color(k.c.text_base)
                .wrap(),
        )
        .child(buttons)
}

/// The sidebar without a vault.
pub(crate) fn sidebar(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let known = !s.get::<Vaults>().list.is_empty();
    let (words, button) = if known {
        let switch = widgets::secondary("Switch vault").on_press(selector::toggle);
        let switch = switch.build(&k).key("vaults-sidebar-switch");
        ("No vault is open.", switch)
    } else if s.is_mobile() {
        let new = widgets::secondary("New vault").on_press(new_vault::show);
        let new = new.build(&k).key("vaults-sidebar-new");
        ("Make a vault to get started.", new)
    } else {
        let add = widgets::secondary("Add Vault").on_press(list::add);
        let add = add.build(&k).key("vaults-sidebar-add");
        ("Add a vault to get started.", add)
    };
    col()
        .w_full()
        .padding(12.0)
        .gap(10.0)
        .items_center()
        .child(text(words).font(k.ty.ui).color(k.c.text_muted).wrap())
        .child(button)
}

/// What keeps the person waiting for a vault.
pub(crate) fn working(s: &Shell) -> Option<&'static str> {
    // The first vault of the window has a page of its own that says so.
    let over_something = s.vault().is_some() || s.get::<Empty>().now;
    if s.get::<Vaults>().adding {
        Some("Adding vault...")
    } else {
        (s.is_opening_vault() && over_something).then_some("Opening vault…")
    }
}

pub(crate) fn progress(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let words = working(s).unwrap_or_default();
    row()
        .key("vaults-working")
        .role("status")
        .label(words)
        .pin(Some(12.0), None, None, Some(12.0))
        .px(12.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .radius(k.radius.sm)
        .fill(k.c.bg_base)
        .border(1.0, k.c.border_base)
        .child(rune_kit::Spinner::new().size(14.0).build(&k))
        .child(text(words).font(k.ty.ui).color(k.c.text_base))
}
