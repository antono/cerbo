//! The `cerbo:` URI scheme (design D2 of the `unify-cerbo-uris` change).
//!
//! The authority names whoever mints the names below it:
//!
//! ```text
//! cerbo://<vault>/<object>            an object, absolute (graph, API, SPARQL)
//! cerbo:///<object>                   an object of the vault holding the file
//! cerbo://<vault>/<object>#<Term>     a term of a vault-owned vocabulary
//! cerbo://<vault>/graphs/similarity   the derived similarity graph
//! cerbo://system/ontology/<name>      Cerbo's own vocabulary
//! cerbo://system/guide/<topic>        MCP guide resources
//! ```
//!
//! Files inside a vault only ever use the empty authority for their own vault
//! ([`relativize`]); everything read out of them is made absolute against the
//! vault being read ([`absolutize`]).

use uuid::Uuid;

/// `cerbo://`
pub const SCHEME: &str = "cerbo://";
/// An object of the vault holding the file: `cerbo:///`.
pub const LOCAL: &str = "cerbo:///";
/// Cerbo's own names: `cerbo://system/`.
pub const SYSTEM: &str = "cerbo://system/";

/// A parsed `cerbo:` URI that names an object, possibly with a fragment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectRef {
    /// `None`: the vault holding the file (empty authority).
    pub vault: Option<String>,
    pub uuid: String,
    /// The part after `#`, for vocabulary terms.
    pub fragment: Option<String>,
}

/// `cerbo:///<uuid>`.
pub fn local(uuid: &str) -> String {
    format!("{LOCAL}{uuid}")
}

/// `cerbo://<vault>/<uuid>`.
pub fn absolute(vault: &str, uuid: &str) -> String {
    format!("{SCHEME}{vault}/{uuid}")
}

/// `cerbo://<vault>/` — the prefix of every absolute IRI of the vault.
pub fn vault_prefix(vault: &str) -> String {
    format!("{SCHEME}{vault}/")
}

/// `cerbo://<vault>/graphs/similarity`.
pub fn similarity_graph(vault: &str) -> String {
    format!("{SCHEME}{vault}/graphs/similarity")
}

/// Parse `s` as an object URI: `cerbo:///<uuid>` or `cerbo://<vault>/<uuid>`,
/// optionally followed by `#<fragment>`. UUIDs come back lowercase and
/// hyphenated. Anything else — the old `cerbo://<uuid>` and
/// `cerbo://objects/<uuid>` forms, `system`, `graphs` — is `None`.
pub fn parse_object(s: &str) -> Option<ObjectRef> {
    let rest = s.strip_prefix(SCHEME)?;
    let (authority, path) = rest.split_once('/')?;
    let vault = match authority {
        "" => None,
        a => Some(normal_uuid(a)?),
    };
    let (path, fragment) = match path.split_once('#') {
        Some((p, f)) => (p, Some(f.to_string())),
        None => (path, None),
    };
    let uuid = normal_uuid(path)?;
    Some(ObjectRef { vault, uuid, fragment })
}

/// The UUID of an object of vault `vault` named by `iri` — relative, or
/// absolute in that vault — with no fragment. Another vault's object, a term
/// and anything that is not an object IRI give `None`.
pub fn object_uuid_in(iri: &str, vault: &str) -> Option<String> {
    let r = parse_object(iri)?;
    let own = r.vault.as_deref().is_none_or(|v| v.eq_ignore_ascii_case(vault));
    (own && r.fragment.is_none()).then_some(r.uuid)
}

/// `cerbo:///…` → `cerbo://<vault>/…`. Every other string is returned as it is.
pub fn absolutize(iri: &str, vault: &str) -> String {
    match iri.strip_prefix(LOCAL) {
        Some(rest) => format!("{}{rest}", vault_prefix(vault)),
        None => iri.to_string(),
    }
}

/// `cerbo://<vault>/…` → `cerbo:///…`, for writing into that vault's files.
/// Other vaults' IRIs and every other string are returned as they are.
pub fn relativize(iri: &str, vault: &str) -> String {
    match iri.strip_prefix(&vault_prefix(vault)) {
        Some(rest) => format!("{LOCAL}{rest}"),
        None => iri.to_string(),
    }
}

/// [`relativize`] every occurrence of the vault's own absolute prefix inside
/// free text, such as a `page.md`.
pub fn relativize_text(text: &str, vault: &str) -> String {
    let prefix = vault_prefix(vault);
    if text.contains(&prefix) { text.replace(&prefix, LOCAL) } else { text.to_string() }
}

fn normal_uuid(s: &str) -> Option<String> {
    // `Uuid::parse_str` also takes braced, URN and simple forms; a URI only
    // ever holds the hyphenated one.
    if s.len() != 36 {
        return None;
    }
    Uuid::parse_str(s).ok().map(|u| u.hyphenated().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const V: &str = "b2c3bff2-312f-4636-b26b-ff2d8352b55c";
    const O: &str = "97f85146-9978-4718-83fe-ee13324ce92b";

    #[test]
    fn parses_local_and_absolute_objects() {
        assert_eq!(parse_object(&local(O)), Some(ObjectRef { vault: None, uuid: O.into(), fragment: None }));
        assert_eq!(
            parse_object(&absolute(V, O)),
            Some(ObjectRef { vault: Some(V.into()), uuid: O.into(), fragment: None })
        );
        let term = parse_object(&format!("cerbo:///{O}#Recipe")).unwrap();
        assert_eq!(term.fragment.as_deref(), Some("Recipe"));
    }

    #[test]
    fn normalises_case() {
        let r = parse_object(&format!("cerbo://{}/{}", V.to_uppercase(), O.to_uppercase())).unwrap();
        assert_eq!((r.vault.as_deref(), r.uuid.as_str()), (Some(V), O));
    }

    #[test]
    fn rejects_old_forms_and_system_names() {
        for s in [
            format!("cerbo://{O}"),
            format!("cerbo://objects/{O}"),
            "cerbo://system/ontology/slug".to_string(),
            format!("cerbo://{V}/graphs/similarity"),
            format!("cerbo:///{O}/extra"),
            "cerbo:///not-a-uuid".to_string(),
            format!("https://example.org/{O}"),
        ] {
            assert_eq!(parse_object(&s), None, "{s}");
        }
    }

    #[test]
    fn object_uuid_in_accepts_only_own_vault_objects() {
        assert_eq!(object_uuid_in(&local(O), V).as_deref(), Some(O));
        assert_eq!(object_uuid_in(&absolute(V, O), V).as_deref(), Some(O));
        assert_eq!(object_uuid_in(&absolute(O, O), V), None, "another vault");
        assert_eq!(object_uuid_in(&format!("cerbo:///{O}#T"), V), None, "a term");
    }

    #[test]
    fn absolutize_and_relativize_are_inverse_for_own_vault() {
        let rel = format!("cerbo:///{O}#Recipe");
        let abs = absolutize(&rel, V);
        assert_eq!(abs, format!("cerbo://{V}/{O}#Recipe"));
        assert_eq!(relativize(&abs, V), rel);
        let foreign = absolute(O, O);
        assert_eq!(relativize(&foreign, V), foreign);
        assert_eq!(absolutize("https://schema.org/name", V), "https://schema.org/name");
    }

    #[test]
    fn relativize_text_rewrites_links_in_a_page() {
        let page = format!("[B]({}) and [X]({})", absolute(V, O), absolute(O, O));
        assert_eq!(relativize_text(&page, V), format!("[B](cerbo:///{O}) and [X]({})", absolute(O, O)));
    }
}
