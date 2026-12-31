use adw::prelude::*;
use cerbo_ui::{AppMsg, AreaCx, Notification};
use gtk::{gio, glib};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const ACTION: &str = "notification";

/// Messages of the desktop. A click comes back as the application's action
/// with the notification's id.
pub struct Notifications {
    app: gio::Application,
    clicked: Rc<RefCell<HashMap<String, AppMsg>>>,
}

impl Notifications {
    pub fn new(cx: &AreaCx) -> Self {
        let app = relm4::main_application();
        let clicked: Rc<RefCell<HashMap<String, AppMsg>>> = Rc::default();
        let action = gio::SimpleAction::new(ACTION, Some(glib::VariantTy::STRING));
        let (cx, map) = (cx.clone(), Rc::clone(&clicked));
        action.connect_activate(move |_, id| {
            cx.send(AppMsg::RaiseWindow);
            let msg = id.and_then(|id| id.str()).and_then(|id| map.borrow_mut().remove(id));
            if let Some(msg) = msg {
                cx.send(msg);
            }
        });
        app.add_action(&action);
        Self { app: app.upcast(), clicked }
    }

    pub fn show(&self, n: Notification) {
        let shown = gio::Notification::new(&n.title);
        shown.set_body(Some(&n.body));
        shown.set_default_action_and_target_value(&format!("app.{ACTION}"), Some(&n.id.to_variant()));
        self.clicked.borrow_mut().insert(n.id.clone(), *n.clicked);
        self.app.send_notification(Some(&n.id), &shown);
    }

    pub fn withdraw(&self, id: &str) {
        self.clicked.borrow_mut().remove(id);
        self.app.withdraw_notification(id);
    }
}
