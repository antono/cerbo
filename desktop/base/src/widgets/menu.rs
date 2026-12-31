//! Menus about one thing: a row, a commit, a cell. A menu of the app's own
//! actions is `actions::live_menu`.

use crate::actions::KeyPress;
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::rc::Rc;

/// The group a menu's own actions live in, on the widget that shows it.
const GROUP: &str = "menu";

type Run = Rc<dyn Fn()>;

enum Kind {
    Action(Run),
    /// On or off, and what to do with the new state.
    Check(bool, Rc<dyn Fn(bool)>),
    /// The chosen id, the ids with labels, and what to do with a new one.
    Radio(String, Vec<(String, String)>, Rc<dyn Fn(&str)>),
    Submenu(Menu),
}

/// One entry of a [`Menu`]. Labels in Header Capitalization; `…` where more
/// input follows; `_` before the letter that works as access key.
pub struct MenuEntry {
    label: String,
    kind: Kind,
    enabled: bool,
    accel: Option<String>,
}

impl MenuEntry {
    fn of(label: impl Into<String>, kind: Kind) -> Self {
        Self { label: label.into(), kind, enabled: true, accel: None }
    }

    pub fn new(label: impl Into<String>, run: impl Fn() + 'static) -> Self {
        Self::of(label, Kind::Action(Rc::new(run)))
    }

    /// An entry with a check mark; `set` gets the new state.
    pub fn check(label: impl Into<String>, on: bool, set: impl Fn(bool) + 'static) -> Self {
        Self::of(label, Kind::Check(on, Rc::new(set)))
    }

    /// Entries of which one is chosen: `chosen`, all as `(id, label)`, and what
    /// to do with a new id.
    pub fn radio<I, L>(
        chosen: impl Into<String>,
        all: impl IntoIterator<Item = (I, L)>,
        choose: impl Fn(&str) + 'static,
    ) -> Self
    where
        I: Into<String>,
        L: Into<String>,
    {
        let all = all.into_iter().map(|(id, label)| (id.into(), label.into())).collect();
        Self::of("", Kind::Radio(chosen.into(), all, Rc::new(choose)))
    }

    /// 3 to 6 entries, never a submenu inside a submenu.
    pub fn submenu(label: impl Into<String>, menu: Menu) -> Self {
        Self::of(label, Kind::Submenu(menu))
    }

    /// Shown but grey: the person sees that it exists. Leave an entry out
    /// when it can never apply to this thing.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The key that does the same, in GTK's spelling (`<Control>c`). It is only
    /// shown; whoever handles the key does it elsewhere.
    pub fn accel(mut self, accel: &str) -> Self {
        self.accel = Some(accel.into());
        self
    }
}

/// A menu in sections, made anew each time it opens, so its entries need not
/// follow the state.
///
/// ```ignore
/// Menu::new()
///     .section([MenuEntry::new("_Open", open), MenuEntry::new("Re_name…", rename).enabled(!read_only)])
///     .section([MenuEntry::new("Move to _Trash", delete)])
/// ```
#[derive(Default)]
pub struct Menu {
    sections: Vec<(Option<String>, Vec<MenuEntry>)>,
}

impl Menu {
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty section is left out.
    pub fn section(mut self, entries: impl IntoIterator<Item = MenuEntry>) -> Self {
        self.sections.push((None, entries.into_iter().collect()));
        self
    }

    pub fn titled(mut self, title: &str, entries: impl IntoIterator<Item = MenuEntry>) -> Self {
        self.sections.push((Some(title.into()), entries.into_iter().collect()));
        self
    }

    pub fn is_empty(&self) -> bool {
        self.sections.iter().all(|(_, entries)| entries.is_empty())
    }

    /// The model and the actions it names, to insert as the group `menu` on
    /// the widget that shows it. [`menu_popover`] does both.
    pub fn build(self) -> (gio::Menu, gio::SimpleActionGroup) {
        let group = gio::SimpleActionGroup::new();
        let model = self.fill(&group, &mut 0);
        (model, group)
    }

    fn fill(self, group: &gio::SimpleActionGroup, count: &mut usize) -> gio::Menu {
        let model = gio::Menu::new();
        for (title, entries) in self.sections {
            if entries.is_empty() {
                continue;
            }
            let part = gio::Menu::new();
            for entry in entries {
                *count += 1;
                entry.append(&part, group, count);
            }
            model.append_section(title.as_deref(), &part);
        }
        model
    }
}

impl MenuEntry {
    fn append(self, part: &gio::Menu, group: &gio::SimpleActionGroup, count: &mut usize) {
        let id = format!("a{count}");
        let name = format!("{GROUP}.{id}");
        let item = gio::MenuItem::new(Some(&self.label), Some(&name));
        if let Some(accel) = &self.accel {
            item.set_attribute_value("accel", Some(&accel.to_variant()));
        }
        let action = match self.kind {
            Kind::Submenu(menu) => {
                part.append_submenu(Some(&self.label), &menu.fill(group, count));
                return;
            }
            Kind::Action(run) => {
                let action = gio::SimpleAction::new(&id, None);
                action.connect_activate(move |_, _| run());
                part.append_item(&item);
                action
            }
            Kind::Check(on, set) => {
                let action = gio::SimpleAction::new_stateful(&id, None, &on.to_variant());
                action.connect_activate(move |action, _| {
                    // The menu stays open: the state may have changed since.
                    let on = action.state().and_then(|s| s.get()).unwrap_or(on);
                    action.set_state(&(!on).to_variant());
                    set(!on);
                });
                part.append_item(&item);
                action
            }
            Kind::Radio(chosen, all, choose) => {
                let action = gio::SimpleAction::new_stateful(&id, Some(glib::VariantTy::STRING), &chosen.to_variant());
                action.connect_activate(move |action, target| {
                    if let Some(id) = target.and_then(|t| t.str()) {
                        action.set_state(&id.to_variant());
                        choose(id);
                    }
                });
                for (id, label) in all {
                    let item = gio::MenuItem::new(Some(&label), None);
                    item.set_action_and_target_value(Some(&name), Some(&id.to_variant()));
                    part.append_item(&item);
                }
                action
            }
        };
        action.set_enabled(self.enabled);
        group.add_action(&action);
    }
}

/// The popover of a menu. The caller gives it a parent or sets it on a button.
/// `j` and `k` go down and up as the arrows do, so no label takes them as access
/// key.
pub fn menu_popover(name: &str, menu: Menu) -> gtk::PopoverMenu {
    let (model, group) = menu.build();
    let popover = gtk::PopoverMenu::from_model(Some(&model));
    popover.set_widget_name(name);
    popover.insert_action_group(GROUP, Some(&group));
    walk_by_letters(&popover);
    popover
}

/// `j` and `k` go down and up in an open menu, as the arrows do.
pub(super) fn walk_by_letters(popover: &impl IsA<gtk::Widget>) {
    // A letter is an access key here, not a hotkey of the page.
    popover.add_css_class("own-letters");
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(|keys, key, code, state| {
        let press = KeyPress::new(key, code, state);
        let direction = match () {
            () if press.is("j") => gtk::DirectionType::Down,
            () if press.is("k") => gtk::DirectionType::Up,
            () => return glib::Propagation::Proceed,
        };
        if let Some(popover) = keys.widget() {
            popover.child_focus(direction);
        }
        glib::Propagation::Stop
    });
    popover.add_controller(keys);
}

/// Hang a popover on a widget that is not made for one, and take it off again
/// before the widget goes.
pub(super) fn belong_to(popover: &gtk::Popover, parent: &gtk::Widget) {
    popover.set_parent(parent);
    let popover = popover.downgrade();
    parent.connect_destroy(move |_| {
        if let Some(popover) = popover.upgrade().filter(|p| p.parent().is_some()) {
            popover.unparent();
        }
    });
}

/// Open a menu at a right click, a long press or the Menu key (also Shift+F10)
/// on `widget`. `build` gets the place in the widget; without one, a key asked,
/// and it is about what has the focus. `None` or an empty menu opens nothing.
///
/// Whatever is only in this menu cannot be found by everyone: offer the same
/// with [`more_button`] or elsewhere.
pub fn context_menu(
    widget: &impl IsA<gtk::Widget>,
    name: &str,
    build: impl Fn(Option<(f64, f64)>) -> Option<Menu> + 'static,
) {
    let widget = widget.upcast_ref::<gtk::Widget>();
    let (weak, name) = (widget.downgrade(), name.to_owned());
    let open = Rc::new(move |place: Option<(f64, f64)>| {
        let Some(widget) = weak.upgrade() else { return false };
        let Some(menu) = build(place).filter(|m| !m.is_empty()) else { return false };
        let had = widget.root().and_then(|r| r.focus()).map(|f| f.downgrade());
        let popover = menu_popover(&name, menu);
        popover.set_has_arrow(false);
        popover.set_halign(gtk::Align::Start);
        popover.set_position(gtk::PositionType::Bottom);
        popover.set_pointing_to(Some(
            &place.map_or_else(|| focused_part(&widget), |(x, y)| gdk::Rectangle::new(x as i32, y as i32, 1, 1)),
        ));
        popover.set_parent(&widget);
        let gone = widget.connect_destroy(glib::clone!(
            #[weak]
            popover,
            move |_| popover.unparent()
        ));
        let gone = std::cell::Cell::new(Some(gone));
        popover.connect_closed(move |popover| {
            // GTK gives the focus to whatever comes first around `widget`. The
            // chosen entry runs later and may move it on.
            let had = had.as_ref().and_then(|w| w.upgrade()).filter(|w| w.is_mapped());
            if let Some((had, root)) = had.and_then(|w| w.root().map(|root| (w, root))) {
                root.set_focus(Some(&had));
            }
            let (popover, gone) = (popover.clone(), gone.take());
            // The chosen entry runs only after this signal.
            glib::idle_add_local_once(move || {
                let Some(widget) = popover.parent() else { return };
                if let Some(gone) = gone {
                    widget.disconnect(gone);
                }
                popover.unparent();
            });
        });
        popover.popup();
        true
    });

    let click = gtk::GestureClick::builder().button(0).propagation_phase(gtk::PropagationPhase::Capture).build();
    let o = open.clone();
    click.connect_pressed(move |gesture, _, x, y| {
        let wanted = gesture.current_event().is_some_and(|e| e.triggers_context_menu());
        if wanted && o(Some((x, y))) {
            gesture.set_state(gtk::EventSequenceState::Claimed);
        } else if !wanted {
            // The click belongs to whatever is below.
            gesture.set_state(gtk::EventSequenceState::Denied);
        }
    });
    widget.add_controller(click);

    let press =
        gtk::GestureLongPress::builder().touch_only(true).propagation_phase(gtk::PropagationPhase::Capture).build();
    let o = open.clone();
    press.connect_pressed(move |gesture, x, y| {
        if o(Some((x, y))) {
            gesture.set_state(gtk::EventSequenceState::Claimed);
        }
    });
    widget.add_controller(press);

    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, state| {
        let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
        let wanted = key == gdk::Key::Menu || (key == gdk::Key::F10 && shift);
        if wanted && open(None) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
    });
    widget.add_controller(keys);
}

/// The part of `widget` that has the focus.
fn focused_part(widget: &gtk::Widget) -> gdk::Rectangle {
    let focus = widget.root().and_then(|r| r.focus()).filter(|f| f == widget || f.is_ancestor(widget));
    let bounds = focus.and_then(|f| f.compute_bounds(widget));
    match bounds {
        Some(b) => gdk::Rectangle::new(b.x() as i32, b.y() as i32, b.width() as i32, b.height() as i32),
        None => gdk::Rectangle::new(0, 0, widget.width(), widget.height()),
    }
}

/// A flat button with three dots that opens the menu of one thing. Give it the
/// same `build` as [`context_menu`]. An empty menu still opens nothing, so hide
/// the button when there is none.
pub fn more_button(name: &str, tooltip: &str, build: impl Fn() -> Menu + 'static) -> gtk::MenuButton {
    let button = gtk::MenuButton::builder().name(name).icon_name(crate::icons::MORE).tooltip_text(tooltip).build();
    button.add_css_class("flat");
    button.set_valign(gtk::Align::Center);
    button.update_property(&[gtk::accessible::Property::Label(tooltip)]);
    let menu_name = format!("{name}-menu");
    button.set_create_popup_func(move |button| button.set_popover(Some(&menu_popover(&menu_name, build()))));
    button
}
