//! What the clone dialog says and which names it offers.

use crate::names::{count, folder_of, typed_path};
use cerbo_core::git::{CloneProgress, CloneStage};
use cerbo_core::vault_folder;
use std::path::Path;

/// The repository's name without `.git` and `.cerbo`; empty for no URL.
pub fn repository_name(url: &str) -> String {
    if url.trim().is_empty() { String::new() } else { vault_folder::name_from_url(url) }
}

/// The name the person gets without typing one: from the folder, else from
/// the URL.
pub fn default_name(url: &str, folder: &str) -> String {
    match typed_path(folder) {
        Some(path) => {
            let last = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            vault_folder::stem(&path).map_or(last, str::to_owned)
        }
        None => repository_name(url),
    }
}

/// The folder a clone gets in the vault storage.
pub fn storage_folder(url: &str, name: &str) -> Option<String> {
    let name = Some(name.trim()).filter(|n| !n.is_empty()).map_or_else(|| repository_name(url), str::to_owned);
    folder_of(&name)
}

/// For a repository that is not named like a vault. It is cloned all the same.
pub fn name_warning(url: &str) -> Option<String> {
    if url.trim().is_empty() || vault_folder::url_follows_convention(url) {
        return None;
    }
    let folder = folder_of(&repository_name(url))?;
    Some(format!(
        "The repository is not named like a Cerbo vault; rename it to {folder}.git so a plain git clone gives the \
         folder {folder}."
    ))
}

pub fn empty_text(folder: Option<&Path>) -> String {
    let place = folder.map_or_else(|| "its vault storage".into(), |f| f.display().to_string());
    format!(
        "Cerbo can create a new vault in {place}, with this repository as its remote. Nothing is committed until \
         you commit."
    )
}

fn stage_label(stage: CloneStage) -> &'static str {
    match stage {
        CloneStage::Connecting => "Connecting…",
        CloneStage::Receiving => "Receiving…",
        CloneStage::Resolving => "Resolving…",
        CloneStage::CheckingOut => "Checking out…",
        CloneStage::Downloading => "Downloading attachments…",
        CloneStage::Registering => "Registering the vault…",
    }
}

fn unit(stage: CloneStage) -> &'static str {
    match stage {
        CloneStage::Receiving => " objects",
        CloneStage::Resolving => " deltas",
        CloneStage::CheckingOut => " files",
        _ => "",
    }
}

fn binary_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let (mut value, mut unit) = (bytes as f64 / 1024.0, 0);
    let units = ["KiB", "MiB", "GiB", "TiB"];
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", units[unit])
}

/// None until the total is known.
pub fn fraction(p: &CloneProgress) -> Option<f64> {
    let total = p.total.filter(|t| *t > 0)?;
    Some(p.done.min(total) as f64 / total as f64)
}

/// "Receiving… 137 / 1370 objects · 1.2 MiB".
pub fn progress_text(p: &CloneProgress) -> String {
    let mut parts = Vec::new();
    if let Some(total) = p.total.filter(|t| *t > 0) {
        parts.push(format!("{} / {total}{}", p.done.min(total), unit(p.stage)));
    }
    if let Some(bytes) = p.bytes.filter(|b| *b > 0) {
        parts.push(binary_size(bytes));
    }
    format!("{} {}", stage_label(p.stage), parts.join(" · ")).trim_end().to_owned()
}

/// What to show after `next`: within a stage it never goes back, though the
/// updates may come out of order.
pub fn merge(shown: Option<&CloneProgress>, next: CloneProgress) -> CloneProgress {
    match shown {
        Some(shown) if shown.stage == next.stage && shown.total == next.total && next.done < shown.done => {
            CloneProgress { bytes: shown.bytes.max(next.bytes), ..shown.clone() }
        }
        _ => next,
    }
}

/// What to say once the vault is open; nothing when all of it arrived.
pub fn notice(not_downloaded: usize, notes: &[String]) -> Option<String> {
    let mut parts = Vec::new();
    if not_downloaded > 0 {
        let (was, them) = if not_downloaded == 1 { ("was", "it") } else { ("were", "them") };
        parts.push(format!(
            "{} {was} not downloaded; the next sync downloads {them}.",
            count(not_downloaded, "attachment")
        ));
    }
    parts.extend(notes.iter().cloned());
    (!parts.is_empty()).then(|| parts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_a_clone() {
        assert_eq!(repository_name("https://forge.example/u/notes/"), "notes");
        assert_eq!(repository_name("/srv/git/vault-137.git"), "vault-137");
        assert_eq!(repository_name("https://forge.example/u/braindump.cerbo.git"), "braindump");
        assert_eq!(repository_name(" "), "");
        let url = "https://forge.example/u/braindump.git";
        assert_eq!(default_name(url, "  "), "braindump");
        assert_eq!(default_name(url, "/home/ann/notes-137"), "notes-137");
        assert_eq!(default_name(url, "/home/ann/notes.cerbo/"), "notes");
        assert_eq!(storage_folder(url, "").as_deref(), Some("braindump.cerbo"));
        assert_eq!(storage_folder(url, "My Notes").as_deref(), Some("my-notes.cerbo"));
        assert_eq!(storage_folder("", ""), None);
    }

    #[test]
    fn warns_about_a_repository_not_named_like_a_vault() {
        assert!(name_warning("https://forge.example/u/braindump.git").unwrap().contains("braindump.cerbo.git"));
        assert_eq!(name_warning("https://forge.example/u/braindump.cerbo.git"), None);
        assert_eq!(name_warning("/srv/git/braindump.cerbo"), None);
        assert_eq!(name_warning(""), None);
    }

    fn receiving(done: u64, bytes: u64) -> CloneProgress {
        CloneProgress { stage: CloneStage::Receiving, done, total: Some(1370), bytes: Some(bytes) }
    }

    #[test]
    fn describes_the_progress() {
        assert_eq!(fraction(&receiving(137, 0)), Some(0.1));
        assert_eq!(progress_text(&receiving(137, 137 * 1024)), "Receiving… 137 / 1370 objects · 137.0 KiB");
        let connecting = CloneProgress::stage(CloneStage::Connecting);
        assert_eq!((fraction(&connecting), progress_text(&connecting).as_str()), (None, "Connecting…"));
        let files = CloneProgress { stage: CloneStage::CheckingOut, done: 137, total: Some(137), bytes: None };
        assert_eq!(progress_text(&files), "Checking out… 137 / 137 files");
        assert_eq!(fraction(&CloneProgress { total: Some(0), ..files.clone() }), None);
        assert_eq!(fraction(&CloneProgress { done: 138, ..files }), Some(1.0));
        assert_eq!((binary_size(137), binary_size(1370)), ("137 B".into(), "1.3 KiB".into()));
        assert_eq!(binary_size(137 * 1024 * 1024), "137.0 MiB");
    }

    #[test]
    fn never_goes_back_within_a_stage() {
        let shown = merge(Some(&merge(None, receiving(500, 2048))), receiving(137, 4096));
        assert_eq!((shown.done, shown.bytes), (500, Some(4096)));
        let next = CloneProgress { stage: CloneStage::Resolving, done: 1, total: Some(10), bytes: None };
        assert_eq!(merge(Some(&shown), next).done, 1);
    }

    #[test]
    fn says_what_did_not_arrive() {
        assert_eq!(notice(0, &[]), None);
        assert_eq!(notice(2, &[]).unwrap(), "2 attachments were not downloaded; the next sync downloads them.");
        assert_eq!(
            notice(1, &["Not remembered.".into()]).unwrap(),
            "1 attachment was not downloaded; the next sync downloads it. Not remembered."
        );
    }
}
