//! The keys of a focused row.

use cerbo_services::model::page_tree::{Step, TreeKey};
use cerbo_ui::actions::{HelpGroup, KeyPress};
use cerbo_ui::{AreaCx, actions};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Tree(TreeKey),
    Rename,
    Move,
    /// To the trash; in a view, out of the view.
    Delete,
    /// Past the neighbour above or below.
    Step(Step),
}

/// What a key means on a row; `None` leaves it to the rest of the app.
pub fn command(press: &KeyPress) -> Option<Command> {
    if press.ctrl {
        return None;
    }
    let name = press.name.as_str();
    if press.alt {
        return match name {
            "up" | "k" => Some(Command::Step(Step::Up)),
            "down" | "j" => Some(Command::Step(Step::Down)),
            _ => None,
        };
    }
    Some(match name {
        "tab" if press.shift => Command::Tree(TreeKey::Prev),
        "down" | "j" | "tab" => Command::Tree(TreeKey::Next),
        "up" | "k" => Command::Tree(TreeKey::Prev),
        "left" | "h" => Command::Tree(TreeKey::Left),
        "right" | "l" => Command::Tree(TreeKey::Right),
        "return" => Command::Tree(TreeKey::Enter),
        " " | "space" => Command::Tree(TreeKey::Space),
        "r" => Command::Rename,
        "m" => Command::Move,
        "delete" | "backspace" => Command::Delete,
        _ => return None,
    })
}

/// The rows of the shortcuts dialog.
pub fn contribute_help(cx: &AreaCx) {
    let registry: &actions::ActionRegistry = &cx.actions;
    for (keys, text) in [
        ("Down j Tab", "Next row"),
        ("Up k <Shift>Tab", "Previous row"),
        ("Left h", "Collapse the folder, or go to its parent"),
        ("Right l", "Expand the folder, or go into it"),
        ("Return", "Open the object, or expand and collapse the folder"),
        ("space", "Expand or collapse the folder"),
        ("<Alt>Up <Alt>k", "Move the row up"),
        ("<Alt>Down <Alt>j", "Move the row down"),
        ("r", "Rename the row"),
        ("m", "Move the row to another folder"),
        ("Delete BackSpace", "Move to the trash, or remove from the view"),
        ("<Control>Tab", "Leave the tree"),
    ] {
        registry.contribute_help(HelpGroup::Sidebar, keys, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(name: &str, modifiers: &str) -> Option<Command> {
        command(&KeyPress {
            ctrl: modifiers.contains('c'),
            shift: modifiers.contains('s'),
            alt: modifiers.contains('a'),
            name: name.into(),
            physical: None,
        })
    }

    #[test]
    fn letters_and_arrows_do_the_same() {
        for (names, modifiers, expected) in [
            (["down", "j"], "", Command::Tree(TreeKey::Next)),
            (["up", "k"], "", Command::Tree(TreeKey::Prev)),
            (["j", "tab"], "", Command::Tree(TreeKey::Next)),
            (["k", "tab"], "s", Command::Tree(TreeKey::Prev)),
            (["left", "h"], "", Command::Tree(TreeKey::Left)),
            (["right", "l"], "", Command::Tree(TreeKey::Right)),
            (["up", "k"], "a", Command::Step(Step::Up)),
            (["down", "j"], "a", Command::Step(Step::Down)),
            (["delete", "backspace"], "", Command::Delete),
        ] {
            for name in names {
                assert_eq!(press(name, modifiers), Some(expected), "{name} {modifiers}");
            }
        }
        assert_eq!(press("j", "s"), Some(Command::Tree(TreeKey::Next)));
    }

    #[test]
    fn the_rest_belongs_to_the_app() {
        for (name, modifiers) in
            [("n", "c"), ("j", "c"), ("tab", "c"), ("left", "a"), ("r", "a"), ("x", ""), ("f10", "s")]
        {
            assert_eq!(press(name, modifiers), None, "{name} {modifiers}");
        }
    }
}
