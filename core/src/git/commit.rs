//! Commit on request (spec `vault-git` "Commit on request", "Commit author";
//! design D3, D9).
//!
//! A commit holds every uncommitted change to vault data, with the message
//! built from the vault-term status and the agent journal. With nothing to
//! commit, no commit is made. The author (also the committer) comes from git
//! config, else from Cerbo's settings ([`cerbo_identity`]); with neither the
//! commit fails with [`GitError::NoIdentity`].

use super::journal;
use super::{AgentJournal, FileStatus, GitError, Message, ObjectStatus, OtherFile, Trigger, VaultRepo};
use std::path::{Path, PathBuf};

/// The file in Cerbo's config folder holding Cerbo's own git settings, the
/// fallback identity among them:
///
/// ```toml
/// [user]
/// name = "Ada Lovelace"
/// email = "ada@example.com"
/// ```
pub const SETTINGS_FILE: &str = "git.toml";

/// Cerbo's git settings file in the config folder `config_dir`.
pub fn settings_path(config_dir: &Path) -> PathBuf {
    config_dir.join(SETTINGS_FILE)
}

#[derive(Debug, Default, serde::Deserialize)]
struct Settings {
    #[serde(default)]
    user: UserSettings,
}

#[derive(Debug, Default, serde::Deserialize)]
struct UserSettings {
    name: Option<String>,
    email: Option<String>,
}

/// The identity set in Cerbo's settings (`[user] name` and `email` in
/// `<config_dir>/git.toml`), when both are set. A file that cannot be read
/// or parsed gives none.
pub fn cerbo_identity(config_dir: &Path) -> Option<(String, String)> {
    let raw = std::fs::read_to_string(settings_path(config_dir)).ok()?;
    let settings: Settings = toml::from_str(&raw).ok()?;
    let name = settings.user.name.filter(|s| !s.trim().is_empty())?;
    let email = settings.user.email.filter(|s| !s.trim().is_empty())?;
    Some((name, email))
}

/// What a commit request asks for.
#[derive(Debug, Clone)]
pub struct CommitRequest<'a> {
    pub trigger: Trigger,
    /// The body, sanitised before committing; `None` or blank for none.
    pub body: Option<&'a str>,
    /// The agent journal ([`journal::journal_path`]); `None` when there is
    /// none (no agent can write, as with the CLI working alone on a vault
    /// that cerboid never served).
    pub journal: Option<&'a Path>,
    /// Cerbo's own identity, used when git config has none.
    pub fallback_identity: Option<(&'a str, &'a str)>,
    /// When the commit must have begun writing by: past it, nothing is
    /// written and the commit fails with [`GitError::DeadlinePassed`]. Looked
    /// at right before the index, tree, commit and branch are written (the
    /// commit at exit, design D10, so a caller that gave up is not answered
    /// "not committed" for a commit that then lands).
    pub deadline: Option<std::time::SystemTime>,
}

/// A commit that was made.
#[derive(Debug, Clone, serde::Serialize)]
pub struct CommitReport {
    /// The new commit's full id.
    pub commit: String,
    pub branch: String,
    pub subject: String,
    /// The whole message as committed.
    pub message: String,
    pub objects: Vec<ObjectStatus>,
    pub files: Vec<FileStatus>,
    /// Files that are not vault data, left out of the commit.
    pub other_files: Vec<OtherFile>,
}

/// The answer to a commit request.
#[derive(Debug, Clone)]
pub enum CommitOutcome {
    Committed(CommitReport),
    /// The working tree matched the last commit: no commit was made.
    NothingToCommit { other_files: Vec<OtherFile> },
}

impl VaultRepo {
    /// The message a commit now would carry, with the agents in `agents`.
    /// `None` when there is nothing to commit.
    pub fn draft_message(&self, trigger: Trigger, body: Option<&str>, agents: &AgentJournal) -> Result<Option<Message>, GitError> {
        let status = self.status()?;
        if status.is_clean() {
            return Ok(None);
        }
        Ok(Some(Message::commit(trigger, &status.objects, &status.files, agents, body)))
    }

    /// Commit every uncommitted change to vault data (spec "Commit on
    /// request"). Refused on a detached HEAD; nothing to commit makes no
    /// commit; no identity fails before anything changes. The agent journal
    /// is cleared: the commit holds every uncommitted change to vault data,
    /// so an object an agent wrote to that is not in it (its text ended
    /// unchanged) is committed state too, and must not credit the agent later.
    /// Callers keep agent writes out while this runs (cerboid's write queue).
    pub fn commit(&self, request: &CommitRequest<'_>) -> Result<CommitOutcome, GitError> {
        let branch = self.require_on_branch()?;
        self.require_no_sync()?;
        let status = self.status()?;
        if status.is_clean() {
            return Ok(CommitOutcome::NothingToCommit { other_files: status.other_files });
        }
        let author = super::identity(&self.repository().config()?, request.fallback_identity)?;
        let agents = match request.journal {
            Some(path) => journal::read_journal(path)?,
            None => AgentJournal::new(),
        };
        let message = Message::commit(request.trigger, &status.objects, &status.files, &agents, request.body);
        let rendered = message.render();
        if request.deadline.is_some_and(|deadline| std::time::SystemTime::now() >= deadline) {
            return Err(GitError::DeadlinePassed);
        }
        let Some(oid) = self.commit_vault_data(&rendered, &author)? else {
            return Ok(CommitOutcome::NothingToCommit { other_files: status.other_files });
        };
        if let Some(path) = request.journal {
            // The commit is made; a journal that cannot be updated only
            // means an agent may be named once more next time.
            if let Err(e) = journal::clear(path) {
                eprintln!("Warning: {e}");
            }
        }
        Ok(CommitOutcome::Committed(CommitReport {
            commit: oid.to_string(),
            branch,
            subject: message.subject.clone(),
            message: rendered,
            objects: message.objects,
            files: message.files,
            other_files: self.other_files()?,
        }))
    }
}

/// Open the vault at `root` and commit ([`VaultRepo::commit`]).
pub fn commit(root: &Path, request: &CommitRequest<'_>) -> Result<CommitOutcome, GitError> {
    super::open(root)?.commit(request)
}
