//! Files and pictures on the clipboard, for pasting into a page or a message.

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::path::PathBuf;

/// What a paste brings when it is not text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pasted {
    /// Files copied in a file manager.
    Files(Vec<PathBuf>),
    /// A picture as PNG.
    Picture(Vec<u8>),
    /// Neither: let the widget paste the text.
    Nothing,
}

/// Some file managers offer only this type: `copy` or `cut`, then a URI a line.
const COPIED_FILES: &str = "x-special/gnome-copied-files";

/// Files win over a picture: a copied image file is often offered as both.
/// Look at [`may_hold`] first when the paste must not wait.
pub async fn pasted(clipboard: &gdk::Clipboard) -> Result<Pasted, glib::Error> {
    let formats = clipboard.formats();
    let files = if holds(&formats, gdk::FileList::static_type(), "text/uri-list") {
        let value = clipboard.read_value_future(gdk::FileList::static_type(), glib::Priority::DEFAULT).await?;
        value.get::<gdk::FileList>().map(|l| paths(l.files())).unwrap_or_default()
    } else if formats.contain_mime_type(COPIED_FILES) {
        let (stream, _) = clipboard.read_future(&[COPIED_FILES], glib::Priority::DEFAULT).await?;
        let out = gio::MemoryOutputStream::new_resizable();
        let flags = gio::OutputStreamSpliceFlags::CLOSE_SOURCE | gio::OutputStreamSpliceFlags::CLOSE_TARGET;
        out.splice_future(&stream, flags, glib::Priority::DEFAULT).await?;
        copied_files(&String::from_utf8_lossy(&out.steal_as_bytes()))
    } else {
        Vec::new()
    };
    if !files.is_empty() {
        return Ok(Pasted::Files(files));
    }
    if !is_picture(&formats) {
        return Ok(Pasted::Nothing);
    }
    let Some(picture) = clipboard.read_texture_future().await? else { return Ok(Pasted::Nothing) };
    let png = relm4::spawn_blocking(move || picture.save_to_png_bytes().to_vec()).await;
    Ok(png.map_or(Pasted::Nothing, Pasted::Picture))
}

/// Whether [`pasted`] may find something; answers at once.
pub fn may_hold(clipboard: &gdk::Clipboard) -> bool {
    let formats = clipboard.formats();
    holds(&formats, gdk::FileList::static_type(), "text/uri-list")
        || formats.contain_mime_type(COPIED_FILES)
        || is_picture(&formats)
}

fn holds(formats: &gdk::ContentFormats, kind: glib::Type, mime: &str) -> bool {
    formats.contains_type(kind) || formats.contain_mime_type(mime)
}

fn is_picture(formats: &gdk::ContentFormats) -> bool {
    formats.contains_type(gdk::Texture::static_type()) || formats.mime_types().iter().any(|m| m.starts_with("image/"))
}

/// Only files of this computer have a path.
fn paths(files: impl IntoIterator<Item = gio::File>) -> Vec<PathBuf> {
    files.into_iter().filter_map(|f| f.path()).collect()
}

fn copied_files(text: &str) -> Vec<PathBuf> {
    let lines = text.lines().map(|l| l.trim_matches(|c: char| c.is_whitespace() || c == '\0'));
    paths(lines.filter(|l| l.starts_with("file:")).map(gio::File::for_uri))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_managers_list_gives_paths() {
        let text = "copy\nfile:///tmp/notes%20137.txt\r\nfile:///tmp/b.png\nhttps://example.org/c.png\0";
        assert_eq!(copied_files(text), [PathBuf::from("/tmp/notes 137.txt"), PathBuf::from("/tmp/b.png")]);
        assert!(copied_files("cut\n").is_empty());
    }
}
