//! The repository's fixture vault and the docs follow the flat layout
//! (`flatten-vault-layout` group 6; specs `vault-layout-migration`,
//! `cli-man-page`, `vault-guide-files`).
#![allow(clippy::disallowed_methods)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

use cerbo_core::layout::{self, Layout};

/// The id `test-vault.cerbo/cerbo.toml` carries (the e2e suite registers it).
const FIXTURE_ID: &str = "00000000-0000-4000-8000-000000000137";
/// The one page object of `test-vault.cerbo/`, "Index".
const INDEX_UUID: &str = "ba079793-b2ff-4ca6-ba88-8764ce6668c3";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn fixture() -> PathBuf {
    repo_root().join("test-vault.cerbo")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            copy_dir(&entry.path(), &target);
        } else if kind.is_file() {
            std::fs::copy(entry.path(), &target).unwrap();
        }
        // The local `cerbo/` symlink tree, if a developer built one, is not copied.
    }
}

/// `cerbo <args>` with private XDG dirs, run in `dir`.
fn cerbo(xdg: &Path, dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cerbo"))
        .env("XDG_CONFIG_HOME", xdg.join("config"))
        .env("XDG_CACHE_HOME", xdg.join("cache"))
        .env("XDG_DATA_HOME", xdg.join("data"))
        .env("XDG_RUNTIME_DIR", xdg.join("run"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    assert!(out.status.success(), "failed: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn fixture_vault_has_the_flat_layout() {
    let root = fixture();
    assert_eq!(layout::detect(&root), Layout::Flat);
    assert!(!layout::old::cerbo_dir(&root).exists(), "test-vault.cerbo/ still has .cerbo/");
    assert!(layout::object_dir(&root, INDEX_UUID).join("page.md").is_file());
    assert!(layout::object_dir(&root, INDEX_UUID).join("meta.ttl").is_file());
    assert_eq!(cerbo_core::vault_identity::read(&root).unwrap().as_deref(), Some(FIXTURE_ID));
    assert_eq!(read(&root.join(".gitignore")), "/cerbo/\n");
    for guide in layout::guide_files(&root) {
        let text = read(&guide);
        assert!(text.contains("<!-- cerbo:begin -->") && text.contains("<!-- cerbo:end -->"), "{}", guide.display());
    }
    assert!(read(&root.join("README.md")).contains(&format!("(vault/{INDEX_UUID}/page.md)")));
}

#[test]
fn fixture_vault_opens_and_needs_no_migration() {
    let xdg = TempDir::new().unwrap();
    let tmp = TempDir::new().unwrap();
    let vault = tmp.path().join("test-vault.cerbo");
    copy_dir(&fixture(), &vault);

    let listed = stdout(&cerbo(xdg.path(), &vault, &["page", "list", "--json"]));
    let pages: Vec<serde_json::Value> = serde_json::from_str(&listed).unwrap();
    let titles: Vec<&str> = pages.iter().filter_map(|p| p["title"].as_str()).collect();
    assert!(titles.contains(&"Index"), "{titles:?}");
    // The guide files are not objects.
    assert!(!titles.iter().any(|t| t.contains("README") || t.contains("AGENTS")), "{titles:?}");

    let migrated = stdout(&cerbo(xdg.path(), &vault, &["migrate"]));
    assert!(migrated.contains("Nothing to migrate"), "{migrated}");
}

/// The text of the man page section `# <name>`, up to the next `# ` heading.
fn man_section(man: &str, name: &str) -> String {
    let start = man.find(&format!("\n# {name}\n")).unwrap_or_else(|| panic!("no {name} section"));
    let rest = &man[start + 1..];
    let end = rest[2..].find("\n# ").map(|i| i + 2).unwrap_or(rest.len());
    rest[..end].to_string()
}

#[test]
fn man_page_storage_section_describes_the_flat_layout() {
    let man = read(&repo_root().join("cli/man/cerbo.md"));
    let storage = man_section(&man, "STORAGE");
    for needle in ["cerbo.toml", "vault/", "trash/", "README.md", "AGENTS.md", "<uuid>", "page.md", "meta.ttl", "cerbo:///<uuid>", "Annotations"] {
        assert!(storage.contains(needle), "STORAGE does not mention {needle}");
    }
    assert!(!storage.contains(".cerbo/objects"), "STORAGE still describes .cerbo/objects");
    assert!(!storage.contains("ontology-map.toml"), "STORAGE still names ontology-map.toml");
    assert!(man.contains("\n## migrate\n"), "no migrate command");
    // Outside the migrate command and the old-layout notes, nothing points into `.cerbo/`.
    for stale in [".cerbo/objects/<uuid>/`:", ".cerbo/trash/<timestamp>", ".cerbo/tree.toml`:", "vault's `.cerbo/ontology-map.toml`"] {
        assert!(!man.contains(stale), "man page still says {stale}");
    }
}

/// The AGENTS block sends agents to the man page for the commit message
/// format, so the man page must describe it (`vault-guide-files`).
#[test]
fn man_page_describes_the_commit_trailers_the_agents_block_points_to() {
    let agents = read(&fixture().join("AGENTS.md"));
    assert!(agents.contains("COMMIT MESSAGES") && agents.contains("man cerbo"), "{agents}");
    let man = read(&repo_root().join("cli/man/cerbo.md"));
    let commits = man_section(&man, "COMMIT MESSAGES");
    for needle in ["Cerbo-Format: 1", "Cerbo-Trigger", "Cerbo-Object", "Cerbo-File", "Cerbo-Resolved", "Co-authored-by", "migrate"] {
        assert!(commits.contains(needle), "COMMIT MESSAGES does not mention {needle}");
    }
    assert!(man_section(&man, "GUIDE FILES").contains("COMMIT MESSAGES"), "GUIDE FILES does not point to COMMIT MESSAGES");
}

#[test]
fn cli_skill_guide_uses_vault_paths() {
    let skill = read(&repo_root().join(".agents/skills/cerbo-cli/SKILL.md"));
    assert!(skill.contains("vault/<uuid>/"), "skill does not name vault/<uuid>/");
    assert!(skill.contains("cerbo.toml"));
    assert!(skill.contains("cerbo migrate"));
    for stale in [".cerbo/objects", ".cerbo/trash", ".cerbo/vault.toml", ".cerbo/ontology-map.toml", ".cerbo/tree.toml"] {
        assert!(!skill.contains(stale), "skill still says {stale}");
    }
}

/// Change `tree-layout-as-view` (task 4.2): the sidebar layout is the "All
/// notes" view object, so the docs no longer send anyone to a `tree.toml` at
/// the vault root, except where they say how an old one is moved.
#[test]
fn docs_put_the_sidebar_layout_in_the_default_view_object() {
    let man = read(&repo_root().join("cli/man/cerbo.md"));
    let storage = man_section(&man, "STORAGE");
    assert!(!storage.contains("tree.toml"), "STORAGE still names tree.toml");
    let folder = &man[man.find("\n## folder\n").expect("no folder command")..man.find("\n## view\n").expect("no view command")];
    for needle in ["\"All notes\"", "vault/<uuid>/view.toml", "all_pages = true", "view <uuid> created \"All notes\""] {
        assert!(folder.contains(needle), "folder section does not mention {needle}");
    }
    assert!(!man.contains("pinning `PATH` in `tree.toml`"), "folder create still pins in tree.toml");
    assert!(!man.contains("`.cerbo/tree.toml` becomes `tree.toml`"), "migrate still moves tree.toml to the root");

    // Only files in the Rust source fileset (nix/pkgs.nix) are read here, so
    // the check also runs in `nix build`; `docs/` stays out of it.
    let skill = read(&repo_root().join(".agents/skills/cerbo-cli/SKILL.md"));
    assert!(!skill.contains("tree.toml"), "the cerbo-cli skill still names tree.toml");
    assert!(skill.contains("vault/<uuid>/view.toml"), "the cerbo-cli skill does not say where the layout is");
}
