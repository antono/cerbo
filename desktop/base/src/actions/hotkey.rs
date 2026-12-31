//! Key combinations, and when a pressed key is one. No GTK accelerators: they
//! match the local letter only, so Ctrl+P would be dead on a Russian layout.

use gtk::gdk;
use gtk::glib::translate::IntoGlib;

/// What the key itself must be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    /// Any of these, in lower case: a character (`p`) or a GDK key name
    /// (`delete`, `f1`, `left`).
    Named(&'static [&'static str]),
    /// The key at this place of a US keyboard, whatever is printed on it.
    Physical(Physical),
}

/// Keys that a layout moves or that Shift turns into another character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Physical {
    Backslash,
    Equal,
    Minus,
    Digit(u8),
}

/// Where a hotkey works.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Any,
    /// Not while a text field has the focus.
    NoInput,
    /// In preview mode, outside text fields: plain letters.
    Preview,
}

/// What a hotkey does while a dialog is open. Over a blocking dialog
/// (`Dialogs::present_blocking`) no hotkey works.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OverDialogs {
    /// Nothing.
    #[default]
    Off,
    /// The dialogs close, then it runs.
    CloseFirst,
    /// It runs and the dialogs stay: theme, zoom.
    Keep,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: Key,
    pub scope: Scope,
    pub over_dialogs: OverDialogs,
    /// The main key as tooltips show it, when not made from the fields.
    shown: Option<&'static str>,
}

impl Hotkey {
    pub const fn named(names: &'static [&'static str]) -> Self {
        Self::of(Key::Named(names))
    }

    pub const fn physical(key: Physical) -> Self {
        Self::of(Key::Physical(key))
    }

    const fn of(key: Key) -> Self {
        Self {
            ctrl: false,
            shift: false,
            alt: false,
            key,
            scope: Scope::Any,
            over_dialogs: OverDialogs::Off,
            shown: None,
        }
    }

    pub const fn ctrl(mut self) -> Self {
        self.ctrl = true;
        self
    }

    pub const fn shift(mut self) -> Self {
        self.shift = true;
        self
    }

    pub const fn alt(mut self) -> Self {
        self.alt = true;
        self
    }

    pub const fn scope(mut self, scope: Scope) -> Self {
        self.scope = scope;
        self
    }

    pub const fn over_dialogs(mut self, what: OverDialogs) -> Self {
        self.over_dialogs = what;
        self
    }

    /// The main key as the help shows it (`J` for Shift+j). It says Shift
    /// itself, so Shift is not spelled out.
    pub const fn shown(mut self, text: &'static str) -> Self {
        self.shown = Some(text);
        self
    }

    /// As GTK writes it (`<Control><Shift>backslash`), for menus and the
    /// shortcuts dialog. It is only shown there: [`Self::matches`] decides.
    /// Several keys are separated by a space.
    pub fn accel(&self) -> String {
        let mut mods = String::new();
        for (on, name) in [(self.ctrl, "<Control>"), (self.alt, "<Alt>"), (self.shift, "<Shift>")] {
            if on {
                mods.push_str(name);
            }
        }
        let keys: Vec<String> = match &self.key {
            Key::Physical(Physical::Backslash) => vec!["backslash".into()],
            Key::Physical(Physical::Equal) => vec!["equal".into()],
            Key::Physical(Physical::Minus) => vec!["minus".into()],
            Key::Physical(Physical::Digit(n)) => vec![n.to_string()],
            Key::Named(names) => names.iter().map(|n| gdk_name(n)).collect(),
        };
        keys.iter().map(|k| format!("{mods}{k}")).collect::<Vec<_>>().join(" ")
    }

    /// The keys to show, one per key cap: `["Ctrl", "Shift", "\\"]`.
    pub fn caps(&self) -> Vec<String> {
        let mut caps = Vec::new();
        if self.ctrl {
            caps.push("Ctrl".into());
        }
        if self.alt {
            caps.push("Alt".into());
        }
        if self.shift && self.shown.is_none() {
            caps.push("Shift".into());
        }
        caps.push(match (self.shown, &self.key) {
            (Some(text), _) => text.into(),
            (None, Key::Physical(Physical::Backslash)) => "\\".into(),
            (None, Key::Physical(Physical::Equal)) => "+".into(),
            (None, Key::Physical(Physical::Minus)) => "-".into(),
            (None, Key::Physical(Physical::Digit(n))) => n.to_string(),
            (None, Key::Named(names)) => {
                let name = names.first().copied().unwrap_or_default();
                // Ctrl+P reads as `P`; a plain key keeps its case, since `J`
                // means Shift+j.
                if name.chars().count() > 1 || self.ctrl || self.alt { capitalised(name) } else { name.into() }
            }
        });
        caps
    }

    /// `Ctrl+Shift+\`, for tooltips and the palette.
    pub fn text(&self) -> String {
        self.caps().join("+")
    }

    pub fn same_keys(&self, other: &Hotkey) -> bool {
        let key = |k: &Hotkey| (k.ctrl, k.shift, k.alt);
        key(self) == key(other)
            && match (&self.key, &other.key) {
                (Key::Named(a), Key::Named(b)) => a.iter().any(|n| b.contains(n)),
                (a, b) => a == b,
            }
    }

    pub fn matches(&self, press: &KeyPress) -> bool {
        (self.ctrl, self.shift, self.alt) == (press.ctrl, press.shift, press.alt)
            && match &self.key {
                Key::Named(names) => names.contains(&press.name.as_str()),
                Key::Physical(key) => press.physical == Some(*key),
            }
    }
}

/// GDK's spelling of a name in [`Key::Named`], which is in lower case.
fn gdk_name(name: &str) -> String {
    match name {
        "backspace" => "BackSpace".into(),
        "," => "comma".into(),
        "?" => "question".into(),
        n if n.chars().count() > 1 => capitalised(n),
        n => n.into(),
    }
}

fn capitalised(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// A pressed key, read once from GDK.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyPress {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// Lower case: the character, or the GDK key name. A letter that is not
    /// Latin is replaced by the one printed there on a US keyboard; a Latin
    /// letter stays, so Dvorak and AZERTY keep their own.
    pub name: String,
    pub physical: Option<Physical>,
}

/// X11 keycodes, which Wayland uses too: evdev + 8.
const LETTERS: [(u32, &str); 3] = [(24, "qwertyuiop"), (38, "asdfghjkl"), (52, "zxcvbnm")];

fn us_letter(keycode: u32) -> Option<char> {
    LETTERS.iter().find_map(|(first, row)| row.chars().nth(keycode.checked_sub(*first)? as usize))
}

impl KeyPress {
    pub fn new(key: gdk::Key, keycode: u32, state: gdk::ModifierType) -> Self {
        let name = match key.to_unicode().filter(|c| !c.is_control()) {
            Some(c) if c.is_alphabetic() && !c.is_ascii() => us_letter(keycode).unwrap_or(c).to_string(),
            Some(c) => c.to_lowercase().collect(),
            None => key.name().map(|n| n.to_lowercase()).unwrap_or_else(|| key.into_glib().to_string()),
        };
        // The keypad's keys and Shift+Tab have names of their own.
        let name = match name.strip_prefix("kp_").unwrap_or(&name) {
            "enter" => "return".into(),
            "iso_left_tab" => "tab".into(),
            other => other.to_string(),
        };
        Self {
            ctrl: state.contains(gdk::ModifierType::CONTROL_MASK),
            shift: state.contains(gdk::ModifierType::SHIFT_MASK),
            alt: state.contains(gdk::ModifierType::ALT_MASK),
            name,
            physical: match keycode {
                51 => Some(Physical::Backslash),
                21 => Some(Physical::Equal),
                20 => Some(Physical::Minus),
                19 => Some(Physical::Digit(0)),
                10..=18 => Some(Physical::Digit((keycode - 9) as u8)),
                _ => None,
            },
        }
    }

    /// Whether it is `name` with no modifier but Shift.
    pub fn is(&self, name: &str) -> bool {
        !self.ctrl && !self.alt && self.name == name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: gdk::ModifierType = gdk::ModifierType::empty();
    const CTRL: gdk::ModifierType = gdk::ModifierType::CONTROL_MASK;

    fn ctrl_p() -> Hotkey {
        Hotkey::named(&["p"]).ctrl()
    }

    #[test]
    fn letters_follow_a_latin_layout_and_the_place_on_any_other() {
        assert!(ctrl_p().matches(&KeyPress::new(gdk::Key::p, 33, CTRL)));
        // Russian: the key at P's place gives `з`.
        assert!(ctrl_p().matches(&KeyPress::new(gdk::Key::Cyrillic_ze, 33, CTRL)));
        // Dvorak: P's letter is at R's place, and P's place gives `l`.
        assert!(ctrl_p().matches(&KeyPress::new(gdk::Key::p, 27, CTRL)));
        assert!(!ctrl_p().matches(&KeyPress::new(gdk::Key::l, 33, CTRL)));
    }

    #[test]
    fn modifiers_match_exactly() {
        let shift = CTRL | gdk::ModifierType::SHIFT_MASK;
        assert!(!ctrl_p().matches(&KeyPress::new(gdk::Key::P, 33, shift)));
        assert!(!ctrl_p().matches(&KeyPress::new(gdk::Key::p, 33, NONE)));
        // Caps Lock and Num Lock are not modifiers of a hotkey.
        assert!(ctrl_p().matches(&KeyPress::new(gdk::Key::P, 33, CTRL | gdk::ModifierType::LOCK_MASK)));
    }

    #[test]
    fn physical_keys_ignore_what_is_printed() {
        let right = Hotkey::physical(Physical::Backslash).ctrl().shift();
        assert!(right.matches(&KeyPress::new(gdk::Key::bar, 51, CTRL | gdk::ModifierType::SHIFT_MASK)));
        let tab = Hotkey::physical(Physical::Digit(4)).ctrl().alt();
        assert!(tab.matches(&KeyPress::new(gdk::Key::apostrophe, 13, CTRL | gdk::ModifierType::ALT_MASK)));
    }

    #[test]
    fn accels_are_ones_gtk_knows() {
        assert_eq!(Hotkey::physical(Physical::Backslash).ctrl().shift().accel(), "<Control><Shift>backslash");
        assert_eq!(Hotkey::named(&["delete", "backspace"]).accel(), "Delete BackSpace");
        assert_eq!(Hotkey::named(&[","]).ctrl().accel(), "<Control>comma");
        assert_eq!(Hotkey::named(&["left"]).alt().accel(), "<Alt>Left");
    }

    #[test]
    fn caps_read_as_in_the_help() {
        assert_eq!(ctrl_p().text(), "Ctrl+P");
        assert_eq!(Hotkey::named(&["r"]).text(), "r");
        assert_eq!(Hotkey::named(&["j"]).shift().shown("J").text(), "J");
        assert_eq!(Hotkey::physical(Physical::Backslash).ctrl().shift().text(), "Ctrl+Shift+\\");
        assert_eq!(Hotkey::named(&["f1"]).text(), "F1");
    }
}
