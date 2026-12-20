//! Moving attachments' bytes with the commits (spec `vault-git-lfs`, "LFS
//! transfer" and "Missing attachment content"; design D6):
//!
//! - **Push:** every LFS object the commits not yet on the remote reference is
//!   uploaded through the batch API first; the branch is pushed only when all
//!   uploads succeeded, so the remote never gets a commit whose attachments it
//!   cannot serve.
//! - **Smudge:** after a checkout or merge, every attachment whose
//!   working-tree file still holds its pointer gets its bytes back, from the
//!   local LFS store or downloaded. One that cannot be downloaded keeps the
//!   pointer and is reported as not downloaded; the next smudge retries it.

use super::credentials::{Access, AuthTracker, Credentials};
use super::lfs::{self, BasicAuth, Operation, Pointer, Transfer};
use super::progress::{self, CloneProgress, CloneStage, ProgressSink};
use super::{stat_entry, GitError, VaultRepo, REMOTE};
use git2::{Oid, Repository};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// What [`VaultRepo::push`] did.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PushReport {
    /// The branch pushed.
    pub branch: String,
    /// The commit the remote branch now points at.
    pub commit: String,
    /// LFS objects the pushed commits reference (uploaded unless the server
    /// already had them).
    pub lfs_objects: usize,
}

/// What [`VaultRepo::smudge`] did. Paths are relative to the vault root.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct SmudgeReport {
    /// Attachments restored from the local LFS store.
    pub restored: Vec<String>,
    /// Attachments downloaded from the LFS server.
    pub downloaded: Vec<String>,
    /// Attachments whose bytes could not be had: their file keeps the pointer
    /// and the UI shows them as not downloaded.
    pub not_downloaded: Vec<String>,
    /// Why the download failed as a whole (server unreachable, no LFS, …),
    /// when it did.
    pub error: Option<String>,
}

/// Every LFS pointer blob in the trees of commits reachable from `tip` and
/// not from any `refs/remotes/<remote>/*` ref, with the paths it is at.
/// Pointers are found by content, wherever they are (an old-layout commit
/// keeps attachments outside `vault/`), as git-lfs's pre-push scan does.
fn unpushed_pointers(repo: &Repository, tip: Oid, remote: &str) -> Result<BTreeMap<String, (Pointer, Vec<String>)>, GitError> {
    let mut walk = repo.revwalk()?;
    walk.push(tip)?;
    walk.hide_glob(&format!("refs/remotes/{remote}/*"))?;
    let odb = repo.odb()?;
    let mut seen_trees = HashSet::new();
    let mut seen_blobs: HashMap<Oid, Option<String>> = HashMap::new();
    let mut out: BTreeMap<String, (Pointer, Vec<String>)> = BTreeMap::new();
    for commit in walk {
        let commit = repo.find_commit(commit?)?;
        let mut stack = vec![(commit.tree_id(), String::new())];
        while let Some((tree_id, prefix)) = stack.pop() {
            if !seen_trees.insert(tree_id) {
                continue;
            }
            let tree = repo.find_tree(tree_id)?;
            for entry in tree.iter() {
                let name = entry.name().unwrap_or_default();
                let path = if prefix.is_empty() { name.to_string() } else { format!("{prefix}/{name}") };
                match entry.kind() {
                    Some(git2::ObjectType::Tree) => stack.push((entry.id(), path)),
                    Some(git2::ObjectType::Blob) => {
                        let lfs_oid = match seen_blobs.get(&entry.id()) {
                            Some(known) => known.clone(),
                            None => {
                                let (size, _) = odb.read_header(entry.id())?;
                                let parsed = if size <= 1024 {
                                    Pointer::parse(repo.find_blob(entry.id())?.content())
                                } else {
                                    None
                                };
                                let oid = parsed.as_ref().map(|p| p.oid.clone());
                                if let Some(pointer) = parsed {
                                    out.entry(pointer.oid.clone()).or_insert_with(|| (pointer, Vec::new()));
                                }
                                seen_blobs.insert(entry.id(), oid.clone());
                                oid
                            }
                        };
                        if let Some(oid) = lfs_oid
                            && let Some((_, paths)) = out.get_mut(&oid)
                            && !paths.contains(&path)
                        {
                            paths.push(path);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(out)
}

impl VaultRepo {
    /// The LFS endpoint of `origin` for `op` ([`lfs::endpoint`]).
    pub fn lfs_endpoint(&self, op: Operation) -> Result<Option<lfs::LfsRemote>, GitError> {
        lfs::endpoint(&self.repo, &self.root, REMOTE, op)
    }

    /// Upload the LFS objects the commits up to `tip` reference that are not
    /// on `origin` yet ([`unpushed_pointers`]). Returns how many objects the
    /// commits reference. Fails with [`GitError::NoLfs`] when the remote has
    /// no LFS API, and with [`GitError::LfsUpload`] naming each attachment
    /// that could not be uploaded.
    pub fn upload_lfs(&self, tip: Oid, branch: &str, auth: Option<&BasicAuth>) -> Result<usize, GitError> {
        let pointers = unpushed_pointers(&self.repo, tip, REMOTE)?;
        if pointers.is_empty() {
            return Ok(0);
        }
        let Some(endpoint) = self.lfs_endpoint(Operation::Upload)? else {
            return Err(GitError::NoLfs(format!("the remote '{REMOTE}'")));
        };
        let transfer = Transfer::new(endpoint, auth.cloned());
        let objects: Vec<Pointer> = pointers.values().map(|(p, _)| p.clone()).collect();
        let failures = transfer.upload(self.repo.path(), &objects, Some(&format!("refs/heads/{branch}")))?;
        if !failures.is_empty() {
            let failed = failures
                .into_iter()
                .map(|f| {
                    let path = pointers.get(&f.oid).and_then(|(_, paths)| paths.first().cloned()).unwrap_or(f.oid);
                    format!("{path}: {}", f.reason)
                })
                .collect();
            return Err(GitError::LfsUpload(failed));
        }
        Ok(pointers.len())
    }

    /// Push the vault branch to `origin` (spec "LFS transfer", "Upload before
    /// refs"): first upload the LFS objects the new commits reference, then,
    /// only when every upload succeeded, update the remote branch. Never
    /// forces: a remote that moved on gives [`GitError::PushRejected`].
    pub fn push(&self, auth: Option<&BasicAuth>) -> Result<PushReport, GitError> {
        let branch = self.require_on_branch()?;
        let tip = match self.repo.head() {
            Ok(head) => head.peel_to_commit()?.id(),
            Err(e) if e.code() == git2::ErrorCode::UnbornBranch => {
                return Err(GitError::Other("the vault has no commit to push yet".to_string()));
            }
            Err(e) => return Err(e.into()),
        };
        let mut remote = match self.repo.find_remote(REMOTE) {
            Ok(remote) => remote,
            Err(e) if e.code() == git2::ErrorCode::NotFound => {
                return Err(GitError::Other(format!(
                    "the vault has no remote '{REMOTE}'; set one with 'cerbo git remote URL'"
                )));
            }
            Err(e) => return Err(e.into()),
        };
        let lfs_objects = self.upload_lfs(tip, &branch, auth)?;
        // Credentials go only to the host they are kept for (not to the
        // target of a redirect).
        let allowed = remote.url().ok().and_then(super::credentials::key_for_url);

        let rejected = std::cell::RefCell::new(None::<String>);
        let tracker = AuthTracker::for_url(remote.url().ok());
        let mut callbacks = git2::RemoteCallbacks::new();
        tracker.install(&mut callbacks, auth, allowed.as_deref());
        callbacks.push_update_reference(|_refname, status| {
            if let Some(status) = status {
                *rejected.borrow_mut() = Some(status.to_string());
            }
            Ok(())
        });
        let mut options = git2::PushOptions::new();
        options.remote_callbacks(callbacks);
        let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
        match remote.push(&[refspec.as_str()], Some(&mut options)) {
            Ok(()) => {}
            // libgit2 checks fast-forward itself before sending anything: a
            // remote branch holding commits we lack never reaches the
            // `push_update_reference` callback.
            Err(e) if e.code() == git2::ErrorCode::NotFastForward => {
                return Err(GitError::PushRejected(super::redact_credentials(e.message())));
            }
            Err(e) => return Err(tracker.error(e)),
        }
        drop(options);
        if let Some(why) = rejected.into_inner() {
            return Err(GitError::PushRejected(super::redact_credentials(&why)));
        }
        Ok(PushReport { branch, commit: tip.to_string(), lfs_objects })
    }

    /// The URL of `origin`, as stored (it may hold user info: use
    /// [`VaultRepo::remote_url_shown`] for anything a person or an agent
    /// sees). `None` when the vault has no `origin`.
    pub fn remote_url(&self) -> Result<Option<String>, GitError> {
        match self.repo.find_remote(REMOTE) {
            Ok(remote) => Ok(remote.url().ok().map(str::to_string)),
            Err(e) if e.code() == git2::ErrorCode::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// The URL of `origin` for display: without any `user:token@` (spec
    /// "URL with embedded token").
    pub fn remote_url_shown(&self) -> Result<Option<String>, GitError> {
        Ok(self.remote_url()?.map(|url| super::redact_credentials(&url)))
    }

    /// [`VaultRepo::push`] with the credentials of `origin`'s host from
    /// `creds` (the same ones for git and LFS), asking when the server wants
    /// others and storing what was asked for once the push succeeded.
    pub fn push_with(&self, creds: &mut Credentials) -> Result<PushReport, GitError> {
        match self.remote_url()? {
            Some(url) => creds.run(&url, Access::Write, |auth| self.push(auth)),
            None => self.push(None),
        }
    }

    /// [`VaultRepo::smudge`] with the credentials `creds` already has for
    /// `origin`'s host. It never asks: a download that is refused leaves the
    /// attachment not downloaded.
    pub fn smudge_with(&self, creds: &mut Credentials) -> Result<SmudgeReport, GitError> {
        let auth = self.remote_url()?.and_then(|url| creds.lookup(&url));
        self.smudge(auth.as_ref())
    }

    /// Give every attachment in HEAD whose working-tree file still holds its
    /// LFS pointer its bytes (after a checkout or merge, which write
    /// pointers): from the local LFS store, else downloaded from `origin`'s
    /// LFS server into the store first. A file the user changed is left
    /// alone. An attachment that cannot be had keeps its pointer and is
    /// listed as not downloaded; calling this again retries it. Download
    /// failures are reported, not returned as errors.
    pub fn smudge(&self, auth: Option<&BasicAuth>) -> Result<SmudgeReport, GitError> {
        self.smudge_with_progress(auth, None)
    }

    /// [`VaultRepo::smudge`], sending [`CloneStage::Downloading`] to
    /// `sink`: the attachments to fetch, then one update per attachment
    /// stored or failed, with the bytes of those stored so far.
    pub fn smudge_with_progress(
        &self,
        auth: Option<&BasicAuth>,
        sink: Option<&ProgressSink>,
    ) -> Result<SmudgeReport, GitError> {
        let mut report = SmudgeReport::default();
        let head = match self.repo.head() {
            Ok(head) => head.peel_to_tree()?,
            Err(e) if e.code() == git2::ErrorCode::UnbornBranch => return Ok(report),
            Err(e) => return Err(e.into()),
        };
        // (path, blob id, pointer) of each attachment that holds its pointer.
        let mut waiting: Vec<(String, Oid, Pointer)> = Vec::new();
        let mut error = None;
        head.walk(git2::TreeWalkMode::PreOrder, |dir, entry| {
            if entry.kind() != Some(git2::ObjectType::Blob) {
                return git2::TreeWalkResult::Ok;
            }
            let rel = format!("{dir}{}", entry.name().unwrap_or_default());
            match self.holds_pointer(&rel, entry.id()) {
                Ok(Some(pointer)) => waiting.push((rel, entry.id(), pointer)),
                Ok(None) => {}
                Err(e) => {
                    error = Some(e);
                    return git2::TreeWalkResult::Abort;
                }
            }
            git2::TreeWalkResult::Ok
        })?;
        if let Some(e) = error {
            return Err(e);
        }
        if waiting.is_empty() {
            return Ok(report);
        }

        let git_dir = self.repo.path().to_path_buf();
        let mut missing: Vec<Pointer> = Vec::new();
        for (_, _, pointer) in &waiting {
            if !lfs::object_path(&git_dir, &pointer.oid).is_file() && !missing.contains(pointer) {
                missing.push(pointer.clone());
            }
        }
        let mut failed: HashSet<String> = HashSet::new();
        if !missing.is_empty() {
            let total = missing.len() as u64;
            let sizes: HashMap<&str, u64> = missing.iter().map(|p| (p.oid.as_str(), p.size)).collect();
            let downloading = |done: u64, bytes: u64| CloneProgress {
                stage: CloneStage::Downloading,
                done,
                total: Some(total),
                bytes: Some(bytes),
            };
            progress::report(sink, downloading(0, 0));
            let mut seen: HashSet<String> = HashSet::new();
            let mut bytes = 0;
            let mut each = |oid: &str| {
                if let Some(size) = sizes.get(oid)
                    && seen.insert(oid.to_string())
                {
                    if lfs::object_path(&git_dir, oid).is_file() {
                        bytes += size;
                    }
                    progress::report(sink, downloading(seen.len() as u64, bytes));
                }
            };
            let outcome = match self.lfs_endpoint(Operation::Download) {
                Ok(Some(endpoint)) => Transfer::new(endpoint, auth.cloned()).download_each(&git_dir, &missing, &mut each),
                Ok(None) => Err(GitError::Other("the vault has no remote to download attachments from".to_string())),
                Err(e) => Err(e),
            };
            match outcome {
                Ok(failures) => {
                    if let Some(first) = failures.first() {
                        report.error = Some(first.reason.clone());
                    }
                    failed.extend(failures.into_iter().map(|f| f.oid));
                }
                Err(e) => {
                    report.error = Some(e.to_string());
                    failed.extend(missing.iter().map(|p| p.oid.clone()));
                }
            }
        }

        let mut index = self.repo.index()?;
        let mut index_changed = false;
        for (rel, blob, pointer) in waiting {
            if failed.contains(&pointer.oid) {
                report.not_downloaded.push(rel);
                continue;
            }
            let was_missing = missing.contains(&pointer);
            let stored = lfs::object_path(&git_dir, &pointer.oid);
            if !stored.is_file() {
                // The server answered as if it gave it, or the store lost it.
                report.error.get_or_insert_with(|| "its bytes are not in the local LFS store".to_string());
                report.not_downloaded.push(rel);
                continue;
            }
            let file = self.root.join(&rel);
            // Replace the file only while it still holds the pointer: the
            // download can take long, and a write that landed meanwhile (a
            // person or an agent replaced the attachment) must stay.
            let replaced = crate::fsio::copy_atomic_if(&stored, &file, || {
                self.holds_pointer(&rel, blob)
                    .map(|p| p.as_ref() == Some(&pointer))
                    .map_err(|e| std::io::Error::other(e.to_string()))
            })
            .map_err(|e| GitError::Other(format!("cannot write {}: {e}", file.display())))?;
            if replaced.is_none() {
                continue;
            }
            // The index keeps the pointer blob with the file's stat data, as
            // git-lfs leaves it, so the file reads as unchanged.
            if let Some(entry) = index.get_path(Path::new(&rel), 0)
                && entry.id == blob
            {
                let meta = std::fs::metadata(&file)
                    .map_err(|e| GitError::Other(format!("cannot read {}: {e}", file.display())))?;
                let mut updated = stat_entry(&rel, &meta);
                updated.id = blob;
                updated.mode = entry.mode;
                index.add(&updated)?;
                index_changed = true;
            }
            if was_missing { report.downloaded.push(rel) } else { report.restored.push(rel) }
        }
        if index_changed {
            index.write()?;
        }
        Ok(report)
    }

    /// The pointer of the attachment `rel` (blob `blob` in HEAD) when its
    /// working-tree file holds exactly that pointer, i.e. still needs its
    /// bytes. Only paths git-lfs would smudge (`filter=lfs`) count.
    fn holds_pointer(&self, rel: &str, blob: Oid) -> Result<Option<Pointer>, GitError> {
        let (size, _) = self.repo.odb()?.read_header(blob)?;
        if size > 1024 {
            return Ok(None);
        }
        let attr = self.repo.get_attr(Path::new(rel), "filter", git2::AttrCheckFlags::FILE_THEN_INDEX)?;
        if attr != Some("lfs") {
            return Ok(None);
        }
        let Some(pointer) = Pointer::parse(self.repo.find_blob(blob)?.content()) else { return Ok(None) };
        let file = self.root.join(rel);
        let on_disk = match std::fs::metadata(&file) {
            Ok(meta) if meta.is_file() && meta.len() <= 1024 => std::fs::read(&file).ok().and_then(|b| Pointer::parse(&b)),
            _ => None,
        };
        Ok((on_disk.as_ref() == Some(&pointer)).then_some(pointer))
    }
}
