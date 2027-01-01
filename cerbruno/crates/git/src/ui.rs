//! What the dialogs and lists of this crate have in common.

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Field, Kit, TextInput};

use cerbruno_shell::{Colors, Shell, selectable};

/// Quiet text of several lines.
pub fn hint(k: &Kit, words: impl Into<String>) -> El {
    text(words.into())
        .font(k.ty.ui_compact)
        .color(k.c.text_muted)
        .wrap()
        .w_full()
}

pub fn plain(k: &Kit, words: impl Into<String>) -> El {
    text(words.into())
        .font(k.ty.ui)
        .color(k.c.text_base)
        .wrap()
        .w_full()
}

/// What went wrong, in a box that is read aloud.
pub fn error(k: &Kit, words: impl Into<String>) -> El {
    let words = text(words.into())
        .font(k.ty.ui_compact)
        .color(k.c.danger.fg)
        .wrap_anywhere()
        .w_full();
    col()
        .w_full()
        .padding(8.0)
        .radius(k.radius.sm)
        .fill(k.c.danger.bg)
        .role("alert")
        .child(selectable(words, k))
}

/// The name of a part of a dialog that is not a field.
pub fn label(k: &Kit, words: impl Into<String>) -> El {
    text(words.into()).font(k.ty.ui_medium).color(k.c.text_base)
}

/// A heading in a list.
pub fn section(k: &Kit, words: impl Into<String>) -> El {
    text(words.into())
        .font(k.ty.small_medium)
        .color(k.c.text_muted)
        .role("heading")
}

/// Values such as addresses and ids.
pub fn mono(k: &Kit, words: impl Into<String>) -> El {
    let words = text(words.into())
        .font(k.ty.mono)
        .color(k.c.text_base)
        .wrap_anywhere()
        .w_full();
    selectable(words, k)
}

/// A button in a row of a list.
pub fn small(words: impl Into<String>) -> Button {
    Button::new(words).variant(ButtonVariant::Outline)
}

/// Words that work like a button.
pub fn link(
    k: &Kit,
    words: impl Into<String>,
    press: impl Fn(&mut Shell, &mut Tx) + 'static,
) -> El {
    let words = words.into();
    let ink = k.ext::<Colors>().link;
    row()
        .role("button")
        .label(words.clone())
        .focusable(true)
        .on_press(press)
        .radius(k.radius.sm)
        .child(text(words).font(k.ty.ui).color(ink))
}

/// One line to type in, below its name.
pub fn field(k: &Kit, name: &str, key: &str, input: TextInput) -> El {
    Field::new()
        .label(name)
        .control(input.width(None).build(k).key(key.to_owned()))
        .build(k)
        .key(format!("{key}-field"))
}

/// Dots between parts: `main · no remote`.
pub fn dots<S: AsRef<str>>(parts: impl IntoIterator<Item = S>) -> String {
    let parts: Vec<S> = parts.into_iter().collect();
    let words: Vec<&str> = parts
        .iter()
        .map(AsRef::as_ref)
        .filter(|p| !p.is_empty())
        .collect();
    words.join(" · ")
}
