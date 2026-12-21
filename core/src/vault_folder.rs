//! The name of a vault's folder (spec `vault-folder-name`): every vault
//! folder is `<slug>.cerbo`, and its git repository on a forge
//! `<slug>.cerbo.git`, so a plain clone lands in a folder Cerbo accepts.
//!
//! ```text
//! "My Notes"                                  ──►  my-notes.cerbo
//! https://forge.example/a/braindump.cerbo.git ──►  braindump.cerbo
//! https://forge.example/a/braindump.git       ──►  braindump.cerbo  (+ warning)
//! ```
//!
//! A vault inside another git repository (a submodule, a nested repository,
//! or a folder an outer repository tracks) is exempt: renaming its folder
//! would change the outer repository, which Cerbo never touches.

use std::path::{Path, PathBuf};

/// The suffix of every vault folder.
pub const SUFFIX: &str = ".cerbo";

/// The slug of a vault name: lowercase, every run of characters that are not
/// letters or digits (of any script) becomes one `-`, with no `-` at either
/// end. A name that leaves nothing is refused.
pub fn slug(name: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut dash = false;
    for c in name.chars() {
        if c.is_alphanumeric() {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.extend(c.to_lowercase());
        } else {
            dash = true;
        }
    }
    if out.is_empty() {
        return Err(format!("the vault name {name:?} has no letters or digits to name its folder with"));
    }
    Ok(out)
}

/// `<slug of name>.cerbo`.
pub fn folder_name(name: &str) -> Result<String, String> {
    Ok(format!("{}{SUFFIX}", slug(name)?))
}

/// Whether the folder `path` is named `<something>.cerbo`.
pub fn has_suffix(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_suffix(SUFFIX))
        .is_some_and(|stem| !stem.is_empty())
}

/// The folder name without `.cerbo`, if it has the suffix.
pub fn stem(path: &Path) -> Option<&str> {
    path.file_name()?.to_str()?.strip_suffix(SUFFIX).filter(|s| !s.is_empty())
}

/// The first free folder for `slug` in `dir`: `<slug>.cerbo`, else
/// `<slug>-2.cerbo`, `<slug>-3.cerbo`, … (spec `vault-storage`, "Vault
/// folder in storage"). A folder counts as taken when anything exists there.
pub fn free_folder(dir: &Path, slug: &str) -> PathBuf {
    let first = dir.join(format!("{slug}{SUFFIX}"));
    if first.symlink_metadata().is_err() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("{slug}-{n}{SUFFIX}")))
        .find(|p| p.symlink_metadata().is_err())
        .expect("an unbounded range always finds a free name")
}

/// Where the vault folder `path` should be: next to it, named after `name`
/// (its registry name) when given, else after the folder's own name.
pub fn suggested_path(path: &Path, name: Option<&str>) -> Result<PathBuf, String> {
    let parent = path.parent().ok_or_else(|| format!("{} has no parent folder", path.display()))?;
    let base = match name {
        Some(name) => name.to_string(),
        None => path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| format!("{} has no folder name", path.display()))?,
    };
    Ok(parent.join(folder_name(&base)?))
}

/// Whether the vault at `root` is inside another git repository, and so
/// exempt from the suffix rule. A repository that cannot be read counts as
/// not exempt: the suffix rule then applies.
pub fn is_exempt(root: &Path) -> bool {
    crate::vault_move::outer_repository(root).ok().flatten().is_some()
}

/// Refuse the vault folder `root` when it lacks the `.cerbo` suffix and is
/// not exempt; the error names the folder it should get and the command that
/// renames it. `name` is its registry name, when it has one.
pub fn require(root: &Path, name: Option<&str>) -> Result<(), String> {
    if has_suffix(root) || is_exempt(root) {
        return Ok(());
    }
    Err(missing_suffix_message(root, name))
}

/// The error for a vault folder without the suffix.
pub fn missing_suffix_message(root: &Path, name: Option<&str>) -> String {
    match suggested_path(root, name) {
        Ok(to) => format!(
            "the vault folder {} must end in {SUFFIX}; rename it with `cerbo vault move {} {}`",
            root.display(),
            shell_quote(root),
            shell_quote(&to)
        ),
        Err(_) => format!("the vault folder {} must end in {SUFFIX}", root.display()),
    }
}

fn shell_quote(path: &Path) -> String {
    let s = path.to_string_lossy();
    if s.chars().all(|c| c.is_alphanumeric() || "/._-~+".contains(c)) {
        s.into_owned()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// The last path segment of a clone URL, without `.git` (and query or
/// fragment); also for scp-like `git@host:x.git` and local paths.
fn url_segment(url: &str) -> &str {
    let url = url.trim();
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let path = path.trim_end_matches(['/', '\\']);
    let segment = path.rsplit(['/', '\\', ':']).next().unwrap_or_default();
    segment.strip_suffix(".git").unwrap_or(segment).trim()
}

/// The vault name a clone of `url` gets by default: the URL's last segment
/// without `.git` and `.cerbo` (`…/braindump.cerbo.git` → `braindump`), or
/// `Vault` when there is none.
pub fn name_from_url(url: &str) -> String {
    let segment = url_segment(url);
    let name = segment.strip_suffix(SUFFIX).unwrap_or(segment).trim();
    if name.is_empty() { "Vault".to_string() } else { name.to_string() }
}

/// The slug of the folder a clone of `url` goes into (spec
/// `vault-folder-name`, "Folder name of a clone").
pub fn slug_from_url(url: &str) -> Result<String, String> {
    slug(&name_from_url(url))
}

/// Whether `url` follows the convention: its last segment ends in
/// `.cerbo.git` or `.cerbo`. A clone of any other URL warns.
pub fn url_follows_convention(url: &str) -> bool {
    let segment = url_segment(url);
    segment.strip_suffix(SUFFIX).is_some_and(|s| !s.is_empty())
}

/// The warning a clone of `url` prints when the URL does not follow the
/// convention, or `None`.
pub fn url_warning(url: &str) -> Option<String> {
    if url_follows_convention(url) {
        return None;
    }
    let slug = slug_from_url(url).ok()?;
    Some(format!(
        "the repository is not named like a Cerbo vault; rename it to {slug}{SUFFIX}.git so a plain `git clone` gives the folder {slug}{SUFFIX}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn slugs() {
        assert_eq!(slug("My Notes").unwrap(), "my-notes");
        assert_eq!(slug("  Second -- Brain!! ").unwrap(), "second-brain");
        assert_eq!(slug("Мои заметки").unwrap(), "мои-заметки");
        assert_eq!(slug("笔记 137").unwrap(), "笔记-137");
        assert_eq!(slug("notes.cerbo").unwrap(), "notes-cerbo");
        assert!(slug("!!!").is_err());
        assert!(slug("").is_err());
        assert_eq!(folder_name("My Notes").unwrap(), "my-notes.cerbo");
    }

    #[test]
    fn suffix() {
        assert!(has_suffix(Path::new("/a/notes.cerbo")));
        assert!(!has_suffix(Path::new("/a/notes")));
        assert!(!has_suffix(Path::new("/a/.cerbo")));
        assert_eq!(stem(Path::new("/a/my-notes.cerbo")), Some("my-notes"));
    }

    #[test]
    fn free_folders() {
        let tmp = TempDir::new().unwrap();
        assert_eq!(free_folder(tmp.path(), "notes"), tmp.path().join("notes.cerbo"));
        std::fs::create_dir(tmp.path().join("notes.cerbo")).unwrap();
        assert_eq!(free_folder(tmp.path(), "notes"), tmp.path().join("notes-2.cerbo"));
        std::fs::write(tmp.path().join("notes-2.cerbo"), "").unwrap();
        assert_eq!(free_folder(tmp.path(), "notes"), tmp.path().join("notes-3.cerbo"));
    }

    #[test]
    fn urls() {
        assert_eq!(name_from_url("https://forge.example/antono/braindump.cerbo.git"), "braindump");
        assert_eq!(name_from_url("https://forge.example/antono/braindump.git"), "braindump");
        assert_eq!(name_from_url("git@host:braindump.cerbo.git"), "braindump");
        assert_eq!(name_from_url("/srv/git/My Notes.cerbo/"), "My Notes");
        assert_eq!(name_from_url("https://forge.example/"), "forge.example");
        assert_eq!(slug_from_url("/srv/git/My Notes.cerbo/").unwrap(), "my-notes");
        assert!(url_follows_convention("https://forge.example/a/braindump.cerbo.git"));
        assert!(url_follows_convention("/srv/braindump.cerbo"));
        assert!(!url_follows_convention("https://forge.example/a/braindump.git"));
        assert!(url_warning("https://forge.example/a/braindump.git").unwrap().contains("braindump.cerbo.git"));
        assert!(url_warning("https://forge.example/a/braindump.cerbo.git").is_none());
    }

    #[test]
    fn require_names_the_new_folder() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("My Notes");
        std::fs::create_dir(&root).unwrap();
        let err = require(&root, None).unwrap_err();
        assert!(err.contains("must end in .cerbo"), "{err}");
        assert!(err.contains("my-notes.cerbo"), "{err}");
        let ok = tmp.path().join("my-notes.cerbo");
        std::fs::create_dir(&ok).unwrap();
        require(&ok, None).unwrap();
    }
}
