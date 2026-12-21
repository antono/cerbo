//! Enabling git on a vault (`cerbo git init`) and fetching a vault that is an
//! uninitialised submodule.

use super::{GitError, GitState, OtherFile, RepoKind, VaultRepo, DEFAULT_BRANCH, REMOTE};
use crate::layout;
use git2::{Repository, RepositoryInitOptions, Signature};
use std::path::Path;

/// The subject of the first commit when git is enabled.
pub const INIT_SUBJECT: &str = "Enable git for the vault";

/// What `cerbo git init` did.
#[derive(Debug, Clone, serde::Serialize)]
pub struct InitReport {
    /// The branch the repository is on.
    pub branch: String,
    /// The first commit.
    pub commit: String,
    /// Whether `origin` was set.
    pub remote: bool,
    /// Whether `.gitattributes` was written or extended.
    pub gitattributes_written: bool,
    /// Files at the vault root that are not vault data and were left out.
    pub other_files: Vec<OtherFile>,
}

/// Cerbo's `.gitattributes` rules (spec `vault-git-lfs`): every file in an
/// object folder goes to LFS except Cerbo's text files, and the Turtle files
/// are merged triple by triple. Later lines win, so the exceptions follow the
/// LFS rules.
pub fn attributes_section() -> String {
    let mut lines = vec!["# Cerbo: attachments in Git LFS, Turtle files merged by triples".to_string()];
    lines.extend(attribute_rules(&layout::VAULT_DATA_DIRS));
    lines.join("\n") + "\n"
}

/// The LFS and merge rules for object folders under each of `dirs`.
pub(super) fn attribute_rules(dirs: &[&str]) -> Vec<String> {
    let mut lines = Vec::new();
    for dir in dirs {
        lines.push(format!("{dir}/** filter=lfs diff=lfs merge=lfs -text"));
    }
    for dir in dirs {
        // A canvas's board is text too (spec `canvas-object`, "Canvas files in git").
        for text in [layout::PAGE_FILE, layout::VIEW_FILE, layout::CANVAS_FILE] {
            lines.push(format!("{dir}/*/{text} !filter !diff !merge !text"));
        }
        for ttl in [layout::META_FILE, layout::ANNOTATIONS_FILE] {
            lines.push(format!("{dir}/*/{ttl} !filter !diff !text merge=cerbo-ttl"));
        }
        // A database's own files (spec `database-editing`, "Database files in git").
        lines.push(format!("{dir}/*/{} !filter !diff !merge !text", crate::database::SCHEMA_FILE));
        lines.push(format!("{dir}/*/{}/*.csv !filter !diff !merge !text", crate::database::TABLES_DIR));
    }
    lines
}

/// Make sure `<root>/.gitattributes` holds Cerbo's rules. The user's lines
/// are kept exactly as they are: the section is appended, and a file that
/// already has every rule is not written at all. Returns whether it wrote.
pub fn ensure_gitattributes(root: &Path) -> Result<bool, GitError> {
    let path = layout::gitattributes_file(root);
    let existing = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(GitError::Other(format!("cannot read {}: {e}", path.display()))),
    };
    let section = attributes_section();
    let present: std::collections::HashSet<&[u8]> =
        existing.split(|b| *b == b'\n').map(|l| l.trim_ascii()).collect();
    let rules: Vec<&str> = section.lines().filter(|l| !l.starts_with('#')).collect();
    let missing: Vec<&str> = rules.iter().copied().filter(|rule| !present.contains(rule.as_bytes())).collect();
    if missing.is_empty() {
        return Ok(false);
    }
    // A file that has some of the rules gets only the missing ones, after
    // the rest (later lines win), never a second copy of the section.
    let added = if missing.len() == rules.len() {
        section
    } else {
        std::iter::once("# Cerbo: rules added by a newer version").chain(missing).collect::<Vec<_>>().join("\n") + "\n"
    };
    let mut content = existing.clone();
    if !content.is_empty() {
        if !content.ends_with(b"\n") {
            content.push(b'\n');
        }
        content.push(b'\n');
    }
    content.extend_from_slice(added.as_bytes());
    crate::fsio::write_atomic(&path, &content).map_err(|e| GitError::Other(format!("cannot write {}: {e}", path.display())))?;
    Ok(true)
}

/// Enable git on the vault at `root` (spec "Enable git on an existing vault"):
/// create the repository at the vault root on `main`, set `origin` to
/// `remote` when given, make sure `.gitignore` (`/cerbo/`) and
/// `.gitattributes` hold Cerbo's rules, and commit the vault data with
/// `Cerbo-Trigger: init`. Files that are not vault data stay out of the
/// commit and are listed in the report.
///
/// Refused with nothing changed when the vault is already git-backed, when a
/// repository around it tracks its files, or when the remote URL cannot be
/// used. The caller resolves `author` first ([`super::default_identity`]), so
/// a missing identity also changes nothing.
pub fn init(root: &Path, remote: Option<&str>, author: &Signature<'_>) -> Result<InitReport, GitError> {
    layout::require_vault(root).map_err(GitError::NotAVault)?;
    match super::detect(root)? {
        GitState::NotGit => {}
        GitState::Backed(_) => return Err(GitError::AlreadyGitBacked(root.to_path_buf())),
        other => return Err(super::not_backed(root, other)),
    }
    if let Some(url) = remote {
        super::check_remote_url(url)?;
    }

    // Every root file is new to the repository; those present now (and the
    // two written below) are what the first commit creates.
    let gitattributes_written = ensure_gitattributes(root)?;
    crate::vault::ensure_gitignore(root).map_err(GitError::Other)?;

    let mut opts = RepositoryInitOptions::new();
    opts.no_reinit(true).mkdir(false).mkpath(false).initial_head(DEFAULT_BRANCH);
    let repo = Repository::init_opts(root, &opts)?;
    // From here on a failure removes the new repository again, so a retry
    // does not find a half-made one and refuse as "already git-backed".
    let finish = || -> Result<InitReport, GitError> {
        if let Some(url) = remote {
            repo.remote(REMOTE, url.trim())?;
        }
        let kind = match super::detect(root)? {
            GitState::Backed(kind) => kind,
            _ => RepoKind::Plain,
        };
        let vault = VaultRepo { repo: Repository::open(root)?, root: root.to_path_buf(), kind, head: super::HeadState::Unborn(DEFAULT_BRANCH.to_string()) };
        // Every object and root file is new: the message lists each one, so
        // `git log --grep=<uuid>` finds the commit that brought it in.
        let status = vault.status()?;
        let message = super::Message::init(&status.objects, &status.files).render();
        let commit = vault
            .commit_vault_data(&message, author)?
            .ok_or_else(|| GitError::Other("the vault has no data to commit".to_string()))?;
        Ok(InitReport {
            branch: DEFAULT_BRANCH.to_string(),
            commit: commit.to_string(),
            remote: remote.is_some(),
            gitattributes_written,
            other_files: vault.other_files()?,
        })
    };
    match finish() {
        Ok(report) => Ok(report),
        Err(e) => {
            let _ = std::fs::remove_dir_all(repo.path());
            Err(e)
        }
    }
}

/// The outer project and submodule name of `root` when it is a registered
/// but uninitialised submodule with an empty (or missing) folder; the error
/// to give otherwise.
fn waiting_submodule(root: &Path) -> Result<(std::path::PathBuf, String), GitError> {
    let (outer, name) = match super::detect(root)? {
        GitState::UninitialisedSubmodule { outer, name } => (outer, name),
        GitState::Backed(_) => return Err(GitError::AlreadyGitBacked(root.to_path_buf())),
        _ => {
            return Err(GitError::Other(format!(
                "{} is not a submodule waiting to be fetched",
                root.display()
            )));
        }
    };
    if root.exists() {
        let mut entries =
            std::fs::read_dir(root).map_err(|e| GitError::Other(format!("cannot read {}: {e}", root.display())))?;
        if entries.next().is_some() {
            return Err(GitError::Other(format!(
                "cannot fetch the submodule into {}: the folder is not empty",
                root.display()
            )));
        }
    }
    Ok((outer, name))
}

/// Fetch the vault at `root` when it is a registered but uninitialised
/// submodule of a code project (spec "Uninitialised submodule"): initialise
/// and check out only that submodule, then open it (attaching its detached
/// HEAD to the vault branch where possible). The outer project's index, HEAD
/// and working tree are not changed; like `git submodule update --init
/// <path>`, its config records the submodule and its `.git/modules/` gains
/// the submodule's git directory.
pub fn init_submodule(
    root: &Path,
    options: Option<&mut git2::SubmoduleUpdateOptions<'_>>,
) -> Result<VaultRepo, GitError> {
    let (outer, name) = waiting_submodule(root)?;
    let outer_repo = Repository::open(&outer)?;
    let mut submodule = outer_repo.find_submodule(&name)?;
    submodule.update(true, options)?;
    super::open(root)
}

/// The URL the uninitialised submodule at `root` is fetched from: the outer
/// project's `.gitmodules` URL, a relative one (`../notes.git`) resolved
/// against the project's own remote as git and libgit2 resolve it. For
/// choosing credentials; never shown with any user info in it.
pub fn submodule_url(root: &Path) -> Result<Option<String>, GitError> {
    let (outer, name) = waiting_submodule(root)?;
    let outer_repo = Repository::open(&outer)?;
    resolved_submodule_url(&outer_repo, &name)
}

/// The submodule `name`'s URL with a `./` or `../` URL resolved against the
/// outer repository's default remote (the remote of the branch HEAD is on,
/// else `origin`), or against its working tree when it has no remote — the
/// URL libgit2 then fetches from (`git_submodule_resolve_url`).
fn resolved_submodule_url(outer_repo: &Repository, name: &str) -> Result<Option<String>, GitError> {
    let Some(url) = outer_repo.find_submodule(name)?.url()?.map(str::to_string) else {
        return Ok(None);
    };
    if !(url.starts_with("./") || url.starts_with("../")) {
        return Ok(Some(url));
    }
    let base = default_remote_url(outer_repo)
        .or_else(|| outer_repo.workdir().map(|w| w.to_string_lossy().into_owned()));
    Ok(Some(match base {
        Some(base) => apply_relative(&base, &url),
        None => url,
    }))
}

/// The URL of the outer repository's default remote.
fn default_remote_url(repo: &Repository) -> Option<String> {
    let config = repo.config().ok()?;
    let branch_remote = repo
        .head()
        .ok()
        .filter(|head| head.is_branch())
        .and_then(|head| head.shorthand().ok().map(str::to_string))
        .and_then(|branch| config.get_string(&format!("branch.{branch}.remote")).ok());
    let remote = branch_remote.unwrap_or_else(|| "origin".to_string());
    let found = repo.find_remote(&remote).ok()?;
    found.url().ok().map(str::to_string)
}

/// `relative` (starting with `./` or `../`) applied to `base` as to a
/// directory: `https://forge/org/project.git` and `../notes.git` give
/// `https://forge/org/notes.git`. Never climbs above the URL's host.
fn apply_relative(base: &str, relative: &str) -> String {
    let base = base.trim_end_matches('/');
    // The part a `..` may not remove: `scheme://host`, or nothing.
    let (prefix, path) = match base.find("://") {
        Some(i) => {
            let after = i + 3;
            match base[after..].find('/') {
                Some(j) => (&base[..after + j], &base[after + j..]),
                None => (base, ""),
            }
        }
        None => ("", base),
    };
    let absolute = path.starts_with('/');
    let mut segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    let joined = segments.join("/");
    if !prefix.is_empty() || absolute {
        format!("{prefix}/{joined}")
    } else {
        joined
    }
}

/// What [`fetch_submodule`] did.
#[derive(Debug)]
pub struct SubmoduleFetch {
    /// The vault's repository, now checked out.
    pub vault: VaultRepo,
    /// The attachments' LFS objects: what was downloaded and what was not.
    pub lfs: super::SmudgeReport,
}

/// [`init_submodule`] with the credentials `creds` has for the submodule's
/// host (asking, when `creds` has a prompt and the server wants others),
/// then the attachments' bytes from the vault's LFS server, as a clone gets
/// them (spec "Uninitialised submodule": the desktop app and cerboid offer
/// this fetch when such a vault is opened). An attachment whose bytes
/// cannot be downloaded keeps its pointer and is listed as not downloaded.
/// A fetch that fails leaves the folder empty again, so it can be retried.
pub fn fetch_submodule(root: &Path, creds: &mut super::Credentials) -> Result<SubmoduleFetch, GitError> {
    use super::credentials::{key_for_url, Access, AuthTracker};
    let (outer, name) = waiting_submodule(root)?;
    let outer_repo = Repository::open(&outer)?;
    // Credentials go by the URL libgit2 fetches from: a relative
    // `.gitmodules` URL resolved against the project's remote.
    let url = resolved_submodule_url(&outer_repo, &name)?;
    // The submodule's git directory, from the outer repository's own git
    // directory (it may itself be a submodule's).
    let modules = outer_repo.path().join("modules").join(&name);
    let had_modules = modules.exists();
    let attempt = |auth: Option<&super::BasicAuth>| -> Result<VaultRepo, GitError> {
        let allowed = url.as_deref().and_then(key_for_url);
        let tracker = AuthTracker::for_url(url.as_deref());
        let mut callbacks = git2::RemoteCallbacks::new();
        tracker.install(&mut callbacks, auth, allowed.as_deref());
        let mut fetch = git2::FetchOptions::new();
        fetch.remote_callbacks(callbacks);
        let mut options = git2::SubmoduleUpdateOptions::new();
        options.fetch(fetch);
        let updated = outer_repo.find_submodule(&name).and_then(|mut sub| sub.update(true, Some(&mut options)));
        drop(options);
        if let Err(e) = updated {
            // Leave the folder as it was (empty), and no half-made git
            // directory, so the next attempt starts afresh.
            if let Ok(entries) = std::fs::read_dir(root) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let _ = if path.is_dir() && !path.is_symlink() {
                        std::fs::remove_dir_all(&path)
                    } else {
                        std::fs::remove_file(&path)
                    };
                }
            }
            if !had_modules {
                let _ = std::fs::remove_dir_all(&modules);
            }
            return Err(tracker.error(e));
        }
        super::open(root)
    };
    let vault = match url.as_deref() {
        Some(url) => creds.run(url, Access::Read, attempt)?,
        None => attempt(None)?,
    };
    let lfs = vault.smudge_with(creds)?;
    Ok(SubmoduleFetch { vault, lfs })
}

#[cfg(test)]
mod tests {
    use super::apply_relative;

    #[test]
    fn relative_submodule_urls_resolve_against_the_remote_like_git() {
        assert_eq!(apply_relative("https://forge.example/org/project.git", "../notes.git"), "https://forge.example/org/notes.git");
        assert_eq!(apply_relative("https://forge.example/org/project.git/", "../notes.git"), "https://forge.example/org/notes.git");
        assert_eq!(apply_relative("https://forge.example/org/project", "./notes"), "https://forge.example/org/project/notes");
        assert_eq!(apply_relative("https://forge.example/org/project.git", "../../other/notes.git"), "https://forge.example/other/notes.git");
        // Never above the host.
        assert_eq!(apply_relative("https://forge.example/project.git", "../../../notes.git"), "https://forge.example/notes.git");
        assert_eq!(apply_relative("/srv/git/project.git", "../notes.git"), "/srv/git/notes.git");
    }
}
