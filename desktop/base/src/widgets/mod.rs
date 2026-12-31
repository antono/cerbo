//! What libadwaita and GTK leave to each app, once for all areas. Use their
//! widgets directly for everything else.
//!
//! | For | use |
//! |---|---|
//! | a question | [`crate::Question`] with `cx.dialogs.ask` |
//! | a dialog with fields, checks and a busy state | [`Form`] |
//! | a button with an icon | [`icon_button`], [`action_button`] |
//! | a menu of app actions | [`menu_button`], `actions::live_menu` |
//! | a menu about one thing | [`Menu`] in [`context_menu`] and [`more_button`] |
//! | one of many, found by typing | [`Picker`]; with a text field of your own, [`ChoiceList`] |
//! | ranking by what is typed | [`FuzzyIndex`] |
//! | a date or a time | [`DateRow`], [`DatePicker`] |
//! | a folder path | [`PathRow`] |
//! | what changed in a text | [`word_diff`] and [`DiffView`] |
//! | what fills a place | [`SizeBar`] |
//! | a message that stays | a [`Notice`] in `cx.notices` |
//! | style and zoom in Preferences | [`appearance_group`] |
//! | all hotkeys, with search | `ActionRegistry::shortcuts_dialog` |
//!
//! `cargo run -p cerbo-ui --example widgets` shows each of them.

mod appearance;
mod date;
mod diff_view;
mod form;
mod fuzzy;
mod menu;
mod notices;
mod path_row;
mod picker;
mod size_bar;
mod word_diff;
mod words;

pub use appearance::appearance_group;
pub use date::{DatePicker, DateRow, DateValue, date_problem};
pub use diff_view::DiffView;
pub use form::{Check, Form};
pub use fuzzy::FuzzyIndex;
pub use menu::{Menu, MenuEntry, context_menu, menu_popover, more_button};
pub use notices::{Notice, NoticeKind, NoticeList};
pub use path_row::{PathRow, path_problem};
pub use picker::{Choice, ChoiceList, Picker};
pub use size_bar::{Hue, SizeBar, SizePart, share};
pub use word_diff::{DiffOp, DiffPiece, DiffRun, diff_counts, fold, word_diff};

use crate::actions::{self, live_menu};
use crate::{AreaCx, News};
use gtk::prelude::*;

/// A flat button with only an icon. The tooltip is also its accessible label,
/// so it is not optional.
pub fn icon_button(name: &str, icon: &str, tooltip: &str) -> gtk::Button {
    with_icon(gtk::Button::new(), name, icon, tooltip)
}

fn with_icon(button: gtk::Button, name: &str, icon: &str, tooltip: &str) -> gtk::Button {
    button.set_widget_name(name);
    button.set_icon_name(icon);
    button.set_tooltip_text(Some(tooltip));
    button.add_css_class("flat");
    button.update_property(&[gtk::accessible::Property::Label(tooltip)]);
    button
}

/// The widget inside a text field that really has the focus: assistive
/// technology listens to that one.
fn focus_of(field: &impl IsA<gtk::Editable>) -> gtk::Widget {
    let field = field.upcast_ref::<gtk::Editable>();
    field.delegate().unwrap_or_else(|| field.clone()).upcast()
}

/// The button of an action: icon, tooltip with the hotkey, and whether it can
/// be pressed follow the state, and so does whether it looks pressed when the
/// action is a toggle ([`actions::Action::pressed`]). The widget name is `name`.
pub fn action_button(cx: &AreaCx, name: &str, id: &'static str) -> gtk::Button {
    let toggle = cx.actions.get(id).is_some_and(|a| cx.with_env(|e| a.is_pressed(e)).is_some());
    let plain = if toggle { gtk::ToggleButton::new().upcast::<gtk::Button>() } else { gtk::Button::new() };
    let button = with_icon(plain, name, "", "");
    // With an action a toggle button does not change by itself.
    button.set_action_name(Some(&actions::action_name(id)));
    let refresh = {
        let (cx, button) = (cx.clone(), button.downgrade());
        move || {
            let (Some(button), Some(action)) = (button.upgrade(), cx.actions.get(id)) else { return };
            let (icon, label, tooltip, pressed) =
                cx.with_env(|e| (action.icon(e), action.label(e), action.tooltip(e), action.is_pressed(e)));
            if let (Some(toggle), Some(pressed)) = (button.downcast_ref::<gtk::ToggleButton>(), pressed) {
                toggle.set_active(pressed);
            }
            button.set_icon_name(icon);
            button.set_tooltip_text(Some(&tooltip));
            button.update_property(&[gtk::accessible::Property::Label(&label)]);
        }
    };
    refresh();
    let news = cx.events.subscribe(move |n| {
        if matches!(n, News::State(_)) {
            refresh();
        }
    });
    keep_with(&button, news);
    button
}

/// A button that opens a menu of actions ([`actions::live_menu`]).
pub fn menu_button(
    cx: &AreaCx,
    name: &str,
    icon: &str,
    tooltip: &str,
    sections: &'static [&'static [&'static str]],
) -> gtk::MenuButton {
    let (menu, news) = live_menu(cx, sections);
    let button = gtk::MenuButton::builder().name(name).icon_name(icon).tooltip_text(tooltip).menu_model(&menu).build();
    button.update_property(&[gtk::accessible::Property::Label(tooltip)]);
    if let Some(popover) = button.popover() {
        menu::walk_by_letters(&popover);
    }
    keep_with(&button, news);
    button
}

/// Drop `thing` when the widget goes: for a subscription of a widget that no
/// component owns.
pub fn keep_with(widget: &impl IsA<gtk::Widget>, thing: impl Sized + 'static) {
    let thing = std::cell::RefCell::new(Some(thing));
    widget.connect_destroy(move |_| drop(thing.take()));
}
