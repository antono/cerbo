//! The files of a message (change `agent-attachments`): the limits, and the
//! ACP block each file becomes for an agent (design D3).

use crate::acp::{AgentCapabilities, ContentBlock, ResourceContents};
use cerbo_core::rpc::{AttachmentInfo, MessageFile, MAX_ATTACHMENTS, MAX_ATTACHMENT_BYTES, MAX_MESSAGE_ATTACHMENT_BYTES};
use std::path::{Path, PathBuf};

/// A file of a message once the daemon holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    pub name: String,
    pub mime_type: String,
    pub bytes: Vec<u8>,
    /// The bytes as they came, base64.
    pub data: String,
}

/// A received file once it is stored in the session's files directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub file: Received,
    pub info: AttachmentInfo,
    pub path: PathBuf,
}

fn mib(bytes: u64) -> u64 {
    bytes / (1024 * 1024)
}

/// Decode the files of a message and check them against the limits; the
/// error says which limit was passed.
pub fn receive(files: Vec<MessageFile>) -> Result<Vec<Received>, String> {
    if files.len() > MAX_ATTACHMENTS {
        return Err(format!("a message takes at most {MAX_ATTACHMENTS} attachments, this one has {}", files.len()));
    }
    let mut total = 0u64;
    let mut out = Vec::with_capacity(files.len());
    for file in files {
        // 4 base64 characters hold 3 bytes: refuse a file that is too large before decoding it.
        if file.data.len() as u64 / 4 * 3 > MAX_ATTACHMENT_BYTES + 3 {
            return Err(format!("the attachment {} is over {} MiB", file.name, mib(MAX_ATTACHMENT_BYTES)));
        }
        let bytes = file.bytes()?;
        if bytes.len() as u64 > MAX_ATTACHMENT_BYTES {
            return Err(format!("the attachment {} is over {} MiB", file.name, mib(MAX_ATTACHMENT_BYTES)));
        }
        total += bytes.len() as u64;
        if total > MAX_MESSAGE_ATTACHMENT_BYTES {
            return Err(format!("the attachments of a message may be {} MiB together at most", mib(MAX_MESSAGE_ATTACHMENT_BYTES)));
        }
        let name = if file.name.trim().is_empty() { "file".to_string() } else { file.name.trim().to_string() };
        let mime_type = media_type(&name, &file.mime_type);
        out.push(Received { name, mime_type, bytes, data: file.data });
    }
    Ok(out)
}

/// The media type of a file: the client's, else by the name's extension,
/// else `application/octet-stream`.
pub fn media_type(name: &str, given: &str) -> String {
    let given = given.trim().to_ascii_lowercase();
    if !given.is_empty() {
        return given;
    }
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "md" | "markdown" => "text/markdown",
        "txt" | "log" => "text/plain",
        "csv" => "text/csv",
        "json" => "application/json",
        "toml" => "application/toml",
        "html" | "htm" => "text/html",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" => "audio/ogg",
        "m4a" => "audio/mp4",
        _ => "application/octet-stream",
    }
    .to_string()
}

/// The picture types an agent takes as an image block.
const PICTURES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

/// What a file is to an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Audio,
    Text,
    Other,
}

pub fn kind(mime_type: &str, bytes: &[u8]) -> Kind {
    if PICTURES.contains(&mime_type) {
        Kind::Picture
    } else if mime_type.starts_with("audio/") {
        Kind::Audio
    } else if !mime_type.starts_with("image/") && !mime_type.starts_with("video/") && !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok() {
        Kind::Text
    } else {
        Kind::Other
    }
}

/// `file://` and the path, percent-encoded.
pub fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for &b in path.to_string_lossy().as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            uri.push(b as char);
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri
}

/// What the message text says about its files (change
/// `agent-attachment-tools`): one line per file with the stored path, so an
/// agent that got a picture as an image block still knows where the file is
/// and can pass it to `attachment_create`. `None` without files.
pub fn note(stored: &[Stored]) -> Option<String> {
    if stored.is_empty() {
        return None;
    }
    let mut note = String::from(
        "Files sent with this message, stored outside the vault (attachment_create with `file` adds one to the vault):",
    );
    for file in stored {
        note.push_str(&format!(
            "\n- {} ({}, {} bytes): {}",
            file.info.name,
            file.info.mime_type,
            file.info.size,
            file.path.display()
        ));
    }
    Some(note)
}

/// The block an agent with `caps` gets for a stored file: the richest form it
/// declared, else a link to the stored file.
pub fn block(stored: &Stored, caps: &AgentCapabilities) -> ContentBlock {
    let file = &stored.file;
    let uri = file_uri(&stored.path);
    let mime = file.mime_type.clone();
    match kind(&mime, &file.bytes) {
        Kind::Picture if caps.prompt.image => ContentBlock::Image { data: file.data.clone(), mime_type: mime, uri: Some(uri) },
        Kind::Audio if caps.prompt.audio => ContentBlock::Audio { data: file.data.clone(), mime_type: mime },
        Kind::Text if caps.prompt.embedded_context => ContentBlock::Resource {
            resource: ResourceContents::Text { uri, text: String::from_utf8_lossy(&file.bytes).into_owned(), mime_type: Some(mime) },
        },
        _ => ContentBlock::ResourceLink {
            name: file.name.clone(),
            uri,
            mime_type: Some(mime),
            size: Some(file.bytes.len() as u64),
            title: Some(file.name.clone()),
            description: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(name: &str, mime: &str, bytes: &[u8]) -> Stored {
        let file = receive(vec![MessageFile::from_bytes(name, mime, bytes)]).unwrap().remove(0);
        let info = AttachmentInfo { name: file.name.clone(), mime_type: file.mime_type.clone(), size: bytes.len() as u64, file: format!("1-{name}") };
        Stored { file, info, path: PathBuf::from(format!("/data/my sessions/s.files/1-{name}")) }
    }

    fn caps(image: bool, audio: bool, embedded: bool) -> AgentCapabilities {
        let mut caps = AgentCapabilities::default();
        caps.prompt.image = image;
        caps.prompt.audio = audio;
        caps.prompt.embedded_context = embedded;
        caps
    }

    #[test]
    fn a_picture_is_an_image_block_or_a_link() {
        let shot = stored("shot.png", "image/png", &[137, 80, 78, 71]);
        assert_eq!(
            block(&shot, &caps(true, false, false)),
            ContentBlock::Image { data: "iVBORw==".into(), mime_type: "image/png".into(), uri: Some("file:///data/my%20sessions/s.files/1-shot.png".into()) }
        );
        let ContentBlock::ResourceLink { name, uri, mime_type, size, .. } = block(&shot, &caps(false, true, true)) else { panic!("not a link") };
        assert_eq!((name.as_str(), uri.as_str(), mime_type.as_deref(), size), ("shot.png", "file:///data/my%20sessions/s.files/1-shot.png", Some("image/png"), Some(4)));
    }

    #[test]
    fn text_is_embedded_and_a_pdf_is_always_a_link() {
        let notes = stored("notes.txt", "", "net 137 days".as_bytes());
        let ContentBlock::Resource { resource: ResourceContents::Text { text, mime_type, .. } } = block(&notes, &caps(false, false, true)) else {
            panic!("not embedded")
        };
        assert_eq!((text.as_str(), mime_type.as_deref()), ("net 137 days", Some("text/plain")));
        assert!(matches!(block(&notes, &caps(true, true, false)), ContentBlock::ResourceLink { .. }));
        let pdf = stored("report.pdf", "", b"%PDF-1.7\0\xff");
        let ContentBlock::ResourceLink { mime_type, size, .. } = block(&pdf, &caps(true, true, true)) else { panic!("not a link") };
        assert_eq!((mime_type.as_deref(), size), (Some("application/pdf"), Some(10)));
        // A picture type the agents do not take as an image (SVG is text, but an image).
        assert!(matches!(block(&stored("a.svg", "", b"<svg/>"), &caps(true, true, true)), ContentBlock::ResourceLink { .. }));
        let voice = stored("voice.ogg", "audio/ogg", &[1, 2, 3]);
        assert!(matches!(block(&voice, &caps(false, true, false)), ContentBlock::Audio { .. }));
        assert!(matches!(block(&voice, &caps(true, false, true)), ContentBlock::ResourceLink { .. }));
    }

    #[test]
    fn the_limits_are_named() {
        let small = |n: usize| MessageFile::from_bytes(format!("f{n}"), "", b"x");
        assert!(receive((0..MAX_ATTACHMENTS).map(small).collect()).is_ok());
        assert!(receive((0..=MAX_ATTACHMENTS).map(small).collect()).unwrap_err().contains("at most 10 attachments"));
        let big = vec![0u8; MAX_ATTACHMENT_BYTES as usize + 1];
        assert!(receive(vec![MessageFile::from_bytes("big.bin", "", &big)]).unwrap_err().contains("big.bin is over 10 MiB"));
        let part = vec![0u8; 7 * 1024 * 1024];
        let three = (0..3).map(|n| MessageFile::from_bytes(format!("p{n}"), "", &part)).collect();
        assert!(receive(three).unwrap_err().contains("20 MiB together"));
        assert_eq!(receive(vec![MessageFile::from_bytes(" ", "", b"x")]).unwrap()[0].name, "file");
    }
}
