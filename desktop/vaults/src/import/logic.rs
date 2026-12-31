//! What the import dialog offers and says.

use crate::names::{count, folder_of};
use cerbo_core::vault_import::{Format, ImportReport};
use std::path::Path;

/// More lines than this are only counted.
const LINES_SHOWN: usize = 50;

/// The apps notes can come from, in the order to offer them.
pub const SOURCES: [(Format, &str, &str); 2] = [
    (Format::Obsidian, "Obsidian", "A folder with .obsidian/"),
    (Format::Tolaria, "Tolaria", "A folder of notes with type: frontmatter"),
];

pub fn source_name(format: Format) -> &'static str {
    match format {
        Format::Obsidian => "Obsidian",
        Format::Tolaria => "Tolaria",
    }
}

/// The name of a new vault: the source folder's.
pub fn default_name(source: &Path) -> String {
    source.file_name().map_or_else(|| "Imported vault".into(), |n| n.to_string_lossy().into_owned())
}

/// The folder a new vault gets inside the one the person picked. A folder that
/// is named like a vault is taken as it is.
pub fn target_folder(picked: &Path, name: &str) -> String {
    if cerbo_core::vault_folder::has_suffix(picked) {
        return picked.display().to_string();
    }
    let folder = folder_of(name).unwrap_or_else(|| "imported-vault.cerbo".into());
    picked.join(folder).display().to_string()
}

fn size_text(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let (mut value, mut unit) = (bytes as f64 / 1024.0, 0);
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", units[unit])
}

fn canvases(n: usize) -> Option<String> {
    match n {
        0 => None,
        1 => Some("1 canvas".into()),
        n => Some(format!("{n} canvases")),
    }
}

/// "137 pages, 1 canvas and 3 attachments (1.5 KB), 4 links rewritten,
/// 2 relations."
pub fn summary(report: &ImportReport) -> String {
    let attachments = format!("{} ({})", count(report.attachments, "attachment"), size_text(report.attachment_bytes));
    let pages = count(report.pages, "page");
    let objects = match canvases(report.canvases) {
        Some(canvases) => format!("{pages}, {canvases} and {attachments}"),
        None => format!("{pages} and {attachments}"),
    };
    format!("{objects}, {} rewritten, {}.", count(report.links, "link"), count(report.relations, "relation"))
}

/// What does not come over as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    /// The end of its widget name.
    pub id: &'static str,
    pub title: String,
    pub lines: Vec<String>,
}

pub fn details(report: &ImportReport) -> Vec<Detail> {
    let unresolved = report.unresolved.iter().map(|u| format!("{}: {}", u.note, u.link)).collect::<Vec<_>>();
    let canvas_errors = report.canvas_errors.iter().map(|c| format!("{}: {}", c.canvas, c.error)).collect::<Vec<_>>();
    let files = count(canvas_errors.len(), "canvas file");
    [
        ("unresolved", format!("{} as text", stays(unresolved.len())), unresolved),
        ("canvas-errors", format!("{files} not JSON Canvas, imported as attachments"), canvas_errors),
        ("skipped", format!("{} skipped", count(report.skipped.len(), "file")), report.skipped.clone()),
        (
            "unreferenced",
            format!("{}, imported all the same", count(report.unreferenced.len(), "unreferenced file")),
            report.unreferenced.clone(),
        ),
    ]
    .into_iter()
    .filter(|(_, _, lines)| !lines.is_empty())
    .map(|(id, title, lines)| Detail { id, title, lines: shorten(lines) })
    .collect()
}

fn stays(n: usize) -> String {
    let links = count(n, "unresolved link");
    if n == 1 { format!("{links} stays") } else { format!("{links} stay") }
}

fn shorten(mut lines: Vec<String>) -> Vec<String> {
    let more = lines.len().saturating_sub(LINES_SHOWN);
    if more > 0 {
        lines.truncate(LINES_SHOWN);
        lines.push(format!("and {more} more"));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::vault_import::plan_import;

    #[test]
    fn offers_obsidian_first() {
        assert_eq!(SOURCES.map(|s| s.0), [Format::Obsidian, Format::Tolaria]);
        assert!(SOURCES.iter().all(|s| source_name(s.0) == s.1));
    }

    #[test]
    fn names_a_new_vault_and_its_folder() {
        assert_eq!(default_name(Path::new("/home/a/Notes/")), "Notes");
        assert_eq!(default_name(Path::new("/")), "Imported vault");
        assert_eq!(target_folder(Path::new("/home/a"), "My Notes"), "/home/a/my-notes.cerbo");
        assert_eq!(target_folder(Path::new("/home/a/notes.cerbo"), "My Notes"), "/home/a/notes.cerbo");
        assert_eq!(target_folder(Path::new("/home/a"), "???"), "/home/a/imported-vault.cerbo");
    }

    #[test]
    fn describes_a_real_plan() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/tests/fixtures/import/obsidian");
        let mut report = plan_import(&source, None).unwrap().report();
        (report.pages, report.canvases, report.attachments) = (137, 1, 3);
        (report.attachment_bytes, report.links, report.relations) = (1536, 4, 1);
        assert_eq!(summary(&report), "137 pages, 1 canvas and 3 attachments (1.5 KB), 4 links rewritten, 1 relation.");
        report.canvases = 0;
        assert!(summary(&report).starts_with("137 pages and 3 attachments"));
        report.skipped = (0..137).map(|n| format!("{n}.md")).collect();
        (report.unreferenced, report.unresolved, report.canvas_errors) = (vec!["a.png".into()], vec![], vec![]);
        let details = details(&report);
        assert_eq!(details.iter().map(|d| d.id).collect::<Vec<_>>(), ["skipped", "unreferenced"]);
        assert_eq!(details[0].title, "137 files skipped");
        assert_eq!((details[0].lines.len(), details[0].lines[50].as_str()), (51, "and 87 more"));
        assert_eq!(details[1].title, "1 unreferenced file, imported all the same");
    }
}
