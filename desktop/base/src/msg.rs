use crate::area::{AreaId, Panel};
use crate::state::{DiffView, Mode, Overlay, Theme};
use crate::toast::{Notification, Toast};
use cerbo_core::object::ObjectType;
use cerbo_core::rpc::PageRef;
use std::path::PathBuf;

/// Which object to open, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenRequest {
    /// `None`: the open vault. Another registered vault is opened first.
    pub vault: Option<String>,
    pub uuid: String,
    pub how: OpenHow,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenHow {
    /// Do not add a step to the history (going back does this).
    pub keep_history: bool,
    /// Switch to this mode; `None` keeps the current one.
    pub mode: Option<Mode>,
    /// A note just made: edit its title, all of it selected.
    pub edit_title: bool,
}

/// A request to another area. Plain data: a component handles it as if the
/// person had done it there. Send it with [`crate::AreaCx::send`]; the app
/// hands it to its [`Owner`].
///
/// To add one: a variant here, a line in [`AppMsg::owner`], and the handling
/// in the owner's inbox.
#[derive(Debug, Clone, PartialEq)]
pub enum AppMsg {
    // ── The app itself (desktop/app) ───────────────────────────────────────
    /// Open an object: leave hooks, history, state, lists.
    Open(OpenRequest),
    /// Follow a link as written in a page: `cerbo:///<uuid>`, or an address for
    /// the system's program. `#heading` is for the view that shows the page: it
    /// knows the headings.
    OpenHref(String),
    /// Close what is open; the main area is empty then.
    CloseObject,
    Back,
    Forward,
    ShowDiff(DiffView),
    CloseDiff,
    /// Show the vault's history or trash instead of the object, or go back
    /// to the object when it is shown already.
    ToggleOverlay(Overlay),
    CloseOverlay,
    SetMode(Mode),
    ToggleMode,
    /// Scroll to a heading of the open page, in the mode shown. `index` counts
    /// in `cerbo_ui_markdown::outline(text)`, as `AppState::heading` does.
    JumpToHeading {
        index: usize,
    },
    /// The vaults area, once nothing stands in the way of opening the vault:
    /// leave the old one and load this one.
    EnterVault {
        vault: String,
    },
    /// Have no vault open: the one that was open is not in the list any more. The
    /// sender has run the leave hooks.
    LeaveVault,
    /// Read the vault list again.
    ReloadVaults,
    /// Read the open vault's lists again. The file watcher asks for this too,
    /// so call it only for changes it cannot see.
    ReloadLists,
    /// Copy a link to the open object, as Markdown.
    CopyLink,
    /// Tell someone who is not looking at the window.
    Notify(Notification),
    /// Take a notification away.
    WithdrawNotification {
        id: String,
    },
    /// Quit was confirmed and everything is saved: end the process.
    QuitNow,

    // ── Shell ──────────────────────────────────────────────────────────────
    /// A short message for the person; [`crate::AreaCx::toast`] is shorter.
    Toast(Toast),
    /// Say over the main area what takes its time ("Opening Vault…"); `None`
    /// when it is done. Shown only when it takes longer than a moment.
    Busy(Option<String>),
    /// Show the right panel on this tab.
    ShowPanel(Panel),
    /// The tab's hotkey: show it, or hide the panel when it is shown already.
    TogglePanel(Panel),
    ToggleRightPanel,
    ShowTree,
    ToggleTree,
    /// Close a panel that covers the content (narrow windows), after
    /// something was chosen in it.
    CloseDrawers,
    /// The Preferences dialog, on the page of this id
    /// ([`crate::Preferences::contribute`]).
    ShowPreferences {
        page: Option<String>,
    },
    /// The keyboard shortcuts.
    ShowHelp,
    ShowAbout,
    SetTheme(Theme),
    ToggleTheme,
    /// 1.0 is 100%.
    SetZoom(f64),
    ZoomIn,
    ZoomOut,
    /// Bring the window to the front.
    RaiseWindow,
    /// Ask before quitting; then the leave hooks and the commit at exit.
    AskQuit,

    // ── Tree ───────────────────────────────────────────────────────────────
    /// Expand to the object's row and select it. Shows the tree when hidden.
    Reveal {
        uuid: String,
    },
    RevealFolder {
        path: String,
    },
    /// Open the next (`1`) or previous (`-1`) row of the tree.
    Step(i32),
    /// Make a note at once, titled "Untitled note"; `None` is the folder of
    /// the open object.
    NewNote {
        folder: Option<String>,
    },
    /// Make a database, canvas or view at once.
    NewObject {
        object_type: ObjectType,
        folder: Option<String>,
    },
    AskNewFolder {
        parent: String,
    },
    /// `None`: the open object.
    AskRename {
        uuid: Option<String>,
    },
    AskMove {
        uuid: Option<String>,
    },
    /// Move to the trash and offer Undo.
    Delete {
        uuid: Option<String>,
    },
    /// Bring an object back from the trash: the Undo of a deletion.
    RestoreObject {
        uuid: String,
    },
    AskRenameFolder {
        path: String,
    },
    /// `None`: the default view.
    SetActiveView {
        view: Option<String>,
    },
    /// `None`: the active view.
    AskRenameView {
        view: Option<String>,
    },
    /// Move the view to the trash and offer Undo.
    DeleteView {
        view: Option<String>,
    },
    AddToView {
        view: String,
        uuid: String,
    },
    SaveTemporary {
        uuid: String,
    },
    AskDiscardTemporary {
        uuid: String,
    },

    // ── Editor ─────────────────────────────────────────────────────────────
    /// Put the caret into the open page.
    FocusEditor,
    /// [`AppMsg::JumpToHeading`] in write mode.
    EditorHeading {
        index: usize,
    },
    /// Read the open page again from disk (after a restore or a discard).
    ReloadPage {
        uuid: String,
    },
    /// Replace bytes `start..end` of the open page's Markdown, which must read
    /// `expected` (a task ticked in the preview). Undoable.
    ReplaceText {
        uuid: String,
        start: usize,
        end: usize,
        expected: String,
        text: String,
    },
    /// Store files and write links to them at the caret.
    AttachFiles {
        files: Vec<PathBuf>,
    },
    /// Write a link to an attachment at the caret.
    InsertAttachment {
        uuid: String,
        title: String,
    },

    // ── Preview ────────────────────────────────────────────────────────────
    /// [`AppMsg::JumpToHeading`] in preview mode.
    PreviewHeading {
        index: usize,
    },
    /// Show a picture over the whole window.
    ZoomPicture {
        file: PathBuf,
        title: String,
    },
    /// Show an SVG (a diagram) over the whole window.
    ZoomSvg {
        svg: String,
        title: String,
    },
    /// Read the attachment list of the open page again.
    RefreshAttachments,

    // ── Knowledge ──────────────────────────────────────────────────────────
    /// Open search with this text typed (`>` commands, `?` text of pages).
    OpenSearch {
        prefill: String,
    },
    /// The search hotkeys: open, or close when open in the same mode.
    ToggleSearch {
        prefill: String,
    },
    ClearSearchHistory,
    ToggleSparql,

    // ── Vaults ─────────────────────────────────────────────────────────────
    /// Open a vault: offer to fetch, migrate or rename it first, then
    /// [`AppMsg::EnterVault`].
    OpenVault {
        vault: String,
    },
    ToggleVaultSelector,
    /// Pick a folder and add it.
    AddVault,
    NewVault,
    CloneVault,
    ImportVault,
    /// `None`: the open vault.
    VaultInfo {
        vault: Option<String>,
    },
    ShowVaultFolder {
        vault: Option<String>,
    },
    AskRemoveVaults {
        vaults: Vec<String>,
    },
    /// Finish a move that was interrupted.
    FinishMove,
    /// The Commit and sync dialog.
    ToggleCommit,
    SyncVault,
    /// What a notification about commits on the remote leads to.
    ShowRemoteChanges {
        vault: String,
    },
    ShowConflicts,
    /// The stored tokens of git hosts.
    ToggleGitCredentials,
    /// The name and email of commits.
    ToggleGitIdentity,
    /// Ask for the git status again, soon (calls are gathered).
    RefreshGitStatus,

    // ── Agent ──────────────────────────────────────────────────────────────
    /// Add an object, or a quote with `quote` set, to the message being written.
    AddToChat(PageRef),
    /// Add the selected text ([`crate::SelectionHub::current`]).
    QuoteSelection,
    /// Ask for a comment on the selected text, then add both.
    CommentSelection,
    /// Start or continue a chat with this message ("Merge with agent").
    SendToAgent {
        text: String,
        context: Vec<PageRef>,
    },
    FocusChat,
    /// Try the daemon again now.
    RetryDaemon,
    /// Read the agent programs again.
    ReloadAgents,
}

/// Who handles a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    App,
    Area(AreaId),
}

impl AppMsg {
    /// Open an object of the open vault.
    pub fn open(uuid: impl Into<String>) -> Self {
        AppMsg::Open(OpenRequest { vault: None, uuid: uuid.into(), how: OpenHow::default() })
    }

    pub fn owner(&self) -> Owner {
        use AppMsg::*;
        match self {
            Open(_)
            | OpenHref(_)
            | CloseObject
            | Back
            | Forward
            | ShowDiff(_)
            | CloseDiff
            | ToggleOverlay(_)
            | CloseOverlay
            | SetMode(_)
            | ToggleMode
            | JumpToHeading { .. }
            | EnterVault { .. }
            | LeaveVault
            | ReloadVaults
            | ReloadLists
            | CopyLink
            | Notify(_)
            | WithdrawNotification { .. }
            | QuitNow => Owner::App,

            Toast(_)
            | Busy(_)
            | ShowPanel(_)
            | TogglePanel(_)
            | ToggleRightPanel
            | ShowTree
            | ToggleTree
            | CloseDrawers
            | ShowPreferences { .. }
            | ShowHelp
            | ShowAbout
            | SetTheme(_)
            | ToggleTheme
            | SetZoom(_)
            | ZoomIn
            | ZoomOut
            | RaiseWindow
            | AskQuit => Owner::Area(AreaId::Shell),

            Reveal { .. }
            | RevealFolder { .. }
            | Step(_)
            | NewNote { .. }
            | NewObject { .. }
            | AskNewFolder { .. }
            | AskRename { .. }
            | AskMove { .. }
            | Delete { .. }
            | RestoreObject { .. }
            | AskRenameFolder { .. }
            | SetActiveView { .. }
            | AskRenameView { .. }
            | DeleteView { .. }
            | AddToView { .. }
            | SaveTemporary { .. }
            | AskDiscardTemporary { .. } => Owner::Area(AreaId::Tree),

            FocusEditor
            | EditorHeading { .. }
            | ReloadPage { .. }
            | ReplaceText { .. }
            | AttachFiles { .. }
            | InsertAttachment { .. } => Owner::Area(AreaId::Editor),

            PreviewHeading { .. } | ZoomPicture { .. } | ZoomSvg { .. } | RefreshAttachments => {
                Owner::Area(AreaId::Preview)
            }

            OpenSearch { .. } | ToggleSearch { .. } | ClearSearchHistory | ToggleSparql => {
                Owner::Area(AreaId::Knowledge)
            }

            OpenVault { .. }
            | ToggleVaultSelector
            | AddVault
            | NewVault
            | CloneVault
            | ImportVault
            | VaultInfo { .. }
            | ShowVaultFolder { .. }
            | AskRemoveVaults { .. }
            | FinishMove
            | ToggleCommit
            | SyncVault
            | ShowRemoteChanges { .. }
            | ShowConflicts
            | ToggleGitCredentials
            | ToggleGitIdentity
            | RefreshGitStatus => Owner::Area(AreaId::Vaults),

            AddToChat(_)
            | QuoteSelection
            | CommentSelection
            | SendToAgent { .. }
            | FocusChat
            | RetryDaemon
            | ReloadAgents => Owner::Area(AreaId::Agent),
        }
    }
}
