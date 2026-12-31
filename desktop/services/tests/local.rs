//! The files half through `Services`, on vaults in a temporary folder.

use cerbo_core::CerboContext;
use cerbo_core::object::ObjectType;
use cerbo_core::rpc::{CODE_NOT_FETCHED, CODE_UNKNOWN_VAULT};
use cerbo_core::ui_settings::UiSettings;
use cerbo_core::vault_import::Format;
use cerbo_core::view::{ResolvedNode, ViewNode};
use cerbo_services::local::{GtkSettings, ImportPhase, ImportTarget, NewType, hand_over};
use cerbo_services::{AppEvent, IndexError, Services};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(30);
/// Longer than the watcher's debounce: when nothing came by now, nothing will.
const QUIET: Duration = Duration::from_millis(1370);

struct Home {
    services: Arc<Services>,
    events: Receiver<AppEvent>,
    ctx: CerboContext,
    dir: tempfile::TempDir,
}

fn start(ctx: &CerboContext) -> (Arc<Services>, Receiver<AppEvent>) {
    let (tx, rx): (Sender<AppEvent>, _) = channel();
    let tx = Mutex::new(tx);
    let sink = Arc::new(move |event| drop(tx.lock().unwrap().send(event)));
    (Services::start_in(ctx.clone(), sink).unwrap(), rx)
}

impl Home {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let ctx = CerboContext { config_dir: dir.path().join("config"), cache_dir: dir.path().join("cache") };
        for d in [&ctx.config_dir, &ctx.cache_dir] {
            std::fs::create_dir_all(d).unwrap();
        }
        let storage = format!("vaults_dir = {:?}\n", dir.path().join("storage"));
        std::fs::write(ctx.config_dir.join("storage.toml"), storage).unwrap();
        let (services, events) = start(&ctx);
        Self { services, events, ctx, dir }
    }

    fn vault(&self, name: &str) -> String {
        let path = self.dir.path().join(format!("{name}.cerbo"));
        cerbo_core::vault::vault_create(&self.ctx, &path, name.into(), false).unwrap().0.id
    }

    /// Open a vault and wait for its index.
    fn open(&self, vault: &str) {
        self.services.vault_open(vault).unwrap();
        self.wait(|e| *e == AppEvent::IndexReady { vault: vault.into() });
    }

    fn wait(&self, wanted: impl Fn(&AppEvent) -> bool) -> AppEvent {
        let end = Instant::now() + PATIENCE;
        let mut seen = Vec::new();
        loop {
            match self.events.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(e) if wanted(&e) => return e,
                Ok(e) => seen.push(e),
                Err(_) => panic!("the event did not come; seen: {seen:?}"),
            }
        }
    }

    /// Everything that comes until it stays quiet.
    fn settle(&self) -> Vec<AppEvent> {
        std::iter::from_fn(|| self.events.recv_timeout(QUIET).ok()).collect()
    }

    fn page_file(&self, vault: &str, uuid: &str) -> PathBuf {
        cerbo_core::layout::objects_dir(&self.services.vault_root(vault).unwrap()).join(uuid).join("page.md")
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        self.services.shutdown();
    }
}

/// Ask again until the index has caught up.
fn eventually<T: PartialEq + std::fmt::Debug>(want: T, ask: impl Fn() -> T) {
    let end = Instant::now() + PATIENCE;
    loop {
        let got = ask();
        if got == want {
            return;
        }
        assert!(Instant::now() < end, "still {got:?}, want {want:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn is_file_change(event: &AppEvent) -> bool {
    matches!(event, AppEvent::ObjectFileChanged { .. })
}

#[test]
fn an_open_vault_has_links_and_follows_edits() {
    let home = Home::new();
    let s = &home.services;
    let vault = home.vault("notes");
    let berlin = s.page_create(&vault, "Berlin", None).unwrap();
    let trip = s.page_create(&vault, "Trip", Some("travel")).unwrap();
    s.page_write(&vault, &trip, &format!("# Trip\n\nTo [Berlin](cerbo:///{berlin}).\n")).unwrap();
    home.open(&vault);
    let titles = |links: Result<Vec<cerbo_core::semantic::BacklinkEntry>, IndexError>| {
        links.unwrap().into_iter().map(|l| l.title).collect::<Vec<_>>()
    };
    assert_eq!(titles(s.backlinks(&vault, &berlin)), ["Trip"]);
    assert_eq!(titles(s.outgoing_links(&vault, &trip)), ["Berlin"]);

    // Another program removes the link: the watcher brings the index up to date.
    std::fs::write(home.page_file(&vault, &trip), "# Trip\n\nNowhere.\n").unwrap();
    eventually(0, || s.backlinks(&vault, &berlin).map_or(137, |l| l.len()));
}

#[test]
fn only_what_others_write_is_reported() {
    let home = Home::new();
    let s = &home.services;
    let vault = home.vault("notes");
    let page = s.page_create(&vault, "Page", None).unwrap();
    home.open(&vault);
    home.settle();

    // The vault's own id in a link is stored as the short form.
    let long = format!("# Page\n\n[me](cerbo://{vault}/{page})\n");
    let short = format!("# Page\n\n[me](cerbo:///{page})\n");
    assert_eq!(s.page_write(&vault, &page, &long).unwrap(), short);
    assert_eq!(s.page_read(&vault, &page).unwrap(), short);
    let after = home.settle();
    assert!(!after.iter().any(is_file_change), "its own save came back: {after:?}");

    std::fs::write(home.page_file(&vault, &page), "# Page\n\nFrom outside.\n").unwrap();
    let changed = home.wait(is_file_change);
    assert_eq!(changed, AppEvent::ObjectFileChanged { vault: vault.clone(), uuid: page });

    // A page another program adds is news for the lists.
    home.settle();
    let ctx = s.vault_ctx(&vault).unwrap();
    cerbo_core::page::page_create(&ctx, "Added".into()).unwrap();
    home.wait(|e| *e == AppEvent::ObjectsChanged { vault: vault.clone() });

    s.unwatch().unwrap();
    home.settle();
    cerbo_core::page::page_create(&ctx, "Later".into()).unwrap();
    assert_eq!(home.settle(), []);
}

#[test]
fn a_vault_that_cannot_open_leaves_the_one_before_open() {
    let home = Home::new();
    let s = &home.services;
    let (vault, broken) = (home.vault("notes"), home.vault("broken"));
    let page = s.page_create(&vault, "Page", None).unwrap();
    home.open(&vault);
    std::fs::remove_dir_all(s.vault_root(&broken).unwrap()).unwrap();
    assert!(s.vault_open(&broken).is_err());
    let unknown = s.vault_open("nowhere").unwrap_err();
    assert_eq!(
        (unknown.code.as_str(), unknown.message.as_str()),
        (CODE_UNKNOWN_VAULT, "vault_open: vault not found: nowhere")
    );
    assert_eq!(s.vault_active().unwrap(), Some(vault.clone()));
    assert_eq!(s.vault_missing().unwrap(), std::slice::from_ref(&broken));

    home.settle();
    std::fs::write(home.page_file(&vault, &page), "# Page\n\nStill watched.\n").unwrap();
    home.wait(is_file_change);

    assert_eq!(s.vault_remove_missing().unwrap().len(), 1);
    assert_eq!(s.vault_list().unwrap().vaults.len(), 1);
    s.vault_remove(&vault).unwrap();
    assert_eq!(s.vault_active().unwrap(), None);
    assert!(home.page_file_exists_after_removal("notes", &page), "the files stay");
}

impl Home {
    fn page_file_exists_after_removal(&self, name: &str, uuid: &str) -> bool {
        let root = self.dir.path().join(format!("{name}.cerbo"));
        cerbo_core::layout::objects_dir(&root).join(uuid).join("page.md").is_file()
    }
}

#[test]
fn a_vault_opens_where_it_was_left() {
    let home = Home::new();
    let s = &home.services;
    let vault = home.vault("notes");
    let index = s.vault_start_object(&vault).unwrap();
    assert_eq!(s.page_list(&vault).unwrap()[0].title, "Index", "an empty vault gets its first page");
    let other = s.page_create(&vault, "Another", None).unwrap();
    assert_eq!(s.vault_start_object(&vault).unwrap(), index);
    s.vault_set_last_object(&vault, Some(&other)).unwrap();
    assert_eq!(s.vault_start_object(&vault).unwrap(), other);
    s.object_delete(&vault, &other).unwrap();
    assert_eq!(s.vault_last_object(&vault).unwrap(), None);
    assert_eq!(s.vault_start_object(&vault).unwrap(), index);
}

#[test]
fn a_vault_found_by_itself_is_remembered_too() {
    let home = Home::new();
    let s = &home.services;
    let first = home.vault("first");
    let found = home.vault("found");
    // Move the second one to the list Cerbo keeps of vaults it found.
    let mut list = s.vault_list().unwrap();
    list.vaults.retain(|v| v.id == found);
    s.vault_remove(&found).unwrap();
    cerbo_core::vault::save_auto_vaults(&home.ctx, &list).unwrap();
    assert!(s.vault_list().unwrap().vaults.iter().any(|v| v.id == found && v.is_auto));

    assert_eq!(s.vault_active().unwrap(), Some(first));
    home.open(&found);
    let page = s.page_create(&found, "Page", None).unwrap();
    s.vault_set_last_object(&found, Some(&page)).unwrap();
    s.shutdown();
    let (again, _events) = start(&home.ctx);
    assert_eq!(again.vault_active().unwrap(), Some(found.clone()));
    assert_eq!(again.vault_last_object(&found).unwrap(), Some(page));
    again.shutdown();
}

#[test]
fn a_renamed_vault_keeps_its_id_and_moves_its_folder() {
    let home = Home::new();
    let s = &home.services;
    let vault = s.vault_create("Old name", None).unwrap();
    assert!(vault.path.starts_with(home.dir.path().join("storage")), "{}", vault.path.display());
    let page = s.page_create(&vault.id, "Page", None).unwrap();
    home.open(&vault.id);
    s.vault_rename(&vault.id, "New name").unwrap();
    let now = s.vault_root(&vault.id).unwrap();
    assert!(now != vault.path && !vault.path.exists(), "{}", now.display());
    assert_eq!(s.vault_list().unwrap().vaults[0].name, "New name");
    home.open(&vault.id);
    assert_eq!(s.page_list(&vault.id).unwrap()[0].uuid, page);
}

#[test]
fn objects_are_made_moved_deleted_and_brought_back() {
    let home = Home::new();
    let s = &home.services;
    let vault = home.vault("notes");
    let page = s.object_create(&vault, ObjectType::Note, "Page", Some("a/b")).unwrap();
    let database = s.object_create(&vault, ObjectType::Database, "Library", None).unwrap();
    let canvas = s.object_create(&vault, ObjectType::Canvas, "Board", None).unwrap();
    assert!(!s.database_read(&vault, &database).unwrap().tables.is_empty());
    s.canvas_read(&vault, &canvas).unwrap();

    s.object_rename(&vault, &page, "Renamed").unwrap();
    s.object_move(&vault, &canvas, Some("a")).unwrap();
    let place = |uuid: &str| {
        let all = s.object_list(&vault).unwrap();
        all.into_iter().find(|o| o.uuid == uuid).map(|o| (o.title, o.virtual_path))
    };
    assert_eq!(place(&page), Some(("Renamed".into(), Some("a/b".into()))));
    assert_eq!(place(&canvas), Some(("Board".into(), Some("a".into()))));

    s.folder_create(&vault, "empty").unwrap();
    s.folder_rename(&vault, "a", "c").unwrap();
    assert_eq!(place(&page), Some(("Renamed".into(), Some("c/b".into()))));
    assert!(s.folder_delete(&vault, "c").is_err(), "it holds objects");
    assert!(s.tree_layout(&vault).unwrap().pinned.contains(&"empty".to_string()));
    s.folder_delete(&vault, "empty").unwrap();
    let order = vec![canvas.clone(), "b/".to_string()];
    assert_eq!(s.folder_set_order(&vault, "c", order.clone()).unwrap(), order);
    assert_eq!(s.tree_layout(&vault).unwrap().order["c"], order);

    s.object_delete(&vault, &database).unwrap();
    assert_eq!(place(&database), None);
    let trash = s.trash_list(&vault).unwrap();
    assert_eq!(
        (trash[0].uuid.as_str(), trash[0].kind.as_str(), trash[0].title.as_str()),
        (database.as_str(), "database", "Library")
    );
    assert_eq!(s.trash_restore(&vault, &database).unwrap(), "Library");
    assert_eq!(place(&database), Some(("Library".into(), None)));
}

#[test]
fn a_view_shows_folders_objects_and_what_a_query_finds() {
    let home = Home::new();
    let s = &home.services;
    let vault = home.vault("notes");
    let page = s.page_create(&vault, "Page", None).unwrap();
    home.open(&vault);
    let nodes = [
        ViewNode::Folder { name: "Mine".into(), children: vec![ViewNode::Object { uuid: page.clone() }] },
        ViewNode::Query { name: "All".into(), sparql: "SELECT ?page WHERE { ?page schema:name \"Page\" }".into() },
    ];
    let view = s.view_create(&vault, "Work", &nodes).unwrap();
    assert_eq!(s.view_nodes(&vault, &view).unwrap(), nodes);
    let tree = s.view_get(&vault, &view).unwrap();
    assert_eq!(tree.title, "Work");
    let ResolvedNode::Query { children, error: None, .. } = &tree.nodes[1] else { panic!("{:?}", tree.nodes) };
    assert!(matches!(&children[..], [ResolvedNode::Page { uuid, .. }] if *uuid == page), "{children:?}");

    s.view_update(&vault, &view, Some("Later"), &nodes[..1]).unwrap();
    let list = s.view_list(&vault).unwrap();
    assert!(list.iter().any(|v| v.default) && list.iter().any(|v| v.uuid == view && v.title == "Later"));
    assert!(!s.object_list(&vault).unwrap().iter().any(|o| o.uuid == view), "the tree lists no views");
    s.view_delete(&vault, &view).unwrap();
    assert!(!s.view_list(&vault).unwrap().iter().any(|v| v.uuid == view));
}

#[test]
fn sparql_answers_rows_and_refuses_changes() {
    let home = Home::new();
    let s = &home.services;
    let vault = home.vault("notes");
    s.page_create(&vault, "Page", None).unwrap();
    home.open(&vault);
    let found = s.sparql(&vault, "SELECT ?p WHERE { ?p schema:name \"Page\" }").unwrap();
    let cerbo_services::local::SparqlResult::Results { json, truncated: false, .. } = found else {
        panic!("{found:?}")
    };
    assert_eq!(json["results"]["bindings"].as_array().unwrap().len(), 1);
    let syntax = s.sparql(&vault, "SELECT nonsense").unwrap_err();
    assert!(matches!(syntax, IndexError::QuerySyntax { .. }), "{syntax:?}");
    let write = s.sparql(&vault, "DELETE WHERE { ?s ?p ?o }").unwrap_err();
    assert!(matches!(write, IndexError::ReadOnlyQuery { .. } | IndexError::QuerySyntax { .. }), "{write:?}");
    // Without a model the words still find the page, with a note.
    let hits = s.search_text(&vault, "page", 137).unwrap();
    assert_eq!(hits.hits.len(), 1);
    assert!(hits.note.is_some());
}

#[test]
fn a_type_is_added_to_the_vaults_own_ontology() {
    let home = Home::new();
    let s = &home.services;
    let vault = home.vault("notes");
    let made = cerbo_core::ontology::create(&s.vault_ctx(&vault).unwrap(), "my", Some("Mine")).unwrap();
    let uuid = made["uuid"].as_str().unwrap();
    let recipe = NewType { name: "Recipe".into(), label: Some("A recipe".into()), ..NewType::default() };
    let iri = s.ontology_add_type(&vault, uuid, &recipe).unwrap();
    assert!(iri.ends_with("#Recipe"), "{iri}");
    assert!(s.ontology_read(&vault, uuid).unwrap().vault_owned);
    let page = s.page_create(&vault, "Soup", None).unwrap();
    s.page_write(&vault, &page, "# Soup\n\n[Borscht]{my:Recipe}\n").unwrap();
    let typed = s.page_create_of_class(&vault, "Pie", "my:Recipe", None).unwrap();
    home.open(&vault);
    let users: Vec<String> = s.ontology_usage(&vault, uuid).unwrap().into_values().flatten().collect();
    assert!(users.contains(&page), "{users:?}");
    assert!(s.prefixes(&vault).unwrap().contains_key("my"));
    let of_class = s.pages_of_class(&vault, "my:Recipe").unwrap();
    assert!(format!("{of_class:?}").contains(&typed), "{of_class:?}");
}

#[test]
fn attachments_are_stored_and_say_when_they_are_not_fetched() {
    let home = Home::new();
    let s = &home.services;
    let vault = home.vault("notes");
    let page = s.page_create(&vault, "Page", Some("travel")).unwrap();
    let file = home.dir.path().join("plan.txt");
    std::fs::write(&file, "the plan").unwrap();
    let added = s.attachment_add(&vault, Some(&page), &file).unwrap();
    assert_eq!(std::fs::read_to_string(s.attachment_path(&vault, &added).unwrap()).unwrap(), "the plan");
    let entry = s.object_list(&vault).unwrap().into_iter().find(|o| o.uuid == added).unwrap();
    assert_eq!(entry.virtual_path.as_deref(), Some("travel"));
    s.page_write(&vault, &page, &format!("# Page\n\n[plan](cerbo:///{added})\n")).unwrap();
    assert_eq!(s.attachment_list(&vault, &page).unwrap()[0].title, "plan.txt");

    let pointer = format!("version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 137\n", "1".repeat(64));
    let author = cerbo_core::git::git2::Signature::now("T", "t@example.com").unwrap();
    cerbo_core::git::init(&s.vault_root(&vault).unwrap(), None, &author).unwrap();
    let away = s.attachment_add_bytes(&vault, None, "far.png", pointer.as_bytes()).unwrap();
    assert_eq!(s.attachment_path(&vault, &away).unwrap_err().code, CODE_NOT_FETCHED);
    s.attachment_delete(&vault, &added).unwrap();
    assert!(s.attachment_path(&vault, &added).is_err());
}

#[test]
fn a_file_that_was_downloaded_is_news_for_the_lists() {
    let home = Home::new();
    let s = &home.services;
    let vault = home.vault("notes");
    let author = cerbo_core::git::git2::Signature::now("T", "t@example.com").unwrap();
    cerbo_core::git::init(&s.vault_root(&vault).unwrap(), None, &author).unwrap();
    let pointer = format!("version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 137\n", "1".repeat(64));
    let away = s.attachment_add_bytes(&vault, None, "far.png", pointer.as_bytes()).unwrap();
    home.open(&vault);
    home.settle();
    let file = home.page_file(&vault, &away).with_file_name("far.png");
    std::fs::write(file, "137 bytes, say").unwrap();
    home.wait(|e| *e == AppEvent::ObjectsChanged { vault: vault.clone() });
    assert!(s.attachment_path(&vault, &away).is_ok());
}

#[test]
fn settings_change_only_what_is_given() {
    let home = Home::new();
    let s = &home.services;
    s.ui_settings_save(&UiSettings { theme: Some("dark".into()), zoom: Some(1.37), ..UiSettings::default() }).unwrap();
    s.set_collapsed_folders("v", vec!["a".into()]).unwrap();
    s.set_active_view("v", Some("trip")).unwrap();
    s.set_tree_hidden_types("v", vec!["attachment".into()]).unwrap();
    s.ui_settings_save(&UiSettings { sidebar_width: Some(137), ..UiSettings::default() }).unwrap();
    let all = s.ui_settings().unwrap();
    assert_eq!((all.theme.as_deref(), all.zoom, all.sidebar_width), (Some("dark"), Some(1.37), Some(137)));
    assert_eq!(all.collapsed_folders["v"], ["a"]);
    assert_eq!(all.active_views["v"], "trip");
    assert_eq!(s.tree_hidden_types("v").unwrap(), ["attachment"]);
    s.set_active_view("v", None).unwrap();
    assert!(!s.ui_settings().unwrap().active_views.contains_key("v"));

    assert_eq!(s.gtk_settings().unwrap(), GtkSettings::default());
    let mut mine = GtkSettings { right_panel_width: Some(137), maximized: true, ..GtkSettings::default() };
    mine.areas.insert("graph".into(), toml::toml! { depth = 2 });
    s.gtk_settings_save(&mine).unwrap();
    assert_eq!(s.gtk_settings().unwrap(), mine);
    std::fs::write(home.ctx.config_dir.join("gtk.toml"), "maximized = 137").unwrap();
    assert!(s.gtk_settings().unwrap_err().message.contains("gtk.toml"));
}

#[test]
fn carets_and_search_history_are_kept_per_vault() {
    let home = Home::new();
    let s = &home.services;
    let vault = home.vault("notes");
    let (kept, gone) = (s.page_create(&vault, "Kept", None).unwrap(), s.page_create(&vault, "Gone", None).unwrap());
    s.cursor_save(&vault, &gone, 1, 1, None).unwrap();
    s.object_delete(&vault, &gone).unwrap();
    s.cursor_save(&vault, &kept, 13, 7, Some(137.0)).unwrap();
    let at = s.cursor_load(&vault, &kept).unwrap().unwrap();
    assert_eq!((at.line, at.column, at.scroll_top), (13, 7, 137.0));
    assert_eq!(s.cursor_load(&vault, &gone).unwrap(), None, "a deleted page's caret is dropped");

    s.search_history_record(&vault, &kept).unwrap();
    s.search_history_record(&vault, &gone).unwrap();
    s.search_history_record(&vault, &gone).unwrap();
    let ranked: Vec<String> = s.search_history(&vault).unwrap().into_iter().map(|r| r.uuid).collect();
    assert_eq!(ranked, [gone, kept]);
    s.search_history_clear(&vault).unwrap();
    assert!(s.search_history(&vault).unwrap().is_empty());
}

#[test]
fn a_link_from_a_second_start_reaches_the_first() {
    let home = Home::new();
    let link = "cerbo:///97f8e92b-0137-4a2a-8e57-b439c4f8bb18";
    assert!(hand_over(&home.ctx, link).unwrap());
    home.wait(|e| *e == AppEvent::LinkArrived(link.into()));
    home.services.shutdown();
    assert!(!hand_over(&home.ctx, link).unwrap(), "nobody listens after the exit");
}

#[test]
fn a_start_deletes_temporary_objects_of_a_crash_but_not_of_a_running_app() {
    let home = Home::new();
    let vault = home.vault("notes");
    home.services.shutdown();
    let store = || cerbo_core::temporary::ctx(&home.ctx.cache_dir, &vault).unwrap();
    let make = || cerbo_core::page::page_create(&store(), "Report".into()).unwrap();
    let left = make();
    let (first, _events) = start(&home.ctx);
    assert!(!cerbo_core::temporary::holds(&store(), &left));

    let shown = make();
    let (second, _events) = start(&home.ctx);
    second.shutdown();
    assert!(cerbo_core::temporary::holds(&store(), &shown), "the first app still shows it");
    first.shutdown();
    assert!(!cerbo_core::temporary::holds(&store(), &shown));
}

fn obsidian(root: &Path) -> PathBuf {
    let source = root.join("obsidian");
    std::fs::create_dir_all(source.join(".obsidian")).unwrap();
    std::fs::create_dir_all(source.join("trips")).unwrap();
    std::fs::write(source.join("Home.md"), "To [[Berlin]].\n").unwrap();
    std::fs::write(source.join("trips/Berlin.md"), "A city.\n").unwrap();
    source
}

#[test]
fn an_import_tells_how_far_it_is_and_is_not_repeated_by_accident() {
    let home = Home::new();
    let s = &home.services;
    let source = obsidian(home.dir.path());
    assert_eq!(s.import_detect(home.dir.path()).unwrap(), None);
    assert_eq!(s.import_detect(&source).unwrap().unwrap().format, Format::Obsidian);
    let plan = s.import_plan(&source, Format::Obsidian).unwrap();
    assert!(plan.dry_run && plan.vault.is_none());
    assert_eq!((plan.pages, plan.links), (2, 1));
    assert!(s.vault_list().unwrap().vaults.is_empty(), "a plan writes nothing");

    let target = ImportTarget::New { path: home.dir.path().join("new.cerbo"), name: "New".into() };
    let report = s.import_run(&source, Format::Obsidian, &target, false).unwrap();
    let vault = report.vault.unwrap().id.unwrap();
    let pages = s.page_list(&vault).unwrap();
    assert!(pages.iter().any(|p| p.title == "Berlin" && p.virtual_path.as_deref() == Some("trips")), "{pages:?}");
    let told: Vec<_> =
        home.settle().into_iter().filter_map(|e| if let AppEvent::Import(p) = e { Some(p) } else { None }).collect();
    assert!(told.windows(2).all(|w| w[0].fraction() <= w[1].fraction()), "{told:?}");
    assert_eq!(told.last().unwrap().phase, ImportPhase::Indexing);

    let again = ImportTarget::Existing { vault: vault.clone() };
    assert!(s.import_run(&source, Format::Obsidian, &again, false).is_err());
    assert_eq!(s.page_list(&vault).unwrap().len(), pages.len());
    s.import_run(&source, Format::Obsidian, &again, true).unwrap();
}
