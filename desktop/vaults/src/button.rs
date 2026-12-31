//! The button above the tree that names the open vault.

use cerbo_ui::widgets::keep_with;
use cerbo_ui::{AppMsg, AreaCx, Change, News, icons};
use gtk::pango;
use gtk::prelude::*;

pub fn build(cx: &AreaCx) -> gtk::Button {
    let icon = gtk::Image::from_icon_name(icons::VAULT);
    icon.set_accessible_role(gtk::AccessibleRole::Presentation);
    let label = gtk::Label::builder().name("toolbar-vault-name").ellipsize(pango::EllipsizeMode::End).build();
    label.add_css_class("heading");
    let arrow = gtk::Image::from_icon_name(icons::DOWN);
    arrow.set_accessible_role(gtk::AccessibleRole::Presentation);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&icon);
    content.append(&label);
    content.append(&arrow);
    let button = gtk::Button::builder().name("toolbar-vault").child(&content).build();
    button.add_css_class("flat");

    let app = cx.clone();
    button.connect_clicked(move |_| {
        let none = app.state.read().vaults.is_empty();
        app.send(if none { AppMsg::AddVault } else { AppMsg::ToggleVaultSelector });
    });
    let (app, weak) = (cx.clone(), button.downgrade());
    let refresh = move || {
        let Some(button) = weak.upgrade() else { return };
        let (text, path) = {
            let state = app.state.read();
            match state.vault() {
                Some(vault) => (vault.name.clone(), Some(vault.path.display().to_string())),
                None if state.vaults.is_empty() => ("Add Vault".into(), None),
                None => ("Choose…".into(), None),
            }
        };
        arrow.set_visible(text != "Add Vault" || path.is_some());
        label.set_label(&text);
        let hotkey = app.actions.get("vault.switch").map(|a| app.with_env(|e| a.tooltip(e)));
        let tooltip = path.into_iter().chain(hotkey).collect::<Vec<_>>().join("\n");
        button.set_tooltip_text(Some(&tooltip));
    };
    refresh();
    let news = cx.events.subscribe(move |news| {
        if let News::State(Change::Vault | Change::Vaults) = news {
            refresh();
        }
    });
    keep_with(&button, news);
    button.update_property(&[gtk::accessible::Property::Description("Switch to another vault, or add one")]);
    button
}
