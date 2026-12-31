//! The title of a page is its first heading: saving the page renames it.

use cerbo_core::object::{ObjectMeta, object_path};
use cerbo_core::{guide, layout};
use cerbruno_backend::{Lane, VaultSession, no_panic};
use cerbruno_shell::Shell;
use rune::Tx;

use crate::{FIELD, Write, place};

/// What stands after the first `# `.
fn heading(text: &str) -> Option<&str> {
    let title = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("# "))?
        .trim();
    (!title.is_empty()).then_some(title)
}

/// The page is on disk: give the object the title written in it.
pub fn saved(s: &mut Shell, uuid: &str) {
    let Some(doc) = s.doc().filter(|d| d.uuid() == uuid) else {
        return;
    };
    let title = heading(doc.text());
    let (Some(title), Some(entry)) = (title, s.objects().entry(uuid)) else {
        return;
    };
    if entry.title == title {
        return;
    }
    s.get_mut::<Write>().untitled.insert(uuid.to_owned());
    write(s);
}

/// Name the pages that wait for it, unless git is at work in the vault. Whether
/// some are not done.
pub fn write(s: &mut Shell) -> bool {
    if !s.saves_held() {
        write_now(s);
    }
    let write = s.get::<Write>();
    write.renaming > 0 || !write.untitled.is_empty()
}

/// Name them although git may still run: the vault closes.
pub fn write_now(s: &mut Shell) {
    for uuid in std::mem::take(&mut s.get_mut::<Write>().untitled) {
        s.get_mut::<Write>().renaming += 1;
        s.spawn_vault(
            Lane::Files,
            // Without an answer it would be "renaming" for good.
            move |_, vault| no_panic(|| rename(vault, &uuid)),
            |s, renamed, tx| {
                s.get_mut::<Write>().renaming -= 1;
                match renamed {
                    Ok(()) => {
                        s.reload_objects();
                        s.written(tx);
                    }
                    Err(e) => s.fail("Could not rename the page", e),
                }
            },
        );
    }
}

/// The title is the one in the file: git may have changed it meanwhile. Unlike
/// `page_update_title` this leaves the text alone, as the person may have typed
/// on.
fn rename(vault: &VaultSession, uuid: &str) -> Result<(), String> {
    let text = vault.read(uuid)?;
    let Some(title) = heading(&text) else {
        return Ok(());
    };
    let ctx = vault.ctx_for(uuid);
    let path = object_path(&ctx, uuid).join("meta.ttl");
    let mut meta = ObjectMeta::read_from_file(&path).map_err(|e| e.to_string())?;
    if meta.title == title {
        return Ok(());
    }
    meta.title = title.to_owned();
    meta.write_to_file(&path, uuid).map_err(|e| e.to_string())?;
    // The guide files list the pages. A temporary page is in none.
    if layout::is_vault(&ctx.config_dir) {
        for warning in guide::refresh(&ctx.config_dir) {
            eprintln!("cerbruno: {warning}");
        }
    }
    Ok(())
}

/// Select the title, so typing names the page.
pub fn select(s: &mut Shell, tx: &mut Tx) {
    let Some(edit) = s.doc_edit() else {
        return;
    };
    let first = edit.text.lines().next().unwrap_or_default();
    let Some(title) = first.strip_prefix("# ") else {
        return tx.focus_when_shown(FIELD, false);
    };
    let end = 2 + title.trim_end().len();
    edit.set_selection(2, end);
    // Its place in the page is not where the caret was last time.
    place::here(s);
    tx.focus_when_shown(FIELD, false);
}

#[cfg(test)]
mod tests {
    use super::heading;

    #[test]
    fn the_first_heading_is_the_title() {
        assert_eq!(heading("# Berlin \nmore"), Some("Berlin"));
        assert_eq!(heading("  # Berlin"), Some("Berlin"));
        assert_eq!(heading("\n# Berlin\n# More"), Some("Berlin"));
        assert_eq!(heading("## Berlin"), None);
        assert_eq!(heading("# "), None);
        assert_eq!(heading(""), None);
    }
}
