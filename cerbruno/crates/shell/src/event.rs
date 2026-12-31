//! How features meet: what happened, what somebody asks for, and what each
//! feature lets the others know.

use std::path::PathBuf;

use cerbo_core::object::ObjectType;
use cerbo_core::rpc;
use cerbruno_backend::LinkStatus;

use crate::{Mode, Target};

#[derive(Debug, Clone)]
pub enum Event {
    // What happened.
    VaultOpened,
    VaultClosing,
    /// [`crate::Shell::objects`] was read again.
    ObjectsChanged,
    /// The texts of these pages changed on disk.
    FilesChanged(Vec<String>),
    /// A feature wrote files of the open vault itself: see
    /// [`crate::Shell::written`].
    VaultWritten,
    PrefixesChanged,
    Opened(Target),
    DocChanged,
    DocSaved(String),
    ModeChanged(Mode),
    Focused(bool),
    Link(LinkStatus),
    Daemon(rpc::Event),

    // What somebody asks for; the crate named answers.
    /// Everybody: close your dialogs, another one opens.
    CloseDialogs,
    /// `read`; `from` is the object the link is in.
    OpenLink {
        href: String,
        from: Option<String>,
    },
    /// `read`; the position in [`Facts::outline`].
    ScrollToHeading(usize),
    /// `read`
    ZoomPicture(Picture),
    /// `write` for a page, [`crate::object_header`] for other objects.
    EditTitle,
    /// `tree`: a view opens in the sidebar.
    ShowView(String),
    /// `write`
    InsertAtCaret(String),
    /// `tree`
    NewObject {
        kind: ObjectType,
        folder: Option<String>,
    },
    /// `tree`
    RenameObject(String),
    /// `tree`
    DeleteObject(String),
    /// `find`
    ShowSearch {
        commands: bool,
    },
    /// `vaults`
    ShowVaults,
    /// `vaults`; the id of the vault.
    ShowVaultInfo(String),
    /// `vaults`
    ShowAgentSettings,
    /// `agent`
    AddToChat(ChatItem),
    /// `agent`
    CommentOn(ChatItem),
    /// `agent`; the answer is [`Facts::commit_draft`].
    DraftCommit,
    /// `git`; `exit` quits after the commit.
    ShowCommit {
        exit: bool,
    },
    /// `git`
    SyncNow,
}

/// An object, or a passage quoted from it, for a message to the agent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChatItem {
    /// `None` for a passage of the agent chat itself.
    pub uuid: Option<String>,
    pub title: String,
    pub quote: Option<String>,
    /// What the person says about the quote.
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    File {
        path: PathBuf,
        title: String,
    },
    /// The source of a Mermaid diagram.
    Diagram(String),
}

/// Written by the feature that owns each field, read by anybody.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// `agent`
    pub agent: AgentFacts,
    /// `git`; `None` when the vault is not in git.
    pub git: Option<GitFacts>,
    /// `read`: the headings of the open page.
    pub outline: Vec<Heading>,
    /// `read`: the heading at the top of the view, by its position in `outline`.
    pub heading: Option<usize>,
    /// `tree`: the objects in the order the sidebar shows them.
    pub tree_order: Vec<String>,
    /// `read`: attachments of the open page.
    pub attachments: usize,
    /// `tree`: objects in the trash.
    pub trash: usize,
    /// `tree`
    pub temporary: Vec<Temporary>,
    /// `write` and `read`: the selected passage.
    pub selection: Option<ChatItem>,
    /// `agent`: the answer to [`Event::DraftCommit`]; `None` while it is written.
    pub commit_draft: Option<Result<String, String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentFacts {
    /// Sessions of this vault with a turn running.
    pub working: usize,
    /// Tool calls that wait for the person's approval.
    pub approvals: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitFacts {
    pub branch: Option<String>,
    /// Objects and vault files that are not committed.
    pub changes: usize,
    pub has_remote: bool,
    /// `None` when there is nothing to compare with yet.
    pub ahead: Option<usize>,
    pub behind: Option<usize>,
    pub syncing: bool,
    pub conflict: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    /// Where its line starts in the text of the page.
    pub offset: usize,
}

/// An object that is kept only until the person saves it into the vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Temporary {
    pub uuid: String,
    pub title: String,
    pub kind: ObjectType,
}
