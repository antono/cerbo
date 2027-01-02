//! Switching between reading and writing.

use cerbo_core::object::ObjectType;
use cerbruno_shell::{Action, Chord, Mode, Part, Place, Shell, icons};
use rune::{Cx, El, Icon, Key, KeyEvent, Tx};
use rune_kit::{ButtonSkin, ButtonVariant, IconButton, KitCx};

pub const ACTION: Action = Action {
    id: "page.mode",
    label: |s| label(s).to_owned(),
    icon: &icons::EYE,
    icon_now: Some(icon),
    synonyms: &["edit", "preview", "read", "mode", "toggle"],
    keys: &[Chord::ctrl('e')],
    when: has_modes,
    run: toggle,
    ..Action::EMPTY
};

/// The round button at the bottom right of the page.
pub const BUTTON: Part = Part {
    place: Place::OverMain,
    order: 10,
    when: has_modes,
    view: button,
};

/// Pages and canvases are read or edited, but not a canvas that is damaged.
fn has_modes(s: &Shell) -> bool {
    let entry = s.target().uuid().and_then(|uuid| s.objects().entry(uuid));
    let is_canvas = entry.is_some_and(|e| e.object_type == ObjectType::Canvas);
    s.can_edit() && (is_canvas || s.doc_for(s.target()).is_some())
}

fn label(s: &Shell) -> &'static str {
    match s.mode() {
        Mode::Write => "Switch to preview",
        Mode::Read => "Switch to edit",
    }
}

fn icon(s: &Shell) -> &'static Icon {
    match s.mode() {
        Mode::Write => &icons::EYE,
        Mode::Read => &icons::PENCIL,
    }
}

fn toggle(s: &mut Shell, tx: &mut Tx) {
    let other = match s.mode() {
        Mode::Write => Mode::Read,
        Mode::Read => Mode::Write,
    };
    s.set_mode(other, tx);
}

/// `i` and Ctrl+I start writing.
pub fn on_key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let plain = !ev.mods.cmd && !ev.mods.alt && !ev.mods.shift;
    let asked = match &ev.key {
        Key::Text(text) => text == "i" && plain,
        Key::Command('i') => !ev.mods.alt && !ev.mods.shift,
        _ => false,
    };
    if !asked || s.mode() != Mode::Read || s.doc_for(s.target()).is_none() {
        return false;
    }
    s.set_mode(Mode::Write, tx);
    true
}

const SIZE: f32 = 44.0;

fn button(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let label = match k.touch_controls() {
        true => label(s).to_owned(),
        false => format!("{} (Ctrl+E)", label(s)),
    };
    IconButton::new(icon(s))
        .skin(ButtonSkin::for_variant(&k, ButtonVariant::Submit))
        .label(label.clone())
        .help(label)
        .on_press(toggle)
        .build(&k)
        .key("write-mode")
        .size(SIZE, SIZE)
        .radius(SIZE / 2.0)
        .pin(None, None, Some(16.0), Some(16.0))
}
