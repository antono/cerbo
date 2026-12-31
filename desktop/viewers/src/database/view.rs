//! The database in the main area: its tables, the grid and what is done to
//! them. Every change is one edit that core applies to the files as they are.

use super::cell_picker::pick;
use super::draft::{Draft, rename_steps, renames_to_make, warnings_for};
use super::forms::{self, Saving};
use super::grid::{Grid, GridEvent, Sheet, Then};
use super::keys::{cell_edit, form_edit, needs_ids, row_is_gone, sentence, toggled};
use super::order::{Order, shown};
use super::values::{refusal, stored_value};
use super::world::{World, write};
use crate::header::Header;
use adw::prelude::*;
use cerbo_core::database::Database;
use cerbo_core::database_edit::{DatabaseEdit, EditResult};
use cerbo_ui::widgets::{Menu, MenuEntry, icon_button, more_button};
use cerbo_ui::{AppMsg, AreaCx, Change, News, Question, Subscription, Viewer, WidthClass, icons};
use gtk::{gdk, glib, pango};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

pub struct DatabaseView {
    me: Weak<Self>,
    cx: AreaCx,
    root: gtk::Box,
    header: Header,
    stack: gtk::Stack,
    failure: adw::StatusPage,
    tabs: adw::ToggleGroup,
    filter: gtk::ToggleButton,
    filter_bar: gtk::Revealer,
    filter_text: gtk::SearchEntry,
    filter_column: gtk::DropDown,
    grid: Rc<Grid>,
    /// Why the grid shows no row.
    hint: adw::StatusPage,
    /// In the place of all that belongs to a table, while there is none.
    none: adw::StatusPage,
    of_table: Vec<gtk::Widget>,
    message: gtk::Label,
    warnings: gtk::Label,
    /// The vault and the database on screen.
    open: RefCell<Option<(String, String)>>,
    world: RefCell<Option<Rc<World>>>,
    data: RefCell<Option<Rc<Database>>>,
    table: Cell<usize>,
    order: RefCell<Order>,
    /// The tabs are being made: their signals are not the person's.
    making: Cell<bool>,
    /// A typed cell is on its way: leaving its entry does not send it again.
    sending: Cell<bool>,
    news: RefCell<Option<Subscription>>,
}

fn line(name: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::builder().name(name).wrap(true).xalign(0.0).visible(false).selectable(true).build();
    label.set_wrap_mode(pango::WrapMode::WordChar);
    label.add_css_class(class);
    label.set_margin_start(12);
    label.set_margin_end(12);
    label.set_margin_top(6);
    label.set_margin_bottom(6);
    label
}

fn say(label: &gtk::Label, text: Option<&str>) {
    label.set_label(text.unwrap_or(""));
    label.set_visible(text.is_some_and(|t| !t.is_empty()));
}

impl DatabaseView {
    pub fn new(cx: &AreaCx) -> Rc<Self> {
        let view = Rc::new_cyclic(|me: &Weak<Self>| {
            let header = Header::new(cx, icons::DATABASE);
            let on = |button: &gtk::Button, run: fn(&Self)| {
                let me = me.clone();
                button.connect_clicked(move |_| me.upgrade().iter().for_each(|me| run(me)));
            };

            let tabs = adw::ToggleGroup::builder().name("database-tables").build();
            tabs.add_css_class("flat");
            let slide = gtk::ScrolledWindow::builder().vscrollbar_policy(gtk::PolicyType::Never).child(&tabs).build();
            slide.set_propagate_natural_width(true);
            slide.set_propagate_natural_height(true);
            let menu = me.clone();
            let table_menu = more_button("database-table-menu", "Table Actions", move || {
                menu.upgrade().map(|me| me.table_menu()).unwrap_or_default()
            });
            let add_table = icon_button("database-add-table", icons::ADD, "Add a Table");
            on(&add_table, |me| me.add_table());
            let bar = gtk::Box::builder().spacing(6).build();
            bar.add_css_class("database-bar");
            bar.append(&slide);
            bar.append(&table_menu);
            bar.append(&add_table);

            let filter = gtk::ToggleButton::builder()
                .name("database-filter")
                .icon_name(icons::FILTER)
                .tooltip_text("Filter Rows")
                .build();
            filter.add_css_class("flat");
            filter.update_property(&[gtk::accessible::Property::Label("Filter Rows")]);
            let add_column = icon_button("database-add-column", icons::ADD, "Add a Column");
            add_column.set_child(Some(&adw::ButtonContent::builder().icon_name(icons::ADD).label("Column").build()));
            on(&add_column, |me| me.column_form(None));
            header.tools().append(&filter);
            header.tools().append(&add_column);

            let filter_text = gtk::SearchEntry::builder()
                .name("database-filter-text")
                .placeholder_text("Show Rows That Contain")
                .hexpand(true)
                .build();
            let filter_column = gtk::DropDown::builder().name("database-filter-column").tooltip_text("Look In").build();
            let fields = gtk::Box::builder().spacing(6).build();
            fields.add_css_class("database-bar");
            fields.append(&filter_text);
            fields.append(&filter_column);
            let filter_bar = gtk::Revealer::builder().child(&fields).build();

            let (event, row, column) = (me.clone(), me.clone(), me.clone());
            let grid = Grid::new(
                move |e| event.upgrade().iter().for_each(|me| me.heard(e.clone())),
                move |r| row.upgrade().map(|me| me.row_menu(r)).unwrap_or_default(),
                move |c| column.upgrade().map(|me| me.column_menu(c)).unwrap_or_default(),
            );
            // The headers of the grid under it stay in reach.
            let hint = adw::StatusPage::builder()
                .name("database-hint")
                .can_target(false)
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Center)
                .visible(false)
                .build();
            hint.add_css_class("compact");
            let over = gtk::Overlay::builder().child(grid.widget()).build();
            over.add_overlay(&hint);
            let first = gtk::Button::builder().name("database-add-first-table").label("Add Table").build();
            first.set_halign(gtk::Align::Center);
            first.add_css_class("pill");
            first.add_css_class("suggested-action");
            on(&first, |me| me.add_table());
            let none = adw::StatusPage::builder()
                .name("database-none")
                .icon_name(icons::DATABASE)
                .title("No Tables")
                .description("A database keeps its rows in tables.")
                .child(&first)
                .vexpand(true)
                .visible(false)
                .build();
            let add_row = gtk::Button::builder().name("database-add-row").halign(gtk::Align::Start).build();
            add_row.set_child(Some(&adw::ButtonContent::builder().icon_name(icons::ADD).label("Add Row").build()));
            add_row.add_css_class("flat");
            on(&add_row, |me| me.add_row());
            let foot = gtk::Box::builder().build();
            foot.add_css_class("database-bar");
            foot.append(&add_row);

            let message = line("database-message", "error");
            message.set_accessible_role(gtk::AccessibleRole::Alert);
            let warnings = line("database-warnings", "warning");
            let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
            page.append(&bar);
            page.append(&filter_bar);
            page.append(&over);
            page.append(&none);
            page.append(&message);
            page.append(&warnings);
            page.append(&foot);
            let failure = adw::StatusPage::builder().name("database-failure").icon_name(icons::ERROR).build();
            failure.set_title("Could Not Open the Database");
            let stack = gtk::Stack::new();
            stack.add_named(&adw::Spinner::new(), Some("loading"));
            stack.add_named(&page, Some("page"));
            stack.add_named(&failure, Some("failure"));
            let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
            root.set_widget_name("database-viewer");
            root.append(header.widget());
            root.append(&stack);
            let of_table: Vec<gtk::Widget> = vec![
                bar.upcast(),
                filter_bar.clone().upcast(),
                over.upcast(),
                foot.upcast(),
                filter.clone().upcast(),
                add_column.upcast(),
            ];
            Self {
                me: me.clone(),
                cx: cx.clone(),
                root,
                header,
                stack,
                failure,
                tabs,
                filter,
                filter_bar,
                filter_text,
                filter_column,
                grid,
                hint,
                none,
                of_table,
                message,
                warnings,
                open: RefCell::default(),
                world: RefCell::default(),
                data: RefCell::default(),
                table: Cell::new(0),
                order: RefCell::default(),
                making: Cell::new(false),
                sending: Cell::new(false),
                news: RefCell::default(),
            }
        });
        view.listen();
        view
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    fn listen(&self) {
        let me = self.me.clone();
        let news = self.cx.events.subscribe(move |news| {
            let Some(me) = me.upgrade() else { return };
            match news {
                News::State(Change::Main | Change::Vault) => me.follow(),
                News::State(Change::Layout) => me.show_width(),
                News::State(Change::Lists) => me.read_again(),
                _ => {}
            }
        });
        self.news.replace(Some(news));
        self.show_width();
        let me = self.me.clone();
        self.tabs.connect_active_notify(move |tabs| {
            if let Some(me) = me.upgrade().filter(|me| !me.making.get()) {
                me.open_table(tabs.active() as usize);
            }
        });
        let me = self.me.clone();
        self.filter.connect_toggled(move |filter| {
            let Some(me) = me.upgrade() else { return };
            me.filter_bar.set_reveal_child(filter.is_active());
            if filter.is_active() {
                me.filter_text.grab_focus();
            } else {
                me.filter_text.set_text("");
                me.grid.focus();
            }
        });
        let me = self.me.clone();
        self.filter_text.connect_search_changed(move |_| me.upgrade().iter().for_each(|me| me.filtered()));
        let me = self.me.clone();
        self.filter_text.connect_stop_search(move |_| me.upgrade().iter().for_each(|me| me.filter.set_active(false)));
        let me = self.me.clone();
        self.filter_column.connect_selected_notify(move |_| me.upgrade().iter().for_each(|me| me.filtered()));
        // What is typed in a cell is saved before the database goes away.
        let me = self.me.clone();
        self.cx.leave.add("save the cell", move |_| {
            let me = me.upgrade();
            async move {
                match me {
                    Some(me) => me.flush().await,
                    None => Ok(()),
                }
            }
        });
    }

    fn is_narrow(&self) -> bool {
        self.cx.state.read().width == WidthClass::Narrow
    }

    fn show_width(&self) {
        self.grid.set_narrow(self.is_narrow());
    }

    // ── What is open ───────────────────────────────────────────────────────

    fn follow(&self) {
        let (vault, shown) = {
            let state = self.cx.state.read();
            (state.vault.clone(), state.shown.clone().filter(|s| s.viewer == Some(Viewer::Database)))
        };
        let now = vault.zip(shown.as_ref().map(|s| s.uuid.clone()));
        if *self.open.borrow() == now {
            return;
        }
        self.grid.end_editing();
        self.data.replace(None);
        self.world.replace(None);
        self.table.set(0);
        self.order.replace(Order::default());
        self.filter.set_active(false);
        say(&self.message, None);
        self.open.replace(now.clone());
        let (Some((vault, uuid)), Some(shown)) = (now, shown) else { return };
        let title = self.cx.state.read().title(&uuid).unwrap_or_default().to_owned();
        self.header.show(&vault, &uuid, &title, shown.edit_title);
        self.stack.set_visible_child_name("loading");
        let me = self.me.clone();
        let changed = move || me.upgrade().iter().for_each(|me| me.show());
        self.world.replace(Some(World::new(&self.cx, &vault, &uuid, changed)));
        self.read();
    }

    /// Other objects changed: titles and rows may be old. Not while a cell is
    /// edited, which would lose what is typed.
    fn read_again(&self) {
        let Some(world) = self.world.borrow().clone() else { return };
        world.read_lists();
        let data = self.data.borrow().clone();
        let Some(data) = data else { return };
        // A page may be of another class now.
        world.read_classes(&data);
        if !self.grid.is_editing() {
            self.read();
        }
    }

    fn read(&self) {
        let Some(asked) = self.open.borrow().clone() else { return };
        let (me, (vault, uuid)) = (self.me.clone(), asked.clone());
        self.cx.ask(
            move |s| s.database_read(&vault, &uuid),
            move |answer| {
                let Some(me) = me.upgrade().filter(|me| me.open.borrow().as_ref() == Some(&asked)) else { return };
                match answer {
                    Ok(_) if me.grid.is_editing() => {}
                    Ok(data) => me.take(data),
                    Err(e) => {
                        me.failure.set_description(Some(&glib::markup_escape_text(&e.to_string())));
                        me.stack.set_visible_child_name("failure");
                    }
                }
            },
        );
    }

    fn take(&self, data: Database) {
        let same = self.data.borrow().as_deref() == Some(&data);
        let data = Rc::new(data);
        self.data.replace(Some(data.clone()));
        if !same && let Some(world) = self.world.borrow().clone() {
            world.read_classes(&data);
        }
        self.table.set(self.table.get().min(data.tables.len().saturating_sub(1)));
        self.show();
        self.stack.set_visible_child_name("page");
    }

    fn sheet(&self) -> Option<Sheet> {
        let (data, world) = (self.data.borrow().clone()?, self.world.borrow().clone()?);
        let (table, around) = (self.table.get(), world.around());
        let rows = shown(data.tables.get(table)?, &data, &around, &self.order.borrow());
        Some(Sheet { data, table, around, shown: rows })
    }

    /// Bring everything on screen up to date.
    fn show(&self) {
        let Some(data) = self.data.borrow().clone() else { return };
        self.show_tabs(&data);
        let any = !data.tables.is_empty();
        self.of_table.iter().for_each(|part| part.set_visible(any));
        self.none.set_visible(!any);
        say(&self.warnings, Some(&data.warnings.join("\n")));
        let Some(sheet) = self.sheet() else { return };
        let (columns, rows) = (sheet.table().columns.len(), sheet.table().rows.len());
        let none_left = sheet.shown.is_empty();
        self.show_filter_columns(&sheet);
        self.grid.show(sheet);
        let hint = match (columns, rows) {
            (0, _) => Some((icons::TABLE, "No Columns", "Add a column to say what a row has.".to_owned())),
            (_, 0) => Some((icons::TABLE, "No Rows", "Add a row to start this table.".to_owned())),
            _ if none_left => {
                let text = self.order.borrow().text.trim().to_owned();
                Some((icons::SEARCH, "No Results Found", format!("No row contains “{text}”.")))
            }
            _ => None,
        };
        self.hint.set_visible(hint.is_some());
        if let Some((icon, title, text)) = hint {
            self.hint.set_icon_name(Some(icon));
            self.hint.set_title(title);
            self.hint.set_description(Some(&glib::markup_escape_text(&text)));
        }
    }

    fn show_tabs(&self, data: &Database) {
        self.making.set(true);
        self.tabs.remove_all();
        for table in &data.tables {
            let content = gtk::Box::builder().name(format!("database-table-{}", table.name)).spacing(6).build();
            content.append(&gtk::Label::new(Some(&table.name)));
            let count = gtk::Label::new(Some(&table.rows.len().to_string()));
            count.add_css_class("dimmed");
            count.add_css_class("numeric");
            content.append(&count);
            if let Some(class) = &table.class {
                let tag = gtk::Label::builder().name(format!("table-class-tag-{}", table.name)).label(class).build();
                tag.add_css_class("database-chip");
                tag.set_tooltip_text(Some(&format!("Each row is a {class}")));
                content.append(&tag);
            }
            let tab = adw::Toggle::builder().child(&content).build();
            tab.set_tooltip(&table.name);
            self.tabs.add(tab);
        }
        if !data.tables.is_empty() {
            self.tabs.set_active(self.table.get() as u32);
        }
        self.making.set(false);
    }

    fn open_table(&self, table: usize) {
        if table == self.table.get() || self.data.borrow().as_ref().is_none_or(|d| table >= d.tables.len()) {
            return;
        }
        self.grid.end_editing();
        self.table.set(table);
        self.order.replace(Order::default());
        self.filter.set_active(false);
        say(&self.message, None);
        self.show();
    }

    // ── Order ──────────────────────────────────────────────────────────────

    fn show_filter_columns(&self, sheet: &Sheet) {
        let mut names = vec!["All Columns"];
        names.extend(sheet.table().columns.iter().map(|c| c.name.as_str()));
        let now = self.filter_column.model().and_downcast::<gtk::StringList>();
        let same =
            now.is_some_and(|m| (0..m.n_items()).map(|i| m.string(i).unwrap_or_default()).collect::<Vec<_>>() == names);
        if !same {
            self.filter_column.set_model(Some(&gtk::StringList::new(&names)));
        }
    }

    fn filtered(&self) {
        let column = self.filter_column.selected_item().and_downcast::<gtk::StringObject>().map(|s| s.string());
        {
            let mut order = self.order.borrow_mut();
            let within = column.filter(|_| self.filter_column.selected() > 0).map(Into::into);
            let text = self.filter_text.text().to_string();
            if order.text == text && order.within == within {
                return;
            }
            (order.text, order.within) = (text, within);
        }
        self.show();
    }

    fn sort(&self, by: Option<(String, bool)>) {
        self.order.borrow_mut().sort = by;
        self.show();
    }

    // ── Edits ──────────────────────────────────────────────────────────────

    /// Send one edit. What core refuses is said under the grid.
    async fn apply(&self, edit: DatabaseEdit) -> Result<EditResult, String> {
        let Some((vault, uuid)) = self.open.borrow().clone() else { return Err("No database is open.".into()) };
        let asked = (vault.clone(), uuid.clone());
        let result = write(&self.cx, move |s| s.database_edit(&vault, &uuid, edit)).await;
        if self.open.borrow().as_ref() != Some(&asked) {
            return result;
        }
        match &result {
            Ok(done) => {
                say(&self.message, None);
                self.take(done.database.clone());
            }
            Err(e) => {
                say(&self.message, Some(&sentence(e)));
                if row_is_gone(e) {
                    self.grid.end_editing();
                    self.read();
                }
            }
        }
        result
    }

    /// An edit from a dialog, which shows the refusal itself.
    async fn apply_quietly(&self, edit: DatabaseEdit) -> Result<EditResult, String> {
        let result = self.apply(edit).await;
        say(&self.message, None);
        result.map_err(|e| sentence(&e))
    }

    /// The open table; one written by hand gets its row ids first.
    async fn with_ids(&self) -> Result<Sheet, String> {
        let sheet = self.sheet().ok_or("No table is open.")?;
        if !needs_ids(sheet.table()) {
            return Ok(sheet);
        }
        let edited = self.grid.edited();
        self.apply(DatabaseEdit::AssignIds { table: sheet.table().name.clone() }).await?;
        // The rows kept their places in the table, but got other names.
        if let Some((row, col)) = edited
            && let Some(place) = self.grid.place_of(row, col)
        {
            self.grid.set_cursor(Some(place));
        }
        self.sheet().ok_or_else(|| "The table is gone.".into())
    }

    fn spawn(&self, work: impl AsyncFnOnce(Rc<Self>) + 'static) {
        if let Some(me) = self.me.upgrade() {
            relm4::spawn_local(async move { work(me).await });
        }
    }

    fn heard(&self, event: GridEvent) {
        match event {
            GridEvent::Typed { text, then } => {
                if !self.sending.replace(true) {
                    self.spawn(async move |me| {
                        let _ = me.save_typed(text, then).await;
                        me.sending.set(false);
                    });
                }
            }
            GridEvent::Choose(place) => self.choose(place),
            GridEvent::Toggle { row, col } => {
                let value = self.sheet().map(|s| toggled(&s.table().rows[row][col])).unwrap_or_default();
                self.set_cell(row, col, value.into());
            }
            GridEvent::Clear { row, col } => self.set_cell(row, col, String::new()),
            GridEvent::Form(row) => self.row_form(Some(row)),
            GridEvent::Page(uuid) => self.cx.send(AppMsg::open(uuid)),
            GridEvent::Link(href) => self.cx.send(AppMsg::OpenHref(href)),
            GridEvent::Dropped => say(&self.message, None),
        }
    }

    fn set_cell(&self, row: usize, col: usize, value: String) {
        let same = self.sheet().is_none_or(|s| s.table().rows[row][col] == value);
        if !same {
            self.spawn(async move |me| {
                if let Ok(sheet) = me.with_ids().await {
                    let _ = me.apply(cell_edit(sheet.table(), row, col, value)).await;
                }
            });
        }
    }

    /// Save the text of the edited cell. When it is refused the entry stays.
    async fn save_typed(&self, text: String, then: Then) -> Result<(), String> {
        let (Some((row, col)), Some(sheet)) = (self.grid.edited(), self.sheet()) else { return Ok(()) };
        let column = sheet.table().columns[col].clone();
        let before = sheet.table().rows[row][col].clone();
        let value = stored_value(&column, &text, &before);
        self.save_cell((row, col), value, then).await
    }

    async fn save_cell(&self, (row, col): (usize, usize), value: String, then: Then) -> Result<(), String> {
        let Some(sheet) = self.sheet() else { return Ok(()) };
        let column = &sheet.table().columns[col];
        if value == sheet.table().rows[row][col] {
            say(&self.message, None);
            self.grid.saved(then);
            return Ok(());
        }
        let around = self.world.borrow().as_ref().map(|w| w.around()).unwrap_or_default();
        if let Some(why) = refusal(column, &value, &sheet.data, &around) {
            say(&self.message, Some(&why));
            self.grid.mark_refused();
            return Err(why);
        }
        let new_ids = needs_ids(sheet.table());
        let sheet = self.with_ids().await?;
        let result = self.apply(cell_edit(sheet.table(), row, col, value)).await;
        match result {
            Ok(_) => {
                self.grid.saved(then);
                // With other names for its rows the grid closed the entry.
                if new_ids && then != Then::Leave {
                    self.grid.set_cursor(self.grid.place_of(row, col));
                    self.grid.focus();
                }
                Ok(())
            }
            Err(e) => {
                self.grid.mark_refused();
                Err(e)
            }
        }
    }

    /// Before another object opens.
    async fn flush(&self) -> Result<(), String> {
        let text = self.grid.typed();
        match text.filter(|_| !self.sending.get()) {
            Some(text) => self.save_typed(text, Then::Leave).await,
            None => Ok(()),
        }
    }

    /// The list of a cell whose value is chosen.
    fn choose(&self, place: gdk::Rectangle) {
        let (Some(at), Some(sheet), Some(world)) = (self.grid.edited(), self.sheet(), self.world.borrow().clone())
        else {
            return;
        };
        let column = &sheet.table().columns[at.1];
        let value = sheet.table().rows[at.0][at.1].clone();
        let me = self.me.clone();
        let parent = self.grid.widget().upcast_ref::<gtk::Widget>();
        pick(&world, &sheet.data, column, &value, (parent, Some(place)), move |value| {
            let Some(me) = me.upgrade() else { return };
            let Some(value) = value else {
                me.grid.saved(Then::Stay);
                return;
            };
            me.spawn(async move |me| {
                if me.save_cell(at, value, Then::Stay).await.is_err() {
                    me.grid.saved(Then::Stay);
                }
            });
        });
    }

    // ── Rows ───────────────────────────────────────────────────────────────

    fn row_menu(&self, row: usize) -> Menu {
        let (edit, delete) = (self.me.clone(), self.me.clone());
        Menu::new()
            .section([MenuEntry::new("_Edit Row…", move || {
                edit.upgrade().iter().for_each(|me| me.row_form(Some(row)))
            })])
            .section([MenuEntry::new("_Delete Row…", move || {
                delete.upgrade().iter().for_each(|me| me.delete_row(row))
            })])
    }

    fn add_row(&self) {
        if self.is_narrow() || self.sheet().is_some_and(|s| s.table().columns.is_empty()) {
            return self.row_form(None);
        }
        // A new row is empty: a filter would hide it.
        self.filter.set_active(false);
        self.spawn(async move |me| {
            let Ok(sheet) = me.with_ids().await else { return };
            let table = sheet.table().name.clone();
            let Ok(done) = me.apply(DatabaseEdit::AddRow { table, cells: Default::default() }).await else { return };
            let row = me.sheet().zip(done.row_id).and_then(|(s, id)| s.table().ids.iter().position(|i| *i == id));
            if let Some(place) = row.and_then(|row| me.grid.place_of(row, 0)) {
                me.grid.edit(place, None);
            }
        });
    }

    fn row_form(&self, row: Option<usize>) {
        let (Some(sheet), Some(world)) = (self.sheet(), self.world.borrow().clone()) else { return };
        let (save, delete) = (self.me.clone(), self.me.clone());
        // What the person saw: another program may change the table meanwhile.
        let seen = sheet.clone();
        let save = move |values: Vec<String>| -> Saving {
            let (me, seen) = (save.upgrade(), seen.clone());
            Box::pin(async move {
                let Some(me) = me else { return Ok(()) };
                let sheet = if needs_ids(seen.table()) { me.with_ids().await.map_err(|e| sentence(&e))? } else { seen };
                if row.is_some_and(|row| row >= sheet.table().rows.len()) {
                    return Err("The row no longer exists.".into());
                }
                match form_edit(sheet.table(), row, &values) {
                    Some(edit) => me.apply_quietly(edit).await.map(drop),
                    None => Ok(()),
                }
            })
        };
        let delete = move || {
            if let (Some(me), Some(row)) = (delete.upgrade(), row) {
                me.delete_row(row);
            }
        };
        forms::row(&world, &sheet.data, sheet.table, row, save, delete);
    }

    fn delete_row(&self, row: usize) {
        self.spawn(async move |me| {
            let Some(sheet) = me.sheet() else { return };
            let table = sheet.table().name.clone();
            let Some(cells) = sheet.table().rows.get(row) else { return };
            let id = sheet.table().ids[row].clone();
            let label = cells.iter().find(|v| !v.is_empty()).cloned();
            let what = label.map_or("The row".into(), |l| format!("“{l}”"));
            let question = Question::new("database-delete", "Delete Row?", "_Delete")
                .body(format!("{what} is removed from the table {table}. This cannot be undone here."))
                .destructive();
            if me.cx.dialogs.ask(question).await
                && let Ok(sheet) = me.with_ids().await
                && let Some(id) = Some(id).filter(|id| !id.is_empty()).or_else(|| sheet.table().ids.get(row).cloned())
            {
                let _ = me.apply(DatabaseEdit::DeleteRow { table, id }).await;
            }
        });
    }

    // ── Tables and columns ─────────────────────────────────────────────────

    fn add_table(&self) {
        self.spawn(async move |me| {
            let Ok(done) = me.apply(DatabaseEdit::AddTable).await else { return };
            if done.database.tables.len() == 1 {
                // The button that was pressed is gone.
                me.grid.focus();
            }
            let place = done.database.tables.iter().position(|t| Some(&t.name) == done.table.as_ref());
            if let Some(place) = place {
                me.open_table(place);
            }
        });
    }

    fn table_menu(&self) -> Menu {
        let Some(name) = self.sheet().map(|s| s.table().name.clone()) else { return Menu::new() };
        let act = |run: fn(&Self, String)| {
            let (me, name) = (self.me.clone(), name.clone());
            move || me.upgrade().iter().for_each(|me| run(me, name.clone()))
        };
        Menu::new()
            .section([
                MenuEntry::new("_Rename Table…", act(Self::rename_table)),
                MenuEntry::new("Set _Class…", act(Self::table_class)),
            ])
            .section([MenuEntry::new("_Delete Table…", act(Self::delete_table))])
    }

    /// A dialog's edit.
    fn saving(&self, edit: DatabaseEdit) -> Saving {
        let me = self.me.upgrade();
        Box::pin(async move {
            match me {
                Some(me) => me.apply_quietly(edit).await.map(drop),
                None => Ok(()),
            }
        })
    }

    fn rename_table(&self, table: String) {
        let (me, now) = (self.me.clone(), table.clone());
        forms::rename(&self.cx, "Table", "rename-table", &now, move |name| {
            let edit = DatabaseEdit::RenameTable { table: table.clone(), name };
            me.upgrade().map_or_else(|| Box::pin(std::future::ready(Ok(()))) as Saving, |me| me.saving(edit))
        });
    }

    fn table_class(&self, table: String) {
        let (Some(sheet), Some(world)) = (self.sheet(), self.world.borrow().clone()) else { return };
        let now = sheet.table().class.clone().unwrap_or_default();
        let warnings = warnings_for(&sheet.data, &table, None);
        let (me, name) = (self.me.clone(), table.clone());
        forms::table_class(&world, &name, &now, &warnings, move |class| {
            let edit = DatabaseEdit::SetTableClass { table: table.clone(), class: Some(class) };
            me.upgrade().map_or_else(|| Box::pin(std::future::ready(Ok(()))) as Saving, |me| me.saving(edit))
        });
    }

    fn delete_table(&self, table: String) {
        self.spawn(async move |me| {
            let question = Question::new("database-delete", "Delete Table?", "_Delete")
                .body(format!("The table {table} and all its rows are deleted. This cannot be undone here."))
                .destructive();
            if me.cx.dialogs.ask(question).await {
                let _ = me.apply(DatabaseEdit::DeleteTable { table }).await;
            }
        });
    }

    fn column_menu(&self, column: &str) -> Menu {
        let act = |run: fn(&Self, String)| {
            let (me, name) = (self.me.clone(), column.to_owned());
            move || me.upgrade().iter().for_each(|me| run(me, name.clone()))
        };
        let order = self.order.borrow().sort.clone().filter(|(name, _)| name == column).map(|(_, down)| down);
        let sort = |label: &str, by: Option<bool>| {
            let (me, name) = (self.me.clone(), column.to_owned());
            MenuEntry::check(label, order == by, move |_| {
                me.upgrade().iter().for_each(|me| me.sort(by.map(|down| (name.clone(), down))));
            })
        };
        Menu::new()
            .section([
                sort("Sort _Ascending", Some(false)),
                sort("Sort D_escending", Some(true)),
                sort("_Unsorted", None),
            ])
            .section([
                MenuEntry::new("_Filter…", act(Self::filter_by)),
                MenuEntry::new("_Rename Column…", act(Self::rename_column)),
                MenuEntry::new("Edit _Column…", act(|me, name| me.column_form(Some(name)))),
            ])
            .section([MenuEntry::new("_Delete Column…", act(Self::delete_column))])
    }

    fn filter_by(&self, column: String) {
        let place = self.sheet().and_then(|s| s.table().columns.iter().position(|c| c.name == column));
        self.filter.set_active(true);
        self.filter_column.set_selected(place.map_or(0, |p| p as u32 + 1));
        self.filter_text.grab_focus();
    }

    fn rename_column(&self, column: String) {
        let Some(table) = self.sheet().map(|s| s.table().name.clone()) else { return };
        let (me, now) = (self.me.clone(), column.clone());
        forms::rename(&self.cx, "Column", "rename-column", &now, move |name| {
            let edit = DatabaseEdit::RenameColumn { table: table.clone(), column: column.clone(), name };
            me.upgrade().map_or_else(|| Box::pin(std::future::ready(Ok(()))) as Saving, |me| me.saving(edit))
        });
    }

    fn delete_column(&self, column: String) {
        let Some(table) = self.sheet().map(|s| s.table().name.clone()) else { return };
        self.spawn(async move |me| {
            let question = Question::new("database-delete", "Delete Column?", "_Delete")
                .body(format!("The column {column} and its values in every row of {table} are deleted. This cannot be undone here."))
                .destructive();
            if me.cx.dialogs.ask(question).await {
                let _ = me.apply(DatabaseEdit::DeleteColumn { table, column }).await;
            }
        });
    }

    fn column_form(&self, column: Option<String>) {
        let (Some(sheet), Some(world)) = (self.sheet(), self.world.borrow().clone()) else { return };
        let table = sheet.table().name.clone();
        let now = column.as_ref().and_then(|name| sheet.table().columns.iter().find(|c| c.name == *name));
        let warnings = column.as_ref().map(|c| warnings_for(&sheet.data, &table, Some(c))).unwrap_or_default();
        let me = self.me.clone();
        forms::column(&world, &sheet.data, now, &warnings, move |draft| {
            let (me, table, column) = (me.upgrade(), table.clone(), column.clone());
            Box::pin(async move {
                match (me, column) {
                    (None, _) => Ok(()),
                    (Some(me), None) => me.save_new_column(&table, draft).await,
                    (Some(me), Some(column)) => me.save_column(&table, &column, draft).await,
                }
            })
        });
    }

    async fn save_new_column(&self, table: &str, draft: Draft) -> Result<(), String> {
        let mut edits = draft.add(table).into_iter();
        if let Some(add) = edits.next() {
            self.apply_quietly(add).await?;
        }
        for edit in edits {
            let refused = |e| format!("The column was added, but its settings were refused: {e}");
            self.apply_quietly(edit).await.map_err(refused)?;
        }
        Ok(())
    }

    /// Renamed options first, whose cells follow, then the rest. When
    /// something is refused the renames are taken back.
    async fn save_column(&self, table: &str, column: &str, draft: Draft) -> Result<(), String> {
        let rename = |option: String, name: String| DatabaseEdit::RenameOption {
            table: table.into(),
            column: column.into(),
            option,
            name,
        };
        let options: Vec<String> = self
            .sheet()
            .and_then(|s| s.table().columns.iter().find(|c| c.name == column).map(|c| c.options.clone()))
            .unwrap_or_default()
            .into_iter()
            .map(|o| o.value)
            .collect();
        let mut done = Vec::new();
        let mut result = Ok(());
        for step in rename_steps(renames_to_make(&draft, &options), &options) {
            result = self.apply_quietly(rename(step.from.clone(), step.to.clone())).await.map(drop);
            if result.is_err() {
                break;
            }
            done.push(step);
        }
        if result.is_ok() {
            result = self.apply_quietly(draft.update(table, column)).await.map(drop);
        }
        if result.is_err() {
            for step in done.into_iter().rev() {
                if self.apply_quietly(rename(step.to, step.from)).await.is_err() {
                    break;
                }
            }
        }
        result
    }
}
