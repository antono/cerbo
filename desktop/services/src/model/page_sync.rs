//! What an open page does when its file changed on disk.

/// What to do about `AppEvent::ObjectFileChanged`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageChange {
    /// Another page, or the editor already has this text.
    Ignore,
    /// Nothing is unsaved: take the text from the disk.
    Reload,
    /// The person has unsaved edits: ask which text to keep.
    Ask,
}

/// `open` is the page in the editor, `editor` its text, `disk` the text the
/// file has now, `dirty` whether the editor has edits that are not saved.
pub fn on_page_changed(open: Option<&str>, changed: &str, editor: &str, disk: &str, dirty: bool) -> PageChange {
    if open != Some(changed) || editor == disk {
        PageChange::Ignore
    } else if dirty {
        PageChange::Ask
    } else {
        PageChange::Reload
    }
}

/// The change from `editor` to `disk` as one unified hunk without context:
/// everything between the first and the last line that differ. `None` when they
/// are the same.
pub fn page_diff(editor: &str, disk: &str, file_name: &str) -> Option<String> {
    if editor == disk {
        return None;
    }
    let old: Vec<&str> = editor.split('\n').collect();
    let new: Vec<&str> = disk.split('\n').collect();
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let same_end = old[start..].iter().rev().zip(new[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    let removed = &old[start..old.len() - same_end];
    let added = &new[start..new.len() - same_end];
    let mut lines = vec![
        format!("--- a/{file_name}"),
        format!("+++ b/{file_name}"),
        format!("@@ -{},{} +{},{} @@", start + 1, removed.len(), start + 1, added.len()),
    ];
    lines.extend(removed.iter().map(|line| format!("-{line}")));
    lines.extend(added.iter().map(|line| format!("+{line}")));
    Some(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reloads_when_nothing_is_unsaved_and_asks_otherwise() {
        assert_eq!(on_page_changed(Some("notes"), "notes", "a", "b", false), PageChange::Reload);
        assert_eq!(on_page_changed(Some("notes"), "notes", "a", "b", true), PageChange::Ask);
    }

    #[test]
    fn ignores_other_pages_and_a_text_the_editor_has() {
        assert_eq!(on_page_changed(Some("notes"), "other", "a", "b", true), PageChange::Ignore);
        assert_eq!(on_page_changed(None, "notes", "a", "b", true), PageChange::Ignore);
        assert_eq!(on_page_changed(Some("notes"), "notes", "same", "same", true), PageChange::Ignore);
    }

    #[test]
    fn a_diff_covers_only_what_changed() {
        let diff = page_diff("a\nb\nz", "a\nc\nd\nz", "notes/page.md").unwrap();
        assert_eq!(diff, "--- a/notes/page.md\n+++ b/notes/page.md\n@@ -2,1 +2,2 @@\n-b\n+c\n+d");
        assert_eq!(page_diff("same", "same", "page.md"), None);
        assert_eq!(page_diff("a\na", "a", "p").unwrap(), "--- a/p\n+++ b/p\n@@ -2,1 +2,0 @@\n-a");
    }
}
