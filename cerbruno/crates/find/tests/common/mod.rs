//! What the tests of this crate share: a small stand-in for the features
//! around it, and words for what they do and look at.

#![allow(dead_code)] // Each test program uses a part of it.

use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use cerbo_core::object::ObjectType;
use cerbo_core::semantic::{IndexOptions, SemanticIndex};
use cerbo_core::ui_settings::{UiSettings, load_ui_settings, save_ui_settings};
use cerbo_core::view::view_create;
use cerbruno_shell::{
    Action, Badge, BadgeKind, Chord, DotColor, How, Lane, Part, Place, Plugin, Shell, Tab, Target,
    ToolbarSpot, Viewer, icons,
};
use cerbruno_testkit::{TestHome, TestVault, Ui};
use rune::{
    ChordKey, ElementInfo, Ime, Key, KeyEvent, Mods, PhysicalKeyCode, TextStyle, Tx, col, el, text,
    text_input,
};

/// Runs of the actions below, by their ids.
#[derive(Default)]
pub struct Ran(pub Vec<&'static str>);

/// Whether the stand-in for the agent says that it is connected.
#[derive(Default)]
pub struct AgentLinked(pub bool);

const TABS: &[&str] = &["attachments", "links", "outline", "agent", "history"];

macro_rules! action {
    ($id:literal, $label:literal, $($field:ident: $value:expr),*) => {
        Action {
            id: $id,
            label: |_| $label.into(),
            run: |s, _| s.get_mut::<Ran>().0.push($id),
            $($field: $value,)*
            ..Action::EMPTY
        }
    };
}

/// A button of another feature in the bar.
macro_rules! part {
    ($key:literal, $order:literal) => {
        Part {
            place: Place::ToolbarEnd,
            order: $order,
            when: |_| true,
            view: |_, _, _| el().key($key).size(28.0, 28.0),
        }
    };
}

fn page_open(s: &Shell) -> bool {
    s.doc().is_some()
}

const TAB: Tab = Tab {
    id: "attachments",
    title: "Attachments",
    icon: &icons::PAPERCLIP,
    order: 1,
    badge: |s| {
        let count = s.facts().attachments;
        (count > 0).then(|| Badge {
            kind: BadgeKind::Count(count),
            label: format!("{count} attachments"),
        })
    },
    view: |_, _, _| el().key("around-attachments"),
};

/// The parts of the other features that this one works with.
pub static AROUND: Plugin = Plugin {
    name: "around",
    init: |s| {
        s.insert(Ran::default());
        s.insert(AgentLinked::default());
    },
    actions: &[
        action!("page.new", "New note", keys: &[Chord::ctrl('n')],
            place: Some(ToolbarSpot::NewMenu(1))),
        action!("folder.new", "New folder", place: Some(ToolbarSpot::MoreMenu(50))),
        action!("page.rename", "Rename note", keys: &[Chord::key(ChordKey::Char('r'))],
            when: page_open, outside_text: true, place: Some(ToolbarSpot::PageMenu(10))),
        action!("page.move", "Move note", keys: &[Chord::key(ChordKey::Char('m'))],
            when: page_open, outside_text: true, place: Some(ToolbarSpot::PageMenu(20))),
        action!("page.copyLink", "Copy link", when: page_open,
            place: Some(ToolbarSpot::PageMenu(30))),
        action!("page.reveal", "Reveal in tree", when: page_open,
            place: Some(ToolbarSpot::PageMenu(40))),
        action!("vault.info", "Vault info", place: Some(ToolbarSpot::MoreMenu(60))),
        action!("git.credentials", "Git credentials", place: Some(ToolbarSpot::MoreMenu(70))),
        action!("page.delete", "Delete note", keys: &[Chord::key(ChordKey::Delete)],
            when: page_open, outside_text: true, destructive: true,
            place: Some(ToolbarSpot::PageMenu(50))),
        action!("page.mode", "Preview", keys: &[Chord::ctrl('e')], when: page_open),
    ],
    parts: &[
        // A tree of the simplest kind.
        Part {
            place: Place::Sidebar,
            order: 20,
            when: |_| true,
            view: |s, _, _| {
                let rows = s.objects().iter().map(|entry| {
                    let to = Target::object(entry.uuid.clone());
                    text(entry.title.clone())
                        .key(format!("around-row-{}", entry.uuid))
                        .role("treeitem")
                        .label(format!("{} in the tree", entry.title))
                        .on_press(move |s: &mut Shell, tx: &mut Tx| {
                            s.open(to.clone(), How::Push, tx);
                        })
                });
                col().w_full().children(rows)
            },
        },
        part!("around-git", 20),
        part!("around-vault-history", 30),
        part!("around-trash", 40),
    ],
    viewers: &[
        Viewer {
            id: "page",
            fits: |s, target| s.doc_for(target).map(|_| 2),
            view: |s, _, _| {
                let Some(doc) = s.doc() else {
                    return col();
                };
                text_input(doc.edit(), TextStyle::new(15.0, 400.0).lh(24.0))
                    .key("around-text")
                    .label("Text of the page")
                    .w_full()
                    .return_inserts_newline(true)
                    .on_edit_opt(Shell::doc_edit)
                    .on_input_change(Shell::doc_typed)
            },
            header: None,
            tabs: TABS,
        },
        Viewer {
            id: "data",
            fits: |s, target| {
                let entry = s.objects().entry(target.uuid()?)?;
                let own = [
                    ObjectType::Database,
                    ObjectType::Ontology,
                    ObjectType::Canvas,
                ];
                own.contains(&entry.object_type).then_some(2)
            },
            view: |_, _, _| el().key("around-data"),
            header: None,
            tabs: &["links", "agent"],
        },
    ],
    tabs: &[
        TAB,
        Tab {
            id: "outline",
            title: "Outline",
            icon: &icons::LIST_TREE,
            order: 3,
            badge: |_| None,
            view: |_, _, _| el().key("around-outline"),
        },
        Tab {
            id: "agent",
            title: "Agent",
            icon: &icons::BOT,
            order: 4,
            badge: |s| {
                let (color, label) = match &s.facts().agent {
                    a if a.approvals > 0 => (DotColor::Attention, "Agent waiting for approval"),
                    a if a.working > 0 => (DotColor::Busy, "Agent working"),
                    _ if s.get::<AgentLinked>().0 => (DotColor::Good, "Agent connected"),
                    _ => (DotColor::Off, "Agent not connected"),
                };
                Some(Badge {
                    kind: BadgeKind::Dot(color),
                    label: label.into(),
                })
            },
            view: |_, _, _| el().key("around-agent"),
        },
        Tab {
            id: "history",
            title: "History",
            icon: &icons::HISTORY,
            order: 5,
            badge: |_| None,
            view: |_, _, _| el().key("around-history"),
        },
    ],
    ..Plugin::EMPTY
};

pub static PLUGINS: &[&Plugin] = &[&AROUND, &cerbruno_find::PLUGIN];

pub fn open(home: &TestHome, vault: &TestVault) -> Ui {
    Ui::open(home, vault, PLUGINS)
}

pub fn open_page(home: &TestHome, vault: &TestVault, uuid: &str) -> Ui {
    Ui::open_page(home, vault, uuid, PLUGINS)
}

/// A view of nothing, and its id.
pub fn new_view(vault: &TestVault, title: &str) -> String {
    let no_queries = |_: &str| Ok(Vec::new());
    view_create(vault.ctx(), title, &[], &no_queries).expect("a new view")
}

/// Type into whatever has the focus.
pub fn write(ui: &mut Ui, text: &str) {
    ui.rt.ime(Ime::Commit(text.into()));
    ui.frame(0.0);
}

/// Open the search window and type.
pub fn search(ui: &mut Ui, query: &str) {
    ui.keys("ctrl+p");
    write(ui, query);
}

pub fn press(ui: &mut Ui, key: Key) {
    ui.rt.key(KeyEvent {
        key,
        mods: Mods::NONE,
    });
    ui.frame(0.0);
}

/// The names of the hits, in their order.
pub fn hits(ui: &Ui) -> Vec<String> {
    let all = ui.rt.elements().into_iter();
    let hits = all.filter(|e| e.role == "option" && !e.exiting);
    hits.map(|e| e.label.unwrap_or_default()).collect()
}

/// The hit Enter would open.
pub fn selected(ui: &Ui) -> usize {
    let tree = ui.rt.accessibility_tree();
    let options = tree.nodes.iter().map(|(_, node)| node);
    let mut options = options.filter(|n| n.role() == rune::a11y::Role::ListBoxOption);
    let found = options.position(|n| n.is_selected() == Some(true));
    found.expect("a selected hit")
}

/// Whether a screen reader calls this button pressed.
pub fn pressed(ui: &Ui, label: &str) -> Option<bool> {
    let tree = ui.rt.accessibility_tree();
    let mut nodes = tree.nodes.iter().map(|(_, node)| node);
    let node = nodes.find(|n| n.label() == Some(label) && n.toggled().is_some())?;
    Some(node.toggled() == Some(rune::a11y::Toggled::True))
}

pub fn target(ui: &Ui) -> Option<&str> {
    ui.shell().target().uuid()
}

pub fn until_open(ui: &mut Ui, uuid: &str) {
    ui.until_at_once("the object opens", |s| *s.target() == Target::object(uuid));
}

pub fn settings(home: &TestHome) -> UiSettings {
    load_ui_settings(home.dirs()).expect("settings that parse")
}

pub fn use_theme(home: &TestHome, theme: &str) {
    let settings = UiSettings {
        theme: Some(theme.to_owned()),
        ..UiSettings::default()
    };
    save_ui_settings(home.dirs(), &settings).expect("the config folder is ours");
}

/// What is drawn inside the element with this key once nothing moves: how many
/// pixels a line has, and all of them.
pub fn pixels(ui: &mut Ui, key: &str) -> (usize, Vec<u8>) {
    ui.frame(1.0);
    let drawn = ui.rt.capture_subtree_pixels(key).expect("pixels");
    (drawn.size().0 as usize, drawn.rgba())
}

/// The text of an element, wherever it is inside.
pub fn text_of(ui: &Ui, key: &str) -> String {
    ui.look(key).text.unwrap_or_default()
}

/// Keep the index from being asked until the answer of this is dropped.
pub fn hold_index(ui: &mut Ui) -> Sender<()> {
    let (go_on, wait) = channel::<()>();
    ui.rt.update(move |s, _| {
        s.spawn(Lane::Index, move |_| wait.recv().is_ok(), |_, _, _| {});
    });
    go_on
}

/// Wait until the index answered all it was asked so far.
pub fn until_index_answered(ui: &mut Ui) {
    ui.rt.update(|s, _| {
        s.get_mut::<Ran>().0.clear();
        s.spawn(
            Lane::Index,
            |_| (),
            |s, (), _| s.get_mut::<Ran>().0.push("index"),
        );
    });
    ui.until_at_once("the index answers", |s| s.get::<Ran>().0 == ["index"]);
}

/// The index of the open vault, held as another Cerbo process would.
pub fn take_index(ui: &Ui) -> SemanticIndex {
    let vault = ui.shell().vault().expect("an open vault");
    SemanticIndex::open(&vault.index_ctx(), IndexOptions::default()).expect("a free index")
}

pub fn go_to(ui: &mut Ui, uuid: &str) {
    let to = Target::object(uuid);
    ui.rt.update(move |s, tx| s.open(to, How::Push, tx));
    until_open(ui, uuid);
}

/// Let the threads work without any time passing on screen.
pub fn wait_a_little(ui: &mut Ui) {
    for _ in 0..60 {
        ui.frame(0.0);
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Press Ctrl+Alt and the number of a tab.
pub fn tab_key(ui: &mut Ui, number: usize) {
    use PhysicalKeyCode::{Digit1, Digit2, Digit3, Digit4, Digit5};
    let codes = [Digit1, Digit2, Digit3, Digit4, Digit5];
    let typed = char::from_digit(number as u32, 10).expect("a digit");
    ui.key_at("ctrl+alt", codes[number - 1], typed);
}

/// What is inside an element, and the element itself.
pub fn inside(ui: &Ui, path: &str) -> Vec<ElementInfo> {
    let below = format!("{path}/");
    let all = ui.rt.elements().into_iter();
    let found = all.filter(|e| e.path == path || e.path.starts_with(&below));
    found.collect()
}

/// The texts inside an element, in their order.
pub fn texts_in(ui: &Ui, key: &str) -> Vec<String> {
    let all = inside(ui, &ui.look(key).path).into_iter();
    all.filter_map(|e| e.text).collect()
}
