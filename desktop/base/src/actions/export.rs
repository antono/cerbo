use super::{Action, ActionRegistry};
use crate::{AppMsg, AreaCx, News, Subscription, Theme};
use gtk::prelude::*;
use gtk::{gio, glib};

/// The `GAction` of an action, with its group: `win.page.rename`.
pub fn action_name(id: &str) -> String {
    format!("win.{id}")
}

impl ActionRegistry {
    /// Make every action a `GAction` of the window, enabled while the action
    /// applies, and `win.theme` (`system`, `light`, `dark`) for a choice in a
    /// menu. The app calls it once, after every area has contributed.
    pub fn export(&self, cx: &AreaCx) -> Subscription {
        let mut pairs = Vec::new();
        for action in self.all() {
            let g = gio::SimpleAction::new(action.id, None);
            let (c, id) = (cx.clone(), action.id);
            g.connect_activate(move |_, _| {
                c.run_action(id);
            });
            cx.window.add_action(&g);
            pairs.push((action, g));
        }
        let theme = gio::SimpleAction::new_stateful(
            "theme",
            Some(glib::VariantTy::STRING),
            &Theme::default().id().to_variant(),
        );
        let c = cx.clone();
        theme.connect_activate(move |_, target| {
            if let Some(theme) = target.and_then(|t| t.str()).and_then(Theme::from_id) {
                c.send(AppMsg::SetTheme(theme));
            }
        });
        cx.window.add_action(&theme);
        let refresh = {
            let cx = cx.clone();
            move || {
                theme.set_state(&cx.state.read().theme.id().to_variant());
                let on: Vec<bool> = cx.with_env(|env| pairs.iter().map(|(a, _)| a.available(env)).collect());
                for ((_, g), on) in pairs.iter().zip(on) {
                    if g.is_enabled() != on {
                        g.set_enabled(on);
                    }
                }
            }
        };
        refresh();
        cx.events.subscribe(move |news| {
            if matches!(news, News::State(_)) {
                refresh();
            }
        })
    }
}

/// A `GMenu` of actions in sections. Labels and hotkeys follow the state;
/// entries that do not apply are left out. Keep the subscription as long as
/// the menu is used. Append own sections (`GMenu::append_section`) to a menu of
/// your own that holds this one as a section.
///
/// ```ignore
/// let (menu, news) = live_menu(&cx, PAGE_MENU);
/// button.set_menu_model(Some(&menu));
/// ```
pub fn live_menu(cx: &AreaCx, sections: &'static [&'static [&'static str]]) -> (gio::Menu, Subscription) {
    let menu = gio::Menu::new();
    let shown = std::cell::RefCell::new(Vec::new());
    let refresh = {
        let (cx, menu) = (cx.clone(), menu.clone());
        move || {
            let actions: Vec<Vec<Action>> =
                sections.iter().map(|s| s.iter().filter_map(|id| cx.actions.get(id)).collect()).collect();
            let labels: Vec<String> = cx.with_env(|env| actions.iter().flatten().map(|a| a.label(env)).collect());
            // An open menu flickers when it is filled again.
            if *shown.borrow() == labels {
                return;
            }
            menu.remove_all();
            let mut label = labels.iter();
            for section in &actions {
                let part = gio::Menu::new();
                for action in section {
                    let item = gio::MenuItem::new(label.next().map(String::as_str), Some(&action_name(action.id)));
                    item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
                    if let Some(key) = &action.hotkey {
                        // A menu shows one key.
                        let accel = key.accel().split(' ').next().unwrap_or_default().to_variant();
                        item.set_attribute_value("accel", Some(&accel));
                    }
                    part.append_item(&item);
                }
                menu.append_section(None, &part);
            }
            shown.replace(labels);
        }
    };
    refresh();
    let news = cx.events.subscribe(move |news| {
        if matches!(news, News::State(_)) {
            refresh();
        }
    });
    (menu, news)
}
