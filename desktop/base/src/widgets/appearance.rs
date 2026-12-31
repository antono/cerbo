//! Style and zoom of the interface, for Preferences.

use super::{icon_button, keep_with};
use crate::{AppMsg, AreaCx, Change, News, Theme, icons, scale};
use adw::prelude::*;

const THEMES: [(Theme, &str); 3] = [(Theme::System, "Follow System"), (Theme::Light, "Light"), (Theme::Dark, "Dark")];

/// A group with the style (follow the system, light, dark) and the zoom of the
/// whole interface. Both send messages to the shell, which applies and saves
/// them, and follow the state when it changes elsewhere.
pub fn appearance_group(cx: &AreaCx) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title("Appearance").build();
    group.add(&style_row(cx));
    group.add(&zoom_row(cx));
    group
}

fn style_row(cx: &AreaCx) -> adw::ComboRow {
    let row = adw::ComboRow::builder()
        .name("preferences-style")
        .title("Style")
        .model(&gtk::StringList::new(&THEMES.map(|(_, label)| label)))
        .build();
    let place = |cx: &AreaCx| {
        let now = cx.state.read().theme;
        THEMES.iter().position(|(t, _)| *t == now).unwrap_or(0) as u32
    };
    row.set_selected(place(cx));
    let c = cx.clone();
    row.connect_selected_notify(move |row| {
        let chosen = THEMES.get(row.selected() as usize).map(|(t, _)| *t);
        let now = c.state.read().theme;
        if let Some(theme) = chosen.filter(|t| *t != now) {
            c.send(AppMsg::SetTheme(theme));
        }
    });
    let (weak, c) = (row.downgrade(), cx.clone());
    let news = cx.events.subscribe(move |news| {
        if let (News::State(Change::Theme), Some(row)) = (news, weak.upgrade()) {
            row.set_selected(place(&c));
        }
    });
    keep_with(&row, news);
    row
}

fn zoom_row(cx: &AreaCx) -> adw::ActionRow {
    let row =
        adw::ActionRow::builder().name("preferences-zoom").title("Zoom").subtitle("Size of text and controls").build();
    let button = |name, icon, tooltip, msg: AppMsg| {
        let button = icon_button(name, icon, tooltip);
        button.set_valign(gtk::Align::Center);
        let c = cx.clone();
        button.connect_clicked(move |_| c.send(msg.clone()));
        row.add_suffix(&button);
        button
    };
    let smaller = button("preferences-zoom-out", icons::REMOVE, "Zoom Out", AppMsg::ZoomOut);
    let percent = gtk::Button::builder()
        .name("preferences-zoom-reset")
        .tooltip_text("Reset Zoom")
        .valign(gtk::Align::Center)
        .build();
    percent.add_css_class("flat");
    percent.add_css_class("numeric");
    let c = cx.clone();
    percent.connect_clicked(move |_| c.send(AppMsg::SetZoom(1.0)));
    row.add_suffix(&percent);
    let larger = button("preferences-zoom-in", icons::ADD, "Zoom In", AppMsg::ZoomIn);
    let c = cx.clone();
    let refresh = move || {
        let zoom = c.scale.zoom();
        percent.set_label(&scale::percent(zoom));
        smaller.set_sensitive(scale::zoom_out(zoom) < zoom);
        larger.set_sensitive(scale::zoom_in(zoom) > zoom);
    };
    refresh();
    let news = cx.events.subscribe(move |news| {
        if matches!(news, News::State(Change::Zoom)) {
            refresh();
        }
    });
    keep_with(&row, news);
    row
}
