//! What a link names and what opening it does. Pages, agent replies, canvases
//! and links from other programs all use these rules.

use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_core::uri;
use cerbo_core::view::ViewMeta;

/// A `cerbo:` address. Uuids are lowercase; `vault: None` is the open vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CerboUri {
    Object {
        vault: Option<String>,
        uuid: String,
    },
    /// A term of a vocabulary, `…#Recipe`. No link to a page.
    Term {
        vault: Option<String>,
        uuid: String,
        term: String,
    },
    /// Cerbo's own names: what follows `cerbo://system/`.
    System {
        path: String,
    },
}

impl CerboUri {
    /// `None` for anything that is not one of the three forms.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if let Some(path) = text.strip_prefix(uri::SYSTEM) {
            let valid = !path.is_empty() && !path.contains(char::is_whitespace);
            return valid.then(|| Self::System { path: path.into() });
        }
        let uri::ObjectRef { vault, uuid, fragment } = uri::parse_object(text)?;
        match fragment {
            None => Some(Self::Object { vault, uuid }),
            Some(term) if term.is_empty() || term.contains(|c: char| c == '#' || c.is_whitespace()) => None,
            Some(term) => Some(Self::Term { vault, uuid, term }),
        }
    }
}

/// What following a link in a page, a reply or a canvas does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    /// An object of the open vault, which may not exist.
    Object(String),
    /// An object of another vault.
    Foreign { vault: String, uuid: String },
    /// An address for the system's browser or mail program.
    Web(String),
    /// A heading of the same page, still percent-encoded.
    Heading(String),
    /// Nothing Cerbo opens: a relative path, a term, a `file:` address.
    Nothing,
}

/// Read the address of a link found in vault `open_vault`.
pub fn link_target(href: &str, open_vault: &str) -> LinkTarget {
    let href = href.trim();
    if is_web_link(href) {
        return LinkTarget::Web(href.into());
    }
    if let Some(heading) = href.strip_prefix('#').filter(|h| !h.is_empty()) {
        return LinkTarget::Heading(heading.into());
    }
    match CerboUri::parse(href) {
        Some(CerboUri::Object { vault: Some(vault), uuid }) if !vault.eq_ignore_ascii_case(open_vault) => {
            LinkTarget::Foreign { vault, uuid }
        }
        Some(CerboUri::Object { uuid, .. }) => LinkTarget::Object(uuid),
        _ => LinkTarget::Nothing,
    }
}

/// Whether `href` leaves the app: a web, mail, phone or Telegram address.
pub fn is_web_link(href: &str) -> bool {
    href.trim().split_once(':').is_some_and(|(scheme, _)| {
        ["http", "https", "mailto", "tel", "tg"].iter().any(|s| scheme.eq_ignore_ascii_case(s))
    })
}

/// The vault and object a link from another program opens; `None` is the open
/// vault. A term opens its vocabulary. The error is for the person.
pub fn system_link(href: &str) -> Result<(Option<String>, String), String> {
    match CerboUri::parse(href) {
        Some(CerboUri::Object { vault, uuid } | CerboUri::Term { vault, uuid, .. }) => Ok((vault, uuid)),
        _ => Err(format!("Cerbo cannot open the link {}: it names no object of a vault.", href.trim())),
    }
}

/// How an object opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenTarget {
    /// In the page editor: a page or an agent's memory.
    Page(String),
    /// In a viewer of the app.
    Viewer(String),
    /// A file for the system's default program.
    Attachment { uuid: String, title: String },
    /// As the sidebar's tree.
    View(String),
    /// Nothing of this vault has the uuid.
    Missing(String),
}

/// `has_viewer` says whether the app shows an object itself.
pub fn open_target(
    uuid: &str,
    objects: &[ObjectEntry],
    views: &[ViewMeta],
    has_viewer: impl Fn(&ObjectEntry) -> bool,
) -> OpenTarget {
    let uuid = uuid.to_lowercase();
    let object = objects.iter().find(|o| o.uuid == uuid);
    match object {
        Some(o) if is_page(o) => OpenTarget::Page(uuid),
        Some(o) if has_viewer(o) => OpenTarget::Viewer(uuid),
        Some(o) if o.object_type == ObjectType::Memory => OpenTarget::Page(uuid),
        Some(o) if o.object_type == ObjectType::Attachment => OpenTarget::Attachment { uuid, title: o.title.clone() },
        _ if views.iter().any(|v| v.uuid == uuid) => OpenTarget::View(uuid),
        _ => OpenTarget::Missing(uuid),
    }
}

/// What `page_list` lists: everything with a text but the memories.
fn is_page(object: &ObjectEntry) -> bool {
    object.has_page && object.object_type != ObjectType::Memory
}

#[cfg(test)]
mod tests {
    use super::*;

    const VAULT: &str = "b2c3d4e5-0137-4a2a-8e57-b439c4f8c4f8";
    const OTHER: &str = "5a1c0e3f-0137-4627-8b5e-ac75a30c1990";
    const OBJ: &str = "97f8e92b-0137-4a2a-8e57-b439c4f8bb18";

    fn object(vault: Option<&str>) -> Option<CerboUri> {
        Some(CerboUri::Object { vault: vault.map(str::to_string), uuid: OBJ.into() })
    }

    #[test]
    fn reads_objects_in_any_case() {
        assert_eq!(CerboUri::parse(&format!("cerbo:///{OBJ}")), object(None));
        assert_eq!(CerboUri::parse(&format!(" cerbo://{VAULT}/{OBJ}\n")), object(Some(VAULT)));
        let upper = format!("cerbo://{}/{}", VAULT.to_uppercase(), OBJ.to_uppercase());
        assert_eq!(CerboUri::parse(&upper), object(Some(VAULT)));
    }

    #[test]
    fn reads_terms_and_system_names_apart_from_objects() {
        let term = |vault: Option<&str>| {
            Some(CerboUri::Term { vault: vault.map(str::to_string), uuid: OBJ.into(), term: "Recipe".into() })
        };
        assert_eq!(CerboUri::parse(&format!("cerbo://{VAULT}/{OBJ}#Recipe")), term(Some(VAULT)));
        assert_eq!(CerboUri::parse(&format!("cerbo:///{OBJ}#Recipe")), term(None));
        let slug = Some(CerboUri::System { path: "ontology/slug".into() });
        assert_eq!(CerboUri::parse("cerbo://system/ontology/slug"), slug);
    }

    #[test]
    fn rejects_everything_else() {
        for text in [
            "cerbo://system/".to_string(),
            format!("cerbo://{OBJ}"),
            format!("cerbo://objects/{OBJ}"),
            "cerbo://ontology/Place".into(),
            format!("cerbo:///{OBJ}/"),
            format!("cerbo:///{OBJ}?x=137"),
            format!("cerbo:///{OBJ}#"),
            format!("cerbo:///{OBJ}#a b"),
            format!("cerbo://{VAULT}/graphs/similarity"),
            format!("cerbo://example.org/{OBJ}"),
            "cerbo:///137".into(),
            format!("https://{VAULT}/{OBJ}"),
            String::new(),
        ] {
            assert_eq!(CerboUri::parse(&text), None, "{text}");
        }
    }

    #[test]
    fn a_link_in_a_page_names_an_object_here_or_in_another_vault() {
        let here = LinkTarget::Object(OBJ.into());
        assert_eq!(link_target(&format!("cerbo:///{OBJ}"), VAULT), here);
        assert_eq!(link_target(&format!("cerbo://{VAULT}/{OBJ}"), VAULT), here);
        assert_eq!(link_target(&format!("cerbo://{VAULT}/{OBJ}"), &VAULT.to_uppercase()), here);
        let foreign = LinkTarget::Foreign { vault: OTHER.into(), uuid: OBJ.into() };
        assert_eq!(link_target(&format!("cerbo://{OTHER}/{OBJ}"), VAULT), foreign);
    }

    #[test]
    fn a_link_in_a_page_to_anything_else() {
        let youtube = "https://www.youtube.com/watch?v=137";
        assert_eq!(link_target(youtube, VAULT), LinkTarget::Web(youtube.into()));
        assert_eq!(link_target("#heading", VAULT), LinkTarget::Heading("heading".into()));
        for href in ["other/page.md", "file:///etc/passwd", "#", "", "cerbo://system/ontology/slug"] {
            assert_eq!(link_target(href, VAULT), LinkTarget::Nothing, "{href}");
        }
        for term in [format!("cerbo:///{OBJ}#Recipe"), format!("cerbo://{OTHER}/{OBJ}#Recipe")] {
            assert_eq!(link_target(&term, VAULT), LinkTarget::Nothing);
        }
    }

    #[test]
    fn knows_the_addresses_that_leave_the_app() {
        for href in ["HTTP://example.org", "mailto:x@example.org", "tg://resolve?domain=cerbo", "tel:+137", " https:x"]
        {
            assert!(is_web_link(href), "{href}");
        }
        for href in ["#heading", "cerbo:object/137", "javascript:alert(137)", ""] {
            assert!(!is_web_link(href), "{href}");
        }
    }

    #[test]
    fn a_link_from_another_program_opens_an_object_or_says_why_not() {
        let to = |vault: Option<&str>| Ok((vault.map(str::to_string), OBJ.to_string()));
        assert_eq!(system_link(&format!("cerbo://{VAULT}/{}", OBJ.to_uppercase())), to(Some(VAULT)));
        assert_eq!(system_link(&format!("cerbo:///{OBJ}")), to(None));
        assert_eq!(system_link(&format!("cerbo://{VAULT}/{OBJ}#Recipe")), to(Some(VAULT)));
        for href in ["cerbo://system/guide/usage", &format!("cerbo://{OBJ}"), "https://example.com", ""] {
            assert!(system_link(href).unwrap_err().contains("names no object"), "{href}");
        }
    }

    fn entry(uuid: &str, title: &str, object_type: ObjectType) -> ObjectEntry {
        ObjectEntry {
            uuid: uuid.into(),
            title: title.into(),
            object_type,
            virtual_path: None,
            has_page: matches!(object_type, ObjectType::Note | ObjectType::Memory),
            file: None,
        }
    }

    fn vault() -> Vec<ObjectEntry> {
        vec![
            entry("same-title", "Berlin", ObjectType::Memory),
            entry("berlin", "Berlin", ObjectType::Note),
            entry("hardware", "Hardware", ObjectType::Note),
            entry("rule", "Trip rule", ObjectType::Memory),
            entry("plan", "plan.pdf", ObjectType::Attachment),
            entry("library", "Library", ObjectType::Database),
        ]
    }

    #[test]
    fn each_kind_of_object_opens_its_own_way() {
        let objects = vault();
        let views = [ViewMeta { uuid: "trip".into(), title: "Trip".into(), default: false }];
        let open = |uuid: &str| open_target(uuid, &objects, &views, |o| o.object_type == ObjectType::Database);
        assert_eq!(open("berlin"), OpenTarget::Page("berlin".into()));
        assert_eq!(open("BERLIN"), OpenTarget::Page("berlin".into()));
        assert_eq!(open("rule"), OpenTarget::Page("rule".into()));
        assert_eq!(open("library"), OpenTarget::Viewer("library".into()));
        assert_eq!(open("plan"), OpenTarget::Attachment { uuid: "plan".into(), title: "plan.pdf".into() });
        assert_eq!(open("trip"), OpenTarget::View("trip".into()));
        assert_eq!(open("gone"), OpenTarget::Missing("gone".into()));
        // A page keeps the editor even when a viewer would take it.
        assert_eq!(open_target("berlin", &objects, &views, |_| true), OpenTarget::Page("berlin".into()));
        assert_eq!(open_target("plan", &objects, &views, |_| true), OpenTarget::Viewer("plan".into()));
    }
}
