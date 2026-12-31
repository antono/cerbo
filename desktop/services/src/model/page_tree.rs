//! The sidebar's folder tree ("All notes"). Folders come from the objects'
//! virtual paths and from the folders pinned in the vault's layout, whose
//! order lists also set the order of each folder's children.

use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_core::tree::{TreeLayout, compare_names};
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeNode {
    Folder(FolderNode),
    Object(ObjectNode),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderNode {
    /// `a/b/c`; in a view a made-up path that no folder of the vault has.
    pub path: String,
    pub name: String,
    pub depth: usize,
    pub pinned: bool,
    /// Rows of objects at or under this folder.
    pub shown: usize,
    /// Objects at or under this folder, also those the filter hides. A folder
    /// can be deleted only when this is 0.
    pub objects: usize,
    pub children: Vec<TreeNode>,
    /// In a view: what is special about the node.
    pub in_view: InView,
}

/// What only the nodes of a view have.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InView {
    /// The indexes that lead from the root to the stored node; `None` when it
    /// is not stored (a query found it), so it cannot be edited.
    pub at: Option<Vec<usize>>,
    /// The node is a query, its children are what it found.
    pub query: bool,
    /// A note after a query's name: its error, or how many of all are shown.
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectNode {
    /// Unique among the rows. The uuid, except in a view, where one object can
    /// stand in several places.
    pub key: String,
    pub uuid: String,
    pub title: String,
    pub object_type: ObjectType,
    /// `false`: it opens in a viewer or another program, not in the editor.
    pub has_page: bool,
    /// The folder it is in; `None` is the top.
    pub folder: Option<String>,
    pub depth: usize,
    /// In a view: no object has this uuid any more.
    pub missing: bool,
    /// In a view: see [`InView::at`].
    pub at: Option<Vec<usize>>,
}

/// A row on the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeRow {
    Folder(FolderRow),
    Object(ObjectNode),
}

/// [`FolderNode`] without its children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderRow {
    pub path: String,
    pub name: String,
    pub depth: usize,
    pub expanded: bool,
    pub has_children: bool,
    pub pinned: bool,
    pub shown: usize,
    pub objects: usize,
    pub in_view: InView,
}

impl TreeNode {
    /// The name this node has in its folder's order list.
    pub fn entry_key(&self) -> String {
        match self {
            Self::Folder(f) => format!("{}/", f.name),
            Self::Object(o) => o.uuid.clone(),
        }
    }

    fn name(&self) -> &str {
        match self {
            Self::Folder(f) => &f.name,
            Self::Object(o) => &o.title,
        }
    }
}

impl TreeRow {
    /// Unique among the rows and the same after the tree was built again.
    pub fn key(&self) -> String {
        match self {
            Self::Folder(f) => format!("{}/", f.path),
            Self::Object(o) => o.key.clone(),
        }
    }

    /// The name this row has in its folder's order list.
    pub fn entry_key(&self) -> String {
        match self {
            Self::Folder(f) => format!("{}/", f.name),
            Self::Object(o) => o.uuid.clone(),
        }
    }

    pub fn depth(&self) -> usize {
        match self {
            Self::Folder(f) => f.depth,
            Self::Object(o) => o.depth,
        }
    }

    /// The folder the row is in; `""` is the top.
    pub fn parent(&self) -> &str {
        match self {
            Self::Folder(f) => parent_path(&f.path),
            Self::Object(o) => o.folder.as_deref().unwrap_or(""),
        }
    }

    pub fn item(&self) -> TreeItem {
        match self {
            Self::Folder(f) => TreeItem::Folder { path: f.path.clone() },
            Self::Object(o) => TreeItem::Object { uuid: o.uuid.clone(), folder: o.folder.clone() },
        }
    }
}

/// `a/b/c` → `a`, `a/b`, `a/b/c`; nothing for the top.
pub fn ancestor_folders(path: Option<&str>) -> Vec<&str> {
    let Some(path) = path.filter(|p| !p.is_empty()) else { return Vec::new() };
    path.match_indices('/').map(|(i, _)| &path[..i]).chain([path]).collect()
}

/// Every folder of the vault, with the ones between and the pinned ones.
pub fn folder_paths(objects: &[ObjectEntry], layout: &TreeLayout) -> Vec<String> {
    let used = objects.iter().filter_map(|o| o.virtual_path.as_deref());
    let paths = used.chain(layout.pinned.iter().map(String::as_str));
    let all: BTreeSet<&str> = paths.flat_map(|p| ancestor_folders(Some(p))).collect();
    let mut all: Vec<String> = all.into_iter().map(str::to_string).collect();
    all.sort_by(|a, b| compare_names(a, b));
    all
}

/// The folder a folder is in; `""` for one at the top.
pub fn parent_path(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn last_segment(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// Whether `path` is `folder` itself or below it.
pub fn is_under(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The tree. Children named in their folder's order list come first, in its
/// order; the rest follow, folders before objects, each by name. Objects of a
/// `hidden` type have no row, and a folder has one only when it is pinned or
/// holds a row.
pub fn build_page_tree(objects: &[ObjectEntry], layout: &TreeLayout, hidden: &[ObjectType]) -> Vec<TreeNode> {
    let mut builder = Builder {
        pinned: layout.pinned.iter().map(String::as_str).collect(),
        folders: HashMap::new(),
        children: HashMap::new(),
    };
    for path in &layout.pinned {
        builder.folder(path);
    }
    for object in objects {
        let folder = object.virtual_path.as_deref().filter(|p| !p.is_empty());
        if hidden.contains(&object.object_type) {
            continue;
        }
        let ancestors = ancestor_folders(folder);
        for path in &ancestors {
            builder.folder(path).shown += 1;
        }
        builder.children.entry(folder.unwrap_or("").to_string()).or_default().push(TreeNode::Object(ObjectNode {
            key: object.uuid.clone(),
            uuid: object.uuid.clone(),
            title: object.title.clone(),
            object_type: object.object_type,
            has_page: object.has_page,
            folder: folder.map(str::to_string),
            depth: ancestors.len(),
            missing: false,
            at: None,
        }));
    }
    for object in objects {
        for path in ancestor_folders(object.virtual_path.as_deref()) {
            if let Some(folder) = builder.folders.get_mut(path) {
                folder.objects += 1;
            }
        }
    }
    builder.finish(layout)
}

struct Builder<'a> {
    pinned: HashSet<&'a str>,
    /// Without their children, which are in `children` until the end.
    folders: HashMap<String, FolderNode>,
    children: HashMap<String, Vec<TreeNode>>,
}

impl Builder<'_> {
    fn folder(&mut self, path: &str) -> &mut FolderNode {
        self.folders.entry(path.to_string()).or_insert_with(|| FolderNode {
            path: path.into(),
            name: last_segment(path).into(),
            depth: path.matches('/').count(),
            pinned: self.pinned.contains(path),
            shown: 0,
            objects: 0,
            children: Vec::new(),
            in_view: InView::default(),
        })
    }

    fn finish(mut self, layout: &TreeLayout) -> Vec<TreeNode> {
        // A pinned folder brings the folders above it.
        let paths: Vec<String> = self.folders.keys().cloned().collect();
        for path in &paths {
            for above in ancestor_folders(Some(path)) {
                self.folder(above);
            }
        }
        // The deepest first, so each folder is complete when it is put away.
        let mut folders: Vec<FolderNode> = self.folders.into_values().collect();
        folders.sort_by(|a, b| b.depth.cmp(&a.depth).then_with(|| a.path.cmp(&b.path)));
        let ready = |path: &str, children: &mut HashMap<String, Vec<TreeNode>>| {
            let mut nodes = children.remove(path).unwrap_or_default();
            sort_children(&mut nodes, layout.order.get(path));
            nodes
        };
        for mut folder in folders {
            folder.children = ready(&folder.path, &mut self.children);
            let parent = parent_path(&folder.path).to_string();
            self.children.entry(parent).or_default().push(TreeNode::Folder(folder));
        }
        ready("", &mut self.children)
    }
}

fn sort_children(nodes: &mut [TreeNode], order: Option<&Vec<String>>) {
    nodes.sort_by(|a, b| match (a, b) {
        (TreeNode::Folder(_), TreeNode::Object(_)) => Ordering::Less,
        (TreeNode::Object(_), TreeNode::Folder(_)) => Ordering::Greater,
        _ => compare_names(a.name(), b.name()).then_with(|| a.entry_key().cmp(&b.entry_key())),
    });
    let Some(order) = order.filter(|o| !o.is_empty()) else { return };
    let mut place: HashMap<&str, usize> = HashMap::new();
    for (i, key) in order.iter().enumerate() {
        place.entry(key).or_insert(i);
    }
    // Stable: what the list does not name keeps its default order.
    nodes.sort_by_key(|n| place.get(n.entry_key().as_str()).copied().unwrap_or(usize::MAX));
}

/// The children of a folder (`""` is the top), or `None` if there is none.
pub fn children_of<'a>(tree: &'a [TreeNode], path: &str) -> Option<&'a [TreeNode]> {
    let mut level = tree;
    for prefix in ancestor_folders(Some(path)) {
        level = level.iter().find_map(|n| match n {
            TreeNode::Folder(f) if f.path == prefix => Some(f.children.as_slice()),
            _ => None,
        })?;
    }
    Some(level)
}

/// The rows on the screen, in order, without what is in collapsed folders.
pub fn visible_rows(tree: &[TreeNode], collapsed: &HashSet<String>) -> Vec<TreeRow> {
    fn walk(nodes: &[TreeNode], collapsed: &HashSet<String>, rows: &mut Vec<TreeRow>) {
        for node in nodes {
            match node {
                TreeNode::Object(o) => rows.push(TreeRow::Object(o.clone())),
                TreeNode::Folder(f) => {
                    let expanded = !collapsed.contains(&f.path);
                    rows.push(TreeRow::Folder(FolderRow {
                        path: f.path.clone(),
                        name: f.name.clone(),
                        depth: f.depth,
                        expanded,
                        has_children: !f.children.is_empty(),
                        pinned: f.pinned,
                        shown: f.shown,
                        objects: f.objects,
                        in_view: f.in_view.clone(),
                    }));
                    if expanded {
                        walk(&f.children, collapsed, rows);
                    }
                }
            }
        }
    }
    let mut rows = Vec::new();
    walk(tree, collapsed, &mut rows);
    rows
}

// ── Collapsed folders ───────────────────────────────────────────────────────

/// Those that still name a folder of the vault, each once.
pub fn prune_collapsed(collapsed: &[String], objects: &[ObjectEntry], layout: &TreeLayout) -> Vec<String> {
    let existing: HashSet<String> = folder_paths(objects, layout).into_iter().collect();
    let mut seen = HashSet::new();
    collapsed.iter().filter(|p| existing.contains(*p) && seen.insert(*p)).cloned().collect()
}

/// Expand every folder on the way to `path`: an object there was opened.
pub fn reveal_path(collapsed: &[String], path: Option<&str>) -> Vec<String> {
    let ancestors = ancestor_folders(path);
    collapsed.iter().filter(|p| !ancestors.contains(&p.as_str())).cloned().collect()
}

/// After the folder `from` was renamed to `to`.
pub fn carry_collapsed(collapsed: &[String], from: &str, to: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for path in collapsed {
        let path = if is_under(path, from) { format!("{to}{}", &path[from.len()..]) } else { path.clone() };
        if !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

// ── Keyboard ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeKey {
    Next,
    Prev,
    Left,
    Right,
    Enter,
    Space,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeKeyAction {
    Focus(usize),
    Collapse(String),
    Expand(String),
    Toggle(String),
    Open(String),
}

/// The row of the folder the row at `index` is in.
pub fn parent_row(rows: &[TreeRow], index: usize) -> Option<usize> {
    let above = rows.get(index)?.depth().checked_sub(1)?;
    rows[..index].iter().rposition(|r| matches!(r, TreeRow::Folder(f) if f.depth == above))
}

/// What a key does on the focused row. Without one, next and previous go to
/// the first and the last row.
pub fn tree_key_action(rows: &[TreeRow], focused: Option<usize>, key: TreeKey) -> Option<TreeKeyAction> {
    let last = rows.len().checked_sub(1)?;
    let row = focused.and_then(|i| rows.get(i));
    match (key, row) {
        (TreeKey::Next, _) => Some(TreeKeyAction::Focus(focused.map_or(0, |i| if i >= last { 0 } else { i + 1 }))),
        (TreeKey::Prev, _) => Some(TreeKeyAction::Focus(focused.map_or(last, |i| i.checked_sub(1).unwrap_or(last)))),
        (TreeKey::Left, Some(TreeRow::Folder(f))) if f.expanded => Some(TreeKeyAction::Collapse(f.path.clone())),
        (TreeKey::Left, Some(_)) => parent_row(rows, focused?).map(TreeKeyAction::Focus),
        (TreeKey::Right, Some(TreeRow::Folder(f))) if !f.expanded => Some(TreeKeyAction::Expand(f.path.clone())),
        (TreeKey::Right, Some(TreeRow::Folder(f))) => {
            let child = focused? + 1;
            rows.get(child).filter(|r| r.depth() > f.depth).map(|_| TreeKeyAction::Focus(child))
        }
        (TreeKey::Enter | TreeKey::Space, Some(TreeRow::Folder(f))) => Some(TreeKeyAction::Toggle(f.path.clone())),
        (TreeKey::Enter, Some(TreeRow::Object(o))) => Some(TreeKeyAction::Open(o.uuid.clone())),
        _ => None,
    }
}

/// What "next" and "previous" step through: the visible objects in tree order
/// that open in the app. `opens_inside` answers for one without a page.
pub fn steppable(rows: &[TreeRow], opens_inside: impl Fn(&str) -> bool) -> Vec<&str> {
    rows.iter()
        .filter_map(|r| match r {
            TreeRow::Object(o) if !o.missing && (o.has_page || opens_inside(&o.uuid)) => Some(o.uuid.as_str()),
            _ => None,
        })
        .collect()
}

// ── Placing rows ────────────────────────────────────────────────────────────

/// What is moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeItem {
    Object { uuid: String, folder: Option<String> },
    Folder { path: String },
}

impl TreeItem {
    fn entry_key(&self) -> String {
        match self {
            Self::Object { uuid, .. } => uuid.clone(),
            Self::Folder { path } => format!("{}/", last_segment(path)),
        }
    }

    fn parent(&self) -> &str {
        match self {
            Self::Object { folder, .. } => folder.as_deref().unwrap_or(""),
            Self::Folder { path } => parent_path(path),
        }
    }
}

/// The calls a placement needs: the move, if any, with `object_move` or
/// `folder_rename`, then `folder_set_order(parent, order)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub moved: Option<Move>,
    /// `""` is the top.
    pub parent: String,
    pub order: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Move {
    Object { uuid: String, to: Option<String> },
    Folder { from: String, to: String },
}

/// Put `item` into `parent` before the child now at `index`; the number of
/// children puts it last. `None` when nothing would change, there is no such
/// folder, or a folder would go into itself.
pub fn placement(tree: &[TreeNode], item: &TreeItem, parent: &str, index: usize) -> Option<Placement> {
    if let TreeItem::Folder { path } = item
        && is_under(parent, path)
    {
        return None;
    }
    let mut order: Vec<String> = children_of(tree, parent)?.iter().map(TreeNode::entry_key).collect();
    let key = item.entry_key();
    let same_parent = item.parent() == parent;
    let mut at = index.min(order.len());
    // Found in the same folder, or in another one that has a folder of this
    // name, which the moved one merges into.
    let from = order.iter().position(|k| *k == key);
    if let Some(from) = from {
        order.remove(from);
        if from < at {
            at -= 1;
        }
    }
    if same_parent && from == Some(at) {
        return None;
    }
    order.insert(at, key);
    let moved = (!same_parent).then(|| match item {
        TreeItem::Object { uuid, .. } => {
            Move::Object { uuid: uuid.clone(), to: (!parent.is_empty()).then(|| parent.to_string()) }
        }
        TreeItem::Folder { path } => {
            let name = last_segment(path);
            let to = if parent.is_empty() { name.to_string() } else { format!("{parent}/{name}") };
            Move::Folder { from: path.clone(), to }
        }
    });
    Some(Placement { moved, parent: parent.to_string(), order })
}

/// Which way a row moves among its siblings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
}

/// Move a row past its neighbour; `None` at the end.
pub fn move_by(tree: &[TreeNode], row: &TreeRow, step: Step) -> Option<Placement> {
    let siblings = children_of(tree, row.parent())?;
    let i = siblings.iter().position(|n| n.entry_key() == row.entry_key())?;
    let to = match step {
        Step::Up => i.checked_sub(1)?,
        Step::Down if i + 1 < siblings.len() => i + 2,
        Step::Down => return None,
    };
    placement(tree, &row.item(), row.parent(), to)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::collections::BTreeMap;

    pub fn page(title: &str, folder: Option<&str>) -> ObjectEntry {
        entry(&title.to_lowercase(), title, folder, ObjectType::Note)
    }

    fn entry(uuid: &str, title: &str, folder: Option<&str>, object_type: ObjectType) -> ObjectEntry {
        ObjectEntry {
            uuid: uuid.into(),
            title: title.into(),
            object_type,
            virtual_path: folder.map(str::to_string),
            has_page: matches!(object_type, ObjectType::Note | ObjectType::Ontology),
            file: None,
        }
    }

    pub fn layout(order: &[(&str, &[&str])], pinned: &[&str]) -> TreeLayout {
        let strings = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        TreeLayout {
            pinned: strings(pinned),
            order: order.iter().map(|(k, v)| (k.to_string(), strings(v))).collect::<BTreeMap<_, _>>(),
        }
    }

    pub fn tree(objects: &[ObjectEntry], layout: &TreeLayout) -> Vec<TreeNode> {
        build_page_tree(objects, layout, &[])
    }

    fn plain(objects: &[ObjectEntry]) -> Vec<TreeNode> {
        tree(objects, &TreeLayout::default())
    }

    pub fn rows(tree: &[TreeNode], collapsed: &[&str]) -> Vec<TreeRow> {
        visible_rows(tree, &collapsed.iter().map(|s| s.to_string()).collect())
    }

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    /// Folders as `name/`, objects by title, two spaces per level.
    fn labels(rows: &[TreeRow]) -> Vec<String> {
        rows.iter()
            .map(|r| match r {
                TreeRow::Folder(f) => format!("{}{}/", "  ".repeat(f.depth), f.name),
                TreeRow::Object(o) => format!("{}{}", "  ".repeat(o.depth), o.title),
            })
            .collect()
    }

    fn vault() -> Vec<ObjectEntry> {
        vec![
            page("Ownership", Some("notes/rust")),
            page("Index", Some("notes")),
            page("Home", None),
            page("Zebra", None),
            page("Book", Some("notebook")),
            page("Async", Some("notes/rust/async")),
        ]
    }

    #[test]
    fn nests_by_path_folders_first_by_name() {
        assert_eq!(
            labels(&rows(&plain(&vault()), &[])),
            [
                "notebook/",
                "  Book",
                "notes/",
                "  rust/",
                "    async/",
                "      Async",
                "    Ownership",
                "  Index",
                "Home",
                "Zebra",
            ]
        );
        assert_eq!(
            labels(&rows(&plain(&[page("b", None), page("A", Some("")), page("c", None)]), &[])),
            ["A", "b", "c"]
        );
        assert_eq!(labels(&rows(&plain(&[page("Deep", Some("a/b/c"))]), &[])), ["a/", "  b/", "    c/", "      Deep"]);
    }

    #[test]
    fn omits_what_is_in_a_collapsed_folder() {
        let tree = plain(&vault());
        let shown = rows(&tree, &["notes"]);
        assert_eq!(labels(&shown), ["notebook/", "  Book", "notes/", "Home", "Zebra"]);
        assert!(matches!(&shown[2], TreeRow::Folder(f) if !f.expanded && f.has_children));
        let shown = labels(&rows(&tree, &["notes/rust"]));
        assert!(shown.contains(&"  rust/".into()) && shown.contains(&"  Index".into()));
        assert!(!shown.contains(&"    Ownership".into()));
    }

    #[test]
    fn folder_helpers() {
        let none = TreeLayout::default();
        assert_eq!(folder_paths(&vault(), &none), ["notebook", "notes", "notes/rust", "notes/rust/async"]);
        assert!(folder_paths(&[page("A", None)], &none).is_empty());
        assert_eq!(ancestor_folders(Some("a/b/c")), ["a", "a/b", "a/b/c"]);
        assert!(ancestor_folders(None).is_empty() && ancestor_folders(Some("")).is_empty());
        assert!(is_under("notes/rust", "notes") && is_under("notes", "notes") && !is_under("notebook", "note"));
    }

    #[test]
    fn collapsed_folders_follow_the_tree() {
        let none = TreeLayout::default();
        let stale = strings(&["notes", "drafts", "notes/rust", "notes"]);
        assert_eq!(prune_collapsed(&stale, &vault(), &none), ["notes", "notes/rust"]);
        assert_eq!(reveal_path(&strings(&["notes", "notes/rust", "notebook"]), Some("notes/rust/async")), ["notebook"]);
        assert_eq!(reveal_path(&strings(&["notes"]), None), ["notes"]);
        let collapsed = strings(&["notes", "notes/rust", "notebook"]);
        assert_eq!(carry_collapsed(&collapsed, "notes", "archive"), ["archive", "archive/rust", "notebook"]);
        assert_eq!(carry_collapsed(&strings(&["notes/rust"]), "notes/rust", "notes/lang/rust"), ["notes/lang/rust"]);
    }

    #[test]
    fn keys_move_the_focus_and_fold() {
        // 0 notebook, 1 Book, 2 notes, 3 rust (collapsed), 4 Index, 5 Home, 6 Zebra
        let rows = rows(&plain(&vault()), &["notes/rust"]);
        let act = |at: usize, key| tree_key_action(&rows, Some(at), key);
        use TreeKey::*;
        use TreeKeyAction::*;
        assert_eq!(act(6, Next), Some(Focus(0)));
        assert_eq!(act(0, Prev), Some(Focus(6)));
        assert_eq!(act(3, Next), Some(Focus(4)));
        assert_eq!(tree_key_action(&rows, None, Next), Some(Focus(0)));
        assert_eq!(tree_key_action(&rows, None, Prev), Some(Focus(6)));
        assert_eq!(tree_key_action(&rows, None, Enter), None);
        assert_eq!(tree_key_action(&[], Some(0), Next), None);

        assert_eq!(act(2, Left), Some(Collapse("notes".into())));
        assert_eq!(act(3, Left), Some(Focus(2)));
        assert_eq!(act(4, Left), Some(Focus(2)));
        assert_eq!(act(5, Left), None);

        assert_eq!(act(3, Right), Some(Expand("notes/rust".into())));
        assert_eq!(act(2, Right), Some(Focus(3)));
        assert_eq!(act(5, Right), None);

        assert_eq!(act(2, Enter), Some(Toggle("notes".into())));
        assert_eq!(act(5, Enter), Some(Open("home".into())));
        assert_eq!(act(5, Space), None);
        assert_eq!(act(3, Space), Some(Toggle("notes/rust".into())));
    }

    #[test]
    fn finds_the_parent_row_across_nested_folders() {
        let all = rows(&plain(&vault()), &[]);
        let i = all.iter().position(|r| r.key() == "async").unwrap();
        assert!(matches!(&all[parent_row(&all, i).unwrap()], TreeRow::Folder(f) if f.path == "notes/rust/async"));
        assert_eq!(parent_row(&all, 0), None);
    }

    #[test]
    fn listed_children_come_first_then_the_rest() {
        let objects = [page("Alpha", Some("notes")), page("Beta", Some("notes")), page("Own", Some("notes/rust"))];
        let ordered = tree(&objects, &layout(&[("notes", &["beta"])], &[]));
        assert_eq!(labels(&rows(&ordered, &[])), ["notes/", "  Beta", "  rust/", "    Own", "  Alpha"]);

        let objects = [page("Home", None), page("Other", None), page("Own", Some("notes"))];
        let stale = layout(&[("", &["gone", "other", "gone/", "other", "home", "notes/"])], &[]);
        assert_eq!(labels(&rows(&tree(&objects, &stale), &[])), ["Other", "Home", "notes/", "  Own"]);
    }

    #[test]
    fn numbered_titles_go_by_value() {
        let objects = [page("Page 10", None), page("page 2", None), page("Page 1", None)];
        assert_eq!(labels(&rows(&plain(&objects), &[])), ["Page 1", "page 2", "Page 10"]);
    }

    #[test]
    fn pinned_folders_show_even_when_empty() {
        let home = [page("Home", None)];
        let pinned = layout(&[], &["projects/2026"]);
        let shown = rows(&tree(&home, &pinned), &[]);
        assert_eq!(labels(&shown), ["projects/", "  2026/", "Home"]);
        assert!(matches!(&shown[0], TreeRow::Folder(f) if !f.pinned));
        assert!(matches!(&shown[1], TreeRow::Folder(f) if f.pinned && !f.has_children));
        assert_eq!(folder_paths(&home, &pinned), ["projects", "projects/2026"]);
        assert_eq!(prune_collapsed(&strings(&["projects", "gone"]), &home, &pinned), ["projects"]);
    }

    /// Every type at its place, and what the filter does.
    fn typed() -> Vec<ObjectEntry> {
        vec![
            entry("p1", "Home", None, ObjectType::Note),
            entry("o1", "Vocab", None, ObjectType::Ontology),
            entry("d1", "Library", Some("data"), ObjectType::Database),
            entry("a1", "map.png", Some("img"), ObjectType::Attachment),
            entry("p2", "Trip", Some("img"), ObjectType::Note),
            entry("a2", "scan.pdf", Some("scans"), ObjectType::Attachment),
        ]
    }

    #[test]
    fn the_filter_hides_rows_and_folders_but_counts_them() {
        let all = rows(&plain(&typed()), &[]);
        assert_eq!(
            labels(&all),
            ["data/", "  Library", "img/", "  map.png", "  Trip", "scans/", "  scan.pdf", "Home", "Vocab"]
        );

        let hidden = [ObjectType::Attachment];
        let filtered = build_page_tree(&typed(), &TreeLayout::default(), &hidden);
        let shown = rows(&filtered, &[]);
        assert_eq!(labels(&shown), ["data/", "  Library", "img/", "  Trip", "Home", "Vocab"]);
        assert!(matches!(&shown[2], TreeRow::Folder(f) if (f.shown, f.objects) == (1, 2)));

        let pinned = build_page_tree(&typed(), &layout(&[], &["scans"]), &hidden);
        let shown = rows(&pinned, &[]);
        assert!(shown.iter().any(
            |r| matches!(r, TreeRow::Folder(f) if f.path == "scans" && (f.shown, f.objects) == (0, 1) && !f.has_children)
        ));
    }

    #[test]
    fn steps_through_what_opens_in_the_app() {
        let mut all = rows(&plain(&typed()), &[]);
        assert_eq!(steppable(&all, |_| false), ["p2", "p1", "o1"]);
        assert_eq!(steppable(&all, |uuid| ["d1", "a1"].contains(&uuid)), ["d1", "a1", "p2", "p1", "o1"]);
        for row in &mut all {
            if let TreeRow::Object(o) = row {
                o.missing = o.uuid == "p2";
            }
        }
        assert_eq!(steppable(&all, |_| true), ["d1", "a1", "a2", "p1", "o1"]);
    }

    fn object(uuid: &str, folder: Option<&str>) -> TreeItem {
        TreeItem::Object { uuid: uuid.into(), folder: folder.map(str::to_string) }
    }

    fn folder(path: &str) -> TreeItem {
        TreeItem::Folder { path: path.into() }
    }

    fn to_place() -> Vec<TreeNode> {
        let objects = [
            page("Alpha", None),
            page("Beta", None),
            page("Gamma", None),
            page("Own", Some("notes")),
            page("Deep", Some("notes/rust")),
        ];
        tree(&objects, &layout(&[], &["archive"]))
    }

    #[test]
    fn reorders_within_a_folder_without_a_move() {
        let tree = to_place();
        let up = placement(&tree, &object("gamma", None), "", 2).unwrap();
        assert_eq!(up.moved, None);
        assert_eq!(up.order, ["archive/", "notes/", "gamma", "alpha", "beta"]);
        let down = placement(&tree, &object("alpha", None), "", 4).unwrap();
        assert_eq!(down.order, ["archive/", "notes/", "beta", "alpha", "gamma"]);
        assert_eq!(placement(&tree, &object("alpha", None), "", 2), None);
        assert_eq!(placement(&tree, &object("alpha", None), "", 3), None);
        assert_eq!(placement(&tree, &object("alpha", None), "gone", 0), None);
    }

    #[test]
    fn moves_an_object_to_another_folder_and_to_the_top() {
        let tree = to_place();
        let into = placement(&tree, &object("alpha", None), "notes", 2).unwrap();
        assert_eq!(into.moved, Some(Move::Object { uuid: "alpha".into(), to: Some("notes".into()) }));
        assert_eq!((into.parent.as_str(), into.order), ("notes", strings(&["rust/", "own", "alpha"])));
        let out = placement(&tree, &object("own", Some("notes")), "", 0).unwrap();
        assert_eq!(out.moved, Some(Move::Object { uuid: "own".into(), to: None }));
        assert_eq!(out.order[0], "own");
    }

    #[test]
    fn moves_a_folder_by_renaming_it_but_never_into_itself() {
        let tree = to_place();
        let moved = placement(&tree, &folder("notes/rust"), "archive", 0).unwrap();
        assert_eq!(moved.moved, Some(Move::Folder { from: "notes/rust".into(), to: "archive/rust".into() }));
        assert_eq!(moved.order, ["rust/"]);
        assert_eq!(placement(&tree, &folder("notes"), "notes", 0), None);
        assert_eq!(placement(&tree, &folder("notes"), "notes/rust", 0), None);
        let alike = plain(&[page("A", Some("notes")), page("B", Some("notebook"))]);
        let moved = placement(&alike, &folder("notes"), "notebook", 0).unwrap().moved;
        assert_eq!(moved, Some(Move::Folder { from: "notes".into(), to: "notebook/notes".into() }));
    }

    #[test]
    fn a_row_moves_past_its_neighbour_and_stops_at_the_ends() {
        let tree = to_place();
        let rows = rows(&tree, &[]);
        let row = |key: &str| rows.iter().find(|r| r.key() == key).unwrap();
        let order = |key, step| move_by(&tree, row(key), step).map(|p| p.order);
        assert_eq!(order("beta", Step::Up), Some(strings(&["archive/", "notes/", "beta", "alpha", "gamma"])));
        assert_eq!(order("beta", Step::Down), Some(strings(&["archive/", "notes/", "alpha", "gamma", "beta"])));
        assert_eq!(order("archive/", Step::Up), None);
        assert_eq!(order("gamma", Step::Down), None);
        assert_eq!(row("gamma").item(), object("gamma", None));
    }
}
