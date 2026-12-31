//! The window: header bars, panes, menus, toasts, theme, zoom, keys, and the
//! dialogs that belong to no other area (Preferences, shortcuts, About, quit).

mod about;
mod busy;
mod edge;
mod empty;
mod frame;
mod layout;
mod peek;
mod quit;
mod tabs;

use adw::prelude::*;
use cerbo_core::ui_settings::UiSettings;
use cerbo_services::local::GtkSettings;
use cerbo_ui::{
    AppMsg, Area, AreaCx, AreaId, Change, News, Panel, Part, PreferencesPage, Slot, Subscription, Theme, WidthClass,
    actions, icons, zoom_in, zoom_out,
};
use frame::{Frame, Placement};
use layout::{Pane, Panes};
use relm4::{Component, ComponentController, ComponentParts, ComponentSender};
use std::cell::Cell;
use std::rc::Rc;

/// Build the window's content around the parts of the other areas. Unlike the
/// other areas the shell takes these too, so the app launches it last.
pub fn launch(cx: AreaCx, parts: Vec<Part>) -> Area {
    let shell = Shell::builder().launch((cx, parts)).detach();
    let root = shell.widget().clone();
    let inbox = shell.sender().clone();
    Area::new(AreaId::Shell, move |msg| inbox.emit(Msg::App(msg))).part(Slot::Window, &root).keep(shell)
}

struct Shell {
    cx: AreaCx,
    frame: Frame,
    placement: Placement,
    /// The object in the main area, to notice when another one opens.
    open: Option<String>,
    /// A toast that stays is on screen, or was.
    staying: Rc<Cell<usize>>,
    /// The question before the end is being asked.
    asking: Rc<Cell<bool>>,
    _news: Subscription,
}

#[derive(Debug)]
enum Msg {
    App(AppMsg),
    /// The state changed.
    State(Change),
    /// The window became light or dark, also when the system did.
    Dark,
    /// A breakpoint set in or ended.
    Width(WidthClass),
    /// The window has this width in pixels now.
    Resized(i32),
    /// A pane was shown or hidden by a gesture or a press outside.
    PaneMoved,
    /// The edge of a pane is dragged to `x` in the window.
    Dragged {
        pane: Pane,
        x: f64,
        end: bool,
    },
    /// The pointer came to the window's edge, or left the sidebar.
    Peek,
    /// Another tab was chosen in the switcher.
    PanelChosen(Panel),
    /// `ui.toml` was read, and the right panel's width from `gtk.toml`.
    Settings(UiSettings, Option<u32>),
}

impl Component for Shell {
    type Init = (AreaCx, Vec<Part>);
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    type Root = adw::ToastOverlay;
    type Widgets = ();

    fn init_root() -> Self::Root {
        let root = adw::ToastOverlay::new(); // hig: the one overlay
        root.set_widget_name("area-shell-window");
        root
    }

    fn init((cx, parts): Self::Init, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let frame = Frame::new(&cx, parts, &sender);
        root.set_child(Some(frame.root()));
        actions::install_keys(&cx);
        cerbo_ui::style::add(include_str!("shell.css"));
        let c = cx.clone();
        cx.preferences.contribute(PreferencesPage::new("general", 0, move |_| general_page(&c)));

        let input = sender.input_sender().clone();
        let news = cx.events.subscribe(move |news| {
            if let News::State(change) = news {
                input.emit(Msg::State(*change));
            }
        });
        let input = sender.input_sender().clone();
        adw::StyleManager::default().connect_dark_notify(move |_| {
            // Fails only while the app is ending.
            let _ = input.send(Msg::Dark);
        });
        let c = cx.clone();
        cx.window.connect_close_request(move |_| {
            c.send(AppMsg::AskQuit);
            gtk::glib::Propagation::Stop
        });
        let input = sender.input_sender().clone();
        cx.ask_always(
            |s| {
                let width = s.gtk_settings().map(|g| g.right_panel_width).unwrap_or_else(|e| {
                    eprintln!("Error: could not read gtk.toml: {e}");
                    None
                });
                s.ui_settings().map(|ui| (ui, width))
            },
            move |r| match r {
                Ok((settings, width)) => input.emit(Msg::Settings(settings, width)),
                Err(e) => eprintln!("Error: could not read ui.toml: {e}"),
            },
        );

        let placement = Placement {
            panes: Panes::default(),
            window: 0,
            tree: layout::TREE.standard,
            right: layout::RIGHT.standard,
            has_right: false,
        };
        let mut model =
            Shell { cx, frame, placement, open: None, staying: Rc::default(), asking: Rc::default(), _news: news };
        model.follow();
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, _: ComponentSender<Self>, root: &Self::Root) {
        match msg {
            Msg::App(msg) => self.request(msg, root),
            Msg::State(Change::Main | Change::Mode | Change::Vault | Change::Vaults | Change::Lists) => self.follow(),
            Msg::State(Change::Attachments | Change::Agent | Change::Unsaved) => self.frame.refresh(&self.cx),
            // The limits are in the unit of the text.
            Msg::State(Change::Zoom) => self.place(),
            Msg::State(_) => {}
            // Labels name the style to switch to.
            Msg::Dark => self.cx.state.update(Change::Theme, |_| ()),
            Msg::Width(width) => {
                self.placement.panes.resize(width);
                self.cx.state.update(Change::Layout, |s| s.width = width);
                self.follow();
            }
            Msg::Resized(width) => {
                self.placement.window = width;
                self.frame.close_menus();
                self.place();
            }
            Msg::PaneMoved => self.note_gesture(),
            Msg::Dragged { pane, x, end } => self.drag(pane, x, end),
            Msg::Peek => self.place(),
            Msg::PanelChosen(panel) => {
                self.choose_panel(panel);
                self.frame.refresh(&self.cx);
            }
            Msg::Settings(settings, width) => self.restore(settings, width),
        }
    }
}

impl Shell {
    fn request(&mut self, msg: AppMsg, root: &adw::ToastOverlay) {
        match msg {
            AppMsg::Toast(toast) => self.toast(toast, root),
            AppMsg::Busy(what) => self.frame.busy(what.as_deref()),
            AppMsg::ShowPanel(panel) => self.show_panel(panel),
            AppMsg::TogglePanel(panel) => {
                let same = self.cx.state.read().panel() == Some(panel);
                if same && self.placement.shown(Pane::Right) {
                    self.set(Pane::Right, false);
                } else {
                    self.show_panel(panel);
                }
            }
            AppMsg::ToggleRightPanel => self.set(Pane::Right, !self.placement.shown(Pane::Right)),
            AppMsg::ShowTree => self.set(Pane::Tree, true),
            AppMsg::ToggleTree => self.set(Pane::Tree, !self.placement.shown(Pane::Tree)),
            AppMsg::CloseDrawers => self.close_cover(),
            AppMsg::ShowPreferences { page } => {
                const NAME: &str = "preferences-dialog";
                if !self.cx.dialogs.close(NAME) {
                    self.cx.dialogs.present(NAME, &self.cx.preferences.dialog(page.as_deref()));
                }
            }
            AppMsg::ShowHelp => {
                const NAME: &str = "shortcuts-dialog";
                if !self.cx.dialogs.close(NAME) {
                    self.cx.dialogs.present(NAME, &self.cx.actions.shortcuts_dialog());
                }
            }
            AppMsg::ShowAbout => about::show(&self.cx),
            AppMsg::SetTheme(theme) => self.set_theme(theme),
            AppMsg::ToggleTheme => {
                let dark = adw::StyleManager::default().is_dark();
                self.set_theme(if dark { Theme::Light } else { Theme::Dark });
            }
            AppMsg::SetZoom(zoom) => self.set_zoom(zoom),
            AppMsg::ZoomIn => self.set_zoom(zoom_in(self.cx.scale.zoom())),
            AppMsg::ZoomOut => self.set_zoom(zoom_out(self.cx.scale.zoom())),
            AppMsg::RaiseWindow => self.cx.window.present(),
            AppMsg::AskQuit => self.ask_quit(),
            other => debug_assert!(false, "not for the shell: {other:?}"),
        }
    }

    fn toast(&self, toast: cerbo_ui::Toast, root: &adw::ToastOverlay) {
        let stays = toast.stays;
        let shown = toast.into_widget(&self.cx);
        if stays {
            self.staying.set(self.staying.get() + 1);
            let staying = Rc::clone(&self.staying);
            shown.connect_dismissed(move |_| staying.set(staying.get() - 1));
        } else if self.staying.get() > 0 {
            // Else it would wait until the other one is closed.
            shown.set_priority(adw::ToastPriority::High);
        }
        root.add_toast(shown);
    }

    /// A second press on the close button does not ask again.
    fn ask_quit(&self) {
        if self.asking.replace(true) {
            return;
        }
        let (cx, asking) = (self.cx.clone(), Rc::clone(&self.asking));
        relm4::spawn_local(async move {
            if quit::confirm(&cx).await {
                cx.send(AppMsg::QuitNow);
            }
            asking.set(false);
        });
    }

    // ── Panes ──────────────────────────────────────────────────────────────

    fn show_panel(&mut self, panel: Panel) {
        self.choose_panel(panel);
        self.frame.refresh(&self.cx);
        self.set(Pane::Right, true);
    }

    fn choose_panel(&self, panel: Panel) {
        if self.cx.state.read().chosen_panel != panel {
            self.cx.state.update(Change::Layout, |s| s.chosen_panel = panel);
            self.save(UiSettings { right_panel_tab: Some(panel.id().into()), ..Default::default() });
        }
    }

    fn set(&mut self, pane: Pane, on: bool) {
        self.frame.end_peek();
        if pane == Pane::Right && !self.placement.has_right {
            return;
        }
        if self.placement.panes.set(pane, on) {
            self.save(match pane {
                Pane::Tree => UiSettings { left_sidebar_visible: Some(on), ..Default::default() },
                Pane::Right => UiSettings { right_sidebar_visible: Some(on), ..Default::default() },
            });
        }
        self.place();
    }

    fn close_cover(&mut self) {
        let was = self.placement.panes.over.take().is_some();
        if self.frame.end_peek() || was {
            self.place();
        }
    }

    /// Another object, view or vault may be open.
    fn follow(&mut self) {
        let state = self.cx.state.read();
        let (open, covered) = (state.open_uuid().map(str::to_owned), state.diff.is_some() || state.overlay.is_some());
        self.placement.has_right = state.panel().is_some();
        drop(state);
        let panes = &mut self.placement.panes;
        // Who picked something in the sidebar wants to see it; a link followed
        // in the right panel leaves that panel where it is.
        if covered || !self.placement.has_right || (open != self.open && panes.over == Some(Pane::Tree)) {
            panes.over = None;
        }
        self.open = open;
        self.place();
        self.frame.refresh(&self.cx);
    }

    fn place(&self) {
        self.frame.place(&self.placement);
        let shown = (self.placement.shown(Pane::Tree), self.placement.shown(Pane::Right));
        let state = self.cx.state.read();
        let same = (state.tree_shown, state.right_shown) == shown;
        drop(state);
        if !same {
            self.cx.state.update(Change::Layout, |s| (s.tree_shown, s.right_shown) = shown);
        }
    }

    /// Esc, a swipe or a press beside it moved a pane that covers the content.
    fn note_gesture(&mut self) {
        if self.frame.is_peeking() {
            if !self.frame.shows(Pane::Tree) {
                self.frame.end_peek();
                self.place();
            }
            return;
        }
        let mut moved = false;
        for pane in [Pane::Tree, Pane::Right] {
            let on = self.frame.shows(pane);
            if !self.placement.panes.docks(pane) && self.placement.shown(pane) != on {
                self.placement.panes.set(pane, on);
                moved = true;
            }
        }
        if moved {
            self.place();
        }
    }

    fn drag(&mut self, pane: Pane, x: f64, end: bool) {
        let p = &mut self.placement;
        let (window, x) = (f64::from(p.window) / Placement::unit(), x / Placement::unit());
        let docked = |p: &Placement, pane| p.shown(pane) && p.panes.docks(pane);
        // What the panes take now, which may be less than was wished for.
        let (tree, right) = layout::docked_widths(
            window,
            if docked(p, Pane::Tree) { p.tree } else { 0.0 },
            if docked(p, Pane::Right) { p.right } else { 0.0 },
        );
        match pane {
            Pane::Tree => p.tree = layout::dragged_width(window, right, layout::TREE, x).round(),
            Pane::Right => {
                p.right = layout::dragged_width(window, tree, layout::right_limits(window), window - x).round();
            }
        }
        let (tree, right) = (p.tree as u16, p.right as u32);
        self.place();
        match pane {
            _ if !end => {}
            Pane::Tree => self.save(UiSettings { sidebar_width: Some(tree), ..Default::default() }),
            Pane::Right => self.cx.write(
                move |s| {
                    let old = s.gtk_settings()?;
                    s.gtk_settings_save(&GtkSettings { right_panel_width: Some(right), ..old })
                },
                |r| {
                    if let Err(e) = r {
                        eprintln!("Error: could not save gtk.toml: {e}");
                    }
                },
            ),
        }
    }

    // ── Settings ───────────────────────────────────────────────────────────

    fn restore(&mut self, settings: UiSettings, right_width: Option<u32>) {
        let p = &mut self.placement;
        p.panes.tree = settings.left_sidebar_visible.unwrap_or(true);
        p.panes.right = settings.right_sidebar_visible.unwrap_or(false);
        p.tree = layout::stored_width(layout::TREE, settings.sidebar_width.map(f64::from));
        // How much a large window allows is seen when it is placed.
        let limits = layout::right_limits(f64::from(u16::MAX));
        p.right = layout::stored_width(limits, right_width.map(f64::from));
        if let Some(panel) = settings.right_panel_tab.as_deref().and_then(Panel::from_id) {
            self.cx.state.update(Change::Layout, |s| s.chosen_panel = panel);
        }
        self.apply_theme(settings.theme.as_deref().and_then(Theme::from_id).unwrap_or_default());
        self.apply_zoom(settings.zoom.unwrap_or(1.0));
        self.follow();
    }

    fn set_theme(&self, theme: Theme) {
        self.apply_theme(theme);
        self.save(UiSettings { theme: Some(theme.id().into()), ..Default::default() });
    }

    fn apply_theme(&self, theme: Theme) {
        adw::StyleManager::default().set_color_scheme(match theme {
            Theme::System => adw::ColorScheme::Default,
            Theme::Light => adw::ColorScheme::ForceLight,
            Theme::Dark => adw::ColorScheme::ForceDark,
        });
        self.cx.state.update(Change::Theme, |s| s.theme = theme);
    }

    fn set_zoom(&self, zoom: f64) {
        let zoom = self.apply_zoom(zoom);
        self.save(UiSettings { zoom: Some(zoom), ..Default::default() });
    }

    fn apply_zoom(&self, zoom: f64) -> f64 {
        let zoom = self.cx.scale.set_zoom(zoom);
        self.cx.state.update(Change::Zoom, |_| ());
        zoom
    }

    fn save(&self, change: UiSettings) {
        self.cx.write(
            move |s| s.ui_settings_save(&change),
            |r| {
                if let Err(e) = r {
                    eprintln!("Error: could not save ui.toml: {e}");
                }
            },
        );
    }
}

fn general_page(cx: &AreaCx) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder().title("General").icon_name(icons::PREFERENCES).build();
    page.set_widget_name("preferences-general");
    page.add(&cerbo_ui::widgets::appearance_group(cx));
    page
}
