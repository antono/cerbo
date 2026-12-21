use std::process::Command;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use cerbo_core::prefix_map::{PrefixMap, MAP_FILE};

/// The registry name of a test's vault; its folder is `vault.cerbo`.
const VAULT_NAME: &str = "vault";

/// The folder of a test's vault: `<temp>/vault.cerbo`, made empty, inside a
/// temporary folder that is removed with it. Every vault folder must end in
/// `.cerbo` (spec `vault-folder-name`).
struct VaultDir {
    parent: TempDir,
    root: PathBuf,
}

impl VaultDir {
    fn new(parent: TempDir) -> Self {
        let root = parent.path().join(format!("{VAULT_NAME}.cerbo"));
        std::fs::create_dir_all(&root).unwrap();
        Self { parent, root }
    }

    fn path(&self) -> &Path {
        &self.root
    }

    /// The folder holding the vault folder.
    fn parent(&self) -> &Path {
        self.parent.path()
    }
}

struct TestContext {
    #[allow(dead_code)]
    tmp_dir: VaultDir,
    #[allow(dead_code)]
    xdg_dir: TempDir,
    config_dir: std::path::PathBuf,
    bin_path: std::path::PathBuf,
}

impl TestContext {
    fn cmd(&self) -> Command {
        cerbo_cmd(&self.bin_path, self.xdg_dir.path())
    }
}

/// `cerbo init` for the test's vault: the first time `cerbo init vault` in
/// the folder around it (which makes `vault.cerbo`), after that a plain
/// `cerbo init` inside the vault, which brings it up to date.
///
/// `target/tmp` lies in the checkout, which is a vault itself, and `cerbo
/// init NAME` refuses to make a vault inside another one (spec
/// `vault-init`). There the vault is made with the call `cerbo init NAME`
/// runs, `vault_init_named`, and the command is the plain `cerbo init` that
/// tops it up.
fn init_cmd(ctx: &TestContext) -> Command {
    init_cmd_in(ctx, ctx.tmp_dir.path())
}

/// [`init_cmd`] for any vault folder `root` named `<slug>.cerbo`.
fn init_cmd_in(ctx: &TestContext, root: &Path) -> Command {
    init_with(ctx.cmd(), root)
}

/// [`init_cmd`] for the vault folder `root` on the command `cmd`.
fn init_with(mut cmd: Command, root: &Path) -> Command {
    if cerbo_core::layout::config_file(root).is_file() {
        cmd.arg("init").current_dir(root);
        return cmd;
    }
    let name = cerbo_core::vault_folder::stem(root).expect("a vault folder named <slug>.cerbo").to_string();
    let parent = root.parent().unwrap();
    if cerbo_core::vault::find_vault_root(parent).is_some() {
        let cache = cmd
            .get_envs()
            .find(|(key, _)| *key == "XDG_CACHE_HOME")
            .and_then(|(_, value)| value)
            .map(|value| PathBuf::from(value).join("cerbo"))
            .expect("cerbo_cmd sets XDG_CACHE_HOME");
        cerbo_core::vault::vault_init_named(&cache, parent, &name, true).unwrap();
        cmd.arg("init").current_dir(root);
    } else {
        cmd.args(["init", name.as_str()]).current_dir(parent);
    }
    cmd
}

/// Make `root` a vault by hand: `vault/` and a `cerbo.toml` with a fresh id
/// followed by `extra` (prefix tables, say).
fn write_vault(root: &Path, extra: &str) {
    std::fs::create_dir_all(cerbo_core::layout::objects_dir(root)).unwrap();
    std::fs::write(
        cerbo_core::layout::config_file(root),
        format!("id = \"{}\"\n{extra}", cerbo_core::vault_identity::new_id()),
    )
    .unwrap();
}

/// A folder for a test vault outside the system temp folders, which the
/// CLI never auto-registers: cargo's per-target `target/tmp`.
fn vault_tmp_dir() -> TempDir {
    TempDir::new_in(env!("CARGO_TARGET_TMPDIR")).unwrap()
}

/// [`vault_tmp_dir`] holding an empty `vault.cerbo` folder for a vault.
fn vault_dir() -> VaultDir {
    VaultDir::new(vault_tmp_dir())
}

fn setup() -> TestContext {
    let tmp_dir = vault_dir();
    let xdg_dir = TempDir::new().unwrap();
    // The vault root: the folder holding `cerbo.toml`, `vault/` and `trash/`.
    let config_dir = tmp_dir.path().to_path_buf();

    // Cargo builds the binary for us and hands us its path, so this works in any
    // checkout and inside the Nix sandbox.
    let bin_path = std::path::PathBuf::from(env!("CARGO_BIN_EXE_cerbo"));

    TestContext {
        tmp_dir,
        xdg_dir,
        config_dir,
        bin_path,
    }
}

#[test]
fn test_init_creates_cerbo_directory() {
    let ctx = setup();

    let output = init_cmd(&ctx)
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(cerbo_core::layout::objects_dir(&ctx.config_dir).is_dir());
    assert!(!ctx.config_dir.join(".cerbo").exists(), "init makes no .cerbo/");
    assert!(!ctx.config_dir.join("index.json").exists(), "index.json is no longer part of a vault");
    assert!(ctx.config_dir.join(MAP_FILE).is_file(), "init writes the prefix map");
    PrefixMap::load(&ctx.config_dir).expect("the prefix map is valid TOML");
    // Spec `vault-init`: README.md and AGENTS.md, each with a Cerbo block.
    for guide in ["README.md", "AGENTS.md"] {
        let text = std::fs::read_to_string(ctx.config_dir.join(guide)).unwrap();
        assert!(text.starts_with("<!-- cerbo:begin -->\n") && text.ends_with("<!-- cerbo:end -->\n"), "{guide}: {text}");
    }
    let agents = std::fs::read_to_string(ctx.config_dir.join("AGENTS.md")).unwrap();
    assert!(agents.contains("cerbo:///<uuid>") && agents.contains("vault/<uuid>/"), "{agents}");
}

#[test]
fn test_init_warns_about_broken_guide_markers_and_leaves_the_file() {
    let ctx = setup();
    // `cerbo init NAME` wants an empty folder; a plain `cerbo init` tops up
    // the vault around it, here one with a README whose markers are broken.
    write_vault(ctx.tmp_dir.path(), "");
    let broken = "My notes\n<!-- cerbo:begin -->\nno end\n";
    std::fs::write(ctx.config_dir.join("README.md"), broken).unwrap();

    let output = init_cmd(&ctx).output().unwrap();

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("README.md"), "{stderr}");
    assert_eq!(std::fs::read_to_string(ctx.config_dir.join("README.md")).unwrap(), broken);
    assert!(ctx.config_dir.join("AGENTS.md").is_file());
}

#[test]
fn test_init_idempotent() {
    let ctx = setup();

    // First init
    let output1 = init_cmd(&ctx)
        .output()
        .unwrap();

    assert!(output1.status.success());

    // Second init should succeed (idempotent)
    let output2 = init_cmd(&ctx)
        .output()
        .unwrap();

    assert!(output2.status.success());
}

#[test]
fn test_page_create_and_read() {
    let ctx = setup();

    // Init vault
    let _ = init_cmd(&ctx)
        .output();

    // Create page
    let output = ctx.cmd()
        .args(["page", "create", "Test Page"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    assert!(output.status.success());
    let output_str = String::from_utf8(output.stdout).unwrap();
    let uuid = output_str
        .trim()
        .split(": ")
        .nth(1)
        .unwrap_or("")
        .trim()
        .to_string();
    assert!(!uuid.is_empty());
    assert!(cerbo_core::layout::objects_dir(&ctx.config_dir).join(&uuid).exists());

    // Read page
    let output = ctx.cmd()
        .args(["page", "read", &uuid])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    assert!(output.status.success());
    let content = String::from_utf8(output.stdout).unwrap();
    assert!(content.contains("# Test Page"));
}

#[test]
fn test_page_write_and_read() {
    let ctx = setup();

    // Init and create
    let _ = init_cmd(&ctx)
        .output();

    let output = ctx.cmd()
        .args(["page", "create", "Editable Page"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    let output_str = String::from_utf8(output.stdout).unwrap();
    let uuid = output_str
        .trim()
        .split(": ")
        .nth(1)
        .unwrap_or("")
        .trim()
        .to_string();

    // Write
    let new_content = "# Editable Page\n\nUpdated content here.";
    let output = ctx.cmd()
        .args(["page", "write", &uuid, new_content])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    assert!(output.status.success());

    // Read back
    let output = ctx.cmd()
        .args(["page", "read", &uuid])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    let content = String::from_utf8(output.stdout).unwrap();
    assert!(content.contains("Updated content here."));
}

#[test]
fn test_page_delete() {
    let ctx = setup();

    // Init and create
    let _ = init_cmd(&ctx)
        .output();

    let output = ctx.cmd()
        .args(["page", "create", "Page to Delete"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    let output_str = String::from_utf8(output.stdout).unwrap();
    let uuid = output_str
        .trim()
        .split(": ")
        .nth(1)
        .unwrap_or("")
        .trim()
        .to_string();

    // Delete
    let output = ctx.cmd()
        .args(["page", "delete", &uuid])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(!cerbo_core::layout::objects_dir(&ctx.config_dir).join(&uuid).exists());
}

#[test]
fn test_page_list() {
    let ctx = setup();

    // Init and create several pages
    let _ = init_cmd(&ctx)
        .output();

    for i in 1..=3 {
        let _ = ctx.cmd()
            .args(["page", "create", &format!("Page {}", i)])
            .current_dir(ctx.tmp_dir.path())
            .output();
    }

    // List pages
    let output = ctx.cmd()
        .args(["page", "list"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    assert!(output.status.success());
    let output_str = String::from_utf8(output.stdout).unwrap();
    assert!(output_str.contains("Page 1"));
    assert!(output_str.contains("Page 2"));
    assert!(output_str.contains("Page 3"));
}

fn vp_init(ctx: &TestContext, root: &Path) {
    let output = init_cmd_in(ctx, root).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

fn vp_create(ctx: &TestContext, root: &Path, title: &str) -> String {
    let output = page_create_in(ctx, root, title);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    stdout_json(&output)["uuid"].as_str().unwrap().to_string()
}

fn vp_run(ctx: &TestContext, root: &Path, args: &[&str]) -> std::process::Output {
    ctx.cmd().args(args).current_dir(root).output().unwrap()
}

fn vp_path_of(ctx: &TestContext, root: &Path, uuid: &str) -> serde_json::Value {
    let pages = stdout_json(&page_list_in(ctx, root));
    pages
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["uuid"] == uuid)
        .unwrap_or_else(|| panic!("{uuid} not listed in {pages}"))["virtualPath"]
        .clone()
}

#[test]
fn test_page_move_sets_and_clears_the_virtual_path() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    vp_init(&ctx, root);
    let uuid = vp_create(&ctx, root, "Ownership");

    let output = vp_run(&ctx, root, &["page", "move", &uuid, "notes/rust"]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), format!("Moved {uuid} to notes/rust"));
    assert!(meta_of(root, &uuid).contains("virtualPath"));
    assert_eq!(vp_path_of(&ctx, root, &uuid), "notes/rust");

    let output = vp_run(&ctx, root, &["page", "move", &uuid, "--root", "--json"]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let json = stdout_json(&output);
    assert_eq!(json["uuid"], uuid.as_str());
    assert!(json["virtualPath"].is_null(), "{json}");
    assert!(!meta_of(root, &uuid).contains("virtualPath"));
    assert!(vp_path_of(&ctx, root, &uuid).is_null());
}

#[test]
fn test_page_move_rejects_an_invalid_path_without_writing() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    vp_init(&ctx, root);
    let uuid = vp_create(&ctx, root, "Ownership");
    let before = meta_of(root, &uuid);

    let output = vp_run(&ctx, root, &["page", "move", &uuid, "notes/"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("leading or trailing slash"), "{stderr}");
    assert_eq!(meta_of(root, &uuid), before);
}

#[test]
fn test_page_move_needs_exactly_one_target() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    vp_init(&ctx, root);
    let uuid = vp_create(&ctx, root, "Ownership");

    let both = vp_run(&ctx, root, &["page", "move", &uuid, "notes", "--root"]);
    assert!(!both.status.success());
    let stderr = String::from_utf8_lossy(&both.stderr);
    assert!(stderr.contains("cannot be used with") || stderr.contains("Usage"), "{stderr}");

    let neither = vp_run(&ctx, root, &["page", "move", &uuid]);
    assert!(!neither.status.success());
    let stderr = String::from_utf8_lossy(&neither.stderr);
    assert!(stderr.contains("required") || stderr.contains("Usage"), "{stderr}");
}

#[test]
fn test_page_move_unknown_uuid_fails() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    vp_init(&ctx, root);

    let output = vp_run(&ctx, root, &["page", "move", "00000000-0000-0000-0000-000000000000", "notes"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Object not found"), "{stderr}");
}

#[test]
fn test_folder_rename_moves_nested_pages() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    vp_init(&ctx, root);
    let a = vp_create(&ctx, root, "A");
    let b = vp_create(&ctx, root, "B");
    let c = vp_create(&ctx, root, "C");
    assert!(vp_run(&ctx, root, &["page", "move", &a, "notes"]).status.success());
    assert!(vp_run(&ctx, root, &["page", "move", &b, "notes/rust"]).status.success());
    assert!(vp_run(&ctx, root, &["page", "move", &c, "other"]).status.success());

    let output = vp_run(&ctx, root, &["folder", "rename", "notes", "archive"]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "Renamed notes to archive (2 pages)");
    assert_eq!(vp_path_of(&ctx, root, &a), "archive");
    assert_eq!(vp_path_of(&ctx, root, &b), "archive/rust");
    assert_eq!(vp_path_of(&ctx, root, &c), "other");

    let output = vp_run(&ctx, root, &["folder", "rename", "archive", "notes", "--json"]);
    assert!(output.status.success());
    let json = stdout_json(&output);
    assert_eq!(json["from"], "archive");
    assert_eq!(json["to"], "notes");
    assert_eq!(json["pages"], 2);
    assert_eq!(json["failed"].as_array().unwrap().len(), 0);
}

#[test]
fn test_folder_rename_with_no_matching_pages_reports_zero() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    vp_init(&ctx, root);
    vp_create(&ctx, root, "A");

    let output = vp_run(&ctx, root, &["folder", "rename", "nothing", "here"]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stdout).contains("(0 pages)"));
}

#[test]
fn test_folder_rename_rejects_an_invalid_new_prefix_before_writing() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    vp_init(&ctx, root);
    let a = vp_create(&ctx, root, "A");
    assert!(vp_run(&ctx, root, &["page", "move", &a, "notes"]).status.success());
    let before = meta_of(root, &a);

    let output = vp_run(&ctx, root, &["folder", "rename", "notes", "/archive"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("leading or trailing slash"));
    assert_eq!(meta_of(root, &a), before);
}

#[test]
fn test_page_list_shows_virtual_paths() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    vp_init(&ctx, root);
    let nested = vp_create(&ctx, root, "Ownership");
    let plain = vp_create(&ctx, root, "Home");
    assert!(vp_run(&ctx, root, &["page", "move", &nested, "notes/rust"]).status.success());

    let output = vp_run(&ctx, root, &["page", "list"]);
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains(&format!("{nested}: Ownership [notes/rust]")), "{text}");
    assert!(text.contains(&format!("{plain}: Home\n")), "{text}");

    let pages = stdout_json(&page_list_in(&ctx, root));
    for p in pages.as_array().unwrap() {
        assert!(p.get("virtualPath").is_some(), "{p}");
    }
    assert_eq!(vp_path_of(&ctx, root, &nested), "notes/rust");
    assert!(vp_path_of(&ctx, root, &plain).is_null());
}

#[test]
fn test_resolve_command() {
    let ctx = setup();

    // Init and create
    let _ = init_cmd(&ctx)
        .output();

    let output = ctx.cmd()
        .args(["page", "create", "Resolvable Page"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    let output_str = String::from_utf8(output.stdout).unwrap();
    let uuid = output_str
        .trim()
        .split(": ")
        .nth(1)
        .unwrap_or("")
        .trim()
        .to_string();

    // Resolve
    let output = ctx.cmd()
        .args(["resolve", &uuid])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    assert!(output.status.success());
    let path = String::from_utf8(output.stdout).unwrap();
    assert!(path.contains(&uuid));
    assert!(Path::new(path.trim()).exists());
}

#[test]
#[ignore = "requires network access; run with `cargo test -- --ignored`"]
fn test_import_ontology() {
    let ctx = setup();

    // Init vault (this bundles Schema.org and FOAF)
    let _ = init_cmd(&ctx)
        .output();

    // Verify ontologies were bundled and registered with their namespaces
    let map = PrefixMap::load(&ctx.config_dir).unwrap();
    assert_eq!(map.prefixes["schema"].namespace.as_deref(), Some("https://schema.org/"));
    assert_eq!(map.prefixes["foaf"].namespace.as_deref(), Some("http://xmlns.com/foaf/0.1/"));

    // Import a new ontology
    let output = ctx.cmd()
        .args(["import-ontology", "https://schema.org/version/latest/schemaorg-current-https.ttl"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    assert!(output.status.success());
    let output_str = String::from_utf8(output.stdout).unwrap();
    assert!(output_str.contains("UUID:"));
}

/// Serves `body` to every request on a local port, for as long as the test
/// process runs, and returns its `http://127.0.0.1:<port>/vocab.ttl` address.
fn serve_document(body: &'static str) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut request = [0u8; 4096];
            let _ = stream.read(&mut request);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(body.as_bytes()));
        }
    });
    format!("http://{addr}/vocab.ttl")
}

/// A vault made by hand (no network-bound `cerbo init`) with an empty v2 map,
/// plus an ontology document served on a local port (imports fetch only
/// http and https).
fn setup_offline_vault() -> (TestContext, String) {
    let ctx = setup();
    write_vault(&ctx.config_dir, "");
    let url = serve_document("@prefix ex: <https://example.org/vocab#> .\nex:Person a <http://www.w3.org/2000/01/rdf-schema#Class> .\n");
    (ctx, url)
}

fn object_count(ctx: &TestContext) -> usize {
    std::fs::read_dir(cerbo_core::layout::objects_dir(&ctx.config_dir)).unwrap().count()
}

#[test]
fn test_import_ontology_registers_prefix_and_namespace() {
    let (ctx, url) = setup_offline_vault();

    let output = ctx.cmd()
        .args(["import-ontology", &url, "--prefix", "ex", "--namespace", "https://example.org/vocab#", "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let out: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let uuid = out["uuid"].as_str().unwrap().to_string();

    let map = PrefixMap::load(&ctx.config_dir).unwrap();
    assert_eq!(map.prefixes["ex"].namespace.as_deref(), Some("https://example.org/vocab#"));
    assert_eq!(map.prefixes["ex"].ontology.as_deref(), Some(uuid.as_str()));

    // A page that uses the prefix now resolves to the full IRI.
    let page_uuid = "aaaaaaaa-0000-0000-0000-000000000137";
    let page_dir = cerbo_core::layout::objects_dir(&ctx.config_dir).join(page_uuid);
    std::fs::create_dir_all(&page_dir).unwrap();
    std::fs::write(page_dir.join("page.md"), "[Alice]{ex:Person}").unwrap();
    std::fs::write(
        page_dir.join("meta.ttl"),
        format!(
            "<cerbo:///{page_uuid}> a <https://schema.org/NoteDigitalDocument> ; \
             <https://schema.org/name> \"Alice\" ."
        ),
    )
    .unwrap();
    let output = ctx.cmd()
        .args(["index", "--page", page_uuid])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let ttl = std::fs::read_to_string(page_dir.join("annotations.ttl")).unwrap();
    assert!(ttl.contains("<https://example.org/vocab#Person>"), "{ttl}");
}

#[test]
fn test_import_ontology_without_namespace_leaves_map_alone() {
    let (ctx, url) = setup_offline_vault();
    let map_path = ctx.config_dir.join(MAP_FILE);
    let map_before = std::fs::read_to_string(&map_path).unwrap();

    let output = ctx.cmd()
        .args(["import-ontology", &url])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stdout).contains("UUID:"));
    assert_eq!(object_count(&ctx), 1, "the ontology object is created");

    assert_eq!(std::fs::read_to_string(&map_path).unwrap(), map_before);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--prefix") && stderr.contains("--namespace"), "{stderr}");
}

#[test]
fn test_import_ontology_with_only_one_flag_fails() {
    let (ctx, url) = setup_offline_vault();
    let map_path = ctx.config_dir.join(MAP_FILE);
    let map_before = std::fs::read_to_string(&map_path).unwrap();

    for args in [
        vec!["import-ontology", url.as_str(), "--prefix", "ex"],
        vec!["import-ontology", url.as_str(), "--namespace", "https://example.org/vocab#"],
    ] {
        let output = ctx.cmd()
            .args(&args)
            .current_dir(ctx.tmp_dir.path())
            .output()
            .unwrap();
        assert!(!output.status.success(), "{args:?} must fail");
        assert_eq!(object_count(&ctx), 0, "{args:?} must create no object");
        assert_eq!(std::fs::read_to_string(&map_path).unwrap(), map_before);
    }
}

#[test]
fn test_import_ontology_rejects_an_invalid_namespace_before_creating_anything() {
    let (ctx, url) = setup_offline_vault();

    let output = ctx.cmd()
        .args(["import-ontology", &url, "--prefix", "ex", "--namespace", "not an iri"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(object_count(&ctx), 0);
}

#[test]
fn test_old_vault_not_compatible() {
    let ctx = setup();

    // Init the vault, then put a fake old-style page (with slug-based
    // storage) next to `vault/`: it is NOT recognised as a page.
    let _ = init_cmd(&ctx)
        .output();
    let old_slug_dir = ctx.tmp_dir.path().join("old-style-page");
    std::fs::create_dir_all(&old_slug_dir).unwrap();
    std::fs::write(old_slug_dir.join("page.md"), "# Old Style Page\n\nThis is old.\n").unwrap();

    // List pages - should NOT find "old-style-page"
    let output = ctx.cmd()
        .args(["page", "list"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    let output_str = String::from_utf8(output.stdout).unwrap();
    assert!(!output_str.contains("old-style-page"));

    // The old page.md is NOT in vault/
    // This demonstrates the breaking change
}

// ── Integration Tests for `cerbo index` Command ────────────────────────

#[test]
fn test_index_full_vault_rebuild() {
    let ctx = setup();

    // Init vault
    init_cmd(&ctx)
        .output()
        .unwrap();

    // Create two pages
    let output1 = ctx.cmd()
        .args(["page", "create", "Page 1"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    let uuid1 = extract_uuid(&output1.stdout);

    let output2 = ctx.cmd()
        .args(["page", "create", "Page 2"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    let uuid2 = extract_uuid(&output2.stdout);

    // Write content with link from page1 to page2
    let content = format!("Link to [page2](cerbo:///{})", uuid2);
    let page1_path = cerbo_core::layout::objects_dir(&ctx.config_dir).join(&uuid1).join("page.md");
    std::fs::write(&page1_path, content).unwrap();

    // Run index
    let output = ctx.cmd()
        .arg("index")
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    assert!(output.status.success());
    let output_str = String::from_utf8(output.stdout).unwrap();
    assert!(output_str.contains("Indexed 2 pages"));
    assert!(output_str.contains("Found 1 links"));

    // The link target gets no file: backlinks come from the semantic index.
    let target_dir = cerbo_core::layout::objects_dir(&ctx.config_dir).join(&uuid2);
    let mut target_files: Vec<_> = std::fs::read_dir(&target_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    target_files.sort();
    assert_eq!(target_files, ["annotations.ttl", "meta.ttl", "page.md"], "only the page's own files");

    let output = ctx.cmd()
        .args(["page", "backlinks", &uuid2])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), format!("{uuid1}: Page 1\n"));
}

/// The id of the vault at `root` (`cerbo.toml`), written the way Cerbo
/// does on first use when it is still missing.
fn vault_id_of(root: &Path) -> String {
    cerbo_core::vault_identity::ensure(root, cerbo_core::vault_identity::new_id).unwrap().expect("not a vault")
}

/// The absolute IRI of object `uuid` of the vault at `root`, as the index has it.
fn object_iri_in(root: &Path, uuid: &str) -> String {
    cerbo_core::uri::absolute(&vault_id_of(root), uuid)
}

/// A vault with no network-fetched ontologies, so the test runs offline.
fn setup_empty_vault() -> TestContext {
    let ctx = setup();
    write_vault(&ctx.config_dir, "");
    ctx
}

fn create_page(ctx: &TestContext, title: &str) -> String {
    let output = ctx.cmd()
        .args(["page", "create", title])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    extract_uuid(&output.stdout)
}

fn write_page(ctx: &TestContext, uuid: &str, content: &str) {
    let output = ctx.cmd()
        .args(["page", "write", uuid, content])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn test_page_backlinks_as_json() {
    let ctx = setup_empty_vault();
    let target = create_page(&ctx, "Target");
    let beta = create_page(&ctx, "Beta");
    let alpha = create_page(&ctx, "Alpha");
    create_page(&ctx, "Unrelated");
    write_page(&ctx, &beta, &format!("# Beta\n\n[T](cerbo:///{target}) [again]({})", object_iri_in(ctx.tmp_dir.path(), &target)));
    write_page(&ctx, &alpha, &format!("# Alpha\n\n[T](cerbo:///{target})"));

    let output = ctx.cmd()
        .args(["page", "backlinks", &target, "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let entries: serde_json::Value = serde_json::from_slice(&output.stdout)
        .expect("stdout must be only a JSON array");
    assert_eq!(
        entries,
        serde_json::json!([
            {"uuid": alpha, "title": "Alpha", "objectType": "Note"},
            {"uuid": beta, "title": "Beta", "objectType": "Note"},
        ])
    );

    // The index lives in the user cache, never in the vault.
    assert!(ctx.xdg_dir.path().join("cache").join("cerbo").join("index").is_dir());
    let mut vault_entries: Vec<_> = std::fs::read_dir(ctx.tmp_dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    vault_entries.sort();
    // Page creates bring the guide files up to date; nothing else is written.
    assert_eq!(vault_entries, ["AGENTS.md", "README.md", "cerbo.toml", "vault"], "something else was written into the vault");

    // A page with no backlinks is an empty array.
    let output = ctx.cmd()
        .args(["page", "backlinks", &alpha, "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap(), serde_json::json!([]));
}

#[test]
fn test_page_backlinks_unknown_object() {
    let ctx = setup_empty_vault();
    create_page(&ctx, "Some page");

    let output = ctx.cmd()
        .args(["page", "backlinks", "00000000-0000-0000-0000-000000000000"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Object not found"), "{stderr}");
}

#[test]
fn test_index_single_page_incremental() {
    let ctx = setup();

    // Init vault
    init_cmd(&ctx)
        .output()
        .unwrap();

    // Create page with annotation
    let output = ctx.cmd()
        .args(["page", "create", "Test Page"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    let uuid = extract_uuid(&output.stdout);

    // Write content with annotation
    let page_path = cerbo_core::layout::objects_dir(&ctx.config_dir).join(&uuid).join("page.md");
    std::fs::write(&page_path, "Some [knowledge]{schema:Thing} here").unwrap();

    // Run incremental index on single page
    let output = ctx.cmd()
        .args(["index", "--page", &uuid])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    assert!(output.status.success());
    let output_str = String::from_utf8(output.stdout).unwrap();
    assert!(output_str.contains("Indexed 1 pages"));
    assert!(output_str.contains("1 annotations"));

    // Verify annotations.ttl was created
    let annotations_path = cerbo_core::layout::objects_dir(&ctx.config_dir).join(&uuid).join("annotations.ttl");
    assert!(annotations_path.exists());
    let annotations = std::fs::read_to_string(&annotations_path).unwrap();
    assert!(annotations.contains("knowledge"));
}

#[test]
fn test_index_with_explicit_vault_path() {
    let ctx = setup();

    // Init vault
    init_cmd(&ctx)
        .output()
        .unwrap();

    // Create page
    let output = ctx.cmd()
        .args(["page", "create", "Test Page"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(output.status.success());

    // Run index from different directory with explicit --vault path
    let output = ctx.cmd()
        .args(["index", "--vault", ctx.tmp_dir.path().to_str().unwrap()])
        .current_dir("/tmp")
        .output()
        .unwrap();

    assert!(output.status.success());
    let output_str = String::from_utf8(output.stdout).unwrap();
    assert!(output_str.contains("Indexed 1 pages"));
}

#[test]
fn test_index_git_style_discovery_from_subdirectory() {
    let ctx = setup();

    // Init vault
    init_cmd(&ctx)
        .output()
        .unwrap();

    // Create page
    let output = ctx.cmd()
        .args(["page", "create", "Test Page"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(output.status.success());

    // Create subdirectory
    let subdir = ctx.tmp_dir.path().join("subdir");
    std::fs::create_dir_all(&subdir).unwrap();

    // Run index from subdirectory (should discover vault like Git)
    let output = ctx.cmd()
        .arg("index")
        .current_dir(&subdir)
        .output()
        .unwrap();

    assert!(output.status.success());
    let output_str = String::from_utf8(output.stdout).unwrap();
    assert!(output_str.contains("Indexed 1 pages"));
}

#[test]
fn test_index_json_output() {
    let ctx = setup();

    // Init vault
    init_cmd(&ctx)
        .output()
        .unwrap();

    // Create page
    ctx.cmd()
        .args(["page", "create", "Test Page"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    // Run index with --json
    let output = ctx.cmd()
        .args(["index", "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    assert!(output.status.success());
    let output_str = String::from_utf8(output.stdout).unwrap();
    
    // Parse JSON
    let json: serde_json::Value = serde_json::from_str(&output_str).unwrap();
    assert_eq!(json["pages_processed"], 1);
    assert!(json.get("links_found").is_some());
    assert!(json.get("annotations_found").is_some());
    assert_eq!(json["errors"], 0);
}

// Helper to extract UUID from command output
fn extract_uuid(stdout: &[u8]) -> String {
    String::from_utf8(stdout.to_vec())
        .unwrap()
        .trim()
        .split(": ")
        .nth(1)
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Run the cerbo binary with isolated XDG dirs so tests don't touch the real user config.
fn cerbo_cmd(bin: &std::path::Path, xdg_home: &std::path::Path) -> Command {
    let mut cmd = Command::new(bin);
    // The runtime dir is isolated too: a daemon of the real user must not
    // answer these commands.
    cmd.env("XDG_CONFIG_HOME", xdg_home.join("config"))
        .env("XDG_CACHE_HOME", xdg_home.join("cache"))
        .env("XDG_RUNTIME_DIR", xdg_home.join("run"));
    // `$TMPDIR` is a temp root the CLI never auto-registers vaults in. In the
    // Nix build sandbox it is `/build`, which also holds `target/tmp` (see
    // `vault_tmp_dir`), so give the binary its own, holding no test vault.
    let tmp = xdg_home.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    cmd.env("TMPDIR", tmp);
    // A test that names no folder runs in an empty one, never in the crate's
    // folder: the checkout may be a vault itself, and CWD discovery would
    // find it.
    let cwd = xdg_home.join("cwd");
    std::fs::create_dir_all(&cwd).unwrap();
    cmd.current_dir(cwd);
    cmd
}

// ── CWD vault auto-discovery tests ────────────────────────────────────────────

#[test]
fn test_cwd_vault_registered_auto_discovery() {
    let ctx = setup();
    let xdg = TempDir::new().unwrap();

    // Init vault
    init_with(cerbo_cmd(&ctx.bin_path, xdg.path()), ctx.tmp_dir.path())
        .output()
        .unwrap();

    // Register the vault
    let add_out = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["vault", "add", "TestVault", ctx.tmp_dir.path().to_str().unwrap()])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(add_out.status.success(), "vault add failed: {}", String::from_utf8_lossy(&add_out.stderr));

    // Create a page
    let create_out = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["page", "create", "Discovery Page"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(create_out.status.success());

    // List pages WITHOUT --vault — should auto-discover from CWD
    let list_out = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["page", "list", "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(list_out.status.success(), "page list failed: {}", String::from_utf8_lossy(&list_out.stderr));
    let pages: serde_json::Value = serde_json::from_slice(&list_out.stdout).unwrap();
    let titles: Vec<&str> = pages.as_array().unwrap()
        .iter()
        .filter_map(|p| p["title"].as_str())
        .collect();
    assert!(titles.contains(&"Discovery Page"), "expected page not found in: {:?}", titles);
}

#[test]
fn test_explicit_vault_flag_overrides_cwd() {
    let ctx = setup();
    let xdg = TempDir::new().unwrap();

    // Create two vaults
    let vault_a = VaultDir::new(TempDir::new().unwrap());
    let vault_b = VaultDir::new(TempDir::new().unwrap());

    for v in &[vault_a.path(), vault_b.path()] {
        init_with(cerbo_cmd(&ctx.bin_path, xdg.path()), v)
            .output()
            .unwrap();
    }

    // Register vault-A
    let add_a = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["vault", "add", "VaultA", vault_a.path().to_str().unwrap()])
        .current_dir(vault_a.path())
        .output()
        .unwrap();
    assert!(add_a.status.success());
    let vault_a_id = String::from_utf8(add_a.stdout).unwrap()
        .split(':').next().unwrap_or("").trim().to_string();
    assert!(!vault_a_id.is_empty(), "could not extract vault-A id");

    // Register vault-B
    cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["vault", "add", "VaultB", vault_b.path().to_str().unwrap()])
        .current_dir(vault_b.path())
        .output()
        .unwrap();

    // Create a page in vault-A (from vault-A dir)
    let create_out = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["page", "create", "VaultA Page", "--json"])
        .current_dir(vault_a.path())
        .output()
        .unwrap();
    assert!(create_out.status.success());

    // List pages with --vault vault-A-id from vault-B dir → should show vault-A's page
    let list_out = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["page", "list", "--vault", &vault_a_id, "--json"])
        .current_dir(vault_b.path())
        .output()
        .unwrap();
    assert!(list_out.status.success(), "page list --vault failed: {}", String::from_utf8_lossy(&list_out.stderr));
    let pages: serde_json::Value = serde_json::from_slice(&list_out.stdout).unwrap();
    let titles: Vec<&str> = pages.as_array().unwrap()
        .iter()
        .filter_map(|p| p["title"].as_str())
        .collect();
    assert!(titles.contains(&"VaultA Page"), "expected VaultA page in: {:?}", titles);
}

#[test]
fn test_unregistered_cwd_vault_auto_registers_silently() {
    let ctx = setup();
    let xdg = TempDir::new().unwrap();

    // Init vault but do NOT register it manually
    init_with(cerbo_cmd(&ctx.bin_path, xdg.path()), ctx.tmp_dir.path())
        .output()
        .unwrap();

    // page list should succeed and produce NO warning on stderr (auto-registered silently)
    let list_out = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["page", "list", "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(list_out.status.success(), "page list failed: {}", String::from_utf8_lossy(&list_out.stderr));
    let stderr = String::from_utf8_lossy(&list_out.stderr);
    assert!(
        !stderr.contains("not registered"),
        "unexpected 'not registered' warning; auto-registration should be silent: {}", stderr
    );
}

#[test]
fn test_auto_registration_appears_in_vault_list() {
    let ctx = setup();
    let xdg = TempDir::new().unwrap();

    // Init vault without manually registering it
    init_with(cerbo_cmd(&ctx.bin_path, xdg.path()), ctx.tmp_dir.path())
        .output()
        .unwrap();

    // Run any command from inside the vault to trigger auto-registration
    cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["page", "list", "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    // vault list --json should now show the vault with is_auto: true
    let list_out = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["vault", "list", "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(list_out.status.success(), "vault list failed: {}", String::from_utf8_lossy(&list_out.stderr));
    let vaults: serde_json::Value = serde_json::from_slice(&list_out.stdout).unwrap();
    let vaults_arr = vaults.as_array().unwrap();
    assert_eq!(vaults_arr.len(), 1, "expected 1 vault in list");
    assert_eq!(vaults_arr[0]["is_auto"], serde_json::Value::Bool(true));
}

#[test]
fn init_inside_another_vault_is_refused_and_registers_nothing() {
    // Spec `vault-init`: `cerbo init NAME` fails, writing nothing, when the
    // current directory is inside a vault.
    let ctx = setup();
    write_vault(ctx.tmp_dir.path(), "");
    let inside = ctx.tmp_dir.path().join("inside");
    std::fs::create_dir_all(&inside).unwrap();

    let out = ctx.cmd().args(["init", "inner"]).current_dir(&inside).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("cannot create a vault inside the vault"), "{stderr}");
    assert!(!inside.join("inner.cerbo").exists(), "nothing written");

    let list = ctx.cmd().args(["vault", "list", "--json"]).output().unwrap();
    let vaults: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(vaults.as_array().unwrap().len(), 0, "nothing registered: {vaults}");
}

#[test]
fn test_auto_registration_is_idempotent() {
    let ctx = setup();
    let xdg = TempDir::new().unwrap();

    init_with(cerbo_cmd(&ctx.bin_path, xdg.path()), ctx.tmp_dir.path())
        .output()
        .unwrap();

    // Run twice from the same vault
    for _ in 0..2 {
        cerbo_cmd(&ctx.bin_path, xdg.path())
            .args(["page", "list", "--json"])
            .current_dir(ctx.tmp_dir.path())
            .output()
            .unwrap();
    }

    let list_out = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["vault", "list", "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    let vaults: serde_json::Value = serde_json::from_slice(&list_out.stdout).unwrap();
    assert_eq!(vaults.as_array().unwrap().len(), 1, "duplicate entry on second invocation");
}

#[test]
fn test_vault_approve_promotes_auto_to_manual() {
    let ctx = setup();
    let xdg = TempDir::new().unwrap();

    init_with(cerbo_cmd(&ctx.bin_path, xdg.path()), ctx.tmp_dir.path())
        .output()
        .unwrap();

    // Trigger auto-registration
    cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["page", "list", "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    // Get the auto-registered vault ID
    let list_out = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["vault", "list", "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    let vaults: serde_json::Value = serde_json::from_slice(&list_out.stdout).unwrap();
    let id = vaults[0]["id"].as_str().unwrap().to_string();

    // Approve it
    let approve_out = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["vault", "approve", &id, "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    assert!(approve_out.status.success(), "vault approve failed: {}", String::from_utf8_lossy(&approve_out.stderr));

    // Subsequent vault list should show is_auto: false
    let list_out2 = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["vault", "list", "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    let vaults2: serde_json::Value = serde_json::from_slice(&list_out2.stdout).unwrap();
    assert_eq!(vaults2.as_array().unwrap().len(), 1);
    assert_eq!(vaults2[0]["is_auto"], serde_json::Value::Bool(false));
}

#[test]
fn test_vault_remove_works_on_auto_vault() {
    let ctx = setup();
    let xdg = TempDir::new().unwrap();

    init_with(cerbo_cmd(&ctx.bin_path, xdg.path()), ctx.tmp_dir.path())
        .output()
        .unwrap();

    // Trigger auto-registration
    cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["page", "list", "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    // Get ID
    let list_out = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["vault", "list", "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    let vaults: serde_json::Value = serde_json::from_slice(&list_out.stdout).unwrap();
    let id = vaults[0]["id"].as_str().unwrap().to_string();

    // Remove it — run from a plain dir so it doesn't re-register during the command
    let plain = TempDir::new().unwrap();
    let remove_out = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["vault", "remove", &id, "--json"])
        .current_dir(plain.path())
        .output()
        .unwrap();
    assert!(remove_out.status.success(), "vault remove failed: {}", String::from_utf8_lossy(&remove_out.stderr));

    // vault list should now be empty (running from plain dir)
    let list_out2 = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["vault", "list", "--json"])
        .current_dir(plain.path())
        .output()
        .unwrap();
    let vaults2: serde_json::Value = serde_json::from_slice(&list_out2.stdout).unwrap();
    assert_eq!(vaults2.as_array().unwrap().len(), 0, "vault should be gone after remove");
}

/// `vault remove --missing` drops the auto-registered vault whose folder was
/// deleted (a scratch folder, say), and `vault list` marks it before.
#[test]
fn test_vault_remove_missing() {
    let ctx = setup();
    let xdg = TempDir::new().unwrap();
    let scratch = vault_tmp_dir();
    let vault = scratch.path().join("v.cerbo");
    let run = |args: &[&str], dir: &std::path::Path| {
        let out = cerbo_cmd(&ctx.bin_path, xdg.path()).args(args).current_dir(dir).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    };
    let init = init_with(cerbo_cmd(&ctx.bin_path, xdg.path()), &vault).output().unwrap();
    assert!(init.status.success(), "{}", String::from_utf8_lossy(&init.stderr));
    run(&["page", "list"], &vault); // auto-registers it
    drop(scratch);

    let plain = TempDir::new().unwrap();
    assert!(run(&["vault", "list"], plain.path()).contains("(auto) (missing)"));
    let listed: serde_json::Value = serde_json::from_str(&run(&["vault", "list", "--json"], plain.path())).unwrap();
    assert_eq!(listed[0]["missing"], true);

    let removed: serde_json::Value =
        serde_json::from_str(&run(&["vault", "remove", "--missing", "--json"], plain.path())).unwrap();
    assert_eq!(removed["removed"].as_array().unwrap().len(), 1);
    let listed: serde_json::Value = serde_json::from_str(&run(&["vault", "list", "--json"], plain.path())).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 0);
    assert!(run(&["vault", "remove", "--missing"], plain.path()).contains("No vault is missing its folder"));
}

/// A vault in a system temp folder (an agent's scratch dir) is used by the
/// commands run in it but never auto-registered.
#[test]
fn test_vault_in_temp_folder_is_not_auto_registered() {
    let ctx = setup();
    let xdg = TempDir::new().unwrap();
    let tmp = TempDir::new_in("/tmp").unwrap();
    let run = |args: &[&str], dir: &std::path::Path| {
        let out = cerbo_cmd(&ctx.bin_path, xdg.path()).args(args).current_dir(dir).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        (String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
    };
    run(&["init", "scratch"], tmp.path());
    let scratch = VaultDir { root: tmp.path().join("scratch.cerbo"), parent: tmp };
    run(&["page", "create", "Scratch 137"], scratch.path());
    let (pages, warnings) = run(&["page", "list"], scratch.path());
    assert!(pages.contains("Scratch 137"), "{pages}");
    assert!(!warnings.contains("not registered"), "{warnings}");

    let listed: serde_json::Value = serde_json::from_str(&run(&["vault", "list", "--json"], scratch.path()).0).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 0, "a temp vault was registered: {listed}");
}

#[test]
fn test_no_vault_no_active_returns_error() {
    let ctx = setup();
    let xdg = TempDir::new().unwrap();

    // Use a plain dir with NO cerbo.toml and an empty global config
    let plain_dir = TempDir::new().unwrap();

    let list_out = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["page", "list"])
        .current_dir(plain_dir.path())
        .output()
        .unwrap();
    assert!(!list_out.status.success(), "expected non-zero exit when no vault available");
    let stderr = String::from_utf8_lossy(&list_out.stderr);
    let stdout = String::from_utf8_lossy(&list_out.stdout);
    assert!(
        stderr.contains("vault") || stdout.contains("vault"),
        "expected vault-related error, got stderr={} stdout={}", stderr, stdout
    );
}

// ── legacy metadata ───────────────────────────────────────────────────────────

fn meta_of(root: &Path, uuid: &str) -> String {
    std::fs::read_to_string(cerbo_core::layout::objects_dir(root).join(uuid).join("meta.ttl")).unwrap()
}

/// `cerbo page list --json` run from inside `root`: a command that only reads.
fn page_list_in(ctx: &TestContext, root: &Path) -> std::process::Output {
    ctx.cmd().args(["page", "list", "--json"]).current_dir(root).output().unwrap()
}

/// `cerbo page create <title> --json` run from inside `root`: a command that writes.
fn page_create_in(ctx: &TestContext, root: &Path, title: &str) -> std::process::Output {
    ctx.cmd().args(["page", "create", title, "--json"]).current_dir(root).output().unwrap()
}

fn stdout_json(output: &std::process::Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|e| panic!("stdout is not JSON ({e}): {}", String::from_utf8_lossy(&output.stdout)))
}

/// A `meta.ttl` in the pre-Turtle format is no longer read or migrated: the
/// index reports it as an error naming the object and leaves the file alone.
#[test]
fn test_a_pre_turtle_meta_is_an_error_naming_the_object() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    init_cmd(&ctx).output().unwrap();
    let legacy = "ba079793-b2ff-4ca6-ba88-8764ce6668c3";
    let dir = cerbo_core::layout::objects_dir(root).join(legacy);
    std::fs::create_dir_all(&dir).unwrap();
    let old = concat!(
        "@prefix : <cerbo://ontology/> .\n",
        "<cerbo://objects/placeholder>\n",
        "    :type :Product ;\n",
        "    :title \"Index\" .\n",
        "    cerbo:slug \"index\" .\n",
    );
    std::fs::write(dir.join("meta.ttl"), old).unwrap();
    std::fs::write(dir.join("page.md"), "# Index\n").unwrap();

    let output = ctx.cmd().args(["index", "--json"]).current_dir(root).output().unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(legacy), "{stderr}");
    assert!(!stderr.contains("migrat"), "{stderr}");
    assert_eq!(meta_of(root, legacy), old, "the file was left as it was");
}

#[test]
fn page_write_refreshes_annotations_without_an_index_run() {
    let ctx = setup();
    init_cmd(&ctx).output().unwrap();
    let output = ctx.cmd()
        .args(["page", "create", "Trip"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();
    let uuid = extract_uuid(&output.stdout);
    let annotations = cerbo_core::layout::objects_dir(&ctx.config_dir).join(&uuid).join("annotations.ttl");

    let write = |content: &str| {
        let output = ctx.cmd()
            .args(["page", "write", &uuid, content])
            .current_dir(ctx.tmp_dir.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        std::fs::read_to_string(&annotations).unwrap()
    };

    let doc = write("I visited [Berlin]{schema:Place} with [Alice]{foaf:Person}.");
    assert!(doc.contains("\"Berlin\"") && doc.contains("<http://xmlns.com/foaf/0.1/Person>"), "{doc}");

    let doc = write("I visited Berlin.");
    assert!(!doc.contains("schema:mentions") && !doc.contains("Berlin"), "{doc}");
}

#[test]
fn index_names_an_object_with_two_classes_and_fails() {
    let ctx = setup();
    init_cmd(&ctx).output().unwrap();
    let mut uuids = Vec::new();
    for title in ["Fine", "Both"] {
        let output = ctx.cmd()
            .args(["page", "create", title])
            .current_dir(ctx.tmp_dir.path())
            .output()
            .unwrap();
        uuids.push(extract_uuid(&output.stdout));
    }
    let both_dir = cerbo_core::layout::objects_dir(&ctx.config_dir).join(&uuids[1]);
    std::fs::write(
        both_dir.join("meta.ttl"),
        format!(
            "<cerbo:///{}> a <https://schema.org/NoteDigitalDocument> , <https://schema.org/Dataset> .\n",
            uuids[1]
        ),
    )
    .unwrap();
    std::fs::write(both_dir.join("page.md"), "[Berlin]{schema:Place}\n").unwrap();

    let output = ctx.cmd()
        .args(["index", "--json"])
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(&uuids[1]), "{stderr}");
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["pages_processed"], 1, "{json}");
    assert_eq!(json["errors"], 1, "reported once: {json}");
    assert!(!both_dir.join("annotations.ttl").exists());
}

// ── `cerbo index` and the semantic index (spec page-metadata-index) ──────────

/// Run cerbo inside the test vault.
fn run(ctx: &TestContext, args: &[&str]) -> std::process::Output {
    ctx.cmd().args(args).current_dir(ctx.tmp_dir.path()).output().unwrap()
}

/// Run cerbo inside the test vault and expect success.
fn run_ok(ctx: &TestContext, args: &[&str]) -> String {
    let output = run(ctx, args);
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

/// `cerbo index --json` (plus `extra`), parsed.
fn index_json(ctx: &TestContext, extra: &[&str]) -> serde_json::Value {
    let mut args = vec!["index", "--json"];
    args.extend_from_slice(extra);
    serde_json::from_str(&run_ok(ctx, &args)).expect("stdout must be only the JSON summary")
}

/// Write a page's files directly, as git or a sync tool would.
fn plant_page(ctx: &TestContext, uuid: &str, title: &str, body: &str) {
    let dir = cerbo_core::layout::objects_dir(&ctx.config_dir).join(uuid);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("meta.ttl"),
        format!(
            "<cerbo:///{uuid}> a <https://schema.org/NoteDigitalDocument> ;\n  \
             <https://schema.org/name> \"{title}\" .\n"
        ),
    )
    .unwrap();
    std::fs::write(dir.join("page.md"), body).unwrap();
}

fn page_md(ctx: &TestContext, uuid: &str) -> std::path::PathBuf {
    cerbo_core::layout::objects_dir(&ctx.config_dir).join(uuid).join("page.md")
}

fn backrefs_files(ctx: &TestContext) -> usize {
    std::fs::read_dir(cerbo_core::layout::objects_dir(&ctx.config_dir))
        .unwrap()
        .filter(|e| e.as_ref().unwrap().path().join("backrefs.ttl").exists())
        .count()
}

#[test]
fn test_index_removes_137_legacy_backrefs_files() {
    let ctx = setup_empty_vault();
    let hub = "13700000-0000-4000-8000-000000000000";
    plant_page(&ctx, hub, "Hub", "# Hub");
    for n in 1..137 {
        let uuid = format!("13700000-0000-4000-8000-{n:012}");
        plant_page(&ctx, &uuid, &format!("Page {n}"), &format!("[Hub](cerbo:///{hub})"));
    }
    let objects = cerbo_core::layout::objects_dir(&ctx.config_dir);
    for entry in std::fs::read_dir(&objects).unwrap() {
        std::fs::write(entry.unwrap().path().join("backrefs.ttl"), "# written by an older Cerbo\n").unwrap();
    }
    assert_eq!(backrefs_files(&ctx), 137);

    let summary = index_json(&ctx, &[]);

    assert_eq!(summary["legacy_backrefs_removed"], 137, "{summary}");
    assert!(summary["triples"].as_u64().unwrap() > 0, "{summary}");
    assert_eq!(backrefs_files(&ctx), 0, "no backrefs.ttl may remain under vault/");

    let text = run_ok(&ctx, &["index"]);
    assert!(text.contains("triples"), "{text}");
    assert!(!text.contains("legacy"), "nothing left to remove: {text}");

    // The hub's backlinks are all 136 pages, from the index.
    let backlinks: serde_json::Value = serde_json::from_str(&run_ok(&ctx, &["page", "backlinks", hub, "--json"])).unwrap();
    assert_eq!(backlinks.as_array().unwrap().len(), 136);
}

#[test]
fn test_leftover_backrefs_file_is_ignored() {
    let ctx = setup_empty_vault();
    let target = "13700000-0000-4000-8000-000000000001";
    let former = "13700000-0000-4000-8000-000000000002";
    plant_page(&ctx, target, "Target", "# Target");
    plant_page(&ctx, former, "Former", "# Former, no longer linking");
    std::fs::write(
        cerbo_core::layout::objects_dir(&ctx.config_dir).join(target).join("backrefs.ttl"),
        format!(
            "<cerbo:///{target}> <cerbo://system/ontology/hasBacklink> <cerbo:///{former}> .\n"
        ),
    )
    .unwrap();

    assert_eq!(run_ok(&ctx, &["page", "backlinks", target]), "");
}

#[test]
fn test_index_default_run_rebuilds_the_graph() {
    let ctx = setup_empty_vault();
    let target = create_page(&ctx, "Target");
    let source = create_page(&ctx, "Source");
    run_ok(&ctx, &["index"]);

    // Changed behind Cerbo's back, then the index is rebuilt from the files.
    std::fs::write(page_md(&ctx, &source), format!("[T](cerbo:///{target}) [Berlin]{{schema:Place}}")).unwrap();
    let summary = index_json(&ctx, &[]);

    let count = run_ok(&ctx, &["sparql", "--json", "SELECT (COUNT(*) AS ?n) WHERE { GRAPH ?g { ?s ?p ?o } }"]);
    let count: serde_json::Value = serde_json::from_str(&count).unwrap();
    assert_eq!(
        count["results"]["bindings"][0]["n"]["value"].as_str().unwrap(),
        summary["triples"].to_string(),
        "the index matches the files without any catch-up"
    );
    assert_eq!(run_ok(&ctx, &["page", "backlinks", &target]), format!("{source}: Source\n"));
}

#[test]
fn test_index_single_page_replaces_only_its_triples() {
    let ctx = setup_empty_vault();
    let target = create_page(&ctx, "Target");
    let a = create_page(&ctx, "A");
    let b = create_page(&ctx, "B");
    let before = index_json(&ctx, &[])["triples"].as_u64().unwrap();

    // Both gain a link behind Cerbo's back; only A is indexed.
    for uuid in [&a, &b] {
        std::fs::write(page_md(&ctx, uuid), format!("[T](cerbo:///{target})")).unwrap();
    }
    let summary = index_json(&ctx, &["--page", &a]);

    assert_eq!(summary["pages_processed"], 1);
    assert_eq!(summary["legacy_backrefs_removed"], 0);
    assert_eq!(
        summary["triples"].as_u64().unwrap(),
        before + 1,
        "only A's citation is new in the index: {summary}"
    );
}

#[test]
fn test_index_twice_gives_identical_files_and_answers() {
    let ctx = setup_empty_vault();
    let target = create_page(&ctx, "Target");
    let source = create_page(&ctx, "Source");
    std::fs::write(page_md(&ctx, &source), format!("[T](cerbo:///{target}) [Alice]{{schema:Person}}")).unwrap();
    let annotations = cerbo_core::layout::objects_dir(&ctx.config_dir).join(&source).join("annotations.ttl");
    let query = "SELECT ?s ?p ?o WHERE { ?s ?p ?o } ORDER BY ?s ?p ?o";

    let first = index_json(&ctx, &[]);
    let first_annotations = std::fs::read(&annotations).unwrap();
    let first_answer = run_ok(&ctx, &["sparql", "--json", query]);

    let second = index_json(&ctx, &[]);
    assert_eq!(first, second);
    assert_eq!(std::fs::read(&annotations).unwrap(), first_annotations);
    assert_eq!(run_ok(&ctx, &["sparql", "--json", query]), first_answer);

    // The same for one page.
    let one = index_json(&ctx, &["--page", &source]);
    let one_annotations = std::fs::read(&annotations).unwrap();
    assert_eq!(index_json(&ctx, &["--page", &source]), one);
    assert_eq!(std::fs::read(&annotations).unwrap(), one_annotations);
    assert_eq!(run_ok(&ctx, &["sparql", "--json", query]), first_answer);
}

#[test]
fn test_index_link_added_then_removed_leaves_no_backlink() {
    let ctx = setup_empty_vault();
    let target = create_page(&ctx, "Target");
    let a = create_page(&ctx, "A");
    let original = index_json(&ctx, &[]);

    std::fs::write(page_md(&ctx, &a), format!("# A\n\n[T](cerbo:///{target})")).unwrap();
    index_json(&ctx, &[]);
    assert_eq!(run_ok(&ctx, &["page", "backlinks", &target]), format!("{a}: A\n"));

    std::fs::write(page_md(&ctx, &a), "# A\n").unwrap();
    let last = index_json(&ctx, &[]);
    assert_eq!(run_ok(&ctx, &["page", "backlinks", &target]), "");
    assert_eq!(last["triples"], original["triples"], "{original} vs {last}");
}

#[test]
fn test_index_json_summary_has_semantic_fields() {
    let ctx = setup_empty_vault();
    create_page(&ctx, "Page");
    let summary = index_json(&ctx, &[]);
    assert!(summary["triples"].is_u64(), "{summary}");
    assert!(summary["legacy_backrefs_removed"].is_u64(), "{summary}");
}

// ── `cerbo sparql` (spec graph-query) ─────────────────────────────────────────

/// A vault with a page titled "Index" that mentions a place and a person in
/// the vault's own `ex:` vocabulary.
fn sparql_vault() -> (TestContext, String) {
    let ctx = setup();
    write_vault(&ctx.config_dir, "[prefixes.ex]\nnamespace = \"https://example.org/vocab#\"\n");
    let index = create_page(&ctx, "Index");
    create_page(&ctx, "Second page");
    write_page(&ctx, &index, "# Index\n\n[Berlin]{schema:Place} and [Alice]{ex:Person}");
    (ctx, index)
}

#[test]
fn test_sparql_lists_page_titles_as_a_table() {
    let (ctx, _) = sparql_vault();
    let out = run_ok(&ctx, &["sparql", "SELECT ?t WHERE { ?p a schema:NoteDigitalDocument ; schema:name ?t } ORDER BY ?t"]);
    assert_eq!(out, "t\n-----------\nIndex\nSecond page\n");
}

#[test]
fn test_sparql_explicit_vault() {
    let (ctx, _) = sparql_vault();
    let elsewhere = TempDir::new().unwrap();
    let output = ctx.cmd()
        .args(["sparql", "--vault", ctx.tmp_dir.path().to_str().unwrap(), "ASK { ?s schema:name \"Second page\" }"])
        .current_dir(elsewhere.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "true\n");
}

#[test]
fn test_sparql_query_from_file_and_stdin() {
    let (ctx, _) = sparql_vault();
    let file = ctx.tmp_dir.path().join("places.rq");
    std::fs::write(&file, "SELECT ?name WHERE { ?x a schema:Place ; schema:name ?name }").unwrap();
    assert_eq!(run_ok(&ctx, &["sparql", "--file", file.to_str().unwrap()]), "name\n------\nBerlin\n");

    use std::io::Write;
    let mut child = ctx.cmd()
        .args(["sparql", "-"])
        .current_dir(ctx.tmp_dir.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"ASK { ?s ?p ?o }").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "true\n");

    // A query and --file together, or neither, is a usage error.
    assert!(!run(&ctx, &["sparql", "--file", file.to_str().unwrap(), "ASK {}"]).status.success());
    assert!(!run(&ctx, &["sparql"]).status.success());
}

#[test]
fn test_sparql_predeclared_prefixes() {
    let (ctx, _) = sparql_vault();
    // cerbo: and schema: without PREFIX lines; schema: is schema.org.
    assert_eq!(run_ok(&ctx, &["sparql", "ASK { ?s schema:name \"Index\" ; schema:mentions ?x . ?x a schema:Place }"]), "true\n");
    assert_eq!(
        run_ok(&ctx, &["sparql", "ASK { ?x a schema:Place } "]),
        run_ok(&ctx, &["sparql", "ASK { ?x a <https://schema.org/Place> }"])
    );
    assert_eq!(
        run_ok(&ctx, &["sparql", "SELECT ?c WHERE { BIND(cerbo:slug AS ?c) }"]),
        "c\n----------------------------\ncerbo://system/ontology/slug\n"
    );
    // The vault map's ex: prefix.
    assert_eq!(
        run_ok(&ctx, &["sparql", "SELECT ?n WHERE { ?x a ex:Person ; schema:name ?n }"]),
        "n\n-----\nAlice\n"
    );
    assert_eq!(run_ok(&ctx, &["sparql", "ASK { ?x a <https://example.org/vocab#Person> }"]), "true\n");
}

#[test]
fn test_sparql_ask_and_construct() {
    let (ctx, index) = sparql_vault();
    assert_eq!(run_ok(&ctx, &["sparql", "ASK { ?s schema:name \"Index\" }"]), "true\n");
    assert_eq!(run_ok(&ctx, &["sparql", "ASK { ?s schema:name \"Missing\" }"]), "false\n");

    let construct = "CONSTRUCT { ?p schema:name ?t } WHERE { ?p a schema:NoteDigitalDocument ; schema:name ?t }";
    let turtle = run_ok(&ctx, &["sparql", construct]);
    let triples = cerbo_core::rdf::parse(&turtle).expect("CONSTRUCT output must be valid Turtle");
    assert_eq!(triples.len(), 2, "{turtle}");
    assert!(turtle.contains(&index), "{turtle}");

    let jsonld: serde_json::Value = serde_json::from_str(&run_ok(&ctx, &["sparql", "--json", construct]))
        .expect("CONSTRUCT --json must be JSON-LD");
    assert!(jsonld.to_string().contains(&object_iri_in(ctx.tmp_dir.path(), &index)), "{jsonld}");
}

#[test]
fn test_sparql_select_as_json() {
    let (ctx, _) = sparql_vault();
    let out = run_ok(&ctx, &["sparql", "--json", "SELECT ?t WHERE { ?p a schema:NoteDigitalDocument ; schema:name ?t } ORDER BY ?t"]);
    let json: serde_json::Value = serde_json::from_str(&out).expect("stdout must be one JSON document");
    assert_eq!(json["head"]["vars"], serde_json::json!(["t"]));
    let titles: Vec<_> = json["results"]["bindings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["t"]["value"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["Index", "Second page"]);

    let ask: serde_json::Value = serde_json::from_str(&run_ok(&ctx, &["sparql", "--json", "ASK { ?s ?p ?o }"])).unwrap();
    assert_eq!(ask["boolean"], true);
}

#[test]
fn test_sparql_rejects_updates() {
    let (ctx, _) = sparql_vault();
    let count = "SELECT (COUNT(*) AS ?n) WHERE { GRAPH ?g { ?s ?p ?o } }";
    let before = run_ok(&ctx, &["sparql", "--json", count]);

    let output = run(&ctx, &["sparql", "INSERT DATA { <a:b> <a:c> \"d\" }"]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("vault data is changed through files"), "{stderr}");

    assert_eq!(run_ok(&ctx, &["sparql", "--json", count]), before, "the index is unchanged");
    assert_eq!(run_ok(&ctx, &["sparql", "ASK { <a:b> ?p ?o }"]), "false\n");
}

#[test]
fn test_sparql_reports_syntax_and_evaluation_errors() {
    let (ctx, _) = sparql_vault();
    let output = run(&ctx, &["sparql", "SELEC ?s WHERE { ?s ?p ?o }"]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("SPARQL syntax error"), "{stderr}");
    assert!(stderr.contains("1:1"), "the position is reported: {stderr}");

    let output = run(&ctx, &["sparql", "SELECT * WHERE { SERVICE <http://example.org/sparql> { ?s ?p ?o } }"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("SPARQL evaluation error"), "{stderr}");
}

// ── `cerbo search`, `cerbo similar`, `cerbo index --embeddings` (spec semantic-search) ──

/// A proxy nobody listens on: any model download fails at once, so a test
/// proves the command needed no network.
const DEAD_PROXY: &str = "http://127.0.0.1:1";

/// Run cerbo inside the test vault with the word-counting mock embedder in
/// place of the model.
fn run_mock(ctx: &TestContext, args: &[&str]) -> std::process::Output {
    ctx.cmd()
        .args(args)
        .env(cerbo_core::semantic::MOCK_EMBEDDER_ENV, "1")
        .current_dir(ctx.tmp_dir.path())
        .output()
        .unwrap()
}

fn run_mock_ok(ctx: &TestContext, args: &[&str]) -> String {
    let output = run_mock(ctx, args);
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

/// Run cerbo with the real model loader, no `CERBO_MODEL_DIR` unless given,
/// and no way to reach the network.
fn run_offline(ctx: &TestContext, args: &[&str], model_dir: Option<&Path>) -> std::process::Output {
    let mut cmd = ctx.cmd();
    cmd.args(args)
        .env_remove(cerbo_core::semantic::MOCK_EMBEDDER_ENV)
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .env("ALL_PROXY", DEAD_PROXY)
        .env("HTTPS_PROXY", DEAD_PROXY)
        .current_dir(ctx.tmp_dir.path());
    match model_dir {
        Some(dir) => cmd.env(cerbo_core::semantic::model::MODEL_DIR_ENV, dir),
        None => cmd.env_remove(cerbo_core::semantic::model::MODEL_DIR_ENV),
    };
    cmd.output().unwrap()
}

/// `cerbo search`/`similar ... --json` with the mock embedder, parsed.
fn hits_json(ctx: &TestContext, args: &[&str]) -> Vec<serde_json::Value> {
    let mut args = args.to_vec();
    args.push("--json");
    let out = run_mock_ok(ctx, &args);
    serde_json::from_str::<serde_json::Value>(&out).expect("stdout must be only the JSON array")
        .as_array()
        .expect("a JSON array")
        .clone()
}

fn hit_uuids(hits: &[serde_json::Value]) -> Vec<String> {
    hits.iter().map(|h| h["uuid"].as_str().unwrap().to_string()).collect()
}

/// A page id for planted page `n`.
fn planted_uuid(n: usize) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

/// A vault with three pages, embedded with the mock embedder.
fn embedded_vault() -> (TestContext, [String; 3]) {
    let ctx = setup_empty_vault();
    let berlin = planted_uuid(1);
    let munich = planted_uuid(2);
    let bread = planted_uuid(3);
    plant_page(&ctx, &berlin, "Trip to Berlin", "# Trip to Berlin\n\nMuseums and the Spree in Berlin.");
    plant_page(&ctx, &munich, "Weekend in Munich", "# Weekend in Munich\n\nBeer gardens and museums.");
    plant_page(&ctx, &bread, "Sourdough", "# Sourdough\n\nFeed the starter 137 g of flour.");
    let summary: serde_json::Value =
        serde_json::from_str(&run_mock_ok(&ctx, &["index", "--embeddings", "--json"])).unwrap();
    assert_eq!(summary["embedded"], 3, "{summary}");
    (ctx, [berlin, munich, bread])
}

#[test]
fn test_index_embeddings_embeds_only_changed_pages() {
    let (ctx, [berlin, ..]) = embedded_vault();

    let summary: serde_json::Value =
        serde_json::from_str(&run_mock_ok(&ctx, &["index", "--embeddings", "--json"])).unwrap();
    assert_eq!(summary["embedded"], 0, "nothing changed: {summary}");

    std::fs::write(page_md(&ctx, &berlin), "# Trip to Berlin\n\nThe Spree, at night.").unwrap();
    let summary: serde_json::Value =
        serde_json::from_str(&run_mock_ok(&ctx, &["index", "--embeddings", "--json"])).unwrap();
    assert_eq!(summary["embedded"], 1, "exactly the edited page: {summary}");
    assert!(summary["triples"].is_u64(), "{summary}");
    assert!(summary["legacy_backrefs_removed"].is_u64(), "{summary}");

    // Plain output says it too; without --embeddings there is no such field.
    let out = run_mock_ok(&ctx, &["index", "--embeddings"]);
    assert!(out.contains("Embedded 0 pages"), "{out}");
    assert!(index_json(&ctx, &[]).get("embedded").is_none());
}

#[test]
fn test_search_before_embeddings_asks_for_index_embeddings() {
    let ctx = setup_empty_vault();
    plant_page(&ctx, &planted_uuid(1), "Trip", "# Trip\n\nA trip.");
    // The real loader and no network: the model is not even looked for.
    for args in [vec!["search", "trip", "--mode", "meaning"], vec!["similar", &planted_uuid(1)]] {
        let output = run_offline(&ctx, &args, None);
        assert!(!output.status.success(), "{args:?}");
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("cerbo index --embeddings"), "{args:?}: {stderr}");
        assert!(!stderr.contains("model"), "no model was needed: {stderr}");
    }
}

#[test]
fn test_hybrid_search_without_embeddings_falls_back_to_words() {
    let ctx = setup_empty_vault();
    let trip = planted_uuid(1);
    plant_page(&ctx, &trip, "Trip", "# Trip\n\nA trip to the sea.");
    plant_page(&ctx, &planted_uuid(2), "Sourdough", "# Sourdough\n\nFlour and water.");

    // The default mode is hybrid: word hits, and a note on stderr, not a failure.
    for args in [vec!["search", "trip", "--json"], vec!["search", "trip", "--mode", "hybrid", "--json"]] {
        let output = run_offline(&ctx, &args, None);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{args:?}: {stderr}");
        let hits: serde_json::Value = serde_json::from_slice(&output.stdout).expect("stdout is only the JSON array");
        let hits = hits.as_array().expect("a JSON array");
        assert_eq!(hit_uuids(hits), vec![trip.clone()], "{hits:?}");
        assert_eq!(hits[0]["matched"], serde_json::json!(["words"]), "{hits:?}");
        assert!(stderr.contains("Note: ") && stderr.contains("cerbo index --embeddings"), "{stderr}");
        assert!(!stderr.contains("model"), "no model was needed: {stderr}");
    }

    // The note goes to stderr with the table too.
    let output = run_offline(&ctx, &["search", "trip"], None);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.trim_end().ends_with(&format!("  {trip}: Trip")), "{stdout}");
    assert!(!stdout.contains("Note"), "{stdout}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("Note: "));

    // Words mode needs no embeddings and says nothing about them.
    let output = run_offline(&ctx, &["search", "flour", "--mode", "words", "--json"], None);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(!stderr.contains("Note"), "{stderr}");
    let hits: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(hit_uuids(hits.as_array().unwrap()), vec![planted_uuid(2)]);
}

#[test]
fn test_search_as_json_and_table() {
    let (ctx, [berlin, ..]) = embedded_vault();
    let hits = hits_json(&ctx, &["search", "Berlin museums", "--mode", "meaning"]);
    assert_eq!(hits.len(), 3, "{hits:?}");
    assert_eq!(hits[0]["uuid"], berlin.as_str());
    assert_eq!(hits[0]["title"], "Trip to Berlin");
    for hit in &hits {
        assert_eq!(hit.as_object().unwrap().len(), 3, "only uuid, title and score: {hit}");
        assert!(hit["score"].is_number(), "{hit}");
    }
    let scores: Vec<f64> = hits.iter().map(|h| h["score"].as_f64().unwrap()).collect();
    assert!(scores.windows(2).all(|w| w[0] >= w[1]), "best first: {scores:?}");

    for mode in ["hybrid", "meaning", "words"] {
        let out = run_mock_ok(&ctx, &["search", "Berlin museums", "--mode", mode]);
        let first = out.lines().next().unwrap();
        assert!(first.ends_with(&format!("  {berlin}: Trip to Berlin")), "{mode}: {out}");
    }
    let out = run_mock_ok(&ctx, &["search", "Berlin museums"]);
    assert_eq!(out.lines().count(), 3, "{out}");
}

#[test]
fn test_search_modes() {
    let (ctx, [berlin, munich, bread]) = embedded_vault();

    // Hybrid is the default: both rankings, fused, each hit says which found it.
    let hits = hits_json(&ctx, &["search", "Berlin museums"]);
    assert_eq!(hits, hits_json(&ctx, &["search", "Berlin museums", "--mode", "hybrid"]));
    assert_eq!(hit_uuids(&hits)[0], berlin, "{hits:?}");
    assert_eq!(hits[0]["matched"], serde_json::json!(["words", "meaning"]), "{hits:?}");
    for hit in &hits {
        let score = hit["score"].as_f64().unwrap();
        assert!((0.0..=1.0).contains(&score), "{hit}");
        assert!(!hit["matched"].as_array().unwrap().is_empty(), "{hit}");
    }

    // Words: only pages that contain the words, no `matched`.
    let hits = hits_json(&ctx, &["search", "flour", "--mode", "words"]);
    assert_eq!(hit_uuids(&hits), vec![bread.clone()], "{hits:?}");
    assert!(hits[0].get("matched").is_none(), "{hits:?}");
    // Spec "Word hits carry a snippet".
    assert!(hits[0]["snippet"].as_str().is_some_and(|s| s.contains("flour")), "{hits:?}");
    let hits = hits_json(&ctx, &["search", "museums", "--mode", "words"]);
    let mut found = hit_uuids(&hits);
    found.sort();
    assert_eq!(found, vec![berlin.clone(), munich.clone()]);
    // A quoted text is an exact string.
    assert_eq!(hit_uuids(&hits_json(&ctx, &["search", "\"137 g\"", "--mode", "words"])), vec![bread.clone()]);

    // Meaning: every embedded page, closest first, no `matched`.
    let hits = hits_json(&ctx, &["search", "Berlin museums", "--mode", "meaning"]);
    assert_eq!(hits.len(), 3);
    assert!(hits.iter().all(|h| h.get("matched").is_none()), "{hits:?}");

    // An empty text, or empty quotes, is an error in every mode.
    for mode in ["hybrid", "meaning", "words"] {
        for text in ["  ", "\"\""] {
            let output = run_mock(&ctx, &["search", text, "--mode", mode]);
            assert!(!output.status.success(), "{mode} {text:?}");
            assert!(String::from_utf8_lossy(&output.stderr).contains("empty"), "{mode} {text:?}");
        }
    }
    assert!(!run_mock(&ctx, &["search", "x", "--mode", "fuzzy"]).status.success());
}

#[test]
fn test_search_names_the_matching_section() {
    let ctx = setup_empty_vault();
    let journal = planted_uuid(1);
    // A page too long for one passage is embedded in sections, one per heading.
    let filler = "Nothing much happened today, just ordinary errands and chores. ".repeat(12);
    let mut text = String::from("# Journal\n\n");
    for day in 1..=5 {
        text.push_str(&format!("## Day {day}\n\n{filler}\n\n"));
    }
    // Long enough to stay a section of its own, not merged into "Day 5".
    text.push_str(&format!("## Baking\n\n{}\n", "Sourdough starter fed with rye flour and water. ".repeat(10)));
    plant_page(&ctx, &journal, "Journal", &text);
    plant_page(&ctx, &planted_uuid(2), "Trip", "# Trip\n\nA trip to the sea.");
    run_mock_ok(&ctx, &["index", "--embeddings"]);

    for mode in ["meaning", "hybrid"] {
        let hits = hits_json(&ctx, &["search", "sourdough starter rye flour", "--mode", mode]);
        assert_eq!(hits[0]["uuid"], journal.as_str(), "{mode}: {hits:?}");
        let section = hits[0]["section"].as_str().unwrap_or_else(|| panic!("{mode}: no section in {hits:?}"));
        assert!(section.ends_with("Baking"), "{mode}: {section}");
        let out = run_mock_ok(&ctx, &["search", "sourdough starter rye flour", "--mode", mode]);
        let first = out.lines().next().unwrap();
        assert!(first.ends_with(&format!("  {journal}: Journal \u{203a} {section}")), "{mode}: {out}");
    }
    // A short page has no section.
    let hits = hits_json(&ctx, &["search", "trip sea", "--mode", "meaning"]);
    assert_eq!(hits[0]["uuid"], planted_uuid(2).as_str());
    assert!(hits[0].get("section").is_none(), "{hits:?}");
}

#[test]
fn test_fresh_note_is_found_without_reindexing() {
    let (ctx, _) = embedded_vault();
    let fresh = create_page(&ctx, "Berlin again");
    write_page(&ctx, &fresh, "# Berlin again\n\nBerlin Berlin Berlin.");
    let hits = hits_json(&ctx, &["search", "Berlin"]);
    assert_eq!(hit_uuids(&hits)[0], fresh, "{hits:?}");
}

#[test]
fn test_search_limit_defaults_to_10() {
    let ctx = setup_empty_vault();
    for n in 1..=12 {
        plant_page(&ctx, &planted_uuid(n), &format!("Notes {n}"), "# Notes\n\nnotes");
    }
    run_mock_ok(&ctx, &["index", "--embeddings"]);
    assert_eq!(hits_json(&ctx, &["search", "notes"]).len(), 10);
    assert_eq!(hits_json(&ctx, &["search", "notes", "--limit", "3"]).len(), 3);
    assert_eq!(hits_json(&ctx, &["similar", &planted_uuid(1), "--limit", "3"]).len(), 3);
    assert!(!run_mock(&ctx, &["search", "notes", "--limit", "0"]).status.success());
}

#[test]
fn test_similar_excludes_the_page_and_rejects_unknown_ids() {
    let (ctx, [berlin, munich, _]) = embedded_vault();
    let hits = hits_json(&ctx, &["similar", &berlin]);
    let uuids = hit_uuids(&hits);
    assert!(!uuids.contains(&berlin), "{uuids:?}");
    assert_eq!(uuids.len(), 2);
    assert_eq!(uuids[0], munich, "the other page about museums comes first");

    for unknown in ["00000000-0000-0000-0000-000000000000", "not-a-uuid"] {
        let output = run_mock(&ctx, &["similar", unknown]);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("Object not found"), "{stderr}");
    }
}

#[test]
fn test_search_filters_by_type_and_annotation() {
    let (ctx, [berlin, munich, _]) = embedded_vault();
    write_page(&ctx, &berlin, "# Trip to Berlin\n\nMuseums in [Berlin]{schema:Place}, a city.");
    write_page(&ctx, &munich, "# Weekend in Munich\n\nA city with beer gardens.");

    for mode in ["hybrid", "meaning", "words"] {
        let hits = hits_json(&ctx, &["search", "city", "--annotated", "schema:Place", "--mode", mode]);
        assert_eq!(hit_uuids(&hits), vec![berlin.clone()], "{mode}: only pages with a schema:Place annotation");
    }

    assert_eq!(hits_json(&ctx, &["search", "city", "--type", "schema:NoteDigitalDocument"]).len(), 3);
    assert!(hits_json(&ctx, &["search", "city", "--type", "schema:WebPage"]).is_empty());
    let hits = hits_json(&ctx, &["similar", &munich, "--type", "schema:NoteDigitalDocument", "--annotated", "schema:Place"]);
    assert_eq!(hit_uuids(&hits), vec![berlin]);

    let output = run_mock(&ctx, &["search", "city", "--type", "nope:Thing"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("invalid filter"), "{stderr}");
}

#[test]
fn test_filters_do_not_shrink_the_result_count() {
    let ctx = setup_empty_vault();
    // 137 pages match "city"; the 20 with schema:Place say more besides, so
    // they rank below all the others and the filter has to look further.
    let mut places = Vec::new();
    for n in 1..=137 {
        let uuid = planted_uuid(n);
        if n % 7 == 0 && places.len() < 20 {
            plant_page(&ctx, &uuid, &format!("Place {n}"), "[Somewhere]{schema:Place} city far away river");
            places.push(uuid);
        } else {
            plant_page(&ctx, &uuid, "City", "city");
        }
    }
    assert_eq!(places.len(), 19);
    let last = planted_uuid(137);
    std::fs::write(page_md(&ctx, &last), "[Somewhere]{schema:Place} city far away river").unwrap();
    places.push(last);
    run_mock_ok(&ctx, &["index", "--embeddings"]);

    for mode in ["hybrid", "meaning", "words"] {
        assert!(
            hit_uuids(&hits_json(&ctx, &["search", "city", "--limit", "100", "--mode", mode]))
                .iter()
                .all(|u| !places.contains(u)),
            "{mode}: the 100 best pages carry no schema:Place"
        );
    }
    for mode in ["hybrid", "meaning", "words"] {
        let hits = hits_json(&ctx, &["search", "city", "--annotated", "schema:Place", "--limit", "10", "--mode", mode]);
        assert_eq!(hits.len(), 10, "{mode}: {hits:?}");
        assert!(hit_uuids(&hits).iter().all(|u| places.contains(u)), "{mode}: {hits:?}");
    }
}

#[test]
fn test_similar_pages_are_linked_in_the_index_only() {
    let ctx = setup_empty_vault();
    let a = planted_uuid(1);
    let b = planted_uuid(2);
    plant_page(&ctx, &a, "Berlin", "# Berlin\n\nBerlin museums and the Spree.");
    plant_page(&ctx, &b, "Berlin", "# Berlin\n\nBerlin museums and the Spree river.");
    let sourdough = planted_uuid(3);
    plant_page(&ctx, &sourdough, "Sourdough", "# Sourdough\n\nFlour and water.");
    // Links need 20 pages, scoring well above the vault's usual pair score:
    // 17 more pages of words found nowhere else give that background.
    for n in 4..=20 {
        let words: Vec<String> = (0..8).map(|i| format!("w{n}x{i}")).collect();
        plant_page(&ctx, &planted_uuid(n), &format!("t{n}x"), &words.join(" "));
    }
    run_mock_ok(&ctx, &["index", "--embeddings"]);

    let out = run_mock_ok(&ctx, &["sparql", "--json", "SELECT ?a ?b WHERE { ?a cerbo:similarTo ?b }"]);
    let results: serde_json::Value = serde_json::from_str(&out).unwrap();
    let pairs: std::collections::BTreeSet<(String, String)> = results["results"]["bindings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| (b["a"]["value"].as_str().unwrap().to_string(), b["b"]["value"].as_str().unwrap().to_string()))
        .collect();
    let iri = |u: &str| object_iri_in(ctx.tmp_dir.path(), u);
    let named = [iri(&a), iri(&b), iri(&sourdough)];
    let pairs: std::collections::BTreeSet<(String, String)> =
        pairs.into_iter().filter(|(x, y)| named.contains(x) || named.contains(y)).collect();
    assert_eq!(pairs, [(iri(&a), iri(&b)), (iri(&b), iri(&a))].into_iter().collect(), "{out}");

    for entry in walkdir_files(ctx.tmp_dir.path()) {
        let text = std::fs::read(&entry).unwrap();
        let text = String::from_utf8_lossy(&text);
        assert!(!text.contains("similarTo") && !text.contains("Similarity"), "{}", entry.display());
    }
}

/// Every file under `dir`.
fn walkdir_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() { stack.push(path) } else { files.push(path) }
        }
    }
    files
}

#[test]
fn test_model_dir_with_wrong_files_fails_without_a_download() {
    let ctx = setup_empty_vault();
    plant_page(&ctx, &planted_uuid(1), "Trip", "# Trip\n\nA trip.");
    let model_dir = TempDir::new().unwrap();
    for file in cerbo_core::semantic::model::MODEL_FILES {
        let path = model_dir.path().join(file.path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "137").unwrap();
    }

    let output = run_offline(&ctx, &["index", "--embeddings"], Some(model_dir.path()));
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("embedding model unavailable"), "{stderr}");
    assert!(stderr.contains("model.onnx") && stderr.contains("checksum mismatch"), "{stderr}");
    assert!(!stderr.contains("download"), "no download is tried: {stderr}");
    assert!(model_dir.path().join("onnx/model.onnx").exists(), "the user's files are left alone");
}

#[test]
fn test_tampered_cached_model_file_is_deleted_and_named() {
    let ctx = setup_empty_vault();
    plant_page(&ctx, &planted_uuid(1), "Trip", "# Trip\n\nA trip.");
    let onnx = ctx
        .xdg_dir
        .path()
        .join("cache/cerbo/models")
        .join(cerbo_core::semantic::model::MODEL_COMMIT)
        .join(cerbo_core::semantic::model::MODEL_ONNX.path);
    std::fs::create_dir_all(onnx.parent().unwrap()).unwrap();
    std::fs::write(&onnx, "137").unwrap();

    let output = run_offline(&ctx, &["index", "--embeddings"], None);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("model.onnx") && stderr.contains("checksum mismatch"), "{stderr}");
    assert!(!onnx.exists(), "the tampered file is deleted");
}

#[test]
fn test_model_download_impossible() {
    let ctx = setup_empty_vault();
    plant_page(&ctx, &planted_uuid(1), "Trip", "# Trip\n\nA trip.");
    let output = run_offline(&ctx, &["index", "--embeddings"], None);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("embedding model unavailable"), "{stderr}");
    assert!(stderr.contains("cannot download"), "{stderr}");
}

/// The real model, provisioned through `CERBO_MODEL_DIR`, with no network.
/// Run with `CERBO_MODEL_DIR=<dir> cargo test -p cerbo -- --ignored real_model`.
fn real_model_vault() -> (TestContext, std::path::PathBuf, String) {
    let model_dir = std::path::PathBuf::from(
        std::env::var_os(cerbo_core::semantic::model::MODEL_DIR_ENV).expect("CERBO_MODEL_DIR is not set"),
    );
    let ctx = setup_empty_vault();
    let berlin = planted_uuid(1);
    plant_page(&ctx, &berlin, "Trip to Berlin", "# Trip to Berlin\n\nMuseums, the Spree and the Reichstag.");
    plant_page(&ctx, &planted_uuid(2), "Sourdough", "# Sourdough\n\nFeed the starter 137 g of flour every morning.");
    plant_page(&ctx, &planted_uuid(3), "Tax return", "# Tax return\n\nReceipts and forms for the accountant.");
    let output = run_offline(&ctx, &["index", "--embeddings", "--json"], Some(&model_dir));
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let summary: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(summary["embedded"], 3, "{summary}");
    (ctx, model_dir, berlin)
}

fn real_search(ctx: &TestContext, model_dir: &Path, text: &str) -> Vec<String> {
    let output = run_offline(ctx, &["search", text, "--json", "--limit", "1"], Some(model_dir));
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    hit_uuids(serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap().as_array().unwrap())
}

#[test]
#[ignore = "needs the real model in CERBO_MODEL_DIR and ONNX Runtime"]
fn real_model_synonym_and_cross_language_search_offline() {
    let (ctx, model_dir, berlin) = real_model_vault();
    assert_eq!(real_search(&ctx, &model_dir, "vacation in Germany"), vec![berlin.clone()]);
    assert_eq!(real_search(&ctx, &model_dir, "поездка в Берлин"), vec![berlin.clone()]);

    let output = run_offline(&ctx, &["similar", &berlin, "--json"], Some(&model_dir));
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let hits: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(!hit_uuids(hits.as_array().unwrap()).contains(&berlin));
}

// ── Scopes, progress and a busy index (review fixes) ─────────────────────────

/// The registry ID of the vault at `root`, from `cerbo vault list --json`.
fn vault_id(ctx: &TestContext, root: &Path) -> String {
    let out = run_ok(ctx, &["vault", "list", "--json"]);
    let vaults: Vec<serde_json::Value> = serde_json::from_str(&out).unwrap();
    let root = root.canonicalize().unwrap();
    vaults
        .iter()
        .find(|v| Path::new(v["path"].as_str().unwrap()).canonicalize().ok().as_deref() == Some(root.as_path()))
        .and_then(|v| v["id"].as_str())
        .unwrap_or_else(|| panic!("{} is not registered: {out}", root.display()))
        .to_string()
}

/// Hold the index of the test vault, as another Cerbo process would.
fn hold_index(ctx: &TestContext) -> cerbo_core::semantic::IndexLock {
    let cache = ctx.xdg_dir.path().join("cache").join("cerbo");
    let location = cerbo_core::semantic::IndexLocation::for_vault(&cache, ctx.tmp_dir.path()).unwrap();
    std::fs::create_dir_all(&location.dir).unwrap();
    cerbo_core::semantic::IndexLock::acquire(&location.lock_path(), std::time::Duration::ZERO).unwrap()
}

#[test]
fn test_index_conflicting_scope_flags() {
    let ctx = setup_empty_vault();
    let uuid = create_page(&ctx, "Page");

    let output = run(&ctx, &["index", "--vault", ctx.tmp_dir.path().to_str().unwrap(), "--page", &uuid]);

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Cannot specify both --vault and --page"), "{stderr}");
    assert!(!ctx.xdg_dir.path().join("cache").join("cerbo").join("index").exists(), "nothing may be indexed");
}

#[test]
fn test_index_vault_by_id() {
    let ctx = setup_empty_vault();
    create_page(&ctx, "Page");
    let id = vault_id(&ctx, ctx.tmp_dir.path());

    let output = ctx.cmd().args(["index", "--vault", &id]).current_dir("/tmp").output().unwrap();

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stdout).contains("Indexed 1 pages"));

    let output = ctx.cmd().args(["index", "--vault", "no-such-vault-137"]).current_dir("/tmp").output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("vault not found"));
}

#[test]
fn test_index_without_arguments_indexes_every_vault() {
    let ctx = setup_empty_vault();
    let first = create_page(&ctx, "First");
    let other = vault_dir();
    write_vault(other.path(), "");
    let output = ctx.cmd().args(["page", "create", "Second"]).current_dir(other.path()).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let second = extract_uuid(&output.stdout);
    let neither = TempDir::new().unwrap();

    // From outside any vault: both registered vaults are indexed.
    let output = ctx.cmd().args(["index", "--json"]).current_dir(neither.path()).output().unwrap();

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["pages_processed"], 2, "{json}");
    for (root, uuid) in [(ctx.tmp_dir.path(), &first), (other.path(), &second)] {
        let output = ctx
            .cmd()
            .args(["sparql", &format!("ASK {{ <{}> ?p ?o }}", object_iri_in(root, uuid))])
            .current_dir(root)
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "true");
    }
    let indexes = std::fs::read_dir(ctx.xdg_dir.path().join("cache").join("cerbo").join("index")).unwrap().count();
    assert_eq!(indexes, 2);
}

#[test]
fn test_index_continues_past_a_failing_vault() {
    let ctx = setup_empty_vault();
    create_page(&ctx, "Held");
    let other = vault_dir();
    write_vault(other.path(), "");
    let output = ctx.cmd().args(["page", "create", "Free"]).current_dir(other.path()).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let free = extract_uuid(&output.stdout);
    let neither = TempDir::new().unwrap();
    // Another Cerbo process holds the first vault's index throughout.
    let held = hold_index(&ctx);

    let output = ctx
        .cmd()
        .args(["index", "--embeddings", "--json"])
        .env(cerbo_core::semantic::MOCK_EMBEDDER_ENV, "1")
        .current_dir(neither.path())
        .output()
        .unwrap();
    drop(held);

    assert!(!output.status.success(), "a failed vault fails the run");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(&format!("({}): ", ctx.tmp_dir.path().display())), "the failed vault is named: {stderr}");
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).expect("the summary is still printed");
    assert_eq!(json["vault_errors"], 1, "{json}");
    assert_eq!(json["embedded"], 1, "the other vault is embedded: {json}");
    let output = ctx
        .cmd()
        .args(["sparql", &format!("ASK {{ <{}> ?p ?o }}", object_iri_in(other.path(), &free))])
        .current_dir(other.path())
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "true", "the other vault is indexed");
}

#[test]
fn test_index_page_outside_its_vault() {
    let ctx = setup_empty_vault();
    let uuid = create_page(&ctx, "Page");
    let neither = TempDir::new().unwrap();

    let output = ctx.cmd().args(["index", "--page", &uuid, "--json"]).current_dir(neither.path()).output().unwrap();

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["pages_processed"], 1, "{json}");
}

#[test]
fn test_build_progress_goes_to_stderr() {
    let ctx = setup_empty_vault();
    create_page(&ctx, "Page");

    let output = run(&ctx, &["sparql", "ASK { ?s ?p ?o }"]);

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "true\n", "stdout must hold only the answer");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Building the semantic index (1 objects)..."), "{stderr}");
    assert!(stderr.contains("Semantic index ready ("), "{stderr}");

    // Built once: the next query reports no build.
    let output = run(&ctx, &["sparql", "ASK { ?s ?p ?o }"]);
    assert!(!String::from_utf8_lossy(&output.stderr).contains("Building"));
}

#[test]
fn test_index_busy_exits_non_zero() {
    let ctx = setup_empty_vault();
    let uuid = create_page(&ctx, "Page");
    let _held = hold_index(&ctx);

    let started = std::time::Instant::now();
    let output = run(&ctx, &["sparql", "ASK { ?s ?p ?o }"]);
    assert!(!output.status.success());
    assert!(started.elapsed() >= std::time::Duration::from_secs(5), "gave up before the retry limit");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("index busy"), "{stderr}");
    assert!(output.stdout.is_empty());

    for args in [vec!["page", "backlinks", uuid.as_str()], vec!["index"]] {
        let output = run(&ctx, &args);
        assert!(!output.status.success(), "{args:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("index busy"), "{args:?}: {stderr}");
    }
    // `cerbo index` still wrote the files.
    assert!(cerbo_core::layout::objects_dir(&ctx.config_dir).join(&uuid).join("annotations.ttl").exists());
}

#[test]
fn test_cli_waits_for_a_released_index() {
    let ctx = setup_empty_vault();
    create_page(&ctx, "Page");
    let held = hold_index(&ctx);
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1370));
        drop(held);
    });

    let output = run(&ctx, &["sparql", "ASK { ?s ?p ?o }"]);

    release.join().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "true\n");
}

// ── Folder layout (spec `cli-tooling`, add-sidebar-ordering) ────────────────

fn ok_stdout(output: &std::process::Output) -> String {
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).to_string()
}

/// The default view's `view.toml` (spec `vault-tree-view`), where the layout lives.
fn layout_of(root: &Path) -> String {
    let ctx = cerbo_core::CerboContext { config_dir: root.to_path_buf(), cache_dir: root.join("cache") };
    let path = cerbo_core::tree::layout_path(&ctx).unwrap().expect("vault has an id");
    std::fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn test_folder_list_prints_the_stored_order() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    vp_init(&ctx, root);
    let home = vp_create(&ctx, root, "Home");
    let own = vp_create(&ctx, root, "Ownership");
    ok_stdout(&vp_run(&ctx, root, &["page", "move", &own, "notes"]));

    // Default order: folders first.
    let out = ok_stdout(&vp_run(&ctx, root, &["folder", "list"]));
    assert!(out.starts_with(&format!("notes/\n  Ownership  {own}\n")), "{out}");

    let out = ok_stdout(&vp_run(&ctx, root, &["folder", "order", "--root", &home, "notes"]));
    assert_eq!(out.trim(), "Ordered root (2 entries)");
    let out = ok_stdout(&vp_run(&ctx, root, &["folder", "list"]));
    // `cerbo init` also adds ontology pages; they follow, unlisted, at the root.
    let lines: Vec<&str> = out.lines().take(3).collect();
    assert_eq!(lines, vec![format!("Home  {home}"), "notes/".to_string(), format!("  Ownership  {own}")]);

    let json = stdout_json(&vp_run(&ctx, root, &["folder", "list", "--json"]));
    assert_eq!(json[0]["kind"], "page");
    assert_eq!(json[0]["uuid"], home.as_str());
    assert_eq!(json[1]["kind"], "folder");
    assert_eq!(json[1]["path"], "notes");
    assert_eq!(json[1]["pinned"], false);
    assert_eq!(json[1]["children"][0]["title"], "Ownership");
}

/// Spec `vault-tree-view`, "No tree.toml": a flat vault from an earlier
/// build keeps its sidebar layout in `<root>/tree.toml`; the next command
/// that resolves the vault moves it into the default view object. A second
/// file next to the object is left alone with a warning naming it.
#[test]
#[allow(clippy::disallowed_methods)] // the fixture writes the old file directly
fn test_leftover_tree_toml_moves_on_vault_resolution() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    vp_init(&ctx, root);
    let file = root.join("tree.toml");
    std::fs::write(&file, "pinned = [\"inbox\"]\n").unwrap();

    let out = ok_stdout(&vp_run(&ctx, root, &["folder", "list"]));
    assert!(out.lines().any(|l| l == "inbox/"), "{out}");
    assert!(!file.exists(), "the file is moved");
    assert!(layout_of(root).contains("pinned = [\"inbox\"]"), "{}", layout_of(root));

    std::fs::write(&file, "pinned = [\"stale\"]\n").unwrap();
    let both = vp_run(&ctx, root, &["folder", "list"]);
    assert!(both.status.success());
    let stderr = String::from_utf8_lossy(&both.stderr);
    assert!(stderr.contains("Warning:") && stderr.contains(&file.display().to_string()), "{stderr}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "pinned = [\"stale\"]\n", "left unchanged");
    let out = String::from_utf8_lossy(&both.stdout).into_owned();
    assert!(out.lines().any(|l| l == "inbox/") && !out.lines().any(|l| l == "stale/"), "the object wins: {out}");
}

#[test]
fn test_folder_create_and_delete() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    vp_init(&ctx, root);

    assert_eq!(ok_stdout(&vp_run(&ctx, root, &["folder", "create", "inbox"])).trim(), "Created folder inbox");
    assert!(layout_of(root).contains("\"inbox\""), "{}", layout_of(root));
    assert!(layout_of(root).contains("all_pages = true"), "{}", layout_of(root));
    assert!(!root.join("tree.toml").exists());
    assert!(ok_stdout(&vp_run(&ctx, root, &["folder", "list"])).lines().any(|l| l == "inbox/"));

    let again = vp_run(&ctx, root, &["folder", "create", "inbox"]);
    assert!(!again.status.success());
    assert!(String::from_utf8_lossy(&again.stderr).contains("folder already exists: inbox"));

    let json = stdout_json(&vp_run(&ctx, root, &["folder", "delete", "inbox", "--json"]));
    assert_eq!(json, serde_json::json!({ "path": "inbox" }));
    assert!(!ok_stdout(&vp_run(&ctx, root, &["folder", "list"])).lines().any(|l| l == "inbox/"));
}

#[test]
fn test_folder_delete_refuses_a_folder_with_pages() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    vp_init(&ctx, root);
    let own = vp_create(&ctx, root, "Ownership");
    ok_stdout(&vp_run(&ctx, root, &["page", "move", &own, "notes"]));

    let output = vp_run(&ctx, root, &["folder", "delete", "notes"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("folder is not empty: notes (1 objects)"), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(vp_path_of(&ctx, root, &own), "notes");
}

#[test]
fn test_folder_order_accepts_folder_names_and_rejects_bad_entries() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    vp_init(&ctx, root);
    let home = vp_create(&ctx, root, "Home");
    let own = vp_create(&ctx, root, "Ownership");
    ok_stdout(&vp_run(&ctx, root, &["page", "move", &own, "notes"]));

    let json = stdout_json(&vp_run(&ctx, root, &["folder", "order", "--root", "notes", &home, "--json"]));
    assert_eq!(json["folder"], "");
    assert_eq!(json["entries"], serde_json::json!(["notes/", home]));
    assert!(layout_of(root).contains(&format!("\"\" = [\"notes/\", \"{home}\"]")), "{}", layout_of(root));

    let output = vp_run(&ctx, root, &["folder", "order", "notes", "a/b"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("invalid order entry"));
}

#[test]
fn test_folder_rename_keeps_the_layout() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    vp_init(&ctx, root);
    let own = vp_create(&ctx, root, "Ownership");
    ok_stdout(&vp_run(&ctx, root, &["page", "move", &own, "notes"]));
    ok_stdout(&vp_run(&ctx, root, &["folder", "create", "inbox"]));
    ok_stdout(&vp_run(&ctx, root, &["folder", "order", "--root", "notes", "inbox"]));

    ok_stdout(&vp_run(&ctx, root, &["folder", "rename", "notes", "journal"]));
    let out = ok_stdout(&vp_run(&ctx, root, &["folder", "list"]));
    let folders: Vec<&str> = out.lines().filter(|l| l.ends_with('/')).collect();
    assert_eq!(folders, vec!["journal/", "inbox/"]);
}

/// Inside an old-layout vault, a command that works on the current vault must
/// point to `cerbo migrate`, not fall through to the active or only
/// registered vault.
#[test]
fn test_old_layout_cwd_does_not_fall_through_to_another_vault() {
    let ctx = setup();
    let xdg = TempDir::new().unwrap();

    let flat = VaultDir::new(TempDir::new().unwrap());
    let init = init_with(cerbo_cmd(&ctx.bin_path, xdg.path()), flat.path()).output().unwrap();
    assert!(init.status.success(), "init failed: {}", String::from_utf8_lossy(&init.stderr));
    let add = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["vault", "add", "Flat", flat.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(add.status.success(), "vault add failed: {}", String::from_utf8_lossy(&add.stderr));
    let objects = || std::fs::read_dir(cerbo_core::layout::objects_dir(flat.path())).unwrap().count();
    let before = objects();

    let old = TempDir::new().unwrap();
    std::fs::create_dir_all(cerbo_core::layout::old::objects_dir(old.path())).unwrap();
    std::fs::write(cerbo_core::layout::old::vault_file(old.path()), "id = \"00000000-0000-4000-8000-000000000137\"\n")
        .unwrap();
    let sub = old.path().join("notes");
    std::fs::create_dir_all(&sub).unwrap();

    let out = cerbo_cmd(&ctx.bin_path, xdg.path())
        .args(["page", "create", "Wrong Vault"])
        .current_dir(&sub)
        .output()
        .unwrap();
    assert!(!out.status.success(), "page create must fail in an old vault");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("cerbo migrate"), "stderr: {stderr}");
    assert_eq!(objects(), before, "the registered flat vault must be left alone");
    assert!(!cerbo_core::layout::config_file(old.path()).exists(), "the old vault must not get a cerbo.toml");

    let list = cerbo_cmd(&ctx.bin_path, xdg.path()).args(["vault", "list", "--json"]).output().unwrap();
    assert!(list.status.success());
    let vaults: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(vaults.as_array().unwrap().len(), 1, "the old vault must not be auto-registered: {vaults}");
}

// ── flatten-vault-layout: discovery, init, identity ─────────────────────────

/// A folder with the old `.cerbo/` layout and no `cerbo.toml`.
fn write_old_vault(root: &Path) {
    std::fs::create_dir_all(cerbo_core::layout::old::objects_dir(root)).unwrap();
    std::fs::write(cerbo_core::layout::old::vault_file(root), "id = \"00000000-0000-4000-8000-000000000137\"\n").unwrap();
}

/// Every path under `root`, relative and sorted.
fn tree_of(root: &Path) -> Vec<std::path::PathBuf> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            out.push(path.strip_prefix(root).unwrap().to_path_buf());
            if path.is_dir() {
                walk(&path, root, out);
            }
        }
    }
    let mut paths = Vec::new();
    walk(root, root, &mut paths);
    paths.sort();
    paths
}

#[test]
fn test_init_writes_the_flat_layout_and_gitignore() {
    let ctx = setup();
    let out = init_cmd(&ctx).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let root = ctx.tmp_dir.path();
    let id = cerbo_core::vault_identity::read(root).unwrap().expect("init writes an id");
    assert_eq!(id.as_bytes()[14], b'4', "a v4 UUID: {id}");
    assert!(cerbo_core::layout::trash_dir(root).is_dir());
    assert!(!root.join(".cerbo").exists());
    assert_eq!(std::fs::read_to_string(root.join(".gitignore")).unwrap(), "/cerbo/\n");
}

#[test]
fn test_init_on_the_old_layout_points_to_migrate_and_changes_nothing() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    write_old_vault(root);
    let before = tree_of(root);
    let out = ctx.cmd().arg("init").current_dir(root).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("cerbo migrate"), "stderr: {stderr}");
    assert_eq!(tree_of(root), before);
}

#[test]
fn test_vault_add_of_the_old_layout_points_to_migrate() {
    let ctx = setup();
    let old = VaultDir::new(TempDir::new().unwrap());
    write_old_vault(old.path());
    let out = ctx.cmd().args(["vault", "add", "Old", old.path().to_str().unwrap()]).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("cerbo migrate"));
    assert!(!cerbo_core::layout::config_file(old.path()).exists());
}

#[test]
fn test_vault_list_inside_an_old_layout_warns_about_migrate() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    write_old_vault(root);
    let out = ctx.cmd().args(["vault", "list"]).current_dir(root.join(".cerbo")).output().unwrap();
    assert!(out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("cerbo migrate"), "stderr: {stderr}");
}

#[test]
fn test_discovery_finds_cerbo_toml_from_a_subfolder_and_auto_registers_it_silently() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    write_vault(root, "");
    let id = cerbo_core::vault_identity::read(root).unwrap().unwrap();
    let deep = root.join("notes").join("projects");
    std::fs::create_dir_all(&deep).unwrap();

    let out = ctx.cmd().args(["page", "create", "Deep"]).current_dir(&deep).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(out.stderr.is_empty(), "auto-registration is silent: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read_dir(cerbo_core::layout::objects_dir(root)).unwrap().count(), 1);

    let list = ctx.cmd().args(["vault", "list", "--json"]).current_dir(&deep).output().unwrap();
    let vaults: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
    let vaults = vaults.as_array().unwrap();
    assert_eq!(vaults.len(), 1);
    assert_eq!(vaults[0]["id"], id.as_str(), "the registry id is the vault's own id");
}

#[test]
fn test_a_broken_cerbo_toml_is_an_error_naming_it() {
    let ctx = setup();
    let root = ctx.tmp_dir.path();
    std::fs::create_dir_all(cerbo_core::layout::objects_dir(root)).unwrap();
    std::fs::write(cerbo_core::layout::config_file(root), "id = [\n").unwrap();
    let out = ctx.cmd().args(["page", "list"]).current_dir(root).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("cerbo.toml"), "stderr: {stderr}");
}

#[test]
fn test_a_copy_of_a_registered_vault_is_not_auto_registered() {
    let ctx = setup();
    let original = ctx.tmp_dir.path().join("original.cerbo");
    let copy = ctx.tmp_dir.path().join("copy.cerbo");
    write_vault(&original, "");
    std::fs::create_dir_all(cerbo_core::layout::objects_dir(&copy)).unwrap();
    std::fs::copy(cerbo_core::layout::config_file(&original), cerbo_core::layout::config_file(&copy)).unwrap();
    let add = ctx.cmd().args(["vault", "add", "Original", original.to_str().unwrap()]).output().unwrap();
    assert!(add.status.success(), "{}", String::from_utf8_lossy(&add.stderr));

    let out = ctx.cmd().args(["vault", "list", "--json"]).current_dir(&copy).output().unwrap();
    assert!(out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("is not registered"), "stderr: {stderr}");
    assert!(stderr.contains(&*copy.to_string_lossy()) && stderr.contains(&*original.to_string_lossy()), "stderr: {stderr}");
    let vaults: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(vaults.as_array().unwrap().len(), 1);

    // The unregistered copy is not used: the command falls through to the
    // single registered vault (the original).
    let create = ctx.cmd().args(["page", "create", "From the copy"]).current_dir(&copy).output().unwrap();
    assert!(create.status.success(), "{}", String::from_utf8_lossy(&create.stderr));
    let stderr = String::from_utf8_lossy(&create.stderr);
    assert!(stderr.contains("is not registered"), "stderr: {stderr}");
    let count = |root: &std::path::Path| std::fs::read_dir(cerbo_core::layout::objects_dir(root)).unwrap().count();
    assert_eq!(count(&original), 1, "the page lands in the registered vault");
    assert_eq!(count(&copy), 0, "the unregistered copy is left alone");

    let add = ctx.cmd().args(["vault", "add", "Copy", copy.to_str().unwrap()]).output().unwrap();
    assert!(!add.status.success());
}

/// `cerbo symlink` run outside any vault fails with the spec's message.
#[test]
fn test_symlink_outside_any_vault_fails() {
    let ctx = setup();
    let empty = TempDir::new().unwrap();
    let out = ctx.cmd().arg("symlink").current_dir(empty.path()).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("not a cerbo vault (or any parent up to mount point)"), "stderr: {stderr}");
    assert!(!cerbo_core::layout::symlink_dir(empty.path()).exists());
}

/// `cerbo symlink` run from a folder nested in the vault finds `cerbo.toml`
/// above it and links `cerbo/<slug>.md` to `../vault/<uuid>/page.md`.
#[test]
fn test_symlink_from_nested_dir_links_into_vault_dir() {
    let ctx = setup();
    assert!(init_cmd(&ctx).output().unwrap().status.success());
    let created = ctx.cmd().args(["page", "create", "Note 137"]).current_dir(ctx.tmp_dir.path()).output().unwrap();
    assert!(created.status.success(), "{}", String::from_utf8_lossy(&created.stderr));

    let nested = ctx.tmp_dir.path().join("notes").join("rust");
    std::fs::create_dir_all(&nested).unwrap();
    let out = ctx.cmd().arg("symlink").current_dir(&nested).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));

    let tree = cerbo_core::layout::symlink_dir(&ctx.config_dir);
    let leaves: Vec<_> = std::fs::read_dir(&tree).unwrap().flatten().map(|e| e.path()).collect();
    assert_eq!(leaves.len(), 1, "{leaves:?}");
    let target = std::fs::read_link(&leaves[0]).unwrap();
    let target = target.to_string_lossy();
    assert!(target.starts_with("../vault/") && target.ends_with("/page.md"), "{target}");
    assert!(leaves[0].is_file(), "the link resolves");
}
