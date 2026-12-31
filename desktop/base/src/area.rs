use crate::msg::AppMsg;
use gtk::prelude::*;
use std::any::Any;

/// The crates that draw a part of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AreaId {
    Shell,
    Tree,
    Editor,
    Preview,
    Viewers,
    Knowledge,
    Vaults,
    Agent,
}

impl AreaId {
    pub const ALL: [AreaId; 8] = [
        AreaId::Shell,
        AreaId::Tree,
        AreaId::Editor,
        AreaId::Preview,
        AreaId::Viewers,
        AreaId::Knowledge,
        AreaId::Vaults,
        AreaId::Agent,
    ];

    pub fn name(self) -> &'static str {
        match self {
            AreaId::Shell => "shell",
            AreaId::Tree => "tree",
            AreaId::Editor => "editor",
            AreaId::Preview => "preview",
            AreaId::Viewers => "viewers",
            AreaId::Knowledge => "knowledge",
            AreaId::Vaults => "vaults",
            AreaId::Agent => "agent",
        }
    }
}

/// What the middle of the window shows; exactly one at a time
/// ([`crate::AppState::main_view`]). The area in brackets draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MainView {
    /// No vault, or a vault with nothing open (shell).
    Empty,
    /// A page in write mode (editor).
    Editor,
    /// A page in preview mode (preview).
    Preview,
    /// A picture attachment (preview).
    Image,
    /// A PDF attachment (preview).
    Pdf,
    /// (viewers)
    Database,
    /// (viewers)
    Canvas,
    /// (viewers)
    Ontology,
    /// An object before and after a change (vaults).
    Diff,
    /// The vault's commits (vaults).
    History,
    /// The vault's trash (tree).
    Trash,
}

impl MainView {
    pub const ALL: [MainView; 11] = [
        MainView::Empty,
        MainView::Editor,
        MainView::Preview,
        MainView::Image,
        MainView::Pdf,
        MainView::Database,
        MainView::Canvas,
        MainView::Ontology,
        MainView::Diff,
        MainView::History,
        MainView::Trash,
    ];

    pub fn name(self) -> &'static str {
        match self {
            MainView::Empty => "empty",
            MainView::Editor => "editor",
            MainView::Preview => "preview",
            MainView::Image => "image",
            MainView::Pdf => "pdf",
            MainView::Database => "database",
            MainView::Canvas => "canvas",
            MainView::Ontology => "ontology",
            MainView::Diff => "diff",
            MainView::History => "vault-history",
            MainView::Trash => "trash",
        }
    }
}

/// The tabs of the right panel, in the order of the strip. The area in
/// brackets draws it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Panel {
    /// (preview)
    Attachments,
    /// Links and similar notes (knowledge).
    #[default]
    Links,
    /// (preview)
    Outline,
    /// (agent)
    Agent,
    /// The open object's commits (vaults).
    History,
}

impl Panel {
    pub const ALL: [Panel; 5] = [Panel::Attachments, Panel::Links, Panel::Outline, Panel::Agent, Panel::History];
    /// The tabs of an object that is not a page.
    pub const OF_OBJECTS: [Panel; 3] = [Panel::Links, Panel::Agent, Panel::History];

    /// The id kept in `ui.toml` (`rightPanelTab`), also the page's name in the
    /// `AdwViewStack`.
    pub fn id(self) -> &'static str {
        match self {
            Panel::Attachments => "attachments",
            Panel::Links => "links",
            Panel::Outline => "outline",
            Panel::Agent => "agent",
            Panel::History => "history",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Panel::Attachments => "Attachments",
            Panel::Links => "Links",
            Panel::Outline => "Outline",
            Panel::Agent => "Agent",
            Panel::History => "History",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Panel::Attachments => crate::icons::PANEL_ATTACHMENTS,
            Panel::Links => crate::icons::PANEL_LINKS,
            Panel::Outline => crate::icons::PANEL_OUTLINE,
            Panel::Agent => crate::icons::PANEL_AGENT,
            Panel::History => crate::icons::PANEL_HISTORY,
        }
    }
}

/// Where the shell puts a widget of an area. The shell brings the frame
/// (`AdwToolbarView`, `AdwHeaderBar`, `AdwOverlaySplitView`); a part is only
/// the content, with what it adds to the header bar in [`HeaderItems`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    /// Left pane: the page tree (tree).
    Sidebar,
    /// The title of the left header bar: the vault button (vaults).
    SidebarTitle,
    /// Bottom of the left pane, under the tree: the git indicator (vaults).
    SidebarFooter,
    /// Middle pane.
    Main(MainView),
    /// Right pane: a page of its `AdwViewStack`.
    Panel(Panel),
    /// An `AdwBanner` under the middle header bar, about a state that lasts.
    /// Its area reveals it (`set_revealed`): an unfinished move (vaults), a
    /// temporary object or an outside change (tree, editor), no daemon (agent).
    Banner,
    /// Over the whole window: the zoom viewer (preview).
    Cover,
    /// The window's whole content (shell).
    Window,
}

/// What a part adds to its pane's header bar. The shell shows it only while
/// the part is shown. Works for [`Slot::Sidebar`], [`Slot::Main`] and
/// [`Slot::Panel`]. Keep it to two or three: a narrow window has 360 px. The
/// rest goes into a menu.
#[derive(Default)]
pub struct HeaderItems {
    pub start: Vec<gtk::Widget>,
    pub end: Vec<gtk::Widget>,
}

impl HeaderItems {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add at the left, after the shell's own buttons.
    pub fn start(mut self, widget: &impl IsA<gtk::Widget>) -> Self {
        self.start.push(widget.clone().upcast());
        self
    }

    /// Add at the right, before the shell's own buttons.
    pub fn end(mut self, widget: &impl IsA<gtk::Widget>) -> Self {
        self.end.push(widget.clone().upcast());
        self
    }
}

pub struct Part {
    pub slot: Slot,
    pub widget: gtk::Widget,
    pub header: HeaderItems,
}

/// What an area's `launch` returns.
///
/// The area itself shows and hides its [`Slot::Banner`] and
/// [`Slot::Cover`]; the shell does it for the others.
/// A hidden part loads nothing: look at [`crate::AppState::main_view`] and
/// [`crate::AppState::panel`] before asking the backend.
pub struct Area {
    pub id: AreaId,
    pub parts: Vec<Part>,
    /// Takes the requests this area owns ([`AppMsg::owner`]).
    pub inbox: Box<dyn Fn(AppMsg)>,
    /// The components, kept alive as long as the window.
    _keep: Vec<Box<dyn Any>>,
}

impl Area {
    pub fn new(id: AreaId, inbox: impl Fn(AppMsg) + 'static) -> Self {
        Self { id, parts: Vec::new(), inbox: Box::new(inbox), _keep: Vec::new() }
    }

    pub fn part(self, slot: Slot, widget: &impl IsA<gtk::Widget>) -> Self {
        self.part_with(slot, widget, HeaderItems::new())
    }

    /// [`Self::part`] with buttons in the pane's header bar.
    pub fn part_with(mut self, slot: Slot, widget: &impl IsA<gtk::Widget>, header: HeaderItems) -> Self {
        self.parts.push(Part { slot, widget: widget.clone().upcast(), header });
        self
    }

    /// Keep a component's `Controller` (dropping it ends the component), a
    /// subscription or a selection source.
    pub fn keep(mut self, thing: impl Any) -> Self {
        self._keep.push(Box::new(thing));
        self
    }
}

/// The root of a part nobody has built yet: a status page. The widget
/// name is `area-<area>-<what>`.
pub fn empty_part(area: AreaId, what: &str, label: &str) -> gtk::Widget {
    adw::StatusPage::builder()
        .name(format!("area-{}-{what}", area.name()))
        .title(label)
        .description("Not built yet")
        .css_classes(["compact"])
        .hexpand(true)
        .vexpand(true)
        .build()
        .upcast()
}
