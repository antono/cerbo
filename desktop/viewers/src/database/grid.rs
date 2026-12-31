//! The grid: a `GtkColumnView` with a cursor of its own that goes from cell to
//! cell, and an entry in the cell that is being edited.

use super::around::{Around, PICKER_TYPES};
use super::keys::{GridKey, Place, grid_key, next};
use super::values::{CellView, cell_note, cell_view, editor_text, type_label};
use crate::ToggleClass;
use adw::prelude::*;
use cerbo_core::database::{Column, Database, Table};
use cerbo_ui::icons;
use cerbo_ui::widgets::{DatePicker, DateValue, Menu, context_menu, more_button};
use gtk::{gdk, gio, glib, pango};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// What the grid shows.
#[derive(Clone)]
pub struct Sheet {
    pub data: Rc<Database>,
    pub table: usize,
    pub around: Rc<Around>,
    /// The rows of the table that are shown, in this order.
    pub shown: Vec<usize>,
}

impl Sheet {
    pub fn table(&self) -> &Table {
        &self.data.tables[self.table]
    }

    fn value(&self, place: Place) -> &str {
        self.shown.get(place.row).and_then(|r| self.table().rows[*r].get(place.col)).map_or("", |v| v)
    }

    /// What a row is called in widget names, and how it is known again.
    fn key(&self, shown: usize) -> String {
        let row = self.shown[shown];
        let id = &self.table().ids[row];
        if id.is_empty() { format!("{row}") } else { id.clone() }
    }
}

/// Where the cursor goes when a cell is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    Stay,
    Next,
    Before,
    /// The person already works elsewhere.
    Leave,
}

/// What the person did. Rows are positions in the table, not in the grid.
#[derive(Debug, Clone, PartialEq)]
pub enum GridEvent {
    /// The entry's text is to be saved.
    Typed {
        text: String,
        then: Then,
    },
    /// Choose a value for the cell at this place of the grid widget.
    Choose(gdk::Rectangle),
    Toggle {
        row: usize,
        col: usize,
    },
    Clear {
        row: usize,
        col: usize,
    },
    /// Edit the row in a form: there is no room for a grid.
    Form(usize),
    Page(String),
    Link(String),
    /// Editing ended without saving.
    Dropped,
}

type RowMenu = Rc<dyn Fn(usize) -> Menu>;
type ColumnMenu = Rc<dyn Fn(&str) -> Menu>;

pub struct Grid {
    me: Weak<Self>,
    /// Has the focus and the keys; the cells have neither.
    root: gtk::Box,
    list: gtk::ColumnView,
    rows: gio::ListStore,
    sheet: RefCell<Option<Sheet>>,
    /// The cells that are bound now, with their column.
    cells: RefCell<Vec<(gtk::ColumnViewCell, usize)>>,
    cursor: Cell<Option<Place>>,
    editing: RefCell<Option<Editing>>,
    /// A tap opens the row's form.
    narrow: Cell<bool>,
    on_event: Box<dyn Fn(GridEvent)>,
    row_menu: RowMenu,
    column_menu: ColumnMenu,
}

struct Editing {
    place: Place,
    entry: Option<gtk::Entry>,
}

impl Grid {
    pub fn new(
        on_event: impl Fn(GridEvent) + 'static,
        row_menu: impl Fn(usize) -> Menu + 'static,
        column_menu: impl Fn(&str) -> Menu + 'static,
    ) -> Rc<Self> {
        let rows = gio::ListStore::new::<glib::BoxedAnyObject>();
        let list = gtk::ColumnView::builder()
            .name("database-rows")
            .model(&gtk::NoSelection::new(Some(rows.clone())))
            .show_column_separators(true)
            .show_row_separators(true)
            .can_focus(false)
            .reorderable(false)
            .build();
        list.add_css_class("data-table");
        list.add_css_class("database");
        let scroll = gtk::ScrolledWindow::builder().name("database-grid-wrap").child(&list).vexpand(true).build();
        let root = gtk::Box::builder()
            .name("database-table")
            .orientation(gtk::Orientation::Vertical)
            .focusable(true)
            .accessible_role(gtk::AccessibleRole::Grid)
            .build();
        // Typing starts an edit and Delete empties a cell, also in preview,
        // where such keys would else be the app's.
        root.add_css_class("own-letters");
        root.append(&scroll);
        let grid = Rc::new_cyclic(|me: &Weak<Self>| Self {
            me: me.clone(),
            root,
            list,
            rows,
            sheet: RefCell::default(),
            cells: RefCell::default(),
            cursor: Cell::new(None),
            editing: RefCell::default(),
            narrow: Cell::new(false),
            on_event: Box::new(on_event),
            row_menu: Rc::new(row_menu),
            column_menu: Rc::new(column_menu),
        });
        let keys = gtk::EventControllerKey::new();
        let me = grid.me.clone();
        keys.connect_key_pressed(move |_, key, _, state| {
            let done = me.upgrade().is_some_and(|me| me.key(key, state));
            if done { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
        grid.root.add_controller(keys);
        grid
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    pub fn set_narrow(&self, narrow: bool) {
        self.narrow.set(narrow);
    }

    pub fn is_editing(&self) -> bool {
        self.editing.borrow().is_some()
    }

    /// The row in the table and the column that is being edited.
    pub fn edited(&self) -> Option<(usize, usize)> {
        let place = self.editing.borrow().as_ref()?.place;
        Some((self.row_at(place)?, place.col))
    }

    /// What is typed in the entry now.
    pub fn typed(&self) -> Option<String> {
        self.editing.borrow().as_ref()?.entry.as_ref().map(|e| e.text().into())
    }

    fn row_at(&self, place: Place) -> Option<usize> {
        self.sheet.borrow().as_ref()?.shown.get(place.row).copied()
    }

    fn size(&self) -> (usize, usize) {
        self.sheet.borrow().as_ref().map_or((0, 0), |s| (s.shown.len(), s.table().columns.len()))
    }

    // ── Showing ────────────────────────────────────────────────────────────

    /// Show this. Scrolling, cursor and editor stay where the same rows and
    /// columns are there.
    pub fn show(&self, sheet: Sheet) {
        let before = self.sheet.borrow().clone();
        let keys = |s: &Sheet| (0..s.shown.len()).map(|i| s.key(i)).collect::<Vec<_>>();
        let (old, new) = (before.as_ref().map(keys).unwrap_or_default(), keys(&sheet));
        let at = self.cursor.get().and_then(|c| Some((old.get(c.row)?.clone(), c.col)));
        let edited = self.editing.borrow().as_ref().and_then(|e| old.get(e.place.row).cloned());
        let same_table = before.as_ref().is_some_and(|b| b.table().name == sheet.table().name);
        let same_columns = same_table && before.is_some_and(|b| b.table().columns == sheet.table().columns);
        let row_of = |key: &String| new.iter().position(|k| k == key);

        let still = edited.as_ref().is_none_or(|key| row_of(key).is_some()) && same_columns;
        if !still {
            self.end_editing();
        }
        let name = sheet.table().name.clone();
        self.sheet.replace(Some(sheet));
        if !same_columns {
            // Cells of other columns must not be filled with these.
            self.rows.remove_all();
            self.make_columns();
        }
        self.root.update_property(&[gtk::accessible::Property::Label(&format!("Table {name}"))]);

        // Only what changed, so that the grid does not jump.
        let old = if same_columns { old } else { Vec::new() };
        let first = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let rest = old[first..].iter().rev().zip(new[first..].iter().rev()).take_while(|(a, b)| a == b).count();
        let fresh: Vec<_> = (first..new.len() - rest).map(|_| glib::BoxedAnyObject::new(())).collect();
        if old.len() != new.len() || !fresh.is_empty() {
            self.rows.splice(first as u32, (old.len() - rest - first) as u32, &fresh);
        }
        if let (Some(key), Some(editing)) = (&edited, &mut *self.editing.borrow_mut())
            && let Some(row) = row_of(key)
        {
            editing.place.row = row;
        }
        let cursor = at.filter(|_| same_table).and_then(|(key, col)| {
            let col = col.min(self.size().1.checked_sub(1)?);
            Some(Place { row: row_of(&key)?, col })
        });
        self.cursor.set(cursor);
        self.refresh();
    }

    fn refresh(&self) {
        let cells = self.cells.borrow().clone();
        cells.iter().for_each(|(cell, col)| self.fill(cell, *col));
    }

    fn make_columns(&self) {
        while let Some(column) = self.list.columns().item(0).and_downcast::<gtk::ColumnViewColumn>() {
            self.list.remove_column(&column);
        }
        self.cells.borrow_mut().clear();
        let sheet = self.sheet.borrow().clone();
        let Some(sheet) = sheet else { return };
        self.list.append_column(&self.handles());
        for (i, column) in sheet.table().columns.iter().enumerate() {
            let shown = gtk::ColumnViewColumn::builder()
                .title(&column.name)
                .factory(&self.factory(i))
                .resizable(true)
                .expand(column.column_type != "bool")
                .build();
            self.list.append_column(&shown);
        }
        self.dress_header(&sheet);
    }

    /// GTK's header shows only a title; ours also has the type and the menu.
    fn dress_header(&self, sheet: &Sheet) {
        let mut title = self.list.first_child().and_then(|header| header.first_child());
        // The first one stands over the row menus.
        title = title.and_then(|t| t.next_sibling());
        for column in &sheet.table().columns {
            let Some(shown) = title else { return };
            shown.set_widget_name(&format!("database-column-{}", column.name));
            if let Some(content) = shown.first_child().and_downcast::<gtk::Box>() {
                let kind =
                    gtk::Label::builder().label(type_label(column)).margin_start(6).hexpand(true).xalign(0.0).build();
                kind.set_widget_name(&format!("database-column-type-{}", column.name));
                kind.set_ellipsize(pango::EllipsizeMode::End);
                // The header is small and dim by itself.
                kind.add_css_class("database-type");
                content.append(&kind);
                let (menu, name) = (self.column_menu.clone(), column.name.clone());
                let more = more_button(&format!("database-column-menu-{name}"), "Column Actions", move || menu(&name));
                content.append(&more);
                let press = gtk::GestureClick::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
                // On the press: GTK's own header gesture takes the release.
                press.connect_pressed(move |press, _, _, _| {
                    press.set_state(gtk::EventSequenceState::Claimed);
                    more.popup();
                });
                shown.add_controller(press);
            }
            let (menu, name) = (self.column_menu.clone(), column.name.clone());
            context_menu(&shown, "database-column-context", move |_| Some(menu(&name)));
            title = shown.next_sibling();
        }
    }

    /// The first column: what can be done with a row.
    fn handles(&self) -> gtk::ColumnViewColumn {
        let factory = gtk::SignalListItemFactory::new();
        let me = self.me.clone();
        factory.connect_setup(move |_, item| {
            let Some(cell) = item.downcast_ref::<gtk::ColumnViewCell>() else { return };
            cell.set_focusable(false);
            let (me, weak) = (me.clone(), cell.downgrade());
            let button = more_button("database-row-menu", "Row Actions", move || {
                let row = me.upgrade().zip(weak.upgrade()).and_then(|(me, cell)| {
                    let row = me.row_at(Place { row: cell.position() as usize, col: 0 })?;
                    Some((me.row_menu)(row))
                });
                row.unwrap_or_default()
            });
            cell.set_child(Some(&button));
        });
        let me = self.me.clone();
        factory.connect_bind(move |_, item| {
            let Some(cell) = item.downcast_ref::<gtk::ColumnViewCell>() else { return };
            let key = me.upgrade().and_then(|me| {
                let sheet = me.sheet.borrow();
                sheet
                    .as_ref()
                    .filter(|s| (cell.position() as usize) < s.shown.len())
                    .map(|s| s.key(cell.position() as usize))
            });
            if let (Some(button), Some(key)) = (cell.child(), key) {
                button.set_widget_name(&format!("database-row-menu-{key}"));
            }
        });
        gtk::ColumnViewColumn::builder().factory(&factory).build()
    }

    fn factory(&self, col: usize) -> gtk::SignalListItemFactory {
        let factory = gtk::SignalListItemFactory::new();
        let me = self.me.clone();
        factory.connect_setup(move |_, item| {
            let Some(cell) = item.downcast_ref::<gtk::ColumnViewCell>() else { return };
            cell.set_focusable(false);
            let child = gtk::Box::builder().hexpand(true).accessible_role(gtk::AccessibleRole::GridCell).build();
            child.add_css_class("database-cell");
            let click = gtk::GestureClick::new();
            let (grid, weak) = (me.clone(), cell.downgrade());
            // The row claims a second press before its release gets here.
            let (g, w) = (grid.clone(), weak.clone());
            click.connect_pressed(move |_, presses, _, _| {
                if let (2, Some(me), Some(cell)) = (presses, g.upgrade(), w.upgrade()) {
                    me.clicked(Place { row: cell.position() as usize, col }, 2);
                }
            });
            click.connect_released(move |_, presses, _, _| {
                if let (1, Some(me), Some(cell)) = (presses, grid.upgrade(), weak.upgrade()) {
                    me.clicked(Place { row: cell.position() as usize, col }, 1);
                }
            });
            child.add_controller(click);
            let (grid, weak) = (me.clone(), cell.downgrade());
            context_menu(&child, "database-row-context", move |_| {
                let (me, cell) = (grid.upgrade()?, weak.upgrade()?);
                Some((me.row_menu)(me.row_at(Place { row: cell.position() as usize, col })?))
            });
            cell.set_child(Some(&child));
        });
        let me = self.me.clone();
        factory.connect_bind(move |_, item| {
            let (Some(me), Some(cell)) = (me.upgrade(), item.downcast_ref::<gtk::ColumnViewCell>()) else { return };
            me.cells.borrow_mut().push((cell.clone(), col));
            me.fill(cell, col);
        });
        let me = self.me.clone();
        factory.connect_unbind(move |_, item| {
            if let (Some(me), Some(cell)) = (me.upgrade(), item.downcast_ref::<gtk::ColumnViewCell>()) {
                me.cells.borrow_mut().retain(|(c, _)| c != cell);
            }
        });
        factory
    }

    fn fill(&self, cell: &gtk::ColumnViewCell, col: usize) {
        let place = Place { row: cell.position() as usize, col };
        let sheet = self.sheet.borrow();
        let Some(sheet) = sheet.as_ref().filter(|s| place.row < s.shown.len()) else { return };
        let (Some(child), Some(column)) = (cell.child().and_downcast::<gtk::Box>(), sheet.table().columns.get(col))
        else {
            return;
        };
        child.set_widget_name(&format!("cell-{}-{}", sheet.key(place.row), column.name));
        let edited = self.editing.borrow().as_ref().filter(|e| e.place == place).and_then(|e| e.entry.clone());
        if let Some(entry) = edited {
            // It was scrolled away and is back.
            if entry.parent().as_ref() != Some(child.upcast_ref()) {
                entry.unparent();
                empty(&child);
                child.append(&entry);
            }
            return;
        }
        let value = sheet.value(place);
        let view = cell_view(column, value, &sheet.data, &sheet.around);
        let note = cell_note(column, &view);
        child.class_if("selected", self.cursor.get() == Some(place));
        child.class_if("invalid", view.invalid);
        child.class_if("missing", view.missing);
        child.class_if("not-of-class", view.not_of_class);
        child.set_tooltip_text(note.as_deref());
        let said = match &note {
            Some(note) => format!("{}: {} ({note})", column.name, view.text),
            None if column.column_type == "bool" => {
                format!("{}: {}", column.name, if value == "true" { "Yes" } else { "No" })
            }
            None => format!("{}: {}", column.name, view.text),
        };
        child.update_property(&[gtk::accessible::Property::Label(&said)]);
        self.put(&child, column, value, &view, longest(sheet, col));
    }

    fn put(&self, child: &gtk::Box, column: &Column, value: &str, view: &CellView, chars: i32) {
        let plain = view.items.is_empty() && view.page.is_none() && view.href.is_none() && column.column_type != "bool";
        if plain && let Some(text) = child.first_child().and_downcast::<gtk::Inscription>() {
            text.set_text(Some(&view.text));
            text.set_min_chars(chars as u32);
            return;
        }
        empty(child);
        if column.column_type == "bool" && !view.invalid {
            let mark = gtk::Image::builder().icon_name(icons::CHECK).halign(gtk::Align::Center).hexpand(true).build();
            mark.set_visible(value == "true");
            mark.set_widget_name("yes");
            // Keeps the cell as high as the others.
            let room = gtk::Inscription::builder().min_chars(4).build();
            child.append(&mark);
            room.set_visible(value != "true");
            child.append(&room);
            return;
        }
        if plain {
            let text = gtk::Inscription::builder()
                .text(&view.text)
                .min_chars(chars as u32)
                .hexpand(true)
                .xalign(if column.column_type == "number" { 1.0 } else { 0.0 })
                .text_overflow(gtk::InscriptionOverflow::EllipsizeEnd)
                .build();
            text.class_if("numeric", column.column_type == "number");
            child.append(&text);
            return;
        }
        let several = !view.items.is_empty();
        for item in if several { &view.items[..] } else { std::slice::from_ref(view) } {
            let part = self.part(item);
            part.class_if("database-chip", several);
            part.set_halign(gtk::Align::Start);
            child.append(&part);
        }
        let room = gtk::Inscription::builder().min_chars(1).hexpand(true).build();
        child.append(&room);
    }

    /// One value: a link where it leads somewhere.
    fn part(&self, view: &CellView) -> gtk::Widget {
        let label = gtk::Label::builder()
            .label(&view.text)
            .ellipsize(pango::EllipsizeMode::End)
            .width_chars((view.text.chars().count() as i32).min(20))
            .max_width_chars(32)
            .xalign(0.0)
            .build();
        let event = match (&view.page, &view.href) {
            (Some(uuid), _) => GridEvent::Page(uuid.clone()),
            (_, Some(href)) => GridEvent::Link(href.clone()),
            _ => return label.upcast(),
        };
        let button = gtk::Button::builder().child(&label).valign(gtk::Align::Center).build();
        button.add_css_class("flat");
        button.add_css_class("database-link");
        button.set_tooltip_text(Some(&format!("Open {}", view.href.as_deref().unwrap_or(&view.text))));
        let me = self.me.clone();
        button.connect_clicked(move |_| me.upgrade().iter().for_each(|me| (me.on_event)(event.clone())));
        button.upcast()
    }

    // ── The cursor ─────────────────────────────────────────────────────────

    pub fn set_cursor(&self, to: Option<Place>) {
        let before = self.cursor.replace(to);
        for (cell, col) in &*self.cells.borrow() {
            let place = Place { row: cell.position() as usize, col: *col };
            if let Some(child) = cell.child().filter(|_| Some(place) == before || Some(place) == to) {
                child.class_if("selected", Some(place) == to);
                child.update_state(&[gtk::accessible::State::Selected(Some(Some(place) == to))]);
            }
        }
        if let Some(place) = to {
            self.scroll_to(place);
            if to != before {
                self.announce(place);
            }
        }
    }

    /// Says the value under the cursor to a screen reader. The relation
    /// `ActiveDescendant` would do it, but GTK 4.24 keeps a dead pointer when
    /// the list drops the cell.
    fn announce(&self, place: Place) {
        let sheet = self.sheet.borrow();
        let Some(sheet) = sheet.as_ref().filter(|_| place.row < self.rows.n_items() as usize) else { return };
        let Some(column) = sheet.table().columns.get(place.col) else { return };
        let view = cell_view(column, sheet.value(place), &sheet.data, &sheet.around);
        let text = format!("{}: {}", column.name, view.text);
        self.root.announce(&text, gtk::AccessibleAnnouncementPriority::Medium);
    }

    fn scroll_to(&self, place: Place) {
        let column = self.list.columns().item(place.col as u32 + 1).and_downcast::<gtk::ColumnViewColumn>();
        if place.row < self.rows.n_items() as usize {
            self.list.scroll_to(place.row as u32, column.as_ref(), gtk::ListScrollFlags::NONE, None);
        }
    }

    pub fn focus(&self) {
        self.root.grab_focus();
    }

    /// Where a row of the table is shown now.
    pub fn place_of(&self, row: usize, col: usize) -> Option<Place> {
        let row = self.sheet.borrow().as_ref()?.shown.iter().position(|r| *r == row)?;
        Some(Place { row, col })
    }

    fn clicked(&self, place: Place, presses: i32) {
        let Some(row) = self.row_at(place) else { return };
        let edited = self.editing.borrow().as_ref().map(|e| e.place);
        if let Some(edited) = edited {
            // A click beside the edited cell ends its edit and does no more.
            if edited != place {
                self.focus();
            }
            return;
        }
        if self.narrow.get() {
            return (self.on_event)(GridEvent::Form(row));
        }
        let is_bool = self.kind(place.col) == "bool";
        self.set_cursor(Some(place));
        self.focus();
        if is_bool {
            (self.on_event)(GridEvent::Toggle { row, col: place.col });
        } else if presses == 2 {
            // The entry takes the place of the widget that is being pressed.
            let me = self.me.clone();
            glib::idle_add_local_once(move || me.upgrade().iter().for_each(|me| me.edit(place, None)));
        }
    }

    fn kind(&self, col: usize) -> String {
        let sheet = self.sheet.borrow();
        sheet.as_ref().and_then(|s| s.table().columns.get(col)).map(|c| c.column_type.clone()).unwrap_or_default()
    }

    fn key(&self, key: gdk::Key, state: gdk::ModifierType) -> bool {
        let size = self.size();
        if self.is_editing() || !self.root.has_focus() || size.0 == 0 || size.1 == 0 {
            return false;
        }
        let at = self.cursor.get().unwrap_or(Place { row: 0, col: 0 });
        let Some(row) = self.row_at(at) else { return false };
        let col = at.col;
        match grid_key(key, state, at, size, &self.kind(col)) {
            GridKey::Move(to) => self.set_cursor(Some(to)),
            GridKey::Edit(_) if self.narrow.get() => (self.on_event)(GridEvent::Form(row)),
            GridKey::Edit(typed) => self.edit(at, typed),
            GridKey::Toggle => (self.on_event)(GridEvent::Toggle { row, col }),
            GridKey::Clear => (self.on_event)(GridEvent::Clear { row, col }),
            GridKey::Open => return self.open_link(at),
            GridKey::None => return false,
        }
        true
    }

    fn open_link(&self, at: Place) -> bool {
        let sheet = self.sheet.borrow().clone();
        let Some(sheet) = sheet else { return false };
        let view = cell_view(&sheet.table().columns[at.col], sheet.value(at), &sheet.data, &sheet.around);
        let first = view.items.into_iter().next().unwrap_or(CellView { items: Vec::new(), ..CellView::default() });
        match (view.page.or(first.page), view.href.or(first.href)) {
            (Some(uuid), _) => (self.on_event)(GridEvent::Page(uuid)),
            (_, Some(href)) => (self.on_event)(GridEvent::Link(href)),
            _ => return false,
        }
        true
    }

    // ── Editing ────────────────────────────────────────────────────────────

    fn child_at(&self, place: Place) -> Option<gtk::Box> {
        let cells = self.cells.borrow();
        let cell = cells.iter().find(|(cell, col)| *col == place.col && cell.position() as usize == place.row)?;
        cell.0.child().and_downcast()
    }

    /// Edit the cell; a typed letter replaces its value.
    pub fn edit(&self, place: Place, typed: Option<char>) {
        self.set_cursor(Some(place));
        if self.child_at(place).is_some_and(|c| c.is_mapped()) {
            return self.edit_shown(place, typed);
        }
        // A row far away or just added is made while the list is laid out.
        let me = self.me.clone();
        glib::idle_add_local_once(move || {
            if let Some(me) = me.upgrade() {
                me.edit_shown(place, typed);
            }
        });
    }

    fn edit_shown(&self, place: Place, typed: Option<char>) {
        let (Some(child), Some(sheet)) = (self.child_at(place), self.sheet.borrow().clone()) else { return };
        if self.is_editing() {
            return;
        }
        let column = &sheet.table().columns[place.col];
        let kind = column.column_type.as_str();
        if PICKER_TYPES.contains(&kind) {
            self.editing.replace(Some(Editing { place, entry: None }));
            let bounds = child.compute_bounds(&self.root).unwrap_or_else(gtk::graphene::Rect::zero);
            let [x, y, w, h] = [bounds.x(), bounds.y(), bounds.width(), bounds.height()].map(|v| v as i32);
            return (self.on_event)(GridEvent::Choose(gdk::Rectangle::new(x, y, w, h)));
        }
        let text = typed.map_or_else(|| editor_text(column, sheet.value(place)), String::from);
        let entry = self.entry(column, &text);
        self.list.set_can_focus(true);
        empty(&child);
        child.append(&entry);
        self.editing.replace(Some(Editing { place, entry: Some(entry.clone()) }));
        entry.grab_focus();
        entry.set_position(-1);
    }

    fn entry(&self, column: &Column, text: &str) -> gtk::Entry {
        let hint = match column.column_type.as_str() {
            "date" => "2026-12-30",
            "datetime" => "2026-12-30 13:37",
            "duration" => "h:mm or PT2H30M",
            _ => "",
        };
        let entry = gtk::Entry::builder()
            .name("database-cell-input")
            .text(text)
            .placeholder_text(hint)
            .has_frame(false)
            .hexpand(true)
            .width_chars(4)
            .xalign(if column.column_type == "number" { 1.0 } else { 0.0 })
            .build();
        entry.update_property(&[gtk::accessible::Property::Label(&column.name)]);
        entry.set_input_purpose(match column.column_type.as_str() {
            "url" => gtk::InputPurpose::Url,
            "email" => gtk::InputPurpose::Email,
            _ => gtk::InputPurpose::FreeForm,
        });
        let calendar = matches!(column.column_type.as_str(), "date" | "datetime")
            .then(|| calendar(&entry, column.column_type == "datetime"));

        let typed = {
            let (me, entry) = (self.me.clone(), entry.downgrade());
            move |then| {
                if let (Some(me), Some(entry)) = (me.upgrade(), entry.upgrade())
                    && me.editing.borrow().as_ref().is_some_and(|e| e.entry.as_ref() == Some(&entry))
                {
                    (me.on_event)(GridEvent::Typed { text: entry.text().into(), then });
                }
            }
        };
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let (me, on_key) = (self.me.clone(), typed.clone());
        keys.connect_key_pressed(move |_, key, _, state| {
            let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
            match key {
                gdk::Key::Return | gdk::Key::KP_Enter => on_key(Then::Stay),
                gdk::Key::ISO_Left_Tab => on_key(Then::Before),
                gdk::Key::Tab => on_key(if shift { Then::Before } else { Then::Next }),
                gdk::Key::Escape => {
                    if let Some(me) = me.upgrade() {
                        me.end_editing();
                        me.focus();
                        (me.on_event)(GridEvent::Dropped);
                    }
                }
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        entry.add_controller(keys);
        let focus = gtk::EventControllerFocus::new();
        let weak = entry.downgrade();
        focus.connect_leave(move |_| {
            let open = calendar.as_ref().is_some_and(|c| c.is_visible());
            // Also when the whole window loses the focus: the text is kept.
            let away =
                weak.upgrade().is_some_and(|e| e.root().and_downcast::<gtk::Window>().is_some_and(|w| w.is_active()));
            if !open && away {
                typed(Then::Leave);
            }
        });
        entry.add_controller(focus);
        entry
    }

    /// Mark the text that was refused.
    pub fn mark_refused(&self) {
        if let Some(entry) = self.editing.borrow().as_ref().and_then(|e| e.entry.as_ref()) {
            entry.add_css_class("error");
        }
    }

    /// Show the cell again instead of its editor.
    pub fn end_editing(&self) {
        let Some(editing) = self.editing.take() else { return };
        let had_focus = editing.entry.as_ref().is_some_and(|e| e.focus_child().is_some());
        if had_focus {
            self.focus();
        }
        self.list.set_can_focus(false);
        let me = self.me.clone();
        // Not from inside a signal of the entry.
        glib::idle_add_local_once(move || {
            let Some(me) = me.upgrade() else { return };
            if let Some(entry) = editing.entry
                && let Some(child) = entry.parent().and_downcast::<gtk::Box>()
            {
                child.remove(&entry);
            }
            me.refresh();
        });
    }

    /// The cell was saved: the cursor goes on.
    pub fn saved(&self, then: Then) {
        let place = self.editing.borrow().as_ref().map(|e| e.place);
        self.end_editing();
        if then == Then::Leave {
            return;
        }
        let (rows, cols) = self.size();
        let to = place.map(|at| match then {
            Then::Next => next(at, rows, cols, false).unwrap_or(at),
            Then::Before => next(at, rows, cols, true).unwrap_or(at),
            _ => at,
        });
        self.set_cursor(to);
        self.focus();
    }
}

fn empty(child: &gtk::Box) {
    while let Some(old) = child.first_child() {
        child.remove(&old);
    }
}

/// The room a column asks for: enough for its values, within reason.
fn longest(sheet: &Sheet, col: usize) -> i32 {
    // The first rows say enough, also in a table of thousands.
    let values = sheet.table().rows.iter().take(50).filter_map(|r| r.get(col));
    let least = if sheet.table().columns[col].column_type == "number" { 8 } else { 12 };
    values.map(|v| v.chars().count()).max().unwrap_or(0).clamp(least, 28) as i32
}

/// A calendar behind the entry's icon.
fn calendar(entry: &gtk::Entry, with_time: bool) -> gtk::Popover {
    entry.set_icon_from_icon_name(gtk::EntryIconPosition::Secondary, Some(icons::CALENDAR));
    entry.set_icon_tooltip_text(gtk::EntryIconPosition::Secondary, Some("Choose a Date"));
    let picker = DatePicker::new("database-cell-date", with_time);
    let popover = picker.popover();
    popover.set_parent(entry);
    entry.connect_destroy(glib::clone!(
        #[weak]
        popover,
        move |_| if popover.parent().is_some() {
            popover.unparent();
        }
    ));
    let (weak, shown) = (popover.downgrade(), picker.clone());
    entry.connect_icon_release(move |entry, _| {
        if let Some(popover) = weak.upgrade() {
            shown.set_value(DateValue::parse(&entry.text()));
            popover.set_pointing_to(Some(&entry.icon_area(gtk::EntryIconPosition::Secondary)));
            popover.popup();
        }
    });
    let weak = entry.downgrade();
    picker.on_change(move |value| {
        if let Some(entry) = weak.upgrade() {
            entry.set_text(&value.map(|v| v.to_string()).unwrap_or_default());
        }
    });
    let weak = entry.downgrade();
    popover.connect_closed(move |_| {
        if let Some(entry) = weak.upgrade() {
            entry.grab_focus();
            entry.set_position(-1);
        }
    });
    popover
}
