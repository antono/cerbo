//! Everything the person can do, in one list. Header bars, menus, hotkeys,
//! the shortcuts dialog and the command palette all read it. An action only
//! sends a message; what it does is in the area that owns the message.
//!
//! Each action is also a `GAction` of the window, `win.<id>`
//! ([`ActionRegistry::export`]), for menus, buttons and toasts. Things a menu
//! does to one row are not actions of the app: give the row's widget its own
//! `gio::SimpleActionGroup`.

mod export;
mod help;
mod hotkey;
mod keys;
mod table;

pub use export::{action_name, live_menu};
pub use help::HelpGroup;
pub use hotkey::{Hotkey, Key, KeyPress, OverDialogs, Physical, Scope};
pub use keys::install_keys;
pub use table::{NEW_MENU, PAGE_MENU, PRIMARY_MENU};

use crate::{AppMsg, AppState, AreaCx, Mode};
use std::cell::RefCell;
use std::rc::Rc;

/// What labels, icons and conditions are computed from.
pub struct ActionEnv<'a> {
    pub state: &'a AppState,
    pub zoom: f64,
    /// What the window looks like now, also when it follows the system.
    pub dark: bool,
}

type When = Rc<dyn Fn(&ActionEnv) -> bool>;
type Words = Rc<dyn Fn(&ActionEnv) -> String>;
type Icon = Rc<dyn Fn(&ActionEnv) -> &'static str>;

#[derive(Clone)]
pub struct Action {
    pub id: &'static str,
    label: Words,
    icon: Icon,
    pub hotkey: Option<Hotkey>,
    /// More keys for the same, which tooltips do not show.
    pub also: Vec<Hotkey>,
    /// The widget name of the dialog it opens and closes again. Its owner
    /// closes that one; all others are closed before the action runs.
    pub dialog: Option<&'static str>,
    /// More words the palette finds it by.
    pub synonyms: &'static [&'static str],
    when: When,
    /// Whether what it shows and hides is on screen: its button looks pressed.
    pressed: Option<When>,
    msg: Rc<dyn Fn(&ActionEnv) -> AppMsg>,
    /// Shown in red; the palette sorts it like any other.
    pub destructive: bool,
    /// Not listed in the palette.
    pub hidden: bool,
    /// The text in the keyboard help, when it is not the label.
    pub help: Option<&'static str>,
}

impl Action {
    /// `label` in Header Capitalization; `icon` from [`crate::icons`].
    pub fn new(id: &'static str, label: &'static str, icon: &'static str, msg: AppMsg) -> Self {
        Self {
            id,
            label: Rc::new(move |_| label.into()),
            icon: Rc::new(move |_| icon),
            hotkey: None,
            also: Vec::new(),
            dialog: None,
            synonyms: &[],
            when: Rc::new(|_| true),
            pressed: None,
            msg: Rc::new(move |_| msg.clone()),
            destructive: false,
            hidden: false,
            help: None,
        }
    }

    pub fn label_from(mut self, label: impl Fn(&ActionEnv) -> String + 'static) -> Self {
        self.label = Rc::new(label);
        self
    }

    pub fn icon_from(mut self, icon: impl Fn(&ActionEnv) -> &'static str + 'static) -> Self {
        self.icon = Rc::new(icon);
        self
    }

    pub fn hotkey(mut self, hotkey: Hotkey) -> Self {
        self.hotkey = Some(hotkey);
        self
    }

    pub fn also(mut self, hotkey: Hotkey) -> Self {
        self.also.push(hotkey);
        self
    }

    pub fn toggles(mut self, dialog: &'static str) -> Self {
        self.dialog = Some(dialog);
        self
    }

    /// The message from the state at the moment it runs.
    pub fn msg_from(mut self, msg: impl Fn(&ActionEnv) -> AppMsg + 'static) -> Self {
        self.msg = Rc::new(msg);
        self
    }

    pub fn synonyms(mut self, words: &'static [&'static str]) -> Self {
        self.synonyms = words;
        self
    }

    pub fn when(mut self, when: impl Fn(&AppState) -> bool + 'static) -> Self {
        self.when = Rc::new(move |env| when(env.state));
        self
    }

    /// Its button is a toggle, pressed while this is true.
    pub fn pressed(mut self, pressed: impl Fn(&AppState) -> bool + 'static) -> Self {
        self.pressed = Some(Rc::new(move |env: &ActionEnv| pressed(env.state)));
        self
    }

    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    pub fn help(mut self, text: &'static str) -> Self {
        self.help = Some(text);
        self
    }

    pub fn label(&self, env: &ActionEnv) -> String {
        (self.label)(env)
    }

    pub fn icon(&self, env: &ActionEnv) -> &'static str {
        (self.icon)(env)
    }

    fn hotkeys(&self) -> impl Iterator<Item = &Hotkey> {
        self.hotkey.iter().chain(&self.also)
    }

    pub fn available(&self, env: &ActionEnv) -> bool {
        (self.when)(env)
    }

    /// `None` for an action that is not a toggle.
    pub fn is_pressed(&self, env: &ActionEnv) -> Option<bool> {
        self.pressed.as_ref().map(|pressed| pressed(env))
    }

    /// The label with the hotkey, for a button's tooltip: `Search pages (Ctrl+P)`.
    pub fn tooltip(&self, env: &ActionEnv) -> String {
        match &self.hotkey {
            Some(key) => format!("{} ({})", self.label(env), key.text()),
            None => self.label(env),
        }
    }
}

/// Where a key was pressed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyPlace {
    pub dialog_open: bool,
    /// The dialog in front keeps all hotkeys away.
    pub dialog_blocks: bool,
    /// A text field or the editor has the focus.
    pub in_input: bool,
    pub mode: Mode,
}

#[derive(Clone)]
pub struct ActionRegistry {
    actions: Rc<RefCell<Vec<Action>>>,
    help: Rc<RefCell<Vec<help::Row>>>,
}

impl ActionRegistry {
    /// The actions of today's app, in their order.
    pub fn standard() -> Self {
        Self { actions: Rc::new(RefCell::new(table::standard())), help: Rc::default() }
    }

    /// Add an area's own action after `after`, or at the end. Call it in the
    /// area's `launch`: the app exports the list right after. A second action
    /// with the same id or hotkey is a mistake, so it panics.
    pub fn contribute(&self, action: Action, after: Option<&str>) {
        let mut all = self.actions.borrow_mut();
        assert!(!all.iter().any(|a| a.id == action.id), "action {} exists", action.id);
        for key in action.hotkeys() {
            if let Some(owner) = all.iter().find(|a| a.hotkeys().any(|k| k.same_keys(key))) {
                panic!("{} is the hotkey of {}", key.text(), owner.id);
            }
        }
        let at = after.and_then(|id| all.iter().position(|a| a.id == id)).map_or(all.len(), |i| i + 1);
        all.insert(at, action);
    }

    /// Every action, in order.
    pub fn all(&self) -> Vec<Action> {
        self.actions.borrow().clone()
    }

    pub fn get(&self, id: &str) -> Option<Action> {
        self.actions.borrow().iter().find(|a| a.id == id).cloned()
    }

    /// The action a key means here, whether or not it can run now.
    pub fn for_key(&self, press: &KeyPress, place: KeyPlace) -> Option<Action> {
        if place.dialog_blocks {
            return None;
        }
        let works = |k: &Hotkey| {
            k.matches(press)
                && (!place.dialog_open || k.over_dialogs != OverDialogs::Off)
                && match k.scope {
                    Scope::Any => true,
                    Scope::NoInput => !place.in_input,
                    Scope::Preview => !place.in_input && place.mode == Mode::Preview,
                }
        };
        self.actions.borrow().iter().find(|a| a.hotkeys().any(works)).cloned()
    }
}

impl AreaCx {
    /// Compute something about actions from the state as it is now.
    pub fn with_env<T>(&self, f: impl FnOnce(&ActionEnv) -> T) -> T {
        f(&ActionEnv {
            state: &self.state.read(),
            zoom: self.scale.zoom(),
            dark: adw::StyleManager::default().is_dark(),
        })
    }

    /// Run an action as its hotkey does; `false` when it does not apply now or
    /// an open dialog does not let itself be closed.
    pub fn run_action(&self, id: &str) -> bool {
        let Some(action) = self.actions.get(id) else {
            debug_assert!(false, "no action {id}");
            return false;
        };
        let msg = self.with_env(|env| action.available(env).then(|| (action.msg)(env)));
        let Some(msg) = msg else { return false };
        let keeps = action.hotkeys().any(|k| k.over_dialogs == OverDialogs::Keep)
            || action.dialog.is_some() && action.dialog == self.dialogs.front().as_deref();
        if !keeps && !self.dialogs.close_all() {
            return false;
        }
        self.send(msg);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Shown, Viewer};
    use gtk::gdk;

    fn press(name: &str) -> KeyPress {
        KeyPress { ctrl: false, shift: false, alt: false, name: name.into(), physical: None }
    }

    #[test]
    fn ids_and_hotkeys_are_unique() {
        let all = table::standard();
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a.id, b.id);
                let clash = a.hotkeys().any(|x| b.hotkeys().any(|y| x.same_keys(y)));
                assert!(!clash, "{} and {} share a hotkey", a.id, b.id);
            }
        }
    }

    #[test]
    fn menus_name_real_actions_and_labels_are_header_case() {
        let all = table::standard();
        for id in [PAGE_MENU, PRIMARY_MENU, NEW_MENU].iter().flat_map(|m| m.iter()).flat_map(|s| s.iter()) {
            assert!(all.iter().any(|a| a.id == *id), "{id}");
        }
        let state = AppState::default();
        let env = ActionEnv { state: &state, zoom: 1.0, dark: false };
        const SMALL: [&str; 9] = ["in", "of", "to", "from", "with", "and", "a", "the", "at"];
        for a in &all {
            let label = a.label(&env);
            for word in label.split_whitespace().filter(|w| !SMALL.contains(w)) {
                assert!(!word.starts_with(char::is_lowercase), "{label}");
            }
        }
    }

    #[test]
    fn the_menus_have_the_style_and_new_folder_and_quit_has_its_keys() {
        assert!(PRIMARY_MENU.iter().any(|s| s.contains(&"theme.toggle")));
        assert!(NEW_MENU.iter().any(|s| s.contains(&"folder.new")));
        let last = ["app.preferences", "help.shortcuts", "app.about"];
        assert_eq!(PRIMARY_MENU.last(), Some(&last.as_slice()));
        assert!(ActionRegistry::standard().get("app.quit").is_some_and(|a| a.hotkey.is_some()));
    }

    #[test]
    fn the_toggles_of_the_panes_are_pressed_while_they_are_shown() {
        let reg = ActionRegistry::standard();
        for (tree_shown, right_shown) in [(true, false), (false, true)] {
            let state = AppState { tree_shown, right_shown, ..Default::default() };
            let env = ActionEnv { state: &state, zoom: 1.0, dark: false };
            let pressed = |id: &str| reg.get(id).unwrap().is_pressed(&env);
            assert_eq!(pressed("panel.left"), Some(tree_shown));
            assert_eq!(pressed("panel.right"), Some(right_shown));
            assert_eq!(pressed("nav.back"), None);
        }
    }

    #[test]
    fn plain_keys_work_only_in_the_preview_outside_text() {
        let reg = ActionRegistry::standard();
        let id = |p: KeyPlace| reg.for_key(&press("r"), p).map(|a| a.id);
        assert_eq!(id(KeyPlace::default()), Some("page.rename"));
        assert_eq!(id(KeyPlace { in_input: true, ..Default::default() }), None);
        assert_eq!(id(KeyPlace { mode: Mode::Write, ..Default::default() }), None);
        assert_eq!(id(KeyPlace { dialog_open: true, ..Default::default() }), None);
    }

    #[test]
    fn over_a_dialog_only_marked_hotkeys_work_and_over_a_question_none() {
        let reg = ActionRegistry::standard();
        let mut place = KeyPlace { dialog_open: true, in_input: true, mode: Mode::Write, ..Default::default() };
        let key = |k, code| KeyPress::new(k, code, gdk::ModifierType::CONTROL_MASK);
        assert_eq!(reg.for_key(&key(gdk::Key::n, 57), place).map(|a| a.id), Some("page.new"));
        assert!(reg.for_key(&key(gdk::Key::p, 33), place).is_none());
        place.dialog_blocks = true;
        assert!(reg.for_key(&key(gdk::Key::n, 57), place).is_none());
    }

    #[test]
    fn the_standard_keys_of_gnome_work_too() {
        let reg = ActionRegistry::standard();
        let ctrl = gdk::ModifierType::CONTROL_MASK;
        let id = |k, code, mods| reg.for_key(&KeyPress::new(k, code, mods), KeyPlace::default()).map(|a| a.id);
        assert_eq!(id(gdk::Key::F9, 75, gdk::ModifierType::empty()), Some("panel.left"));
        assert_eq!(id(gdk::Key::comma, 59, ctrl), Some("app.preferences"));
        assert_eq!(id(gdk::Key::question, 61, ctrl | gdk::ModifierType::SHIFT_MASK), Some("help.shortcuts"));
        assert_eq!(id(gdk::Key::w, 25, ctrl), Some("app.quit"));
    }

    #[test]
    fn labels_and_conditions_follow_the_state() {
        let reg = ActionRegistry::standard();
        let mut state = AppState { tree_shown: true, ..Default::default() };
        let check = |state: &AppState, id: &str| {
            let env = ActionEnv { state, zoom: 1.0, dark: true };
            let a = reg.get(id).unwrap();
            (a.label(&env), a.available(&env))
        };
        assert_eq!(check(&state, "panel.left").0, "Hide Sidebar");
        assert_eq!(check(&state, "view.zoomIn").0, "Zoom In (110%)");
        assert_eq!(check(&state, "theme.toggle").0, "Light Style");
        assert!(!check(&state, "page.mode").1);
        state.shown =
            Some(Shown { uuid: "c".into(), viewer: Some(Viewer::Canvas), temporary: false, edit_title: false });
        assert_eq!(check(&state, "page.mode"), ("Switch to Write".into(), true));
        assert!(!check(&state, "panel.right.outline").1, "a canvas has no outline");
        assert!(!check(&state, "page.rename").1, "a canvas is not a page");
    }
}
