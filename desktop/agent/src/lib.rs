//! The agent panel, approvals and Agilo.

mod logic;
mod panel;
mod store;
mod ui;

use cerbo_ui::{Area, AreaCx, AreaId, Panel as Tab, Slot};
use panel::{Init, Msg, Panel};
use relm4::{Component, ComponentController};

/// Build the area's widgets. The app calls it once, at start.
pub fn launch(cx: AreaCx) -> Area {
    cerbo_ui::style::add(include_str!("style.css"));
    let banner = adw::Banner::builder()
        .name("agent-banner")
        .title("The Cerbo daemon is not reachable")
        .button_label("Retry")
        .build();
    let panel = Panel::builder().launch(Init { cx, banner: banner.clone() }).detach();
    let root = panel.widget().clone();
    let inbox = panel.sender().clone();
    Area::new(AreaId::Agent, move |msg| inbox.emit(Msg::App(msg)))
        .part(Slot::Panel(Tab::Agent), &root)
        .part(Slot::Banner, &banner)
        .keep(panel)
}
