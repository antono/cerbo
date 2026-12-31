//! The vault's trash: the button at the end of the sidebar, and the view of
//! what is in it.

use crate::text;
use adw::prelude::*;
use cerbo_services::local::TrashEntry;
use cerbo_services::{ServiceError, ServiceResult};
use cerbo_ui::widgets::icon_button;
use cerbo_ui::{AppMsg, AreaCx, Change, GitState, MainView, News, Overlay, Question, Subscription, icons};
use gtk::glib;
use relm4::{Component, ComponentParts, ComponentSender};
use std::collections::HashSet;
use std::time::Duration;

/// Rows made at once; more on request, so that a trash of thousands opens.
const PAGE: usize = 137;
/// Changes that follow each other are one reading.
const PAUSE: Duration = Duration::from_millis(300);

#[derive(Debug)]
pub enum Msg {
    State(Change),
    /// The window came to the front: another program may have deleted.
    Focused,
    /// The pause is over.
    Read(u32),
    Listed(ServiceResult<Vec<TrashEntry>>),
    Restore(String),
    Restored(ServiceResult<String>),
    AskEmpty,
    /// The question was answered with yes.
    Empty,
    Emptied(ServiceResult<usize>),
    More,
}

pub struct Trash {
    cx: AreaCx,
    input: relm4::Sender<Msg>,
    button: gtk::Button,
    /// In the header bar, which also has the title.
    close: gtk::Button,
    count: gtk::Label,
    list: gtk::ListBox,
    pages: gtk::Stack,
    more: gtk::Button,
    empty: gtk::Button,
    error: adw::Banner,

    entries: Vec<TrashEntry>,
    shown: usize,
    /// The entry that is being restored.
    restoring: Option<String>,
    emptying: bool,
    reading: bool,
    /// Asked for while one was running.
    again: bool,
    /// The newest pause; older ones end without effect.
    pause: u32,
    head: Option<String>,
    _news: Subscription,
}

impl Component for Trash {
    type Init = AreaCx;
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    type Root = gtk::Box;
    type Widgets = ();

    fn init_root() -> gtk::Box {
        gtk::Box::builder().name("trash-view").orientation(gtk::Orientation::Vertical).build()
    }

    fn init(cx: AreaCx, root: gtk::Box, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let input = sender.input_sender().clone();

        let count = gtk::Label::builder().name("trash-count").css_classes(["caption", "numeric", "dimmed"]).build();
        let inside = gtk::Box::builder().spacing(12).build();
        inside.append(&gtk::Image::from_icon_name(icons::DELETE));
        inside.append(&gtk::Label::builder().label("Trash").xalign(0.0).hexpand(true).build());
        inside.append(&count);
        let button =
            gtk::Button::builder().name("trash-button").child(&inside).css_classes(["flat", "tree-trash"]).build();
        let c = cx.clone();
        button.connect_clicked(move |_| {
            c.send(AppMsg::ToggleOverlay(Overlay::Trash));
            c.send(AppMsg::CloseDrawers);
        });

        let note = gtk::Label::builder()
            .label("Deleted objects stay here until you empty the trash.")
            .xalign(0.0)
            .hexpand(true)
            .wrap(true)
            .css_classes(["dimmed"])
            .build();
        let empty = gtk::Button::builder().name("trash-empty").label("_Empty Trash…").use_underline(true).build();
        empty.add_css_class("destructive-action");
        let i = input.clone();
        empty.connect_clicked(move |_| i.emit(Msg::AskEmpty));
        let close = icon_button("trash-close", icons::CLOSE, "Close Trash");
        let c = cx.clone();
        close.connect_clicked(move |_| c.send(AppMsg::CloseOverlay));
        let head = adw::WrapBox::builder().child_spacing(12).line_spacing(6).justify(adw::JustifyMode::Spread).build();
        head.append(&note);
        head.append(&empty);

        let list = gtk::ListBox::builder()
            .name("trash-list")
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        list.update_property(&[gtk::accessible::Property::Label("Deleted objects")]);
        let more = gtk::Button::builder().name("trash-more").label("Show More").halign(gtk::Align::Center).build();
        more.add_css_class("pill");
        let i = input.clone();
        more.connect_clicked(move |_| i.emit(Msg::More));
        let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(18).build();
        content.append(&head);
        content.append(&list);
        content.append(&more);
        let clamp = adw::Clamp::builder().maximum_size(800).child(&content).build();
        for set in [
            gtk::Box::set_margin_top,
            gtk::Box::set_margin_bottom,
            gtk::Box::set_margin_start,
            gtk::Box::set_margin_end,
        ] {
            set(&content, 12);
        }
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&clamp)
            .build();
        let nothing = adw::StatusPage::builder()
            .name("trash-nothing")
            .icon_name(icons::DELETE)
            .title("The Trash Is Empty")
            .description("Deleted objects come here and can be restored.")
            .vexpand(true)
            .build();
        let pages = gtk::Stack::builder().vhomogeneous(false).build();
        pages.add_named(&nothing, Some("nothing"));
        pages.add_named(&scrolled, Some("list"));
        let error = adw::Banner::builder().name("trash-error").use_markup(false).button_label("Dismiss").build();
        error.connect_button_clicked(|banner| banner.set_revealed(false));
        root.append(&error);
        root.append(&pages);

        let i = input.clone();
        let news = cx.events.subscribe(move |news| {
            if let News::State(change) = news {
                i.emit(Msg::State(*change));
            }
        });
        let i = input.clone();
        cx.window.connect_is_active_notify(move |window| {
            if window.is_active() {
                // Fails only while the app is ending.
                let _ = i.send(Msg::Focused);
            }
        });

        let model = Self {
            cx,
            input,
            button,
            close,
            count,
            list,
            pages,
            more,
            empty,
            error,
            entries: Vec::new(),
            shown: PAGE,
            restoring: None,
            emptying: false,
            reading: false,
            again: false,
            pause: 0,
            head: None,
            _news: news,
        };
        model.show();
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, _: ComponentSender<Self>, _: &gtk::Box) {
        match msg {
            Msg::State(change) => self.state_changed(change),
            Msg::Focused => self.read_soon(),
            Msg::Read(pause) => {
                if pause == self.pause {
                    self.read();
                }
            }
            Msg::Listed(result) => {
                self.reading = false;
                match result {
                    Ok(entries) if entries != self.entries => {
                        self.entries = entries;
                        self.show();
                    }
                    Ok(_) => {}
                    Err(e) => eprintln!("Error: could not list the trash: {e}"),
                }
                if std::mem::take(&mut self.again) {
                    self.read();
                }
            }
            Msg::Restore(uuid) => self.restore(uuid),
            Msg::Restored(result) => {
                let uuid = self.restoring.take().unwrap_or_default();
                let title = self.entries.iter().find(|e| e.uuid == uuid).map_or("", |e| e.title.as_str());
                let result = result.map(drop).map_err(|e| text::not_restored(&e.to_string(), &uuid, title));
                self.answered(result);
            }
            Msg::AskEmpty => self.ask_empty(),
            Msg::Empty => self.empty_now(),
            Msg::Emptied(result) => {
                self.emptying = false;
                self.answered(result.map(drop).map_err(|e| format!("Could not empty the trash: {e}")));
            }
            Msg::More => {
                self.shown += PAGE;
                self.show();
            }
        }
    }
}

impl Trash {
    pub fn button(&self) -> &gtk::Button {
        &self.button
    }

    pub fn close(&self) -> &gtk::Button {
        &self.close
    }

    fn state_changed(&mut self, change: Change) {
        match change {
            Change::Vault => {
                self.entries.clear();
                (self.shown, self.restoring, self.emptying, self.head) = (PAGE, None, false, None);
                self.error.set_revealed(false);
                self.show();
                self.read();
            }
            Change::Lists => self.read_soon(),
            Change::Git => {
                let head = match &self.cx.state.read().git {
                    GitState::Known(status) => status.head.clone(),
                    _ => None,
                };
                if head != self.head {
                    self.head = head;
                    self.read_soon();
                }
            }
            Change::Main => {
                let on = self.cx.state.read().main_view() == MainView::Trash;
                if on {
                    self.button.add_css_class("tree-trash-open");
                    // "3 min ago" goes on.
                    self.show();
                    self.read_soon();
                } else {
                    self.button.remove_css_class("tree-trash-open");
                    self.error.set_revealed(false);
                }
                self.button.update_state(&[gtk::accessible::State::Pressed(match on {
                    true => gtk::AccessibleTristate::True,
                    false => gtk::AccessibleTristate::False,
                })]);
            }
            _ => {}
        }
    }

    fn read_soon(&mut self) {
        self.pause += 1;
        let (pause, input) = (self.pause, self.input.clone());
        glib::timeout_add_local_once(PAUSE, move || {
            let _ = input.send(Msg::Read(pause));
        });
    }

    fn read(&mut self) {
        if self.reading {
            self.again = true;
            return;
        }
        let Some(vault) = self.cx.state.read().vault.clone() else { return };
        self.reading = true;
        let input = self.input.clone();
        let (epoch, stamp) = (self.cx.epoch.clone(), self.cx.epoch.stamp());
        // Answered also after a switch of vaults: the next reading waits for it.
        self.cx.ask_always(
            move |s| s.trash_list(&vault),
            move |result| {
                let late = !epoch.is_current(stamp);
                input.emit(Msg::Listed(if late { Err(ServiceError::failed("another vault is open")) } else { result }));
            },
        );
    }

    fn answered(&mut self, result: Result<(), String>) {
        match result {
            Ok(()) => {
                self.error.set_revealed(false);
                self.cx.send(AppMsg::ReloadLists);
                self.cx.send(AppMsg::RefreshGitStatus);
            }
            Err(e) => {
                self.error.set_title(&e);
                self.error.set_revealed(true);
            }
        }
        self.show();
        self.read();
    }

    fn restore(&mut self, uuid: String) {
        let Some(vault) = self.cx.state.read().vault.clone() else { return };
        self.restoring = Some(uuid.clone());
        self.show();
        let input = self.input.clone();
        self.cx.write(move |s| s.trash_restore(&vault, &uuid), move |result| input.emit(Msg::Restored(result)));
    }

    fn ask_empty(&self) {
        let git = self.cx.state.read().is_git_backed();
        let (cx, input) = (self.cx.clone(), self.input.clone());
        let question = Question::new("empty-trash", "Empty the Trash?", "Empty Trash")
            .destructive()
            .body(text::empty_trash(self.entries.len(), git));
        relm4::spawn_local(async move {
            if cx.dialogs.ask(question).await {
                input.emit(Msg::Empty);
            }
        });
    }

    /// The daemon does it: it must not run into a commit or a sync.
    fn empty_now(&mut self) {
        let Some(vault) = self.cx.state.read().vault.clone() else { return };
        self.emptying = true;
        self.show();
        let input = self.input.clone();
        self.cx.write(move |s| s.trash_empty(&vault), move |result| input.emit(Msg::Emptied(result)));
    }

    fn show(&self) {
        let count = self.entries.len();
        let text = text::trash_count(count);
        self.count.set_label(&count.to_string());
        self.count.set_visible(count > 0);
        self.button.set_tooltip_text(Some(&text));
        self.button.update_property(&[gtk::accessible::Property::Label(&text)]);
        self.button.set_visible(self.cx.state.read().vault.is_some());
        self.pages.set_visible_child_name(if count == 0 { "nothing" } else { "list" });
        self.list.set_sensitive(!self.emptying);
        self.empty.set_sensitive(!self.emptying);
        self.empty.set_label(if self.emptying { "Emptying…" } else { "_Empty Trash…" });
        self.more.set_visible(count > self.shown);
        // Most of the time nobody looks at the view: then it costs nothing.
        self.list.remove_all();
        if self.cx.state.read().main_view() != MainView::Trash {
            return;
        }
        let now = glib::DateTime::now_utc().map(|t| t.to_unix()).unwrap_or_default();
        let restorable = text::restorable(&self.entries);
        for entry in self.entries.iter().take(self.shown) {
            self.list.append(&self.row(entry, &restorable, now));
        }
    }

    fn row(&self, entry: &TrashEntry, restorable: &HashSet<&str>, now: i64) -> adw::ActionRow {
        let object_type = text::trashed_type(&entry.kind);
        let label = object_type.map_or("Object", |t| text::type_label(t, Some(&entry.title)));
        let when =
            text::deleted_at(&entry.deleted).map_or_else(String::new, |t| format!(", deleted {}", text::when(t, now)));
        let title = if entry.title.trim().is_empty() { "(untitled)" } else { &entry.title };
        let row = adw::ActionRow::builder()
            .name(format!("trash-entry-{}", entry.entry))
            .use_markup(false)
            .title(title)
            .subtitle(format!("{label}{when}"))
            .title_lines(2)
            .build();
        row.add_prefix(&gtk::Image::from_icon_name(
            object_type.map_or(icons::NOTE, |t| icons::of_object(t, Some(&entry.title))),
        ));
        if !restorable.contains(entry.entry.as_str()) {
            let older = gtk::Label::builder().label("Older copy").css_classes(["dimmed", "caption"]).build();
            older.set_tooltip_text(Some("Restore brings back the newest copy of an object"));
            row.add_suffix(&older);
            return row;
        }
        let running = self.restoring.as_ref() == Some(&entry.uuid);
        let restore = gtk::Button::builder()
            .name(format!("trash-restore-{}", entry.uuid))
            .label(if running { "Restoring…" } else { "Restore" })
            .valign(gtk::Align::Center)
            .sensitive(self.restoring.is_none())
            .build();
        restore.update_property(&[gtk::accessible::Property::Label(&format!("Restore {title}"))]);
        let (input, uuid) = (self.input.clone(), entry.uuid.clone());
        restore.connect_clicked(move |_| input.emit(Msg::Restore(uuid.clone())));
        row.add_suffix(&restore);
        row
    }
}
