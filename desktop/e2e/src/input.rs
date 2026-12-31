//! Keys and pointer.

use crate::App;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConnectionExt as _, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
    MOTION_NOTIFY_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;

const SHIFT: u32 = 0xffe1;

fn modifier(name: &str) -> u32 {
    match name {
        "ctrl" => 0xffe3,
        "shift" => SHIFT,
        "alt" => 0xffe9,
        other => panic!("unknown modifier {other}"),
    }
}

fn keysym(name: &str) -> u32 {
    match name {
        "Return" => 0xff0d,
        "Escape" => 0xff1b,
        "Tab" => 0xff09,
        "BackSpace" => 0xff08,
        "Delete" => 0xffff,
        "Home" => 0xff50,
        "Left" => 0xff51,
        "Up" => 0xff52,
        "Right" => 0xff53,
        "Down" => 0xff54,
        "Page_Up" => 0xff55,
        "Page_Down" => 0xff56,
        "End" => 0xff57,
        "Menu" => 0xff67,
        "Plus" => '+'.into(),
        _ => {
            let mut chars = name.chars();
            match (chars.next(), chars.as_str()) {
                (Some(c), "") => xkeysym::Keysym::from_char(c).raw(),
                (Some('F'), n) if n.parse::<u32>().is_ok_and(|n| (1..=12).contains(&n)) => {
                    0xffbd + n.parse::<u32>().unwrap()
                }
                _ => panic!("unknown key {name}"),
            }
        }
    }
}

impl App {
    fn fake(&self, kind: u8, detail: u8, x: i16, y: i16) {
        self.x.xtest_fake_input(kind, detail, 0, x11rb::NONE, x, y, 0).unwrap();
        self.x.flush().unwrap();
    }

    // ── Pointer ────────────────────────────────────────────────────────────

    pub fn move_to(&self, x: f64, y: f64) {
        self.fake(MOTION_NOTIFY_EVENT, 0, x as i16, y as i16);
    }

    /// 1 left, 2 middle, 3 right, 4 wheel up, 5 wheel down.
    pub fn button(&self, button: u8, down: bool) {
        self.fake(if down { BUTTON_PRESS_EVENT } else { BUTTON_RELEASE_EVENT }, button, 0, 0);
    }

    /// The pointer comes there before a button goes down, as a hand moves it. A
    /// tooltip of the place it leaves is a window of its own: it goes first, or
    /// it would take the press.
    fn arrive_at(&self, x: f64, y: f64) {
        // A hand does not jump: GTK takes a popover for the target of a press
        // only once the pointer has moved in it.
        self.move_to(x - 1.0, y);
        self.settle();
        self.move_to(x, y);
        // The answer comes after the X server has told the program.
        self.x.get_input_focus().unwrap().reply().unwrap();
        self.settle();
    }

    /// Never a double click by accident: two presses at one place are as far
    /// apart as GTK needs to take them for two. Presses elsewhere between them
    /// change nothing: each widget counts its own.
    pub fn press_at(&self, button: u8, (x, y): (f64, f64)) {
        const DOUBLE_CLICK: Duration = Duration::from_millis(420);
        self.arrive_at(x, y);
        let mut pressed = self.pressed.borrow_mut();
        pressed.retain(|(at, _)| at.elapsed() < DOUBLE_CLICK);
        let here = |(before_x, before_y): (f64, f64)| (before_x - x).abs() < 10.0 && (before_y - y).abs() < 10.0;
        if let Some((at, _)) = pressed.iter().rev().find(|(_, place)| here(*place)) {
            std::thread::sleep(DOUBLE_CLICK.saturating_sub(at.elapsed()));
        }
        pressed.push((Instant::now(), (x, y)));
        drop(pressed);
        self.button(button, true);
        self.button(button, false);
        self.settle();
    }

    /// The centre of a widget once it stopped moving and can be pressed.
    fn target(&self, name: &str) -> (f64, f64) {
        self.wait(&format!("{name} to be ready"), || {
            let before = self.find(name)?;
            self.settle();
            let now = self.find(name)?;
            (now.enabled() && before.bounds() == now.bounds()).then(|| now.center())
        })
    }

    pub fn click(&self, name: &str) {
        self.press_at(1, self.target(name));
    }

    pub fn right_click(&self, name: &str) {
        self.press_at(3, self.target(name));
    }

    /// Click the widget that shows this text: a menu entry, a dialog button.
    pub fn click_text(&self, text: &str) {
        let at = self.wait(&format!("“{text}” to be ready"), || {
            let before = self.find_text(text)?;
            self.settle();
            let now = self.find_text(text)?;
            (now.enabled() && before.bounds() == now.bounds()).then(|| now.center())
        });
        self.press_at(1, at);
    }

    pub fn double_click(&self, name: &str) {
        let (x, y) = self.target(name);
        self.arrive_at(x, y);
        for _ in 0..2 {
            self.button(1, true);
            self.button(1, false);
        }
        self.settle();
    }

    pub fn drag(&self, from: (f64, f64), to: (f64, f64)) {
        self.move_to(from.0, from.1);
        self.button(1, true);
        for step in 1..=10 {
            let part = f64::from(step) / 10.0;
            self.move_to(from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
            // GTK starts a drag only when it sees the pointer on its way.
            std::thread::sleep(Duration::from_millis(8));
        }
        // A hand rests before it lets go. Without it a drop comes before its
        // target saw the pointer, and GTK's text view puts it at the start.
        for off in [1.0, 0.0, 1.0, 0.0] {
            self.move_to(to.0 - off, to.1);
            std::thread::sleep(Duration::from_millis(20));
            self.settle();
        }
        self.button(1, false);
        self.settle();
    }

    /// Turn the wheel over a widget; more than 0 is down.
    pub fn wheel(&self, name: &str, clicks: i32) {
        let (x, y) = self.target(name);
        self.move_to(x, y);
        for _ in 0..clicks.abs() {
            let button = if clicks > 0 { 5 } else { 4 };
            self.button(button, true);
            self.button(button, false);
        }
        self.settle();
    }

    // ── Keys ───────────────────────────────────────────────────────────────

    /// Keycode and shift of a keysym. One the layout lacks (Cyrillic, CJK)
    /// takes a spare keycode, as xdotool does it.
    fn keycode(&self, keysym: u32) -> (u8, bool) {
        let setup = self.x.setup();
        let (min, max) = (setup.min_keycode, setup.max_keycode);
        let map = self.x.get_keyboard_mapping(min, max - min + 1).unwrap().reply().unwrap();
        let per_key = usize::from(map.keysyms_per_keycode);
        for (i, keysyms) in map.keysyms.chunks(per_key).enumerate() {
            if keysyms[0] == keysym {
                return (min + i as u8, false);
            }
            if keysyms.get(1) == Some(&keysym) {
                return (min + i as u8, true);
            }
        }
        let spare = map.keysyms.chunks(per_key).rposition(|k| k.iter().all(|k| *k == 0)).expect("a spare keycode");
        let code = min + spare as u8;
        self.x.change_keyboard_mapping(1, code, 2, &[keysym, keysym]).unwrap();
        self.x.get_input_focus().unwrap().reply().unwrap();
        // GTK reads the new map when it handles MappingNotify.
        self.settle();
        std::thread::sleep(Duration::from_millis(30));
        (code, false)
    }

    /// Make the key that writes `from` write `to` instead, as on a layout
    /// without Latin letters.
    pub fn relabel_key(&self, from: char, to: char) {
        let (code, _) = self.keycode(xkeysym::Keysym::from_char(from).raw());
        let upper = to.to_uppercase().next().unwrap_or(to);
        let keysyms = [to, upper].map(|c| xkeysym::Keysym::from_char(c).raw());
        self.x.change_keyboard_mapping(1, code, 2, &keysyms).unwrap();
        self.x.get_input_focus().unwrap().reply().unwrap();
        self.settle();
        std::thread::sleep(Duration::from_millis(30));
    }

    fn tap(&self, keysym: u32, modifiers: &[u32]) {
        let (code, shift) = self.keycode(keysym);
        let mut held: Vec<u8> = modifiers.iter().map(|m| self.keycode(*m).0).collect();
        if shift && !modifiers.contains(&SHIFT) {
            held.push(self.keycode(SHIFT).0);
        }
        held.iter().for_each(|m| self.fake(KEY_PRESS_EVENT, *m, 0, 0));
        self.fake(KEY_PRESS_EVENT, code, 0, 0);
        self.fake(KEY_RELEASE_EVENT, code, 0, 0);
        held.iter().rev().for_each(|m| self.fake(KEY_RELEASE_EVENT, *m, 0, 0));
    }

    pub fn type_text(&self, text: &str) {
        for c in text.chars() {
            let keysym = if c == '\n' { 0xff0d } else { xkeysym::Keysym::from_char(c).raw() };
            self.tap(keysym, &[]);
        }
        self.settle();
    }

    /// `ctrl+s`, `Down`, `shift+End`, `ctrl+Plus`.
    pub fn key(&self, combination: &str) {
        let mut parts: Vec<&str> = combination.split('+').collect();
        let key = parts.pop().expect("a key");
        let modifiers: Vec<u32> = parts.into_iter().map(modifier).collect();
        self.tap(keysym(key), &modifiers);
        self.settle();
    }

    /// Hold a modifier while `during` runs: Ctrl-click.
    pub fn hold(&self, name: &str, during: impl FnOnce()) {
        let (code, _) = self.keycode(modifier(name));
        self.fake(KEY_PRESS_EVENT, code, 0, 0);
        during();
        self.fake(KEY_RELEASE_EVENT, code, 0, 0);
        self.settle();
    }
}
