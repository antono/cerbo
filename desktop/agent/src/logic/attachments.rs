//! Files that go with a message.

use super::sentence;
use cerbo_core::rpc::{MAX_ATTACHMENT_BYTES, MAX_ATTACHMENTS, MAX_MESSAGE_ATTACHMENT_BYTES, MessageFile};
use cerbo_services::Services;
use cerbo_ui_markdown::Drawing;
use gtk::{gdk, glib};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const MIB: u64 = 1024 * 1024;

/// A file as the composer holds it. Clones share the bytes.
#[derive(Debug, Clone)]
pub struct Attachment(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    id: u64,
    size: u64,
    file: MessageFile,
    /// A small picture of it.
    thumb: Option<gdk::Texture>,
}

impl PartialEq for Attachment {
    fn eq(&self, other: &Self) -> bool {
        self.0.id == other.0.id
    }
}

impl Attachment {
    /// Decodes a picture, so not on the GTK thread.
    pub fn new(file: MessageFile) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let bytes = file.bytes().unwrap_or_default();
        let thumb = thumb(&kind_of(&file.name), &bytes);
        Self(Arc::new(Inner { id: NEXT.fetch_add(1, Ordering::Relaxed), size: bytes.len() as u64, file, thumb }))
    }

    pub fn id(&self) -> u64 {
        self.0.id
    }

    pub fn name(&self) -> &str {
        &self.0.file.name
    }

    pub fn size(&self) -> u64 {
        self.0.size
    }

    pub fn file(&self) -> &MessageFile {
        &self.0.file
    }

    pub fn thumb(&self) -> Option<&gdk::Texture> {
        self.0.thumb.as_ref()
    }
}

fn kind_of(name: &str) -> String {
    Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase()
}

/// Larger than it is drawn, for screens with a scale.
const THUMB: u32 = 96;

/// `None` for a file that is no picture, or a broken one.
fn thumb(kind: &str, bytes: &[u8]) -> Option<gdk::Texture> {
    match kind {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "avif" => {
            let small = image::load_from_memory(bytes).ok()?.thumbnail(THUMB, THUMB).into_rgba8();
            let (width, height) = small.dimensions();
            let pixels = glib::Bytes::from_owned(small.into_raw());
            let format = gdk::MemoryFormat::R8g8b8a8;
            let stride = width as usize * 4;
            Some(gdk::MemoryTexture::new(width as i32, height as i32, format, &pixels, stride).into())
        }
        "svg" => {
            let drawing = Drawing::parse(bytes).ok()?;
            let (width, height) = drawing.size();
            let scale = f64::from(THUMB) / width.max(height);
            let side = |of: f64| ((of * scale).round() as u32).clamp(1, THUMB);
            drawing.draw_part(scale, (0.0, 0.0), side(width), side(height)).ok()
        }
        _ => None,
    }
}

/// `1 B`, `1.4 KB`, `2.5 MB`.
pub fn size_text(bytes: u64) -> String {
    let (unit, name) = match bytes {
        0..1024 => return format!("{bytes} B"),
        1024..MIB => (1024, "KB"),
        _ => (MIB, "MB"),
    };
    let text = format!("{:.1}", bytes as f64 / unit as f64);
    format!("{} {name}", text.strip_suffix(".0").unwrap_or(&text))
}

/// Which of `new` fit beside `held`, in order, and why the first other did not.
fn admit<'a, T>(held: &[u64], new: &'a [T], of: impl Fn(&T) -> (&str, u64)) -> (Vec<&'a T>, Option<String>) {
    let (mut taken, mut problem) = (Vec::new(), None);
    let (mut count, mut total) = (held.len(), held.iter().sum::<u64>());
    for file in new {
        let (name, size) = of(file);
        let why = if count >= MAX_ATTACHMENTS {
            format!("A message takes at most {MAX_ATTACHMENTS} files.")
        } else if size > MAX_ATTACHMENT_BYTES {
            format!("{name} is too large: a file may be at most {} MiB.", MAX_ATTACHMENT_BYTES / MIB)
        } else if total + size > MAX_MESSAGE_ATTACHMENT_BYTES {
            let most = MAX_MESSAGE_ATTACHMENT_BYTES / MIB;
            format!("{name} does not fit: the files of a message may be {most} MiB together.")
        } else {
            taken.push(file);
            count += 1;
            total += size;
            continue;
        };
        problem.get_or_insert(why);
    }
    (taken, problem)
}

/// The files that were read, and what to tell about the others.
pub type Read = (Vec<Attachment>, Option<String>);

/// Read the files that fit beside those of `held` bytes. Blocks.
pub fn read(services: &Services, held: &[u64], paths: &[PathBuf]) -> Read {
    let sized: Vec<(String, u64, &PathBuf)> = paths
        .iter()
        .map(|p| {
            let name = p.file_name().map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned());
            (name, std::fs::metadata(p).map_or(0, |m| m.len()), p)
        })
        .collect();
    let (fit, mut problem) = admit(held, &sized, |(name, size, _)| (name, *size));
    let mut files = Vec::new();
    for (.., path) in fit {
        match services.agent_read_files(std::slice::from_ref(path)) {
            Ok(read) => files.extend(read.into_iter().map(Attachment::new)),
            Err(e) => {
                problem.get_or_insert(sentence(&e.message));
            }
        }
    }
    (files, problem)
}

/// A picture from the clipboard. Blocks.
pub fn read_picture(held: &[u64], png: &[u8]) -> Read {
    match cerbo_services::daemon::pasted_picture(png) {
        Ok(file) => {
            let one = [Attachment::new(file)];
            let (fit, problem) = admit(held, &one, |a| (a.name(), a.size()));
            (fit.into_iter().cloned().collect(), problem)
        }
        Err(e) => (vec![], Some(sentence(&e.message))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::prelude::*;

    fn names(held: &[u64], new: &[(&str, u64)]) -> (Vec<String>, Option<String>) {
        let (taken, problem) = admit(held, new, |(n, s)| (n, *s));
        (taken.into_iter().map(|(n, _)| (*n).into()).collect(), problem)
    }

    #[test]
    fn files_that_fit_are_taken_and_the_first_problem_is_told() {
        assert_eq!(names(&[], &[("a.png", 137), ("b.pdf", 2 * MIB)]), (vec!["a.png".into(), "b.pdf".into()], None));
        assert_eq!(
            names(&[], &[("big.bin", MAX_ATTACHMENT_BYTES + 1), ("ok.txt", 1)]),
            (vec!["ok.txt".into()], Some("big.bin is too large: a file may be at most 10 MiB.".into()))
        );
        assert_eq!(
            names(&[9 * MIB, 9 * MIB], &[("c.bin", 3 * MIB), ("d.bin", MIB)]),
            (vec!["d.bin".into()], Some("c.bin does not fit: the files of a message may be 20 MiB together.".into()))
        );
        assert_eq!(
            names(&[1; 9], &[("tenth", 1), ("eleventh", 1)]),
            (vec!["tenth".into()], Some("A message takes at most 10 files.".into()))
        );
    }

    #[test]
    fn sizes_read_short() {
        let texts = [137, 1024, 1434, 2_621_440].map(size_text);
        assert_eq!(texts, ["137 B", "1 KB", "1.4 KB", "2.5 MB"]);
    }

    #[test]
    fn a_picture_has_a_small_copy() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(274, 137).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let file = |name: &str| Attachment::new(MessageFile::from_bytes(name, "", png.get_ref()));
        let size = |a: Attachment| a.thumb().map(|t| (t.width(), t.height()));
        assert_eq!(size(file("Shot.PNG")), Some((96, 48)));
        assert_eq!(size(file("shot.txt")), None);
        for broken in ["broken.png", "broken.svg", "broken.avif"] {
            assert_eq!(size(Attachment::new(MessageFile::from_bytes(broken, "", b"137"))), None, "{broken}");
        }
    }

    /// 274 x 137 pixels of one blue.
    const AVIF: &str = "\
        AAAAIGZ0eXBhdmlmAAAAAGF2aWZtaWYxbWlhZk1BMUEAAADrbWV0YQAAAAAAAAAhaGRscgAAAAAAAAAAcGljdAAAAAAAAAAAAAAA\
        AAAAAAAOcGl0bQAAAAAAAQAAAB5pbG9jAAAAAEQAAAEAAQAAAAEAAAETAAAARAAAAChpaW5mAAAAAAABAAAAGmluZmUCAAAAAAEA\
        AGF2MDFDb2xvcgAAAABqaXBycAAAAEtpcGNvAAAAFGlzcGUAAAAAAAABEgAAAIkAAAAQcGl4aQAAAAADCAgIAAAADGF2MUOBIAAA\
        AAAAE2NvbHJuY2x4AAEADQAGgAAAABdpcG1hAAAAAAAAAAEAAQQBAoMEAAAATG1kYXQSAAoJOCHiMQ0gIaDSMjUTEJi5OmmmmFgA\
        AM/KKceUSCV5EZpoJf31BJa0asW0KTyxc2H4smZnpLn15CH6h0CVV0g0Ug==";

    #[test]
    fn a_drawing_and_an_avif_have_a_small_copy_too() {
        let svg =
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="274" height="137"><path d="M0 0h274v137z"/></svg>"#;
        let avif = MessageFile { name: "shot.avif".into(), data: AVIF.into(), ..Default::default() };
        for file in [MessageFile::from_bytes("plan.svg", "", svg), avif] {
            let name = file.name.clone();
            let thumb = Attachment::new(file).thumb().cloned();
            assert_eq!(thumb.map(|t| (t.width(), t.height())), Some((96, 48)), "{name}");
        }
    }
}
