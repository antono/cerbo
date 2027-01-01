//! Small parts that look the same in every feature.

use rune::{El, Icon, TextStyle, col, el, icon, row, text};
use rune_kit::{Button, ButtonSkin, ButtonVariant, Dialog, Kit, TreeStyle};

use crate::{Colors, Objects};

/// `text`, which the person can select. Without its colour the selection cannot
/// be seen.
pub fn selectable(text: El, k: &Kit) -> El {
    text.selectable(true).selection_color(k.selection())
}

/// The frame of a dialog, open and as high as its content. Add the fields with
/// `child`, the buttons with `footer(widgets::footer(..))` and what closes it
/// with `on_close`.
pub fn dialog(key: impl Into<String>, title: impl Into<String>) -> Dialog {
    Dialog::new(key, title)
        .open(true)
        .fit()
        .width(560.0)
        .body_padded(true)
}

/// The row at the bottom of a dialog: what the keys do, then the buttons.
pub fn footer(k: &Kit, hint: &str, buttons: impl IntoIterator<Item = El>) -> El {
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text(hint.to_owned())
                .font(k.ty.small)
                .color(k.c.text_muted)
                .truncate()
                .grow(1.0),
        )
        .children(buttons)
}

/// The one button of a dialog that does what the dialog is for.
pub fn primary(label: impl Into<String>) -> Button {
    Button::new(label).variant(ButtonVariant::Submit)
}

/// Every other button of a dialog.
pub fn secondary(label: impl Into<String>) -> Button {
    Button::new(label).variant(ButtonVariant::Outline)
}

/// A button that deletes or cannot be undone.
pub fn danger(k: &Kit, label: impl Into<String>) -> Button {
    let colors = k.ext::<Colors>();
    let dark = colors.on_destructive.alpha(0.0).mix(k.c.black, 0.12);
    Button::new(label).skin(
        ButtonSkin::for_variant(k, ButtonVariant::Submit)
            .fill(colors.destructive)
            .ink(colors.on_destructive)
            .icon(colors.on_destructive)
            .hover(dark)
            .pressed(dark),
    )
}

/// A line of a list: an icon, a name, and what stands at its right end. The
/// caller gives it a key, a role and what a press does.
pub struct Row {
    icon: &'static Icon,
    label: String,
    detail: String,
    keys: Option<String>,
    selected: bool,
    danger: bool,
}

impl Row {
    pub fn new(icon: &'static Icon, label: impl Into<String>) -> Row {
        Row {
            icon,
            label: label.into(),
            detail: String::new(),
            keys: None,
            selected: false,
            danger: false,
        }
    }

    /// An object of the vault with its icon and title.
    pub fn object(objects: &Objects, uuid: &str) -> Row {
        Row::new(objects.icon(uuid), objects.label(uuid))
    }

    /// Quiet text after the name, such as a folder.
    pub fn detail(mut self, detail: impl Into<String>) -> Row {
        self.detail = detail.into();
        self
    }

    /// A shortcut, as [`crate::Chord::label`] writes it.
    pub fn keys(mut self, keys: Option<String>) -> Row {
        self.keys = keys;
        self
    }

    pub fn selected(mut self, selected: bool) -> Row {
        self.selected = selected;
        self
    }

    pub fn danger(mut self, danger: bool) -> Row {
        self.danger = danger;
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let (ink, icon_ink) = if self.danger {
            (k.c.danger.fg, k.c.danger.fg)
        } else {
            (k.c.text_base, k.c.icon_muted)
        };
        let accent = k.ext::<Colors>().accent;
        let mut line = row()
            .w_full()
            .h(32.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(k.radius.sm)
            .hover_fill(accent)
            .child(icon(self.icon, 16.0).color(icon_ink).a11y_hidden())
            .child(text(self.label).font(k.ty.ui).color(ink).truncate());
        if self.selected {
            line = line.fill(accent);
        }
        if !self.detail.is_empty() {
            line = line.child(
                text(self.detail)
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .truncate(),
            );
        }
        line.child(el().grow(1.0)).children(
            self.keys
                .map(|keys| text(keys).font(k.ty.small).color(k.c.text_muted).nowrap()),
        )
    }
}

/// Rows of a tree with the highlight all lists have.
pub fn tree_style(k: &Kit) -> TreeStyle {
    let mut style = TreeStyle::from_kit(k);
    style.row_height = 28.0;
    style.selected = k.ext::<Colors>().accent;
    style
}

/// A title and a line of text in the middle of an empty view.
pub fn message(k: &Kit, title: &str, detail: &str) -> El {
    let mut body = col()
        .key("message")
        .w_full()
        .h_full()
        .center()
        .gap(6.0)
        .padding(32.0)
        .child(
            text(title.to_owned())
                .font(TextStyle::new(15.0, 500.0).lh(22.0))
                .color(k.c.text_base),
        );
    if !detail.is_empty() {
        body = body.child(
            text(detail.to_owned())
                .font(k.ty.ui)
                .color(k.c.text_muted)
                .wrap_anywhere()
                .max_w(480.0),
        );
    }
    body
}
