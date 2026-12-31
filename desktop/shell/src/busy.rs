//! "Opening Vault…" over the main area, for what takes longer than a moment.

use adw::prelude::*;
use gtk::glib;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// Most vaults open faster; a flash of a spinner is worse than none.
const PATIENCE: Duration = Duration::from_millis(300);

#[derive(Clone)]
pub struct Busy {
    page: adw::StatusPage,
    timer: Rc<RefCell<Option<glib::SourceId>>>,
}

impl Busy {
    pub fn new() -> Self {
        let page = adw::StatusPage::builder().name("busy").css_classes(["busy"]).visible(false).build();
        page.set_paintable(Some(&adw::SpinnerPaintable::new(Some(&page))));
        Self { page, timer: Rc::default() }
    }

    pub fn widget(&self) -> &adw::StatusPage {
        &self.page
    }

    pub fn show(&self, what: Option<&str>) {
        let Some(what) = what else {
            if let Some(timer) = self.timer.take() {
                timer.remove();
            }
            return self.page.set_visible(false);
        };
        self.page.set_title(what);
        if self.page.is_visible() || self.timer.borrow().is_some() {
            return;
        }
        let (page, timer) = (self.page.clone(), Rc::downgrade(&self.timer));
        let id = glib::timeout_add_local_once(PATIENCE, move || {
            if let Some(timer) = timer.upgrade() {
                timer.take();
            }
            page.set_visible(true);
        });
        self.timer.replace(Some(id));
    }
}
