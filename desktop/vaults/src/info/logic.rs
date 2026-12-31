//! Turns the numbers of a vault into what Vault Info shows.

use cerbo_core::object::ObjectType;
use cerbo_core::vault_stats::{DiskUsage, GitSummary, RemoteInfo, VaultStats};
use cerbo_ui::widgets::{Hue, SizePart};
use std::collections::BTreeMap;

/// "0 B", "137 B", "1.3 KB", "137 MB": 1024-based, as file managers do.
pub fn size_text(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let (mut value, mut unit) = (bytes as f64 / 1024.0, 0);
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value < 10.0 { format!("{value:.1} {}", units[unit]) } else { format!("{} {}", value.round(), units[unit]) }
}

/// The parts of the size bar in a fixed order, empty ones left out. They add
/// up to more than `disk.total` for a submodule, whose git folder is outside
/// the vault but still takes room.
pub fn size_parts(disk: &DiskUsage, git: Option<&GitSummary>) -> Vec<SizePart> {
    let lfs = if git.is_some() { disk.lfs.min(disk.git) } else { 0 };
    let history = if git.is_some() { disk.git - lfs } else { 0 };
    let inside = if git.is_some_and(|g| !g.submodule) { disk.git } else { 0 };
    let other = disk.total.saturating_sub(disk.objects + disk.trash + inside);
    [
        ("pages", "Page text", disk.pages, Hue::Blue),
        ("metadata", "Metadata", disk.metadata, Hue::Teal),
        ("structured", "Databases & views", disk.structured, Hue::Green),
        ("attachments", "Attachments", disk.attachments, Hue::Orange),
        ("trash", "Trash", disk.trash, Hue::Red),
        ("git", "Git history", history, Hue::Purple),
        ("lfs", "Git LFS", lfs, Hue::Pink),
        ("other", "Other", other, Hue::Faint),
    ]
    .into_iter()
    .filter(|(_, _, bytes, _)| *bytes > 0)
    .map(|(id, label, bytes, hue)| SizePart::new(id, label, bytes, size_text(bytes), hue))
    .collect()
}

/// Object counts by plural name, in the order of the type table; types this
/// version does not know come last.
pub fn type_rows(by_type: &BTreeMap<String, usize>) -> Vec<(String, usize)> {
    let known = ObjectType::table();
    let mut rows: Vec<(String, usize)> =
        known.iter().filter_map(|t| Some((t.plural.to_string(), *by_type.get(t.object_type.as_str())?))).collect();
    rows.extend(
        by_type
            .iter()
            .filter(|(name, _)| !known.iter().any(|t| t.object_type.as_str() == name.as_str()))
            .map(|(n, c)| (n.clone(), *c)),
    );
    rows.retain(|(_, count)| *count > 0);
    rows
}

pub fn date_text(iso: &str) -> &str {
    let is_date = iso.len() >= 10
        && iso.bytes().take(10).enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    if is_date { &iso[..10] } else { iso }
}

/// The step of setting up git that Vault Info offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setup {
    Enable,
    AddRemote,
    ChangeRemote,
}

impl Setup {
    pub fn of(stats: &VaultStats) -> Self {
        match &stats.git {
            None => Setup::Enable,
            Some(git) if origin(git).is_some() => Setup::ChangeRemote,
            Some(_) => Setup::AddRemote,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Setup::Enable => "Enable Git",
            Setup::AddRemote => "Add Remote",
            Setup::ChangeRemote => "Change Remote",
        }
    }

    pub fn verb(self) -> &'static str {
        match self {
            Setup::Enable => "_Enable",
            Setup::AddRemote => "_Add",
            Setup::ChangeRemote => "_Change",
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Setup::Enable => {
                "Makes a git repository in the vault folder and commits the vault. With a URL, the vault syncs with \
                 it right away."
            }
            _ => {
                "An https URL without a user name or token (Cerbo asks for credentials when the remote needs them), \
                 or an SSH URL that signs in with your SSH key. The vault syncs right away."
            }
        }
    }
}

pub fn origin(git: &GitSummary) -> Option<&RemoteInfo> {
    git.remotes.iter().find(|r| r.name == "origin")
}

/// "2 to push, 3 to pull"; none when there is neither.
pub fn ahead_text(ahead: usize, behind: usize) -> Option<String> {
    let parts: Vec<String> = [(ahead, "to push"), (behind, "to pull")]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{n} {what}"))
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KB: u64 = 1024;

    fn git(remotes: &[(&str, &str)]) -> GitSummary {
        GitSummary {
            branch: Some("main".into()),
            remotes: remotes.iter().map(|(n, u)| RemoteInfo { name: (*n).into(), url: (*u).into() }).collect(),
            commit_count: 137,
            first_commit: None,
            last_commit: None,
            git_dir: "/v/.git".into(),
            submodule: false,
        }
    }

    fn disk() -> DiskUsage {
        DiskUsage {
            total: 20_000 * KB,
            objects: 10_237 * KB,
            trash: 0,
            git: 9_000 * KB,
            files: 137,
            pages: 137 * KB,
            metadata: 50 * KB,
            structured: 50 * KB,
            attachments: 10_000 * KB,
            lfs: 6_000 * KB,
        }
    }

    fn sizes(parts: &[SizePart]) -> Vec<(&str, u64)> {
        parts.iter().map(|p| (p.id.as_str(), p.size / KB)).collect()
    }

    #[test]
    fn splits_the_size() {
        let all = [
            ("pages", 137),
            ("metadata", 50),
            ("structured", 50),
            ("attachments", 10_000),
            ("git", 3_000),
            ("lfs", 6_000),
            ("other", 763),
        ];
        assert_eq!(sizes(&size_parts(&disk(), Some(&git(&[])))), all);
        // The git folder of a submodule is not in the total.
        let submodule = GitSummary { submodule: true, ..git(&[]) };
        assert_eq!(sizes(&size_parts(&DiskUsage { total: 11_000 * KB, ..disk() }, Some(&submodule))), all);
        let plain = size_parts(&DiskUsage { total: 11_000 * KB, git: 0, lfs: 0, ..disk() }, None);
        assert!(plain.iter().all(|p| p.id != "git" && p.id != "lfs"));
    }

    #[test]
    fn writes_sizes_and_dates() {
        assert_eq!([0, 137, 1536, 137 * KB * KB].map(size_text), ["0 B", "137 B", "1.5 KB", "137 MB"]);
        assert_eq!(date_text("2026-12-07T10:00:00Z"), "2026-12-07");
        assert_eq!(date_text("yesterday, 10:00"), "yesterday, 10:00");
    }

    #[test]
    fn lists_known_types_first() {
        let counts = [("Attachment", 2), ("Note", 137), ("View", 0), ("Custom", 1)];
        let counts = counts.into_iter().map(|(t, n)| (t.to_owned(), n)).collect();
        let rows = type_rows(&counts);
        assert_eq!(rows, [("Notes".into(), 137), ("Attachments".into(), 2), ("Custom".into(), 1)]);
    }

    #[test]
    fn offers_the_next_step_of_the_setup() {
        let stats = |git| VaultStats { path: "/v".into(), disk: disk(), objects: Default::default(), git };
        let origin = ("origin", "https://forge.example/u/notes.git");
        let backup = ("backup", "https://b.example/n.git");
        assert_eq!(Setup::of(&stats(None)), Setup::Enable);
        assert_eq!(Setup::of(&stats(Some(git(&[])))), Setup::AddRemote);
        assert_eq!(Setup::of(&stats(Some(git(&[backup])))), Setup::AddRemote);
        assert_eq!(Setup::of(&stats(Some(git(&[backup, origin])))), Setup::ChangeRemote);
    }

    #[test]
    fn says_what_to_push_and_pull() {
        assert_eq!(ahead_text(2, 3).as_deref(), Some("2 to push, 3 to pull"));
        assert_eq!(ahead_text(0, 1).as_deref(), Some("1 to pull"));
        assert_eq!(ahead_text(0, 0), None);
    }
}
