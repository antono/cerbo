//! The panes and what is in them: sidebar | content | right panel, as two
//! `AdwOverlaySplitView`s, one inside the other.

use crate::busy::Busy;
use crate::edge::with_edge;
use crate::empty::empty_view;
use crate::layout::{self, Pane};
use crate::peek::{self, Peek};
use crate::tabs::Tabs;
use crate::{Msg, Shell};
use adw::prelude::*;
use cerbo_ui::{AppMsg, AreaCx, HeaderItems, MainView, Mode, Panel, Part, Slot, WidthClass, actions, icons, widgets};
use gtk::glib;
use relm4::ComponentSender;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

pub struct Frame {
    root: gtk::Overlay,
    outer: adw::OverlaySplitView,
    inner: adw::OverlaySplitView,
    title: adw::WindowTitle,
    main: gtk::Stack,
    tabs: Tabs,
    right_title: adw::WindowTitle,
    busy: Busy,
    mode: adw::ToggleGroup,
    /// Back, Forward and the mode switch: in the header bar, or in the bar at
    /// the bottom when the window is too narrow for them.
    movable: [Movable; 2],
    bottom: gtk::ActionBar,
    page_menu: gtk::MenuButton,
    /// New, the primary menu and the page menu.
    menus: [gtk::MenuButton; 3],
    unsaved: gtk::Box,
    right_button: gtk::Button,
    tree_edge: gtk::Box,
    right_edge: gtk::Box,
    peek: Rc<Peek>,
    /// Header bar widgets that show with their part only.
    main_items: Vec<(MainView, HeaderItems)>,
    panel_items: Vec<(Panel, HeaderItems)>,
}

/// A widget with a place in the header bar and one in the bottom bar.
struct Movable {
    widget: gtk::Widget,
    header: adw::Bin,
    bottom: adw::Bin,
}

impl Movable {
    fn new(widget: &impl IsA<gtk::Widget>) -> Self {
        let header = adw::Bin::builder().child(widget).build();
        Self { widget: widget.clone().upcast(), header, bottom: adw::Bin::new() }
    }

    fn place(&self, at_bottom: bool) {
        let (from, to) = if at_bottom { (&self.header, &self.bottom) } else { (&self.bottom, &self.header) };
        if to.child().is_none() {
            from.set_child(gtk::Widget::NONE);
            to.set_child(Some(&self.widget));
        }
    }
}

/// The bar under the tabs of the right panel: its title, and the buttons of
/// the tab that is shown.
struct PanelBar {
    bar: gtk::CenterBox,
    start: gtk::Box,
    end: gtk::Box,
}

impl PanelBar {
    fn new(title: &adw::WindowTitle) -> Self {
        let side = || gtk::Box::builder().spacing(6).build();
        let (start, end) = (side(), side());
        // As high as with buttons: the title must not jump from tab to tab.
        let bar = gtk::CenterBox::builder().name("right-title-bar").css_classes(["toolbar"]).height_request(46).build();
        bar.set_start_widget(Some(&start));
        bar.set_center_widget(Some(title));
        bar.set_end_widget(Some(&end));
        Self { bar, start, end }
    }

    /// In the order of a header bar, whose last one at the end is the innermost.
    fn pack(&self, items: &HeaderItems) {
        items.start.iter().for_each(|w| self.start.append(w));
        items.end.iter().for_each(|w| self.end.prepend(w));
    }
}

fn pack(header: &adw::HeaderBar, items: &HeaderItems) {
    items.start.iter().for_each(|w| header.pack_start(w));
    items.end.iter().for_each(|w| header.pack_end(w));
}

fn show(items: &HeaderItems, on: bool) {
    items.start.iter().chain(&items.end).for_each(|w| w.set_visible(on));
}

impl Frame {
    pub fn new(cx: &AreaCx, parts: Vec<Part>, sender: &ComponentSender<Shell>) -> Self {
        // ── Left ───────────────────────────────────────────────────────────
        let left_header = adw::HeaderBar::builder().name("sidebar-header").build();
        let left = adw::ToolbarView::builder().name("sidebar").build();
        left.add_top_bar(&left_header);
        left_header.set_title_widget(Some(&adw::WindowTitle::new("Cerbo", "")));
        let new_menu = widgets::menu_button(cx, "new-menu", icons::ADD, "New", actions::NEW_MENU);
        left_header.pack_start(&new_menu);
        let primary = widgets::menu_button(cx, "primary-menu", icons::MENU, "Main Menu", actions::PRIMARY_MENU);
        primary.set_primary(true);
        left_header.pack_end(&primary);
        left_header.pack_end(&widgets::action_button(cx, "header-search", "search.pages"));

        // ── Middle ─────────────────────────────────────────────────────────
        let header = adw::HeaderBar::builder().name("content-header").build();
        let title = adw::WindowTitle::builder().name("window-title").title("Cerbo").build();
        header.set_title_widget(Some(&title));
        header.pack_start(&widgets::action_button(cx, "header-sidebar", "panel.left"));
        let steps = gtk::Box::builder().spacing(6).build();
        steps.append(&widgets::action_button(cx, "header-back", "nav.back"));
        steps.append(&widgets::action_button(cx, "header-forward", "nav.forward"));
        let steps = Movable::new(&steps);
        header.pack_start(&steps.header);
        let right_button = widgets::action_button(cx, "header-right-panel", "panel.right");
        header.pack_end(&right_button);
        let page_menu = widgets::menu_button(cx, "page-menu", icons::MORE, "Page Menu", actions::PAGE_MENU);
        header.pack_end(&page_menu);
        // Keeps its place while it is not shown: the title must not jump at
        // each autosave.
        let unsaved = gtk::Box::builder().name("header-unsaved").tooltip_text("Unsaved Changes").build();
        unsaved.set_accessible_role(gtk::AccessibleRole::Img);
        unsaved.update_property(&[gtk::accessible::Property::Label("Unsaved changes")]);
        unsaved.add_css_class("unsaved-dot");
        unsaved.set_visible(false);
        let place = gtk::CenterBox::builder().width_request(8).valign(gtk::Align::Center).build();
        place.set_center_widget(Some(&unsaved));
        header.pack_end(&place);
        let mode = adw::ToggleGroup::builder().name("mode-switch").build();
        for (name, icon, tooltip) in [("write", icons::EDIT, "Write"), ("preview", icons::READ, "Preview")] {
            mode.add(adw::Toggle::builder().name(name).icon_name(icon).tooltip(tooltip).build());
        }
        let c = cx.clone();
        mode.connect_active_name_notify(move |group| {
            let mode = if group.active_name().as_deref() == Some("write") { Mode::Write } else { Mode::Preview };
            if c.state.read().mode != mode {
                c.send(AppMsg::SetMode(mode));
            }
        });
        let movable = [steps, Movable::new(&mode)];
        header.pack_end(&movable[1].header);
        let main = gtk::Stack::builder().name("main").hexpand(true).vexpand(true).build();
        main.add_named(&empty_view(cx), Some(MainView::Empty.name()));
        let content = adw::ToolbarView::builder().name("content").build();
        content.add_top_bar(&header);
        let busy = Busy::new();
        let middle = gtk::Overlay::builder().child(&main).build();
        middle.add_overlay(busy.widget());
        content.set_content(Some(&middle));
        let bottom = gtk::ActionBar::builder().name("content-bottom").build();
        bottom.pack_start(&movable[0].bottom);
        bottom.pack_end(&movable[1].bottom);
        content.add_bottom_bar(&bottom);

        // ── Right ──────────────────────────────────────────────────────────
        let right_title = adw::WindowTitle::builder().name("right-title").build();
        let right_header = adw::HeaderBar::builder().name("right-header").build();
        let panels = adw::ViewStack::builder().name("right-panels").vexpand(true).build();
        let right = adw::ToolbarView::builder().name("right-panel").build();
        right.add_top_bar(&right_header);
        let panel_bar = PanelBar::new(&right_title);
        right.add_top_bar(&panel_bar.bar);
        right.set_content(Some(&panels));

        // The width is exactly what `set_widths` says.
        let root = gtk::Overlay::new();
        let drag = |pane: Pane| {
            let input = sender.input_sender().clone();
            move |x, end| input.emit(Msg::Dragged { pane, x, end })
        };
        let (right_edge, right_side) = with_edge("right-panel-edge", &right, &root, drag(Pane::Right));
        let inner = adw::OverlaySplitView::builder()
            .name("right-split")
            .content(&content)
            .sidebar(&right_side)
            .sidebar_position(gtk::PackType::End)
            .sidebar_width_fraction(1.0)
            .pin_sidebar(true)
            .show_sidebar(false)
            .build();
        let (tree_edge, middle) = with_edge("sidebar-edge", &inner, &root, drag(Pane::Tree));
        let outer = adw::OverlaySplitView::builder()
            .name("sidebar-split")
            .content(&middle)
            .sidebar(&left)
            .sidebar_width_fraction(1.0)
            .pin_sidebar(true)
            .build();
        root.set_child(Some(&outer));
        root.add_overlay(cx.notices.widget());
        keep_bars_free(cx.notices.widget(), &outer, &left, &content);
        // The buttons of the window are larger than the others when zoomed.
        let bars = gtk::SizeGroup::new(gtk::SizeGroupMode::Vertical);
        [&left_header, &header, &right_header].into_iter().for_each(|bar| bars.add_widget(bar));
        // GTK tells no widget its width but a drawing area.
        let ruler = gtk::DrawingArea::builder().valign(gtk::Align::Start).height_request(1).can_target(false).build();
        let input = sender.input_sender().clone();
        ruler.connect_resize(move |_, width, _| input.emit(Msg::Resized(width)));
        root.add_overlay(&ruler);
        let peek = Rc::new(Peek::default());
        let input = sender.input_sender().clone();
        peek::watch(&root, &peek, cx.dialogs.clone(), move || input.emit(Msg::Peek));

        // ── The areas' parts ───────────────────────────────────────────────
        let (mut main_items, mut panel_items, mut panel_parts) = (Vec::new(), Vec::new(), Vec::new());
        for part in parts {
            match part.slot {
                Slot::Sidebar => {
                    left.set_content(Some(&part.widget));
                    pack(&left_header, &part.header);
                }
                Slot::SidebarTitle => left_header.set_title_widget(Some(&part.widget)),
                Slot::SidebarFooter => left.add_bottom_bar(&part.widget),
                Slot::Main(view) => {
                    main.add_named(&part.widget, Some(view.name()));
                    pack(&header, &part.header);
                    main_items.push((view, part.header));
                }
                Slot::Panel(panel) => {
                    panel_bar.pack(&part.header);
                    panel_items.push((panel, part.header));
                    panel_parts.push((panel, part.widget));
                }
                Slot::Banner => content.add_top_bar(&part.widget),
                Slot::Cover => root.add_overlay(&part.widget),
                Slot::Window => debug_assert!(false, "only the shell fills the window"),
            }
        }
        // The switcher shows them in this order, whichever area came first.
        for panel in Panel::ALL {
            if let Some((_, widget)) = panel_parts.iter().find(|(p, _)| *p == panel) {
                panels.add_titled_with_icon(widget, Some(panel.id()), panel.label(), panel.icon());
            }
        }
        let tabs = Tabs::new(cx, panels, sender.input_sender());
        right_header.set_title_widget(Some(tabs.widget()));
        for split in [&outer, &inner] {
            let input = sender.input_sender().clone();
            split.connect_show_sidebar_notify(move |_| input.emit(Msg::PaneMoved));
        }
        add_breakpoints(cx, &outer, &inner, sender);

        Self {
            root,
            outer,
            inner,
            title,
            main,
            tabs,
            right_title,
            busy,
            mode,
            movable,
            bottom,
            menus: [new_menu, primary, page_menu.clone()],
            page_menu,
            unsaved,
            right_button,
            tree_edge,
            right_edge,
            peek,
            main_items,
            panel_items,
        }
    }

    pub fn root(&self) -> &gtk::Overlay {
        &self.root
    }

    pub fn shows(&self, pane: Pane) -> bool {
        match pane {
            Pane::Tree => self.outer.shows_sidebar(),
            Pane::Right => self.inner.shows_sidebar(),
        }
    }

    /// A menu would stay where its button was.
    pub fn close_menus(&self) {
        self.menus.iter().for_each(gtk::MenuButton::popdown);
    }

    pub fn busy(&self, what: Option<&str>) {
        self.busy.show(what);
    }

    pub fn place(&self, panes: &Placement) {
        let unit = Placement::unit();
        let window = f64::from(panes.window) / unit;
        let of = |pane| panes.shown(pane) && panes.panes.docks(pane);
        let (tree_docks, right_docks) = (of(Pane::Tree), of(Pane::Right));
        let (mut tree, mut right) = layout::docked_widths(
            window,
            if tree_docks { panes.tree } else { 0.0 },
            if right_docks { panes.right } else { 0.0 },
        );
        if !tree_docks {
            // Where it peeks it is as wide as it will be docked.
            let narrow = panes.panes.width == WidthClass::Narrow;
            let wanted = if narrow { panes.tree } else { layout::docked_widths(window, panes.tree, 0.0).0 };
            tree = layout::cover_width(window, wanted);
        }
        if !right_docks {
            right = layout::cover_width(window, panes.right);
        }
        for (split, width) in [(&self.outer, tree), (&self.inner, right)] {
            if split.max_sidebar_width() != width {
                split.set_min_sidebar_width(width);
                split.set_max_sidebar_width(width);
            }
        }
        let narrow = panes.panes.width == WidthClass::Narrow;
        self.peek.possible.set(!narrow && !tree_docks);
        self.peek.width.set(tree * unit);
        if tree_docks || narrow {
            self.peek.on.set(false);
        }
        let peeking = self.peek.on.get();
        if peeking {
            self.outer.add_css_class("peek");
        } else if tree_docks || narrow {
            self.outer.remove_css_class("peek");
        }
        // Not when it hides: the sidebar is still on its way out.
        if narrow || peeking {
            self.outer.set_collapsed(true);
        } else if tree_docks {
            self.outer.set_collapsed(false);
        }
        self.outer.set_show_sidebar(peeking || panes.shown(Pane::Tree));
        self.inner.set_show_sidebar(panes.shown(Pane::Right));
        self.tree_edge.set_visible(tree_docks);
        self.right_edge.set_visible(panes.panes.width != WidthClass::Narrow);
    }

    /// The person closed the peeking sidebar another way than with the pointer.
    pub fn end_peek(&self) -> bool {
        self.peek.on.replace(false)
    }

    pub fn is_peeking(&self) -> bool {
        self.peek.on.get()
    }

    /// Show what the state says.
    pub fn refresh(&self, cx: &AreaCx) {
        let s = cx.state.read();
        let view = s.main_view();
        let vault = s.vault().map(|v| v.name.clone());
        let object = s.open_uuid().and_then(|u| s.title(u)).map(str::to_owned);
        let (panel, has_modes, mode) = (s.panel(), s.has_modes(), s.mode);
        let (is_page, narrow, unsaved) = (s.page().is_some(), s.width == WidthClass::Narrow, s.unsaved);
        // What covers the open object has a title of its own.
        let cover = match view {
            MainView::Diff => s.diff.as_ref().map(|d| d.title.clone()),
            MainView::History => Some("Vault History".to_owned()),
            MainView::Trash => Some("Trash".to_owned()),
            _ => None,
        };
        // Setting a widget's property may run handlers that read the state.
        drop(s);

        // Without a vault its menu would be empty.
        self.menus[0].set_sensitive(vault.is_some());
        let name = if self.main.child_by_name(view.name()).is_some() { view } else { MainView::Empty };
        self.main.set_visible_child_name(name.name());
        self.main_items.iter().for_each(|(v, items)| show(items, *v == view));

        let shown = cover.as_ref().or(object.as_ref());
        self.title.set_title(shown.or(vault.as_ref()).map_or("Cerbo", String::as_str));
        self.title.set_subtitle(if shown.is_some() { vault.as_deref().unwrap_or("") } else { "" });
        cx.window.set_title(Some(&match (&object, &vault) {
            (Some(object), Some(vault)) => format!("{object} — {vault}"),
            (None, Some(vault)) => vault.clone(),
            _ => "Cerbo".into(),
        }));

        self.movable.iter().for_each(|m| m.place(narrow));
        let bottom = narrow && object.is_some();
        self.bottom.set_visible(bottom);
        if bottom {
            cx.window.add_css_class("has-bottom-bar");
        } else {
            cx.window.remove_css_class("has-bottom-bar");
        }
        self.page_menu.set_visible(is_page && matches!(view, MainView::Editor | MainView::Preview));
        self.unsaved.set_visible(unsaved);
        let menu = if unsaved { "Page Menu (unsaved changes)" } else { "Page Menu" };
        self.page_menu.update_property(&[gtk::accessible::Property::Label(menu)]);
        self.right_button.set_visible(panel.is_some());
        self.mode.set_visible(has_modes && matches!(view, MainView::Editor | MainView::Preview | MainView::Canvas));
        self.mode.set_active_name(Some(if mode == Mode::Write { "write" } else { "preview" }));

        self.tabs.refresh(cx);
        self.right_title.set_title(panel.map_or("", Panel::label));
        self.panel_items.iter().for_each(|(p, items)| show(items, Some(*p) == panel));
    }
}

/// Where the panes go. Widths are the wanted ones, in `sp`.
pub struct Placement {
    pub panes: layout::Panes,
    /// The window's width in pixels; 0 before it is known.
    pub window: i32,
    pub tree: f64,
    pub right: f64,
    /// Something is open that the right panel is about.
    pub has_right: bool,
}

impl Placement {
    pub fn shown(&self, pane: Pane) -> bool {
        self.panes.shown(pane) && (pane == Pane::Tree || self.has_right)
    }

    pub fn unit() -> f64 {
        adw::LengthUnit::Sp.to_px(1.0, gtk::Settings::default().as_ref())
    }
}

/// Keep the notices above the bars at the bottom: those of the content, and
/// those of the sidebar while it covers the content.
fn keep_bars_free(
    notices: &gtk::Widget,
    outer: &adw::OverlaySplitView,
    left: &adw::ToolbarView,
    content: &adw::ToolbarView,
) {
    let parts = (notices.downgrade(), outer.downgrade(), left.downgrade(), content.downgrade());
    let lift = move || {
        let parts = (parts.0.upgrade(), parts.1.upgrade(), parts.2.upgrade(), parts.3.upgrade());
        let (Some(notices), Some(outer), Some(left), Some(content)) = parts else { return };
        let covered = outer.is_collapsed() && outer.shows_sidebar();
        let bar = content.bottom_bar_height().max(if covered { left.bottom_bar_height() } else { 0 });
        if notices.margin_bottom() != bar + 12 {
            notices.set_margin_bottom(bar + 12);
        }
    };
    // Not in the middle of a layout, where the heights are told.
    let soon = Rc::new(move || {
        glib::idle_add_local_once(lift.clone());
    });
    for bars in [left, content] {
        let soon = Rc::clone(&soon);
        bars.connect_bottom_bar_height_notify(move |_| soon());
    }
    let s = Rc::clone(&soon);
    outer.connect_show_sidebar_notify(move |_| s());
    outer.connect_collapsed_notify(move |_| soon());
}

/// When a side pane folds away, GTK moves the focus to the header bar and the
/// next letters go nowhere. Give it back to the widget that had it.
fn keep_focus(cx: &AreaCx) {
    type Had = (glib::WeakRef<gtk::Widget>, Instant);
    let focus = |window: &adw::ApplicationWindow| gtk::prelude::GtkWindowExt::focus(window);
    let now: Rc<RefCell<glib::WeakRef<gtk::Widget>>> = Rc::default();
    let before: Rc<RefCell<Option<Had>>> = Rc::default();
    let (seen, had) = (now.clone(), before.clone());
    cx.window.connect_focus_widget_notify(move |window| {
        let left = seen.replace(focus(window).map(|w| w.downgrade()).unwrap_or_default());
        had.replace(Some((left, Instant::now())));
    });
    cx.window.connect_current_breakpoint_notify(move |_| {
        let (now, before) = (now.clone(), before.clone());
        let changed = Instant::now();
        glib::timeout_add_local_once(Duration::from_millis(50), move || {
            let Some((left, at)) = before.take() else { return };
            let moved_by_the_fold = at + Duration::from_millis(50) >= changed;
            let elsewhere = now.borrow().upgrade() != left.upgrade();
            if let Some(widget) = left.upgrade().filter(|w| moved_by_the_fold && elsewhere && w.is_mapped()) {
                widget.grab_focus();
            }
        });
    });
}

/// `sp` grows with the text size, so the zoom moves the limits as well.
fn add_breakpoints(
    cx: &AreaCx,
    outer: &adw::OverlaySplitView,
    inner: &adw::OverlaySplitView,
    sender: &ComponentSender<Shell>,
) {
    let limit = |px: f64| {
        adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            px,
            adw::LengthUnit::Sp,
        ))
    };
    let medium = limit(999.0);
    medium.add_setter(inner, "collapsed", Some(&true.to_value()));
    // Of two that match, the one added last counts.
    let narrow = limit(699.0);
    narrow.add_setter(inner, "collapsed", Some(&true.to_value()));
    narrow.add_setter(outer, "collapsed", Some(&true.to_value()));
    cx.window.add_breakpoint(medium.clone());
    cx.window.add_breakpoint(narrow.clone());
    keep_focus(cx);
    let input = sender.input_sender().clone();
    cx.window.connect_current_breakpoint_notify(move |window| {
        input.emit(Msg::Width(match window.current_breakpoint() {
            Some(b) if b == narrow => WidthClass::Narrow,
            Some(b) if b == medium => WidthClass::Medium,
            _ => WidthClass::Wide,
        }));
    });
}
