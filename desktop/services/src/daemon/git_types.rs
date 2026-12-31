//! What the daemon's git calls answer. Core's own types of these answers can
//! only be written, not read, so they are mirrored here (the shapes are in
//! `cerboid/src/ops.rs`). Fields the window does not use are left out.

use cerbo_core::git::ConflictKind;
use cerbo_core::rpc::{GitAuth, SshAnswer};
use serde::Deserialize;

/// What a person answered when a remote asked. Both types hide their secret
/// in `Debug`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteAnswer {
    pub auth: Option<GitAuth>,
    pub ssh: Option<SshAnswer>,
}

impl RemoteAnswer {
    /// The parts that are complete: half a sign-in or an empty passphrase
    /// counts as none.
    pub(super) fn complete(self) -> (Option<GitAuth>, Option<SshAnswer>) {
        let auth = self
            .auth
            .map(|a| GitAuth { username: a.username.trim().into(), token: a.token })
            .filter(|a| !a.username.is_empty() && !a.token.is_empty());
        let ssh = self
            .ssh
            .map(|s| SshAnswer {
                passphrase: s.passphrase.filter(|p| !p.is_empty()),
                trust_host: s.trust_host.filter(|t| !t.trim().is_empty()),
            })
            .filter(|s| s.passphrase.is_some() || s.trust_host.is_some());
        (auth, ssh)
    }
}

/// An object as a commit or the status names it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ObjectChange {
    pub uuid: String,
    /// `page`, `attachment`, `view`, `ontology`, `database`, `memory`, `canvas`.
    pub kind: String,
    pub title: String,
    /// `created`, `edited`, `renamed`, `moved`, `retyped`, `annotated`,
    /// `trashed`, `restored`, `deleted`.
    pub changes: Vec<String>,
    pub previous_title: Option<String>,
    /// The agents that wrote it (history only).
    pub agents: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct FileChange {
    pub path: String,
    /// `created`, `edited`, `deleted`; empty for a file outside the vault's data.
    pub change: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct GitStatus {
    /// `None` on a detached HEAD.
    pub branch: Option<String>,
    /// The commit HEAD is at; `None` before the first.
    pub head: Option<String>,
    pub clean: bool,
    pub objects: Vec<ObjectChange>,
    pub files: Vec<FileChange>,
    pub other_files: Vec<FileChange>,
    pub has_remote: bool,
    /// Commits the remote branch lacks; `None` without a remote branch.
    pub ahead: Option<usize>,
    /// Commits of the remote branch this one lacks.
    pub behind: Option<usize>,
    /// RFC 3339 time of the last fetch.
    pub last_fetch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PageDiff {
    pub uuid: String,
    pub title: String,
    pub diff: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct OmittedPage {
    pub uuid: String,
    pub title: String,
}

/// What the Commit dialog shows, and the prompt for an agent.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DraftRequest {
    pub subject: String,
    pub trailers: Vec<String>,
    pub diffs: Vec<PageDiff>,
    pub omitted: Vec<OmittedPage>,
    pub prompt: String,
    /// Sent back with the commit, so later changes are not committed unseen.
    pub fingerprint: String,
}

/// The answer of a commit; `committed` is false when nothing had changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct CommitOutcome {
    pub committed: bool,
    pub commit: Option<String>,
    pub branch: Option<String>,
    pub subject: Option<String>,
    pub objects: Vec<ObjectChange>,
    pub files: Vec<FileChange>,
    pub other_files: Vec<FileChange>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeOutcome {
    UpToDate,
    FastForward,
    Merged,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConflictRef {
    pub object: String,
    pub title: String,
    pub kind: ConflictKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SyncReport {
    Merged {
        outcome: MergeOutcome,
        remote_commits: usize,
        needs_push: bool,
        /// Set once the commits are on the remote.
        #[serde(default)]
        pushed: Option<Pushed>,
        /// Attachments whose bytes could not be downloaded.
        #[serde(default)]
        not_downloaded: Vec<String>,
        /// For the person, such as why a typed token was not stored.
        #[serde(default)]
        notes: Vec<String>,
    },
    Conflicts {
        remote_commits: usize,
        conflicts: Vec<ConflictRef>,
        #[serde(default)]
        notes: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Pushed {
    pub branch: String,
    pub commit: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConflictSide {
    Local,
    Remote,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConflictFile {
    pub path: String,
    pub base: Option<String>,
    pub local: Option<String>,
    pub remote: Option<String>,
    #[serde(default)]
    pub attachment: bool,
    #[serde(default)]
    pub binary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Conflict {
    /// The object's uuid, or the path of a file outside the objects.
    pub object: String,
    pub title: String,
    pub kind: ConflictKind,
    /// The side that deleted the object.
    #[serde(default)]
    pub deleted_on: Option<ConflictSide>,
    /// The properties both sides changed.
    #[serde(default)]
    pub properties: Vec<String>,
    /// A text conflict: the page in the merge base, here and on the remote.
    #[serde(default)]
    pub base: Option<String>,
    #[serde(default)]
    pub local: Option<String>,
    #[serde(default)]
    pub remote: Option<String>,
    /// The page as it is now, with conflict markers.
    #[serde(default)]
    pub merged: Option<String>,
    #[serde(default)]
    pub files: Vec<ConflictFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConflictList {
    pub branch: String,
    pub remote_commits: usize,
    /// A step failed half-way: only abort is possible.
    pub interrupted: bool,
    pub conflicts: Vec<Conflict>,
}

/// How a person settles a conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    Local,
    Remote,
    /// The page's new text (a text conflict only).
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ResolveReport {
    pub resolved: Vec<ConflictRef>,
    pub remaining: Vec<ConflictRef>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Trailers {
    /// `user`, `exit`, `agent`, ...
    pub trigger: Option<String>,
    pub objects: Vec<ObjectChange>,
    pub files: Vec<FileChange>,
    pub co_authors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LogEntry {
    pub commit: String,
    pub author: String,
    pub email: String,
    /// Seconds since 1970.
    pub time: i64,
    pub date: String,
    pub subject: String,
    #[serde(default)]
    pub body: Option<String>,
    pub trailers: Trailers,
    /// The asked object's changes in this commit.
    #[serde(default)]
    pub changes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CommitDetails {
    pub commit: String,
    pub parents: Vec<String>,
    pub author: String,
    pub date: String,
    pub subject: String,
    #[serde(default)]
    pub body: Option<String>,
    pub trailers: Trailers,
    pub objects: Vec<ObjectChange>,
    pub files: Vec<FileChange>,
    pub pages: Vec<PageDiff>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct GitInitReport {
    pub branch: String,
    pub commit: String,
    pub remote: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RemoteChange {
    pub remote: String,
    pub changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct VaultFetched {
    pub vault: Option<String>,
    pub path: String,
    pub not_downloaded: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_sign_in_goes_to_the_daemon_only_when_complete() {
        let auth = |username: &str, token: &str| {
            RemoteAnswer { auth: Some(GitAuth { username: username.into(), token: token.into() }), ssh: None }
                .complete()
                .0
        };
        assert_eq!(RemoteAnswer::default().complete(), (None, None));
        assert_eq!(auth("  ", "t137"), None);
        assert_eq!(auth("ann", ""), None);
        let full = auth(" ann ", "t137").unwrap();
        assert_eq!((full.username.as_str(), full.token.as_str()), ("ann", "t137"));
        assert!(!format!("{full:?}").contains("t137"));
    }

    #[test]
    fn an_ssh_answer_goes_to_the_daemon_only_when_given() {
        let ssh = |passphrase: Option<&str>, trust_host: Option<&str>| {
            let ssh = SshAnswer { passphrase: passphrase.map(Into::into), trust_host: trust_host.map(Into::into) };
            RemoteAnswer { auth: None, ssh: Some(ssh) }.complete().1
        };
        assert_eq!(ssh(None, None), None);
        assert_eq!(ssh(Some(""), Some("  ")), None);
        let answer = ssh(Some("pass-137"), None).unwrap();
        assert_eq!(answer.passphrase.as_deref(), Some("pass-137"));
        assert!(!format!("{answer:?}").contains("pass-137"));
        assert_eq!(ssh(None, Some("SHA256:x")).unwrap().trust_host.as_deref(), Some("SHA256:x"));
    }

    #[test]
    fn a_sync_reads_as_merged_or_as_conflicts() {
        let merged: SyncReport = serde_json::from_value(json!({
            "status": "merged", "branch": "main", "outcome": "fast_forward", "head": "abc", "remote_commits": 137,
            "needs_push": false, "retried": false,
        }))
        .unwrap();
        assert!(matches!(merged, SyncReport::Merged { outcome: MergeOutcome::FastForward, remote_commits: 137, .. }));
        let stopped: SyncReport = serde_json::from_value(json!({
            "status": "conflicts", "branch": "main", "remote_commits": 1,
            "conflicts": [{ "object": "u", "kind": "text", "title": "Plan", "paths": [] }], "retried": false,
        }))
        .unwrap();
        assert!(matches!(stopped, SyncReport::Conflicts { conflicts, .. } if conflicts[0].kind == ConflictKind::Text));
    }

    /// Core's own answer types must keep reading as the mirrors.
    #[test]
    fn cores_answers_read_as_the_mirrors() {
        use cerbo_core::git as core;
        let status = core::VaultStatus {
            objects: vec![core::ObjectStatus {
                uuid: "u".into(),
                kind: core::ObjectKind::Page,
                title: "Plan".into(),
                changes: vec![core::Change::Edited],
                previous_title: None,
            }],
            files: vec![core::FileStatus { path: "README.md".into(), change: core::FileChange::Edited }],
            other_files: vec![],
        };
        let read: GitStatus = serde_json::from_value(serde_json::to_value(status).unwrap()).unwrap();
        assert_eq!(read.objects[0].changes, ["edited"]);
        assert_eq!(read.files[0].change, "edited");
        let commit = core::CommitReport {
            commit: "abc".into(),
            branch: "main".into(),
            subject: "Edit Plan".into(),
            message: "Edit Plan".into(),
            objects: vec![],
            files: vec![],
            other_files: vec![],
        };
        let read: CommitOutcome = serde_json::from_value(serde_json::to_value(commit).unwrap()).unwrap();
        assert_eq!(read.commit.as_deref(), Some("abc"));
    }
}
