//! Files dropped or pasted into a page: how they are named, and what a drag
//! from another program holds.

use gtk::glib;
use regex::Regex;
use std::path::PathBuf;
use std::sync::LazyLock;

/// Shown in the page; everything else becomes a link.
const PICTURES: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp"];

const TYPES: [(&str, &str); 9] = [
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/gif", "gif"),
    ("image/webp", "webp"),
    ("image/svg+xml", "svg"),
    ("image/bmp", "bmp"),
    ("text/html", "html"),
    ("text/plain", "txt"),
    ("application/pdf", "pdf"),
];

/// Something to store as an attachment of the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    File(PathBuf),
    /// To be downloaded; the name is for one the address does not give.
    Web {
        url: String,
        fallback: String,
    },
    Bytes {
        name: String,
        bytes: Vec<u8>,
    },
}

impl Item {
    /// What a message calls it.
    pub fn name(&self) -> String {
        match self {
            Item::File(path) => file_name(path),
            Item::Web { url, .. } => url.clone(),
            Item::Bytes { name, .. } => name.clone(),
        }
    }
}

pub fn file_name(path: &std::path::Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

fn extension(name: &str) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[dot + 1..].to_lowercase(),
        _ => String::new(),
    }
}

pub fn is_picture(name: &str) -> bool {
    PICTURES.contains(&extension(name).as_str())
}

pub fn reference(name: &str, uuid: &str) -> String {
    cerbo_ui::markdown_link(name, uuid, is_picture(name))
}

/// `dropped-20261107-131415.png`, for data without a name.
pub fn fragment_name(mime: &str, how: &str, now: &gtk::glib::DateTime) -> String {
    let mime = mime.split(';').next().unwrap_or("").trim().to_lowercase();
    let end = TYPES.iter().find(|t| t.0 == mime).map(|t| format!(".{}", t.1)).unwrap_or_default();
    let stamp = now.format("%Y%m%d-%H%M%S").map(String::from).unwrap_or_default();
    format!("{how}-{stamp}{end}")
}

/// The types of image data a drop is read as, best first.
pub fn picture_types() -> impl Iterator<Item = &'static str> {
    TYPES.iter().map(|t| t.0).filter(|t| t.starts_with("image/"))
}

pub fn is_web(url: &str) -> bool {
    let lower = url.trim().to_lowercase();
    ["http://", "https://"].iter().any(|s| lower.len() > s.len() && lower.starts_with(s))
        && !url.trim().contains(char::is_whitespace)
}

/// The addresses of a `text/uri-list` (RFC 2483), comments left out.
pub fn uris(list: &str) -> impl Iterator<Item = &str> {
    list.lines().map(|l| l.trim_matches(['\0', ' ', '\t'])).filter(|l| !l.is_empty() && !l.starts_with('#'))
}

static COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->").expect("constant"));
static FRAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)</?(?:meta|html|head|body|a)\b[^>]*>").expect("constant"));
static IMAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<img\b[^>]*>").expect("constant"));
static SOURCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\ssrc\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#).expect("constant"));

/// The address of the picture when HTML dragged out of a web page is nothing
/// but that picture.
pub fn picture_in(html: &str) -> Option<String> {
    let bare = COMMENT.replace_all(html, "");
    let bare = FRAME.replace_all(&bare, "");
    let mut images = IMAGE.find_iter(&bare);
    let image = images.next()?;
    let alone = images.next().is_none()
        && bare[..image.start()].trim().is_empty()
        && bare[image.end()..].trim_matches(|c: char| c.is_whitespace() || c == '\0').is_empty();
    let source = SOURCE.captures(image.as_str()).filter(|_| alone)?;
    let url = source.iter().skip(1).flatten().next()?.as_str();
    let mut url = url.to_string();
    for (entity, c) in [("&quot;", "\""), ("&#39;", "'"), ("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&")] {
        url = url.replace(entity, c);
    }
    is_web(&url).then(|| url.trim().to_string())
}

/// The message after storing `stored` files whose page went away meanwhile.
pub fn too_late(stored: usize) -> String {
    let files = if stored == 1 { "attachment" } else { "attachments" };
    let them = if stored == 1 { "it" } else { "they" };
    format!("Stored {stored} {files}, but the page changed before {them} could be linked")
}

/// The folder that a page of this title had in vaults of the old layout, where
/// its `assets/x.png` are.
pub fn title_slug(title: &str) -> String {
    let plain = glib::normalize(title.to_lowercase(), glib::NormalizeMode::All);
    let kept: String = plain
        .chars()
        .filter_map(|c| match c {
            'a'..='z' | '0'..='9' => Some(c),
            c if c == '-' || c.is_whitespace() => Some('-'),
            _ => None,
        })
        .collect();
    kept.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_of_the_old_layout_is_the_title_in_plain_letters() {
        assert_eq!(title_slug("Test Page"), "test-page");
        assert_eq!(title_slug("  Café -- 137! "), "cafe-137");
        assert_eq!(title_slug("Ж"), "");
    }

    #[test]
    fn pictures_are_shown_and_the_rest_is_linked() {
        assert_eq!(reference("photo.png", "u"), "![photo.png](cerbo:///u)");
        assert_eq!(reference("Shot.JPEG", "u"), "![Shot.JPEG](cerbo:///u)");
        assert_eq!(reference("report.pdf", "u"), "[report.pdf](cerbo:///u)");
        assert_eq!(reference("a [137] b.txt", "u"), r"[a \[137\] b.txt](cerbo:///u)");
        for name in ["a.png", "a.jpg", "a.jpeg", "a.gif", "a.webp", "a.svg", "A.BMP"] {
            assert!(is_picture(name), "{name}");
        }
        for name in ["a.pdf", "a.html", "png", ".png", "a.png.txt"] {
            assert!(!is_picture(name), "{name}");
        }
    }

    #[test]
    fn data_without_a_name_gets_the_time() {
        let now = gtk::glib::DateTime::from_utc(2026, 11, 7, 13, 14, 15.0).unwrap();
        assert_eq!(fragment_name("image/png", "pasted", &now), "pasted-20261107-131415.png");
        assert_eq!(fragment_name("text/plain;charset=utf-8", "dropped", &now), "dropped-20261107-131415.txt");
        assert_eq!(fragment_name("application/x-unknown", "dropped", &now), "dropped-20261107-131415");
    }

    #[test]
    fn a_dragged_picture_is_known_by_its_html() {
        let image = r#"<meta charset="utf-8"><a href="https://x.test"><img alt="x" src="https://x.test/a.png?a=1&amp;b=2"></a>"#;
        assert_eq!(picture_in(image).as_deref(), Some("https://x.test/a.png?a=1&b=2"));
        assert_eq!(
            picture_in("<!--StartFragment--><img src='https://x.test/b'><!--EndFragment-->").as_deref(),
            Some("https://x.test/b")
        );
        for html in ["<p>137</p>", "<img src='https://x.test/a.png'> and text", "<img src='a.png'>", "<img><img>"] {
            assert_eq!(picture_in(html), None, "{html}");
        }
    }

    #[test]
    fn addresses_of_a_list() {
        let list = "# copied\r\nhttps://x.test/a.png\r\n\r\nfile:///tmp/137\0";
        assert_eq!(uris(list).collect::<Vec<_>>(), ["https://x.test/a.png", "file:///tmp/137"]);
        assert!(is_web("HTTPS://x.test") && !is_web("https://") && !is_web("https://a b") && !is_web("ftp://x"));
    }

    #[test]
    fn a_page_that_went_away() {
        assert_eq!(too_late(1), "Stored 1 attachment, but the page changed before it could be linked");
        assert_eq!(too_late(137), "Stored 137 attachments, but the page changed before they could be linked");
    }
}
