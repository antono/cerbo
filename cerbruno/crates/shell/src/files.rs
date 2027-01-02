//! Files that come from other programs or go to them. On a phone an app gets
//! the contents of a file instead of its path, and hands its own files over
//! in the share sheet.

use std::fs::File;
use std::path::{Path, PathBuf};

use rune::{FileDialogOptions, FileHandle, Share, Tx};

use crate::{Lane, Shell};

impl Shell {
    /// Show `file` in the program the system has for it. `what` tells the
    /// person what did not work.
    pub fn open_file(&mut self, file: PathBuf, what: &'static str, tx: &mut Tx) {
        if self.is_mobile() {
            // Where the sheet grows from, on a tablet.
            let corner = (0.0, 0.0);
            return tx.share(
                Share::new().file(file),
                corner,
                move |s: &mut Shell, shared, _| {
                    if let Err(e) = shared {
                        s.fail(what, e);
                    }
                },
            );
        }
        if let Err(e) = tx.open_path(file) {
            self.fail(what, e);
        }
    }

    /// Ask the person for files. `then` runs with them unless the person
    /// cancels. On a phone they are copies, which stay until the next time.
    pub fn pick_files(
        &mut self,
        title: &str,
        many: bool,
        then: impl FnOnce(&mut Shell, Result<Vec<PathBuf>, String>, &mut Tx) + Send + 'static,
        tx: &mut Tx,
    ) {
        let options = FileDialogOptions {
            title: title.to_owned(),
            ..FileDialogOptions::default()
        };
        match (self.is_mobile(), many) {
            (false, true) => tx.open_files(options, |s: &mut Shell, files, tx| {
                answer(s, files.map_err(|e| e.to_string()), then, tx);
            }),
            (false, false) => tx.open_file(options, |s: &mut Shell, file, tx| {
                let files = file.map(|f| f.map(|f| vec![f]));
                answer(s, files.map_err(|e| e.to_string()), then, tx);
            }),
            (true, true) => tx.pick_files(options, |s: &mut Shell, files, tx| {
                copy(s, files.map_err(|e| e.to_string()), then, tx);
            }),
            (true, false) => tx.pick_file(options, |s: &mut Shell, file, tx| {
                let files = file.map(|f| f.map(|f| vec![f]));
                copy(s, files.map_err(|e| e.to_string()), then, tx);
            }),
        }
    }
}

type Picked<T> = Result<Option<Vec<T>>, String>;

fn answer(
    s: &mut Shell,
    picked: Picked<PathBuf>,
    then: impl FnOnce(&mut Shell, Result<Vec<PathBuf>, String>, &mut Tx),
    tx: &mut Tx,
) {
    if let Some(picked) = picked.transpose() {
        then(s, picked, tx);
    }
}

/// Copy what was picked into the cache, where it has a path.
fn copy(
    s: &mut Shell,
    picked: Picked<FileHandle>,
    then: impl FnOnce(&mut Shell, Result<Vec<PathBuf>, String>, &mut Tx) + Send + 'static,
    tx: &mut Tx,
) {
    match picked {
        Ok(Some(files)) => s.spawn(
            Lane::Files,
            move |b| copy_into(&b.dirs().cache_dir.join("picked"), &files),
            then,
        ),
        Ok(None) => {}
        Err(e) => then(s, Err(e), tx),
    }
}

fn copy_into(folder: &Path, files: &[FileHandle]) -> Result<Vec<PathBuf>, String> {
    let failed = |e: std::io::Error| format!("The file could not be read: {e}");
    // What was picked before is in the vault by now.
    match std::fs::remove_dir_all(folder) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(failed(e)),
        _ => {}
    }
    let mut copies = Vec::new();
    for (i, file) in files.iter().enumerate() {
        // Another app says the name, so it may be anything; two may be equal.
        let name = Path::new(file.name()).file_name();
        let name = name.unwrap_or("file".as_ref());
        let folder = folder.join(i.to_string());
        std::fs::create_dir_all(&folder).map_err(failed)?;
        let path = folder.join(name);
        let mut from = file.reader().map_err(failed)?;
        let mut to = File::create(&path).map_err(failed)?;
        std::io::copy(&mut from, &mut to).map_err(failed)?;
        copies.push(path);
    }
    Ok(copies)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_keep_their_names_and_stay_in_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("picked");
        let named = |name: &str, text: &str| FileHandle::from_bytes(name, text.as_bytes());
        let files = [
            named("a.txt", "one"),
            named("a.txt", "two"),
            named("../../b", "three"),
        ];
        let copies = copy_into(&folder, &files).unwrap();
        let texts: Vec<_> = copies
            .iter()
            .map(|c| std::fs::read_to_string(c).unwrap())
            .collect();
        assert_eq!(texts, ["one", "two", "three"]);
        assert_eq!(copies[1], folder.join("1/a.txt"));
        assert_eq!(copies[2], folder.join("2/b"));

        copy_into(&folder, &[named("c", "")]).unwrap();
        assert!(!copies[0].exists(), "the copies of the last time are gone");
    }
}
