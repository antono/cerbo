//! The row under the tree: what git has to say, and the way to the history.

use super::Git;
use super::status::{Indicator, indicator};
use cerbo_ui::widgets::keep_with;
use cerbo_ui::{AppMsg, Change, News, Overlay, icons};
use gtk::accessible::Property;
use gtk::prelude::*;

pub(super) fn build(git: &Git) -> gtk::Widget {
    let cx = git.cx();
    let label = |name: &str| gtk::Label::builder().name(name).css_classes(["numeric"]).visible(false).build();
    let (count, ahead, behind) = (label("git-status-count"), label("git-status-ahead"), label("git-status-behind"));
    let content = gtk::Box::builder().spacing(6).build();
    content.append(&gtk::Image::from_icon_name(icons::GIT));
    for part in [&count, &ahead, &behind] {
        content.append(part);
    }
    let status = gtk::Button::builder().name("git-status").child(&content).css_classes(["flat"]).build();
    let history = gtk::ToggleButton::builder()
        .name("vault-history-button")
        .icon_name(icons::PANEL_HISTORY)
        .tooltip_text("Vault History")
        .css_classes(["flat"])
        .build();
    history.update_property(&[Property::Label("Vault History")]);
    let root = gtk::Box::builder().name("git-indicator").spacing(6).css_classes(["toolbar"]).visible(false).build();
    root.append(&status);
    root.append(&gtk::Box::builder().hexpand(true).build());
    root.append(&history);

    let sender = cx.clone();
    status.connect_clicked(move |_| sender.send(AppMsg::ToggleCommit));
    let sender = cx.clone();
    history.connect_clicked(move |_| sender.send(AppMsg::ToggleOverlay(Overlay::History)));

    let show = {
        let (git, root, status, history) = (git.downgrade(), root.downgrade(), status.downgrade(), history.downgrade());
        move || {
            let (Some(git), Some(root)) = (git.upgrade(), root.upgrade()) else { return };
            let (Some(status), Some(history)) = (status.upgrade(), history.upgrade()) else { return };
            history.set_active(git.cx().state.read().overlay == Some(Overlay::History));
            let known = git.status();
            root.set_visible(known.is_some());
            let Some(known) = known else { return };
            let Indicator { count: changes, ahead: up, behind: down, pending, words } =
                indicator(&known, chrono::Utc::now());
            let set = |label: &gtk::Label, text: Option<String>| {
                label.set_visible(text.is_some());
                label.set_label(text.as_deref().unwrap_or_default());
            };
            set(&count, (changes > 0).then(|| changes.to_string()));
            set(&ahead, up);
            set(&behind, down);
            for label in [&ahead, &behind] {
                if pending { label.add_css_class("accent") } else { label.remove_css_class("accent") }
            }
            status.set_tooltip_text(Some(&words));
            status.update_property(&[Property::Label(&words)]);
        }
    };
    show();
    keep_with(
        &root,
        cx.events.subscribe(move |news| {
            if matches!(news, News::State(Change::Git | Change::Vault | Change::Main)) {
                show();
            }
        }),
    );
    root.upcast()
}
