//! The tree on screen: its rows, the keys in it and dragging.

use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbruno_shell::{Colors, How, Shell, Target, icons, widgets};
use rune::{
    Cx, DragPayload, El, Icon, Key as Press, KeyEvent, PayloadHover, PointerEvent, ScrollSpec, Tx,
    col, el, icon, row, text,
};
use rune_kit::headless::tree::{TreeItemAria, aria_tree};
use rune_kit::{IconButton, IconButtonVariant, Kit, KitCx};

use crate::dialogs;
use crate::menus;
use crate::model::{self, Info, Item, Key, Row, Step, What, Zone};
use crate::moves;
use crate::scroll::{self, Stand};
use crate::state::{self, DropSpot, ROWS, RowMenu, TREE, Tree};
use crate::{create, remove};

/// How high a row is for the mouse.
pub const HEIGHT: f32 = 28.0;
const PADDING: f32 = 8.0;
const INDENT: f32 = 14.0;

/// What is dragged: the id of the row.
struct Dragged(String);

/// How high a row is now.
fn height(k: &Kit) -> f32 {
    widgets::target(k, HEIGHT)
}

pub fn view(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) -> El {
    let k = cx.kit();
    scroll::rows_are(s, height(&k));
    let tree = s.get::<Tree>();
    let cursor = tree.cursor_at().map(|i| tree.rows[i].item.key());
    let kit = k.clone();
    let rows = col().key("rows").w_full().virtual_rows(
        tree.rows.len(),
        height(&k),
        |s: &Shell, i| s.get::<Tree>().rows[i].item.key().into(),
        move |s: &Shell, i| draw(s, &s.get::<Tree>().rows[i], &kit),
    );
    let mut inside = col().w_full().child(rows);
    if tree.rows.is_empty() && s.vault().is_some() {
        inside = inside.children(no_rows(tree, &k));
    }
    if let Some(dragged) = tree.dragged.as_deref().and_then(|id| tree.row(id)) {
        inside = inside.child(end_zone(tree, &dragged.item, &k));
    }
    let list = k.scroll_bar(
        col()
            .key(ROWS)
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .on_scroll_offset_state(scroll::moved)
            .on_secondary_press(|s: &mut Shell, at, _| {
                // A view has no empty space to make something in.
                if s.get::<Tree>().shown_view().is_none() {
                    s.get_mut::<Tree>().menu = Some(RowMenu { row: None, at });
                }
            })
            .child(inside),
    );
    let whole = aria_tree(col().key(TREE), Some("Page tree"), false, cursor.as_deref())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .no_focus_ring()
        .on_key(key)
        .on_focus_change(|s: &mut Shell, focused, _| {
            let tree = s.get_mut::<Tree>();
            tree.focused = focused;
            tree.leaving = false;
        })
        .child(list);
    menus::with_menu(s, whole, &k, layer)
}

/// Why there are no rows, once that is known.
fn no_rows(tree: &Tree, k: &Kit) -> Option<El> {
    let Err(why) = tree.read.as_ref()? else {
        let none = text("No pages yet.").font(k.ty.ui);
        return Some(none.color(k.c.text_muted).px(PADDING));
    };
    let again = widgets::secondary("Try again").on_press(|s: &mut Shell| s.reload_objects());
    let what = text("Could not read the tree").font(k.ty.ui_medium);
    let why = text(why.clone()).font(k.ty.small).color(k.c.text_muted);
    Some(
        col()
            .key("tree-unread")
            .w_full()
            .px(PADDING)
            .gap(8.0)
            .child(what.color(k.c.danger.fg).wrap())
            .child(why.wrap_anywhere())
            .child(row().child(again.build(k).key("tree-read-again"))),
    )
}

fn draw(s: &Shell, line: &Row, k: &Kit) -> El {
    let tree = s.get::<Tree>();
    let item = &line.item;
    let colors = k.ext::<Colors>();
    let folder = !item.is_object();
    let missing = matches!(item.what, What::Object { missing: true, .. });
    let open = item.uuid().is_some_and(|u| s.target().about() == Some(u)) && !missing;
    let ink = if folder || missing {
        k.c.text_muted
    } else {
        k.c.text_base
    };
    let place = |zone| tree.drop == Some(DropSpot::Row(item.id.clone(), zone));
    let into = place(Zone::First) || place(Zone::Last);
    let start = PADDING + item.depth as f32 * INDENT + if folder { 0.0 } else { 4.0 };

    let aria = TreeItemAria {
        label: None,
        level: item.depth as u32 + 1,
        expanded: folder.then_some(line.expanded),
        selected: open,
        pos_in_set: None,
    };
    let mut line_el = aria
        .label(&label(s, item))
        .apply(row())
        .w_full()
        .h(height(k))
        .pl(start)
        .pr(4.0)
        .gap(6.0)
        .center_y()
        .radius(k.radius.sm)
        .focusable(false);
    if open {
        line_el = line_el.fill(colors.accent);
    } else if into {
        line_el = line_el.fill(colors.accent_hover);
    } else {
        line_el = line_el.hover_fill(colors.accent);
    }
    if into {
        line_el = line_el.outline(1.0, -1.0, k.c.bg_accent);
    } else if tree.focused && tree.cursor.as_deref() == Some(&item.id) {
        line_el = line_el.child(
            el().key("tree-ring")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .radius(k.radius.sm)
                .border(2.0, k.c.border_focus)
                .a11y_hidden(),
        );
    }
    if tree.dragged.as_deref() == Some(&item.id) {
        line_el = line_el.opacity(0.5);
    }

    if folder {
        let mark = if line.expanded {
            &icons::CHEVRON_DOWN
        } else {
            &icons::CHEVRON_RIGHT
        };
        line_el = line_el.child(icon(mark, 12.0).color(k.c.icon_muted).a11y_hidden());
    }
    let mut font = if folder { k.ty.ui_medium } else { k.ty.ui };
    if missing {
        font = font.italic();
    }
    line_el = line_el
        .child(
            icon(mark(s, line), 16.0)
                .key("icon")
                .color(ink)
                .a11y_hidden(),
        )
        .child(
            text(shown_name(item).to_owned())
                .key("label")
                .font(font)
                .color(ink)
                .truncate()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .a11y_hidden(),
        );
    if let What::Query(Some(info)) = &item.what {
        let (note, ink) = match info {
            Info::Error(e) => (format!("error: {e}"), k.c.danger.fg),
            Info::Shown(n, of) => (format!("{n} of {of}"), k.c.text_muted),
        };
        let note = text(note.clone())
            .font(k.ty.small)
            .color(ink)
            .truncate()
            .max_w(120.0)
            .help(note);
        line_el = line_el.child(note);
    }
    // A finger holds the row instead: its menu has all of them.
    let hovered = tree.hovered.as_deref() == Some(&item.id) && !k.touch_controls();
    if hovered && tree.dragged.is_none() {
        line_el = line_el.children(buttons(s, item, k));
    }
    // The line shows where a dropped row goes.
    for (zone, before) in [(Zone::Before, true), (Zone::After, false)] {
        if place(zone) {
            let (top, bottom) = if before {
                (Some(-1.0), None)
            } else {
                (None, Some(-1.0))
            };
            line_el = line_el.child(
                el().key("drop-line")
                    .pin(Some(start), top, Some(0.0), bottom)
                    .h(2.0)
                    .fill(k.c.bg_accent)
                    .a11y_hidden(),
            );
        }
    }
    let line_el = if item.is_folder() && item.at.is_none() {
        line_el.help(item.id.clone())
    } else {
        line_el
    };
    with_drag(with_presses(line_el, item), item, k)
}

fn with_presses(line: El, item: &Item) -> El {
    let (pressed, hovered, menu) = (item.id.clone(), item.id.clone(), item.id.clone());
    line.on_press(move |s: &mut Shell, tx: &mut Tx| {
        s.get_mut::<Tree>().cursor = Some(pressed.clone());
        tx.focus(TREE, false);
        activate(s, &pressed, tx);
    })
    .on_hover_change(move |s: &mut Shell, over, _| {
        let tree = s.get_mut::<Tree>();
        if over {
            tree.hovered = Some(hovered.clone());
        } else if tree.hovered.as_deref() == Some(&hovered) {
            tree.hovered = None;
        }
    })
    .on_secondary_press(move |s: &mut Shell, at, _| {
        let tree = s.get_mut::<Tree>();
        tree.cursor = Some(menu.clone());
        tree.menu = Some(RowMenu {
            row: Some(menu.clone()),
            at,
        });
    })
}

fn with_drag(line: El, item: &Item, k: &Kit) -> El {
    // What a query found has no place of its own.
    let in_view = item.id.starts_with('~');
    let fixed = in_view && item.at.is_none();
    // Held by a finger, a row that can be dragged would not open its menu.
    let line = if fixed || k.touch_controls() {
        line
    } else {
        let (id, started) = (item.id.clone(), item.id.clone());
        line.on_drag_payload(move |_: &Shell| Some(DragPayload::new(Dragged(id.clone()))))
            .drag_threshold(4.0)
            .drag_preview_label(shown_name(item))
            .drag_ghost_offset(12.0, 8.0)
            .on_payload_drag_start(move |s: &mut Shell, _, _| {
                s.get_mut::<Tree>().dragged = Some(started.clone());
            })
            .on_payload_drag_end(|s: &mut Shell, _, _| {
                let tree = s.get_mut::<Tree>();
                tree.dragged = None;
                tree.drop = None;
            })
    };
    let (over, on) = (item.id.clone(), item.id.clone());
    line.on_payload_hover(move |s: &mut Shell, hover, _| {
        let spot = hover.point().and_then(|at| spot_on(s, &over, &at));
        hovered(s, hover, spot);
    })
    .on_payload_drop_as(move |s: &mut Shell, dragged: &Dragged, at, _| {
        if let Some(spot) = spot_on(s, &on, &at) {
            moves::drop_on(s, &dragged.0, &spot);
        }
    })
}

fn spot_on(s: &Shell, id: &str, at: &PointerEvent) -> Option<DropSpot> {
    let line = s.get::<Tree>().row(id)?;
    let part = if at.h > 0.0 { at.y / at.h } else { 0.5 };
    Some(DropSpot::Row(id.to_owned(), model::zone(line, part)))
}

/// Show where the row would go, if it can go there.
fn hovered(s: &mut Shell, hover: &PayloadHover, spot: Option<DropSpot>) {
    let Some(Dragged(id)) = hover.downcast_ref::<Dragged>() else {
        return;
    };
    let spot = spot.filter(|spot| !hover.left() && moves::can_drop(s, id, spot));
    s.get_mut::<Tree>().drop = spot;
}

/// Below the rows while one is dragged: to the end of the root.
fn end_zone(tree: &Tree, dragged: &Item, k: &Kit) -> El {
    let at_root = match &dragged.at {
        Some(at) => at.len() == 1,
        None => dragged.parent().is_empty(),
    };
    let what = if at_root {
        "Drop here to move to the end"
    } else {
        "Drop here to move to the root"
    };
    let over = tree.drop == Some(DropSpot::End);
    let ink = if over { k.c.bg_accent } else { k.c.border_base };
    let zone = row()
        .key("tree-end")
        .label(what)
        .w_full()
        .h(HEIGHT * 1.5)
        .mt(4.0)
        .center()
        .radius(k.radius.sm)
        .border(1.0, ink)
        .border_dash(4.0, 3.0)
        .on_payload_hover(|s: &mut Shell, hover, _| hovered(s, hover, Some(DropSpot::End)))
        .on_payload_drop_as(|s: &mut Shell, dragged: &Dragged, _, _| {
            moves::drop_on(s, &dragged.0, &DropSpot::End);
        })
        .child(text(what).font(k.ty.small).color(k.c.text_muted).truncate());
    if over {
        zone.fill(k.ext::<Colors>().accent_hover)
    } else {
        zone
    }
}

pub fn shown_name(item: &Item) -> &str {
    if item.name.is_empty() {
        "Untitled"
    } else {
        &item.name
    }
}

/// The name of the row, with the type of what is not a note.
fn label(s: &Shell, item: &Item) -> String {
    let name = shown_name(item);
    match &item.what {
        What::Object {
            uuid,
            kind,
            missing: false,
            ..
        } if *kind != ObjectType::Note => {
            let entry = s.objects().entry(uuid);
            format!("{name}, {}", entry.map_or(kind.label(), type_name))
        }
        _ => name.to_owned(),
    }
}

enum File {
    Image,
    Pdf,
    Other,
}

fn file(entry: &ObjectEntry) -> File {
    let name = entry.file.as_deref().unwrap_or(&entry.title);
    let end = name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
    match end.as_deref() {
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "svg" | "bmp" | "ico") => {
            File::Image
        }
        Some("pdf") => File::Pdf,
        _ => File::Other,
    }
}

/// "Note", "Image", "Agent memory"
pub fn type_name(entry: &ObjectEntry) -> &'static str {
    if entry.object_type != ObjectType::Attachment {
        return entry.object_type.label();
    }
    match file(entry) {
        File::Image => "Image",
        File::Pdf => "PDF",
        File::Other => "File",
    }
}

pub fn icon_of(entry: &ObjectEntry) -> &'static Icon {
    match (entry.object_type, file(entry)) {
        (ObjectType::Attachment, File::Image) => &icons::FILE_IMAGE,
        (ObjectType::Attachment, File::Pdf) => &icons::FILE_TEXT,
        (kind, _) => icons::of(kind),
    }
}

fn mark(s: &Shell, line: &Row) -> &'static Icon {
    match &line.item.what {
        What::Folder { .. } if line.expanded => &icons::FOLDER_OPEN,
        What::Folder { .. } => &icons::FOLDER,
        What::Query(_) => &icons::SEARCH,
        What::Object { uuid, kind, .. } => {
            let entry = s.objects().entry(uuid);
            entry.map_or(icons::of(*kind), icon_of)
        }
    }
}

type RowAct = fn(&mut Shell, &str, &mut Tx);

/// The buttons at the end of the row under the pointer. A view has none.
fn buttons(s: &Shell, item: &Item, k: &Kit) -> Vec<El> {
    if s.get::<Tree>().shown_view().is_some() {
        return Vec::new();
    }
    let button = |key: &'static str, name: &'static str, icon: &'static Icon, act: RowAct| {
        let id = item.id.clone();
        let mut button = IconButton::new(icon)
            .variant(IconButtonVariant::Ghost)
            .label(name)
            .help(name)
            .side(20.0)
            .on_press(move |s: &mut Shell, tx: &mut Tx| act(s, &id, tx));
        if name == "Delete" {
            let red = k.c.danger.fg;
            button = button.skin_with(move |skin| skin.icon_hover(red));
        }
        // They never have the focus, and would show that of the tree. The keys
        // tell a press where it began: the ring comes into the row under it.
        let button = button.build(k).focusable(false).no_focus_ring();
        button.key(key)
    };
    if item.is_object() {
        vec![
            button(
                "row-move",
                "Move to…",
                &icons::FOLDER_INPUT,
                dialogs::move_object,
            ),
            button(
                "row-rename",
                "Rename",
                &icons::PENCIL,
                dialogs::rename_object,
            ),
            button("row-delete", "Delete", &icons::TRASH2, remove::ask),
        ]
    } else {
        let new: RowAct = |s, id, tx| {
            create::object(s, ObjectType::Note, Some(id.to_owned()), tx);
        };
        vec![
            button("row-new", "New note here", &icons::FILE_PLUS, new),
            button(
                "row-rename",
                "Rename folder",
                &icons::PENCIL,
                dialogs::rename_folder,
            ),
        ]
    }
}

/// A click or Enter on the row.
fn activate(s: &mut Shell, id: &str, tx: &mut Tx) {
    let Some(line) = s.get::<Tree>().row(id) else {
        return;
    };
    match &line.item.what {
        What::Object { missing: true, .. } => {}
        What::Object { uuid, .. } => {
            let target = Target::object(uuid.clone());
            s.open(target, How::Push, tx);
        }
        _ => {
            let open = !line.expanded;
            state::fold(s, id, open, tx);
        }
    }
}

/// The keys of the tree. `r`, `m` and Delete are commands, see `actions`.
/// Without rows none is for the tree, and Tab goes on.
fn key(s: &mut Shell, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let letter = match &ev.key {
        Press::Text(t) => t.as_str(),
        _ => "",
    };
    let up = ev.key == Press::Up || letter.eq_ignore_ascii_case("k");
    let down = ev.key == Press::Down || letter.eq_ignore_ascii_case("j");
    if ev.mods.cmd || ev.mods.ctrl {
        return false;
    }
    if ev.mods.alt {
        if up || down {
            moves::nudge(s, down);
        }
        return up || down;
    }
    let leaving = std::mem::take(&mut s.get_mut::<Tree>().leaving);
    if s.get::<Tree>().rows.is_empty() {
        return false;
    }
    let key = match &ev.key {
        // First the menu closes.
        Press::Escape if s.get::<Tree>().menu.is_some() => return false,
        Press::Escape => return leave(s, tx),
        Press::Tab if leaving => return false,
        Press::Tab if ev.mods.shift => Key::Previous,
        Press::Tab => Key::Next,
        _ if ev.mods.shift => return false,
        _ if up => Key::Previous,
        _ if down => Key::Next,
        Press::Left => Key::Left,
        Press::Right => Key::Right,
        Press::Enter => Key::Enter,
        _ => match letter {
            "h" => Key::Left,
            "l" => Key::Right,
            " " => Key::Space,
            _ => return false,
        },
    };
    let tree = s.get::<Tree>();
    let id = |i: usize| tree.rows[i].item.id.clone();
    match model::step(&tree.rows, tree.cursor_at(), key) {
        Some(Step::Focus(i)) => {
            let id = id(i);
            focus_row(s, id, tx);
            // The person went on with the keys after a click.
            tx.focus(TREE, true);
        }
        Some(Step::Fold(i, open)) => {
            let id = id(i);
            state::fold(s, &id, open, tx);
        }
        Some(Step::Open(i)) => {
            let id = id(i);
            activate(s, &id, tx);
        }
        None => {}
    }
    true
}

/// Tab stays in the rows, so Escape goes on to the page. Where nothing there
/// takes the focus, the next Tab leaves the tree.
fn leave(s: &mut Shell, tx: &mut Tx) -> bool {
    // The drawer closes with it.
    if scroll::stand(s) == Some(Stand::Drawer) {
        return false;
    }
    s.get_mut::<Tree>().leaving = true;
    tx.focus("main", true);
    true
}

pub fn focus_row(s: &mut Shell, id: String, tx: &mut Tx) {
    let tree = s.get_mut::<Tree>();
    if let Some(key) = tree.row(&id).map(|r| r.item.key()) {
        tx.scroll_into_view_in(ROWS, key);
        tree.cursor = Some(id);
    }
}
