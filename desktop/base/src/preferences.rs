use adw::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

type Build = Rc<dyn Fn(&adw::PreferencesDialog) -> adw::PreferencesPage>;

/// One page of the Preferences dialog.
#[derive(Clone)]
pub struct PreferencesPage {
    /// `AppMsg::ShowPreferences { page: Some(id) }` opens the dialog here.
    pub id: &'static str,
    /// Pages are sorted by it: General is 0, the areas take 10, 20...
    pub order: u32,
    build: Build,
}

impl PreferencesPage {
    /// `build` runs each time the dialog opens and may keep a component alive
    /// with the page. The dialog is there for subpages and toasts. The page
    /// needs a title and an icon.
    pub fn new(
        id: &'static str,
        order: u32,
        build: impl Fn(&adw::PreferencesDialog) -> adw::PreferencesPage + 'static,
    ) -> Self {
        Self { id, order, build: Rc::new(build) }
    }
}

/// The pages of the one Preferences dialog, contributed by the areas at launch.
#[derive(Clone, Default)]
pub struct Preferences(Rc<RefCell<Vec<PreferencesPage>>>);

impl Preferences {
    pub fn contribute(&self, page: PreferencesPage) {
        let mut pages = self.0.borrow_mut();
        assert!(!pages.iter().any(|p| p.id == page.id), "preferences page {} exists", page.id);
        pages.push(page);
        pages.sort_by_key(|p| p.order);
    }

    /// The dialog with every page, showing `page` (the shell presents it).
    pub fn dialog(&self, page: Option<&str>) -> adw::PreferencesDialog {
        let dialog = adw::PreferencesDialog::builder().search_enabled(true).build();
        for source in self.0.borrow().clone() {
            let built = (source.build)(&dialog);
            built.set_name(Some(source.id));
            dialog.add(&built);
        }
        if let Some(page) = page {
            dialog.set_visible_page_name(page);
        }
        dialog
    }
}
