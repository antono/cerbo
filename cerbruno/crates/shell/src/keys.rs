//! Keyboard shortcuts of actions.

use rune::{ChordKey, ChordMod, Key, KeyEvent, KeyPlatform, Mods, PhysicalKeyCode, Tx};

use crate::{Action, Shell};

/// The page tree, in the feature `tree`.
const TREE: &str = "tree";
/// The button of the list of sidebar views.
const VIEWS: &str = "tree-views-trigger";
/// The ground of a canvas, in the feature `data`.
const BOARD: &str = "data-canvas";

/// A key with its modifiers. `Ctrl` means Command on a Mac.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chord {
    /// By the letter it types, or by its place on a keyboard without Latin letters.
    Key(rune::Chord),
    /// By its place alone: keys that type something else in another layout.
    Place {
        code: PhysicalKeyCode,
        alt: bool,
        shift: bool,
    },
}

impl Chord {
    pub const fn key(key: ChordKey) -> Chord {
        Chord::Key(rune::Chord::new(key))
    }

    pub const fn ctrl(letter: char) -> Chord {
        Chord::Key(rune::Chord::new(ChordKey::Char(letter)).with(ChordMod::Primary))
    }

    pub const fn ctrl_shift(letter: char) -> Chord {
        Chord::Key(
            rune::Chord::new(ChordKey::Char(letter))
                .with(ChordMod::Primary)
                .with(ChordMod::Shift),
        )
    }

    /// Ctrl and the key at this place.
    pub const fn ctrl_place(code: PhysicalKeyCode) -> Chord {
        Chord::Place {
            code,
            alt: false,
            shift: false,
        }
    }

    pub const fn ctrl_shift_place(code: PhysicalKeyCode) -> Chord {
        Chord::Place {
            code,
            alt: false,
            shift: true,
        }
    }

    pub const fn ctrl_alt_place(code: PhysicalKeyCode) -> Chord {
        Chord::Place {
            code,
            alt: true,
            shift: false,
        }
    }

    pub const fn alt(key: ChordKey) -> Chord {
        Chord::Key(rune::Chord::new(key).with(ChordMod::Alt))
    }

    /// For tooltips, menus and the help: `Ctrl+Shift+P`.
    pub fn label(&self) -> String {
        match self {
            Chord::Key(chord) => match chord.key() {
                ChordKey::Left => chord.label().replace("Left", "←"),
                ChordKey::Right => chord.label().replace("Right", "→"),
                _ => chord.label(),
            },
            Chord::Place { code, alt, shift } => {
                let alt = if *alt { "Alt+" } else { "" };
                let shift = if *shift { "Shift+" } else { "" };
                format!("Ctrl+{alt}{shift}{}", place_label(*code))
            }
        }
    }

    pub fn matches(&self, ev: &KeyEvent, tx: &Tx) -> bool {
        match self {
            Chord::Key(chord) => chord.matches_tx(ev, tx),
            Chord::Place { code, alt, shift } => {
                let mods = ev.mods;
                tx.physical_key() == Some(*code)
                    && mods.cmd
                    && mods.alt == *alt
                    && mods.shift == *shift
            }
        }
    }

    /// Whether one press could mean both.
    pub fn same_keys(&self, other: &Chord) -> bool {
        match (self, other) {
            (Chord::Key(a), Chord::Key(b)) => a.same_keys(b, KeyPlatform::current()),
            _ => self == other,
        }
    }
}

/// What the key at this place types on an English keyboard.
fn place_label(code: PhysicalKeyCode) -> String {
    match code {
        PhysicalKeyCode::Backslash => "\\".to_owned(),
        PhysicalKeyCode::Equal => "=".to_owned(),
        PhysicalKeyCode::Minus => "-".to_owned(),
        _ => {
            let name = format!("{code:?}");
            let short = name
                .strip_prefix("Digit")
                .or_else(|| name.strip_prefix("Key"));
            short.unwrap_or(&name).to_owned()
        }
    }
}

/// The label of an action with its first key: `Page tree (Ctrl+\)`.
pub(crate) fn with_keys(label: &str, action: &Action) -> String {
    match action.keys.first() {
        Some(chord) => format!("{label} ({})", chord.label()),
        None => label.to_owned(),
    }
}

/// Run the action `ev` belongs to. True when the key is used up: also when its
/// action is not available now, so that it means nothing else then.
pub(crate) fn run_action(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.is_asking() {
        return s.answer_key(ev, tx);
    }
    if s.talk.blocking > 0 {
        return false;
    }
    if s.window.menu.is_some()
        && let Some(key) = menu_arrow(ev, tx)
    {
        tx.send_key(KeyEvent {
            key,
            mods: Mods::NONE,
        });
        return true;
    }
    match action_of(s, ev, tx) {
        // On a plain key what has the focus may mean something else, see `offer`.
        Some(action) if !(action.outside_text && is_plain(ev)) => start(s, action, tx),
        _ => s.keep_key(ev, tx),
    }
}

/// The action that belongs to `ev` where the focus is now.
fn action_of(s: &Shell, ev: &KeyEvent, tx: &Tx) -> Option<&'static Action> {
    let below_dialog = s.dialog_open();
    s.actions().find(|a| {
        (a.over_dialogs || !below_dialog)
            && !(a.outside_text && tx.text_focused())
            && a.keys.iter().any(|k| k.matches(ev, tx))
    })
}

/// Where the actions on plain keys work: in the page tree, on a temporary object
/// below it, and on the ground of a canvas, which has the focus after a click
/// beside its cards. On a button, in a menu or in a list a letter means something
/// else or nothing. Only the steps through a view (Shift+J, Shift+K) go on from
/// the button that chose it.
fn is_for_actions(s: &Shell, ev: &KeyEvent, tx: &Tx) -> bool {
    let at_rest = match tx.focused() {
        None => tx.focused_path().is_none(),
        Some(key) => {
            key == BOARD
                || is_temporary_row(s, key)
                || (ev.mods.shift && key == VIEWS)
                || tx.focus_within(TREE)
        }
    };
    at_rest && s.window.menu.is_none()
}

fn is_temporary_row(s: &Shell, key: &str) -> bool {
    let uuid = key.strip_prefix("tree-temporary-");
    uuid.is_some_and(|uuid| s.objects().is_temporary(uuid))
}

/// A letter or a key like Delete, with nothing but Shift.
fn is_plain(ev: &KeyEvent) -> bool {
    let mods = ev.mods;
    !(mods.ctrl || mods.cmd || mods.alt || mods.logo)
}

fn start(s: &mut Shell, action: &'static Action, tx: &mut Tx) -> bool {
    if (action.when)(s) {
        s.run(action, tx);
    }
    true
}

/// The arrow that `j` and `k` stand for in a menu.
fn menu_arrow(ev: &KeyEvent, tx: &Tx) -> Option<Key> {
    let is = |letter| Chord::key(ChordKey::Char(letter)).matches(ev, tx);
    if is('j') {
        Some(Key::Down)
    } else if is('k') {
        Some(Key::Up)
    } else {
        None
    }
}

/// A key that neither an action nor what has the focus used: the plugins may
/// take it, then it is for the actions on plain keys. So Delete removes the
/// selected card of a canvas, and the canvas only when no card is selected.
pub(crate) fn offer(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if tx.text_focused() || s.dialog_open() {
        return false;
    }
    let mut plugins = s.plugins().iter().filter_map(|p| p.on_key);
    if plugins.any(|on_key| on_key(s, ev, tx)) {
        return true;
    }
    match action_of(s, ev, tx) {
        Some(action)
            if action.outside_text
                && is_plain(ev)
                && s.talk.blocking == 0
                && is_for_actions(s, ev, tx) =>
        {
            start(s, action, tx)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_read_as_on_the_keyboard() {
        let labels = [
            (Chord::ctrl_shift('p'), "Ctrl+Shift+P"),
            (Chord::key(ChordKey::Function(1)), "F1"),
            (Chord::alt(ChordKey::Left), "Alt+←"),
            (
                Chord::ctrl_shift_place(PhysicalKeyCode::Backslash),
                "Ctrl+Shift+\\",
            ),
            (Chord::ctrl_alt_place(PhysicalKeyCode::Digit4), "Ctrl+Alt+4"),
        ];
        for (chord, label) in labels {
            assert_eq!(chord.label(), label);
        }
    }
}
