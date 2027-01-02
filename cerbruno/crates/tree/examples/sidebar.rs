//! Draws the window with the sidebar of a test vault, to look at it without a
//! vault of one's own: `sidebar --snap out.png`, with `light` or `dark`,
//! `temporary` for the open object, `view` for a view, `--script events.json` and what else Rune
//! takes.

use cerbo_core::object::{ObjectType, object_create_typed, object_delete};
use cerbo_core::ui_settings::{UiSettings, save_ui_settings};
use cerbo_core::view::{ViewNode, view_create};
use cerbo_core::{temporary, tree};
use cerbruno_shell::{Plugin, Shell, Start, VaultChoice, app};
use cerbruno_testkit::TestHome;

static PLUGINS: &[&Plugin] = &[&cerbruno_tree::PLUGIN];

fn main() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let none = |_: &str| Ok(Vec::new());
    let page = vault.page("Plans", "The plans for this year.");
    vault.page("Reading list", "Books.");
    let mixed = vault.mixed();
    vault.library();
    vault.board();
    tree::folder_create(vault.ctx(), "projects/2026").expect("a folder");
    let make = |kind, title, folder: Option<&str>| {
        object_create_typed(vault.ctx(), kind, title, folder.map(str::to_owned), &none)
            .expect("an object")
    };
    make(
        ObjectType::Note,
        "A note with a title that is much longer than the sidebar is wide",
        Some("projects/2026"),
    );
    for title in ["An old draft", "Groceries", "Groceries"] {
        let old = make(ObjectType::Note, title, None);
        object_delete(vault.ctx(), &old).expect("in the trash");
    }
    let query = "SELECT ?page WHERE { ?page schema:name ?t } ORDER BY ?t LIMIT 3";
    let gone = vault.page("Gone", "text");
    let object = |uuid: &str| ViewNode::Object { uuid: uuid.into() };
    let nodes = [
        ViewNode::Folder {
            name: "Travel".into(),
            children: vec![object(mixed.trip), object(&page)],
        },
        ViewNode::Query {
            name: "Found".into(),
            sparql: query.into(),
        },
        ViewNode::Query {
            name: "Broken".into(),
            sparql: "SELECT ?page WHERE {".into(),
        },
        object(&gone),
    ];
    let work = view_create(vault.ctx(), "Work", &nodes, &none).expect("a view");
    object_delete(vault.ctx(), &gone).expect("in the trash");
    let args: Vec<_> = std::env::args().collect();
    let has = |arg: &str| args.iter().any(|a| a == arg);
    let theme = if has("light") { "light" } else { "dark" };
    let mut settings = UiSettings {
        theme: Some(theme.into()),
        left_sidebar_visible: Some(!has("hidden")),
        ..UiSettings::default()
    };
    if has("view") {
        let id = vault.entry().id.clone();
        settings.active_views.insert(id, work);
    }
    save_ui_settings(home.dirs(), &settings).expect("saved");
    // The app deletes those it finds when it starts.
    let backend = home.backend();
    backend.finish_files(std::time::Duration::from_secs(20));
    let store = temporary::ctx(&home.dirs().cache_dir, &vault.entry().id).expect("a store");
    let draft = object_create_typed(&store, ObjectType::Note, "Draft of an answer", None, &none)
        .expect("a temporary object");
    object_create_typed(&store, ObjectType::Database, "Prices", None, &none).expect("another");

    let start = Start {
        vault: VaultChoice::Folder(vault.path().into()),
        page: Some(if has("temporary") { draft } else { page }),
        wait: true,
        mobile: false,
    };
    app(Shell::new(backend, PLUGINS, start)).run();
}
