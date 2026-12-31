//! What the tree shows now. The menus, keys and drags read it when they happen,
//! the sidebar changes it.

use cerbo_core::view::{ResolvedNode, ViewNode};
use cerbo_services::model::page_tree::{Step, TreeNode, TreeRow, move_by};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A view of the person's own.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnView {
    pub uuid: String,
    /// Its nodes as the person sees them ([`outline`]).
    pub nodes: Vec<ViewNode>,
}

#[derive(Clone, Default)]
pub struct Shown(Rc<Inner>);

#[derive(Default)]
struct Inner {
    tree: RefCell<Vec<TreeNode>>,
    rows: RefCell<Vec<TreeRow>>,
    /// The own view that is shown; `None` is the folder tree.
    view: RefCell<Option<OwnView>>,
    dragging: Cell<bool>,
}

impl Shown {
    pub fn set(&self, tree: Vec<TreeNode>, rows: Vec<TreeRow>, view: Option<OwnView>) {
        self.0.tree.replace(tree);
        self.0.rows.replace(rows);
        self.0.view.replace(view);
    }

    pub fn view(&self) -> Option<OwnView> {
        self.0.view.borrow().clone()
    }

    pub fn view_id(&self) -> Option<String> {
        self.0.view.borrow().as_ref().map(|v| v.uuid.clone())
    }

    pub fn in_view(&self) -> bool {
        self.0.view.borrow().is_some()
    }

    pub fn row(&self, key: &str) -> Option<TreeRow> {
        self.0.rows.borrow().iter().find(|r| r.key() == key).cloned()
    }

    pub fn with_rows<T>(&self, f: impl FnOnce(&[TreeRow]) -> T) -> T {
        f(&self.0.rows.borrow())
    }

    pub fn with_tree<T>(&self, f: impl FnOnce(&[TreeNode]) -> T) -> T {
        f(&self.0.tree.borrow())
    }

    pub fn dragging(&self) -> bool {
        self.0.dragging.get()
    }

    pub fn set_dragging(&self, on: bool) {
        self.0.dragging.set(on);
    }

    /// Whether the row has a neighbour on that side to change places with.
    pub fn can_move(&self, row: &TreeRow, step: Step) -> bool {
        let tree = self.0.tree.borrow();
        if !self.in_view() {
            return move_by(&tree, row, step).is_some();
        }
        let Some((&last, parents)) = node_place(row).and_then(|at| at.split_last()) else { return false };
        let level = parents.iter().try_fold(tree.as_slice(), |level, &i| match level.get(i)? {
            TreeNode::Folder(f) => Some(f.children.as_slice()),
            TreeNode::Object(_) => None,
        });
        match step {
            Step::Up => last > 0,
            Step::Down => level.is_some_and(|l| last + 1 < l.len()),
        }
    }
}

/// Where the row's node is stored in the view; `None` for what a query found,
/// and in the folder tree.
pub fn node_place(row: &TreeRow) -> Option<&[usize]> {
    match row {
        TreeRow::Folder(f) => f.in_view.at.as_deref(),
        TreeRow::Object(o) => o.at.as_deref(),
    }
}

/// The key the row of the node at `at` has: a node that moves gets a new one.
pub fn key_of_place(at: &[usize], folder: bool) -> String {
    let path = at.iter().map(usize::to_string).collect::<Vec<_>>().join("/");
    if folder { format!("~{path}/") } else { format!("v:~{path}") }
}

/// What of a view's nodes decides where they stand: all but the text of the
/// queries. A place in the tree the person sees is the same place in the stored
/// nodes only when both have the same outline.
pub fn outline(seen: &[ResolvedNode]) -> Vec<ViewNode> {
    let node = |node: &ResolvedNode| match node {
        ResolvedNode::Folder { name, children } => {
            ViewNode::Folder { name: name.clone(), children: outline(children) }
        }
        ResolvedNode::Query { name, .. } => ViewNode::Query { name: name.clone(), sparql: String::new() },
        ResolvedNode::Page { uuid, .. } | ResolvedNode::Object { uuid, .. } => ViewNode::Object { uuid: uuid.clone() },
    };
    seen.iter().map(node).collect()
}

/// [`outline`] of the stored nodes.
pub fn stored_outline(stored: &[ViewNode]) -> Vec<ViewNode> {
    let node = |node: &ViewNode| match node {
        ViewNode::Folder { name, children } => {
            ViewNode::Folder { name: name.clone(), children: stored_outline(children) }
        }
        ViewNode::Query { name, .. } => ViewNode::Query { name: name.clone(), sparql: String::new() },
        object => object.clone(),
    };
    stored.iter().map(node).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::object::{ObjectEntry, ObjectType};
    use cerbo_core::tree::TreeLayout;
    use cerbo_services::model::page_tree::{build_page_tree, visible_rows};
    use cerbo_services::model::view_tree::build_view_tree;
    use std::collections::HashSet;

    fn page(uuid: &str) -> ResolvedNode {
        ResolvedNode::Page { uuid: uuid.into(), title: uuid.to_uppercase(), missing: false }
    }

    fn of_view(nodes: &[ResolvedNode]) -> (Shown, Vec<TreeRow>) {
        let tree = build_view_tree(nodes);
        let rows = visible_rows(&tree, &HashSet::new());
        let shown = Shown::default();
        shown.set(tree, rows.clone(), Some(OwnView { uuid: "view".into(), nodes: outline(nodes) }));
        (shown, rows)
    }

    #[test]
    fn the_ends_of_a_folder_do_not_move_on() {
        let object = |uuid: &str| ObjectEntry {
            uuid: uuid.into(),
            title: uuid.into(),
            object_type: ObjectType::Note,
            virtual_path: None,
            has_page: true,
            file: None,
        };
        let tree = build_page_tree(&[object("a"), object("b")], &TreeLayout::default(), &[]);
        let rows = visible_rows(&tree, &HashSet::new());
        let shown = Shown::default();
        shown.set(tree, rows.clone(), None);
        assert!(!shown.can_move(&rows[0], Step::Up) && shown.can_move(&rows[0], Step::Down));
        assert!(shown.can_move(&rows[1], Step::Up) && !shown.can_move(&rows[1], Step::Down));
    }

    #[test]
    fn a_node_of_a_view_moves_in_its_folder_and_a_find_never() {
        let query = ResolvedNode::Query { name: "q".into(), children: vec![page("x"), page("y")], total: 2, error: None };
        let folder = ResolvedNode::Folder { name: "f".into(), children: vec![page("a"), page("b")] };
        let (shown, rows) = of_view(&[folder, query]);
        let can = |i: usize| (shown.can_move(&rows[i], Step::Up), shown.can_move(&rows[i], Step::Down));
        assert_eq!(can(0), (false, true), "the folder");
        assert_eq!((can(1), can(2)), ((false, true), (true, false)), "its pages");
        assert_eq!(can(3), (true, false), "the query");
        assert_eq!((can(4), can(5)), ((false, false), (false, false)), "what it found");
    }

    #[test]
    fn the_key_of_a_place_is_the_key_of_its_row() {
        let folder = ResolvedNode::Folder { name: "f".into(), children: vec![page("a")] };
        let (_, rows) = of_view(&[page("p"), folder]);
        assert_eq!(rows[0].key(), key_of_place(&[0], false));
        assert_eq!(rows[1].key(), key_of_place(&[1], true));
        assert_eq!(rows[2].key(), key_of_place(&[1, 0], false));
    }

    #[test]
    fn a_view_changed_elsewhere_is_noticed() {
        let object = |uuid: &str| ViewNode::Object { uuid: uuid.into() };
        let query = |sparql: &str| ViewNode::Query { name: "q".into(), sparql: sparql.into() };
        let found = ResolvedNode::Query { name: "q".into(), children: vec![page("x")], total: 137, error: None };
        let folder = |children| ViewNode::Folder { name: "f".into(), children };
        let seen =
            outline(&[page("a"), ResolvedNode::Folder { name: "f".into(), children: vec![page("b")] }, found]);
        let same = |nodes: &[ViewNode]| stored_outline(nodes) == seen;
        assert!(same(&[object("a"), folder(vec![object("b")]), query("SELECT ?page {}")]));
        assert!(!same(&[folder(vec![object("b")]), object("a"), query("")]));
        assert!(!same(&[object("a"), folder(vec![]), query("")]));
        assert!(!same(&[object("a")]));
    }
}
