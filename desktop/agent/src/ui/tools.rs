//! A run of tool calls: one line, which opens to a list of the calls. One call
//! at a time shows what went in and came out.

use super::feed::{Links, Rows};
use super::message::copy;
use super::{clear, column, line, only_class, row, selectable};
use crate::logic::feed::Entry;
use crate::logic::tools::{Status, ToolCall, pretty, summary};
use cerbo_ui::icons;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const STATES: [&str; 3] = ["running", "done", "failed"];

fn class(status: Status) -> &'static str {
    match status {
        Status::Running => "running",
        Status::Done => "done",
        Status::Failed => "failed",
    }
}

/// A spinner, a tick or a cross. The tooltip says it in words.
fn mark(place: &gtk::Box, status: Status) {
    clear(place);
    let (icon, words) = match status {
        Status::Running => {
            place.append(&adw::Spinner::new());
            place.set_tooltip_text(Some("Running"));
            return;
        }
        Status::Done => (icons::CHECK, "Done"),
        Status::Failed => (icons::ERROR, "Failed"),
    };
    let image = gtk::Image::from_icon_name(icon);
    image.update_property(&[gtk::accessible::Property::Label(words)]);
    if status == Status::Failed {
        image.add_css_class("error");
    }
    place.append(&image);
    place.set_tooltip_text(Some(words));
}

fn icon_of(kind: &str) -> &'static str {
    match kind {
        "read" => icons::READ,
        "edit" => icons::EDIT,
        "delete" => icons::DELETE,
        "move" => icons::MOVE,
        "search" => icons::SEARCH,
        "execute" => icons::COMMANDS,
        "think" => icons::THINKING,
        "fetch" => icons::VALUE_WEB,
        _ => icons::TOOL,
    }
}

fn expand(widget: &impl IsA<gtk::Widget>, chevron: &gtk::Image, open: bool) {
    chevron.set_icon_name(Some(if open { icons::COLLAPSE } else { icons::EXPAND }));
    widget.as_ref().update_state(&[gtk::accessible::State::Expanded(Some(open))]);
}

/// The input or the output of a call.
fn part(name: &str, heading: &str, tooltip: &'static str, content: &str) -> gtk::Box {
    let part = column("agent-tool-part", 0);
    let head = row("agent-tool-part-head", 6);
    let label = line("agent-tool-part-title", heading, &["caption-heading"]);
    label.set_hexpand(true);
    head.append(&label);
    let raw = content.to_owned();
    let button = copy(&format!("{name}-copy"), tooltip, move || raw.clone());
    button.add_css_class("agent-small");
    head.append(&button);
    part.append(&head);
    part.append(&selectable(name, &pretty(content), &["monospace", "caption", "agent-code"]));
    part
}

struct CallRow {
    root: gtk::Box,
    button: gtk::Button,
    icon: gtk::Image,
    name: gtk::Label,
    preview: gtk::Label,
    state: gtk::Box,
    chevron: gtk::Image,
    body: gtk::Revealer,
    call: RefCell<ToolCall>,
    drawn: RefCell<Option<ToolCall>>,
}

impl CallRow {
    fn new() -> Self {
        let root = column("agent-tool-row", 0);
        let head = row("agent-tool-head", 6);
        let icon = gtk::Image::new();
        let name = line("agent-tool-name", "", &[]);
        let preview = line("agent-tool-preview", "", &["dimmed", "caption"]);
        preview.set_hexpand(true);
        let state = row("agent-tool-state", 0);
        let chevron = gtk::Image::new();
        for part in [icon.upcast_ref::<gtk::Widget>(), name.upcast_ref(), preview.upcast_ref(), state.upcast_ref()] {
            head.append(part);
        }
        head.append(&chevron);
        let button = gtk::Button::builder().name("agent-tool-toggle").child(&head).build();
        button.add_css_class("flat");
        let body = gtk::Revealer::builder().name("agent-tool-reveal").build();
        root.append(&button);
        root.append(&body);
        Self { root, button, icon, name, preview, state, chevron, body, call: RefCell::default(), drawn: RefCell::default() }
    }

    /// Whether opening it would show more than the line does.
    fn has_more(call: &ToolCall) -> bool {
        call.input.is_some() || call.output.is_some() || call.label() != call.title
    }

    fn update(&self, call: &ToolCall, links: &Links) {
        self.icon.set_icon_name(Some(icon_of(&call.kind)));
        self.name.set_label(&call.label());
        self.preview.set_label(&call.preview(|uuid| links.title(uuid)));
        if self.drawn.borrow().as_ref() == Some(call) {
            return;
        }
        only_class(&self.root, &STATES, class(call.status()));
        mark(&self.state, call.status());
        self.chevron.set_visible(Self::has_more(call));
        self.call.replace(call.clone());
        self.drawn.replace(Some(call.clone()));
        if self.body.reveals_child() {
            self.fill();
        }
    }

    fn fill(&self) {
        let call = self.call.borrow();
        let body = column("agent-tool-body", 6);
        body.add_css_class("agent-indent");
        let meta = format!("Tool {}\nCall {}", call.title, call.id);
        body.append(&selectable("agent-tool-meta", &meta, &["caption", "dimmed"]));
        if let Some(input) = &call.input {
            body.append(&part("agent-tool-input", "Input", "Copy Input", input));
        }
        if let Some(output) = &call.output {
            let heading = if call.status() == Status::Failed { "Error" } else { "Output" };
            body.append(&part("agent-tool-output", heading, "Copy Output", output));
        }
        self.body.set_child(Some(&body));
    }

    fn open(&self, open: bool) {
        let open = open && Self::has_more(&self.call.borrow());
        if open {
            self.fill();
        }
        self.body.set_reveal_child(open);
        if open { self.root.add_css_class("open") } else { self.root.remove_css_class("open") }
        expand(&self.button, &self.chevron, open);
    }
}

struct Inner {
    root: gtk::Box,
    button: gtk::Button,
    state: gtk::Box,
    chevron: gtk::Image,
    text: gtk::Label,
    list: gtk::Box,
    rows: RefCell<Vec<Rc<CallRow>>>,
    /// The call that is open.
    current: RefCell<Option<String>>,
    status: Cell<Option<Status>>,
}

pub struct ToolsRow(Rc<Inner>);

impl ToolsRow {
    pub fn new() -> Self {
        let root = column("agent-tools", 0);
        let head = row("agent-tools-head", 6);
        let state = row("agent-tools-state", 0);
        let text = line("agent-tools-summary", "", &[]);
        let chevron = gtk::Image::new();
        head.append(&state);
        head.append(&text);
        head.append(&chevron);
        let button =
            gtk::Button::builder().name("agent-tools-toggle").child(&head).halign(gtk::Align::Start).build();
        button.add_css_class("flat");
        let list = column("agent-tools-list", 0);
        list.add_css_class("agent-indent");
        list.set_visible(false);
        root.append(&button);
        root.append(&list);
        expand(&button, &chevron, false);
        let inner = Rc::new(Inner {
            root,
            button,
            state,
            chevron,
            text,
            list,
            rows: RefCell::default(),
            current: RefCell::default(),
            status: Cell::new(None),
        });
        let weak = Rc::downgrade(&inner);
        inner.button.connect_clicked(move |_| {
            let Some(me) = weak.upgrade() else { return };
            let open = !me.list.is_visible();
            me.list.set_visible(open);
            if open { me.root.add_css_class("open") } else { me.root.remove_css_class("open") }
            expand(&me.button, &me.chevron, open);
        });
        Self(inner)
    }
}

impl Inner {
    fn toggle(&self, id: &str) {
        let next = Some(id.to_owned()).filter(|id| self.current.borrow().as_ref() != Some(id));
        for call in self.rows.borrow().iter() {
            call.open(next.as_ref() == Some(&call.call.borrow().id));
        }
        self.current.replace(next);
    }
}

impl Rows for ToolsRow {
    fn widget(&self) -> gtk::Widget {
        self.0.root.clone().upcast()
    }

    fn update(&self, entry: &Entry, links: &Links) -> bool {
        let Entry::Tools { calls, .. } = entry else { return false };
        let me = &self.0;
        let sum = summary(calls);
        me.text.set_label(&sum.text);
        if me.status.replace(Some(sum.status)) != Some(sum.status) {
            only_class(&me.root, &STATES, class(sum.status));
            mark(&me.state, sum.status);
        }
        let mut rows = me.rows.borrow_mut();
        for (at, call) in calls.iter().enumerate() {
            if at == rows.len() {
                let new = Rc::new(CallRow::new());
                let (weak, row) = (Rc::downgrade(me), Rc::downgrade(&new));
                new.button.connect_clicked(move |_| {
                    let (Some(me), Some(row)) = (weak.upgrade(), row.upgrade()) else { return };
                    let id = row.call.borrow().id.clone();
                    me.toggle(&id);
                });
                me.list.append(&new.root);
                rows.push(new);
            }
            rows[at].update(call, links);
        }
        for gone in rows.drain(calls.len()..) {
            me.list.remove(&gone.root);
        }
        true
    }
}
