//! Background fetch and remote-change announcements (spec `vault-git`,
//! "Background fetch", "Notify about remote changes"; design D8).
//!
//! A fetch updates only the remote-tracking refs `refs/remotes/origin/*`: no
//! working-tree file, no local branch, no index entry and no `FETCH_HEAD`
//! changes, and no tag is fetched. It opens the repository without attaching
//! a detached HEAD ([`super::open`] may check files out to do that), so it is
//! safe to run on a timer next to a person's editing.
//!
//! After a fetch, [`remote_ahead`] says what the remote branch has that HEAD
//! lacks. Each new remote head is announced once: the last announced head is
//! kept per vault in the cache `state.toml` ([`is_announced`],
//! [`record_announced`]).

use super::credentials::{self, Access, AuthTracker, Credentials};
use super::{detect, not_backed, vault_branch, BasicAuth, GitError, GitState, REMOTE};
use crate::{state, CerboContext};
use git2::{Oid, Repository};
use std::path::Path;
use std::time::{Duration, Instant};

/// The most subjects a [`RemoteAhead`] lists; `count` is always the full
/// number.
pub const MAX_SUBJECTS: usize = 20;

/// The refspec of every fetch: all remote branches into `refs/remotes/origin/`.
const FETCH_REFSPEC: &str = "+refs/heads/*:refs/remotes/origin/*";

/// How long a fetch keeps trying while another process updates the same refs.
const LOCK_PATIENCE: Duration = Duration::from_secs(2);

/// The first wait of such a fetch; each next one doubles, up to
/// [`LOCK_LONGEST_WAIT`].
const LOCK_FIRST_WAIT: Duration = Duration::from_millis(50);
const LOCK_LONGEST_WAIT: Duration = Duration::from_millis(400);

/// Commits on `origin/<branch>` that HEAD does not contain.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RemoteAhead {
    /// The vault branch.
    pub branch: String,
    /// The full id of `origin/<branch>`.
    pub head: String,
    /// How many commits HEAD lacks.
    pub count: usize,
    /// Their subjects, newest first, at most [`MAX_SUBJECTS`].
    pub subjects: Vec<String>,
}

/// What a fetch found.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FetchReport {
    /// The vault branch, when there is one (an unborn HEAD names it too).
    pub branch: Option<String>,
    /// The full id of `origin/<branch>` after the fetch, when the remote has
    /// that branch.
    pub remote_head: Option<String>,
    /// What the remote branch has that HEAD lacks; `None` when nothing.
    pub ahead: Option<RemoteAhead>,
}

/// Open the repository of the git-backed vault at `root` as it is: never
/// discovered, and with HEAD left where it stands.
fn open_plain(root: &Path) -> Result<Repository, GitError> {
    match detect(root)? {
        GitState::Backed(_) => Ok(Repository::open(root)?),
        other => Err(not_backed(root, other)),
    }
}

/// The URL of `origin`, or `None` when the vault has none.
fn origin_url(repo: &Repository) -> Result<Option<String>, GitError> {
    match repo.find_remote(REMOTE) {
        Ok(remote) => Ok(remote.url().ok().map(str::to_string)),
        Err(e) if e.code() == git2::ErrorCode::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// The branch the vault works on: HEAD's branch (also when unborn), else,
/// for a detached HEAD, the vault branch [`vault_branch`] finds.
fn current_branch(repo: &Repository) -> Option<String> {
    if !repo.head_detached().unwrap_or(false) {
        let head = repo.find_reference("HEAD").ok()?;
        return head.symbolic_target().ok().flatten().and_then(|t| t.strip_prefix("refs/heads/")).map(str::to_string);
    }
    vault_branch(repo)
}

/// Fetch `origin` of the vault at `root` with `auth`, updating only the
/// remote-tracking refs. `Ok(None)` when the vault has no `origin`.
///
/// Another process may fetch the vault at the same moment (the daemon's timer
/// next to `cerbo git sync`). Git lets one of them update a ref; this fetch
/// then waits and tries again, for [`LOCK_PATIENCE`] in all.
pub fn fetch(root: &Path, auth: Option<&BasicAuth>) -> Result<Option<FetchReport>, GitError> {
    let repo = open_plain(root)?;
    let Some(url) = origin_url(&repo)? else { return Ok(None) };
    let started = Instant::now();
    let mut wait = LOCK_FIRST_WAIT;
    loop {
        match fetch_origin(&repo, &url, auth) {
            Ok(()) => return report(&repo).map(Some),
            Err(Failed::RefBusy(_)) if started.elapsed() + wait <= LOCK_PATIENCE => {
                std::thread::sleep(wait);
                wait = (wait * 2).min(LOCK_LONGEST_WAIT);
            }
            Err(Failed::RefBusy(e) | Failed::Other(e)) => return Err(e),
        }
    }
}

/// Why one round of a fetch failed.
enum Failed {
    /// Another process holds the lock of a remote-tracking ref.
    RefBusy(GitError),
    Other(GitError),
}

/// Whether libgit2 failed on a lock file somebody else holds. While it updates
/// refs it turns the code `GIT_ELOCKED` into a plain -1 (`update_tips_for_spec`
/// in its `remote.c`), so the message has to tell. It has two: the lock file
/// was there, or it appeared just before libgit2 could create its own.
fn is_locked(e: &git2::Error) -> bool {
    e.code() == git2::ErrorCode::Locked
        || (e.class() == git2::ErrorClass::Os
            && ["failed to lock file '", "failed to create locked file '"].iter().any(|m| e.message().starts_with(m)))
}

/// One round of [`fetch`].
fn fetch_origin(repo: &Repository, url: &str, auth: Option<&BasicAuth>) -> Result<(), Failed> {
    let mut remote = repo.find_remote(REMOTE).map_err(|e| Failed::Other(e.into()))?;
    // Credentials go only to the remote's own host.
    let allowed = credentials::key_for_url(url);
    let tracker = AuthTracker::for_url(Some(url));
    let mut callbacks = git2::RemoteCallbacks::new();
    tracker.install(&mut callbacks, auth, allowed.as_deref());
    let mut options = git2::FetchOptions::new();
    options
        .remote_callbacks(callbacks)
        .download_tags(git2::AutotagOption::None)
        .update_fetchhead(false);
    let fetched = remote.fetch(&[FETCH_REFSPEC], Some(&mut options), Some("cerbo: fetch"));
    drop(options);
    fetched.map_err(|e| {
        let busy = is_locked(&e);
        let error = tracker.error(e);
        if busy { Failed::RefBusy(error) } else { Failed::Other(error) }
    })
}

/// [`fetch`] with the credentials `creds` has for `origin`'s host. Asks only
/// when `creds` has a prompt; the daemon's has none, so a remote that wants
/// credentials Cerbo does not have fails with [`GitError::Auth`].
pub fn fetch_with(root: &Path, creds: &mut Credentials) -> Result<Option<FetchReport>, GitError> {
    let repo = open_plain(root)?;
    let Some(url) = origin_url(&repo)? else { return Ok(None) };
    drop(repo);
    creds.run(&url, Access::Read, |auth| fetch(root, auth))
}

/// A background fetch (cerboid's timer): no prompt; the stored credentials
/// or `CERBO_GIT_USERNAME`/`CERBO_GIT_TOKEN` for an https remote, none for a
/// local one (the credential store is not opened then).
pub fn fetch_background(root: &Path) -> Result<Option<FetchReport>, GitError> {
    let repo = open_plain(root)?;
    let Some(url) = origin_url(&repo)? else { return Ok(None) };
    drop(repo);
    if credentials::key_for_url(&url).is_none() {
        return fetch(root, None);
    }
    let mut creds = Credentials::new(credentials::os_store()).with_env(credentials::env_credentials());
    fetch_with(root, &mut creds)
}

/// What `origin/<branch>` has that HEAD of the vault at `root` lacks, from
/// the remote-tracking refs as they are (no network).
pub fn remote_ahead(root: &Path) -> Result<Option<RemoteAhead>, GitError> {
    Ok(report(&open_plain(root)?)?.ahead)
}

fn report(repo: &Repository) -> Result<FetchReport, GitError> {
    let Some(branch) = current_branch(repo) else {
        return Ok(FetchReport { branch: None, remote_head: None, ahead: None });
    };
    let remote_head = match repo.refname_to_id(&format!("refs/remotes/{REMOTE}/{branch}")) {
        Ok(id) => id,
        Err(e) if e.code() == git2::ErrorCode::NotFound => {
            return Ok(FetchReport { branch: Some(branch), remote_head: None, ahead: None });
        }
        Err(e) => return Err(e.into()),
    };
    let head = match repo.head() {
        Ok(head) => Some(head.peel_to_commit()?.id()),
        Err(e) if e.code() == git2::ErrorCode::UnbornBranch => None,
        Err(e) => return Err(e.into()),
    };
    let ahead = commits_ahead(repo, remote_head, head)?.map(|(count, subjects)| RemoteAhead {
        branch: branch.clone(),
        head: remote_head.to_string(),
        count,
        subjects,
    });
    Ok(FetchReport { branch: Some(branch), remote_head: Some(remote_head.to_string()), ahead })
}

/// The number and the first [`MAX_SUBJECTS`] subjects of the commits
/// reachable from `remote` and not from `head`; `None` when there are none
/// (`remote` is HEAD or one of its ancestors).
fn commits_ahead(repo: &Repository, remote: Oid, head: Option<Oid>) -> Result<Option<(usize, Vec<String>)>, GitError> {
    if let Some(head) = head
        && (head == remote || repo.graph_descendant_of(head, remote)?)
    {
        return Ok(None);
    }
    let mut walk = repo.revwalk()?;
    walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::TIME)?;
    walk.push(remote)?;
    if let Some(head) = head {
        walk.hide(head)?;
    }
    let mut count = 0;
    let mut subjects = Vec::new();
    for id in walk {
        let id = id?;
        count += 1;
        if subjects.len() < MAX_SUBJECTS {
            let commit = repo.find_commit(id)?;
            subjects.push(commit.summary().ok().flatten().unwrap_or_default().to_string());
        }
    }
    Ok((count > 0).then_some((count, subjects)))
}

/// Whether `head` is the remote head last announced for the vault `vault_id`
/// (kept in the cache `state.toml`). An unreadable state file counts as
/// nothing announced.
pub fn is_announced(ctx: &CerboContext, vault_id: &str, head: &str) -> bool {
    state::load_state(ctx)
        .ok()
        .and_then(|st| st.vault_states.get(vault_id).and_then(|v| v.git_announced_head.clone()))
        .is_some_and(|announced| announced == head)
}

/// Note `head` as the remote head announced for the vault `vault_id`.
pub fn record_announced(ctx: &CerboContext, vault_id: &str, head: &str) -> Result<(), String> {
    state::update(ctx, |st| {
        st.vault_states.entry(vault_id.to_string()).or_default().git_announced_head = Some(head.to_string());
        Ok(((), true))
    })
}

/// Forget the remote head announced for the vault `vault_id`, so the next
/// head fetched is announced: after `origin` changed ([`super::set_remote`]),
/// the old remote's head says nothing about the new one.
pub fn forget_announced(ctx: &CerboContext, vault_id: &str) -> Result<(), String> {
    state::update(ctx, |st| {
        let Some(v) = st.vault_states.get_mut(vault_id) else { return Ok(((), false)) };
        let changed = v.git_announced_head.take().is_some();
        Ok(((), changed))
    })
}

/// Note the time of the last successful fetch of the vault `vault_id`
/// (RFC 3339, UTC), for the git status indicator.
pub fn record_fetched(ctx: &CerboContext, vault_id: &str, at: chrono::DateTime<chrono::Utc>) -> Result<(), String> {
    state::update(ctx, |st| {
        st.vault_states.entry(vault_id.to_string()).or_default().git_last_fetch =
            Some(at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
        Ok(((), true))
    })
}

/// The time of the last successful fetch of the vault `vault_id`, as
/// [`record_fetched`] wrote it.
pub fn last_fetched(ctx: &CerboContext, vault_id: &str) -> Option<String> {
    state::load_state(ctx).ok()?.vault_states.get(vault_id)?.git_last_fetch.clone()
}

/// The fetch interval of the vault at `root` in minutes: `fetch_interval_minutes`
/// under `[git]` in its `cerbo.toml`, default [`DEFAULT_FETCH_INTERVAL_MINUTES`];
/// 0 turns background fetch off. A value that is not a non-negative integer
/// gives the default.
pub fn fetch_interval_minutes(root: &Path) -> u64 {
    crate::cerbo_toml::CerboToml::read(root)
        .ok()
        .flatten()
        .and_then(|toml| toml.git_fetch_interval_minutes())
        .unwrap_or(DEFAULT_FETCH_INTERVAL_MINUTES)
}

/// Background fetch runs every 15 minutes unless the vault says otherwise.
pub const DEFAULT_FETCH_INTERVAL_MINUTES: u64 = 15;
