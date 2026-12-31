//! The dialogs of a database: names, a table's class, a column, a row.

use super::around::PICKER_TYPES;
use super::cell_picker::pick;
use super::draft::{Draft, OptionRow};
use super::values::{TYPES, cell_view, duration_words, editor_text, refusal, stored_value};
use super::world::World;
use adw::prelude::*;
use cerbo_core::database::{CLASS_TYPES, Column, Database, MULTIPLE_TYPES};
use cerbo_ui::widgets::{Check, DateRow, Form, Picker, icon_button};
use cerbo_ui::{AreaCx, icons};
use gtk::{glib, pango};
use std::cell::RefCell;
use std::pin::Pin;
use std::rc::Rc;

/// What a dialog's button does. An error keeps the dialog open.
pub type Saving = Pin<Box<dyn Future<Output = Result<(), String>>>>;

/// Another name for a table or a column.
pub fn rename(cx: &AreaCx, what: &str, name: &'static str, now: &str, save: impl Fn(String) -> Saving + 'static) {
    let form = Form::new(name, &format!("Rename {what}"), "_Rename");
    let row = adw::EntryRow::builder().name(format!("{name}-name")).title("Name").text(now).build();
    form.entry(&row, Check::filled);
    row.select_region(0, -1);
    let now = now.to_owned();
    form.on_submit(move || {
        let to = row.text().trim().to_owned();
        if to == now { Box::pin(std::future::ready(Ok(()))) } else { save(to) }
    });
    form.present(cx);
}

fn note(name: &str, lines: &[String]) -> Option<gtk::Label> {
    let label = gtk::Label::builder().name(name).label(lines.join("\n")).wrap(true).xalign(0.0).build();
    label.set_wrap_mode(pango::WrapMode::WordChar);
    label.add_css_class("warning");
    (!lines.is_empty()).then_some(label)
}

/// A name of the vocabulary, typed or chosen from the vault's ontologies.
fn term_row(name: &str, title: &str, value: &str) -> (adw::EntryRow, Picker) {
    let row = adw::EntryRow::builder().name(name).title(title).text(value).build();
    let picker = Picker::new(
        &format!("{name}-picker"),
        &format!("Search {}", if title == "Property" { "Properties" } else { "Classes" }),
    );
    let button = gtk::MenuButton::builder()
        .name(format!("{name}-choose"))
        .icon_name(icons::SEARCH)
        .tooltip_text("Choose from the Vocabulary")
        .valign(gtk::Align::Center)
        .popover(picker.popover())
        .build();
    button.add_css_class("flat");
    button.update_property(&[gtk::accessible::Property::Label("Choose from the Vocabulary")]);
    row.add_suffix(&button);
    let weak = row.downgrade();
    picker.on_pick(move |choice| weak.upgrade().iter().for_each(|row| row.set_text(&choice.id)));
    (row, picker)
}

/// What each row of a table is.
pub fn table_class(
    world: &Rc<World>,
    table: &str,
    now: &str,
    warnings: &[String],
    save: impl Fn(String) -> Saving + 'static,
) {
    let form = Form::new("table-class", "Table Class", "_Save");
    form.describe(&format!(
        "What each row of {} is: a prefixed name such as schema:Book. Empty clears it.",
        glib::markup_escape_text(table)
    ));
    let (row, picker) = term_row("table-class-name", "Class", now);
    form.entry(&row, |_| Check::Fine);
    if let Some(warning) = note("table-class-warnings", warnings) {
        form.row(&warning);
    }
    form.on_submit(move || save(row.text().trim().to_owned()));
    form.present(&world.cx);
    let world = world.clone();
    relm4::spawn_local(async move { picker.set_choices(world.vocabulary().await.classes) });
}

// ── The column ─────────────────────────────────────────────────────────────

struct ColumnForm {
    /// `add-column` or `retype-column`: the start of every widget name.
    name: &'static str,
    form: Form,
    title: Option<adw::EntryRow>,
    kind: adw::ComboRow,
    target: adw::ComboRow,
    tables: Vec<String>,
    multiple: adw::SwitchRow,
    unit: adw::EntryRow,
    options: adw::PreferencesGroup,
    lines: RefCell<Vec<OptionLine>>,
    meaning: adw::ExpanderRow,
    property: adw::EntryRow,
    class: adw::EntryRow,
    unit_iri: adw::EntryRow,
}

#[derive(Clone)]
struct OptionLine {
    row: adw::EntryRow,
    iri: adw::EntryRow,
    original: Option<cerbo_core::database::EnumOption>,
}

/// Add a column (`now` is none) or change one.
pub fn column(
    world: &Rc<World>,
    data: &Database,
    now: Option<&Column>,
    warnings: &[String],
    save: impl Fn(Draft) -> Saving + 'static,
) {
    let (name, title, verb) = match now {
        None => ("add-column", "Add Column".to_owned(), "_Add"),
        Some(column) => ("retype-column", format!("Column {}", column.name), "_Save"),
    };
    let start = now.map(Draft::of).unwrap_or_else(|| Draft { kind: "string".into(), ..Draft::default() });
    let form = Form::new(name, &title, verb);
    let entry = |part: &str, title: &str, text: &str| {
        adw::EntryRow::builder().name(format!("{name}-{part}")).title(title).text(text).build()
    };
    let combo = |part: &str, title: &str, items: &[&str], chosen: Option<usize>| {
        let row = adw::ComboRow::builder().name(format!("{name}-{part}")).title(title).build();
        row.set_model(Some(&gtk::StringList::new(items)));
        row.set_selected(chosen.map_or(gtk::INVALID_LIST_POSITION, |i| i as u32));
        row
    };
    let tables: Vec<String> = data.tables.iter().map(|t| t.name.clone()).collect();
    let target = start.references.as_ref().and_then(|r| tables.iter().position(|t| t == r));
    let names: Vec<&str> = tables.iter().map(String::as_str).collect();
    let (property, properties) = term_row(&format!("{name}-property"), "Property", &start.property);
    let (class, classes) = term_row(&format!("{name}-class"), "Class of the Values", &start.class);
    let options = adw::PreferencesGroup::builder().name(format!("{name}-options")).title("Options").build();
    let add = icon_button(&format!("{name}-option-add"), icons::ADD, "Add an Option");
    options.set_header_suffix(Some(&add));
    let me = Rc::new(ColumnForm {
        name,
        form: form.clone(),
        title: now.is_none().then(|| entry("name", "Name", "")),
        kind: combo("type", "Type", &TYPES.map(|t| t.1), TYPES.iter().position(|t| t.0 == start.kind)),
        target: combo("ref", "Points to Table", &names, target.or((!tables.is_empty()).then_some(0))),
        tables,
        multiple: adw::SwitchRow::builder()
            .name(format!("{name}-multiple"))
            .title("Several Values")
            .active(start.multiple)
            .build(),
        unit: entry("unit", "Unit, such as GiB or EUR", &start.unit),
        options,
        lines: RefCell::default(),
        meaning: adw::ExpanderRow::builder()
            .name(format!("{name}-meaning"))
            .title("Meaning")
            .subtitle("What the column is in the knowledge graph")
            // A name that does not resolve is shown at once.
            .expanded(!warnings.is_empty())
            .build(),
        property,
        class,
        unit_iri: entry("unit-iri", "Unit in the Graph, such as qudt:GigaBYTE", &start.unit_iri),
    });
    if let Some(title) = &me.title {
        form.entry(title, |text| match text.trim() {
            "" => Check::Missing,
            "id" => Check::Wrong("“id” is reserved for the ids of the rows.".into()),
            _ => Check::Fine,
        });
    }
    form.row(&me.kind);
    form.row(&me.target);
    form.row(&me.multiple);
    form.row(&me.unit);
    form.group(&me.options);
    let meaning = adw::PreferencesGroup::new();
    if let Some(warning) = note(&format!("{name}-warnings"), warnings) {
        warning.set_margin_bottom(6);
        meaning.add(&warning);
    }
    meaning.add(&me.meaning);
    for row in [&me.property, &me.class, &me.unit_iri] {
        me.meaning.add_row(row);
        form.watch(row, |_| Check::Fine);
    }
    form.watch(&me.unit, |_| Check::Fine);
    form.group(&meaning);
    start.options.iter().for_each(|option| me.line(option));

    // The form's closures hold it only weakly: the dialog owns the form, and
    // its submit handler owns these widgets.
    let weak = Rc::downgrade(&me);
    form.check(move || weak.upgrade().map_or(Check::Fine, |me| me.check()));
    let weak = Rc::downgrade(&me);
    me.kind.connect_selected_notify(move |_| {
        if let Some(me) = weak.upgrade() {
            me.show_kind();
            me.form.refresh();
        }
    });
    let weak = Rc::downgrade(&me);
    add.connect_clicked(move |_| {
        if let Some(me) = weak.upgrade() {
            me.add_line();
        }
    });
    let weak = Rc::downgrade(&me);
    me.meaning.connect_expanded_notify(move |_| weak.upgrade().iter().for_each(|me| me.show_kind()));
    me.show_kind();
    let first = me.title.clone().map_or_else(|| me.kind.clone().upcast::<gtk::Widget>(), Cast::upcast);
    form.dialog().set_focus(Some(&first));
    form.on_submit(move || save(me.draft()));
    form.present(&world.cx);
    let world = world.clone();
    relm4::spawn_local(async move {
        let vocabulary = world.vocabulary().await;
        properties.set_choices(vocabulary.properties);
        classes.set_choices(vocabulary.classes);
    });
}

impl ColumnForm {
    fn kind(&self) -> &'static str {
        TYPES.get(self.kind.selected() as usize).map_or("string", |t| t.0)
    }

    /// Only what the type has.
    fn show_kind(&self) {
        let kind = self.kind();
        self.target.set_visible(kind == "ref");
        self.multiple.set_visible(MULTIPLE_TYPES.contains(&kind));
        self.unit.set_visible(kind == "number");
        self.unit_iri.set_visible(kind == "number");
        self.class.set_visible(CLASS_TYPES.contains(&kind));
        self.options.set_visible(kind == "enum");
        for line in &*self.lines.borrow() {
            line.iri.set_visible(self.meaning.is_expanded());
        }
    }

    fn check(&self) -> Check {
        let kind = self.kind();
        if kind == "ref" && self.tables.get(self.target.selected() as usize).is_none() {
            return Check::Wrong("Choose the table it points to.".into());
        }
        Check::from_problem(self.draft().problem().filter(|_| kind == "enum"))
    }

    fn draft(&self) -> Draft {
        let text = |row: &adw::EntryRow| row.text().trim().to_owned();
        let line = |line: &OptionLine| OptionRow {
            original: line.original.clone(),
            value: line.row.text().into(),
            iri: line.iri.text().into(),
        };
        Draft {
            name: self.title.as_ref().map(text).unwrap_or_default(),
            kind: self.kind().into(),
            references: self.tables.get(self.target.selected() as usize).cloned(),
            multiple: self.multiple.is_active(),
            unit: text(&self.unit),
            unit_iri: text(&self.unit_iri),
            property: text(&self.property),
            class: text(&self.class),
            options: self.lines.borrow().iter().map(line).collect(),
        }
    }

    fn add_line(self: &Rc<Self>) {
        self.line(&OptionRow::default());
        self.show_kind();
        if let Some(line) = self.lines.borrow().last() {
            line.row.grab_focus();
        }
    }

    fn line(self: &Rc<Self>, option: &OptionRow) {
        let entry = |part: &str, title: &str, text: &str| {
            adw::EntryRow::builder().name(format!("{}-option-{part}", self.name)).title(title).text(text).build()
        };
        let row = entry("value", "Option", &option.value);
        let iri = entry("iri", "Individual in the Graph, such as hw:RTX4090", &option.iri);
        for row in [&row, &iri] {
            let weak = Rc::downgrade(self);
            row.connect_changed(move |_| weak.upgrade().iter().for_each(|me| me.form.refresh()));
        }
        let weak = Rc::downgrade(self);
        row.connect_entry_activated(move |_| weak.upgrade().iter().for_each(|me| me.add_line()));
        let act = |part: &str, icon: &str, tooltip: &str, act: fn(&Self, usize)| {
            let button = icon_button(&format!("{}-option-{part}", self.name), icon, tooltip);
            button.set_valign(gtk::Align::Center);
            let (weak, of) = (Rc::downgrade(self), row.downgrade());
            button.connect_clicked(move |_| {
                let (Some(me), Some(row)) = (weak.upgrade(), of.upgrade()) else { return };
                let at = me.lines.borrow().iter().position(|l| l.row == row);
                if let Some(at) = at {
                    act(&me, at);
                    me.form.refresh();
                }
            });
            row.add_suffix(&button);
        };
        act("up", icons::UP, "Move Up", |me, at| me.swap(at.saturating_sub(1), at));
        act("down", icons::DOWN, "Move Down", |me, at| me.swap(at, at + 1));
        act("remove", icons::DELETE, "Remove", |me, at| {
            let line = me.lines.borrow_mut().remove(at);
            me.options.remove(&line.row);
            me.options.remove(&line.iri);
        });
        self.options.add(&row);
        self.options.add(&iri);
        self.lines.borrow_mut().push(OptionLine { row, iri, original: option.original.clone() });
    }

    /// Change the places of two neighbours.
    fn swap(&self, first: usize, second: usize) {
        if first == second || second >= self.lines.borrow().len() {
            return;
        }
        self.lines.borrow_mut().swap(first, second);
        let lines = self.lines.borrow().clone();
        for line in &lines {
            self.options.remove(&line.row);
            self.options.remove(&line.iri);
        }
        for line in &lines {
            self.options.add(&line.row);
            self.options.add(&line.iri);
        }
    }
}

// ── The row ────────────────────────────────────────────────────────────────

/// All cells of a row, one under the other. `row` is none for a new one.
/// `save` gets the values in the order of the columns.
pub fn row(
    world: &Rc<World>,
    data: &Rc<Database>,
    table: usize,
    row: Option<usize>,
    save: impl Fn(Vec<String>) -> Saving + 'static,
    delete: impl Fn() + 'static,
) {
    let table = &data.tables[table];
    let stored: Vec<String> = match row {
        Some(row) => table.rows[row].clone(),
        None => vec![String::new(); table.columns.len()],
    };
    let is_new = row.is_none();
    let form =
        Form::new("row-form", if is_new { "New Row" } else { "Edit Row" }, if is_new { "_Add" } else { "_Save" });
    let values = Rc::new(RefCell::new(stored.clone()));
    for (i, column) in table.columns.iter().enumerate() {
        let name = format!("row-field-{}", column.name);
        let (world, data, column, values) = (world.clone(), data.clone(), column.clone(), values.clone());
        let before = stored[i].clone();
        // What was wrong before the person came does not block the row.
        let check = {
            let (world, data, column, before) = (world.clone(), data.clone(), column.clone(), before.clone());
            move |value: &str| match refusal(&column, value, &data, &world.around()) {
                Some(problem) if value != before => Check::Wrong(problem),
                _ => Check::Fine,
            }
        };
        match column.column_type.as_str() {
            "bool" => {
                let row = adw::SwitchRow::builder().name(name).title(&column.name).active(before == "true").build();
                row.connect_active_notify(move |row| {
                    values.borrow_mut()[i] = if row.is_active() { "true" } else { "false" }.into();
                });
                form.row(&row);
            }
            kind if PICKER_TYPES.contains(&kind) => {
                let row = adw::ActionRow::builder().name(name).title(&column.name).activatable(true).build();
                row.set_use_markup(false);
                row.add_css_class("property");
                row.add_suffix(&gtk::Image::from_icon_name(icons::DOWN));
                let show = {
                    let (world, data, column) = (world.clone(), data.clone(), column.clone());
                    move |row: &adw::ActionRow, value: &str| {
                        let text = cell_view(&column, value, &data, &world.around()).text;
                        row.set_subtitle(if text.is_empty() { "None" } else { &text });
                    }
                };
                show(&row, &before);
                let current = values.clone();
                form.check(move || check(&current.borrow()[i]));
                let refresh = form.downgrade_refresh();
                row.connect_activated(move |row| {
                    let (values, show, refresh, weak) =
                        (values.clone(), show.clone(), refresh.clone(), row.downgrade());
                    let now = values.borrow()[i].clone();
                    pick(&world, &data, &column, &now, (row.upcast_ref(), None), move |value| {
                        let (Some(value), Some(row)) = (value, weak.upgrade()) else { return };
                        show(&row, &value);
                        values.borrow_mut()[i] = value;
                        refresh();
                    });
                });
                form.row(&row);
            }
            kind => {
                let row = match kind {
                    "date" | "datetime" => DateRow::new(&name, &column.name, kind == "datetime").row().clone(),
                    _ => adw::EntryRow::builder().name(name).title(&column.name).build(),
                };
                row.set_use_markup(false);
                row.set_text(&editor_text(&column, &before));
                row.set_input_purpose(match kind {
                    "url" => gtk::InputPurpose::Url,
                    "email" => gtk::InputPurpose::Email,
                    _ => gtk::InputPurpose::FreeForm,
                });
                let hint = gtk::Label::builder().name(format!("row-field-words-{}", column.name)).build();
                hint.add_css_class("dimmed");
                if let Some(unit) = &column.unit {
                    hint.set_label(unit);
                }
                if matches!(kind, "duration" | "number") {
                    row.add_suffix(&hint);
                }
                let kind = kind.to_owned();
                form.entry(&row, move |text| {
                    let value = stored_value(&column, text, &before);
                    let result = check(&value);
                    if kind == "duration" {
                        hint.set_label(&if result == Check::Fine { duration_words(&value) } else { String::new() });
                    }
                    values.borrow_mut()[i] = value;
                    result
                });
            }
        }
    }
    if row.is_some() {
        let gone = adw::ButtonRow::builder().name("row-form-delete").title("Delete Row").build();
        gone.add_css_class("destructive-action");
        let dialog = form.dialog().downgrade();
        gone.connect_activated(move |_| {
            dialog.upgrade().iter().for_each(|d| {
                d.close();
            });
            delete();
        });
        let group = adw::PreferencesGroup::new();
        group.add(&gone);
        form.group(&group);
    }
    form.on_submit(move || save(values.borrow().clone()));
    form.present(&world.cx);
}

/// For what outlives a form's own signals: a form that is gone is left alone.
trait WeakRefresh {
    fn downgrade_refresh(&self) -> Rc<dyn Fn()>;
}

impl WeakRefresh for Form {
    fn downgrade_refresh(&self) -> Rc<dyn Fn()> {
        let form = Rc::new(RefCell::new(Some(self.clone())));
        let held = form.clone();
        self.dialog().connect_closed(move |_| drop(held.take()));
        Rc::new(move || {
            if let Some(form) = &*form.borrow() {
                form.refresh();
            }
        })
    }
}
