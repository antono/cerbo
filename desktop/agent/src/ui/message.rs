//! The rows of the feed that are text: messages, thoughts, notices, and the
//! line of a changed object.

use super::feed::{Links, Rows};
use super::{column, line, row, selectable, text};
use crate::logic::attachments::size_text;
use crate::logic::compose::{self, Segment};
use crate::logic::feed::{Body, Entry, TEXT_LIMIT, clip};
use cerbo_core::rpc::{AttachmentInfo, PageRef};
use cerbo_ui::{AppMsg, DiffView, icons, widgets::icon_button};
use cerbo_ui_markdown::{MarkdownView, ViewKind};
use gtk::glib;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// The "Show More" of a long text: whether it is open, and the button.
pub struct More {
    pub button: gtk::Button,
    open: Cell<bool>,
    full: RefCell<String>,
    show: Box<dyn Fn(&str)>,
}

impl More {
    fn new(show: impl Fn(&str) + 'static) -> Rc<Self> {
        let button = gtk::Button::builder().name("agent-expand").halign(gtk::Align::Start).visible(false).build();
        button.add_css_class("flat");
        let me = Rc::new(Self { button, open: Cell::new(false), full: RefCell::default(), show: Box::new(show) });
        let weak = Rc::downgrade(&me);
        me.button.connect_clicked(move |_| {
            if let Some(me) = weak.upgrade() {
                me.open.set(!me.open.get());
                me.draw();
            }
        });
        me
    }

    fn set(&self, full: &str) {
        self.full.replace(full.into());
        self.draw();
    }

    fn draw(&self) {
        let full = self.full.borrow();
        let start = if full.len() > TEXT_LIMIT { clip(&full) } else { None };
        (self.show)(start.filter(|_| !self.open.get()).unwrap_or(&full));
        self.button.set_visible(start.is_some());
        self.button.set_label(if self.open.get() { "Show Less" } else { "Show More" });
    }
}

/// "Copy Message": a tick for a moment after the press.
fn copy_button(name: &str, tooltip: &'static str, get: impl Fn() -> String + 'static) -> gtk::Button {
    let button = icon_button(name, icons::COPY, tooltip);
    button.connect_clicked(move |button| {
        button.clipboard().set_text(&get());
        button.set_icon_name(icons::CHECK);
        button.set_tooltip_text(Some("Copied"));
        let button = button.downgrade();
        glib::timeout_add_local_once(Duration::from_millis(1500), move || {
            if let Some(button) = button.upgrade() {
                button.set_icon_name(icons::COPY);
                button.set_tooltip_text(Some(tooltip));
            }
        });
    });
    button
}

/// Copies what it is given at each press.
pub fn copy(name: &str, tooltip: &'static str, get: impl Fn() -> String + 'static) -> gtk::Button {
    copy_button(name, tooltip, get)
}

/// A text with its pages as links, as Pango markup.
pub fn markup(message: &str) -> String {
    let escape = |t: &str| glib::markup_escape_text(t).to_string();
    let link = |m: &compose::Mention| {
        let (title, uri) = (escape(&m.title), cerbo_core::uri::local(&m.uuid));
        format!("<a href=\"{uri}\" title=\"Open {title}\">{title}</a>")
    };
    compose::segments(message)
        .iter()
        .map(|s| match s {
            Segment::Text(text) => escape(text),
            Segment::Mention(m) => link(m),
        })
        .collect()
}

/// A label for [`markup`]; its links open in the app.
pub fn message_label(name: &str, links: &Links) -> gtk::Label {
    let label = selectable(name, "", &[]);
    let links = links.clone();
    label.connect_activate_link(move |_, uri| {
        links.cx.send(AppMsg::OpenHref(uri.into()));
        glib::Propagation::Stop
    });
    label
}

fn quote_card(quote: &str, r: &PageRef) -> gtk::Box {
    let card = column("agent-message-quote", 6);
    card.add_css_class("agent-quote");
    let passage = selectable("agent-message-quote-text", quote, &[]);
    passage.set_lines(6);
    passage.set_ellipsize(gtk::pango::EllipsizeMode::End);
    passage.set_tooltip_text(Some(&compose::short(quote, 1370)));
    card.append(&passage);
    card.append(&line("agent-message-quote-source", compose::source(r), &["caption", "dimmed"]));
    if let Some(comment) = &r.comment {
        card.append(&selectable("agent-message-comment", comment, &["agent-comment"]));
    }
    card
}

/// A small box with an icon and a name.
fn tag(name: &str, icon: &str, label: &str, tooltip: &str) -> gtk::Box {
    let tag = row(name, 6);
    tag.add_css_class("agent-chip");
    tag.append(&gtk::Image::from_icon_name(icon));
    tag.append(&line("agent-message-tag", label, &["caption"]));
    tag.set_tooltip_text(Some(tooltip));
    tag
}

fn context_of(refs: &[PageRef], files: &[AttachmentInfo]) -> Option<gtk::Box> {
    if refs.is_empty() && files.is_empty() {
        return None;
    }
    let all = column("agent-message-context", 6);
    let tags = adw::WrapBox::builder().child_spacing(6).line_spacing(6).build();
    for r in refs {
        match &r.quote {
            Some(quote) => all.append(&quote_card(quote, r)),
            None => tags.append(&tag("agent-message-object", icons::NOTE, &r.title, &r.title)),
        }
    }
    for f in files {
        let about = format!("{} · {}", f.name, size_text(f.size));
        tags.append(&tag("agent-message-file", icons::ATTACHMENT, &f.name, &about));
    }
    if tags.first_child().is_some() {
        all.append(&tags);
    }
    Some(all)
}

pub struct UserRow(gtk::Box);

impl UserRow {
    pub fn new(links: &Links, message: &str, refs: &[PageRef], files: &[AttachmentInfo]) -> Self {
        let card = column("agent-message", 6);
        card.add_css_class("agent-user");
        if !message.trim().is_empty() {
            let label = message_label("agent-message-text", links);
            card.append(&label);
            let more = More::new(move |text| label.set_markup(&markup(text)));
            card.append(&more.button);
            more.set(message);
            cerbo_ui::widgets::keep_with(&card, more);
        }
        if let Some(context) = context_of(refs, files) {
            card.append(&context);
        }
        Self(card)
    }
}

impl Rows for UserRow {
    fn widget(&self) -> gtk::Widget {
        self.0.clone().upcast()
    }

    /// Nothing about it changes.
    fn update(&self, _: &Entry, _: &Links) -> bool {
        true
    }
}

pub struct AgentRow {
    root: gtk::Box,
    pub view: MarkdownView,
    more: Rc<More>,
}

impl AgentRow {
    pub fn new(links: &Links) -> Self {
        let root = column("agent-message", 0);
        root.add_css_class("agent-reply");
        // It answers its own links, so it must be known to its own handler.
        let own: Rc<RefCell<Option<MarkdownView>>> = Rc::default();
        let view = MarkdownView::new("agent-message-text", ViewKind::Chat, {
            let (links, own) = (links.clone(), Rc::downgrade(&own));
            move |event| {
                let view = own.upgrade().and_then(|v| v.borrow().clone());
                if let Some(view) = view {
                    links.on_view(&view, event);
                }
            }
        });
        own.replace(Some(view.clone()));
        view.set_context(links.context());
        root.append(view.widget());
        let shown = view.clone();
        let more = More::new(move |text| shown.set_text(text));
        root.append(&more.button);
        let source = Rc::downgrade(&more);
        let copy = copy_button("agent-copy", "Copy Message", move || {
            source.upgrade().map(|m| m.full.borrow().clone()).unwrap_or_default()
        });
        copy.set_halign(gtk::Align::Start);
        copy.add_css_class("agent-small");
        root.append(&copy);
        // `own` holds the view and the view's handler only points back at it.
        cerbo_ui::widgets::keep_with(&root, own);
        Self { root, view, more }
    }
}

impl Rows for AgentRow {
    fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }

    fn update(&self, entry: &Entry, links: &Links) -> bool {
        let Entry::One(item) = entry else { return false };
        let Body::Agent(text) = &item.body else { return false };
        self.view.set_context(links.context());
        self.more.set(text);
        true
    }

    fn markdown(&self) -> Option<&MarkdownView> {
        Some(&self.view)
    }
}

pub struct ThoughtRow {
    root: gtk::Expander,
    more: Rc<More>,
}

impl ThoughtRow {
    pub fn new() -> Self {
        let body = column("agent-thought-body", 6);
        body.add_css_class("agent-indent");
        let label = selectable("agent-thought-text", "", &["dimmed"]);
        body.append(&label);
        let more = More::new(move |text| label.set_label(text));
        body.append(&more.button);
        let root = gtk::Expander::builder().name("agent-thought").label("Thinking").child(&body).build();
        root.add_css_class("dimmed");
        Self { root, more }
    }
}

impl Rows for ThoughtRow {
    fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }

    fn update(&self, entry: &Entry, _: &Links) -> bool {
        let Entry::One(item) = entry else { return false };
        let Body::Thought(text) = &item.body else { return false };
        self.more.set(text);
        true
    }
}

pub struct NoticeRow(gtk::Box);

impl NoticeRow {
    pub fn new(failed: bool, message: &str, detail: Option<&str>) -> Self {
        let root = column("agent-notice", 6);
        root.add_css_class(if failed { "error" } else { "dimmed" });
        root.set_accessible_role(if failed { gtk::AccessibleRole::Alert } else { gtk::AccessibleRole::Status });
        let head = row("agent-notice-line", 6);
        let icon = gtk::Image::from_icon_name(if failed { icons::ERROR } else { icons::INFORMATION });
        icon.set_valign(gtk::Align::Start);
        head.append(&icon);
        head.append(&selectable("agent-notice-text", message, &[]));
        root.append(&head);
        if let Some(detail) = detail {
            let output = selectable("agent-notice-detail", detail, &["monospace", "caption", "agent-code"]);
            let more = gtk::Expander::builder().name("agent-notice-output").label("Agent Output").child(&output);
            root.append(&more.build());
        }
        Self(root)
    }
}

impl Rows for NoticeRow {
    fn widget(&self) -> gtk::Widget {
        self.0.clone().upcast()
    }

    fn update(&self, _: &Entry, _: &Links) -> bool {
        true
    }
}

/// "Changed: Vendor onboarding". Shows what changed, or else the object.
pub struct ChangedRow {
    root: gtk::Button,
    icon: gtk::Image,
    label: gtk::Label,
    now: Rc<RefCell<Option<AppMsg>>>,
}

impl ChangedRow {
    pub fn new(links: &Links) -> Self {
        let content = row("agent-page-content", 6);
        let icon = gtk::Image::new();
        let label = line("agent-page-title", "", &[]);
        content.append(&icon);
        content.append(&label);
        let root = gtk::Button::builder().name("agent-page-link").child(&content).halign(gtk::Align::Start).build();
        root.add_css_class("flat");
        root.add_css_class("agent-changed");
        let now = Rc::<RefCell<Option<AppMsg>>>::default();
        let (cx, press) = (links.cx.clone(), now.clone());
        root.connect_clicked(move |_| {
            let msg = press.borrow().clone();
            if let Some(msg) = msg {
                cx.send(msg);
                cx.send(AppMsg::CloseDrawers);
            }
        });
        Self { root, icon, label, now }
    }
}

impl Rows for ChangedRow {
    fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }

    fn update(&self, entry: &Entry, links: &Links) -> bool {
        let Entry::One(item) = entry else { return false };
        let Body::Changed { uuid, files } = &item.body else { return false };
        let title = links.title(uuid).unwrap_or_else(|| uuid.clone());
        self.label.set_label(&format!("Changed: {title}"));
        self.icon.set_icon_name(Some(if files.is_some() { icons::COMPARE } else { icons::NOTE }));
        let tooltip = if files.is_some() { "Show the Changes" } else { "Open" };
        self.root.set_tooltip_text(Some(tooltip));
        self.now.replace(Some(match files.clone() {
            Some(files) => AppMsg::ShowDiff(DiffView {
                uuid: uuid.clone(),
                title,
                files,
                label: "Changes by the agent".into(),
            }),
            None => AppMsg::open(uuid),
        }));
        true
    }
}

/// What the panel shows in the place of a feed without entries.
pub fn hint(name: &str) -> gtk::Label {
    let label = text(name, "", &["dimmed"]);
    label.set_justify(gtk::Justification::Center);
    label
}
