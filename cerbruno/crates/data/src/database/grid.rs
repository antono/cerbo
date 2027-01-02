//! The tabs of the tables and the grid of the selected one.

use std::borrow::Cow;

use cerbo_core::database::{Column, Table};
use cerbo_core::database_edit::DatabaseEdit;
use cerbruno_shell::{Colors, Confirm, How, Shell, Target, Width, icons, message, widgets};
use rune::{
    Align, Color, Cursor, Cx, El, GrowthSpec, Icon, TextStyle, Tx, col, el, icon, row, text,
};
use rune_kit::{IconButton, IconButtonVariant, Kit, KitCx, Menu as KitMenu, MenuItem, ScrollBar};

use super::column::ColumnDialog;
use super::dialogs::{self, ClassDialog, Dialog, Rename};
use super::form::RowForm;
use super::keys::{Cell, is_bool};
use super::look::{self, Around, CellLook, Fit, Opens};
use super::terms;
use super::{Databases, Menu, around, change, confirm_delete_row, edit, say, select_table};

/// Under a value that does not fit, and under a page of another class.
const RED: u32 = 0xef4444;
const AMBER: u32 = 0xf59e0b;

/// The element that has the focus while a cell is selected.
pub const KEY: &str = "data-grid";

const SIDE: f32 = 20.0;
/// The columns of the row menus and of "Add column".
const EDGE: f32 = 34.0;
/// The buttons in the grid and beside the tabs.
const BUTTON: f32 = 28.0;
/// Under these a column is not readable; longer texts wrap or are cut.
const NARROWEST: f32 = 110.0;
const WIDEST: f32 = 320.0;

fn edge_width(k: &Kit) -> f32 {
    widgets::target(k, EDGE)
}

/// The least height of a row: that of its button, and the line under it.
fn row_height(k: &Kit) -> f32 {
    widgets::target(k, 30.0) + 3.0
}

/// How wide a column is drawn. Its name keeps its room beside a button for a
/// finger.
fn column_width(k: &Kit, width: f32) -> f32 {
    width + widgets::target(k, BUTTON) - BUTTON
}

fn tint(color: u32) -> Color {
    Color::srgb(color).alpha(0.12)
}

pub fn cell_key(at: Cell) -> String {
    format!("data-cell-{}-{}", at.row, at.column)
}

pub fn font() -> TextStyle {
    TextStyle::new(14.0, 400.0).lh(20.0)
}

/// A width per column that shows most of its texts.
pub fn widths(table: &Table, around: Around) -> Vec<f32> {
    let letters = |text: &str| text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32;
    let columns = table.columns.iter().enumerate();
    columns
        .map(|(i, column)| {
            let head = (letters(&column.name) * 8.4).max(letters(&look::type_label(column)) * 6.2);
            let cells = table.rows.iter().filter_map(|row| row.get(i));
            let widest = cells
                .map(|value| {
                    let look = look::look(column, value, around);
                    let chips = look.items.len() as f32 * 22.0;
                    letters(&look.text) * 7.6 + chips
                })
                .fold(0.0, f32::max);
            let least = match column.column_type.as_str() {
                // Its editor has this many parts.
                "datetime" => 230.0,
                // The hint of its editor is on one line.
                "duration" => 150.0,
                "date" => 130.0,
                _ => NARROWEST,
            };
            (widest + 24.0).max(head + 52.0).clamp(least, WIDEST)
        })
        .collect()
}

pub fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) -> El {
    let k = cx.kit();
    let d = s.get::<Databases>();
    let line = |line: &str| {
        text(line.to_owned())
            .font(k.ty.ui)
            .color(k.c.text_muted)
            .wrap()
            .px(SIDE)
            .py(12.0)
    };
    let error = |line_: &str| {
        line(line_)
            .role("alert")
            .label(line_.to_owned())
            .color(k.ext::<Colors>().destructive)
    };
    let mut body = col()
        .key("data-database")
        .w_full()
        // What the title above it leaves.
        .grow(1.0)
        .min_h(0.0)
        .fill(k.ext::<Colors>().editor);
    if let Some(why) = &d.unreadable {
        return body.child(error(why));
    }
    let Some(data) = &d.data else {
        return body.child(line("Loading…"));
    };
    body = body.child(tabs(d, &k));
    body = match d.table() {
        None => body.child(message(&k, "This database has no tables.", "")),
        Some(table) => {
            overlays(s, d, table, &k, layer);
            body.child(grid(d, table, &k))
        }
    };
    let warnings = data.warnings.join(" ");
    body.children(d.message.as_deref().map(|m| error(m).key("data-message")))
        .children((!warnings.is_empty()).then(|| line(&warnings).key("data-warnings")))
}

fn small_button(k: &Kit, icon: &'static Icon, label: String, help: &str) -> IconButton {
    let side = widgets::target(k, BUTTON);
    IconButton::new(icon)
        .variant(IconButtonVariant::Ghost)
        .size_px(side, side)
        .label(label)
        .help(help.to_owned())
}

fn tabs(d: &Databases, k: &Kit) -> El {
    let tables = d.data.iter().flat_map(|data| &data.tables).enumerate();
    let tabs = tables.map(|(i, table)| {
        let active = i == d.table;
        let class = table.class.as_ref().map(|class| {
            row()
                .px(6.0)
                .py(1.0)
                .radius(8.0)
                .border(1.0, k.c.border_base)
                .help(format!("Each row is a {class}"))
                .child(text(class.clone()).font(k.ty.small).color(k.c.text_base))
        });
        let mut tab = row()
            .key(format!("data-tab-{i}"))
            .role("tab")
            .label(table.name.clone())
            .a11y_selected(active)
            .focusable(true)
            .h(widgets::target(k, 36.0))
            .px(10.0)
            .gap(6.0)
            .center_y()
            .child(
                text(table.name.clone())
                    .font(font())
                    .color(if active {
                        k.c.text_base
                    } else {
                        k.c.text_muted
                    })
                    .nowrap(),
            )
            .child(
                text(table.rows.len().to_string())
                    .font(k.ty.small)
                    .color(k.c.text_muted),
            )
            .children(class)
            .on_press(move |s: &mut Shell, tx: &mut Tx| {
                if edit::leave(s, tx) {
                    select_table(s, i);
                }
            });
        if k.touch_controls() {
            // A short name alone is narrower than a finger.
            tab = tab.min_w(widgets::target(k, 0.0));
        }
        let menu = active.then(|| {
            let button = small_button(
                k,
                &icons::ELLIPSIS,
                format!("Table {} actions", table.name),
                "Table actions",
            )
            .expanded(d.menu == Some(Menu::Table))
            .on_press(|s: &mut Shell| toggle(s, Menu::Table))
            .build(k);
            KitMenu::new(menu_key(&Menu::Table))
                .trigger(button)
                .build_trigger(k)
        });
        let line = if active {
            k.c.bg_accent
        } else {
            Color::TRANSPARENT
        };
        row()
            .key(format!("data-tab-box-{i}"))
            .center_y()
            .border_sides([0.0, 0.0, 2.0, 0.0], line)
            .child(tab)
            .children(menu)
    });
    let add = small_button(k, &icons::PLUS, "Add table".to_owned(), "Add table")
        .on_press(add_table)
        .build(k)
        .key("data-add-table");
    row()
        .key("data-tabs")
        .role("tablist")
        .label("Tables")
        .w_full()
        .px(SIDE)
        .gap(4.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base)
        .scroll_x()
        .children(tabs.collect::<Vec<_>>())
        .child(add)
}

fn grid(d: &Databases, table: &Table, k: &std::rc::Rc<Kit>) -> El {
    let (rows, k2) = (table.rows.len(), k.clone());
    let columns = d.widths.iter().map(|width| column_width(k, *width));
    let width = 2.0 * edge_width(k) + columns.sum::<f32>();
    let lines = col()
        .key("data-rows")
        .growth(GrowthSpec::default())
        .virtual_rows(
            rows,
            row_height(k),
            |s: &Shell, i| {
                let table = s.get::<Databases>().table();
                match table.and_then(|t| t.ids.get(i)).filter(|id| !id.is_empty()) {
                    Some(id) => Cow::Owned(format!("data-row-{id}-{i}")),
                    None => Cow::Owned(format!("data-row-{i}")),
                }
            },
            move |s: &Shell, i| line(s, i, &k2).unwrap_or_else(el),
        );
    let grid = col()
        .key(KEY)
        .role("grid")
        .label(format!("Table {}", table.name))
        .w(width)
        .focusable(true)
        .no_focus_ring()
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_base)
        .child(head(d, table, k))
        .child(lines)
        .on_key(edit::on_grid_key);
    let empty = if table.columns.is_empty() {
        Some("This table has no columns.")
    } else if rows == 0 {
        Some("No rows.")
    } else {
        None
    };
    let empty = empty.map(|line| {
        text(line)
            .key("data-no-rows")
            .font(k.ty.ui)
            .color(k.c.text_muted)
            .px(4.0)
            .py(12.0)
    });
    let add = row()
        .key("data-add-row")
        .role("button")
        .label("Add row")
        .h(widgets::target(k, 36.0))
        .px(12.0)
        .gap(6.0)
        .center_y()
        .radius(k.radius.md)
        .border(1.0, k.c.border_base)
        .border_dash(4.0, 3.0)
        .focusable(true)
        .child(icon(&icons::PLUS, 16.0).color(k.c.icon_muted).a11y_hidden())
        .child(
            text("Add row")
                .font(font())
                .color(k.c.text_muted)
                .a11y_hidden(),
        )
        .on_press(|s: &mut Shell, tx: &mut Tx| {
            if s.width() == Width::Narrow {
                RowForm::open(s, None, tx);
            } else {
                edit::add_row(s);
            }
        });
    let area = col()
        .key("data-grid-area")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll_xy()
        .child(
            // As wide as the grid, else it could not be scrolled sideways.
            col()
                .w(width + 2.0 * SIDE)
                .px(SIDE)
                .pb(SIDE)
                .child(grid)
                .children(empty)
                .child(row().key("data-add-row-line").pt(8.0).child(add)),
        );
    area.scroll_bars_xy(k)
}

/// The lines right of and under a cell; the grid draws those above it.
const LINES: [f32; 4] = [0.0, 1.0, 1.0, 0.0];

fn head(d: &Databases, table: &Table, k: &Kit) -> El {
    let fill = k.ext::<Colors>().sidebar;
    let edge = || {
        row()
            .w(edge_width(k))
            .center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base)
    };
    let columns = table.columns.iter().zip(&d.widths).enumerate();
    let columns = columns.map(|(i, (column, width))| {
        let kind = look::type_label(column);
        let menu = Menu::Column(column.name.clone());
        let button = small_button(
            k,
            &icons::ELLIPSIS,
            format!("Column {} actions", column.name),
            "Column actions",
        )
        .expanded(d.menu.as_ref() == Some(&menu))
        .on_press({
            let menu = menu.clone();
            move |s: &mut Shell| toggle(s, menu.clone())
        })
        .build(k);
        let button = KitMenu::new(menu_key(&menu))
            .trigger(button)
            .build_trigger(k);
        let first = if i == 0 { 1.0 } else { 0.0 };
        row()
            .key(format!("data-head-{i}"))
            .role("columnheader")
            .label(format!("{} {kind}", column.name))
            .w(column_width(k, *width))
            .px(10.0)
            .py(5.0)
            .gap(4.0)
            .border_sides([0.0, 1.0, 1.0, first], k.c.border_base)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(
                        text(column.name.clone())
                            .font(TextStyle::new(14.0, 600.0).lh(20.0))
                            .color(k.c.text_base)
                            .truncate(),
                    )
                    .child(
                        text(kind)
                            .font(TextStyle::new(11.0, 400.0).lh(15.0))
                            .color(k.c.text_muted)
                            .truncate(),
                    ),
            )
            .child(button)
    });
    let add = small_button(k, &icons::PLUS, "Add column".to_owned(), "Add column")
        .on_press(|s: &mut Shell, tx: &mut Tx| ColumnDialog::open(s, None, tx))
        .build(k)
        .key("data-add-column");
    row()
        .key("data-head")
        .role("row")
        .items_stretch()
        .fill(fill)
        .sticky_top(0.0)
        .child(edge())
        .children(columns.collect::<Vec<_>>())
        .child(edge().child(add))
}

fn line(s: &Shell, at: usize, k: &Kit) -> Option<El> {
    let d = s.get::<Databases>();
    let (table, around) = (d.table()?, around(s)?);
    let values = table.rows.get(at)?;
    let button = small_button(
        k,
        &icons::ELLIPSIS,
        format!("Row {} actions", at + 1),
        "Row actions",
    )
    .expanded(d.menu == Some(Menu::Row(at)))
    .on_press(move |s: &mut Shell| toggle(s, Menu::Row(at)))
    .build(k);
    let button = KitMenu::new(menu_key(&Menu::Row(at)))
        .trigger(button)
        .build_trigger(k);
    let edge = row()
        .w(edge_width(k))
        .pt(2.0)
        .center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base);
    let columns = table.columns.iter().zip(values).zip(&d.widths).enumerate();
    let cells = columns.map(|(i, ((column, value), width))| {
        let at = Cell { row: at, column: i };
        cell(d, at, column, value, around, k).w(column_width(k, *width))
    });
    Some(
        row()
            .role("row")
            .items_stretch()
            .min_h(row_height(k))
            .child(edge.child(button))
            .children(cells.collect::<Vec<_>>()),
    )
}

fn cell(d: &Databases, at: Cell, column: &Column, value: &str, around: Around, k: &Kit) -> El {
    let selected = d.selected == Some(at);
    let editing = d.editing.as_ref().filter(|e| e.at == at);
    let first = if at.column == 0 { 1.0 } else { 0.0 };
    let [top, right, bottom, _] = LINES;
    let mut cell = row()
        .key(cell_key(at))
        .role("gridcell")
        .a11y_selected(selected)
        .px(10.0)
        // One line of text is in the middle of the row.
        .py(6.0 + widgets::slop(k, 30.0))
        .border_sides([top, right, bottom, first], k.c.border_base)
        .cursor(Cursor::Default)
        .on_press(move |s: &mut Shell, tx: &mut Tx| {
            if s.width() == Width::Narrow {
                RowForm::open(s, Some(at.row), tx);
            } else {
                edit::on_cell_press(s, at, tx);
            }
        });
    if selected {
        cell = cell.outline(2.0, -2.0, k.c.bg_accent);
    }
    if let Some((editing, editor)) = editing.and_then(|e| Some((e, edit::view(e, column, k)?))) {
        let is_refused = editing.refused.is_some();
        let ground = if is_refused { tint(RED) } else { k.c.page };
        return cell.fill(ground).child(editor);
    }
    if is_bool(column) {
        let yes = value == "true";
        let mark = if yes { "✓" } else { "" };
        return cell
            .label(if yes { "yes" } else { "no" })
            .child(text(mark).font(font()).color(k.c.text_base).a11y_hidden());
    }
    let look = look::look(column, value, around);
    let cell = match look::note(column, look.fit) {
        Some(note) => cell.label(format!("{} ({note})", look.text)).help(note),
        None => cell.label(look.text.clone()),
    };
    let cell = match look.fit {
        Fit::Invalid => cell.fill(tint(RED)).invalid(true),
        Fit::OtherClass => cell.fill(tint(AMBER)),
        Fit::Good | Fit::Missing => cell,
    };
    // The first press of the two selected the cell.
    let cell = cell.on_double_press(move |s: &mut Shell, tx: &mut Tx| {
        if s.get::<Databases>().editing.is_none() {
            edit::start(s, at, None, tx);
        }
    });
    if look.items.is_empty() {
        let right = column.column_type == "number";
        let shown = value_text(&look, k);
        if right {
            cell.child(el().grow(1.0)).child(shown.align(Align::End))
        } else {
            cell.child(shown)
        }
    } else {
        let chips = look.items.iter().enumerate().map(|(i, item)| {
            row()
                .key(format!("chip-{i}"))
                .shrink()
                .min_w(0.0)
                .px(8.0)
                .radius(10.0)
                .border(1.0, k.c.border_base)
                .fill(k.ext::<Colors>().sidebar)
                .child(value_text(item, k).font(TextStyle::new(12.8, 400.0).lh(18.0)))
        });
        cell.child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .flex_wrap()
                // A finger must not hit the link in the line above.
                .gaps(4.0 + 2.0 * widgets::slop(k, 24.0), 4.0)
                .children(chips.collect::<Vec<_>>()),
        )
    }
}

/// One value: a link when it opens something.
fn value_text(look: &CellLook, k: &Kit) -> El {
    let shown = text(look.text.clone())
        .font(font())
        .wrap_anywhere()
        .shrink()
        .min_w(0.0);
    let Some(opens) = look.opens.clone() else {
        return if look.fit == Fit::Missing {
            shown.font(font().italic()).color(k.c.text_muted)
        } else {
            shown.color(k.c.text_base)
        };
    };
    let reach = widgets::slop(k, font().line_px());
    shown
        .role("link")
        .label(look.text.clone())
        // A short word is narrower than a finger.
        .min_w(widgets::target(k, 0.0) - 2.0 * reach)
        .hit_slop(reach)
        .color(k.ext::<Colors>().link)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Shell, tx: &mut Tx| match &opens {
            Opens::Page(uuid) => s.open(Target::object(uuid), How::Push, tx),
            Opens::Address(address) => {
                if let Err(why) = crate::open_address(s, address, tx) {
                    say(s, Some(why));
                }
            }
        })
}

fn menu_key(menu: &Menu) -> String {
    match menu {
        Menu::Table => "data-menu-table".to_owned(),
        Menu::Column(name) => format!("data-menu-column-{name}"),
        Menu::Row(at) => format!("data-menu-row-{at}"),
    }
}

fn toggle(s: &mut Shell, menu: Menu) {
    let d = s.get_mut::<Databases>();
    d.menu = (d.menu.as_ref() != Some(&menu)).then_some(menu);
}

/// The open menu, and the list of the cell being edited.
fn overlays(s: &Shell, d: &Databases, table: &Table, k: &Kit, layer: &mut Vec<El>) {
    if let Some(editing) = &d.editing
        && let edit::Editor::Pick(picker) = &editing.editor
    {
        picker.view(s, k, cell_key(editing.at), layer);
    }
    let Some(menu) = &d.menu else { return };
    let item = |icon, label: &str| {
        MenuItem::new(label.to_owned())
            .key(label.to_owned())
            .icon(icon)
    };
    let name = table.name.clone();
    let shown = KitMenu::new(menu_key(menu))
        .open(true)
        .min_width(180.0)
        .on_close(|s: &mut Shell| s.get_mut::<Databases>().menu = None);
    let shown =
        match menu {
            Menu::Table => {
                let class = table.class.clone().unwrap_or_default();
                let (n1, n2, n3) = (name.clone(), name.clone(), name);
                shown
                    .label("Table")
                    .item(item(&icons::PENCIL, "Rename table").on_select_tx(
                        move |s: &mut Shell, tx| Rename::open(s, n1.clone(), None, tx),
                    ))
                    .item(
                        item(&icons::TAG, "Set class").on_select_tx(move |s: &mut Shell, tx| {
                            let dialog = ClassDialog {
                                table: n2.clone(),
                                class: class.clone(),
                                before: class.clone(),
                            };
                            dialogs::open(s, Dialog::Class(dialog), tx);
                            tx.focus_when_shown(terms::For::Row.key(), true);
                        }),
                    )
                    .item(
                        item(&icons::TRASH2, "Delete table")
                            .danger(true)
                            .on_select_tx(move |s: &mut Shell, _| {
                                confirm_delete_table(s, n3.clone())
                            }),
                    )
            }
            Menu::Column(column) => {
                let (table, c1, c2) = (name.clone(), column.clone(), column.clone());
                let full = d
                    .table()
                    .and_then(|t| t.columns.iter().find(|c| c.name == *column));
                let full = full.cloned();
                shown
                    .label("Column")
                    .item(item(&icons::PENCIL, "Rename column").on_select_tx(
                        move |s: &mut Shell, tx| {
                            Rename::open(s, table.clone(), Some(c1.clone()), tx);
                        },
                    ))
                    .item(item(&icons::TYPE, "Edit column").on_select_tx(
                        move |s: &mut Shell, tx| ColumnDialog::open(s, full.clone(), tx),
                    ))
                    .item(
                        item(&icons::TRASH2, "Delete column")
                            .danger(true)
                            .on_select_tx(move |s: &mut Shell, _| {
                                confirm_delete_column(s, name.clone(), c2.clone());
                            }),
                    )
            }
            Menu::Row(at) => {
                let at = *at;
                shown
                    .label("Row")
                    .item(
                        item(&icons::PENCIL, "Edit row")
                            .on_select_tx(move |s: &mut Shell, tx| RowForm::open(s, Some(at), tx)),
                    )
                    .item(
                        item(&icons::TRASH2, "Delete row")
                            .danger(true)
                            .on_select_tx(move |s: &mut Shell, _| confirm_delete_row(s, at)),
                    )
            }
        };
    shown.build_overlay(k, layer);
}

fn add_table(s: &mut Shell) {
    change(
        s,
        |files| files.edit(DatabaseEdit::AddTable),
        |s, made, _| match made {
            Ok(made) => {
                let tables = s.get::<Databases>().data.iter().flat_map(|d| &d.tables);
                let new = tables
                    .map(|t| Some(&t.name))
                    .position(|t| t == made.table.as_ref());
                // The person may have gone on in this table.
                if s.get::<Databases>().is_idle() {
                    if let Some(at) = new {
                        select_table(s, at);
                    }
                    say(s, None);
                }
            }
            Err(why) => say(s, Some(why)),
        },
    );
}

fn confirm_delete_table(s: &mut Shell, table: String) {
    s.get_mut::<Databases>().menu = None;
    let ask = Confirm {
        title: "Delete table?".to_owned(),
        text: format!("Table {table} and all its rows are deleted."),
        yes: "Delete".to_owned(),
        danger: true,
    };
    s.confirm(ask, move |s, _| {
        change(
            s,
            move |files| files.edit(DatabaseEdit::DeleteTable { table }),
            |s, made, _| match made {
                Ok(_) if s.get::<Databases>().is_idle() => {
                    select_table(s, 0);
                    say(s, None);
                }
                Ok(_) => {}
                Err(why) => say(s, Some(why)),
            },
        );
    });
}

fn confirm_delete_column(s: &mut Shell, table: String, column: String) {
    s.get_mut::<Databases>().menu = None;
    let ask = Confirm {
        title: "Delete column?".to_owned(),
        text: format!("Column {column} and its values in every row of {table} are deleted."),
        yes: "Delete".to_owned(),
        danger: true,
    };
    s.confirm(ask, move |s, _| {
        change(
            s,
            move |files| files.edit(DatabaseEdit::DeleteColumn { table, column }),
            |s, made, _| say(s, made.err()),
        );
    });
}
