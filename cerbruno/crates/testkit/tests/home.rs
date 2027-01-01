//! A home and the vaults in it.

use std::path::Path;

use cerbo_core::object::{ObjectType, object_list};
use cerbo_core::prefix_map::PrefixMap;
use cerbo_core::{canvas, database, git, layout, layout_migration, memory, tree};
use cerbruno_backend::Gate;
use cerbruno_testkit::{TestHome, TestVault, fixtures};

#[test]
fn everything_is_inside_the_home() {
    let home = TestHome::with_env(&[("CERBO_TEST_FETCH_INTERVAL_MS", "137")]);
    for variable in [
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "XDG_RUNTIME_DIR",
        "CERBO_SSH_DIR",
        "CERBOID_BIN",
        "CERBO_TEST_CREDENTIAL_FILE",
    ] {
        let value = std::env::var_os(variable).expect(variable);
        assert!(Path::new(&value).starts_with(home.path()), "{variable}");
    }
    assert!(home.dirs().config_dir.starts_with(home.path()));
    assert!(home.dirs().cache_dir.starts_with(home.path()));
    let bus = std::env::var("DBUS_SESSION_BUS_ADDRESS").expect("a bus");
    assert!(bus.contains(home.path().to_str().expect("a text")));
    assert_eq!(
        std::env::var("CERBO_TEST_FETCH_INTERVAL_MS").as_deref(),
        Ok("137")
    );
}

#[test]
#[should_panic(expected = "cargo nextest run")]
fn a_second_home_in_one_process_is_refused() {
    let _first = TestHome::new();
    TestHome::new();
}

#[test]
fn the_home_is_removed_at_the_end() {
    let home = TestHome::new();
    let path = home.path().to_owned();
    drop(home);
    assert!(!path.exists());
}

#[test]
fn vaults_in_every_state_the_app_must_handle() {
    let home = TestHome::new();
    let backend = home.backend();
    let gate = |vault: &TestVault| backend.gate(vault.entry());

    let ready = home.vault("ready");
    assert_eq!(gate(&ready), Gate::Ready);
    let long = home.path().join("a/rather/long/path/to/another/folder");
    let same = home.vault_in(&long, "ready");
    assert_eq!(same.entry().name, ready.entry().name);
    assert_ne!(same.entry().id, ready.entry().id);

    let old_name = home.unsuffixed_vault("Old Notes");
    assert!(
        matches!(gate(&old_name), Gate::RenameFolder(_)),
        "{:?}",
        gate(&old_name)
    );

    let old = home.old_layout_vault("old");
    assert_eq!(layout::detect(old.path()), layout::Layout::Old);
    assert_ne!(gate(&old), Gate::Ready);

    let unfetched = home.unfetched_vault("project notes");
    assert!(
        git::submodule_url(unfetched.path())
            .expect("a project")
            .is_some()
    );
    assert_ne!(gate(&unfetched), Gate::Ready);

    let foreign = home.unregistered_vault("foreign");
    let known = backend.vaults().expect("a list");
    assert!(known.iter().all(|v| v.id != foreign.entry().id));
    assert_eq!(known.len(), 5);
}

#[test]
fn old_vaults_the_migration_stops_at() {
    let home = TestHome::new();
    let migrate = |vault: &TestVault| {
        layout_migration::migrate(&home.dirs().cache_dir, vault.path(), || {
            vault.entry().id.clone()
        })
    };
    let good = home.old_layout_vault("good");
    migrate(&good).expect("a migrated vault");
    assert_eq!(layout::detect(good.path()), layout::Layout::Flat);

    let old = home.old_layout_vault("older");
    old.too_old();
    let refused = migrate(&old).expect_err("too old");
    assert!(refused.contains("ontology-map.json"), "{refused}");

    let detached = home.old_layout_vault("detached");
    detached.git_init_detached();
    assert_eq!(detached.git(&["branch", "--show-current"]), "");
    assert_eq!(detached.git(&["status", "--porcelain"]), "");
    let branches = detached.git(&["for-each-ref", "--format=%(refname:short)", "refs/heads"]);
    assert_eq!(branches, "drafts\nnotes");
}

#[test]
fn the_objects_are_what_core_expects() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let ctx = vault.ctx();

    let page = vault.large_page();
    assert_eq!(vault.read(page).len(), fixtures::LARGE_PAGE_BYTES);

    let library = vault.library();
    let books = database::database_read(ctx, library.database).expect("a database");
    assert_eq!((books.tables.len(), books.tables[0].rows.len()), (2, 2));
    assert!(vault.read(library.page).contains(library.database));

    let board = vault.board();
    let canvas = canvas::canvas_read(ctx, board.canvas).expect("a canvas");
    assert_eq!(
        (canvas.canvas.nodes.len(), canvas.canvas.edges.len()),
        (4, 2)
    );

    let hardware = vault.hardware();
    let computers = database::database_read(ctx, hardware.database).expect("a database");
    assert_eq!(computers.tables[0].rows.len(), 2);
    let prefixes = PrefixMap::load(vault.path()).expect("prefixes");
    let gpu = prefixes.resolve("hw", "GPU").expect("a known prefix");
    assert_eq!(gpu, format!("cerbo:///{}#GPU", hardware.ontology));

    let objects = object_list(ctx).expect("a readable vault");
    let kind = |uuid: &str| {
        objects
            .iter()
            .find(|o| o.uuid == uuid)
            .map(|o| o.object_type)
    };
    assert_eq!(kind(library.database), Some(ObjectType::Database));
    assert_eq!(kind(board.canvas), Some(ObjectType::Canvas));
    assert_eq!(kind(board.missing), None);
    assert_eq!(kind(hardware.ontology), Some(ObjectType::Ontology));
    vault.leftover_tree();
    assert!(!tree::folder_tree(ctx).expect("a tree").is_empty());
}

#[test]
fn attachments_and_other_types() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let files = vault.attachments();
    let image = cerbo_core::object::attachment_file_path(vault.ctx(), files.image);
    assert_eq!(
        std::fs::read(image.expect("a file")).expect("a file"),
        fixtures::PNG
    );
    assert!(vault.read(files.page).contains(files.pdf));

    let mixed = vault.mixed();
    let memory = memory::memory_read(vault.ctx(), mixed.memory).expect("a memory");
    assert_eq!(memory.entry.title, "Trip rule");

    let other = home.vault("words");
    let words = other.ontologies();
    let prefixes = PrefixMap::load(other.path()).expect("prefixes");
    assert!(
        prefixes
            .resolve("my", "Soup")
            .is_some_and(|iri| iri.contains(words.kitchen))
    );
    assert!(prefixes.resolve("pet", "Cat").is_some());
    assert!(other.read(words.pie).contains(words.pets));
}

#[test]
fn a_pdf_has_the_offsets_its_table_says() {
    let pdf = String::from_utf8(fixtures::pdf(2)).expect("ASCII");
    let (body, end) = pdf.split_once("xref\n").expect("a table");
    assert_eq!(pdf.matches("/Type /Page ").count(), 2);
    assert!(end.contains(&format!("startxref\n{}\n", body.len())));
    let offsets = end.lines().filter(|l| l.ends_with(" n "));
    for (i, line) in offsets.enumerate() {
        let at: usize = line[..10].parse().expect("a number");
        assert!(
            body[at..].starts_with(&format!("{} 0 obj", i + 1)),
            "{line}"
        );
    }
}

#[test]
fn vaults_of_other_programs_are_there() {
    for name in ["obsidian", "tolaria"] {
        assert!(fixtures::import_source(name).is_dir());
    }
}
