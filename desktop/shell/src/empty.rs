//! What the main area shows with nothing open.

use adw::prelude::*;
use cerbo_ui::{AreaCx, Change, News, actions, icons, widgets};

pub fn empty_view(cx: &AreaCx) -> adw::StatusPage {
    let page = adw::StatusPage::builder().name("area-shell-empty").build();
    let buttons =
        gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).halign(gtk::Align::Center).build();
    for (name, label, action) in [
        ("empty-choose-vault", "Choose Vault…", "vault.switch"),
        ("empty-new-vault", "New Vault…", "vault.new"),
        ("empty-add-vault", "Add Vault…", "vault.add"),
        ("empty-clone-vault", "Add Vault From Git…", "vault.clone"),
    ] {
        let button = gtk::Button::builder().name(name).label(label).css_classes(["pill"]).build();
        button.set_action_name(Some(&actions::action_name(action)));
        buttons.append(&button);
    }
    page.set_child(Some(&buttons));

    let (weak, state) = (page.downgrade(), cx.state.clone());
    let refresh = move || {
        let Some(page) = weak.upgrade() else { return };
        let (vault, known) = {
            let state = state.read();
            (state.vault().is_some(), !state.vaults.is_empty())
        };
        let (title, text, icon) = if vault {
            ("Nothing Open", "Choose something in the sidebar, or create a new note.", icons::NOTE)
        } else if known {
            ("No Vault Open", "Choose one of your vaults, or add another one.", cerbo_ui::APP_ID)
        } else {
            ("Welcome to Cerbo", "A vault is a folder with your notes. Add one to begin.", cerbo_ui::APP_ID)
        };
        page.set_title(title);
        page.set_description(Some(text));
        page.set_icon_name(Some(icon));
        buttons.set_visible(!vault);
        // The first that is there is the suggested one.
        let choose = buttons.first_child();
        let new = choose.as_ref().and_then(|c| c.next_sibling());
        if let (Some(choose), Some(new)) = (choose, new) {
            choose.set_visible(known);
            let (first, second) = if known { (choose, new) } else { (new, choose) };
            first.add_css_class("suggested-action");
            second.remove_css_class("suggested-action");
        }
    };
    refresh();
    let news = cx.events.subscribe(move |news| {
        if let News::State(Change::Vault | Change::Vaults) = news {
            refresh();
        }
    });
    widgets::keep_with(&page, news);
    page
}
