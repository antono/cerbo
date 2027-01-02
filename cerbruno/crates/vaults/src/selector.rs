//! The list of vaults to switch between.

use std::path::Path;

use cerbo_core::vault::Vault;
use cerbruno_shell::{Colors, Shell, icons, widgets};
use rune::{Cx, El, Key, KeyEvent, ScrollSpec, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, IconButton, IconButtonVariant, Kit, KitCx};

use crate::list::{self, Vaults};
use crate::{new_vault, slot};

/// The position of the selected vault.
pub(crate) struct Selector(usize);

const WIDTH: f32 = 600.0;

pub(crate) fn toggle(s: &mut Shell, tx: &mut Tx) {
    if slot::get::<Selector>(s).is_some() {
        return slot::hide::<Selector>(s);
    }
    let open = s.vault().map(|v| v.id.as_str());
    let vaults = &s.get::<Vaults>().list;
    let at = vaults.iter().position(|v| Some(v.id.as_str()) == open);
    slot::show(s, Selector(at.unwrap_or_default()), tx);
    // Folders come and go.
    list::reload(s);
}

fn close(s: &mut Shell, _: &mut Tx) {
    slot::hide::<Selector>(s);
}

fn row_key(id: &str) -> String {
    format!("vaults-row-{id}")
}

fn pick(s: &mut Shell, id: &str, tx: &mut Tx) {
    if s.get::<Vaults>().is_missing(id) {
        return list::ask_remove(s, vec![id.to_owned()]);
    }
    slot::hide::<Selector>(s);
    if s.vault().is_none_or(|v| v.id != id) {
        s.open_vault(id.to_owned(), None, tx);
    }
}

fn on_key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(Selector(at)) = slot::get(s) else {
        return false;
    };
    let vaults = &s.get::<Vaults>().list;
    let count = vaults.len();
    let at = (*at).min(count.saturating_sub(1));
    let selected = vaults.get(at).map(|v| v.id.clone());
    let letter = |c| matches!(&ev.key, Key::Text(t) if t == c) && !ev.mods.alt;
    let to = match (&ev.key, selected) {
        (Key::Escape, _) => {
            close(s, tx);
            return true;
        }
        (Key::Enter, None) => {
            if s.is_mobile() {
                new_vault::show(s, tx);
            } else {
                list::add(s, tx);
            }
            return true;
        }
        (_, None) => return false,
        (Key::Enter, Some(id)) => {
            pick(s, &id, tx);
            return true;
        }
        (Key::Delete, Some(id)) => {
            list::ask_remove(s, vec![id]);
            return true;
        }
        (Key::Home, _) => 0,
        (Key::End, _) => count - 1,
        (Key::Down, _) => (at + 1) % count,
        (Key::Up, _) => (at + count - 1) % count,
        _ if letter("j") => (at + 1) % count,
        _ if letter("k") => (at + count - 1) % count,
        _ => return false,
    };
    let id = s.get::<Vaults>().list[to].id.clone();
    if let Some(selector) = slot::get_mut::<Selector>(s) {
        selector.0 = to;
    }
    tx.scroll_into_view(row_key(&id));
    true
}

pub(crate) fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    let Some(Selector(at)) = slot::get(s) else {
        return;
    };
    let k = cx.kit();
    let (w, h) = widgets::room(cx);
    let width = WIDTH.min(w - 32.0);
    let panel = col()
        .key("vaults-selector")
        .role("dialog")
        .label("Switch Vault")
        .absolute(((w - width) / 2.0).round(), (h * 0.2).round())
        .w(width)
        // The list gives way before the buttons leave the window.
        .max_h(h * 0.8 - 16.0)
        .fill(k.c.bg_base)
        .border(1.0, k.c.border_base)
        .radius(10.0)
        .shadow(12.0, 40.0, k.c.black.alpha(0.35))
        .modal(true, |s: &mut Shell| slot::hide::<Selector>(s))
        .on_key(on_key)
        .child(head(&k))
        .child(rows(s, *at, h * 0.5, &k))
        .child(foot(s, &k));
    layer.push(
        el().key("vaults-selector-layer")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(k.c.scrim)
            .child(panel),
    );
}

fn head(k: &Kit) -> El {
    row()
        .w_full()
        .px(16.0)
        .py(10.0)
        .center_y()
        .child(
            text("Switch Vault")
                .role("heading")
                .label("Switch Vault")
                .font(TextStyle::new(14.0, 600.0).lh(20.0))
                .color(k.c.text_base)
                .grow(1.0),
        )
        .child(
            Button::new(if k.touch_controls() { "Close" } else { "Esc" })
                .variant(ButtonVariant::Ghost)
                .help("Close (Esc)")
                .on_press(close)
                .build(k)
                .label("Close")
                .key("vaults-selector-close"),
        )
}

fn rows(s: &Shell, at: usize, height: f32, k: &Kit) -> El {
    let vaults = s.get::<Vaults>();
    let at = at.min(vaults.list.len().saturating_sub(1));
    let list = col()
        .key("vaults-list")
        .role("listbox")
        .label("Vaults")
        .w_full()
        .max_h(height)
        .shrink()
        .min_h(0.0)
        .px(8.0)
        .py(8.0)
        .gap(2.0)
        .border_sides([1.0, 0.0, 1.0, 0.0], k.c.border_base)
        .scroll(ScrollSpec::default())
        .focusable(true)
        .autofocus()
        .no_focus_ring();
    if vaults.list.is_empty() {
        return list.child(
            text("No vaults yet.")
                .font(k.ty.ui)
                .color(k.c.text_muted)
                .padding(16.0),
        );
    }
    let open = s.vault().map(|v| v.id.as_str());
    list.active_descendant(row_key(&vaults.list[at].id))
        .children(vaults.list.iter().enumerate().map(|(i, vault)| {
            let look = Look {
                selected: i == at,
                open: open == Some(&vault.id),
                missing: vaults.is_missing(&vault.id),
            };
            line(vault, look, k)
        }))
}

struct Look {
    selected: bool,
    open: bool,
    missing: bool,
}

fn line(vault: &Vault, look: Look, k: &Kit) -> El {
    let accent = k.ext::<Colors>().accent;
    let (head, tail) = split(&vault.path);
    let small = |words: String| text(words).font(k.ty.small).color(k.c.text_muted);
    let help = if look.missing {
        format!("Folder missing: {}", vault.path.display())
    } else {
        vault.path.display().to_string()
    };
    let mark = if look.missing {
        Some(
            text("folder missing")
                .font(k.ty.small)
                .color(k.c.danger.fg)
                .nowrap(),
        )
    } else {
        look.open
            .then(|| text("✓").font(k.ty.ui).color(k.c.text_base).nowrap())
    };
    let remove = format!("Remove {} from the list", vault.name);
    let id = vault.id.clone();
    let to_remove = vault.id.clone();
    let line = row()
        .key(row_key(&vault.id))
        .role("option")
        .label(vault.name.clone())
        .help(help)
        .checked(look.selected)
        .w_full()
        .h(44.0)
        .px(8.0)
        .gap(10.0)
        .center_y()
        .radius(k.radius.sm)
        .hover_fill(accent)
        .on_press(move |s: &mut Shell, tx: &mut Tx| pick(s, &id, tx))
        .child(
            icon(&icons::CERBO, 18.0)
                .key(format!("vaults-icon-{}", vault.id))
                .a11y_hidden(),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(vault.name.clone())
                        .font(k.ty.ui_medium)
                        .color(k.c.text_base)
                        .truncate(),
                )
                .child(
                    row()
                        .w_full()
                        .min_w(0.0)
                        .child(small(head).truncate())
                        .child(small(tail).nowrap()),
                ),
        )
        .children(mark)
        .child(
            IconButton::new(&icons::X)
                .variant(IconButtonVariant::Ghost)
                .label(remove.clone())
                .help(format!("{remove} (files stay)"))
                .on_press(move |s: &mut Shell| list::ask_remove(s, vec![to_remove.clone()]))
                .build(k)
                .key(format!("vaults-remove-{}", vault.id)),
        );
    if look.selected {
        line.fill(accent)
    } else {
        line
    }
}

/// The folder of a vault is seen however long the path to it is.
fn split(path: &Path) -> (String, String) {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => {
            let parent = parent.display().to_string();
            let slash = if parent.ends_with('/') { "" } else { "/" };
            (parent, format!("{slash}{}", name.display()))
        }
        _ => (String::new(), path.display().to_string()),
    }
}

fn foot(s: &Shell, k: &Kit) -> El {
    let vaults = s.get::<Vaults>();
    let missing = vaults.missing.len();
    let adding = vaults.adding;
    row()
        .w_full()
        .flex_wrap()
        .padding(12.0)
        .gap(8.0)
        .center_y()
        .child(
            widgets::secondary("New vault")
                .on_press(new_vault::show)
                .build(k)
                .key("vaults-selector-new"),
        )
        .children((!s.is_mobile()).then(|| {
            widgets::secondary(if adding { "Adding…" } else { "Add vault" })
                .disabled(adding)
                .on_press(list::add)
                .build(k)
                .key("vaults-selector-add")
        }))
        .children((missing > 0).then(|| {
            widgets::secondary(format!("Remove missing ({missing})"))
                .help("Remove every vault whose folder no longer exists")
                .on_press(|s: &mut Shell| {
                    let missing = s.get::<Vaults>().missing.clone();
                    list::ask_remove(s, missing);
                })
                .build(k)
                .key("vaults-selector-remove-missing")
        }))
        .child(el().grow(1.0))
        .children(s.vault().filter(|_| !s.is_mobile()).map(|_| {
            widgets::secondary("Show folder")
                .help("Open the vault's folder in the file manager")
                .on_press(|s: &mut Shell, tx: &mut Tx| {
                    slot::hide::<Selector>(s);
                    list::show_folder(s, tx);
                })
                .build(k)
                .key("vaults-selector-folder")
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_split_before_its_folder() {
        let split = |p: &str| split(Path::new(p));
        let both = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(split("/a/b/notes.cerbo"), both("/a/b", "/notes.cerbo"));
        assert_eq!(split("/a/b/notes.cerbo/"), both("/a/b", "/notes.cerbo"));
        assert_eq!(split("/notes.cerbo"), both("/", "notes.cerbo"));
        assert_eq!(split("/"), both("", "/"));
    }
}
