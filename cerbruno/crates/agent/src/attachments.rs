//! Files that go along with a message.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use cerbo_core::rpc::{
    MAX_ATTACHMENT_BYTES, MAX_ATTACHMENTS, MAX_MESSAGE_ATTACHMENT_BYTES, MessageFile,
};
use rune::Image;

const MIB: u64 = 1024 * 1024;

/// A file in the composer or in a message that waits.
#[derive(Clone)]
pub struct Attachment {
    /// Unique among the files of this window.
    pub id: u64,
    pub name: String,
    /// Empty when the daemon has to tell it by the name.
    pub mime: &'static str,
    pub bytes: Arc<[u8]>,
    /// The picture itself, to show it small.
    pub picture: Option<Image>,
}

impl Attachment {
    pub fn size(&self) -> u64 {
        self.bytes.len() as u64
    }

    /// As the daemon takes it.
    pub fn to_message(&self) -> MessageFile {
        MessageFile::from_bytes(self.name.clone(), self.mime, &self.bytes)
    }
}

/// A file that was read and has no place in a message yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    pub name: String,
    pub mime: &'static str,
    pub bytes: Arc<[u8]>,
}

impl Loaded {
    /// A picture from the clipboard, which has no name.
    pub fn pasted(png: &[u8]) -> Result<Loaded, String> {
        if png.len() as u64 > MAX_ATTACHMENT_BYTES {
            let most = MAX_ATTACHMENT_BYTES / MIB;
            return Err(format!("The picture on the clipboard is over {most} MiB."));
        }
        Ok(Loaded {
            name: "pasted-image.png".to_owned(),
            mime: "image/png",
            bytes: png.into(),
        })
    }
}

/// 137 is "137 B", 1434 "1.4 KB".
pub fn size(bytes: u64) -> String {
    let short = |unit: u64, name: &str| {
        let number = format!("{:.1}", bytes as f64 / unit as f64);
        format!("{} {name}", number.strip_suffix(".0").unwrap_or(&number))
    };
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..MIB => short(1024, "KB"),
        _ => short(MIB, "MB"),
    }
}

/// The type of a picture that can be shown small, by its name; else nothing.
pub fn picture_type(name: &str) -> &'static str {
    let end = Path::new(name).extension().unwrap_or_default();
    match end.to_string_lossy().to_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => "",
    }
}

/// What is known of a file before it is read.
struct Found {
    path: PathBuf,
    name: String,
    size: u64,
}

fn find(path: &Path) -> Result<Found, String> {
    let name = path.file_name().unwrap_or(path.as_os_str());
    let name = name.to_string_lossy().into_owned();
    let meta = std::fs::metadata(path).map_err(|e| format!("{name}: {e}."))?;
    if !meta.is_file() {
        return Err(format!("{name} is not a file."));
    }
    Ok(Found {
        path: path.to_owned(),
        name,
        size: meta.len(),
    })
}

/// How much a message holds already.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Room {
    pub files: usize,
    pub bytes: u64,
}

impl Room {
    pub fn of<'a>(files: impl IntoIterator<Item = &'a Attachment>) -> Room {
        files.into_iter().fold(Room::default(), |room, file| Room {
            files: room.files + 1,
            bytes: room.bytes + file.size(),
        })
    }

    /// Take a place for the file, or say why there is none.
    pub fn take(&mut self, name: &str, size: u64) -> Result<(), String> {
        if self.files >= MAX_ATTACHMENTS {
            return Err(format!("A message takes at most {MAX_ATTACHMENTS} files."));
        }
        if size > MAX_ATTACHMENT_BYTES {
            let most = MAX_ATTACHMENT_BYTES / MIB;
            return Err(format!(
                "{name} is too large: a file may be at most {most} MiB."
            ));
        }
        if self.bytes + size > MAX_MESSAGE_ATTACHMENT_BYTES {
            let most = MAX_MESSAGE_ATTACHMENT_BYTES / MIB;
            return Err(format!(
                "{name} does not fit: the files of a message may be {most} MiB together."
            ));
        }
        self.files += 1;
        self.bytes += size;
        Ok(())
    }
}

/// Read the files that fit into `room`, and tell the first problem with one of
/// the others. A file that is too large is not read.
pub fn read(paths: &[PathBuf], mut room: Room) -> (Vec<Loaded>, Option<String>) {
    let mut problem = None;
    let mut files = Vec::new();
    for path in paths {
        let file = find(path).and_then(|found| {
            room.take(&found.name, found.size)?;
            let bytes = std::fs::read(&found.path).map_err(|e| format!("{}: {e}.", found.name))?;
            Ok(Loaded {
                mime: picture_type(&found.name),
                name: found.name,
                bytes: bytes.into(),
            })
        });
        match file {
            Ok(file) => files.push(file),
            Err(why) => problem = problem.or(Some(why)),
        }
    }
    (files, problem)
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)] // The files are the person's, not the vault's.
mod tests {
    use super::*;

    #[test]
    fn sizes_are_short() {
        let sizes = [1, 137, 1024, 1434, MIB, 5 * MIB / 2];
        let short = ["1 B", "137 B", "1 KB", "1.4 KB", "1 MB", "2.5 MB"];
        assert_eq!(sizes.map(size), short);
    }

    #[test]
    fn pictures_are_known_by_their_name() {
        let names = ["a.PNG", "b.jpeg", "c.svg", "d.pdf", "png"];
        let types = ["image/png", "image/jpeg", "image/svg+xml", "", ""];
        assert_eq!(names.map(picture_type), types);
    }

    #[test]
    fn a_message_has_room_for_so_many_files_and_bytes() {
        let mut room = Room::default();
        for _ in 0..MAX_ATTACHMENTS {
            room.take("a", 137).expect("there is room");
        }
        let full = room.take("b", 1).expect_err("it is full");
        assert_eq!(full, "A message takes at most 10 files.");

        let mut room = Room::default();
        let large = room.take("big.bin", 10 * MIB + 1).expect_err("too large");
        assert_eq!(large, "big.bin is too large: a file may be at most 10 MiB.");
        room.take("a", 10 * MIB).expect("there is room");
        room.take("b", 9 * MIB).expect("there is room");
        let more = room.take("c", 2 * MIB).expect_err("too much");
        assert_eq!(
            more,
            "c does not fit: the files of a message may be 20 MiB together."
        );
        room.take("d", MIB).expect("a small one still fits");
    }

    #[test]
    fn files_that_fit_are_read_and_the_first_problem_is_told() {
        let folder = tempfile::tempdir().expect("a folder");
        let file = |name: &str, bytes: usize| {
            let path = folder.path().join(name);
            std::fs::write(&path, vec![b'x'; bytes]).expect("a file");
            path
        };
        let paths = [
            file("notes.txt", 137),
            folder.path().to_owned(),
            folder.path().join("gone"),
            file("photo.png", 5),
        ];
        let (files, problem) = read(&paths, Room::default());
        let read: Vec<_> = files.iter().map(|f| (f.name.as_str(), f.mime)).collect();
        assert_eq!(read, [("notes.txt", ""), ("photo.png", "image/png")]);
        assert!(problem.expect("a problem").ends_with(" is not a file."));
    }

    #[test]
    fn a_pasted_picture_may_not_be_too_large() {
        let picture = Loaded::pasted(b"png").expect("a picture");
        assert_eq!(
            (picture.name.as_str(), picture.mime),
            ("pasted-image.png", "image/png")
        );
        let large = vec![0; 10 * MIB as usize + 1];
        let problem = Loaded::pasted(&large).expect_err("too large");
        assert_eq!(problem, "The picture on the clipboard is over 10 MiB.");
    }
}
