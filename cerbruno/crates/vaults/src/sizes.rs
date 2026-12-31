//! The numbers of Vault info as words: sizes, shares and counts.

use std::collections::BTreeMap;

use cerbo_core::object::ObjectType;
use cerbo_core::vault_stats::VaultStats;

/// "137 B", "1.3 KB", "137 MB": in steps of 1024, as file managers count.
pub(crate) fn size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = "KB";
    for next in ["MB", "GB", "TB"] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }
    if value < 10.0 {
        format!("{value:.1} {unit}")
    } else {
        format!("{value:.0} {unit}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    Pages,
    Metadata,
    Structured,
    Attachments,
    Trash,
    History,
    Lfs,
    Other,
}

impl Part {
    pub fn label(self) -> &'static str {
        match self {
            Part::Pages => "Page text",
            Part::Metadata => "Metadata",
            Part::Structured => "Databases & views",
            Part::Attachments => "Attachments",
            Part::Trash => "Trash",
            Part::History => "Git history",
            Part::Lfs => "Git LFS",
            Part::Other => "Other",
        }
    }
}

/// What takes the space of a vault, without the parts that take none.
///
/// Added up they are the whole: the git directory of a submodule lies outside
/// the vault, so it is not in the total of the folder, but it takes disk.
pub(crate) fn parts(stats: &VaultStats) -> Vec<(Part, u64)> {
    let disk = &stats.disk;
    let (history, lfs, inside) = match &stats.git {
        Some(git) => {
            let lfs = disk.lfs.min(disk.git);
            let inside = if git.submodule { 0 } else { disk.git };
            (disk.git - lfs, lfs, inside)
        }
        None => (0, 0, 0),
    };
    let known = disk.objects + disk.trash + inside;
    let parts = [
        (Part::Pages, disk.pages),
        (Part::Metadata, disk.metadata),
        (Part::Structured, disk.structured),
        (Part::Attachments, disk.attachments),
        (Part::Trash, disk.trash),
        (Part::History, history),
        (Part::Lfs, lfs),
        (Part::Other, disk.total.saturating_sub(known)),
    ];
    parts.into_iter().filter(|(_, bytes)| *bytes > 0).collect()
}

/// "64%", "<1%"
pub(crate) fn share(part: u64, whole: u64) -> String {
    let percent = part as f64 / whole.max(1) as f64 * 100.0;
    if percent > 0.0 && percent < 1.0 {
        "<1%".to_owned()
    } else {
        format!("{percent:.0}%")
    }
}

/// How many objects there are of each type, in the order of the types and
/// with the word that fits the count: 1 Canvas, 137 Canvases. A type
/// this version does not know comes last, under its own name.
pub(crate) fn types(by_type: &BTreeMap<String, usize>) -> Vec<(String, usize)> {
    let count = |name: &str| by_type.get(name).copied().unwrap_or(0);
    let known = ObjectType::ALL.iter();
    let known_rows = known.map(|t| match count(t.as_str()) {
        1 => (t.label().to_owned(), 1),
        n => (t.plural().to_owned(), n),
    });
    let is_known = |name: &str| ObjectType::ALL.iter().any(|t| t.as_str() == name);
    let others = by_type.iter().filter(|(name, _)| !is_known(name));
    known_rows
        .chain(others.map(|(name, n)| (name.clone(), *n)))
        .filter(|(_, n)| *n > 0)
        .collect()
}

/// `2026-12-07` from an RFC 3339 time.
pub(crate) fn date(time: &str) -> &str {
    time.get(..10).unwrap_or(time)
}

#[cfg(test)]
mod tests {
    use cerbo_core::vault_stats::{DiskUsage, GitSummary, ObjectCounts};

    use super::*;

    fn stats(submodule: Option<bool>) -> VaultStats {
        let disk = DiskUsage {
            total: 1000,
            objects: 400,
            trash: 100,
            git: 300,
            files: 7,
            pages: 137,
            metadata: 63,
            structured: 0,
            attachments: 200,
            lfs: 50,
        };
        let git = submodule.map(|submodule| GitSummary {
            branch: None,
            remotes: Vec::new(),
            commit_count: 0,
            first_commit: None,
            last_commit: None,
            git_dir: String::new(),
            submodule,
        });
        VaultStats {
            path: String::new(),
            disk,
            objects: ObjectCounts::default(),
            git,
        }
    }

    #[test]
    fn sizes_are_short() {
        assert_eq!(size(0), "0 B");
        assert_eq!(size(137), "137 B");
        assert_eq!(size(1370), "1.3 KB");
        assert_eq!(size(137 * 1024), "137 KB");
        assert_eq!(size(137 * 1024 * 1024), "137 MB");
        assert_eq!(size(137 << 40), "137 TB");
    }

    #[test]
    fn the_parts_make_the_whole() {
        let parts = parts(&stats(Some(false)));
        assert_eq!(
            parts,
            [
                (Part::Pages, 137),
                (Part::Metadata, 63),
                (Part::Attachments, 200),
                (Part::Trash, 100),
                (Part::History, 250),
                (Part::Lfs, 50),
                (Part::Other, 200),
            ]
        );
        assert_eq!(parts.iter().map(|p| p.1).sum::<u64>(), 1000);
    }

    #[test]
    fn the_history_of_a_submodule_lies_outside() {
        let parts = parts(&stats(Some(true)));
        assert!(parts.contains(&(Part::History, 250)));
        assert!(parts.contains(&(Part::Other, 500)));
    }

    #[test]
    fn a_vault_without_git_has_no_history() {
        let parts = parts(&stats(None));
        assert!(parts.iter().all(|(p, _)| *p != Part::History));
    }

    #[test]
    fn shares() {
        assert_eq!(share(64, 100), "64%");
        assert_eq!(share(1, 137_000), "<1%");
        assert_eq!(share(0, 0), "0%");
    }

    #[test]
    fn types_have_their_own_order() {
        let counts = [("View", 1), ("Attachment", 0), ("Note", 137), ("Poem", 2)];
        let counts = counts.map(|(t, n)| (t.to_owned(), n)).into();
        let rows = types(&counts);
        let rows: Vec<_> = rows.iter().map(|(t, n)| (t.as_str(), *n)).collect();
        assert_eq!(rows, [("Notes", 137), ("View", 1), ("Poem", 2)]);
    }

    #[test]
    fn a_date_is_the_start_of_a_time() {
        assert_eq!(date("2026-12-07T10:00:00Z"), "2026-12-07");
        assert_eq!(date("soon"), "soon");
    }
}
