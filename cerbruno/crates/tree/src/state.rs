//! What the sidebar shows, and reading it from the vault.

use std::cell::Cell;
use std::collections::HashSet;

use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_core::rdf;
use cerbo_core::semantic::QueryOutput;
use cerbo_core::tree::{TreeLayout, tree_layout};
use cerbo_core::ui_settings;
use cerbo_core::view::{self, ResolvedNode, ViewMeta, ViewNode, ViewTree};
use cerbruno_backend::index::{self, ASK_AGAIN, IndexError};
use cerbruno_shell::{How, Lane, Shell, Side, Target, VaultSession};
use rune::{PointerPress, Tx};

use crate::model::{self, Item, Node, Row};
use crate::{scroll, views, writes};

/// The key of the tree, which has the focus for all its rows.
pub const TREE: &str = "tree";
/// The key of what holds the rows, to scroll to one.
pub const ROWS: &str = "tree-rows";

#[derive(Default)]
pub struct Tree {
    pub layout: TreeLayout,
    /// The closed folders of the vault, as the settings keep them.
    pub closed: HashSet<String>,
    /// The default one first.
    pub views: Vec<ViewMeta>,
    /// Shown instead of all notes.
    pub view: Option<OpenView>,
    pub nodes: Vec<Node>,
    pub rows: Vec<Row>,
    /// Whether the last reading worked, or why not. None before the first one.
    pub read: Option<Result<(), String>>,
    /// The id of the row the keys act on.
    pub cursor: Option<String>,
    /// The tree has the focus.
    pub focused: bool,
    /// Escape was pressed: Tab leaves the tree now.
    pub leaving: bool,
    pub hovered: Option<String>,
    pub menu: Option<RowMenu>,
    /// The id of the dragged row.
    pub dragged: Option<String>,
    pub drop: Option<DropSpot>,
    /// A move is being written: another one would start from old rows.
    pub busy: bool,
    pub reveal: Option<Reveal>,
}

#[derive(Default)]
pub struct OpenView {
    pub uuid: String,
    pub title: String,
    /// What the file of the view holds.
    pub stored: Vec<ViewNode>,
    nodes: Vec<ResolvedNode>,
    /// Closed for now; views start open.
    pub closed: HashSet<String>,
    pub loaded: bool,
    pub error: Option<String>,
    /// When to read it again, as another program used the index.
    again: Option<f64>,
}

pub struct RowMenu {
    /// The id of the row; none for the empty space below.
    pub row: Option<String>,
    pub at: PointerPress,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DropSpot {
    Row(String, model::Zone),
    /// Below all rows.
    End,
}

/// What to scroll to once it has a row.
#[derive(Clone, Debug, PartialEq)]
pub enum Reveal {
    /// The first row, of another view.
    Top,
    Object(String),
    Folder(String),
}

impl Tree {
    /// The view whose rows are shown.
    pub fn shown_view(&self) -> Option<&OpenView> {
        self.view.as_ref().filter(|v| v.loaded)
    }

    pub fn row(&self, id: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.item.id == id)
    }

    pub fn cursor_at(&self) -> Option<usize> {
        let id = self.cursor.as_deref()?;
        self.rows.iter().position(|r| r.item.id == id)
    }

    /// The row that is to be shown, if it is there. It is asked for once.
    pub fn take_reveal(&mut self) -> Option<usize> {
        let reveal = self.reveal.as_ref()?;
        let at = self.rows.iter().position(|r| match reveal {
            Reveal::Top => true,
            Reveal::Object(uuid) => r.item.uuid() == Some(uuid),
            Reveal::Folder(path) => r.item.is_folder() && r.item.id == *path,
        })?;
        self.reveal = None;
        Some(at)
    }

    /// The row the keys act on while the tree has the focus.
    pub fn focused_item(&self) -> Option<&Item> {
        let at = self.cursor_at().filter(|_| self.focused)?;
        Some(&self.rows[at].item)
    }
}

fn vault_id(s: &Shell) -> String {
    s.vault().map(|v| v.id.clone()).unwrap_or_default()
}

/// The objects that get a row: not the views, which have their own list, nor
/// the temporary ones, which stand above the tree.
pub fn in_tree(s: &Shell) -> Vec<&ObjectEntry> {
    let objects = s.objects();
    let shown =
        |o: &&ObjectEntry| o.object_type != ObjectType::View && !objects.is_temporary(&o.uuid);
    objects.iter().filter(shown).collect()
}

pub fn hidden_types(s: &Shell) -> HashSet<String> {
    let hidden = ui_settings::tree_hidden_types(s.settings(), &vault_id(s));
    // What is a note now had these names before.
    let current = |name: String| match name.as_str() {
        "Product" | "Source" => ObjectType::Note.as_str().to_owned(),
        _ => name,
    };
    hidden.into_iter().map(current).collect()
}

pub fn set_hidden_types(s: &mut Shell, hidden: Vec<String>, tx: &mut Tx) {
    let vault = vault_id(s);
    s.change_settings(move |ui| {
        ui.tree_hidden_types.insert(vault.clone(), hidden.clone());
    });
    refresh(s, tx);
}

fn save_closed(s: &mut Shell) {
    let vault = vault_id(s);
    let mut closed: Vec<String> = s.get::<Tree>().closed.iter().cloned().collect();
    closed.sort();
    if s.settings()
        .collapsed_folders
        .get(&vault)
        .is_some_and(|c| *c == closed)
    {
        return;
    }
    s.change_settings(move |ui| {
        ui.collapsed_folders.insert(vault.clone(), closed.clone());
    });
}

/// The person chose the view, or all notes.
pub fn show_view(s: &mut Shell, uuid: Option<String>, tx: &mut Tx) {
    let vault = vault_id(s);
    let tree = s.get::<Tree>();
    let default = tree.views.iter().find(|v| v.default).map(|v| &v.uuid);
    let uuid = uuid.filter(|u| Some(u) != default);
    let keep = uuid.clone();
    s.change_settings(move |ui| {
        match &keep {
            Some(uuid) => ui.active_views.insert(vault.clone(), uuid.clone()),
            None => ui.active_views.remove(&vault),
        };
    });
    let tree = s.get_mut::<Tree>();
    tree.cursor = None;
    tree.reveal = Some(Reveal::Top);
    set_view(tree, uuid);
    match tree.view.as_ref().map(|v| v.uuid.clone()) {
        Some(uuid) => load_view(s, uuid),
        None => refresh(s, tx),
    }
}

fn set_view(tree: &mut Tree, uuid: Option<String>) {
    tree.view = uuid.map(|uuid| OpenView {
        title: title_of(&tree.views, &uuid),
        uuid,
        ..OpenView::default()
    });
}

fn title_of(views: &[ViewMeta], uuid: &str) -> String {
    let view = views.iter().find(|v| v.uuid == uuid);
    view.map(|v| v.title.clone()).unwrap_or_default()
}

/// Another vault: nothing of the old one stays.
pub fn opened(s: &mut Shell) {
    let id = vault_id(s);
    let settings = s.settings();
    let closed = settings.collapsed_folders.get(&id).cloned();
    let view = settings.active_views.get(&id).cloned();
    let mut tree = Tree {
        closed: closed.unwrap_or_default().into_iter().collect(),
        ..Tree::default()
    };
    set_view(&mut tree, view);
    s.insert(tree);
    load(s);
}

/// Whether the rows come from the files of one of these objects: the order of
/// all notes is in the default view.
pub fn shows_one_of(s: &Shell, uuids: &[String]) -> bool {
    let tree = s.get::<Tree>();
    let default = tree.views.iter().filter(|v| v.default).map(|v| &v.uuid);
    let mut shown = default.chain(tree.view.as_ref().map(|v| &v.uuid));
    shown.any(|v| uuids.contains(v))
}

/// Read the layout, the list of views and the view that is shown.
pub fn load(s: &mut Shell) {
    s.spawn_vault(
        Lane::Files,
        |_, vault| {
            let ctx = vault.ctx();
            Ok::<_, String>((tree_layout(&ctx)?, view::view_list(&ctx)?))
        },
        |s, read, tx| match read {
            Ok((layout, views)) => {
                let tree = s.get_mut::<Tree>();
                tree.read = Some(Ok(()));
                tree.layout = layout;
                tree.views = views;
                let chosen = tree.view.as_ref().map(|v| v.uuid.clone());
                let gone = |uuid: &String| {
                    let known = tree.views.iter().find(|v| v.uuid == *uuid);
                    known.is_none_or(|v| v.default)
                };
                if chosen.as_ref().is_some_and(gone) {
                    show_view(s, None, tx);
                } else if let Some(uuid) = chosen {
                    // It makes the rows, and those of all notes if it fails.
                    load_view(s, uuid);
                } else {
                    refresh(s, tx);
                }
                forget_gone_folders(s);
            }
            Err(e) => {
                let tree = s.get_mut::<Tree>();
                tree.busy = false;
                tree.read = Some(Err(e.clone()));
                // Without rows the tree itself says it, where it is on screen.
                if !tree.rows.is_empty() || scroll::stand(s).is_none() {
                    s.fail("Could not read the tree", e);
                }
            }
        },
    );
}

fn forget_gone_folders(s: &mut Shell) {
    let objects = in_tree(s);
    if objects.is_empty() {
        return;
    }
    let tree = s.get::<Tree>();
    let folders = model::folder_paths(objects.into_iter(), &tree.layout);
    let tree = s.get_mut::<Tree>();
    let before = tree.closed.len();
    tree.closed.retain(|c| folders.contains(c));
    if tree.closed.len() != before {
        save_closed(s);
    }
}

/// Runs a query of a view on the index of the vault. The index names objects
/// with the id of their vault, which `view::pages_from_output` passes over.
fn query(vault: &VaultSession, text: &str) -> Result<Vec<String>, IndexError> {
    let output = index::sparql(vault, text)?;
    // It says what is wrong with a query that is not one of pages.
    view::pages_from_output(&output).map_err(IndexError::Failed)?;
    let QueryOutput::Solutions { variables, rows } = output else {
        return Ok(Vec::new());
    };
    let column = variables.iter().position(|v| v == "page");
    let page = |row: &Vec<Option<_>>| {
        let term = row.get(column?)?.as_ref()?;
        let term = format!("{term}");
        let iri = term.strip_prefix('<')?.strip_suffix('>')?;
        rdf::uuid_in_vault(iri, &vault.id)
    };
    Ok(rows.iter().filter_map(page).collect())
}

fn load_view(s: &mut Shell, uuid: String) {
    let asked = uuid.clone();
    s.spawn_vault(
        Lane::Index,
        move |_, vault| {
            let ctx = vault.ctx();
            let busy = Cell::new(false);
            let run = |text: &str| {
                query(vault, text).map_err(|e| {
                    busy.set(busy.get() || e == IndexError::Busy);
                    e.to_string()
                })
            };
            // A change between the two reads would give rows that are not at the
            // places where the nodes are.
            loop {
                let stored = view::view_nodes(&ctx, &uuid)?;
                let shown = view::view_get(&ctx, &uuid, &run)?;
                if view::view_nodes(&ctx, &uuid)? == stored {
                    return Ok::<_, String>((shown, stored, busy.get()));
                }
            }
        },
        move |s, read: Result<(ViewTree, Vec<ViewNode>, bool), String>, tx| {
            let tree = s.get_mut::<Tree>();
            let Some(open) = tree.view.as_mut().filter(|v| v.uuid == asked) else {
                return;
            };
            open.loaded = read.is_ok();
            open.again = None;
            match read {
                Ok((shown, stored, busy)) => {
                    if busy {
                        let at = tx.clock() + ASK_AGAIN.as_secs_f64();
                        open.again = Some(at);
                        tx.wake_at(at);
                    }
                    open.title = shown.title;
                    open.nodes = shown.nodes;
                    open.stored = stored;
                    open.error = None;
                }
                Err(e) => open.error = Some(e),
            }
            refresh(s, tx);
        },
    );
}

/// Ask the index again for the shown view once it is time.
pub fn tick(s: &mut Shell, clock: f64, tx: &mut Tx) {
    let Some(open) = &mut s.get_mut::<Tree>().view else {
        return;
    };
    match open.again {
        Some(at) if clock >= at => {
            open.again = None;
            let uuid = open.uuid.clone();
            load_view(s, uuid);
        }
        Some(at) => tx.wake_at(at),
        None => {}
    }
}

/// Make the rows again from what is known.
pub fn refresh(s: &mut Shell, tx: &mut Tx) {
    let hidden = hidden_types(s);
    let objects = in_tree(s);
    let tree = s.get::<Tree>();
    let nodes = match (tree.shown_view(), &tree.view) {
        (Some(view), _) => {
            let kind = |uuid: &str| s.objects().entry(uuid).map(|e| e.object_type);
            views::view_tree(&view.nodes, &kind)
        }
        // Its rows come soon; until then the old ones stay.
        (None, Some(view)) if view.error.is_none() => return,
        _ => model::vault_tree(objects.into_iter(), &tree.layout, &hidden),
    };
    // The rows that come after a write of now are not these.
    let idle = writes::is_idle(s);
    let tree = s.get_mut::<Tree>();
    tree.busy &= !idle;
    tree.nodes = nodes;
    unfold(s, tx);
}

/// Make the rows again after a folder was opened or closed.
fn unfold(s: &mut Shell, tx: &mut Tx) {
    let ready = scroll::is_ready(s);
    let tree = s.get_mut::<Tree>();
    if let Some(reveal) = &tree.reveal
        && tree.shown_view().is_none()
    {
        let folder = match reveal {
            Reveal::Top => String::new(),
            Reveal::Folder(path) => model::parent_path(path).to_owned(),
            Reveal::Object(uuid) => folder_of(&tree.nodes, uuid).unwrap_or_default(),
        };
        for path in model::ancestors(&folder) {
            tree.closed.remove(&path);
        }
    }
    let closed = tree.shown_view().map_or(&tree.closed, |v| &v.closed);
    tree.rows = model::visible(&tree.nodes, closed);
    if tree.cursor_at().is_none() {
        tree.cursor = None;
    }
    // A tree that is not on screen scrolls to it when it comes back.
    if ready && let Some(at) = tree.take_reveal() {
        tx.scroll_into_view_in(ROWS, tree.rows[at].item.key());
    }
    let order = tree.rows.iter().filter_map(|r| r.item.uuid());
    let order = order.map(str::to_owned).collect();
    s.facts_mut().tree_order = order;
    save_closed(s);
}

fn folder_of(nodes: &[Node], uuid: &str) -> Option<String> {
    nodes.iter().find_map(|n| match n.item.uuid() {
        Some(found) => (found == uuid).then(|| n.item.parent().to_owned()),
        None => folder_of(&n.children, uuid),
    })
}

/// Open or close a folder.
pub fn fold(s: &mut Shell, id: &str, open: bool, tx: &mut Tx) {
    let tree = s.get_mut::<Tree>();
    let closed = match tree.view.as_mut().filter(|v| v.loaded) {
        Some(view) => &mut view.closed,
        None => &mut tree.closed,
    };
    if open {
        closed.remove(id);
    } else {
        closed.insert(id.to_owned());
    }
    unfold(s, tx);
}

/// Open the folders above a row and scroll to it, now or once it is there.
pub fn reveal(s: &mut Shell, what: Reveal, tx: &mut Tx) {
    s.get_mut::<Tree>().reveal = Some(what);
    unfold(s, tx);
}

/// Show the open object in the sidebar, which may be hidden.
pub fn reveal_open(s: &mut Shell, tx: &mut Tx) {
    if let Some(uuid) = s.target().uuid().map(str::to_owned) {
        s.show_panel(Side::Tree, true);
        reveal(s, Reveal::Object(uuid), tx);
    }
}

/// Whether Cerbo shows the object itself and not another program.
pub fn opens_inside(s: &Shell, uuid: &str) -> bool {
    let target = Target::object(uuid);
    let page = s.objects().entry(uuid).is_some_and(|e| e.has_page);
    let mut viewers = s.plugins().iter().flat_map(|p| p.viewers);
    page || viewers.any(|v| (v.fits)(s, &target).is_some())
}

/// Go to the object after or before the open one in the sidebar. The row the
/// keys act on goes along.
pub fn step(s: &mut Shell, forward: bool, tx: &mut Tx) {
    let steps = model::steppable(&s.get::<Tree>().rows, |uuid| opens_inside(s, uuid));
    if let Some(uuid) = model::neighbour(&steps, s.target().uuid(), forward) {
        let tree = s.get_mut::<Tree>();
        let row = tree.rows.iter().find(|r| r.item.uuid() == Some(&uuid));
        tree.cursor = row.map(|r| r.item.id.clone());
        s.open(Target::object(uuid), How::Push, tx);
    }
}

/// The first object of the sidebar but `gone`.
pub fn first(s: &Shell, gone: &str) -> Target {
    let steps = model::steppable(&s.get::<Tree>().rows, |uuid| opens_inside(s, uuid));
    let mut pages = s.objects().iter().filter(|e| e.has_page).map(|e| &e.uuid);
    let next = steps.iter().find(|u| *u != gone);
    match next.or_else(|| pages.find(|u| *u != gone)) {
        Some(uuid) => Target::object(uuid),
        None => Target::Nothing,
    }
}
