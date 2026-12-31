//! Messages that stay until the person deals with them, each with several lines
//! or buttons. For less there is a toast; for a state of the whole window, an
//! `AdwBanner`; for someone who is not looking, `AppMsg::Notify`.

use super::icon_button;
use crate::icons;
use adw::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NoticeKind {
    #[default]
    Information,
    Success,
    Warning,
    Error,
}

type Run = Rc<dyn Fn()>;

/// A warning or an error of more characters scrolls, so that the buttons stay
/// in a small window.
const LONG: usize = 500;

/// One message. A new one with the same `id` takes the place of the old one.
#[derive(Clone)]
pub struct Notice {
    /// The end of its widget name: `<list>-<id>`.
    pub id: String,
    pub title: String,
    pub lines: Vec<String>,
    pub kind: NoticeKind,
    /// A spinner in place of the icon; it cannot be closed meanwhile.
    pub busy: bool,
    buttons: Vec<(String, String, Run)>,
    dismissed: Option<Run>,
}

impl Notice {
    /// `title` as a sentence without a full stop: "3 new commits on main".
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            lines: Vec::new(),
            kind: NoticeKind::default(),
            busy: false,
            buttons: Vec::new(),
            dismissed: None,
        }
    }

    pub fn kind(mut self, kind: NoticeKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn line(mut self, text: impl Into<String>) -> Self {
        self.lines.push(text.into());
        self
    }

    pub fn busy(mut self) -> Self {
        self.busy = true;
        self
    }

    /// A button named `name`. The first one is the main one. The notice stays:
    /// whoever acts replaces or removes it.
    pub fn button(mut self, name: &str, label: &str, run: impl Fn() + 'static) -> Self {
        self.buttons.push((name.into(), label.into(), Rc::new(run)));
        self
    }

    /// Called when the person closes it.
    pub fn on_dismiss(mut self, run: impl Fn() + 'static) -> Self {
        self.dismissed = Some(Rc::new(run));
        self
    }
}

/// The messages of all areas, `cx.notices`: in the lower corner of a wide
/// window, along the bottom of a narrow one. Gone while it has none.
#[derive(Clone)]
pub struct NoticeList(Rc<Inner>);

struct Inner {
    root: adw::Clamp,
    list: gtk::Box,
    name: String,
    shown: RefCell<Vec<(String, gtk::Widget)>>,
}

impl NoticeList {
    pub fn new(name: &str) -> Self {
        let list = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
        let root = adw::Clamp::builder()
            .name(name)
            .maximum_size(380)
            .tightening_threshold(380)
            .child(&list)
            .halign(gtk::Align::End)
            .valign(gtk::Align::End)
            .visible(false)
            .build();
        for set in [
            adw::Clamp::set_margin_top,
            adw::Clamp::set_margin_bottom,
            adw::Clamp::set_margin_start,
            adw::Clamp::set_margin_end,
        ] {
            set(&root, 12);
        }
        Self(Rc::new(Inner { root, list, name: name.into(), shown: RefCell::default() }))
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.0.root.upcast_ref()
    }

    /// Show a message, the newest at the bottom, or replace the one with its id.
    pub fn show(&self, notice: Notice) {
        let id = notice.id.clone();
        let title = notice.title.clone();
        let card = self.card(notice);
        let mut shown = self.0.shown.borrow_mut();
        match shown.iter_mut().find(|(i, _)| *i == id) {
            Some((_, old)) => {
                self.0.list.insert_child_after(&card, Some(old));
                self.0.list.remove(old);
                *old = card.clone();
            }
            None => {
                self.0.list.append(&card);
                shown.push((id, card.clone()));
            }
        }
        drop(shown);
        self.0.root.set_visible(true);
        card.announce(&title, gtk::AccessibleAnnouncementPriority::Medium);
    }

    pub fn remove(&self, id: &str) {
        let mut shown = self.0.shown.borrow_mut();
        if let Some(at) = shown.iter().position(|(i, _)| i == id) {
            let (_, card) = shown.remove(at);
            self.0.list.remove(&card);
        }
        self.0.root.set_visible(!shown.is_empty());
    }

    pub fn is_empty(&self) -> bool {
        self.0.shown.borrow().is_empty()
    }

    fn card(&self, notice: Notice) -> gtk::Widget {
        let card = gtk::Box::builder()
            .name(format!("{}-{}", self.0.name, notice.id))
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .accessible_role(gtk::AccessibleRole::Group)
            .build();
        card.add_css_class("notice");
        card.update_property(&[gtk::accessible::Property::Label(&notice.title)]);
        let head = gtk::Box::builder().spacing(12).build();
        let (icon, class, meaning) = match notice.kind {
            NoticeKind::Information => (icons::INFORMATION, "accent", "Information"),
            NoticeKind::Success => (icons::SUCCESS, "success", "Success"),
            NoticeKind::Warning => (icons::WARNING, "warning", "Warning"),
            NoticeKind::Error => (icons::ERROR, "error", "Error"),
        };
        if notice.busy {
            head.append(&adw::Spinner::new());
        } else {
            let image = gtk::Image::from_icon_name(icon);
            image.add_css_class(class);
            image.update_property(&[gtk::accessible::Property::Label(meaning)]);
            head.append(&image);
        }
        let text = |text: &str| {
            gtk::Label::builder().label(text).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).build()
        };
        let title = text(&notice.title);
        title.add_css_class("heading");
        title.set_hexpand(true);
        head.append(&title);
        let close = icon_button(&format!("{}-{}-close", self.0.name, notice.id), icons::CLOSE, "Close");
        close.add_css_class("circular");
        close.set_valign(gtk::Align::Start);
        close.set_sensitive(!notice.busy);
        let (weak, id, dismissed) = (Rc::downgrade(&self.0), notice.id.clone(), notice.dismissed.clone());
        close.connect_clicked(move |_| {
            if let Some(inner) = weak.upgrade() {
                NoticeList(inner).remove(&id);
            }
            if let Some(dismissed) = &dismissed {
                dismissed();
            }
        });
        head.append(&close);
        card.append(&head);
        for line in &notice.lines {
            let label = text(line);
            if matches!(notice.kind, NoticeKind::Information | NoticeKind::Success) {
                label.set_lines(3);
                label.set_ellipsize(gtk::pango::EllipsizeMode::End);
                card.append(&label);
            } else if line.chars().count() <= LONG {
                // What went wrong is never cut.
                card.append(&label);
            } else {
                let scrolled = gtk::ScrolledWindow::builder()
                    .hscrollbar_policy(gtk::PolicyType::Never)
                    .propagate_natural_height(true)
                    .max_content_height(200)
                    .child(&label)
                    .build();
                card.append(&scrolled);
            }
        }
        if !notice.buttons.is_empty() {
            let row = adw::WrapBox::builder().child_spacing(6).line_spacing(6).align(1.0).margin_top(6).build();
            // The main one last, as in a dialog.
            for (name, label, run) in notice.buttons.iter().rev() {
                let button = gtk::Button::builder().name(name).label(label).sensitive(!notice.busy).build();
                let run = run.clone();
                button.connect_clicked(move |_| run());
                row.append(&button);
            }
            card.append(&row);
        }
        card.upcast()
    }
}
