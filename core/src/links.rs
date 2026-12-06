use crate::uri::ObjectRef;
use crate::{CerboContext, VaultContext, object};
use regex::Regex;

// ── Link Extraction ─────────────────────────────────────

/// Every object a page links to: `cerbo:///<uuid>` (this vault) and
/// `cerbo://<vault>/<uuid>` (a vault named by id), optionally with a
/// `#fragment`, in order of appearance. Old forms (`cerbo://<uuid>`,
/// `cerbo://objects/<uuid>`) are not links.
pub fn extract_object_refs(content: &str) -> Vec<ObjectRef> {
    static RE: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r"cerbo://(?:[0-9A-Fa-f-]{36})?/[0-9A-Fa-f-]{36}(?:#[A-Za-z0-9_.~%-]*)?").unwrap()
    });
    RE.find_iter(content).filter_map(|m| crate::uri::parse_object(m.as_str())).collect()
}

/// UUIDs of the objects of the page's own vault that it links to with
/// `cerbo:///<uuid>`. Saving a page rewrites absolute links into its own vault
/// to that form, so these are all of them in a saved page.
pub fn extract_cerbo_links(content: &str) -> Vec<String> {
    extract_object_refs(content).into_iter().filter(|r| r.vault.is_none()).map(|r| r.uuid).collect()
}

// ── Link Targets ─────────────────────────────────────────

/// True if `target` names a live object.
///
/// The id is parsed as a UUID *before* it is used as a path segment, so a
/// malformed link never reaches the filesystem at all.
pub fn is_live_target(ctx: &CerboContext, target: &str) -> bool {
    uuid::Uuid::parse_str(target).is_ok() && object::object_path(ctx, target).is_dir()
}

/// [`is_live_target`], vault-aware.
pub fn is_live_target_vault(vault_ctx: &VaultContext, target: &str) -> bool {
    uuid::Uuid::parse_str(target).is_ok() && vault_ctx.object_path(target).is_dir()
}

// ── Page Write with Link Extraction ──────────────────────────────

/// Write page content and refresh its links.
///
/// Links live only in the page itself: `object_write` records them in the
/// semantic index and never writes to the objects they point to.
pub fn page_write_with_links(ctx: &CerboContext, uuid: &str, content: &str) -> Result<(), String> {
    object::object_write(ctx, uuid, content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object;
    use std::fs;

    /// A vault of its own for each test. The returned `TempDir` guard must stay
    /// alive for the whole test — dropping it removes the directory.
    fn create_test_context() -> (tempfile::TempDir, CerboContext) {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().to_path_buf();
        fs::create_dir_all(crate::layout::objects_dir(&dir)).unwrap();
        let ctx = CerboContext {
            config_dir: dir.clone(),
            cache_dir: dir.join("cache"),
        };
        (tmp, ctx)
    }

    #[test]
    fn test_extract_cerbo_links() {
        let content = "Links to cerbo:///1e5d7dc7-a34c-4a2a-aa49-8bfe2b9805b6 and cerbo:///10270714-7005-4627-8b5e-ac75a30c1990#Term and another cerbo:///F7E435DB-9740-4A2A-8E57-B439C4F8BB18";
        let links = extract_cerbo_links(content);
        assert_eq!(
            links,
            vec![
                "1e5d7dc7-a34c-4a2a-aa49-8bfe2b9805b6".to_string(),
                "10270714-7005-4627-8b5e-ac75a30c1990".to_string(),
                "f7e435db-9740-4a2a-8e57-b439c4f8bb18".to_string(),
            ]
        );
    }

    /// Absolute links name a vault; only `cerbo:///` links are the page's own.
    /// The old `cerbo://<uuid>` and `cerbo://objects/<uuid>` forms are not links.
    #[test]
    fn absolute_and_old_forms_are_not_own_vault_links() {
        let vault = "b2c3bff2-312f-4636-b26b-ff2d8352b55c";
        let obj = "97f85146-9978-4718-83fe-ee13324ce92b";
        let content = format!("cerbo://{vault}/{obj} cerbo://{obj} cerbo://objects/{obj}");
        assert!(extract_cerbo_links(&content).is_empty());
        let refs = extract_object_refs(&content);
        assert_eq!(refs.len(), 1);
        assert_eq!((refs[0].vault.as_deref(), refs[0].uuid.as_str()), (Some(vault), obj));
    }

    /// A link to an object that does not exist must not conjure one.
    #[test]
    fn saving_a_link_to_a_missing_object_creates_nothing() {
        let (_tmp, ctx) = create_test_context();
        let source = object::object_create(&ctx, None, object::ObjectType::Product, "Source".into()).unwrap();

        let ghost = "deadbeef-0000-0000-0000-000000000137";
        page_write_with_links(&ctx, &source, &format!("# Source\n\ncerbo:///{ghost}"))
            .expect("a broken link must not fail the save");

        assert!(
            !object::object_path(&ctx, ghost).exists(),
            "a link to a missing object fabricated a ghost directory"
        );
        assert_eq!(object::broken_links(&ctx, &format!("cerbo:///{ghost}")), vec![ghost.to_string()]);
    }

    /// A malformed id is not a link at all and never reaches the filesystem.
    #[test]
    fn malformed_link_id_is_not_a_link_and_never_reaches_the_filesystem() {
        let (_tmp, ctx) = create_test_context();
        let source = object::object_create(&ctx, None, object::ObjectType::Product, "Source".into()).unwrap();

        // Hex-ish and 36 characters long, like a UUID, but not one.
        let malformed = "deadbeef-00000000-0000-0000000001370";
        assert_eq!(malformed.len(), 36);
        assert!(!is_live_target(&ctx, malformed));

        let objects_before = std::fs::read_dir(object::objects_dir(&ctx)).unwrap().count();
        let content = format!("cerbo:///{malformed}");
        page_write_with_links(&ctx, &source, &content).unwrap();

        assert!(extract_cerbo_links(&content).is_empty());
        assert!(object::broken_links(&ctx, &content).is_empty());
        assert_eq!(
            std::fs::read_dir(object::objects_dir(&ctx)).unwrap().count(),
            objects_before,
            "a malformed id touched the filesystem"
        );
    }

    /// A save writes only the saved page's own files, never its link targets.
    #[test]
    fn a_save_writes_nothing_outside_the_saved_page() {
        let (_tmp, ctx) = create_test_context();
        let target = object::object_create(&ctx, None, object::ObjectType::Product, "Target".into()).unwrap();
        let source = object::object_create(&ctx, None, object::ObjectType::Product, "Source".into()).unwrap();
        let source_dir = object::object_path(&ctx, &source);

        for content in [format!("# Source\n\ncerbo:///{target}"), "# Source\n\nno links".to_string()] {
            let (result, writes) =
                crate::fsio::audit::recording(|| page_write_with_links(&ctx, &source, &content));
            result.unwrap();
            assert!(!writes.is_empty());
            assert!(writes.iter().all(|p| p.starts_with(&source_dir)), "{writes:?}");
        }
    }
}
