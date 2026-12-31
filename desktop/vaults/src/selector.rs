//! The Switch Vault dialog: every vault with its folder, to open or take off
//! the list.

use crate::names::split_path;
use adw::prelude::*;
use cerbo_core::vault::Vault;
use cerbo_ui::widgets::{icon_button, keep_with};
use cerbo_ui::{AppMsg, AreaCx, Change, News, icons};
use gtk::{gdk, glib, pango};
use std::cell::RefCell;
use std::rc::Rc;

pub const NAME: &str = "vault-selector-dialog";

/// A folder name of more characters than this may be cut, too.
const LONG_NAME: usize = 32;

struct Selector {
    cx: AreaCx,
    dialog: glib::WeakRef<adw::Dialog>,
    list: gtk::ListBox,
    empty: adw::StatusPage,
    /// What the list shows, in its order.
    vaults: RefCell<Vec<Vault>>,
    show_folder: adw::ButtonRow,
    remove_missing: adw::ButtonRow,
}

/// Show it, or close it when it is open. Other dialogs close first.
pub fn toggle(cx: &AreaCx) {
    if cx.dialogs.close(NAME) || !cx.dialogs.close_all() {
        return;
    }
    // Folders come and go while nobody looks.
    cx.send(AppMsg::ReloadVaults);

    let list = gtk::ListBox::builder().name("vault-list").selection_mode(gtk::SelectionMode::None).build();
    list.add_css_class("boxed-list");
    list.update_property(&[gtk::accessible::Property::Label("Vaults")]);
    let empty = adw::StatusPage::builder()
        .name("vault-selector-empty")
        .title("No Vaults Yet")
        .description("A vault is a folder with your notes.")
        .build();
    empty.add_css_class("compact");

    let actions = adw::PreferencesGroup::new();
    let button = |name: &str, title: &str, icon: &str| {
        let row = adw::ButtonRow::builder().name(name).title(title).start_icon_name(icon).use_underline(true).build();
        actions.add(&row);
        row
    };
    let new = button("vault-selector-new", "_New Vault…", icons::NEW_FOLDER);
    let add = button("vault-selector-add", "_Add Vault…", icons::ADD);
    let clone = button("vault-selector-clone", "Add Vault From _Git…", icons::GIT);
    let show_folder = button("vault-selector-show-folder", "Show _Folder", icons::FOLDER_OPEN);
    let remove_missing = button("vault-selector-remove-missing", "", icons::TAKE_OFF);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.append(&list);
    content.append(&empty);
    content.append(&actions);
    let clamp = adw::Clamp::builder().maximum_size(600).child(&content).build();
    for set in [
        gtk::prelude::WidgetExt::set_margin_top,
        gtk::prelude::WidgetExt::set_margin_bottom,
        gtk::prelude::WidgetExt::set_margin_start,
        gtk::prelude::WidgetExt::set_margin_end,
    ] {
        set(&clamp, 12);
    }
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .child(&clamp)
        .build();
    let view = adw::ToolbarView::builder().content(&scroller).build();
    view.add_top_bar(&adw::HeaderBar::new());
    let dialog = adw::Dialog::builder().title("Switch Vault").content_width(480).child(&view).build();

    // The dialog also covers what is around its content.
    let beside = gtk::GestureClick::new();
    let (weak, content) = (dialog.downgrade(), view.downgrade());
    beside.connect_released(move |_, _, x, y| {
        let (Some(dialog), Some(content)) = (weak.upgrade(), content.upgrade()) else { return };
        let point = gtk::graphene::Point::new(x as f32, y as f32);
        if content.compute_bounds(&dialog).is_some_and(|b| !b.contains_point(&point)) {
            dialog.close();
        }
    });
    dialog.add_controller(beside);
    // The app's hotkeys rest while a dialog is open, but this one is a toggle.
    let again = gtk::ShortcutController::new();
    let close =
        gtk::CallbackAction::new(|dialog, _| dialog.downcast_ref::<adw::Dialog>().is_some_and(|d| d.close()).into());
    again.add_shortcut(gtk::Shortcut::new(gtk::ShortcutTrigger::parse_string("<Control>o"), Some(close)));
    dialog.add_controller(again);

    let me = Rc::new(Selector {
        cx: cx.clone(),
        dialog: dialog.downgrade(),
        list,
        empty,
        vaults: RefCell::default(),
        show_folder,
        remove_missing,
    });
    me.fill();
    for (row, msg) in [(&new, AppMsg::NewVault), (&add, AppMsg::AddVault), (&clone, AppMsg::CloneVault)] {
        let weak = Rc::downgrade(&me);
        row.connect_activated(move |_| {
            if let Some(me) = weak.upgrade() {
                me.leave_for(msg.clone());
            }
        });
    }
    let weak = Rc::downgrade(&me);
    me.show_folder.connect_activated(move |_| {
        if let Some(me) = weak.upgrade() {
            me.leave_for(AppMsg::ShowVaultFolder { vault: None });
        }
    });
    let weak = Rc::downgrade(&me);
    me.remove_missing.connect_activated(move |_| {
        if let Some(me) = weak.upgrade() {
            let vaults = me.missing();
            me.cx.send(AppMsg::AskRemoveVaults { vaults });
        }
    });
    let weak = Rc::downgrade(&me);
    me.list.connect_row_activated(move |_, row| {
        if let Some(me) = weak.upgrade() {
            me.pick(row.index());
        }
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(&me);
    keys.connect_key_pressed(move |_, key, _, state| {
        let plain = !state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK);
        let handled = plain && weak.upgrade().is_some_and(|me| me.key(key));
        if handled { glib::Propagation::Stop } else { glib::Propagation::Proceed }
    });
    me.list.add_controller(keys);
    let weak = Rc::downgrade(&me);
    let news = cx.events.subscribe(move |news| {
        if let (News::State(Change::Vault | Change::Vaults), Some(me)) = (news, weak.upgrade()) {
            me.fill();
        }
    });
    match me.start_row() {
        Some(row) => dialog.set_focus(Some(&row)),
        None => dialog.set_focus(Some(&add)),
    }
    keep_with(&me.list.clone(), (news, me));
    cx.dialogs.present(NAME, &dialog);
}

impl Selector {
    /// Close, then do something that opens a dialog of its own.
    fn leave_for(&self, msg: AppMsg) {
        if let Some(dialog) = self.dialog.upgrade() {
            dialog.close();
        }
        self.cx.send(msg);
    }

    fn missing(&self) -> Vec<String> {
        self.cx.state.read().missing_vaults.clone()
    }

    fn fill(&self) {
        let focused = self.focused().map(|row| row.index());
        let (vaults, missing, open) = {
            let state = self.cx.state.read();
            (state.vaults.clone(), state.missing_vaults.clone(), state.vault.clone())
        };
        self.list.remove_all();
        for vault in &vaults {
            let is_open = open.as_ref() == Some(&vault.id);
            self.list.append(&self.row(vault, is_open, missing.contains(&vault.id)));
        }
        self.list.set_visible(!vaults.is_empty());
        self.empty.set_visible(vaults.is_empty());
        self.show_folder.set_visible(open.is_some());
        self.remove_missing.set_visible(!missing.is_empty());
        self.remove_missing.set_title(&format!("_Remove Missing ({})", missing.len()));
        let last = vaults.len().saturating_sub(1) as i32;
        self.vaults.replace(vaults);
        // The row with the focus went with the others.
        if let Some(row) = focused.and_then(|index| self.list.row_at_index(index.min(last))) {
            row.grab_focus();
        }
    }

    fn row(&self, vault: &Vault, open: bool, missing: bool) -> gtk::ListBoxRow {
        let name = gtk::Label::builder().label(&vault.name).xalign(0.0).ellipsize(pango::EllipsizeMode::End).build();
        let path = vault.path.display().to_string();
        let (head, tail) = split_path(&path);
        let place = gtk::Box::builder().name("vault-row-path").build();
        let head = gtk::Label::builder().label(head).ellipsize(pango::EllipsizeMode::End).build();
        // The folder's own name stays whole for as long as there is room for it.
        let long = tail.chars().count() > LONG_NAME;
        let cut = if long { pango::EllipsizeMode::Middle } else { pango::EllipsizeMode::None };
        let tail = gtk::Label::builder().label(tail).ellipsize(cut).build();
        for part in [&head, &tail] {
            part.add_css_class("caption");
            part.add_css_class("dimmed");
            place.append(part);
        }
        let texts = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        texts.append(&name);
        texts.append(&place);
        if missing {
            let mark = gtk::Label::builder().name("vault-missing").label("Folder missing").xalign(0.0).build();
            mark.add_css_class("caption");
            mark.add_css_class("warning");
            texts.append(&mark);
            // Three lines fill the row's least height.
            texts.set_margin_top(6);
            texts.set_margin_bottom(6);
        }

        let content = gtk::Box::builder().spacing(12).build();
        content.add_css_class("header");
        content.append(&gtk::Image::from_icon_name(icons::VAULT));
        content.append(&texts);
        if open {
            let check = gtk::Image::from_icon_name(icons::CHECK);
            check.set_widget_name("vault-open");
            content.append(&check);
        }
        let remove = icon_button("vault-remove", icons::TAKE_OFF, "Remove From List…");
        remove.set_valign(gtk::Align::Center);
        let (cx, id) = (self.cx.clone(), vault.id.clone());
        remove.connect_clicked(move |_| cx.send(AppMsg::AskRemoveVaults { vaults: vec![id.clone()] }));
        content.append(&remove);

        let row = gtk::ListBoxRow::builder().name("vault-row").child(&content).tooltip_text(&path).build();
        let mut label = format!("{}, {path}", vault.name);
        if open {
            label.push_str(", open");
        }
        if missing {
            label.push_str(", folder missing");
        }
        row.update_property(&[gtk::accessible::Property::Label(&label)]);
        row
    }

    /// The open vault's row, else the first.
    fn start_row(&self) -> Option<gtk::ListBoxRow> {
        let open = self.cx.state.read().vault.clone();
        let index = self.vaults.borrow().iter().position(|v| Some(&v.id) == open.as_ref()).unwrap_or(0);
        self.list.row_at_index(index as i32)
    }

    fn focused(&self) -> Option<gtk::ListBoxRow> {
        let focus = self.list.root()?.focus()?;
        let row = focus.ancestor(gtk::ListBoxRow::static_type())?.downcast::<gtk::ListBoxRow>().ok()?;
        (row.parent().as_ref() == Some(self.list.upcast_ref())).then_some(row)
    }

    fn pick(&self, index: i32) {
        let Some(vault) = self.vaults.borrow().get(index as usize).map(|v| v.id.clone()) else { return };
        if self.missing().contains(&vault) {
            return self.cx.send(AppMsg::AskRemoveVaults { vaults: vec![vault] });
        }
        if let Some(dialog) = self.dialog.upgrade() {
            dialog.close();
        }
        if self.cx.state.read().vault.as_ref() != Some(&vault) {
            self.cx.send(AppMsg::OpenVault { vault });
        }
    }

    fn key(&self, key: gdk::Key) -> bool {
        let Some(row) = self.focused() else { return false };
        let (at, count) = (row.index(), self.vaults.borrow().len() as i32);
        let to = match key {
            gdk::Key::Down | gdk::Key::j => (at + 1) % count,
            gdk::Key::Up | gdk::Key::k => (at + count - 1) % count,
            gdk::Key::Home => 0,
            gdk::Key::End => count - 1,
            gdk::Key::Delete => {
                let vault = self.vaults.borrow().get(at as usize).map(|v| v.id.clone());
                self.cx.send(AppMsg::AskRemoveVaults { vaults: vault.into_iter().collect() });
                return true;
            }
            _ => return false,
        };
        if let Some(row) = self.list.row_at_index(to) {
            row.grab_focus();
        }
        true
    }
}
