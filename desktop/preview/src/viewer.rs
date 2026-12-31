//! What the picture and the PDF viewer share: the bar with the title, and what
//! is shown while there is nothing to show.

use adw::prelude::*;
use cerbo_core::rpc::CODE_NOT_FETCHED;
use cerbo_services::{AppEvent, ServiceError};
use cerbo_ui::widgets::icon_button;
use cerbo_ui::{AppMsg, AreaCx, Change, MainView, News, Subscription, icons};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::SystemTime;

/// The file of the open object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub uuid: String,
    pub path: PathBuf,
    changed: Option<SystemTime>,
}

pub struct Frame {
    inner: Rc<Inner>,
    _news: Subscription,
}

struct Inner {
    cx: AreaCx,
    view: MainView,
    root: gtk::Box,
    pages: gtk::Stack,
    problem: adw::StatusPage,
    title: gtk::Button,
    title_text: gtk::Label,
    title_input: gtk::Entry,
    title_pages: gtk::Stack,
    uuid: RefCell<Option<String>>,
    file: RefCell<Option<File>>,
    /// The newest question for the file.
    asked: Cell<u64>,
    on_file: Box<dyn Fn(Option<File>)>,
}

impl Frame {
    /// `info` says something about the file, under the title. `extra` goes into
    /// the bar, after it. `on_file` hears of each file
    /// to show, again when its bytes changed, and `None` when it is left.
    pub fn new(
        cx: &AreaCx,
        view: MainView,
        name: &str,
        icon: &str,
        info: &gtk::Label,
        extra: &[gtk::Widget],
        content: &impl IsA<gtk::Widget>,
        on_file: impl Fn(Option<File>) + 'static,
    ) -> Self {
        let title_text = gtk::Label::builder().ellipsize(gtk::pango::EllipsizeMode::Middle).xalign(0.0).build();
        title_text.add_css_class("heading");
        info.set_css_classes(&["caption", "dimmed", "numeric"]);
        info.set_xalign(0.0);
        info.set_ellipsize(gtk::pango::EllipsizeMode::End);
        // Without it the title stands in the middle of the bar.
        info.set_visible(!info.label().is_empty());
        info.connect_label_notify(|info| info.set_visible(!info.label().is_empty()));
        let lines = gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::Center).build();
        lines.append(&title_text);
        lines.append(info);
        let title = gtk::Button::builder().name("viewer-title").child(&lines).tooltip_text("Rename").build();
        title.set_css_classes(&["flat", "viewer-title"]);
        title.set_halign(gtk::Align::Start);
        let title_input = gtk::Entry::builder().name("viewer-title-input").valign(gtk::Align::Center).build();
        title_input.update_property(&[gtk::accessible::Property::Label("Title")]);
        let title_pages = gtk::Stack::builder().hexpand(true).vhomogeneous(true).hhomogeneous(false).build();
        title_pages.add_named(&title, Some("title"));
        title_pages.add_named(&title_input, Some("input"));

        let bar = gtk::Box::builder().css_classes(["toolbar"]).build();
        let kind = gtk::Image::builder().icon_name(icon).margin_start(6).margin_end(6).build();
        kind.set_accessible_role(gtk::AccessibleRole::Presentation);
        bar.append(&kind);
        bar.append(&title_pages);
        extra.iter().for_each(|w| bar.append(w));
        let outside = icon_button("viewer-open-externally", icons::OPEN_OUTSIDE, "Open in the Default Application");
        bar.append(&outside);

        let problem = adw::StatusPage::builder()
            .name(format!("{name}-problem"))
            .icon_name(icon)
            .title("Cannot Show This File")
            .build();
        let spinner = adw::Spinner::builder().width_request(32).height_request(32).halign(gtk::Align::Center).build();
        spinner.set_tooltip_text(Some("Loading…"));
        let pages = gtk::Stack::builder().vexpand(true).build();
        pages.add_named(&spinner, Some("loading"));
        pages.add_named(&problem, Some("problem"));
        pages.add_named(content, Some("content"));

        let root = gtk::Box::builder().name(name).orientation(gtk::Orientation::Vertical).build();
        root.append(&bar);
        root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        root.append(&pages);

        let inner = Rc::new(Inner {
            cx: cx.clone(),
            view,
            root,
            pages,
            problem,
            title,
            title_text,
            title_input,
            title_pages,
            uuid: RefCell::default(),
            file: RefCell::default(),
            asked: Cell::new(0),
            on_file: Box::new(on_file),
        });
        inner.connect(&outside);
        let me = Rc::downgrade(&inner);
        let news = cx.events.subscribe(move |news| {
            if let Some(me) = me.upgrade() {
                me.hear(news);
            }
        });
        Self { inner, _news: news }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.inner.root
    }

    pub fn show_content(&self) {
        self.inner.pages.set_visible_child_name("content");
    }

    pub fn show_problem(&self, text: &str) {
        self.inner.show_problem(text);
    }
}

impl Inner {
    fn connect(self: &Rc<Self>, outside: &gtk::Button) {
        let with = |f: fn(&Rc<Inner>)| {
            let me: Weak<Inner> = Rc::downgrade(self);
            move || {
                if let Some(me) = me.upgrade() {
                    f(&me);
                }
            }
        };
        let open = with(Self::open_outside);
        outside.connect_clicked(move |_| open());
        let edit = with(Self::edit_title);
        self.title.connect_clicked(move |_| edit());
        let save = with(Self::save_title);
        self.title_input.connect_activate(move |_| save());
        let leave = gtk::EventControllerFocus::new();
        let save = with(Self::save_title);
        leave.connect_leave(move |_| save());
        self.title_input.add_controller(leave);
        let keys = gtk::EventControllerKey::new();
        let stop = with(Self::stop_editing);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key != gtk::gdk::Key::Escape {
                return gtk::glib::Propagation::Proceed;
            }
            stop();
            gtk::glib::Propagation::Stop
        });
        self.title_input.add_controller(keys);
    }

    fn hear(self: &Rc<Self>, news: &News) {
        match news {
            News::State(Change::Main) => {
                let s = self.cx.state.read();
                let shown = s.shown.as_ref().filter(|_| s.main_view() == self.view).cloned();
                // A diff or the trash over it: it stays as it is.
                let covered = shown.is_none() && s.open_uuid() == self.uuid.borrow().as_deref();
                drop(s);
                if covered {
                    return;
                }
                let (uuid, edit) = (shown.as_ref().map(|s| s.uuid.clone()), shown.is_some_and(|s| s.edit_title));
                if self.uuid.replace(uuid.clone()) != uuid {
                    self.file.take();
                    self.title_pages.set_visible_child_name("title");
                    self.pages.set_visible_child_name("loading");
                    (self.on_file)(None);
                    self.name();
                    self.look();
                    if edit {
                        self.edit_title();
                    }
                }
            }
            News::State(Change::Lists) => {
                self.name();
                self.look();
            }
            News::Service(AppEvent::FromDaemon(cerbo_core::rpc::Event::PageChanged { page, .. }))
                if self.uuid.borrow().as_ref() == Some(page) =>
            {
                self.look();
            }
            _ => {}
        }
    }

    fn name(&self) {
        let title = self.current_title();
        self.title_text.set_label(&title);
        self.title.update_property(&[gtk::accessible::Property::Label(&format!("{title}, rename"))]);
    }

    fn current_title(&self) -> String {
        let s = self.cx.state.read();
        self.uuid.borrow().as_ref().and_then(|u| s.title(u)).unwrap_or_default().to_owned()
    }

    /// Find the file; tell of it when it is another one than before.
    fn look(self: &Rc<Self>) {
        let (Some(uuid), Some(vault)) = (self.uuid.borrow().clone(), self.cx.state.read().vault.clone()) else {
            return;
        };
        self.asked.set(self.asked.get() + 1);
        let (number, me) = (self.asked.get(), Rc::downgrade(self));
        self.cx.ask(
            move |s| {
                let path = s.attachment_path(&vault, &uuid)?;
                let changed = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                Ok::<_, ServiceError>(File { uuid, changed, path })
            },
            move |answer| {
                let Some(me) = me.upgrade().filter(|me| me.asked.get() == number) else { return };
                match answer {
                    Ok(file) if file.changed.is_some() => {
                        if me.file.borrow().as_ref() != Some(&file) {
                            me.file.replace(Some(file.clone()));
                            (me.on_file)(Some(file));
                        }
                    }
                    Ok(_) => me.missing(false),
                    Err(e) if e.code == CODE_NOT_FETCHED => me.missing(true),
                    Err(e) => {
                        me.file.take();
                        eprintln!("Error: the file of an attachment: {e}");
                        me.missing(false);
                    }
                }
            },
        );
    }

    fn missing(&self, not_downloaded: bool) {
        self.file.take();
        (self.on_file)(None);
        self.show_problem(&missing_file_text(&self.current_title(), not_downloaded));
    }

    fn show_problem(&self, text: &str) {
        self.problem.set_description(Some(&gtk::glib::markup_escape_text(text)));
        self.pages.set_visible_child_name("problem");
    }

    fn open_outside(self: &Rc<Self>) {
        let (Some(uuid), Some(vault)) = (self.uuid.borrow().clone(), self.cx.state.read().vault.clone()) else {
            return;
        };
        let cx = self.cx.clone();
        self.cx.ask(
            move |s| s.attachment_open(&vault, &uuid),
            move |r| {
                if let Err(e) = r {
                    cx.failed("open the file", &e);
                }
            },
        );
    }

    fn edit_title(self: &Rc<Self>) {
        self.title_input.set_text(&self.current_title());
        self.title_pages.set_visible_child_name("input");
        self.title_input.grab_focus();
        self.title_input.select_region(0, -1);
    }

    fn stop_editing(self: &Rc<Self>) {
        // First: leaving the field must not save.
        self.title_pages.set_visible_child_name("title");
        self.title.grab_focus();
    }

    fn save_title(self: &Rc<Self>) {
        if self.title_pages.visible_child_name().as_deref() != Some("input") {
            return;
        }
        let title = self.title_input.text().trim().to_owned();
        let had_focus = self.title_input.has_focus() || self.title_input.focus_child().is_some();
        self.title_pages.set_visible_child_name("title");
        if had_focus {
            self.title.grab_focus();
        }
        let (Some(uuid), Some(vault)) = (self.uuid.borrow().clone(), self.cx.state.read().vault.clone()) else {
            return;
        };
        if title.is_empty() || title == self.current_title() {
            return;
        }
        let cx = self.cx.clone();
        self.cx.write(
            move |s| s.object_rename(&vault, &uuid, &title),
            move |r| match r {
                Ok(()) => cx.send(AppMsg::ReloadLists),
                Err(e) => cx.failed("rename it", &e),
            },
        );
    }
}

/// Why an attachment shows nothing.
fn missing_file_text(title: &str, not_downloaded: bool) -> String {
    if not_downloaded {
        format!("{title} is not downloaded: its bytes are still on the LFS server; the next sync downloads it.")
    } else {
        format!("{title} has no file.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_why_there_is_nothing_to_see() {
        assert_eq!(missing_file_text("a.png", false), "a.png has no file.");
        assert!(missing_file_text("a.png", true).starts_with("a.png is not downloaded: "));
    }
}
