//! Temporary objects: what an agent made outside the vault to show an answer.
//! A section above the tree, and a bar over the one that is open.

use crate::text::{quoted, temporary_heading};
use cerbo_core::object::ObjectEntry;
use cerbo_ui::widgets::{Menu, MenuEntry, context_menu, more_button};
use cerbo_ui::{AppMsg, AreaCx, Change, News, icons, widgets};
use gtk::prelude::*;
use std::cell::RefCell;

/// The rows it shows before it scrolls: many reports must not push the tree
/// out of the sidebar.
const MOST_HEIGHT: i32 = 180;

pub struct Section {
    pub root: gtk::Box,
    cx: AreaCx,
    rows: gtk::ListBox,
    /// What the rows show now.
    objects: RefCell<Vec<ObjectEntry>>,
}

fn menu(cx: &AreaCx, uuid: &str) -> Menu {
    let entry = |label: &str, msg: AppMsg| {
        let cx = cx.clone();
        MenuEntry::new(label, move || cx.send(msg.clone()))
    };
    let uuid = || uuid.to_owned();
    Menu::new()
        .section([entry("_Open", AppMsg::open(uuid())), entry("_Save to Vault", AppMsg::SaveTemporary { uuid: uuid() })])
        .section([entry("_Discard…", AppMsg::AskDiscardTemporary { uuid: uuid() })])
}

impl Section {
    pub fn new(cx: &AreaCx) -> Self {
        let rows = gtk::ListBox::builder()
            .name("temporary-rows")
            .css_classes(["navigation-sidebar"])
            .selection_mode(gtk::SelectionMode::Single)
            .activate_on_single_click(true)
            .build();
        let c = cx.clone();
        rows.connect_row_activated(move |_, row| {
            if let Some(uuid) = row.widget_name().strip_prefix("temporary-row-") {
                c.send(AppMsg::open(uuid));
                c.send(AppMsg::CloseDrawers);
            }
        });
        let heading = gtk::Label::builder().label("Temporary").xalign(0.0).css_classes(["heading"]).build();
        heading.set_tooltip_text(Some("Not in the vault; deleted when Cerbo closes"));
        rows.update_relation(&[gtk::accessible::Relation::LabelledBy(&[heading.upcast_ref()])]);
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(MOST_HEIGHT)
            .child(&rows)
            .build();
        let root = gtk::Box::builder()
            .name("temporary-section")
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["temporary", "tree-temporary"])
            .visible(false)
            .build();
        root.append(&heading);
        root.append(&scrolled);
        Self { root, cx: cx.clone(), rows, objects: RefCell::default() }
    }

    /// Oldest first, as the daemon lists them.
    pub fn show(&self, objects: &[ObjectEntry], open: Option<&str>) {
        if *self.objects.borrow() != objects {
            self.objects.replace(objects.to_vec());
            self.rows.remove_all();
            for object in objects {
                self.rows.append(&self.row(object));
            }
        }
        self.root.set_visible(!objects.is_empty());
        let at = objects.iter().position(|o| Some(o.uuid.as_str()) == open);
        self.rows.select_row(at.and_then(|i| self.rows.row_at_index(i as i32)).as_ref());
    }

    fn row(&self, object: &ObjectEntry) -> gtk::ListBoxRow {
        let content = gtk::Box::builder().spacing(6).build();
        content.append(&gtk::Image::from_icon_name(icons::of_object(object.object_type, None)));
        let title = gtk::Label::builder()
            .label(&object.title)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        content.append(&title);
        let (cx, uuid) = (self.cx.clone(), object.uuid.clone());
        let more = more_button(&format!("temporary-more-{uuid}"), &format!("Actions for {}", object.title), move || {
            menu(&cx, &uuid)
        });
        content.append(&more);
        let row = gtk::ListBoxRow::builder()
            .name(format!("temporary-row-{}", object.uuid))
            .child(&content)
            .tooltip_text(&object.title)
            .build();
        let (cx, uuid) = (self.cx.clone(), object.uuid.clone());
        context_menu(&row, "temporary-menu", move |_| Some(menu(&cx, &uuid)));
        row
    }
}

/// The bar over an open temporary object. An `AdwBanner` has only one button,
/// and this needs both ways out.
pub fn bar(cx: &AreaCx) -> gtk::Widget {
    let title = gtk::Label::builder().name("temporary-title").xalign(0.0).css_classes(["heading"]).wrap(true).build();
    let note = gtk::Label::builder()
        .label("It is not in your vault and is deleted when Cerbo closes.")
        .xalign(0.0)
        .wrap(true)
        .natural_wrap_mode(gtk::NaturalWrapMode::None)
        .css_classes(["caption"])
        .build();
    let text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::Center).build();
    text.append(&title);
    text.append(&note);
    let save = gtk::Button::builder().name("temporary-save").label("_Save to Vault").use_underline(true).build();
    let discard = gtk::Button::builder().name("temporary-discard").label("_Discard…").use_underline(true).build();
    let buttons = gtk::Box::builder().spacing(6).valign(gtk::Align::Center).build();
    buttons.append(&save);
    buttons.append(&discard);
    // Side by side where there is room, below each other on a phone.
    let whole = adw::WrapBox::builder()
        .name("temporary-bar")
        .child_spacing(12)
        .line_spacing(6)
        .justify(adw::JustifyMode::Spread)
        .css_classes(["temporary", "tree-temporary-bar"])
        .visible(false)
        .build();
    whole.append(&text);
    whole.append(&buttons);

    for (button, save) in [(&save, true), (&discard, false)] {
        let cx = cx.clone();
        button.connect_clicked(move |_| {
            let Some(uuid) = cx.state.read().open_uuid().map(str::to_owned) else { return };
            cx.send(if save { AppMsg::SaveTemporary { uuid } } else { AppMsg::AskDiscardTemporary { uuid } });
        });
    }
    let (c, bar) = (cx.clone(), whole.downgrade());
    let news = cx.events.subscribe(move |news| {
        let News::State(Change::Main | Change::Lists | Change::Vault) = news else { return };
        let Some(bar) = bar.upgrade() else { return };
        let open = {
            let state = c.state.read();
            let covered = state.diff.is_some() || state.overlay.is_some();
            let open = state.shown.as_ref().filter(|s| s.temporary && !covered);
            open.and_then(|s| state.object(&s.uuid)).cloned()
        };
        if let Some(object) = &open {
            title.set_label(&temporary_heading(object.object_type));
            title.set_tooltip_text(Some(&quoted(&object.title)));
        }
        bar.set_visible(open.is_some());
    });
    widgets::keep_with(&whole, news);
    whole.upcast()
}
