//! The colours of cards and edges. They are the person's data, stored in the
//! canvas, so they are the one place with colours that no theme chooses.

use super::text::{Colour, colour};
use gtk::gdk;
use std::cell::RefCell;
use std::collections::HashSet;

/// JSON Canvas names six presets: red, orange, yellow, green, cyan, purple.
/// For the light and for the dark theme.
const PRESETS: [(&str, &str); 6] = [
    ("#ef4444", "#f87171"), // hig: a colour of the person's data
    ("#f97316", "#fb923c"), // hig: a colour of the person's data
    ("#eab308", "#facc15"), // hig: a colour of the person's data
    ("#22c55e", "#4ade80"), // hig: a colour of the person's data
    ("#06b6d4", "#22d3ee"), // hig: a colour of the person's data
    ("#a855f7", "#c084fc"), // hig: a colour of the person's data
];

/// The CSS colour of a stored one. GTK reads `#rrggbbaa` too.
fn css(colour: &Colour, dark: bool) -> String {
    match colour {
        Colour::Preset(n) => {
            let (light, night) = PRESETS[usize::from(n - 1)];
            if dark { night } else { light }.into()
        }
        Colour::Hex(hex) => hex.clone(),
    }
}

/// To draw with.
pub fn rgba(stored: Option<&str>, dark: bool) -> Option<gdk::RGBA> {
    gdk::RGBA::parse(css(&colour(stored)?, dark)).ok() // hig: a colour of the person's data
}

/// The style class that sets `--card-colour`; made when it is first used.
pub fn class(stored: Option<&str>) -> Option<String> {
    thread_local! {
        static KNOWN: RefCell<HashSet<String>> = RefCell::default();
    }
    let colour = colour(stored)?;
    let class = match &colour {
        Colour::Preset(n) => format!("canvas-colour-{n}"),
        Colour::Hex(hex) => format!("canvas-colour-{}", hex[1..].to_lowercase()),
    };
    if KNOWN.with_borrow_mut(|known| known.insert(class.clone())) {
        let rule = |dark| format!(".{class} {{ --card-colour: {}; }}\n", css(&colour, dark));
        cerbo_ui::style::add(&format!("{}@media (prefers-color-scheme: dark) {{ {} }}", rule(false), rule(true)));
    }
    Some(class)
}
