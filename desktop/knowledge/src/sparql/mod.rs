//! The SPARQL console: a query over the vault's graph and its answer.

mod result;
mod table;

use crate::dialog::{close_on_press_outside, is_enter, name_it};
use adw::prelude::*;
use cerbo_core::object::ObjectType;
use cerbo_core::ui_settings::UiSettings;
use cerbo_services::IndexError;
use cerbo_services::local::SparqlResult;
use cerbo_ui::{AppMsg, AreaCx};
use gtk::{gdk, glib};
use relm4::{Component, ComponentParts, ComponentSender};
use result::{EXAMPLE, Names, Outcome, error_text, row_count};
use sourceview5::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub const NAME: &str = "sparql-dialog";

/// The query run last, also across starts of the app; `None` before the first.
pub type LastQuery = Rc<RefCell<Option<String>>>;

pub struct Init {
    pub cx: AreaCx,
    pub last: LastQuery,
}

pub struct Console {
    cx: AreaCx,
    last: LastQuery,
    running: bool,
    ui: Ui,
}

struct Ui {
    text: sourceview5::Buffer,
    field: sourceview5::View,
    run: gtk::Button,
    /// In the place of the result after a query that failed.
    error: gtk::Label,
    result: gtk::ScrolledWindow,
    status: gtk::Label,
    cut: gtk::Label,
}

#[derive(Debug)]
pub enum Msg {
    /// The query was edited.
    Edited,
    Run,
    /// The answer and the vault it is about.
    Answer(String, Result<SparqlResult, IndexError>),
    Open(String),
}

impl Component for Console {
    type Init = Init;
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    type Root = adw::Dialog;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::Dialog::builder()
            .title("SPARQL Console")
            .content_width(960)
            .content_height(640)
            .width_request(300)
            .height_request(200)
            .build()
    }

    fn init(init: Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let Init { cx, last } = init;
        let ui = build(&cx, &root, &sender);
        ui.text.set_text(last.borrow().as_deref().unwrap_or(EXAMPLE));
        ui.text.place_cursor(&ui.text.end_iter());
        let model = Console { cx, last, running: false, ui };
        model.say("Run a query to see results.");
        model.allow_run();
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, sender: ComponentSender<Self>, _: &Self::Root) {
        match msg {
            Msg::Edited => self.allow_run(),
            Msg::Run => self.run(&sender),
            Msg::Answer(vault, answer) => {
                self.running = false;
                self.allow_run();
                self.answered(&vault, answer, &sender);
            }
            Msg::Open(uuid) => {
                self.cx.dialogs.close(NAME);
                self.cx.send(AppMsg::open(uuid));
            }
        }
    }
}

impl Console {
    fn query(&self) -> String {
        let (start, end) = self.ui.text.bounds();
        self.ui.text.text(&start, &end, true).into()
    }

    fn allow_run(&self) {
        let has_vault = self.cx.state.read().vault.is_some();
        self.ui.run.set_label(if self.running { "Running…" } else { "Run" });
        let can = !self.running && has_vault && !self.query().trim().is_empty();
        // A button that goes grey loses the focus, and then no key reaches the
        // dialog, not even Esc.
        if !can && self.ui.run.has_focus() {
            self.ui.field.grab_focus();
        }
        self.ui.run.set_sensitive(can);
    }

    fn run(&mut self, sender: &ComponentSender<Self>) {
        let query = self.query();
        let Some(vault) = self.cx.state.read().vault.clone() else { return };
        if self.running || query.trim().is_empty() {
            return;
        }
        self.running = true;
        self.allow_run();
        // Kept also when the query fails: it is what the person works on.
        self.last.replace(Some(query.clone()));
        let kept = UiSettings { last_sparql_query: Some(query.clone()), ..Default::default() };
        self.cx.write(
            move |s| s.ui_settings_save(&kept),
            |r| {
                if let Err(e) = r {
                    eprintln!("Error: the last query was not saved: {e}");
                }
            },
        );
        let input = sender.input_sender().clone();
        let about = vault.clone();
        self.cx.ask_always(move |s| s.sparql(&vault, &query), move |answer| input.emit(Msg::Answer(about, answer)));
    }

    /// A line in the place of the result.
    fn say(&self, text: &str) {
        let label = gtk::Label::builder()
            .name("sparql-message")
            .label(text)
            .wrap(true)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(12)
            .css_classes(["dimmed"])
            .build();
        self.ui.result.set_child(Some(&label));
    }

    /// How large the result is. An empty line would push the hint aside.
    fn count(&self, text: &str) {
        self.ui.status.set_label(text);
        self.ui.status.set_visible(!text.is_empty());
    }

    fn answered(&self, vault: &str, answer: Result<SparqlResult, IndexError>, sender: &ComponentSender<Self>) {
        let ui = &self.ui;
        ui.cut.set_visible(false);
        let mut status = String::new();
        let result = match answer {
            Ok(result) => result,
            Err(e) => {
                let text = error_text(&e);
                ui.error.set_label(&text);
                ui.result.set_child(Some(&ui.error));
                ui.error.announce(&text, gtk::AccessibleAnnouncementPriority::High);
                self.count("");
                return;
            }
        };
        let outcome = {
            let state = self.cx.state.read();
            let notes = state.objects.iter().filter(|o| o.object_type == ObjectType::Note);
            let names = Names {
                vault,
                prefixes: &state.prefixes,
                notes: notes.map(|o| (o.uuid.to_lowercase(), o.title.as_str())).collect(),
            };
            names.outcome(result)
        };
        let cut = |limit: Option<usize>, what: &str| {
            if let Some(limit) = limit {
                ui.cut.set_label(&format!("The result was truncated: only the first {limit} {what} are shown."));
                ui.cut.set_visible(true);
            }
        };
        match outcome {
            Outcome::Boolean(answer) => {
                status = answer.to_string();
                let label = gtk::Label::builder()
                    .name("sparql-boolean")
                    .label(&status)
                    .selectable(true)
                    .css_classes(["title-2", "monospace"])
                    .build();
                ui.result.set_child(Some(&label));
            }
            Outcome::Turtle { text, truncated } => {
                cut(truncated, "triples");
                let text = if text.trim().is_empty() { "# Empty graph" } else { &text };
                ui.result.set_child(Some(&turtle(text)));
            }
            Outcome::Table { columns, rows, truncated } => {
                status = row_count(rows.len());
                cut(truncated, "rows");
                if rows.is_empty() {
                    self.say("No results.");
                } else {
                    let input = sender.input_sender().clone();
                    ui.result.set_child(Some(&table::build(&columns, rows, move |uuid| input.emit(Msg::Open(uuid)))));
                }
            }
        }
        self.count(&status);
        if !status.is_empty() {
            ui.status.announce(&status, gtk::AccessibleAnnouncementPriority::Medium);
        }
    }
}

/// Follow the light or dark style with the text colours.
fn follow_style(buffer: &sourceview5::Buffer) {
    fn apply(buffer: &sourceview5::Buffer, dark: bool) {
        let name = if dark { "Adwaita-dark" } else { "Adwaita" };
        buffer.set_style_scheme(sourceview5::StyleSchemeManager::default().scheme(name).as_ref());
    }
    let style = adw::StyleManager::default();
    apply(buffer, style.is_dark());
    let weak = buffer.downgrade();
    let handler = style.connect_dark_notify(move |style| {
        if let Some(buffer) = weak.upgrade() {
            apply(&buffer, style.is_dark());
        }
    });
    let handler = RefCell::new(Some(handler));
    buffer.add_weak_ref_notify_local(move || {
        if let Some(handler) = handler.take() {
            adw::StyleManager::default().disconnect(handler);
        }
    });
}

fn source_view(buffer: &sourceview5::Buffer) -> sourceview5::View {
    let view = sourceview5::View::with_buffer(buffer);
    view.set_monospace(true);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_top_margin(12);
    view.set_bottom_margin(12);
    view.set_left_margin(12);
    view.set_right_margin(12);
    // Tab goes to the next widget: this is a field, not an editor.
    view.set_accepts_tab(false);
    view
}

fn turtle(text: &str) -> sourceview5::View {
    let buffer = sourceview5::Buffer::new(None);
    buffer.set_language(sourceview5::LanguageManager::default().language("turtle").as_ref());
    follow_style(&buffer);
    buffer.set_text(text);
    let view = source_view(&buffer);
    view.set_widget_name("sparql-turtle");
    view.set_editable(false);
    name_it(&view, "Turtle");
    view
}

fn build(cx: &AreaCx, dialog: &adw::Dialog, sender: &ComponentSender<Console>) -> Ui {
    let text = sourceview5::Buffer::new(None);
    text.set_language(sourceview5::LanguageManager::default().language("sparql").as_ref());
    follow_style(&text);
    let input = sender.input_sender().clone();
    text.connect_changed(move |_| input.emit(Msg::Edited));
    let field = source_view(&text);
    field.set_widget_name("sparql-query");
    name_it(&field, "SPARQL query");
    let field_scroll = gtk::ScrolledWindow::builder().child(&field).min_content_height(72).build();

    let run = gtk::Button::builder().name("sparql-run").label("Run").css_classes(["suggested-action"]).build();
    run.set_tooltip_text(Some("Run (Ctrl+Enter)"));
    let input = sender.input_sender().clone();
    run.connect_clicked(move |_| input.emit(Msg::Run));
    let header = adw::HeaderBar::new();
    header.pack_start(&run);

    let error = gtk::Label::builder()
        .name("sparql-error")
        .xalign(0.0)
        .yalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .selectable(true)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .css_classes(["error"])
        .accessible_role(gtk::AccessibleRole::Alert)
        .build();
    let result = gtk::ScrolledWindow::builder().name("sparql-result").vexpand(true).build();

    let panes = gtk::Paned::builder()
        .orientation(gtk::Orientation::Vertical)
        .start_child(&field_scroll)
        .end_child(&result)
        .resize_start_child(false)
        .shrink_start_child(false)
        .shrink_end_child(false)
        .position(150)
        .build();

    let caption =
        |name: &str| gtk::Label::builder().name(name).xalign(0.0).wrap(true).css_classes(["caption", "dimmed"]).build();
    let hint = caption("sparql-hint");
    hint.set_label("Ctrl + ↵ to run · read-only, prefixes predeclared");
    let status = caption("sparql-status");
    status.add_css_class("numeric");
    status.set_visible(false);
    let cut = caption("sparql-truncated");
    cut.set_visible(false);
    let footer = adw::WrapBox::builder()
        .child_spacing(18)
        .line_spacing(6)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(12)
        .build();
    footer.append(&status);
    footer.append(&cut);
    footer.append(&hint);

    let view = adw::ToolbarView::builder()
        .content(&panes)
        .top_bar_style(adw::ToolbarStyle::RaisedBorder)
        .bottom_bar_style(adw::ToolbarStyle::RaisedBorder)
        .build();
    view.add_top_bar(&header);
    view.add_bottom_bar(&footer);
    dialog.set_child(Some(&view));
    dialog.set_focus(Some(&field));

    // A phone has no Ctrl key.
    if let Ok(condition) = adw::BreakpointCondition::parse("max-width: 500sp") {
        let narrow = adw::Breakpoint::new(condition);
        narrow.add_setter(&hint, "visible", Some(&false.to_value()));
        dialog.add_breakpoint(narrow);
    }

    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let input = sender.input_sender().clone();
    let dialogs = cx.dialogs.clone();
    keys.connect_key_pressed(move |_, key, _, state| {
        let held =
            state & (gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK);
        if is_enter(key) && held == gdk::ModifierType::CONTROL_MASK {
            input.emit(Msg::Run);
        } else if key == gdk::Key::Escape && held.is_empty() {
            dialogs.close(NAME);
        } else {
            return glib::Propagation::Proceed;
        }
        glib::Propagation::Stop
    });
    view.add_controller(keys);
    close_on_press_outside(cx, NAME, dialog, view.upcast_ref());
    Ui { text, field, run, error, result, status, cut }
}
