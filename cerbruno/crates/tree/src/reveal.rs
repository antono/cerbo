//! The hidden sidebar slides over the page while the pointer is at the left
//! edge of the window.

use cerbruno_shell::{Colors, Place, Shell, Side, Width, toolbar_height};
use rune::{Cx, El, Spring, SpringPair, Transition, col, el};
use rune_kit::KitCx;

/// How near the edge the pointer must be.
const EDGE: f32 = 8.0;
/// The width of a sidebar nobody changed.
const WIDTH: f32 = 260.0;
/// It slides this long, in seconds.
const SLIDE: Spring = Spring::new(0.15, 0.0);

/// The pointer brought the sidebar out.
#[derive(Default)]
pub struct Out(bool);

/// Whether the sidebar is hidden and can come out.
fn waits(s: &Shell) -> bool {
    !s.panel_shown(Side::Tree) && s.width() != Width::Narrow && s.vault().is_some()
}

pub fn is_out(s: &Shell) -> bool {
    waits(s) && s.get::<Out>().0
}

pub fn overlay(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) {
    if !waits(s) {
        return;
    }
    let k = &cx.kit();
    // The toolbar stays above it.
    let top = toolbar_height(k);
    if !is_out(s) {
        if k.touch_controls() {
            // A finger has no hover. It swipes from the edge instead.
            return;
        }
        // It only watches the pointer: the page below still gets the clicks.
        layer.push(
            el().key("tree-edge")
                .pin(Some(0.0), Some(top), None, Some(0.0))
                .w(EDGE)
                .on_hover_change(|s: &mut Shell, over, _| {
                    if over && !s.dialog_open() {
                        s.get_mut::<Out>().0 = true;
                    }
                }),
        );
        return;
    }
    let colors = k.ext::<Colors>();
    let width = s.settings().sidebar_width.map_or(WIDTH, f32::from);
    let mut above = Vec::new();
    let mut panel = col()
        .key("tree-revealed")
        .role("navigation")
        .label("Page tree")
        .pin(Some(0.0), Some(0.0), None, Some(0.0))
        .w(width)
        .padding(8.0)
        .gap(8.0)
        .fill(colors.sidebar)
        .border_sides([0.0, 1.0, 0.0, 0.0], k.c.border_base)
        .shadow(8.0, 32.0, k.c.black.alpha(0.25))
        .transition(slide(width))
        .on_hover_change(|s: &mut Shell, over, _| {
            if !over {
                s.get_mut::<Out>().0 = false;
            }
        });
    for place in [Place::Sidebar, Place::SidebarFoot] {
        let parts = s.plugins().iter().flat_map(|p| p.parts);
        let mut parts: Vec<_> = parts.filter(|p| p.place == place && (p.when)(s)).collect();
        parts.sort_by_key(|p| p.order);
        panel = panel.children(parts.into_iter().map(|p| (p.view)(s, cx, &mut above)));
    }
    // The shadow does not fall on the toolbar.
    layer.push(
        el().key("tree-below-toolbar")
            .pin(Some(0.0), Some(top), Some(0.0), Some(0.0))
            .clip_y()
            .child(panel),
    );
    layer.extend(above);
}

/// In from the left and out again. It does not fade while it moves.
fn slide(width: f32) -> Transition {
    Transition::offset(-width, 0.0)
        .springs(SpringPair::new(SLIDE, SLIDE))
        .fade_last(0.01)
}
