//! What several areas need to know at the same time. Everything else stays in
//! the component that shows it.

use crate::area::{MainView, Panel};
use crate::bus::{EventBus, News};
use cerbo_core::git::FileVersions;
use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_core::rpc::{AgentInfo, AgentKind};
use cerbo_core::tree::TreeLayout;
use cerbo_core::vault::Vault;
use cerbo_core::view::ViewMeta;
use cerbo_services::daemon::{ConnectionStatus, GitStatus};
use std::cell::{Ref, RefCell};
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

/// Which part of [`AppState`] changed. The area in brackets is the only one
/// that changes it; the others send an [`crate::AppMsg`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Change {
    /// `vaults`, `missing_vaults` (app).
    Vaults,
    /// `vault`: another vault is open, everything about the old one is gone (app).
    Vault,
    /// `objects`, `temporary`, `views`, `layout`, `prefixes`, `lists_loaded` (app).
    Lists,
    /// `shown`, `diff`, `overlay`: what the main area shows (app).
    Main,
    /// `mode` (app).
    Mode,
    /// `steps`, `step` (app).
    History,
    /// `active_view` (tree).
    ActiveView,
    /// `text` of the open page (editor).
    Text,
    /// `unsaved` (editor, viewers).
    Unsaved,
    /// `heading`: where the reader is (editor in write mode, preview in preview
    /// mode).
    Heading,
    /// `attachment_count` (preview).
    Attachments,
    /// `tree_shown`, `right_shown`, `panel`, `width` (shell).
    Layout,
    /// `theme`, or the system switched between light and dark (shell).
    Theme,
    /// The interface zoom, in [`crate::Scale`] (shell).
    Zoom,
    /// `daemon`, `agents`, `chosen_agent`, `agent_badge` (agent).
    Agent,
    /// `git` (vaults).
    Git,
    /// A dialog opened or closed ([`crate::Dialogs`]).
    Dialogs,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    Write,
    #[default]
    Preview,
}

/// Covers the open object in the main area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    /// The vault's commits.
    History,
    Trash,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Theme {
    /// Follow the desktop's choice.
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    /// As `ui.toml` stores it.
    pub fn id(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        [Theme::System, Theme::Light, Theme::Dark].into_iter().find(|t| t.id() == id)
    }
}

/// The window's layout, set by its `AdwBreakpoint`s (in `sp`, so the interface
/// zoom counts).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WidthClass {
    /// From 1000: tree and right panel are beside the content.
    #[default]
    Wide,
    /// 700 to 999: the right panel covers the content.
    Medium,
    /// Below 700: both cover it.
    Narrow,
}

/// How an object that is not a page is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Viewer {
    Image,
    Pdf,
    Database,
    Canvas,
    Ontology,
}

impl Viewer {
    /// The viewer of an object; `None` for a page, and for a file the system
    /// opens.
    pub fn of(object: &ObjectEntry) -> Option<Self> {
        match object.object_type {
            ObjectType::Database => Some(Viewer::Database),
            ObjectType::Canvas => Some(Viewer::Canvas),
            ObjectType::Ontology => Some(Viewer::Ontology),
            ObjectType::Attachment => Self::of_file(object.file.as_deref().unwrap_or(&object.title)),
            _ => None,
        }
    }

    /// The viewer of an attachment, by its file name.
    pub fn of_file(name: &str) -> Option<Self> {
        match Path::new(name).extension()?.to_str()?.to_lowercase().as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "svg" | "bmp" | "ico" => Some(Viewer::Image),
            "pdf" => Some(Viewer::Pdf),
            _ => None,
        }
    }

    /// Whether write and preview mode differ.
    pub fn editable(self) -> bool {
        self == Viewer::Canvas
    }
}

/// The object open in the main area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub uuid: String,
    /// `None`: a page.
    pub viewer: Option<Viewer>,
    /// Only in the temporary store, not in the vault.
    pub temporary: bool,
    /// The request asked to edit the title (a new note).
    pub edit_title: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffView {
    pub uuid: String,
    pub title: String,
    pub files: Vec<FileVersions>,
    /// What the two sides are: "137abc", "Uncommitted changes".
    pub label: String,
}

/// The dot on the Agent tab.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AgentBadge {
    #[default]
    Disconnected,
    Connected,
    Working,
    WaitingForApproval,
}

/// The git status of the open vault.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum GitState {
    /// Not asked yet.
    #[default]
    Unknown,
    /// Not git-backed: no indicator.
    None,
    Known(GitStatus),
    Failed(String),
}

#[derive(Debug, Default)]
pub struct AppState {
    pub vaults: Vec<Vault>,
    /// Ids of the vaults whose folder is gone.
    pub missing_vaults: Vec<String>,
    /// The open vault's id.
    pub vault: Option<String>,

    /// Every object of the vault but the views, sorted by title.
    pub objects: Vec<ObjectEntry>,
    pub temporary: Vec<ObjectEntry>,
    pub views: Vec<ViewMeta>,
    pub layout: TreeLayout,
    pub prefixes: BTreeMap<String, String>,
    /// False until the vault's lists were read once.
    pub lists_loaded: bool,
    /// `None`: the default view.
    pub active_view: Option<String>,

    pub shown: Option<Shown>,
    pub diff: Option<DiffView>,
    pub overlay: Option<Overlay>,
    pub mode: Mode,
    /// Objects that were opened, across vaults.
    pub steps: Vec<Step>,
    /// The index in `steps` of the open one.
    pub step: usize,

    /// The open page's Markdown as it is in the editor now. The preview, the
    /// outline and the agent read it; empty for other objects.
    pub text: Rc<str>,
    pub unsaved: bool,
    /// The heading at the top of the open page, for the outline: an index in
    /// `cerbo_ui_markdown::outline(text)`. `None` above the first one. Set by the
    /// area that shows the page, at most every 120 ms.
    pub heading: Option<usize>,
    pub attachment_count: usize,

    pub tree_shown: bool,
    pub right_shown: bool,
    /// The tab the person chose. What is shown is [`Self::panel`].
    pub chosen_panel: Panel,
    pub width: WidthClass,
    pub theme: Theme,

    pub daemon: ConnectionStatus,
    pub agents: Vec<AgentInfo>,
    /// The agent chosen in the Agent tab; the Commit dialog drafts with it.
    pub chosen_agent: Option<AgentKind>,
    pub agent_badge: AgentBadge,
    pub git: GitState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub vault: String,
    pub uuid: String,
}

impl AppState {
    pub fn vault(&self) -> Option<&Vault> {
        let id = self.vault.as_ref()?;
        self.vaults.iter().find(|v| v.id == *id)
    }

    /// An object of the vault or of its temporary store.
    pub fn object(&self, uuid: &str) -> Option<&ObjectEntry> {
        self.objects.iter().chain(&self.temporary).find(|o| o.uuid == uuid)
    }

    pub fn title(&self, uuid: &str) -> Option<&str> {
        self.object(uuid).map(|o| o.title.as_str())
    }

    /// The open page's uuid; `None` while a viewer or nothing is open. A diff
    /// or an overlay over the page does not count.
    pub fn page(&self) -> Option<&str> {
        self.shown.as_ref().filter(|s| s.viewer.is_none()).map(|s| s.uuid.as_str())
    }

    /// The open object's uuid, page or not.
    pub fn open_uuid(&self) -> Option<&str> {
        self.shown.as_ref().map(|s| s.uuid.as_str())
    }

    pub fn main_view(&self) -> MainView {
        if self.diff.is_some() {
            return MainView::Diff;
        }
        match self.overlay {
            Some(Overlay::History) => return MainView::History,
            Some(Overlay::Trash) => return MainView::Trash,
            None => {}
        }
        let Some(shown) = &self.shown else { return MainView::Empty };
        match shown.viewer {
            Some(Viewer::Image) => MainView::Image,
            Some(Viewer::Pdf) => MainView::Pdf,
            Some(Viewer::Database) => MainView::Database,
            Some(Viewer::Canvas) => MainView::Canvas,
            Some(Viewer::Ontology) => MainView::Ontology,
            None if self.mode == Mode::Write => MainView::Editor,
            None => MainView::Preview,
        }
    }

    /// The right panel's tabs for the open object; empty without one.
    pub fn panels(&self) -> &'static [Panel] {
        match &self.shown {
            None => &[],
            Some(s) if s.viewer.is_none() => &Panel::ALL,
            Some(_) => &Panel::OF_OBJECTS,
        }
    }

    /// The tab that is shown when the right panel is: the chosen one, or Agent
    /// when the open object has no such tab.
    pub fn panel(&self) -> Option<Panel> {
        let panels = self.panels();
        if panels.contains(&self.chosen_panel) {
            return Some(self.chosen_panel);
        }
        panels.iter().find(|p| **p == Panel::Agent).or(panels.first()).copied()
    }

    /// Whether switching between write and preview means anything now.
    pub fn has_modes(&self) -> bool {
        self.shown.as_ref().is_some_and(|s| s.viewer.is_none_or(Viewer::editable))
    }

    /// Whether the active view is one the person made.
    pub fn has_own_view(&self) -> bool {
        self.active_view.as_ref().is_some_and(|id| self.views.iter().any(|v| v.uuid == *id && !v.default))
    }

    /// For the test driver's `state` probe: what a test may ask about.
    pub fn summary(&self) -> serde_json::Value {
        serde_json::json!({
            "vault": self.vault,
            "vaults": self.vaults.iter().map(|v| &v.id).collect::<Vec<_>>(),
            "objects": self.objects.len(),
            "temporary": self.temporary.len(),
            "listsLoaded": self.lists_loaded,
            "open": self.open_uuid(),
            "mainView": self.main_view().name(),
            "mode": format!("{:?}", self.mode),
            "activeView": self.active_view,
            "steps": self.steps.len(),
            "step": self.step,
            "text": &*self.text,
            "unsaved": self.unsaved,
            "heading": self.heading,
            "attachments": self.attachment_count,
            "treeShown": self.tree_shown,
            "rightShown": self.right_shown,
            "panel": self.panel().map(Panel::id),
            "width": format!("{:?}", self.width),
            "theme": self.theme.id(),
            "daemon": format!("{:?}", self.daemon.state),
            "agentBadge": format!("{:?}", self.agent_badge),
        })
    }

    pub fn is_git_backed(&self) -> bool {
        matches!(self.git, GitState::Known(_))
    }

    /// Add a history step: the steps ahead are dropped, the open one again
    /// adds nothing.
    pub fn push_step(&mut self, step: Step) {
        self.steps.truncate(self.step + 1);
        if self.steps.last() != Some(&step) {
            self.steps.push(step);
        }
        self.step = self.steps.len() - 1;
    }

    /// The nearest step before (`-1`) or after (`1`) the open one whose object
    /// is in the open vault.
    pub fn step_towards(&self, direction: isize) -> Option<usize> {
        let mut at = self.step;
        loop {
            at = at.checked_add_signed(direction)?;
            let step = self.steps.get(at)?;
            if Some(&step.vault) == self.vault.as_ref() && self.object(&step.uuid).is_some() {
                return Some(at);
            }
        }
    }
}

/// The one [`AppState`]. Read it anywhere; change only the parts your area
/// owns ([`Change`]).
#[derive(Clone)]
pub struct StateHandle {
    state: Rc<RefCell<AppState>>,
    events: EventBus,
}

impl StateHandle {
    pub fn new(events: EventBus) -> Self {
        let state = AppState { tree_shown: true, text: "".into(), ..Default::default() };
        Self { state: Rc::new(RefCell::new(state)), events }
    }

    /// Do not hold the answer while you send news or change the state.
    pub fn read(&self) -> Ref<'_, AppState> {
        self.state.borrow()
    }

    /// Change one part, then tell everyone. `f` must not touch the handle.
    pub fn update<T>(&self, change: Change, f: impl FnOnce(&mut AppState) -> T) -> T {
        let result = f(&mut self.state.borrow_mut());
        self.events.publish(News::State(change));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(uuid: &str, object_type: ObjectType, title: &str) -> ObjectEntry {
        ObjectEntry {
            uuid: uuid.into(),
            title: title.into(),
            object_type,
            virtual_path: None,
            has_page: object_type == ObjectType::Note,
            file: None,
        }
    }

    fn shown(uuid: &str, viewer: Option<Viewer>) -> Option<Shown> {
        Some(Shown { uuid: uuid.into(), viewer, temporary: false, edit_title: false })
    }

    fn step(vault: &str, uuid: &str) -> Step {
        Step { vault: vault.into(), uuid: uuid.into() }
    }

    #[test]
    fn a_diff_covers_an_overlay_and_both_cover_the_object() {
        let mut s = AppState { shown: shown("p", None), ..Default::default() };
        assert_eq!(s.main_view(), MainView::Preview);
        s.mode = Mode::Write;
        assert_eq!(s.main_view(), MainView::Editor);
        s.overlay = Some(Overlay::Trash);
        assert_eq!(s.main_view(), MainView::Trash);
        s.diff = Some(DiffView { uuid: "p".into(), title: "P".into(), files: vec![], label: "137abc".into() });
        assert_eq!(s.main_view(), MainView::Diff);
        assert_eq!(s.page(), Some("p"), "the page stays open below");
    }

    #[test]
    fn a_tab_the_object_lacks_falls_back_to_the_agent() {
        let mut s = AppState { chosen_panel: Panel::Outline, ..Default::default() };
        assert_eq!(s.panel(), None);
        s.shown = shown("p", None);
        assert_eq!(s.panel(), Some(Panel::Outline));
        s.shown = shown("d", Some(Viewer::Database));
        assert_eq!(s.panel(), Some(Panel::Agent));
        assert_eq!(s.chosen_panel, Panel::Outline, "the choice is kept");
    }

    #[test]
    fn files_get_a_viewer_by_their_extension() {
        let of = |t, title| Viewer::of(&entry("x", t, title));
        assert_eq!(of(ObjectType::Attachment, "Scan.Final.PDF"), Some(Viewer::Pdf));
        assert_eq!(of(ObjectType::Attachment, "photo.JPG"), Some(Viewer::Image));
        assert_eq!(of(ObjectType::Attachment, "notes.docx"), None);
        assert_eq!(of(ObjectType::Attachment, ".hidden"), None);
        assert_eq!(of(ObjectType::Note, "paper.pdf"), None);
    }

    #[test]
    fn steps_skip_objects_that_are_gone_or_elsewhere() {
        let mut s = AppState { vault: Some("v".into()), ..Default::default() };
        s.objects = vec![entry("a", ObjectType::Note, "A"), entry("c", ObjectType::Note, "C")];
        for (v, u) in [("v", "a"), ("v", "gone"), ("w", "a"), ("v", "c"), ("v", "c")] {
            s.push_step(step(v, u));
        }
        assert_eq!((s.steps.len(), s.step), (4, 3));
        assert_eq!(s.step_towards(-1), Some(0));
        assert_eq!(s.step_towards(1), None);
        s.step = 0;
        assert_eq!(s.step_towards(1), Some(3));
        s.push_step(step("v", "c"));
        assert_eq!(s.steps, [step("v", "a"), step("v", "c")]);
    }
}
