//! Names, folders and paths of vaults, as the dialogs show and check them.

use cerbo_core::vault_folder;
use cerbo_ui::widgets::Check;
use std::path::{Path, PathBuf};

pub const SUFFIX_PROBLEM: &str = "The folder name must end in .cerbo.";

/// A path in two parts, so that the last segment stays whole when there is no
/// room for all of it.
pub fn split_path(path: &str) -> (&str, &str) {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(cut) => trimmed.split_at(cut),
        None => ("", path),
    }
}

/// `<slug>.cerbo`; none for a name without a letter or a digit.
pub fn folder_of(name: &str) -> Option<String> {
    vault_folder::folder_name(name).ok()
}

/// What stands in the way of a new vault. The folder may be empty.
pub fn new_vault_check(name: &str, folder: &str) -> Check {
    if name.trim().is_empty() {
        return Check::Missing;
    }
    if folder_of(name).is_none() {
        return Check::Wrong("The name needs a letter or a digit.".into());
    }
    folder_check(folder)
}

pub fn folder_check(folder: &str) -> Check {
    match typed_path(folder) {
        Some(path) if !vault_folder::has_suffix(&path) => Check::Wrong(SUFFIX_PROBLEM.into()),
        _ => Check::Fine,
    }
}

/// The path typed into a field, `~` included; none when it is blank.
pub fn typed_path(text: &str) -> Option<PathBuf> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let home = gtk::glib::home_dir();
    Some(match text.strip_prefix('~') {
        Some("") => home,
        Some(rest) if rest.starts_with('/') => home.join(&rest[1..]),
        _ => text.into(),
    })
}

/// Where a vault goes when no folder is given.
pub fn storage_hint(storage: Option<&Path>, folder: Option<&str>) -> String {
    let place = storage.map_or_else(|| "Cerbo’s vault storage".into(), |s| s.display().to_string());
    match folder {
        Some(folder) => format!("Leave empty to keep the vault in {place}, as {folder}"),
        None => format!("Leave empty to keep the vault in {place}"),
    }
}

/// The name of a vault added by its folder: the folder's, unchanged.
pub fn added_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// "137 pages", "1 page".
pub fn count(n: usize, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_a_path_before_its_last_segment() {
        assert_eq!(split_path("/home/user/notes/work"), ("/home/user/notes", "/work"));
        assert_eq!(split_path("/home/user/notes/"), ("/home/user", "/notes"));
        assert_eq!(split_path("/notes"), ("", "/notes"));
        assert_eq!(split_path("/"), ("", "/"));
        let (a, b) = (split_path("/home/user/Notes"), split_path("/mnt/backup/137/Notes"));
        assert!(a.1 == b.1 && a.0 != b.0);
        let long = "/home/user/very/long/path/to/the/vault/folder";
        let (head, tail) = split_path(long);
        assert_eq!(format!("{head}{tail}"), long);
    }

    #[test]
    fn checks_a_new_vault() {
        assert_eq!(new_vault_check("  ", ""), Check::Missing);
        assert!(matches!(new_vault_check("???", ""), Check::Wrong(t) if t.contains("letter or a digit")));
        assert_eq!(new_vault_check("Braindump", "  "), Check::Fine);
        assert_eq!(new_vault_check("Braindump", "/home/ann/braindump"), Check::Wrong(SUFFIX_PROBLEM.into()));
        assert_eq!(new_vault_check("Braindump", " /home/ann/braindump.cerbo/ "), Check::Fine);
        assert_eq!(folder_check("/home/ann/.cerbo"), Check::Wrong(SUFFIX_PROBLEM.into()));
    }

    #[test]
    fn names_the_folder_of_a_vault() {
        assert_eq!(folder_of("My Notes").as_deref(), Some("my-notes.cerbo"));
        assert_eq!(folder_of("Мои заметки").as_deref(), Some("мои-заметки.cerbo"));
        assert_eq!(folder_of(""), None);
        let storage = Path::new("/data/vaults");
        assert_eq!(
            storage_hint(Some(storage), Some("notes.cerbo")),
            "Leave empty to keep the vault in /data/vaults, as notes.cerbo"
        );
        assert_eq!(added_name(Path::new("/home/ann/notes.cerbo")), "notes.cerbo");
    }

    #[test]
    fn reads_a_typed_path() {
        assert_eq!(typed_path("  "), None);
        assert_eq!(typed_path(" /a/b.cerbo "), Some("/a/b.cerbo".into()));
        assert_eq!(typed_path("~/b.cerbo"), Some(gtk::glib::home_dir().join("b.cerbo")));
        assert_eq!(typed_path("~b"), Some("~b".into()));
    }

    #[test]
    fn counts() {
        assert_eq!((count(1, "page").as_str(), count(137, "page").as_str()), ("1 page", "137 pages"));
    }
}
