//! The one place that knows how a vault is laid out on disk (design D1 of
//! `flatten-vault-layout`). No other code joins vault path segments by hand.
//!
//! ```text
//! <vault root>/
//! ├── cerbo.toml        id, [prefixes.*]
//! ├── vault/<uuid>/     page.md, meta.ttl, annotations.ttl, view.toml, attachments
//! ├── trash/<timestamp>-<uuid>/  one folder per deletion, committed
//! ├── README.md         user text + Cerbo block
//! ├── AGENTS.md         user text + Cerbo block
//! ├── .gitignore        /cerbo/
//! └── cerbo/            symlink tree, local only
//! ```
//!
//! The old layout (everything under `.cerbo/`) is only ever *detected* here, so
//! callers can say "needs `cerbo migrate`"; the paths in [`old`] exist for the
//! migration, and for host access to guard another vault not migrated yet.

use std::path::{Path, PathBuf};

/// The vault's own file: its id and prefix map. Its presence makes a folder a vault.
pub const CONFIG_FILE: &str = "cerbo.toml";
/// Folder holding one sub-folder per live object.
pub const OBJECTS_DIR: &str = "vault";
/// Folder holding trashed objects, one `<timestamp>-<uuid>/` folder per
/// deletion with the object's files unchanged (spec `object-trash`).
pub const TRASH_DIR: &str = "trash";
/// Guide for people, with a Cerbo block.
pub const README_FILE: &str = "README.md";
/// Guide for agents, with a Cerbo block.
pub const AGENTS_FILE: &str = "AGENTS.md";
/// The materialised symlink tree, local only (git-ignored).
pub const SYMLINK_DIR: &str = "cerbo";
/// Where an import stages objects before renaming them into [`OBJECTS_DIR`].
/// It must be on the vault's filesystem so the final move is a rename.
pub const IMPORT_STAGING_DIR: &str = ".cerbo-import-staging";

/// An object's Markdown text.
pub const PAGE_FILE: &str = "page.md";
/// An object's metadata triples.
pub const META_FILE: &str = "meta.ttl";
/// An object's annotation triples.
pub const ANNOTATIONS_FILE: &str = "annotations.ttl";
/// A view object's tree.
pub const VIEW_FILE: &str = crate::view::VIEW_FILE;
/// A canvas object's board (spec `canvas-object`, "Canvas files in git").
pub const CANVAS_FILE: &str = crate::canvas::CANVAS_FILE;
/// Cerbo's own text files in an object folder; any other file there is an
/// attachment (stored in Git LFS in a git-backed vault).
pub const OBJECT_TEXT_FILES: [&str; 5] = [PAGE_FILE, META_FILE, ANNOTATIONS_FILE, VIEW_FILE, CANVAS_FILE];

/// The vault's git ignore rules (`/cerbo/`), committed.
pub const GITIGNORE_FILE: &str = ".gitignore";
/// The vault's git attributes (LFS and Turtle merge rules), committed.
pub const GITATTRIBUTES_FILE: &str = ".gitattributes";

/// The top-level files a vault repository commits (spec `vault-git`, "Only
/// vault data is committed"). With [`VAULT_DATA_DIRS`] this is all of it:
/// anything else at the root is not vault data and is never committed.
pub const VAULT_DATA_FILES: [&str; 6] =
    [CONFIG_FILE, README_FILE, AGENTS_FILE, GITIGNORE_FILE, GITATTRIBUTES_FILE, crate::agent_mcp::MCP_FILE];
/// The top-level folders a vault repository commits, with everything in them.
pub const VAULT_DATA_DIRS: [&str; 2] = [OBJECTS_DIR, TRASH_DIR];

/// Whether `rel`, a path relative to the vault root with `/` separators (as
/// git gives it; a trailing `/` marks a folder), is vault data.
pub fn is_vault_data(rel: &str) -> bool {
    let rel = rel.trim_end_matches('/');
    match rel.split_once('/') {
        Some((top, _)) => VAULT_DATA_DIRS.contains(&top),
        None => VAULT_DATA_FILES.contains(&rel) || VAULT_DATA_DIRS.contains(&rel),
    }
}

/// Whether `rel` (relative to the vault root, `/` separators) is stored in Git
/// LFS in a git-backed vault (spec `vault-git-lfs`, "Which files go to LFS"):
/// every file inside an object folder of [`VAULT_DATA_DIRS`] except Cerbo's
/// own text files ([`OBJECT_TEXT_FILES`]) directly in it. The same rule as
/// the `.gitattributes` section `cerbo git init` writes (`vault/** filter=lfs`,
/// `vault/*/page.md !filter`, …).
pub fn is_lfs_path(rel: &str) -> bool {
    let parts: Vec<&str> = rel.trim_end_matches('/').split('/').collect();
    if parts.len() < 2 || !VAULT_DATA_DIRS.contains(&parts[0]) {
        return false;
    }
    !(parts.len() == 3 && OBJECT_TEXT_FILES.contains(&parts[2])) && !is_database_text_path(&parts)
}

/// Whether `parts` (a path split at `/`) name a database's own text file in
/// an object folder: `schema.toml` or `tables/<name>.csv` (spec
/// `database-editing`, "Database files in git"). These are merged as text.
fn is_database_text_path(parts: &[&str]) -> bool {
    match parts {
        [_, _, file] => *file == crate::database::SCHEMA_FILE,
        [_, _, dir, file] => *dir == crate::database::TABLES_DIR && file.ends_with(".csv"),
        _ => false,
    }
}

/// Whether `rel` is a database table file, `<dir>/<uuid>/tables/<name>.csv`.
pub fn is_database_table_path(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    parts.len() == 4 && VAULT_DATA_DIRS.contains(&parts[0]) && is_database_text_path(&parts) && parts[3].ends_with(".csv")
}

/// `<root>/.gitignore`.
pub fn gitignore_file(root: &Path) -> PathBuf {
    root.join(GITIGNORE_FILE)
}

/// `<root>/.gitattributes`.
pub fn gitattributes_file(root: &Path) -> PathBuf {
    root.join(GITATTRIBUTES_FILE)
}

/// `<root>/cerbo.toml`.
pub fn config_file(root: &Path) -> PathBuf {
    root.join(CONFIG_FILE)
}

/// `<root>/vault/`.
pub fn objects_dir(root: &Path) -> PathBuf {
    root.join(OBJECTS_DIR)
}

/// `<root>/trash/`.
pub fn trash_dir(root: &Path) -> PathBuf {
    root.join(TRASH_DIR)
}

/// `<root>/vault/<uuid>/`.
pub fn object_dir(root: &Path, uuid: &str) -> PathBuf {
    objects_dir(root).join(uuid)
}

/// `<root>/README.md` and `<root>/AGENTS.md`, in that order.
pub fn guide_files(root: &Path) -> [PathBuf; 2] {
    [root.join(README_FILE), root.join(AGENTS_FILE)]
}

/// `<root>/cerbo/`, the symlink tree.
pub fn symlink_dir(root: &Path) -> PathBuf {
    root.join(SYMLINK_DIR)
}

/// `<root>/.cerbo-import-staging/`.
pub fn import_staging_dir(root: &Path) -> PathBuf {
    root.join(IMPORT_STAGING_DIR)
}

/// Every path that holds a vault's own data: its file, objects (the sidebar
/// layout among them, in the default view object), trash and import staging.
/// Host access refuses all of them for any vault other than the agent's own,
/// so a new entry here is guarded at once.
pub fn protected_paths(root: &Path) -> [PathBuf; 4] {
    [config_file(root), objects_dir(root), trash_dir(root), import_staging_dir(root)]
}

/// What a folder holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// A vault: `cerbo.toml` is there.
    Flat,
    /// The old `.cerbo/` layout and no `cerbo.toml`: needs `cerbo migrate`.
    Old,
    /// Not a vault.
    None,
}

/// Which layout the folder `root` has. `cerbo.toml` wins: a folder that has it
/// is a vault even if a stray `.cerbo/` is still there.
///
/// The old layout is a `.cerbo/` holding `vault.toml` or `objects/`. Vaults
/// made before the vault id existed have only `objects/`, and they need the
/// migration just the same. A migration that was interrupted (its progress
/// file `.cerbo/migrate.toml` is still there) also counts as old, even once
/// `cerbo.toml` is written: the vault is not opened until `cerbo migrate`
/// finished it.
pub fn detect(root: &Path) -> Layout {
    if old::migrate_file(root).is_file() {
        Layout::Old
    } else if config_file(root).is_file() {
        Layout::Flat
    } else if old::vault_file(root).is_file() || old::objects_dir(root).is_dir() {
        Layout::Old
    } else {
        Layout::None
    }
}

/// Whether `root` is a vault in the current layout.
pub fn is_vault(root: &Path) -> bool {
    detect(root) == Layout::Flat
}

/// The message for a folder that still has the old layout.
pub fn needs_migration_message(root: &Path) -> String {
    format!(
        "{} uses the old vault layout (.cerbo/); run 'cerbo migrate' to convert it",
        root.display()
    )
}

/// `Ok` for a vault, otherwise the error to show: "needs `cerbo migrate`" for
/// the old layout, "not a vault" for anything else.
pub fn require_vault(root: &Path) -> Result<(), String> {
    match detect(root) {
        Layout::Flat => Ok(()),
        Layout::Old => Err(needs_migration_message(root)),
        Layout::None => Err(not_fetched_message(root)
            .unwrap_or_else(|| format!("Not a Cerbo vault (no {CONFIG_FILE}): {}", root.display()))),
    }
}

/// When `root` is a registered submodule of a code project that was never
/// fetched (spec `vault-git`, "Uninitialised submodule"), the message saying
/// the vault data is not fetched and how to fetch it.
pub fn not_fetched_message(root: &Path) -> Option<String> {
    match crate::git::detect(root) {
        Ok(crate::git::GitState::UninitialisedSubmodule { outer, .. }) => {
            Some(crate::git::GitError::UninitialisedSubmodule { root: root.to_path_buf(), outer }.to_string())
        }
        _ => None,
    }
}

/// Paths of the old layout. Only [`detect`], the migration and host access
/// (which guards another vault's unmigrated `.cerbo/`) may use them.
pub mod old {
    use std::path::{Path, PathBuf};

    /// `<root>/.cerbo/`.
    pub fn cerbo_dir(root: &Path) -> PathBuf {
        root.join(".cerbo")
    }

    /// `<root>/.cerbo/vault.toml`, the old home of the vault id.
    pub fn vault_file(root: &Path) -> PathBuf {
        cerbo_dir(root).join("vault.toml")
    }

    /// `<root>/.cerbo/ontology-map.toml`, the old home of the prefix map.
    pub fn ontology_map_file(root: &Path) -> PathBuf {
        cerbo_dir(root).join("ontology-map.toml")
    }

    /// `<root>/.cerbo/objects/`.
    pub fn objects_dir(root: &Path) -> PathBuf {
        cerbo_dir(root).join("objects")
    }

    /// `<root>/.cerbo/trash/`.
    pub fn trash_dir(root: &Path) -> PathBuf {
        cerbo_dir(root).join("trash")
    }

    /// `<root>/.cerbo/tree.toml`, the old home of the sidebar layout.
    pub fn tree_file(root: &Path) -> PathBuf {
        cerbo_dir(root).join(TREE_FILE)
    }

    /// File name of the sidebar layout file of earlier builds.
    pub const TREE_FILE: &str = "tree.toml";

    /// `<root>/tree.toml`, where builds between `flatten-vault-layout` and
    /// `tree-layout-as-view` kept the sidebar layout. Only moving it into the
    /// default view object reads it (spec `vault-tree-view`, "No tree.toml").
    pub fn flat_tree_file(root: &Path) -> PathBuf {
        root.join(TREE_FILE)
    }

    /// `<root>/.cerbo/import-staging/`, where an old import staged objects.
    pub fn import_staging_dir(root: &Path) -> PathBuf {
        cerbo_dir(root).join("import-staging")
    }

    /// `<root>/.cerbo/migrate.toml`, the progress of a running or interrupted
    /// `cerbo migrate`.
    pub fn migrate_file(root: &Path) -> PathBuf {
        cerbo_dir(root).join("migrate.toml")
    }
}

/// Test fixture: make `root` a bare vault, `vault/` and a `cerbo.toml` holding
/// only a fixed id.
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
pub(crate) fn make_test_vault(root: &Path) {
    std::fs::create_dir_all(objects_dir(root)).unwrap();
    std::fs::write(config_file(root), "id = \"00000000-0000-4000-8000-000000000137\"\n").unwrap();
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn paths_sit_at_the_vault_root() {
        let root = Path::new("/v");
        assert_eq!(config_file(root), Path::new("/v/cerbo.toml"));
        assert_eq!(objects_dir(root), Path::new("/v/vault"));
        assert_eq!(trash_dir(root), Path::new("/v/trash"));
        assert_eq!(object_dir(root, "137"), Path::new("/v/vault/137"));
        assert_eq!(guide_files(root), [PathBuf::from("/v/README.md"), PathBuf::from("/v/AGENTS.md")]);
        assert_eq!(symlink_dir(root), Path::new("/v/cerbo"));
    }

    #[test]
    fn vault_data_is_the_flat_layout_and_nothing_else() {
        for rel in ["cerbo.toml", "README.md", "AGENTS.md", ".gitignore", ".gitattributes", "mcp.toml", "vault/", "vault/137/page.md", "trash/", "trash/20261205-137/meta.ttl"] {
            assert!(is_vault_data(rel), "{rel}");
        }
        for rel in ["notes.txt", "cerbo/", "cerbo/Page.md", "tree.toml", ".cerbo-import-staging/", "vaultx/a", "src/main.rs", "docs/README.md"] {
            assert!(!is_vault_data(rel), "{rel}");
        }
        assert_eq!(gitignore_file(Path::new("/v")), Path::new("/v/.gitignore"));
        assert_eq!(gitattributes_file(Path::new("/v")), Path::new("/v/.gitattributes"));
    }

    #[test]
    fn attachments_go_to_lfs_and_text_files_do_not() {
        for rel in ["vault/137/map.png", "trash/20261205-137/report.pdf", "vault/137/sub/page.md", "vault/137/notes.txt", "vault/137/sub/canvas.json", "vault/137/board.json"] {
            assert!(is_lfs_path(rel), "{rel}");
        }
        for rel in ["vault/137/page.md", "vault/137/meta.ttl", "trash/20261205-137/annotations.ttl", "vault/137/view.toml", "vault/137/canvas.json", "trash/20261205-137/canvas.json", "README.md", "cerbo.toml", "notes.png", "cerbo/x.png", "vault/"] {
            assert!(!is_lfs_path(rel), "{rel}");
        }
    }

    #[test]
    fn database_files_are_text() {
        for rel in ["vault/137/schema.toml", "vault/137/tables/books.csv", "trash/20261205-137/tables/a b.csv"] {
            assert!(!is_lfs_path(rel), "{rel}");
        }
        for rel in ["vault/137/tables/cover.png", "vault/137/tables/x/y.csv", "vault/137/sub/schema.toml"] {
            assert!(is_lfs_path(rel), "{rel}");
        }
        assert!(is_database_table_path("vault/137/tables/books.csv"));
        assert!(!is_database_table_path("vault/137/schema.toml"));
        assert!(!is_database_table_path("other/137/tables/books.csv"));
    }

    #[test]
    fn folder_with_cerbo_toml_is_flat() {
        let tmp = TempDir::new().unwrap();
        std::fs::write(config_file(tmp.path()), "id = \"x\"\n").unwrap();
        assert_eq!(detect(tmp.path()), Layout::Flat);
        assert!(is_vault(tmp.path()));
        assert!(require_vault(tmp.path()).is_ok());
    }

    #[test]
    fn cerbo_toml_wins_over_a_leftover_cerbo_dir() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(old::objects_dir(tmp.path())).unwrap();
        std::fs::write(old::vault_file(tmp.path()), "id = \"x\"\n").unwrap();
        std::fs::write(config_file(tmp.path()), "id = \"x\"\n").unwrap();
        assert_eq!(detect(tmp.path()), Layout::Flat);
    }

    #[test]
    fn old_vault_toml_without_cerbo_toml_is_old() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(old::cerbo_dir(tmp.path())).unwrap();
        std::fs::write(old::vault_file(tmp.path()), "id = \"x\"\n").unwrap();
        assert_eq!(detect(tmp.path()), Layout::Old);
        assert!(!is_vault(tmp.path()));
        let err = require_vault(tmp.path()).unwrap_err();
        assert!(err.contains("cerbo migrate"), "{err}");
    }

    #[test]
    fn interrupted_migration_is_old_even_with_cerbo_toml() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(old::cerbo_dir(tmp.path())).unwrap();
        std::fs::write(old::migrate_file(tmp.path()), "state = \"done\"\n").unwrap();
        std::fs::write(config_file(tmp.path()), "id = \"x\"\n").unwrap();
        assert_eq!(detect(tmp.path()), Layout::Old);
        assert!(require_vault(tmp.path()).unwrap_err().contains("cerbo migrate"));
    }

    #[test]
    fn old_objects_without_vault_toml_is_old() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(old::objects_dir(tmp.path())).unwrap();
        assert_eq!(detect(tmp.path()), Layout::Old);
    }

    #[test]
    fn plain_folder_is_none() {
        let tmp = TempDir::new().unwrap();
        assert_eq!(detect(tmp.path()), Layout::None);
        // An empty `.cerbo/`, a `vault/` folder or a `cerbo.toml` directory do not make a vault.
        std::fs::create_dir_all(old::cerbo_dir(tmp.path())).unwrap();
        std::fs::create_dir_all(objects_dir(tmp.path())).unwrap();
        std::fs::create_dir_all(config_file(tmp.path())).unwrap();
        assert_eq!(detect(tmp.path()), Layout::None);
        let err = require_vault(tmp.path()).unwrap_err();
        assert!(err.contains("Not a Cerbo vault"), "{err}");
    }
}
