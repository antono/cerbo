//! Small parts the dialogs of this crate share.

use std::path::{Path, PathBuf};

use cerbruno_shell::{Colors, Shell, selectable, widgets};
use rune::{El, FileDialogOptions, TextEdit, Tx, col, row, text};
use rune_kit::{Kit, TextInput};

/// The body of a dialog: its parts below each other.
pub(crate) fn body(parts: impl IntoIterator<Item = El>) -> El {
    col().w_full().gap(14.0).children(parts)
}

/// A paragraph.
pub(crate) fn words(k: &Kit, words: impl Into<String>) -> El {
    text(words.into())
        .font(k.ty.ui.lh(20.0))
        .color(k.c.text_base)
        .wrap()
        .w_full()
}

/// What helps with the field above it.
pub(crate) fn hint(k: &Kit, words: impl Into<String>) -> El {
    text(words.into())
        .font(k.ty.small.lh(17.0))
        .color(k.c.text_muted)
        .wrap_anywhere()
        .w_full()
}

/// Why something did not work.
pub(crate) fn error(k: &Kit, why: &str) -> El {
    let why = text(why.to_owned())
        .role("alert")
        .label(why.to_owned())
        .font(k.ty.ui.lh(20.0))
        .color(k.c.danger.fg)
        .wrap_anywhere();
    selectable(why, k).w_full()
}

pub(crate) fn heading(k: &Kit, title: &str) -> El {
    text(title.to_owned())
        .role("heading")
        .label(title.to_owned())
        .font(k.ty.ui_medium)
        .color(k.c.text_base)
}

/// A part of a dialog with a title, and what sums it up at its right end.
pub(crate) fn section(title: &str, value: Option<String>, k: &Kit) -> El {
    let value = value.map(|v| text(v).font(k.ty.ui).color(k.c.text_muted));
    let head = row()
        .w_full()
        .flex_wrap()
        .gap(8.0)
        .child(heading(k, title).grow(1.0))
        .children(value);
    col().key(title.to_owned()).w_full().gap(8.0).child(head)
}

/// A folder on a line of its own.
pub(crate) fn path(k: &Kit, path: &Path) -> El {
    let path = text(path.display().to_string())
        .font(k.ty.text_small)
        .color(k.c.text_muted)
        .wrap_anywhere();
    selectable(path, k).w_full()
}

/// A field with its name above it and the help below.
pub(crate) fn field(k: &Kit, label: &str, control: El, below: impl IntoIterator<Item = El>) -> El {
    col()
        .key(label.to_owned())
        .w_full()
        .gap(6.0)
        .child(
            text(label.to_owned())
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .a11y_hidden(),
        )
        .child(control)
        .children(below)
}

/// A text field as wide as the dialog.
pub(crate) fn input(edit: &TextEdit, label: &str) -> TextInput {
    TextInput::new(edit)
        .autocorrect(false)
        .label(label.to_owned())
        .width(None)
}

/// A text field with a button beside it.
pub(crate) fn with_button(field: El, button: El) -> El {
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(field.grow(1.0).min_w(0.0))
        .child(button)
}

/// A button that looks like a link.
pub(crate) fn link(k: &Kit, label: &str) -> El {
    let colors = k.ext::<Colors>();
    text(label.to_owned())
        .role("button")
        .label(label.to_owned())
        .font(k.ty.ui_medium)
        .color(colors.link)
        .hit_slop(widgets::slop(k, 20.0))
        .focusable(true)
}

pub(crate) fn cancel(k: &Kit, busy: bool, close: fn(&mut Shell, &mut Tx)) -> El {
    widgets::secondary("Cancel")
        .disabled(busy)
        .on_press(close)
        .build(k)
}

/// Ask for a folder, starting in the home folder. Nothing happens when the
/// person cancels.
pub(crate) fn choose_folder(
    title: &str,
    then: impl FnOnce(&mut Shell, PathBuf, &mut Tx) + 'static,
    tx: &mut Tx,
) {
    let options = FileDialogOptions {
        title: title.to_owned(),
        directory: std::env::home_dir(),
        ..FileDialogOptions::default()
    };
    tx.open_folder(options, move |s: &mut Shell, chosen, tx| match chosen {
        Ok(Some(folder)) => then(s, folder, tx),
        Ok(None) => {}
        Err(e) => s.fail("Could not open the folder dialog", e),
    });
}

/// "3 files", "1 file"
pub(crate) fn plural(count: usize, word: &str) -> String {
    let s = if count == 1 { "" } else { "s" };
    format!("{count} {word}{s}")
}
