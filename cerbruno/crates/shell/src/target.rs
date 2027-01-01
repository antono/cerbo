//! What the main area shows.

use cerbo_core::rpc::FileTexts;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    Nothing,
    Object {
        uuid: String,
        /// The part after `#` in a link: a heading, a row, a card.
        at: Option<String>,
    },
    Trash,
    History,
    Diff(DiffSource),
    /// Why nothing can be shown.
    Failed(String),
}

impl Target {
    pub fn object(uuid: impl Into<String>) -> Target {
        Target::Object {
            uuid: uuid.into(),
            at: None,
        }
    }

    pub fn uuid(&self) -> Option<&str> {
        match self {
            Target::Object { uuid, .. } => Some(uuid),
            _ => None,
        }
    }

    /// The object this is about: the one shown, or the one a change was made
    /// in. The right panel and the sidebar stay with it.
    pub fn about(&self) -> Option<&str> {
        match self {
            Target::Diff(
                DiffSource::Commit { uuid, .. }
                | DiffSource::Uncommitted { uuid }
                | DiffSource::Given {
                    object: Some(uuid), ..
                },
            ) => Some(uuid),
            _ => self.uuid(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffSource {
    /// What a commit changed in an object.
    Commit { commit: String, uuid: String },
    /// What is not committed yet in an object.
    Uncommitted { uuid: String },
    /// Texts somebody already has, such as an agent's change.
    Given {
        title: String,
        files: Vec<FileTexts>,
        /// The object they are of, if it is one of the open vault.
        object: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// A step the person can go back from.
    Push,
    /// Instead of the current step.
    Replace,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Read,
    Write,
}
