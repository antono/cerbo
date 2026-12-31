//! The search window: objects by title, the text of pages, and the app's
//! commands, told apart by the first character of the field.

mod commands;
mod list;
mod objects;
mod query;
mod text;

pub use text::BUSY;

use crate::dialog::{close_on_press_outside, escape, is_enter, key_hint, name_it};
use adw::prelude::*;
use cerbo_core::object::ObjectType;
use cerbo_core::search_history::Ranked;
use cerbo_core::semantic::HybridResults;
use cerbo_services::{IndexError, ServiceError};
use cerbo_ui::actions::Action;
use cerbo_ui::{AppMsg, AreaCx, Change, Mode as PageMode, News, OpenHow, OpenRequest, Subscription, icons};
use gtk::{gdk, glib};
use list::{Aside, ResultList, Row, Snippet};
use objects::{Hit, Sources};
use query::Mode;
use relm4::{Component, ComponentParts, ComponentSender};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use text::{Meaning, Status, TextSearch};

pub const NAME: &str = "search-dialog";

/// The commands run lately, the last one first. Forgotten when the app ends.
pub type Recent = Rc<RefCell<Vec<&'static str>>>;

pub struct Init {
    pub cx: AreaCx,
    /// Typed already: `>` for commands.
    pub prefill: String,
    pub recent: Recent,
}

pub struct Search {
    cx: AreaCx,
    recent: Recent,
    history: Vec<Ranked>,
    text: TextSearch,
    /// What the rows are, in their order.
    hits: Vec<Hit>,
    commands: Vec<Action>,
    /// A page is being made.
    creating: bool,
    /// The person moved the mark since the last key: it stays on its row.
    moved: bool,
    list: ResultList,
    ui: Ui,
    _news: Subscription,
}

struct Ui {
    field: gtk::SearchEntry,
    /// The part of the field that has the focus.
    input: gtk::Widget,
    modes: adw::ToggleGroup,
    busy: adw::Spinner,
    note: gtk::Label,
    /// Turns on search by meaning.
    enable: gtk::Button,
    pages: gtk::Stack,
    nothing: adw::StatusPage,
    create: gtk::Button,
    hints: Vec<(gtk::Box, &'static [Mode])>,
}

#[derive(Debug)]
pub enum Msg {
    /// The text of the field changed.
    Typed,
    Choose(Mode),
    /// Take this text, as if the window was just opened.
    Prefill(String),
    Step(i64),
    Enter,
    CtrlEnter,
    Pick(u32),
    Create,
    Created(Result<String, ServiceError>),
    History(Vec<Ranked>),
    /// The state changed: lists or conditions of commands.
    Refresh,
    /// The pause after a key is over.
    Ask(u64),
    Answer(u64, Result<HybridResults, IndexError>),
    /// Turn on search by meaning.
    Enable,
    /// The vault it was turned on in.
    Enabled(String, Result<(), IndexError>),
}

impl Component for Search {
    type Init = Init;
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    type Root = adw::Dialog;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::Dialog::builder()
            .title("Search")
            .content_width(600)
            .content_height(520)
            .width_request(300)
            .height_request(200)
            .build()
    }

    fn init(init: Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let Init { cx, prefill, recent } = init;
        let (ui, list) = build(&cx, &root, &sender);
        let input = sender.input_sender().clone();
        let news = cx.events.subscribe(move |news| {
            if let News::State(Change::Lists | Change::Main | Change::Git | Change::Theme | Change::Zoom) = news {
                input.emit(Msg::Refresh);
            }
        });
        if let Some(vault) = cx.state.read().vault.clone() {
            let input = sender.input_sender().clone();
            cx.ask(
                move |s| s.search_history(&vault),
                move |r| match r {
                    Ok(history) => input.emit(Msg::History(history)),
                    Err(e) => eprintln!("search_history: {e}"),
                },
            );
        }
        let mut model = Search {
            cx,
            recent,
            history: Vec::new(),
            text: TextSearch::default(),
            hits: Vec::new(),
            commands: Vec::new(),
            creating: false,
            moved: false,
            list,
            ui,
            _news: news,
        };
        model.set_query(&prefill);
        model.refresh();
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, sender: ComponentSender<Self>, _: &Self::Root) {
        match msg {
            Msg::Typed => {
                let query = self.query();
                let term = if Mode::of(&query) == Mode::Text { query::term(&query) } else { "" };
                if let Some(question) = self.text.typed(term) {
                    let input = sender.input_sender().clone();
                    glib::timeout_add_local_once(text::PAUSE, move || input.emit(Msg::Ask(question)));
                }
                self.moved = false;
                self.refresh();
            }
            Msg::Choose(mode) => {
                let query = self.query();
                if Mode::of(&query) != mode {
                    self.set_query(&query::with_mode(&query, mode));
                }
            }
            Msg::Prefill(text) => self.set_query(&text),
            Msg::Step(by) => {
                self.moved = true;
                self.list.step(by);
            }
            Msg::Enter => match self.list.marked() {
                Some(row) => self.pick(row),
                None if self.mode() == Mode::Objects => self.create(&sender),
                None => {}
            },
            Msg::CtrlEnter if self.mode() == Mode::Objects => self.create(&sender),
            Msg::CtrlEnter => {}
            Msg::Pick(row) => self.pick(row),
            Msg::Create => self.create(&sender),
            Msg::Created(result) => self.created(result),
            Msg::History(history) => {
                self.history = history;
                self.refresh();
            }
            Msg::Refresh => self.refresh(),
            Msg::Ask(question) => self.ask_text(question, &sender),
            Msg::Answer(question, answer) => {
                if self.text.answered(question, answer) {
                    self.refresh();
                }
            }
            Msg::Enable => self.enable(&sender),
            Msg::Enabled(vault, _) if self.cx.state.read().vault.as_ref() != Some(&vault) => {
                // The open vault was not meant.
                self.text.meaning = Meaning::Unchanged;
                self.refresh();
            }
            Msg::Enabled(_, result) => {
                self.text.meaning = match result {
                    Ok(()) => {
                        // Not true any more, though the next answer takes a moment.
                        self.text.last.iter_mut().for_each(|last| last.note = None);
                        Meaning::Unchanged
                    }
                    Err(IndexError::Busy) => Meaning::Failed(BUSY.into()),
                    Err(e) => Meaning::Failed(e.to_string()),
                };
                // The same words again, now by meaning too.
                sender.input(Msg::Typed);
            }
        }
    }
}

impl Search {
    fn query(&self) -> String {
        self.ui.field.text().into()
    }

    fn mode(&self) -> Mode {
        Mode::of(&self.ui.field.text())
    }

    /// Put a text into the field with the caret after it.
    fn set_query(&self, text: &str) {
        self.ui.field.set_text(text);
        // Before the window is shown there is no focus to give.
        if self.ui.input.root().is_some() {
            focus_end(&self.ui.input);
        }
    }

    fn close(&self) {
        self.cx.dialogs.close(NAME);
    }

    // ── What is shown ──────────────────────────────────────────────────────

    /// Show what the field asks for.
    fn refresh(&mut self) {
        let query = self.query();
        let mode = Mode::of(&query);
        let term = query::term(&query);
        let rows = match mode {
            Mode::Objects => self.object_rows(term),
            Mode::Text => self.text_rows(term),
            Mode::Commands => self.command_rows(term),
        };
        self.list.show(rows, self.moved);

        let ui = &self.ui;
        ui.field.set_placeholder_text(Some(mode.placeholder()));
        ui.input.update_property(&[gtk::accessible::Property::Label(mode.field_name())]);
        if ui.modes.active_name().as_deref() != Some(mode.id()) {
            ui.modes.set_active_name(Some(mode.id()));
        }
        for (hint, modes) in &ui.hints {
            hint.set_visible(modes.contains(&mode));
        }
        let busy = mode == Mode::Text && self.text.status == Status::Busy;
        ui.busy.set_visible(busy);
        let note = if mode == Mode::Text { self.text.note() } else { None };
        show_note(&ui.note, note.as_deref());
        let can_enable = mode == Mode::Text && self.text.can_enable();
        // A button that goes with the focus leaves no key to the window.
        if !can_enable && ui.enable.has_focus() {
            focus_end(&ui.input);
        }
        ui.enable.set_visible(can_enable);

        let empty = self.list.is_empty();
        // Nothing is known yet, or the note says why there is no answer.
        let unknown = busy || mode == Mode::Text && matches!(self.text.status, Status::Failed(_));
        if empty && !unknown {
            let has_vault = self.cx.state.read().vault.is_some();
            let (title, text) = match mode {
                _ if !has_vault && mode != Mode::Commands => {
                    ("No Vault Open", "Open a vault to search its pages.".to_owned())
                }
                Mode::Objects if term.is_empty() => ("No Pages Yet", "Type a title to create a page.".to_owned()),
                Mode::Objects => ("No Results Found", format!("Nothing found matching “{term}”")),
                Mode::Text if term.is_empty() => {
                    ("Search Text of Pages", "Type to search the text of pages".to_owned())
                }
                Mode::Text => ("No Results Found", format!("No page says “{term}”")),
                Mode::Commands => ("No Results Found", format!("No commands match “{term}”")),
            };
            ui.nothing.set_title(title);
            ui.nothing.set_description(Some(&escape(&text)));
            ui.create.set_visible(mode == Mode::Objects && !term.is_empty() && has_vault);
            if let Some(label) = ui.create.child().and_downcast::<gtk::Label>() {
                label.set_label(&format!("Create Page “{term}”"));
            }
        }
        ui.pages.set_visible_child_name(match (empty, unknown) {
            (false, _) => "list",
            (true, false) => "nothing",
            (true, true) => "unknown",
        });
    }

    fn with_sources<T>(&self, f: impl FnOnce(Sources) -> T) -> T {
        let state = self.cx.state.read();
        f(Sources { objects: &state.objects, views: &state.views, history: &self.history })
    }

    fn object_rows(&mut self, term: &str) -> Vec<Row> {
        self.hits = self.with_sources(|s| objects::search(term, s, objects::LIMIT));
        self.hits
            .iter()
            .map(|h| Row {
                id: h.uuid.clone(),
                icon: h.icon(),
                title: h.title.clone(),
                aside: h.type_name().map(Aside::Type),
                ..Row::default()
            })
            .collect()
    }

    fn text_rows(&mut self, term: &str) -> Vec<Row> {
        let note = |uuid: &str, title: &str| Hit {
            uuid: uuid.into(),
            title: title.into(),
            object_type: ObjectType::Note,
            file: None,
        };
        let plain = |h: &Hit| Row { id: h.uuid.clone(), icon: icons::NOTE, title: h.title.clone(), ..Row::default() };
        if term.is_empty() {
            self.hits = self.with_sources(|s| objects::visited_notes(s, text::LIMIT));
            return self.hits.iter().map(plain).collect();
        }
        let found = self.text.last.as_ref().map_or(&[][..], |r| &r.hits);
        self.hits = found.iter().map(|h| note(&h.uuid, &h.title)).collect();
        let snippet = |text: &String| {
            // The lines of the page are no lines of the snippet.
            let text = text.replace(['\n', '\r'], " ");
            Snippet { bold: text::marked(&text, term), text }
        };
        found
            .iter()
            .zip(&self.hits)
            .map(|(h, hit)| Row { section: h.section.clone(), snippet: h.snippet.as_ref().map(snippet), ..plain(hit) })
            .collect()
    }

    fn command_rows(&mut self, term: &str) -> Vec<Row> {
        let actions = self.cx.actions.all();
        let (found, rows) = self.cx.with_env(|env| {
            let found = commands::matching(term, &actions, env, &self.recent.borrow());
            let row = |a: &Action| Row {
                id: a.id.into(),
                icon: a.icon(env),
                title: a.label(env),
                aside: a.hotkey.as_ref().map(|k| Aside::Hotkey(k.text())),
                ..Row::default()
            };
            let rows = found.iter().map(row).collect();
            (found, rows)
        });
        self.commands = found;
        rows
    }

    // ── What is done ───────────────────────────────────────────────────────

    fn ask_text(&self, question: u64, sender: &ComponentSender<Self>) {
        let Some(vault) = self.cx.state.read().vault.clone().filter(|_| self.text.is_newest(question)) else { return };
        let term = query::term(&self.query()).to_owned();
        let input = sender.input_sender().clone();
        self.cx.ask(
            move |s| s.search_text(&vault, &term, text::LIMIT),
            move |answer| input.emit(Msg::Answer(question, answer)),
        );
    }

    fn enable(&mut self, sender: &ComponentSender<Self>) {
        let Some(vault) = self.cx.state.read().vault.clone().filter(|_| self.text.can_enable()) else { return };
        self.text.meaning = Meaning::Enabling;
        let input = sender.input_sender().clone();
        let asked = vault.clone();
        // Also when another vault is opened meanwhile, or it would never end.
        self.cx.ask_always(
            move |s| s.embeddings_refresh(&vault).map(drop),
            move |result| input.emit(Msg::Enabled(asked, result)),
        );
        self.refresh();
    }

    fn pick(&self, row: u32) {
        let row = row as usize;
        if self.mode() == Mode::Commands {
            if let Some(action) = self.commands.get(row) {
                self.run(action);
            }
        } else if let Some(hit) = self.hits.get(row) {
            self.close();
            self.record(hit.uuid.clone());
            self.cx.send(AppMsg::open(&hit.uuid));
        }
    }

    fn run(&self, action: &Action) {
        commands::note_run(&mut self.recent.borrow_mut(), action.id);
        // A search command only changes the mode of this window.
        let prefill = match action.id {
            "search.pages" => Some(""),
            "search.text" => Some("?"),
            _ => None,
        };
        if let Some(prefill) = prefill {
            return self.set_query(prefill);
        }
        // Closed first, so that the focus stays in a dialog the action opens.
        self.close();
        self.cx.run_action(action.id);
    }

    /// Count a visit. The object opens whether or not this works.
    fn record(&self, uuid: String) {
        let Some(vault) = self.cx.state.read().vault.clone() else { return };
        self.cx.write(
            move |s| s.search_history_record(&vault, &uuid),
            |r| {
                if let Err(e) = r {
                    eprintln!("Error: the search history was not saved: {e}");
                }
            },
        );
    }

    /// Make a page with the typed title, or open the one that has it.
    fn create(&mut self, sender: &ComponentSender<Self>) {
        let title = self.query().trim().to_owned();
        let state = self.cx.state.read();
        let Some(vault) = state.vault.clone() else { return };
        if title.is_empty() || self.creating {
            return;
        }
        let wanted = title.to_lowercase();
        let same = |o: &&cerbo_core::object::ObjectEntry| {
            o.object_type == ObjectType::Note && o.title.to_lowercase() == wanted
        };
        let existing = state.objects.iter().find(same).map(|o| o.uuid.clone());
        drop(state);
        if let Some(uuid) = existing {
            self.close();
            return self.cx.send(AppMsg::open(uuid));
        }
        self.creating = true;
        let input = sender.input_sender().clone();
        self.cx.write(move |s| s.page_create(&vault, &title, None), move |r| input.emit(Msg::Created(r)));
    }

    fn created(&mut self, result: Result<String, ServiceError>) {
        self.creating = false;
        match result {
            Ok(uuid) => {
                self.close();
                let how = OpenHow { mode: Some(PageMode::Write), ..Default::default() };
                self.cx.send(AppMsg::Open(OpenRequest { vault: None, uuid, how }));
            }
            // The window stays: the title is not lost.
            Err(e) => show_note(&self.ui.note, Some(&format!("Could not create the page: {e}"))),
        }
    }
}

fn show_note(label: &gtk::Label, text: Option<&str>) {
    let text = text.unwrap_or_default();
    if label.is_visible() == text.is_empty() || label.label() != text {
        label.set_label(text);
        label.set_visible(!text.is_empty());
        if !text.is_empty() {
            label.announce(text, gtk::AccessibleAnnouncementPriority::Medium);
        }
    }
}

/// Focus without selecting the text: a typed key must not replace the `>`.
fn focus_end(input: &gtk::Widget) {
    match input.downcast_ref::<gtk::Text>() {
        Some(text) => {
            text.grab_focus_without_selecting();
            text.set_position(-1);
        }
        None => {
            input.grab_focus();
        }
    }
}

fn build(cx: &AreaCx, dialog: &adw::Dialog, sender: &ComponentSender<Search>) -> (Ui, ResultList) {
    let emit = |msg: fn() -> Msg| {
        let input = sender.input_sender().clone();
        move || input.emit(msg())
    };

    let modes = adw::ToggleGroup::builder().name("search-modes").build();
    for mode in Mode::ALL {
        modes.add(adw::Toggle::builder().name(mode.id()).label(mode.label()).build());
    }
    name_it(&modes, "Search for");
    let input = sender.input_sender().clone();
    modes.connect_active_name_notify(move |modes| {
        if let Some(mode) = modes.active_name().and_then(|n| Mode::from_id(&n)) {
            input.emit(Msg::Choose(mode));
        }
    });

    let busy = adw::Spinner::builder().name("search-text-busy").visible(false).build();
    name_it(&busy, "Searching");
    let header = adw::HeaderBar::builder().title_widget(&modes).build();
    header.pack_start(&busy);

    let field = gtk::SearchEntry::builder()
        .name("search-input")
        // The text search has a pause of its own.
        .search_delay(0)
        .hexpand(true)
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(6)
        .build();
    let focus: gtk::Widget = field.delegate().map_or_else(|| field.clone().upcast(), |d| d.upcast());
    focus.update_property(&[gtk::accessible::Property::Autocomplete(gtk::AccessibleAutocomplete::List)]);
    let typed = emit(|| Msg::Typed);
    field.connect_changed(move |_| typed());

    let input = sender.input_sender().clone();
    let list = ResultList::new(&focus, move |row| input.emit(Msg::Pick(row)));

    let note = gtk::Label::builder()
        .name("search-text-note")
        .wrap(true)
        .xalign(0.0)
        .hexpand(true)
        .css_classes(["caption", "dimmed"])
        .visible(false)
        .build();
    let enable = gtk::Button::builder()
        .name("search-enable-meaning")
        .label("Enable")
        .tooltip_text("Turn On Search by Meaning")
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    let turn_on = emit(|| Msg::Enable);
    enable.connect_clicked(move |_| turn_on());
    let said = gtk::Box::builder().spacing(12).margin_start(18).margin_end(18).margin_bottom(6).build();
    said.append(&note);
    said.append(&enable);
    note.bind_property("visible", &said, "visible").sync_create().build();

    let create = gtk::Button::builder()
        .name("search-create")
        .child(&gtk::Label::builder().ellipsize(gtk::pango::EllipsizeMode::Middle).build())
        .halign(gtk::Align::Center)
        .css_classes(["pill", "suggested-action"])
        .build();
    let create_page = emit(|| Msg::Create);
    create.connect_clicked(move |_| create_page());
    let nothing = adw::StatusPage::builder()
        .name("search-nothing")
        .icon_name(icons::SEARCH)
        .child(&create)
        .css_classes(["compact"])
        .build();

    let pages = gtk::Stack::builder().vexpand(true).build();
    pages.add_named(list.widget(), Some("list"));
    pages.add_named(&nothing, Some("nothing"));
    pages.add_named(&gtk::Box::default(), Some("unknown"));

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&said);
    content.append(&pages);

    let footer = adw::WrapBox::builder()
        .name("search-hints")
        .child_spacing(18)
        .line_spacing(6)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(12)
        .build();
    let hints: Vec<(gtk::Box, &'static [Mode])> = vec![
        (key_hint("Up Down", "to navigate"), &Mode::ALL),
        (key_hint("Return", "to open"), &[Mode::Objects, Mode::Text]),
        (key_hint("Return", "to run"), &[Mode::Commands]),
        (key_hint("<Control>Return", "to create"), &[Mode::Objects]),
        (key_hint("question", "for text"), &[Mode::Objects]),
        (key_hint("greater", "for commands"), &[Mode::Objects, Mode::Text]),
        (key_hint("Escape", "to close"), &Mode::ALL),
    ];
    hints.iter().for_each(|(hint, _)| footer.append(hint));

    let view = adw::ToolbarView::builder().content(&content).build();
    view.add_top_bar(&header);
    view.add_top_bar(&field);
    view.add_bottom_bar(&footer);
    dialog.set_child(Some(&view));
    dialog.set_focus(Some(&focus));

    // A phone has no keys to hint at, and a low window no room: there the
    // button to create a page must fit too. The last one that fits applies.
    for (small, low) in [("max-width: 500sp", false), ("max-height: 360sp", true)] {
        if let Ok(condition) = adw::BreakpointCondition::parse(small) {
            let breakpoint = adw::Breakpoint::new(condition);
            breakpoint.add_setter(&footer, "visible", Some(&false.to_value()));
            if low {
                breakpoint.add_setter(&nothing, "icon-name", Some(&None::<&str>.to_value()));
            }
            dialog.add_breakpoint(breakpoint);
        }
    }

    // The window gives the field its first focus, and GTK then selects the
    // text: the first key would replace the `>`. This runs before that key.
    let first = Cell::new(true);
    focus.connect_has_focus_notify(move |input| {
        if first.replace(false) {
            let input = input.downgrade();
            glib::idle_add_local_full(glib::Priority::HIGH, move || {
                if let Some(input) = input.upgrade() {
                    focus_end(&input);
                }
                glib::ControlFlow::Break
            });
        }
    });
    take_keys(cx, &view, &focus, sender);
    close_on_press_outside(cx, NAME, dialog, view.upcast_ref());
    (Ui { field, input: focus, modes, busy, note, enable, pages, nothing, create, hints }, list)
}

/// The keys of the list, before the field would move its caret.
fn take_keys(cx: &AreaCx, view: &adw::ToolbarView, field: &gtk::Widget, sender: &ComponentSender<Search>) {
    // While an input method composes a word, Enter and the arrows are its own.
    let composing = Rc::new(Cell::new(false));
    if let Some(text) = field.downcast_ref::<gtk::Text>() {
        let composing = composing.clone();
        text.connect_preedit_changed(move |_, preedit| composing.set(!preedit.is_empty()));
    }
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (input, dialogs, field) = (sender.input_sender().clone(), cx.dialogs.clone(), field.downgrade());
    keys.connect_key_pressed(move |_, key, _, state| {
        let held =
            state & (gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK);
        let plain = held.is_empty();
        if composing.get() {
            return glib::Propagation::Proceed;
        }
        // Enter on a button is that button's.
        let in_field = field.upgrade().is_some_and(|f| f.has_focus());
        let msg = match key {
            gdk::Key::Down | gdk::Key::KP_Down if plain && in_field => Msg::Step(1),
            gdk::Key::Up | gdk::Key::KP_Up if plain && in_field => Msg::Step(-1),
            key if is_enter(key) && plain && in_field => Msg::Enter,
            key if is_enter(key) && held == gdk::ModifierType::CONTROL_MASK => Msg::CtrlEnter,
            gdk::Key::Escape if plain => {
                dialogs.close(NAME);
                return glib::Propagation::Stop;
            }
            _ => return glib::Propagation::Proceed,
        };
        input.emit(msg);
        glib::Propagation::Stop
    });
    view.add_controller(keys);
}
