//! What the person set up around the content: theme, zoom, panels, tabs, and
//! the size and title of the window.

use std::cell::Cell;
use std::collections::HashMap;

use cerbo_core::ui_settings::{UiSettings, WindowBounds};
use rune::{Cx, Drag, Phase, Tx};

use crate::layout::{self, Side, Width};
use crate::theme::{Theme, Themes};
use crate::{Action, Shell, Tab, Target, Viewer};

/// The size of a window nobody resized yet.
const SIZE: (f32, f32) = (1100.0, 760.0);
/// Stored sizes below this come from a broken window.
const SANE: (f32, f32) = (320.0, 240.0);

/// A menu of the toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BarMenu {
    New,
    More,
}

pub(crate) struct Window {
    pub themes: Themes,
    /// Only the view learns these from the toolkit.
    seen: Cell<Seen>,
    /// The panel over the main area, and the width it was opened in.
    floating: Option<(Side, Width)>,
    /// The panel being dragged and how wide it is by now.
    dragged: Option<(Side, f32)>,
    /// Not stored: every start has the default.
    right_width: f32,
    pub menu: Option<BarMenu>,
    /// The size of the window when that menu was opened.
    menu_size: (f32, f32),
    /// How far each tab is scrolled while the same object is open.
    pub scrolled: HashMap<&'static str, f32>,
    /// The tab whose place is known to be on screen.
    placed: Option<&'static str>,
    title: String,
    theme: Theme,
}

#[derive(Clone, Copy)]
struct Seen {
    /// In points of the zoomed view.
    size: (f32, f32),
    /// In points of the window, while it was neither maximized nor full screen.
    restored: (f32, f32),
    system_dark: bool,
}

impl Window {
    pub fn new(settings: &UiSettings) -> Window {
        let size = start_size(settings);
        Window {
            themes: Themes::new(),
            seen: Cell::new(Seen {
                size,
                restored: size,
                system_dark: false,
            }),
            floating: None,
            dragged: None,
            right_width: layout::RIGHT_WIDTH,
            menu: None,
            menu_size: size,
            scrolled: HashMap::new(),
            placed: None,
            title: String::new(),
            theme: Theme::System,
        }
    }

    pub fn look(&self, cx: &Cx<Shell>, zoom: f32) {
        let (w, h) = cx.window_size();
        let mut seen = self.seen.get();
        seen.size = (w, h);
        seen.system_dark = cx.system_dark();
        if !cx.is_maximized() && !cx.is_full_screen() {
            seen.restored = (w * zoom, h * zoom);
        }
        self.seen.set(seen);
    }
}

/// The size the window opens with: the one it was closed with.
pub(crate) fn start_size(settings: &UiSettings) -> (f32, f32) {
    let stored = settings.window_bounds.as_ref();
    stored
        .map(|b| (b.width as f32, b.height as f32))
        .filter(|size| is_sane(*size))
        .unwrap_or(SIZE)
}

fn is_sane((w, h): (f32, f32)) -> bool {
    w.is_finite() && h.is_finite() && w >= SANE.0 && h >= SANE.1
}

impl Shell {
    /// Run an action the person chose in a menu, by a key or in command mode.
    pub fn run(&mut self, action: &Action, tx: &mut Tx) {
        self.window.menu = None;
        (action.run)(self, tx);
    }

    pub(crate) fn toggle_menu(&mut self, menu: BarMenu) {
        let window = &mut self.window;
        window.menu = (window.menu != Some(menu)).then_some(menu);
        window.menu_size = window.seen.get().size;
    }

    pub fn theme(&self) -> Theme {
        Theme::from_setting(self.settings().theme.as_deref())
    }

    /// Whether the app is dark now, by choice or like the system.
    pub fn is_dark(&self) -> bool {
        self.theme().is_dark(self.window.seen.get().system_dark)
    }

    pub(crate) fn toggle_theme(&mut self) {
        let theme = if self.is_dark() { "light" } else { "dark" };
        self.change_settings(move |s| s.theme = Some(theme.to_owned()));
    }

    /// The interface zoom; 1 is the normal size.
    pub fn zoom(&self) -> f64 {
        layout::zoom(self.settings().zoom)
    }

    pub(crate) fn set_zoom(&mut self, zoom: f64) {
        self.change_settings(move |s| s.zoom = Some(zoom));
    }

    /// How much room the window has.
    pub fn width(&self) -> Width {
        Width::of(self.window.seen.get().size.0)
    }

    pub fn panel_shown(&self, side: Side) -> bool {
        let width = self.width();
        if side == Side::Right && self.tabs().is_empty() {
            return false;
        }
        if !side.is_docked(width) {
            return self.window.floating == Some((side, width));
        }
        let settings = self.settings();
        let shown = match side {
            Side::Tree => settings.left_sidebar_visible,
            Side::Right => settings.right_sidebar_visible,
        };
        shown.unwrap_or(true)
    }

    /// Show or hide a side panel. Only a docked one is remembered, and only one
    /// floats at a time.
    pub fn show_panel(&mut self, side: Side, show: bool) {
        let width = self.width();
        self.window.floating = (show && !side.is_docked(width)).then_some((side, width));
        if side.is_docked(width) {
            self.change_settings(move |s| match side {
                Side::Tree => s.left_sidebar_visible = Some(show),
                Side::Right => s.right_sidebar_visible = Some(show),
            });
        }
    }

    pub(crate) fn floating(&self) -> Option<Side> {
        let (side, width) = self.window.floating?;
        (width == self.width() && self.panel_shown(side)).then_some(side)
    }

    /// The docked panels in points: the tree, the right one. 0 is hidden.
    pub(crate) fn panel_widths(&self) -> (f32, f32) {
        let width = self.width();
        let of = |side: Side| {
            if side.is_docked(width) && self.panel_shown(side) {
                self.wanted_width(side)
            } else {
                0.0
            }
        };
        let window = self.window.seen.get().size.0;
        layout::docked(window, of(Side::Tree), of(Side::Right))
    }

    pub(crate) fn wanted_width(&self, side: Side) -> f32 {
        if let Some((dragged, points)) = self.window.dragged
            && dragged == side
        {
            return points;
        }
        match side {
            Side::Tree => self
                .settings()
                .sidebar_width
                .map_or(layout::TREE_WIDTH, f32::from),
            Side::Right => self.window.right_width,
        }
    }

    pub(crate) fn is_dragged(&self, side: Side) -> bool {
        self.window
            .dragged
            .is_some_and(|(dragged, _)| dragged == side)
    }

    pub(crate) fn drag_panel(&mut self, side: Side, drag: &mut Drag) {
        let (tree, right) = self.panel_widths();
        let (own, other) = match side {
            Side::Tree => (tree, right),
            Side::Right => (right, tree),
        };
        match drag.phase {
            Phase::Down => drag.data = own,
            Phase::Move => {
                let more = match side {
                    Side::Tree => drag.dx,
                    Side::Right => -drag.dx,
                };
                let window = self.window.seen.get().size.0;
                let points = layout::dragged(side, drag.data + more, window, other);
                self.window.dragged = Some((side, points));
            }
            Phase::Up => {
                let Some((_, points)) = self.window.dragged.take() else {
                    return;
                };
                if drag.cancelled() {
                    return;
                }
                match side {
                    Side::Tree => self.change_settings(move |s| {
                        s.sidebar_width = Some(points.round() as u16);
                    }),
                    Side::Right => self.window.right_width = points,
                }
            }
        }
    }

    /// The viewer that shows the target.
    pub(crate) fn viewer(&self) -> Option<&'static Viewer> {
        self.viewer_for(self.target())
    }

    pub(crate) fn viewer_for(&self, target: &Target) -> Option<&'static Viewer> {
        self.plugins()
            .iter()
            .flat_map(|p| p.viewers)
            .filter_map(|v| Some(((v.fits)(self, target)?, v)))
            .max_by_key(|(fit, _)| *fit)
            .map(|(_, v)| v)
    }

    /// The tabs the right panel has now, in their order.
    pub fn tabs(&self) -> Vec<&'static Tab> {
        // The agent needs no object.
        let ids = self.viewer().map_or(&["agent"][..], |v| v.tabs);
        let all = self.plugins().iter().flat_map(|p| p.tabs);
        let mut tabs: Vec<_> = all.filter(|t| ids.contains(&t.id)).collect();
        tabs.sort_by_key(|t| t.order);
        tabs
    }

    /// The tab shown in the right panel; `None` when the panel is closed.
    pub fn tab(&self) -> Option<&'static str> {
        let ids: Vec<_> = self.tabs().iter().map(|t| t.id).collect();
        let remembered = self.settings().right_panel_tab.as_deref();
        layout::shown_tab(remembered, &ids).filter(|_| self.panel_shown(Side::Right))
    }

    /// Show this tab, opening the panel for it, or close the panel.
    pub fn show_tab(&mut self, tab: Option<&'static str>) {
        if let Some(tab) = tab {
            self.change_settings(move |s| s.right_panel_tab = Some(tab.to_owned()));
        }
        if self.panel_shown(Side::Right) != tab.is_some() {
            self.show_panel(Side::Right, tab.is_some());
        }
    }

    /// The scroll area `key` of a tab is `y` points down. A tab that was not on
    /// screen starts at the top, so bring it back to where it was.
    pub(crate) fn tab_scrolled(&mut self, tab: &'static str, key: &str, y: f32, tx: &mut Tx) {
        tx.live_only();
        if self.window.placed == Some(tab) {
            self.window.scrolled.insert(tab, y);
            return;
        }
        self.window.placed = Some(tab);
        if let Some(before) = self.window.scrolled.get(tab) {
            tx.scroll_to_instant(key, 0.0, *before);
        }
    }

    /// The key of a tab: it shows the tab, or hides the panel when the tab is
    /// already shown.
    pub(crate) fn toggle_tab(&mut self, tab: &'static str) {
        let shown = self.tab() == Some(tab);
        self.show_tab((!shown).then_some(tab));
    }

    /// The title of the window: the page and the vault.
    pub fn title(&self) -> String {
        let vault = self.vault().map(|v| v.name.as_str()).unwrap_or_default();
        let page = match self.target() {
            Target::Object { uuid, .. } => self.objects().label(uuid),
            Target::Trash => "Trash",
            Target::History => "History",
            _ => "",
        };
        match (page, vault) {
            ("", "") => "Cerbo".to_owned(),
            (one, "") | ("", one) => one.to_owned(),
            (page, vault) => format!("{page} — {vault}"),
        }
    }

    /// Tell the system what changed. True when there is something to draw.
    pub(crate) fn tick_window(&mut self, tx: &mut Tx) -> bool {
        let title = self.title();
        if self.window.title != title {
            tx.set_title(title.clone());
            self.window.title = title;
        }
        let theme = self.theme();
        if self.window.theme != theme {
            tx.set_color_scheme(theme.scheme());
            self.window.theme = theme;
        }
        if self.tab().is_none() {
            self.window.placed = None;
        }
        let width = self.width();
        let left_over = self.window.floating.is_some_and(|(_, w)| w != width);
        if left_over {
            self.window.floating = None;
        }
        // Its button may be somewhere else now.
        let resized = self.window.seen.get().size != self.window.menu_size;
        let old_menu = resized && self.window.menu.take().is_some();
        left_over || old_menu
    }

    /// Remember the size of the window for the next start.
    pub(crate) fn save_size(&mut self) -> Result<(), String> {
        let size = self.window.seen.get().restored;
        if !is_sane(size) || size == start_size(self.settings()) {
            return Ok(());
        }
        let bounds = WindowBounds {
            width: size.0.into(),
            height: size.1.into(),
        };
        self.store_settings(move |s| s.window_bounds = Some(bounds.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_size_is_not_used() {
        let stored = |width, height| UiSettings {
            window_bounds: Some(WindowBounds { width, height }),
            ..UiSettings::default()
        };
        assert_eq!(start_size(&stored(800.0, 600.0)), (800.0, 600.0));
        assert_eq!(start_size(&UiSettings::default()), SIZE);
        for (w, h) in [(137.0, 600.0), (800.0, 137.0), (f64::NAN, 600.0)] {
            assert_eq!(start_size(&stored(w, h)), SIZE);
        }
    }
}
