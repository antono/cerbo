//! A run of tool calls and thoughts: one line, which opens to a list of the
//! steps. One at a time shows what went in and came out, or the whole thought.

use super::feed::{Links, Rows};
use super::message::{More, copy};
use super::{clear, column, line, only_class, row, selectable};
use crate::logic::feed::Entry;
use crate::logic::tools::{Status, Step, ToolCall, pretty, summary, thought_preview};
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

struct StepRow {
    root: gtk::Box,
    button: gtk::Button,
    icon: gtk::Image,
    name: gtk::Label,
    preview: gtk::Label,
    state: gtk::Box,
    chevron: gtk::Image,
    body: gtk::Revealer,
    /// The key of its item in the feed.
    key: Cell<u64>,
    drawn: RefCell<Option<Step>>,
    /// The text of an open thought. It stays while the thought grows, and with
    /// it what is selected there.
    thought: RefCell<Option<Rc<More>>>,
}

impl StepRow {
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
        Self {
            root,
            button,
            icon,
            name,
            preview,
            state,
            chevron,
            body,
            key: Cell::new(0),
            drawn: RefCell::default(),
            thought: RefCell::default(),
        }
    }

    /// Whether opening it would show more than the line does.
    fn has_more(step: &Step) -> bool {
        match step {
            Step::Call(call) => call.input.is_some() || call.output.is_some() || call.label() != call.title,
            Step::Thought(text) => !text.trim().is_empty(),
        }
    }

    fn update(&self, key: u64, step: &Step, links: &Links) {
        self.key.set(key);
        match step {
            Step::Call(call) => {
                self.icon.set_icon_name(Some(icon_of(&call.kind)));
                self.name.set_label(&call.label());
                self.preview.set_label(&call.preview(|uuid| links.title(uuid)));
            }
            Step::Thought(text) => {
                self.icon.set_icon_name(Some(icons::THINKING));
                self.name.set_label("Thinking");
                self.preview.set_label(&thought_preview(text));
            }
        }
        if self.drawn.borrow().as_ref() == Some(step) {
            return;
        }
        match step {
            Step::Call(call) => {
                only_class(&self.root, &STATES, class(call.status()));
                mark(&self.state, call.status());
            }
            Step::Thought(_) => {
                only_class(&self.root, &STATES, "");
                clear(&self.state);
                self.state.set_tooltip_text(None);
            }
        }
        self.chevron.set_visible(Self::has_more(step));
        self.drawn.replace(Some(step.clone()));
        if self.body.reveals_child() {
            self.fill();
        }
    }

    fn fill(&self) {
        match &*self.drawn.borrow() {
            Some(Step::Call(call)) => {
                self.thought.replace(None);
                self.body.set_child(Some(&call_body(call)));
            }
            Some(Step::Thought(text)) => {
                let known = self.thought.borrow().clone();
                let more = known.unwrap_or_else(|| {
                    let body = column("agent-thought", 6);
                    body.add_css_class("agent-indent");
                    let label = selectable("agent-thought-text", "", &["dimmed"]);
                    body.append(&label);
                    let more = More::new(move |text| label.set_label(text));
                    body.append(&more.button);
                    self.body.set_child(Some(&body));
                    self.thought.replace(Some(more.clone()));
                    more
                });
                more.set(text);
            }
            None => {}
        }
    }

    fn open(&self, open: bool) {
        let open = open && self.drawn.borrow().as_ref().is_some_and(Self::has_more);
        if open {
            self.fill();
        }
        self.body.set_reveal_child(open);
        if open {
            self.root.add_css_class("open")
        } else {
            self.root.remove_css_class("open")
        }
        expand(&self.button, &self.chevron, open);
    }
}

/// What went into a call and came out.
fn call_body(call: &ToolCall) -> gtk::Box {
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
    body
}

struct Inner {
    root: gtk::Box,
    button: gtk::Button,
    state: gtk::Box,
    chevron: gtk::Image,
    text: gtk::Label,
    list: gtk::Box,
    rows: RefCell<Vec<Rc<StepRow>>>,
    /// The key of the step that is open.
    current: Cell<Option<u64>>,
    /// The state its mark shows, and whether it is of thoughts alone.
    status: Cell<Option<(Status, bool)>>,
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
        let button = gtk::Button::builder().name("agent-tools-toggle").child(&head).halign(gtk::Align::Start).build();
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
            current: Cell::new(None),
            status: Cell::new(None),
        });
        let weak = Rc::downgrade(&inner);
        inner.button.connect_clicked(move |_| {
            if let Some(me) = weak.upgrade() {
                me.toggle();
            }
        });
        Self(inner)
    }
}

impl Inner {
    fn toggle(&self) {
        let open = !self.list.is_visible();
        self.list.set_visible(open);
        if open {
            self.root.add_css_class("open")
        } else {
            self.root.remove_css_class("open")
        }
        expand(&self.button, &self.chevron, open);
        // The row of a thought alone would only repeat the line.
        let alone = match &self.rows.borrow()[..] {
            [one] if matches!(&*one.drawn.borrow(), Some(Step::Thought(_))) => Some(one.key.get()),
            _ => None,
        };
        if open && alone.is_some() {
            self.show(alone);
        }
    }

    /// Open this step and close every other one.
    fn show(&self, key: Option<u64>) {
        for step in self.rows.borrow().iter() {
            step.open(key == Some(step.key.get()));
        }
        self.current.set(key);
    }
}

impl Rows for ToolsRow {
    fn widget(&self) -> gtk::Widget {
        self.0.root.clone().upcast()
    }

    fn update(&self, entry: &Entry, links: &Links) -> bool {
        let Entry::Tools { steps, thinking, .. } = entry else { return false };
        let me = &self.0;
        let all: Vec<Step> = steps.iter().map(|(_, step)| step.clone()).collect();
        let sum = summary(&all, *thinking);
        me.text.set_label(&sum.text);
        let now = Some((sum.status, sum.calls == 0));
        if me.status.replace(now) != now {
            only_class(&me.root, &STATES, class(sum.status));
            if now == Some((Status::Done, true)) {
                clear(&me.state);
                me.state.set_tooltip_text(None);
                me.state.append(&gtk::Image::from_icon_name(icons::THINKING));
            } else {
                mark(&me.state, sum.status);
            }
        }
        let mut rows = me.rows.borrow_mut();
        for (at, (key, step)) in steps.iter().enumerate() {
            if at == rows.len() {
                let new = Rc::new(StepRow::new());
                let (weak, row) = (Rc::downgrade(me), Rc::downgrade(&new));
                new.button.connect_clicked(move |_| {
                    let (Some(me), Some(row)) = (weak.upgrade(), row.upgrade()) else { return };
                    me.show(Some(row.key.get()).filter(|key| me.current.get() != Some(*key)));
                });
                me.list.append(&new.root);
                rows.push(new);
            }
            rows[at].update(*key, step, links);
        }
        for gone in rows.drain(steps.len()..) {
            me.list.remove(&gone.root);
        }
        true
    }
}
