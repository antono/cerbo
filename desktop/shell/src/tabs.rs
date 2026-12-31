//! The switcher of the right panel. An `AdwToggleGroup`, which is what
//! `AdwInlineViewSwitcher` is made of: that one has no tooltips with hotkeys
//! and no room for the state of the agent.

use crate::Msg;
use adw::prelude::*;
use cerbo_ui::{AgentBadge, AppState, AreaCx, Panel, icons};
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub struct Tabs {
    group: adw::ToggleGroup,
    stack: adw::ViewStack,
    tabs: Vec<Tab>,
    /// Those of the open object.
    shown: RefCell<Vec<Panel>>,
    /// Set while the group follows the state.
    following: Rc<Cell<bool>>,
}

struct Tab {
    panel: Panel,
    /// A new one each time the tab comes: a group does not take back one that
    /// it had before.
    toggle: RefCell<adw::Toggle>,
    content: gtk::Box,
    badge: gtk::Label,
    /// One page per [`AgentBadge`].
    agent: gtk::Stack,
    tooltip: String,
}

/// What a number over a tab says; nothing for 0.
fn count_text(count: usize) -> Option<String> {
    match count {
        0 => None,
        1..=99 => Some(count.to_string()),
        _ => Some("99+".into()),
    }
}

fn agent_name(badge: AgentBadge) -> &'static str {
    match badge {
        AgentBadge::Disconnected => "Agent not connected",
        AgentBadge::Connected => "Agent connected",
        AgentBadge::Working => "Agent working",
        AgentBadge::WaitingForApproval => "Agent waiting for approval",
    }
}

/// The name of a tab with what its badge says.
fn tab_name(panel: Panel, attachments: usize, agent: AgentBadge) -> String {
    match (panel, attachments) {
        (Panel::Agent, _) => agent_name(agent).into(),
        (Panel::Attachments, 1) => "Attachments, 1 attachment".into(),
        (Panel::Attachments, n) if n > 0 => format!("Attachments, {n} attachments"),
        _ => panel.label().into(),
    }
}

/// Where a key goes from the tab at `at`, of `count` tabs.
fn tab_for_key(key: gdk::Key, at: u32, count: u32) -> Option<u32> {
    let last = count.checked_sub(1)?;
    match key {
        gdk::Key::Left => Some(at.checked_sub(1).unwrap_or(last).min(last)),
        gdk::Key::Right => Some(if at >= last { 0 } else { at + 1 }),
        gdk::Key::Home => Some(0),
        gdk::Key::End => Some(last),
        _ => None,
    }
}

/// A sign for each state that differs in more than its colour.
fn agent_signs() -> gtk::Stack {
    let signs = gtk::Stack::builder().name("right-tab-badge-agent").valign(gtk::Align::Center).build();
    signs.set_hhomogeneous(false);
    let dot = |class: &str| {
        let dot = gtk::Box::builder().valign(gtk::Align::Center).css_classes(["agent-dot", class]).build();
        dot.upcast::<gtk::Widget>()
    };
    let asks = gtk::Image::builder().icon_name(icons::WARNING).pixel_size(12).css_classes(["warning"]).build();
    for (badge, sign) in [
        (AgentBadge::Disconnected, dot("hollow")),
        (AgentBadge::Connected, dot("filled")),
        (AgentBadge::Working, adw::Spinner::builder().width_request(12).height_request(12).build().upcast()),
        (AgentBadge::WaitingForApproval, asks.upcast()),
    ] {
        signs.add_named(&sign, Some(&format!("{badge:?}")));
    }
    signs
}

impl Tab {
    fn new(cx: &AreaCx, panel: Panel) -> Self {
        let content =
            gtk::Box::builder().name(format!("right-tab-{}", panel.id())).spacing(3).halign(gtk::Align::Center).build();
        content.append(&gtk::Image::from_icon_name(panel.icon()));
        let badge = gtk::Label::builder()
            .name(format!("right-tab-badge-{}", panel.id()))
            .css_classes(["caption", "numeric"])
            .visible(false)
            .build();
        let agent = agent_signs();
        let sign: Option<&gtk::Widget> = match panel {
            Panel::Attachments => Some(badge.upcast_ref()),
            Panel::Agent => Some(agent.upcast_ref()),
            _ => None,
        };
        if let Some(sign) = sign {
            content.append(sign);
            // A toggle with a child of its own has no room at its sides.
            content.set_margin_start(6);
            content.set_margin_end(6);
        }
        let key = cx.actions.get(&format!("panel.right.{}", panel.id())).and_then(|a| a.hotkey);
        let tooltip = key.map_or(String::new(), |k| format!(" ({})", k.text()));
        Self { panel, toggle: RefCell::default(), content, badge, agent, tooltip }
    }

    fn new_toggle(&self) -> adw::Toggle {
        let toggle = adw::Toggle::builder().name(self.panel.id()).build();
        toggle.set_child(Some(&self.content));
        self.toggle.replace(toggle.clone());
        toggle
    }
}

impl Tabs {
    pub fn new(cx: &AreaCx, stack: adw::ViewStack, input: &relm4::Sender<Msg>) -> Self {
        let group = adw::ToggleGroup::builder().name("right-tabs").halign(gtk::Align::Center).build();
        group.upcast_ref::<gtk::Widget>().update_property(&[gtk::accessible::Property::Label("Right panel")]);
        let tabs =
            Panel::ALL.into_iter().filter(|p| stack.child_by_name(p.id()).is_some()).map(|p| Tab::new(cx, p)).collect();
        let following = Rc::new(Cell::new(false));
        let (follows, input) = (Rc::clone(&following), input.clone());
        group.connect_active_name_notify(move |group| {
            if !follows.get()
                && let Some(panel) = group.active_name().and_then(|n| Panel::from_id(&n))
            {
                input.emit(Msg::PanelChosen(panel));
            }
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = group.downgrade();
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(group) = weak.upgrade().filter(|_| state.is_empty()) else { return glib::Propagation::Proceed };
            let Some(to) = tab_for_key(key, group.active(), group.n_toggles()) else {
                return glib::Propagation::Proceed;
            };
            group.set_active(to);
            group.child_focus(gtk::DirectionType::TabForward);
            glib::Propagation::Stop
        });
        group.add_controller(keys);
        Self { group, stack, tabs, shown: RefCell::default(), following }
    }

    pub fn widget(&self) -> &adw::ToggleGroup {
        &self.group
    }

    pub fn refresh(&self, cx: &AreaCx) {
        let s: std::cell::Ref<'_, AppState> = cx.state.read();
        let (panels, panel, attachments, agent) = (s.panels(), s.panel(), s.attachment_count, s.agent_badge);
        drop(s);
        self.following.set(true);
        if *self.shown.borrow() != panels {
            // Before it goes: what is left of it would keep the content.
            self.tabs.iter().for_each(|t| t.toggle.borrow().set_child(gtk::Widget::NONE));
            self.group.remove_all();
            for tab in self.tabs.iter().filter(|t| panels.contains(&t.panel)) {
                self.group.add(tab.new_toggle());
            }
            self.shown.replace(panels.to_vec());
        }
        if let Some(panel) = panel {
            self.group.set_active_name(Some(panel.id()));
            if self.stack.child_by_name(panel.id()).is_some() {
                self.stack.set_visible_child_name(panel.id());
            }
        }
        self.following.set(false);
        for tab in &self.tabs {
            let name = tab_name(tab.panel, attachments, agent);
            tab.toggle.borrow().set_tooltip(&format!("{name}{}", tab.tooltip));
            tab.content.update_property(&[gtk::accessible::Property::Label(&name)]);
            if let Some(button) = tab.content.parent() {
                button.update_property(&[gtk::accessible::Property::Label(&name)]);
            }
            match tab.panel {
                Panel::Attachments => {
                    let text = count_text(attachments);
                    tab.badge.set_visible(text.is_some());
                    tab.badge.set_label(text.as_deref().unwrap_or(""));
                }
                Panel::Agent => tab.agent.set_visible_child_name(&format!("{agent:?}")),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_is_capped_and_none_is_not_shown() {
        assert_eq!(count_text(0), None);
        assert_eq!(count_text(99).as_deref(), Some("99"));
        assert_eq!(count_text(137).as_deref(), Some("99+"));
    }

    #[test]
    fn keys_walk_the_tabs_and_wrap() {
        let to = |key, at| tab_for_key(key, at, 5);
        assert_eq!((to(gdk::Key::Right, 0), to(gdk::Key::Right, 4)), (Some(1), Some(0)));
        assert_eq!((to(gdk::Key::Left, 0), to(gdk::Key::Left, 3)), (Some(4), Some(2)));
        assert_eq!((to(gdk::Key::Home, 3), to(gdk::Key::End, 0)), (Some(0), Some(4)));
        assert_eq!(to(gdk::Key::Down, 0), None);
        assert_eq!(tab_for_key(gdk::Key::Right, 0, 0), None);
    }

    #[test]
    fn a_tab_is_named_with_what_its_badge_says() {
        let name = |p, n| tab_name(p, n, AgentBadge::Working);
        assert_eq!(name(Panel::Attachments, 137), "Attachments, 137 attachments");
        assert_eq!(name(Panel::Attachments, 1), "Attachments, 1 attachment");
        assert_eq!(name(Panel::Attachments, 0), "Attachments");
        assert_eq!(name(Panel::Links, 137), "Links");
        assert_eq!(name(Panel::Agent, 0), "Agent working");
        assert_eq!(tab_name(Panel::Agent, 0, AgentBadge::WaitingForApproval), "Agent waiting for approval");
    }
}
