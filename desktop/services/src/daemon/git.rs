//! Status, commit, sync, conflicts, history and setup of a git-backed vault.
//! Git runs in the daemon, in the vault's own write queue. Only whether a vault
//! has git at all is looked up here, so one without never asks the daemon.

use super::git_types::*;
use super::link::{DaemonLink, read};
use crate::{ServiceError, ServiceResult, Services};
use cerbo_core::git::{ConflictKind, ObjectVersions};
use cerbo_core::rpc::{AgentKind, CODE_TIMED_OUT, Call};
use serde_json::Value;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The error code of a commit at quit that got no answer in time: its changes
/// may yet be committed.
pub const CODE_COMMIT_UNKNOWN: &str = "commit_unknown";

/// How long the commit at quit may take.
const EXIT_BUDGET: Duration = Duration::from_secs(10);

/// How much longer its answer is waited for. The daemon refuses a commit that
/// has not begun by the deadline, so it normally answers within this.
const EXIT_GRACE: Duration = Duration::from_secs(2);

/// Fetch, merge, attachment downloads and push: a large attachment takes a
/// while.
const SYNC_TIMEOUT: Duration = Duration::from_secs(600);

fn filled(text: Option<&str>) -> Option<String> {
    text.map(str::trim).filter(|t| !t.is_empty()).map(Into::into)
}

/// The commit at quit on a thread of its own, so connecting to the daemon (or
/// starting it) counts against `budget` too. "Not committed" is only said when
/// the daemon said so.
fn exit_commit(link: &DaemonLink, vault: &str, budget: Duration) -> ServiceResult<CommitOutcome> {
    let deadline = (SystemTime::now() + budget).duration_since(UNIX_EPOCH).unwrap_or_default();
    let call = Call::GitCommit {
        vault: vault.into(),
        body: None,
        exit: true,
        expected: None,
        deadline_ms: Some(deadline.as_millis().try_into().unwrap_or(u64::MAX)),
    };
    let wait = budget + EXIT_GRACE;
    let seconds = budget.as_secs().max(1);
    let (tx, answer) = std::sync::mpsc::channel();
    let link = link.clone();
    std::thread::Builder::new()
        .name("exit-commit".into())
        .spawn(move || drop(tx.send(link.long_call(call, wait))))
        .map_err(|e| format!("cannot commit: {e}"))?;
    match answer.recv_timeout(wait) {
        Ok(Err(e)) if e.code == CODE_TIMED_OUT => Err(ServiceError::failed(format!(
            "the commit did not start within {seconds} seconds; the changes are not committed"
        ))),
        Ok(answer) => read(answer?),
        Err(_) => Err(ServiceError::new(
            CODE_COMMIT_UNKNOWN,
            format!("the commit did not finish within {seconds} seconds and may still complete"),
        )),
    }
}

/// One field of an answer.
fn field<T: serde::de::DeserializeOwned>(mut answer: Value, name: &str) -> ServiceResult<T> {
    read(answer.get_mut(name).map(Value::take).unwrap_or_default())
}

impl Services {
    fn git_backed(&self, vault: &str) -> ServiceResult<bool> {
        Ok(cerbo_core::git::is_git_backed(&self.vault_root(vault)?))
    }

    /// What the git indicator shows; `None` for a vault without git.
    pub fn git_status(&self, vault: &str) -> ServiceResult<Option<GitStatus>> {
        if !self.git_backed(vault)? {
            return Ok(None);
        }
        self.call_as(Call::GitStatus { vault: vault.into() })
    }

    /// What a commit would hold; `None` with nothing to commit.
    pub fn git_draft_request(&self, vault: &str) -> ServiceResult<Option<DraftRequest>> {
        self.call_as(Call::GitDraftRequest { vault: vault.into() })
    }

    /// Ask an agent for the body of the commit message, at most 30 s.
    pub fn git_draft_body(&self, vault: &str, agent: AgentKind, prompt: &str) -> ServiceResult<String> {
        let deadline = Instant::now() + super::draft::BUDGET;
        let mut client = self.daemon.link.connect_fresh()?;
        super::draft::body(&mut client, vault, agent, prompt, deadline).map_err(|message| {
            let mut e = ServiceError::failed(message);
            // The window has the same limit: both ways end in the same words.
            if Instant::now() >= deadline {
                e.code = CODE_TIMED_OUT.into();
            }
            e
        })
    }

    /// Commit everything. With `expected` (the draft's fingerprint), fails with
    /// `CODE_CONFLICT` when the changes are not those any more.
    pub fn git_commit(&self, vault: &str, body: Option<&str>, expected: Option<&str>) -> ServiceResult<CommitOutcome> {
        self.call_as(Call::GitCommit {
            vault: vault.into(),
            body: body.filter(|b| !b.trim().is_empty()).map(Into::into),
            exit: false,
            expected: expected.map(Into::into),
            deadline_ms: None,
        })
    }

    /// The commit while quitting: at most 10 s, no agent, no push. Fails with
    /// [`CODE_COMMIT_UNKNOWN`] when it may yet complete.
    pub fn git_exit_commit(&self, vault: &str) -> ServiceResult<CommitOutcome> {
        let began = Instant::now();
        if !self.git_backed(vault)? {
            return Ok(CommitOutcome::default());
        }
        exit_commit(&self.daemon.link, vault, EXIT_BUDGET.saturating_sub(began.elapsed()))
    }

    /// Fetch, merge and push. Fails with `CODE_AUTH_REQUIRED`,
    /// `CODE_SSH_PASSPHRASE_REQUIRED` or `CODE_SSH_HOST_UNKNOWN` when a person
    /// must answer; call again with the answer.
    pub fn git_sync(&self, vault: &str, answer: RemoteAnswer) -> ServiceResult<SyncReport> {
        let (auth, ssh) = answer.complete();
        let call = Call::GitSync { vault: vault.into(), merge_only: false, start: None, auth, ssh };
        read(self.daemon.link.long_call(call, SYNC_TIMEOUT)?)
    }

    /// The open conflicts of a stopped sync.
    pub fn git_conflicts(&self, vault: &str) -> ServiceResult<Option<ConflictList>> {
        if !self.git_backed(vault)? {
            return Ok(None);
        }
        self.call_as(Call::GitConflicts { vault: vault.into() })
    }

    /// Resolve one. When none remains, [`Self::git_sync`] makes the merge
    /// commit and pushes.
    pub fn git_resolve(
        &self,
        vault: &str,
        object: &str,
        resolution: Resolution,
        kind: Option<ConflictKind>,
    ) -> ServiceResult<ResolveReport> {
        let (resolution, content) = match resolution {
            Resolution::Local => (Some("ours".into()), None),
            Resolution::Remote => (Some("theirs".into()), None),
            Resolution::Text(text) => (None, Some(text)),
        };
        self.call_as(Call::GitResolve { vault: vault.into(), object: object.into(), resolution, content, kind })
    }

    /// Give the stopped sync up.
    pub fn git_abort(&self, vault: &str) -> ServiceResult<()> {
        self.call(Call::GitAbort { vault: vault.into() }).map(drop)
    }

    /// History, newest first; with `object` only its commits. Empty for a
    /// vault without git.
    pub fn git_log(&self, vault: &str, object: Option<&str>, limit: Option<usize>) -> ServiceResult<Vec<LogEntry>> {
        if !self.git_backed(vault)? {
            return Ok(Vec::new());
        }
        self.call_as(Call::GitLog { vault: vault.into(), object: object.map(Into::into), limit })
    }

    /// One commit with its changes.
    pub fn git_show(&self, vault: &str, commit: &str) -> ServiceResult<CommitDetails> {
        self.call_as(Call::GitShow { vault: vault.into(), commit: Some(commit.into()) })
    }

    /// An object before and after a commit, or against HEAD without one.
    pub fn git_object_versions(
        &self,
        vault: &str,
        object: &str,
        commit: Option<&str>,
    ) -> ServiceResult<ObjectVersions> {
        self.call_as(Call::GitObjectVersions {
            vault: vault.into(),
            object: object.into(),
            commit: commit.map(Into::into),
        })
    }

    /// Bring an object back as a commit left it, and commit that.
    pub fn git_restore(&self, vault: &str, object: &str, commit: &str) -> ServiceResult<CommitOutcome> {
        self.call_as(Call::GitRestore { vault: vault.into(), object: object.into(), commit: commit.into() })
    }

    /// Undo an object's uncommitted changes; answers what was done:
    /// `reverted`, `trashed`, `restored` or `unchanged`.
    pub fn git_discard(&self, vault: &str, object: &str) -> ServiceResult<String> {
        field(self.call(Call::GitDiscard { vault: vault.into(), object: object.into() })?, "result")
    }

    /// Remove every trash entry for good; answers how many.
    pub fn trash_empty(&self, vault: &str) -> ServiceResult<usize> {
        field(self.call(Call::TrashEmpty { vault: vault.into() })?, "removed")
    }

    /// Make the vault a repository, with `origin` when given. Does not sync.
    pub fn git_init(&self, vault: &str, remote: Option<&str>) -> ServiceResult<GitInitReport> {
        self.call_as(Call::GitInit { vault: vault.into(), remote: filled(remote) })
    }

    /// Set `origin`. Does not sync.
    pub fn git_set_remote(&self, vault: &str, url: &str) -> ServiceResult<RemoteChange> {
        self.call_as(Call::GitRemote { vault: vault.into(), url: url.trim().into() })
    }

    /// Fetch a vault that is an uninitialised submodule. Fails like `git_sync`.
    pub fn vault_fetch(&self, vault: &str, answer: RemoteAnswer) -> ServiceResult<VaultFetched> {
        let (auth, ssh) = answer.complete();
        read(self.daemon.link.long_call(Call::VaultFetch { vault: vault.into(), auth, ssh }, SYNC_TIMEOUT)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_url_field_means_no_remote() {
        assert_eq!(filled(None), None);
        assert_eq!(filled(Some("   ")), None);
        let url = "https://forge.example/u/notes.git";
        assert_eq!(filled(Some(&format!(" {url} "))).as_deref(), Some(url));
    }

    #[test]
    fn the_limits_match_the_spec() {
        assert_eq!(EXIT_BUDGET, Duration::from_secs(10));
        assert_eq!(super::super::draft::BUDGET, Duration::from_secs(30));
        assert!(SYNC_TIMEOUT > Duration::from_secs(60), "longer than a plain call");
    }

    /// A daemon that accepts and never answers.
    #[test]
    fn a_commit_at_quit_without_an_answer_may_yet_complete() {
        let dir = tempfile::tempdir().unwrap();
        let run = dir.path().join("run");
        std::fs::create_dir_all(&run).unwrap();
        let _silent = std::os::unix::net::UnixListener::bind(run.join("cerboid.sock")).unwrap();
        let ctx = cerbo_core::CerboContext { config_dir: dir.path().join("config"), cache_dir: dir.path().into() };
        let began = Instant::now();
        let error = exit_commit(&DaemonLink::for_context(&ctx), "v", Duration::ZERO).unwrap_err();
        assert_eq!(error.code, CODE_COMMIT_UNKNOWN);
        assert_eq!(error.message, "the commit did not finish within 1 seconds and may still complete");
        assert!(began.elapsed() < EXIT_GRACE * 2, "it waited longer than it may");
    }
}
