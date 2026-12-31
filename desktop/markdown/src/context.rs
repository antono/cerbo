//! What links, pictures and annotations of a page mean in the open vault.

use cerbo_core::uri;
use cerbo_core::vault::VaultObject;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

/// Said about an attachment whose bytes were never downloaded.
pub const NOT_DOWNLOADED: &str = "Not downloaded: its bytes are still on the LFS server; the next sync downloads it";

/// A copy of what the renderer needs to know about the vault. Make a new one
/// when the vault's lists change and set it: only blocks that look different
/// are drawn again.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Context {
    /// The open vault's id: `cerbo://<id>/<uuid>` is an object of it.
    pub vault: String,
    /// `None` until they were read: an annotation is not called unknown then.
    pub prefixes: Option<BTreeMap<String, String>>,
    /// The folder of `assets/x.png` in pages of the old layout.
    pub assets: Option<PathBuf>,
    objects: HashMap<String, Object>,
}

#[derive(Debug, Clone, PartialEq)]
struct Object {
    title: String,
    file: Option<PathBuf>,
    not_downloaded: bool,
}

/// What a link opens.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LinkTarget {
    /// An object of the open vault; whether it still exists is for the opener
    /// to find out.
    Object { uuid: String, not_downloaded: bool },
    /// An object of another vault.
    Foreign { vault: String, uuid: String },
    /// For the system: http, https, mailto, tel or tg.
    Web(String),
    /// `#id` of a heading of the same page.
    Heading(String),
    /// Nothing opens: relative paths, unknown schemes, files of the old layout.
    Dead(String),
}

/// What an image shows.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ImageSource {
    File(PathBuf),
    /// To be loaded from the web.
    Web(String),
    /// Its bytes are not here yet.
    NotDownloaded {
        label: String,
    },
    /// An object the lists do not know; they may be older than the page.
    Unknown {
        uuid: String,
    },
    /// Nothing Cerbo can load.
    Dead(String),
}

/// What an annotation's type means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MentionType {
    Known {
        iri: String,
    },
    UnknownPrefix,
    /// The prefixes were not read yet.
    NotLoaded,
}

/// The schemes that open in another application.
pub fn opens_outside(url: &str) -> bool {
    let scheme = url.split(':').next().unwrap_or("").to_ascii_lowercase();
    url.len() > scheme.len() + 1 && matches!(scheme.as_str(), "http" | "https" | "mailto" | "tel" | "tg")
}

impl Context {
    /// `objects` as `cerbo_core::vault::list_vault_objects` gives them.
    pub fn new(vault: &str, objects: &[VaultObject]) -> Self {
        let known = |o: &VaultObject| Object {
            title: o.title.clone(),
            file: o.file.as_ref().map(PathBuf::from),
            not_downloaded: o.not_downloaded,
        };
        Self {
            vault: vault.into(),
            objects: objects.iter().map(|o| (o.uuid.clone(), known(o))).collect(),
            ..Default::default()
        }
    }

    pub fn link(&self, url: &str) -> LinkTarget {
        if let Some(id) = url.strip_prefix('#').filter(|id| !id.is_empty()) {
            return LinkTarget::Heading(cerbo_core::http::percent_decode(id).unwrap_or_else(|_| id.into()));
        }
        if let Some(uuid) = uri::object_uuid_in(url, &self.vault) {
            let not_downloaded = self.objects.get(&uuid).is_some_and(|o| o.not_downloaded);
            return LinkTarget::Object { uuid, not_downloaded };
        }
        if let Some(object) = uri::parse_object(url)
            && let (Some(vault), None) = (object.vault, object.fragment)
        {
            return LinkTarget::Foreign { vault, uuid: object.uuid };
        }
        if opens_outside(url) { LinkTarget::Web(url.into()) } else { LinkTarget::Dead(url.into()) }
    }

    pub fn image(&self, src: &str, alt: &str) -> ImageSource {
        if let Some(uuid) = uri::object_uuid_in(src, &self.vault) {
            return match self.objects.get(&uuid) {
                Some(o) if o.not_downloaded => {
                    let name = [alt, &o.title, "Attachment"].into_iter().find(|n| !n.is_empty()).unwrap_or_default();
                    ImageSource::NotDownloaded { label: format!("{name}: not downloaded") }
                }
                Some(Object { file: Some(file), .. }) => ImageSource::File(file.clone()),
                _ => ImageSource::Unknown { uuid },
            };
        }
        if let Some(name) = src.strip_prefix("./").unwrap_or(src).strip_prefix("assets/") {
            let name = cerbo_core::http::percent_decode(name).unwrap_or_else(|_| name.into());
            return self.asset(&name);
        }
        if src.starts_with("http://") || src.starts_with("https://") {
            return ImageSource::Web(src.into());
        }
        ImageSource::Dead(src.into())
    }

    /// A file of the old layout; stays below the assets folder.
    fn asset(&self, name: &str) -> ImageSource {
        let inside = std::path::Path::new(name).components().all(|c| matches!(c, std::path::Component::Normal(_)));
        match &self.assets {
            Some(folder) if inside => ImageSource::File(folder.join(name)),
            _ => ImageSource::Dead(format!("assets/{name}")),
        }
    }

    pub fn mention(&self, prefix: &str, local: &str) -> MentionType {
        match &self.prefixes {
            None => MentionType::NotLoaded,
            Some(map) => match map.get(prefix) {
                Some(namespace) => MentionType::Known { iri: format!("{namespace}{local}") },
                None => MentionType::UnknownPrefix,
            },
        }
    }

    /// The tooltip of an annotation: its type, then what it means here.
    pub fn mention_tip(&self, prefix: &str, local: &str) -> String {
        match self.mention(prefix, local) {
            MentionType::Known { iri } => format!("{prefix}:{local}\n{iri}"),
            MentionType::UnknownPrefix => format!("{prefix}:{local}\nUnknown prefix \"{prefix}\" in this vault"),
            MentionType::NotLoaded => format!("{prefix}:{local}"),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const VAULT: &str = "b2c3bff2-312f-4636-b26b-ff2d8352b55c";
    pub const NOTE: &str = "97f85146-9978-4718-83fe-ee13324ce92b";
    pub const MEMORY: &str = "97f85146-9978-4718-83fe-ee13324ce137";
    pub const PICTURE: &str = "00000000-0000-4000-8000-000000000137";
    pub const MISSING: &str = "00000000-0000-4000-8000-000000000138";

    pub fn context() -> Context {
        let object = |uuid: &str, title: &str, kind: &str, file: Option<&str>, not_downloaded| VaultObject {
            uuid: uuid.into(),
            title: title.into(),
            object_type: kind.into(),
            file: file.map(Into::into),
            not_downloaded,
        };
        let mut cx = Context::new(
            VAULT,
            &[
                object(MEMORY, "Berlin", "Memory", None, false),
                object(NOTE, "Berlin", "Note", None, false),
                object(PICTURE, "dot.png", "Attachment", Some("/v/dot.png"), false),
                object(MISSING, "far.png", "Attachment", None, true),
            ],
        );
        cx.prefixes = Some([("schema".to_string(), "https://schema.org/".to_string())].into());
        cx.assets = Some("/v/page/assets".into());
        cx
    }

    #[test]
    fn links_by_what_they_open() {
        let cx = context();
        let object = |uuid: &str, not_downloaded| LinkTarget::Object { uuid: uuid.into(), not_downloaded };
        assert_eq!(cx.link(&format!("cerbo:///{NOTE}")), object(NOTE, false));
        assert_eq!(cx.link(&format!("cerbo://{VAULT}/{NOTE}")), object(NOTE, false));
        assert_eq!(cx.link(&format!("cerbo:///{MISSING}")), object(MISSING, true));
        assert_eq!(
            cx.link(&format!("cerbo://{NOTE}/{MEMORY}")),
            LinkTarget::Foreign { vault: NOTE.into(), uuid: MEMORY.into() }
        );
        assert_eq!(cx.link("#Z%C3%BCrich"), LinkTarget::Heading("Zürich".into()));
        for url in ["https://x.test", "HTTP://x.test", "mailto:a@b.c", "tel:137", "tg://resolve?domain=x"] {
            assert_eq!(cx.link(url), LinkTarget::Web(url.into()));
        }
        for url in [
            "",
            "#",
            "page.md",
            "assets/x.pdf",
            "javascript:x",
            "file:///etc/passwd",
            "https:",
            &format!("cerbo://{NOTE}"),
            &format!("cerbo://objects/{NOTE}"),
            &format!("cerbo:///{NOTE}#Term"),
            "cerbo://system/ontology/slug",
        ] {
            assert_eq!(cx.link(url), LinkTarget::Dead(url.into()), "{url}");
        }
    }

    #[test]
    fn images_by_where_they_come_from() {
        let cx = context();
        let file = |p: &str| ImageSource::File(p.into());
        assert_eq!(cx.image(&format!("cerbo:///{PICTURE}"), "x"), file("/v/dot.png"));
        assert_eq!(cx.image("assets/a%20b.png", ""), file("/v/page/assets/a b.png"));
        assert_eq!(cx.image("./assets/b.png", ""), file("/v/page/assets/b.png"));
        assert_eq!(cx.image("assets/../../x", ""), ImageSource::Dead("assets/../../x".into()));
        let missing = |alt| cx.image(&format!("cerbo:///{MISSING}"), alt);
        assert_eq!(missing(""), ImageSource::NotDownloaded { label: "far.png: not downloaded".into() });
        assert_eq!(missing("Map"), ImageSource::NotDownloaded { label: "Map: not downloaded".into() });
        assert_eq!(cx.image(&format!("cerbo:///{VAULT}"), ""), ImageSource::Unknown { uuid: VAULT.into() });
        assert_eq!(cx.image("https://x.test/a.png", ""), ImageSource::Web("https://x.test/a.png".into()));
        assert_eq!(cx.image("a.png", ""), ImageSource::Dead("a.png".into()));
    }

    #[test]
    fn annotations_say_what_they_mean() {
        let mut cx = context();
        assert_eq!(cx.mention_tip("schema", "Place"), "schema:Place\nhttps://schema.org/Place");
        assert_eq!(cx.mention_tip("nope", "Thing"), "nope:Thing\nUnknown prefix \"nope\" in this vault");
        cx.prefixes = None;
        assert_eq!(cx.mention_tip("nope", "Thing"), "nope:Thing");
    }
}
