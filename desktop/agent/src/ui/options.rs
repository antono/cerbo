//! The row above the feed: the model and the effort of the session, and how
//! full the agent's context window is.

use super::{clear, column, line, only_class, row, text, whole};
use crate::logic::choices;
use crate::logic::usage::{self, Level};
use crate::store::{Data, Store};
use cerbo_core::rpc::{AgentChoice, AgentChoiceKind, UsageReport};
use cerbo_ui::icons;
use cerbo_ui::widgets::{Choice, Picker, SizeBar};
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A `GtkDropDown` over [`Choice`]s.
pub struct Select {
    pub widget: gtk::DropDown,
    choices: Rc<RefCell<Vec<Choice>>>,
    setting: Rc<Cell<bool>>,
}

impl Select {
    pub fn new(name: &str, label: &str, on_pick: impl Fn(&str) + 'static) -> Self {
        let widget = gtk::DropDown::builder().name(name).tooltip_text(label).build();
        widget.update_property(&[gtk::accessible::Property::Label(label)]);
        let choices = Rc::<RefCell<Vec<Choice>>>::default();
        widget.set_list_factory(Some(&rows(&widget, &choices)));
        let setting = Rc::new(Cell::new(false));
        let (all, quiet) = (choices.clone(), setting.clone());
        widget.connect_selected_notify(move |w| {
            let id = all.borrow().get(w.selected() as usize).map(|c| c.id.clone());
            if let Some(id) = id.filter(|_| !quiet.get()) {
                on_pick(&id);
            }
        });
        Self { widget, choices, setting }
    }

    pub fn set(&self, choices: Vec<Choice>, current: Option<&str>) {
        self.setting.set(true);
        if *self.choices.borrow() != choices {
            let labels: Vec<&str> = choices.iter().map(|c| c.label.as_str()).collect();
            let model = gtk::StringList::new(&labels);
            // Before the model: its rows read them.
            self.choices.replace(choices);
            self.widget.set_model(Some(&model));
        }
        let at = self.choices.borrow().iter().position(|c| Some(c.id.as_str()) == current);
        self.widget.set_selected(at.map_or(gtk::INVALID_LIST_POSITION, |i| i as u32));
        self.setting.set(false);
    }
}

/// The rows of the open list: the label, below it what there is to say about
/// the choice, and a tick at the chosen one. The closed button shows only the
/// label.
fn rows(select: &gtk::DropDown, choices: &Rc<RefCell<Vec<Choice>>>) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    let tick = |select: &gtk::DropDown, item: &gtk::ListItem| {
        let Some(tick) = item.child().and_then(|c| c.last_child()) else { return };
        // Not hidden: the row must not change its width.
        tick.set_opacity(if select.selected() == item.position() { 1.0 } else { 0.0 });
    };
    let of = select.downgrade();
    factory.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let words = column("choice-words", 0);
        words.set_hexpand(true);
        words.append(&line("choice-label", "", &[]));
        words.append(&line("choice-detail", "", &["caption", "dimmed"]));
        let all = row("choice", 12);
        all.append(&words);
        all.append(&gtk::Image::from_icon_name(icons::CHECK));
        item.set_child(Some(&all));
        let Some(select) = of.upgrade() else { return };
        let item = item.downgrade();
        select.connect_selected_notify(move |select| {
            if let Some(item) = item.upgrade() {
                tick(select, &item);
            }
        });
    });
    let (of, all) = (select.downgrade(), choices.clone());
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let all = all.borrow();
        let (Some(choice), Some(select)) = (all.get(item.position() as usize), of.upgrade()) else { return };
        let Some(label) = item.child().and_then(|c| c.first_child()).and_then(|w| w.first_child()) else { return };
        let Some(below) = label.next_sibling().and_downcast::<gtk::Label>() else { return };
        // An id like its label says nothing more.
        let detail = choice.detail.as_deref().filter(|d| *d != choice.id);
        if let Some(label) = label.downcast_ref::<gtk::Label>() {
            label.set_label(&choice.label);
        }
        below.set_label(detail.unwrap_or(""));
        below.set_visible(detail.is_some());
        item.set_accessible_label(&choice.label);
        item.set_accessible_description(detail.unwrap_or(""));
        tick(&select, item);
    });
    factory
}

/// A button with the model's name, which opens the searchable list.
pub struct ModelButton {
    pub widget: gtk::MenuButton,
    picker: Picker,
    drawn: RefCell<Vec<Choice>>,
}

impl ModelButton {
    /// `name`: of the button; its list is `<name>-list`.
    pub fn new(name: &str, on_pick: impl Fn(&str) + 'static) -> Self {
        let picker = Picker::new(&format!("{name}-picker"), "Find a Model");
        let widget = picker.button(name, "Model");
        widget.set_tooltip_text(Some("Model"));
        picker.on_pick(move |choice| on_pick(&choice.id));
        Self { widget, picker, drawn: RefCell::default() }
    }

    pub fn set(&self, choices: Vec<Choice>, current: Option<&str>) {
        let label = current.and_then(|id| choices::label(&choices, id)).unwrap_or("Model");
        self.widget.set_label(label);
        self.widget.set_tooltip_text(Some(&format!("Model: {label}")));
        self.picker.set_current(current);
        if *self.drawn.borrow() != choices {
            self.picker.set_choices(choices.clone());
            self.drawn.replace(choices);
        }
    }
}

const LEVELS: [&str; 3] = ["ok", "filling", "full"];

/// How full the context window is, and what fills it.
struct Usage {
    pill: gtk::MenuButton,
    pill_text: gtk::Label,
    used: gtk::Label,
    share: gtk::Label,
    bar: SizeBar,
    /// What was spent, and the price.
    facts: gtk::Box,
    note: gtk::Label,
    estimated: gtk::Label,
    drawn: RefCell<Option<UsageReport>>,
}

fn level_class(level: Level) -> &'static str {
    match level {
        Level::Ok => "",
        Level::Filling => "warning",
        Level::Full => "error",
    }
}

impl Usage {
    fn new() -> Self {
        let content = row("context-pill-content", 6);
        content.append(&gtk::Image::from_icon_name(icons::CONTEXT));
        let pill_text = whole("context-pill-text", "", &["numeric"]);
        content.append(&pill_text);

        let body = column("context-summary", 12);
        for set in [
            gtk::Box::set_margin_start,
            gtk::Box::set_margin_end,
            gtk::Box::set_margin_top,
            gtk::Box::set_margin_bottom,
        ] {
            set(&body, 12);
        }
        let head = row("context-head", 12);
        let words = column("context-words", 0);
        words.set_hexpand(true);
        words.append(&line("context-title", "Context Window", &["heading"]));
        let used = line("context-used", "", &["dimmed", "numeric"]);
        words.append(&used);
        head.append(&words);
        let share = line("context-gauge", "", &["title-2", "numeric"]);
        head.append(&share);
        body.append(&head);
        let bar = SizeBar::new("context-part");
        bar.set_natural_width(258);
        body.append(bar.widget());
        let note =
            text("context-no-parts", "This agent tells only the total, not what fills it.", &["dimmed", "caption"]);
        note.set_max_width_chars(36);
        body.append(&note);
        let estimated = line("context-estimated", "The parts are estimated.", &["dimmed", "caption"]);
        body.append(&estimated);
        let facts = column("context-facts", 6);
        body.append(&facts);
        // As wide as fits a narrow window too. The pill is at the edge of the
        // window, so the popover ends where the pill does.
        let popover = gtk::Popover::builder()
            .name("context-popover")
            .halign(gtk::Align::End)
            .width_request(300)
            .child(&body)
            .build();
        let pill = gtk::MenuButton::builder().name("context-pill").child(&content).popover(&popover).build();
        pill.add_css_class("flat");
        Self { pill, pill_text, used, share, bar, facts, note, estimated, drawn: RefCell::default() }
    }

    fn set(&self, report: Option<&UsageReport>) {
        self.pill.set_visible(report.is_some());
        let Some(u) = report.filter(|u| self.drawn.borrow().as_ref() != Some(u)) else { return };
        let level = usage::level(u);
        self.pill_text.set_label(&usage::short(u));
        only_class(&self.pill, &LEVELS, level.class());
        only_class(&self.pill_text, &["warning", "error"], level_class(level));
        only_class(&self.share, &["warning", "error"], level_class(level));
        let long = usage::long(u);
        self.pill.set_tooltip_text(Some(&format!("Context: {long}")));
        self.used.set_label(&long);
        self.share.set_visible(usage::percent(u).is_some());
        self.share.set_label(&usage::short(u));
        self.bar.set_parts(&usage::parts(u));
        self.note.set_visible(u.parts.is_empty());
        self.estimated.set_visible(u.estimated && !u.parts.is_empty());
        clear(&self.facts);
        let spent = u.spent.map(|t| ("Spent in This Session", format!("{} tokens", usage::tokens(t))));
        let cost = u.cost_micro_usd.map(|c| ("Cost", usage::cost(c)));
        for (label, value) in spent.into_iter().chain(cost) {
            let fact = row("context-fact", 12);
            let name = line("context-fact-name", label, &[]);
            name.set_hexpand(true);
            fact.append(&name);
            fact.append(&line("context-fact-value", &value, &["numeric"]));
            self.facts.append(&fact);
        }
        self.facts.set_visible(self.facts.first_child().is_some());
        self.drawn.replace(Some(u.clone()));
    }
}

pub struct Options {
    root: gtk::Box,
    model: ModelButton,
    effort: Select,
    usage: Usage,
    /// The ids of the model and the effort option in this session.
    ids: Rc<RefCell<[Option<String>; 2]>>,
}

impl Options {
    pub fn new(store: &Store) -> Self {
        let ids = Rc::<RefCell<[Option<String>; 2]>>::default();
        let pick = |at: usize| {
            let (store, ids) = (store.clone(), ids.clone());
            move |value: &str| {
                let id = ids.borrow()[at].clone();
                if let Some(id) = id {
                    store.set_choice(&id, value);
                }
            }
        };
        let model = ModelButton::new("session-model", pick(0));
        let effort = Select::new("session-effort", "Effort", pick(1));
        let usage = Usage::new();
        let root = row("agent-options", 6);
        root.add_css_class("toolbar");
        // In a narrow panel the effort goes below the model: side by side
        // neither could be read.
        let choices = adw::WrapBox::builder().name("agent-choices").child_spacing(6).line_spacing(6).build();
        choices.set_hexpand(true);
        choices.append(&model.widget);
        choices.append(&effort.widget);
        root.append(&choices);
        usage.pill.set_valign(gtk::Align::Start);
        root.append(&usage.pill);
        Self { root, model, effort, usage, ids }
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.root.upcast_ref()
    }

    pub fn refresh(&self, d: &Data) {
        let find = |kind| choices::of_kind(d.choices(), kind).filter(|c: &&AgentChoice| !c.values.is_empty());
        let (model, effort) = (find(AgentChoiceKind::Model), find(AgentChoiceKind::Effort));
        self.ids.replace([model.map(|c| c.id.clone()), effort.map(|c| c.id.clone())]);
        self.model.widget.set_visible(model.is_some());
        self.effort.widget.set_visible(effort.is_some());
        if let Some(c) = model {
            self.model.set(choices::of_session(c), c.current.as_deref());
        }
        if let Some(c) = effort {
            self.effort.set(choices::of_session(c), c.current.as_deref());
        }
        self.usage.set(d.view.usage.as_ref());
        self.root.set_visible(model.is_some() || effort.is_some() || d.view.usage.is_some());
    }
}
