//! The window: the toolbar, the sidebar, the main area and the right panel,
//! each filled by the plugins.

use rune::{
    Color, Cursor, Cx, Drag, El, Key, KeyEvent, LoopSpec, Phase, ScrollSpec, SwipeEdge, TextStyle,
    Tx, col, el, icon, row, text,
};
use rune_kit::{Kit, KitCx};

use crate::layout::{RIGHT_WIDTH, Side, TREE_WIDTH, Width};
use crate::plugin::{Badge, BadgeKind, DotColor};
use crate::theme::help_look;
use crate::{
    Colors, Place, Shell, Tab, Target, commands, dialogs, message, toolbar, toolbar_height, widgets,
};

/// The width of the line beside a docked panel.
const LINE: f32 = 1.0;
/// How near to the edge of the window a swipe for the tree begins, and how far
/// it has to go.
const SWIPE_FROM: f32 = 20.0;
const SWIPE: f32 = 48.0;
/// The key of the main area.
pub(crate) const MAIN: &str = "main";

pub(crate) fn view(s: &Shell, cx: &mut Cx<Shell>) -> El {
    let zoom = s.zoom() as f32;
    cx.zoom(zoom);
    s.window.look(cx, zoom);
    cx.with_kit(s.window.themes.get(s.theme()), |cx| themed(s, cx))
}

fn themed(s: &Shell, cx: &mut Cx<Shell>) -> El {
    let k = cx.kit();
    cx.titlebar_height(toolbar_height(&k) * s.zoom() as f32);
    cx.help_look(help_look(&k));
    cx.focus_ring(2.0, 0.0, k.c.border_focus);
    cx.foreground(k.c.text_base);
    cx.press_on_return();

    let mut layer = Vec::new();
    let bar = toolbar::view(s, cx, &mut layer);
    let (tree, right) = s.panel_widths();
    let mut body = row().w_full().grow(1.0).min_h(0.0);
    if tree > 0.0 {
        // The line belongs to the width.
        let panel = sidebar(s, cx, &k, &mut layer).w(tree - LINE);
        body = body.child(panel).child(handle(s, Side::Tree, &k));
    }
    body = body.child(main(s, cx, &k, &mut layer));
    if right > 0.0 {
        let panel = right_panel(s, cx, &k, &mut layer).w(right - LINE);
        body = body.child(handle(s, Side::Right, &k)).child(panel);
    }
    if let Some(side) = s.floating() {
        let mut above = Vec::new();
        let panel = floating(s, side, cx, &k, &mut above);
        layer.push(panel);
        layer.extend(above);
    }
    for overlay in s.plugins().iter().filter_map(|p| p.overlay) {
        overlay(s, cx, &mut layer);
    }
    dialogs::questions(s, cx, &k, &mut layer);
    layer.push(dialogs::toasts(s, &k));
    let window = col()
        .w_full()
        .h_full()
        .fill(k.c.page)
        .child(bar)
        .child(body);
    // Only on a window that hides the tree: elsewhere a button of the toolbar
    // does it, and the edge belongs to what is there.
    let window = if s.panel_shown(Side::Tree) || s.vault().is_none() {
        window
    } else {
        window.on_edge_drag(SwipeEdge::Left, SWIPE_FROM, |s: &mut Shell, drag, _| {
            if drag.phase == Phase::Up && !drag.cancelled() && drag.dx > SWIPE {
                s.show_panel(Side::Tree, true);
            }
        })
    };
    let root = rune_kit::root(window, layer);
    let [top, right, bottom, left] = widgets::insets(cx);
    if [top, right, bottom, left] == [0.0; 4] {
        return root;
    }
    // The bars of a phone stand on the colour of the toolbar. Dialogs are
    // inside too, so the keyboard covers nothing of them.
    el().key("insets")
        .w_full()
        .h_full()
        .pt(top)
        .pr(right)
        .pb(bottom)
        .pl(left)
        .fill(k.ext::<Colors>().sidebar)
        .child(root)
}

/// A swipe to the left over the drawer of the tree closes it.
fn swiped_away(s: &mut Shell, drag: &mut Drag, _: &mut Tx) {
    if drag.phase == Phase::Up && !drag.cancelled() && drag.dx < -SWIPE {
        s.show_panel(Side::Tree, false);
    }
}

pub(crate) fn parts(s: &Shell, place: Place, cx: &mut Cx<Shell>, layer: &mut Vec<El>) -> Vec<El> {
    let mut parts: Vec<_> = s
        .plugins()
        .iter()
        .flat_map(|p| p.parts)
        .filter(|p| p.place == place && (p.when)(s))
        .collect();
    parts.sort_by_key(|p| p.order);
    parts.into_iter().map(|p| (p.view)(s, cx, layer)).collect()
}

fn sidebar(s: &Shell, cx: &mut Cx<Shell>, k: &Kit, layer: &mut Vec<El>) -> El {
    col()
        .key("sidebar")
        .role("navigation")
        .label("Page tree")
        .h_full()
        .padding(8.0)
        .gap(8.0)
        .fill(k.ext::<Colors>().sidebar)
        .children(parts(s, Place::Sidebar, cx, layer))
        .children(parts(s, Place::SidebarFoot, cx, layer))
}

/// The line between a docked panel and the main area. Dragging it changes the
/// width of the panel.
fn handle(s: &Shell, side: Side, k: &Kit) -> El {
    let (key, thick) = match side {
        Side::Tree => ("resize-tree", "resize-tree-thick"),
        Side::Right => ("resize-right", "resize-right-thick"),
    };
    let accent = k.c.bg_accent;
    let dragged = s.is_dragged(side);
    // Twice as wide under the pointer, without moving what is beside it.
    let thick = el()
        .key(thick)
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .w(2.0 * LINE)
        .fill(if dragged { accent } else { Color::TRANSPARENT })
        .group_fill(accent);
    el().key(key)
        .w(LINE)
        .h_full()
        .fill(k.c.border_base)
        .hit_slop(if k.touch_controls() { 12.0 } else { 4.0 })
        .hover_group()
        .cursor(Cursor::ResizeColumn)
        .on_drag(move |s: &mut Shell, drag, _| s.drag_panel(side, drag))
        .child(thick)
}

/// A panel over the main area: the tree from the left, the right panel from the
/// right or, in a narrow window, from below. A click beside it closes it.
fn floating(s: &Shell, side: Side, cx: &mut Cx<Shell>, k: &Kit, layer: &mut Vec<El>) -> El {
    let (w, h) = widgets::room(cx);
    let top = toolbar_height(k);
    let (panel, left, top, width, height) = match (side, s.width()) {
        (Side::Tree, _) => {
            let width = TREE_WIDTH.max(280.0).min(w - 48.0);
            let head = toolbar::drawer_head(s, k, layer);
            let rest = sidebar(s, cx, k, layer).w_full().grow(1.0).min_h(0.0);
            let drawer = col()
                .fill(k.ext::<Colors>().sidebar)
                .child(el().w_full().px(8.0).pt(8.0).child(head.grow(1.0)))
                .child(rest)
                .on_drag(swiped_away)
                .claims_drag_axis(true);
            (drawer, 0.0, top, width, h - top)
        }
        (Side::Right, Width::Narrow) => {
            let height = (h * 0.6).round();
            (right_panel(s, cx, k, layer), 0.0, h - height, w, height)
        }
        (Side::Right, _) => {
            let width = RIGHT_WIDTH.min(w - 48.0);
            (right_panel(s, cx, k, layer), w - width, top, width, h - top)
        }
    };
    let backdrop = if s.width() == Width::Narrow {
        k.c.scrim
    } else {
        Color::TRANSPARENT
    };
    el().key("floating")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(backdrop)
        .child(
            panel
                .absolute(left, top)
                .size(width, height)
                .shadow(8.0, 32.0, k.c.black.alpha(0.25))
                .modal(true, move |s: &mut Shell| s.show_panel(side, false)),
        )
}

fn main(s: &Shell, cx: &mut Cx<Shell>, k: &Kit, layer: &mut Vec<El>) -> El {
    let mut main = col()
        .key(MAIN)
        .role("main")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .children(parts(s, Place::AboveMain, cx, layer));
    main = match s.viewer() {
        Some(viewer) => {
            let header = viewer.header.map(|header| header(s, cx, layer));
            main.children(header).child((viewer.view)(s, cx, layer))
        }
        None => main.child(no_viewer(s, k)),
    };
    main.children(parts(s, Place::OverMain, cx, layer))
}

fn no_viewer(s: &Shell, k: &Kit) -> El {
    match s.target() {
        Target::Nothing if s.opening => message(k, "Opening the vault…", ""),
        Target::Nothing if s.vault().is_none() => message(k, "No vault is open", ""),
        Target::Nothing => message(k, "Choose a page", ""),
        Target::Failed(e) => message(k, "Cannot open", e),
        Target::Object { uuid, .. } => {
            let kind = s
                .objects()
                .entry(uuid)
                .map_or("Object", |e| e.object_type.as_str());
            message(
                k,
                s.objects().label(uuid),
                &format!("{kind}: cerbruno cannot show this yet."),
            )
        }
        Target::Trash => message(k, "Trash", "cerbruno cannot show this yet."),
        Target::History => message(k, "History", "cerbruno cannot show this yet."),
        Target::Diff(_) => message(k, "Changes", "cerbruno cannot show this yet."),
    }
}

fn right_panel(s: &Shell, cx: &mut Cx<Shell>, k: &Kit, layer: &mut Vec<El>) -> El {
    let tabs = s.tabs();
    let shown = s.tab();
    let strip = row()
        .key("tabs")
        .role("tablist")
        .label("Right panel")
        .w_full()
        .h(widgets::target(k, 32.0) + 1.0)
        .px(4.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base)
        .children(tabs.iter().map(|t| tab(s, t, shown == Some(t.id), k)));
    let mut panel = col()
        .key("right-panel")
        .role("complementary")
        .label("Right panel")
        .h_full()
        .fill(k.ext::<Colors>().sidebar)
        .children(parts(s, Place::RightPanelHead, cx, layer))
        .child(strip);
    if let Some(tab) = tabs.iter().find(|t| shown == Some(t.id)) {
        // Another object starts at the top.
        let about = s.target().about().unwrap_or_default();
        let key = format!("panel-{}-{about}", tab.id);
        let id = tab.id;
        panel = panel.child(
            col()
                .key(key.clone())
                .role("tabpanel")
                .label(tab.title)
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .on_scroll_offset_state(move |s: &mut Shell, pos, tx| {
                    s.tab_scrolled(id, &key, pos.offset[1], tx);
                })
                .child((tab.view)(s, cx, layer)),
        );
    }
    panel
}

fn tab(s: &Shell, tab: &'static Tab, selected: bool, k: &Kit) -> El {
    let colors = k.ext::<Colors>();
    let badge = (tab.badge)(s);
    let label = match &badge {
        Some(badge) => format!("{}, {}", tab.title, badge.label),
        None => tab.title.to_owned(),
    };
    let action = format!("panel.right.{}", tab.id);
    let keys = commands::ACTIONS
        .iter()
        .find(|a| a.id == action)
        .and_then(|a| a.keys.first());
    let help = match keys {
        Some(chord) => format!("{label} ({})", chord.label()),
        None => label.clone(),
    };
    let ink = if selected {
        k.c.icon_accent
    } else {
        k.c.icon_muted
    };
    let id = tab.id;
    let mut button = row()
        .key(format!("tab-{id}"))
        .role("tab")
        .label(label)
        .help(help)
        .checked(selected)
        .size(widgets::target(k, 36.0), widgets::target(k, 32.0))
        .center()
        .hover_fill(colors.accent)
        .focusable(true)
        .tab_index(if selected { 0 } else { -1 })
        .on_press(move |s: &mut Shell| s.show_tab(Some(id)))
        .on_key(move |s: &mut Shell, ev, tx| tab_key(s, id, ev, tx))
        .child(icon(tab.icon, 16.0).color(ink).a11y_hidden())
        .children(badge.map(|badge| mark(id, &badge, k)));
    if selected {
        button = button.fill(colors.accent).child(
            el().pin(Some(0.0), None, Some(0.0), Some(0.0))
                .h(2.0)
                .fill(k.c.bg_accent),
        );
    }
    button
}

fn mark(id: &str, badge: &Badge, k: &Kit) -> El {
    let colors = k.ext::<Colors>();
    match badge.kind {
        BadgeKind::Count(count) => {
            let count = if count > 99 {
                "99+".to_owned()
            } else {
                count.to_string()
            };
            row()
                .pin(None, Some(2.0), Some(1.0), None)
                .h(13.0)
                .min_w(13.0)
                .px(3.0)
                .center()
                .radius(6.5)
                .fill(k.c.bg_accent)
                .child(
                    text(count)
                        .font(TextStyle::new(9.0, 600.0).lh(13.0))
                        .color(k.c.text_contrast),
                )
        }
        BadgeKind::Dot(color) => {
            let dot = el()
                .key(format!("tab-{id}-dot"))
                .pin(None, Some(5.0), Some(6.0), None)
                .size(7.0, 7.0)
                .radius(3.5);
            match color {
                DotColor::Good => dot.fill(k.c.bg_accent),
                DotColor::Busy => dot
                    .fill(k.c.bg_accent)
                    .looping(LoopSpec::opacity(1.2, 0.0, 0.4, 1.0)),
                DotColor::Attention => dot.fill(colors.context.amber),
                DotColor::Off => dot.fill(colors.sidebar).border(1.5, k.c.icon_muted),
            }
        }
    }
    .a11y_hidden()
}

/// The arrows go round the tabs; Home and End jump.
fn tab_key(s: &mut Shell, id: &str, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let ids: Vec<_> = s.tabs().iter().map(|t| t.id).collect();
    let Some(at) = ids.iter().position(|t| *t == id) else {
        return false;
    };
    let next = match ev.key {
        Key::Right => (at + 1) % ids.len(),
        Key::Left => (at + ids.len() - 1) % ids.len(),
        Key::Home => 0,
        Key::End => ids.len() - 1,
        _ => return false,
    };
    s.show_tab(Some(ids[next]));
    tx.focus(format!("tab-{}", ids[next]), true);
    true
}
