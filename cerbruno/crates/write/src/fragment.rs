//! What a drop or the clipboard holds, and what it is called in the vault.

use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use cerbo_core::{http, uri};
use regex::Regex;

use crate::picker;

/// Something to store as an attachment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    File(PathBuf),
    Web(String),
    Bytes {
        name: String,
        bytes: Vec<u8>,
    },
    /// Something that is neither a file nor on the web.
    Refused(String),
}

/// What another program offers of one thing.
#[derive(Debug, Default)]
pub struct Fragment {
    /// `text/uri-list`
    pub uris: String,
    pub html: String,
    pub text: String,
}

/// What pictures are offered as, and the extension of each.
pub const PICTURES: [(&str, &str); 6] = [
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/gif", "gif"),
    ("image/webp", "webp"),
    ("image/svg+xml", "svg"),
    ("image/bmp", "bmp"),
];

impl Fragment {
    /// What to store of it, the most telling form first.
    pub fn items(self) -> Vec<Item> {
        let uris = uris(&self.uris);
        let files: Vec<Item> = uris
            .iter()
            .filter_map(|uri| file(uri))
            .map(Item::File)
            .collect();
        if !files.is_empty() {
            return files;
        }
        if let Some(address) = self.picture() {
            return match address.strip_prefix("data:") {
                Some(data) => data_item(data).into_iter().collect(),
                None => vec![Item::Web(address)],
            };
        }
        if let Some(other) = uris.iter().find(|uri| !on_the_web(uri)) {
            return vec![Item::Refused((*other).to_owned())];
        }
        let bytes = |text: String, extension| Item::Bytes {
            name: made_name("dropped", extension),
            bytes: text.into_bytes(),
        };
        if !self.html.trim().is_empty() {
            return vec![bytes(self.html, "html")];
        }
        if !self.text.is_empty() {
            return vec![bytes(self.text, "txt")];
        }
        let web = uris.into_iter().map(|uri| Item::Web(uri.to_owned()));
        web.collect()
    }

    /// The address of a picture dragged out of a web page: HTML that is one
    /// `<img>`, or a link to a file that is a picture.
    fn picture(&self) -> Option<String> {
        if !self.html.trim().is_empty() {
            let rest = SCAFFOLD.replace_all(&self.html, "");
            let mut pictures = IMG.find_iter(&rest);
            let (picture, None) = (pictures.next()?, pictures.next()) else {
                return None;
            };
            if !rest.replace(picture.as_str(), "").trim().is_empty() {
                return None;
            }
            let found = SRC.captures(picture.as_str())?;
            let source = (1..4).find_map(|i| found.get(i))?.as_str();
            let source = without_entities(source).trim().to_owned();
            let data = source.starts_with("data:image/");
            return (data || on_the_web(&source)).then_some(source);
        }
        let first = *uris(&self.uris).first()?;
        let path = first.split(['?', '#']).next().unwrap_or(first);
        (on_the_web(first) && is_picture(path)).then(|| first.to_owned())
    }
}

/// What browsers put around a dragged picture.
static SCAFFOLD: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = r"(?is)<!--.*?-->|</?(?:meta|html|head|body|a)\b[^>]*>";
    Regex::new(pattern).expect("a valid pattern")
});
static IMG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<img\b[^>]*>").expect("a valid pattern"));
static SRC: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = r#"(?i)\ssrc\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#;
    Regex::new(pattern).expect("a valid pattern")
});

/// The few entities browsers write in an attribute.
fn without_entities(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The addresses of a list, one per line; `#` begins a comment.
fn uris(list: &str) -> Vec<&str> {
    let lines = list
        .lines()
        .map(|line| line.trim_matches(['\0', ' ', '\t', '\r']));
    lines
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

/// The path of a `file://` address on this computer.
fn file(uri: &str) -> Option<PathBuf> {
    let rest = uri.trim().strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let path = rest.split(['?', '#']).next()?;
    let path = http::percent_decode(path).ok()?;
    path.starts_with('/').then(|| PathBuf::from(path))
}

fn on_the_web(uri: &str) -> bool {
    let rest = uri
        .strip_prefix("https://")
        .or_else(|| uri.strip_prefix("http://"));
    rest.is_some_and(|rest| !rest.is_empty() && !rest.contains(char::is_whitespace))
}

/// The bytes of a `data:image/…` address, without the `data:`.
fn data_item(data: &str) -> Option<Item> {
    let (kind, content) = data.split_once(',')?;
    let mut parts = kind.split(';');
    let mime = parts.next()?;
    let bytes = if parts.any(|p| p.eq_ignore_ascii_case("base64")) {
        base64(content)?
    } else {
        http::percent_decode(content).ok()?.into_bytes()
    };
    let known = PICTURES.iter().find(|(m, _)| *m == mime);
    let name = made_name("dropped", known.map_or("", |(_, extension)| extension));
    Some(Item::Bytes { name, bytes })
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut held, mut bits) = (0u32, 0);
    let digits = text.bytes().filter(|b| !b.is_ascii_whitespace());
    for digit in digits.take_while(|b| *b != b'=') {
        let value = match digit {
            b'A'..=b'Z' => digit - b'A',
            b'a'..=b'z' => digit - b'a' + 26,
            b'0'..=b'9' => digit - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = held << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(bytes)
}

fn is_picture(name: &str) -> bool {
    let extension = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    extension.is_some_and(|e| e == "jpeg" || PICTURES.iter().any(|(_, known)| *known == e))
}

/// How the text refers to the attachment.
pub fn reference(name: &str, uuid: &str) -> String {
    let link = picker::link(name, &uri::local(uuid));
    if is_picture(name) {
        format!("!{link}")
    } else {
        link
    }
}

/// A name for what has none: `dropped-20261231-131415.txt`.
pub fn made_name(what: &str, extension: &str) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let stamp = stamp(now.map_or(0, |d| d.as_secs()));
    match extension {
        "" => format!("{what}-{stamp}"),
        _ => format!("{what}-{stamp}.{extension}"),
    }
}

/// `20261231-131415`, in UTC: this crate has no time zones.
fn stamp(seconds: u64) -> String {
    let (days, time) = (seconds / 86_400, seconds % 86_400);
    // The calendar repeats every 400 years of 146 097 days; its years begin in
    // March, so that the leap day is the last one.
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let date = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = era * 400 + year + u64::from(month <= 2);
    let (hour, minute, second) = (time / 3600, time / 60 % 60, time % 60);
    format!("{year}{month:02}{date:02}-{hour:02}{minute:02}{second:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(uris: &str, html: &str, text: &str) -> Vec<Item> {
        let fragment = Fragment {
            uris: uris.into(),
            html: html.into(),
            text: text.into(),
        };
        fragment.items()
    }

    /// The extension and the content of what is stored from memory.
    fn bytes(items: &[Item]) -> (&str, &[u8]) {
        let [Item::Bytes { name, bytes }] = items else {
            panic!("{items:?}");
        };
        assert!(name.starts_with("dropped-"), "{name}");
        (name.rsplit_once('.').unwrap().1, bytes)
    }

    #[test]
    fn the_most_telling_form_is_taken() {
        let list = "# two\r\nfile:///tmp/a%20b.txt\r\nfile://localhost/tmp/c\r\n";
        let files = ["/tmp/a b.txt", "/tmp/c"].map(|p| Item::File(p.into()));
        assert_eq!(items(list, "<b>x</b>", "x"), files);

        let page = "https://example.com/137";
        let img = r#"<meta charset="utf-8"><a href="x"><img alt="" src="https://example.com/a?b=1&amp;c=2"></a>"#;
        let web = |uri: &str| vec![Item::Web(uri.into())];
        assert_eq!(items(page, img, "x"), web("https://example.com/a?b=1&c=2"));
        let picture = "https://example.com/a.PNG?x";
        assert_eq!(items(picture, "", "x"), web(picture));

        assert_eq!(
            bytes(&items(page, "<b>x</b>", "x")),
            ("html", &b"<b>x</b>"[..])
        );
        assert_eq!(bytes(&items(page, "", "x")), ("txt", &b"x"[..]));
        assert_eq!(items(page, "", ""), web(page));
        assert_eq!(items("", "", ""), []);
        let refused = [Item::Refused("sftp://host/a".into())];
        assert_eq!(items("sftp://host/a", "", "sftp://host/a"), refused);
    }

    #[test]
    fn a_picture_can_be_in_its_address() {
        let html = "<img src='data:image/png;base64,TWFu MTM3'>";
        assert_eq!(bytes(&items("", html, "")), ("png", &b"Man137"[..]));
        let html = "<img src='data:image/svg+xml,%3Csvg/%3E'>";
        assert_eq!(bytes(&items("", html, "")), ("svg", &b"<svg/>"[..]));
        assert_eq!(base64("TWE=").unwrap(), b"Ma");
        assert_eq!(base64("T*"), None);
    }

    #[test]
    fn names() {
        assert_eq!(stamp(0), "19700101-000000");
        assert_eq!(stamp(951_782_400), "20000229-000000");
        assert_eq!(stamp(1_798_722_855), "20261231-131415");
        assert_eq!(reference("a[1].JPEG", "u"), r"![a\[1\].JPEG](cerbo:///u)");
        assert_eq!(reference("a.pdf", "u"), "[a.pdf](cerbo:///u)");
    }
}
