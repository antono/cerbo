//! What the dialogs and lists of this crate have in common.

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Field, Kit, TextInput};

use cerbruno_shell::{Colors, Shell, selectable, widgets};

/// How wide a button for a finger is in the toolbar of a narrow window, as the
/// shell has them.
pub const TIGHT: f32 = 40.0;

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

/// What a text keeps in a [`fold`]ed line before the buttons go below it.
const LEAST: f32 = 200.0;

/// A line with a text and buttons. Those for a finger are too wide to stand
/// side by side on a phone, so there they go on in the next line.
pub fn fold(k: &Kit, line: El) -> El {
    if k.touch_controls() {
        line.flex_wrap()
    } else {
        line
    }
}

/// The text of a [`fold`]ed line.
pub fn beside(k: &Kit, text: El) -> El {
    let least = if k.touch_controls() { LEAST } else { 0.0 };
    text.grow(1.0).min_w(least)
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
        // The line around it keeps its height.
        .hit_slop_xy(0.0, widgets::slop(k, k.ty.ui.line_height))
        .min_w(widgets::target(k, 0.0))
        .child(text(words).font(k.ty.ui).color(ink).truncate())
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
