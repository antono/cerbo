//! The tree of the sidebar as data: which rows there are and in which order,
//! what a key does on a row, and where a moved row goes. Nothing here draws
//! or reads a file.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_core::tree::{TreeLayout, compare_names};

/// Where a stored node of a view sits: the indexes from the root.
pub type NodePath = Vec<usize>;

/// What one row stands for.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The path of a folder, the uuid of an object, the place in a view.
    pub id: String,
    pub name: String,
    pub depth: usize,
    pub what: What,
    /// In a view: the stored node. Rows a query found have none.
    pub at: Option<NodePath>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Folder {
        /// All objects in it, those the filter hides too.
        objects: usize,
    },
    Query(Option<Info>),
    Object {
        uuid: String,
        kind: ObjectType,
        has_page: bool,
        missing: bool,
        /// Its folder in the vault; empty at the root and in views.
        folder: String,
    },
}

/// The note after the name of a query.
#[derive(Clone, Debug, PartialEq)]
pub enum Info {
    Error(String),
    Shown(usize, usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub item: Item,
    pub children: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub item: Item,
    pub expanded: bool,
    pub has_children: bool,
}

impl Item {
    /// The key of its element. A slash would make it a path of elements.
    pub fn key(&self) -> String {
        match self.what {
            What::Object { .. } => self.id.replace('/', "\u{1f}"),
            _ => folder_key(&self.id),
        }
    }

    pub fn is_object(&self) -> bool {
        matches!(self.what, What::Object { .. })
    }

    pub fn is_folder(&self) -> bool {
        matches!(self.what, What::Folder { .. })
    }

    pub fn uuid(&self) -> Option<&str> {
        match &self.what {
            What::Object { uuid, .. } => Some(uuid),
            _ => None,
        }
    }

    /// The name of the row in the order list of its folder.
    pub fn entry(&self) -> String {
        match &self.what {
            What::Object { uuid, .. } => uuid.clone(),
            _ => format!("{}/", self.name),
        }
    }

    /// The folder the row is in; empty at the root.
    pub fn parent(&self) -> &str {
        match &self.what {
            What::Object { folder, .. } => folder,
            _ => parent_path(&self.id),
        }
    }
}

pub fn folder_key(path: &str) -> String {
    format!("folder:{}", path.replace('/', "\u{1f}"))
}

pub fn parent_path(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

/// `a/b/c` is in `a`, `a/b` and itself.
pub fn ancestors(path: &str) -> Vec<String> {
    let ends = path.match_indices('/').map(|(i, _)| i);
    ends.chain((!path.is_empty()).then_some(path.len()))
        .map(|end| path[..end].to_owned())
        .collect()
}

pub fn is_under(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Every folder of the vault, the empty pinned ones too.
pub fn folder_paths<'a>(
    objects: impl Iterator<Item = &'a ObjectEntry>,
    layout: &TreeLayout,
) -> Vec<String> {
    let paths = objects.filter_map(|o| o.virtual_path.as_deref());
    let all: BTreeSet<String> = paths
        .chain(layout.pinned.iter().map(String::as_str))
        .flat_map(ancestors)
        .collect();
    let mut all: Vec<String> = all.into_iter().collect();
    all.sort_by(|a, b| compare_names(a, b));
    all
}

/// The folders and objects of the vault: what the order list of a folder
/// names comes first, then its folders, then its objects, both by name.
/// Types in `hidden` get no row, and a folder only when it is pinned or holds
/// a shown row.
pub fn vault_tree<'a>(
    objects: impl Iterator<Item = &'a ObjectEntry> + Clone,
    layout: &TreeLayout,
    hidden: &HashSet<String>,
) -> Vec<Node> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut folders: BTreeSet<String> = layout.pinned.iter().flat_map(|p| ancestors(p)).collect();
    let mut inside: BTreeMap<&str, Vec<&ObjectEntry>> = BTreeMap::new();
    for object in objects {
        let path = object.virtual_path.as_deref().unwrap_or("");
        for folder in ancestors(path) {
            *counts.entry(folder).or_default() += 1;
        }
        if !hidden.contains(object.object_type.as_str()) {
            folders.extend(ancestors(path));
            inside.entry(path).or_default().push(object);
        }
    }
    let mut below: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for folder in &folders {
        below.entry(parent_path(folder)).or_default().push(folder);
    }
    level("", 0, &counts, &below, &inside, layout)
}

fn level(
    parent: &str,
    depth: usize,
    counts: &BTreeMap<String, usize>,
    below: &BTreeMap<&str, Vec<&str>>,
    inside: &BTreeMap<&str, Vec<&ObjectEntry>>,
    layout: &TreeLayout,
) -> Vec<Node> {
    let mut nodes: Vec<Node> = Vec::new();
    for path in below.get(parent).into_iter().flatten() {
        let item = Item {
            id: (*path).to_owned(),
            name: path.rsplit('/').next().unwrap_or_default().to_owned(),
            depth,
            what: What::Folder {
                objects: counts.get(*path).copied().unwrap_or(0),
            },
            at: None,
        };
        let children = level(path, depth + 1, counts, below, inside, layout);
        nodes.push(Node { item, children });
    }
    for object in inside.get(parent).into_iter().flatten() {
        let item = Item {
            id: object.uuid.clone(),
            name: object.title.clone(),
            depth,
            what: What::Object {
                uuid: object.uuid.clone(),
                kind: object.object_type,
                has_page: object.has_page,
                missing: false,
                folder: parent.to_owned(),
            },
            at: None,
        };
        nodes.push(Node {
            item,
            children: Vec::new(),
        });
    }
    let place: BTreeMap<&str, usize> = layout
        .order
        .get(parent)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .enumerate()
        .rev()
        .map(|(i, entry)| (entry.as_str(), i))
        .collect();
    let mut nodes: Vec<(usize, Node)> = nodes
        .into_iter()
        .map(|n| {
            let at = place.get(n.item.entry().as_str()).copied();
            (at.unwrap_or(usize::MAX), n)
        })
        .collect();
    nodes.sort_by(|(i, a), (j, b)| i.cmp(j).then_with(|| by_name(&a.item, &b.item)));
    nodes.into_iter().map(|(_, n)| n).collect()
}

fn by_name(a: &Item, b: &Item) -> Ordering {
    a.is_object()
        .cmp(&b.is_object())
        .then_with(|| compare_names(&a.name, &b.name))
        .then_with(|| a.id.cmp(&b.id))
}

/// The rows on screen: everything but what is in a closed folder.
pub fn visible(nodes: &[Node], closed: &HashSet<String>) -> Vec<Row> {
    fn walk(nodes: &[Node], closed: &HashSet<String>, rows: &mut Vec<Row>) {
        for node in nodes {
            let expanded = !node.item.is_object() && !closed.contains(&node.item.id);
            rows.push(Row {
                item: node.item.clone(),
                expanded,
                has_children: !node.children.is_empty(),
            });
            if expanded {
                walk(&node.children, closed, rows);
            }
        }
    }
    let mut rows = Vec::new();
    walk(nodes, closed, &mut rows);
    rows
}

/// The closed folders after `from` became `to`.
pub fn carry_closed(closed: &HashSet<String>, from: &str, to: &str) -> HashSet<String> {
    let moved = |p: &String| match p.strip_prefix(from) {
        Some(rest) if is_under(p, from) => format!("{to}{rest}"),
        _ => p.clone(),
    };
    closed.iter().map(moved).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Next,
    Previous,
    Left,
    Right,
    Enter,
    Space,
}

#[derive(Debug, PartialEq)]
pub enum Step {
    Focus(usize),
    /// Open or close the folder.
    Fold(usize, bool),
    Open(usize),
}

/// What `key` does with the focus on the row `at`, or on none.
pub fn step(rows: &[Row], at: Option<usize>, key: Key) -> Option<Step> {
    let last = rows.len().checked_sub(1)?;
    let at = at.filter(|i| *i <= last);
    match key {
        Key::Next => return Some(Step::Focus(at.map_or(0, |i| (i + 1) % rows.len()))),
        Key::Previous => {
            return Some(Step::Focus(
                at.map_or(last, |i| i.checked_sub(1).unwrap_or(last)),
            ));
        }
        _ => {}
    }
    let at = at?;
    let row = &rows[at];
    let folder = !row.item.is_object();
    match key {
        Key::Left if row.expanded => Some(Step::Fold(at, false)),
        Key::Left => {
            let above = row.item.depth.checked_sub(1)?;
            let parent = rows[..at].iter().rposition(|r| r.item.depth == above)?;
            Some(Step::Focus(parent))
        }
        Key::Right if !folder => None,
        Key::Right if !row.expanded => Some(Step::Fold(at, true)),
        Key::Right => row.has_children.then_some(Step::Focus(at + 1)),
        Key::Enter if !folder => Some(Step::Open(at)),
        Key::Enter | Key::Space if folder => Some(Step::Fold(at, !row.expanded)),
        _ => None,
    }
}

/// What the keys for the next and the previous page go through: each object
/// on screen that Cerbo shows itself, once.
pub fn steppable(rows: &[Row], opens_inside: impl Fn(&str) -> bool) -> Vec<String> {
    let mut seen = HashSet::new();
    rows.iter()
        .filter_map(|r| match &r.item.what {
            What::Object {
                uuid,
                has_page,
                missing: false,
                ..
            } if *has_page || opens_inside(uuid) => Some(uuid.clone()),
            _ => None,
        })
        .filter(|uuid| seen.insert(uuid.clone()))
        .collect()
}

/// The place after (or before) `open` among `steps`, round the end.
pub fn neighbour(steps: &[String], open: Option<&str>, forward: bool) -> Option<String> {
    let last = steps.len().checked_sub(1)?;
    let at = open.and_then(|o| steps.iter().position(|s| s == o));
    let to = match (at, forward) {
        (Some(i), true) => (i + 1) % steps.len(),
        (Some(i), false) => i.checked_sub(1).unwrap_or(last),
        (None, true) => 0,
        (None, false) => last,
    };
    Some(steps[to].clone())
}

/// A move of a row: to another folder if it leaves its own, then the new
/// order of the folder it is in.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub to: Option<Move>,
    pub parent: String,
    pub order: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Move {
    Object { uuid: String, to: Option<String> },
    Folder { from: String, to: String },
}

pub fn children_of<'a>(nodes: &'a [Node], folder: &str) -> Option<&'a [Node]> {
    ancestors(folder).iter().try_fold(nodes, |level, path| {
        let found = level
            .iter()
            .find(|n| !n.item.is_object() && n.item.id == *path);
        found.map(|n| n.children.as_slice())
    })
}

/// Put `item` into `parent` before the child now at `index`. None when that
/// changes nothing or puts a folder into itself.
pub fn placement(nodes: &[Node], item: &Item, parent: &str, index: usize) -> Option<Placement> {
    if !item.is_object() && is_under(parent, &item.id) {
        return None;
    }
    let mut order: Vec<String> = children_of(nodes, parent)?
        .iter()
        .map(|n| n.item.entry())
        .collect();
    let entry = item.entry();
    let stays = item.parent() == parent;
    let mut at = index.min(order.len());
    // A moved folder can also meet one of its name, and joins it.
    let from = order.iter().position(|e| *e == entry);
    if let Some(from) = from {
        order.remove(from);
        at -= usize::from(from < at);
    }
    if stays && from == Some(at) {
        return None;
    }
    order.insert(at, entry);
    let to = (!stays).then(|| match &item.what {
        What::Object { uuid, .. } => Move::Object {
            uuid: uuid.clone(),
            to: (!parent.is_empty()).then(|| parent.to_owned()),
        },
        _ => Move::Folder {
            from: item.id.clone(),
            to: join(parent, &item.name),
        },
    });
    Some(Placement {
        to,
        parent: parent.to_owned(),
        order,
    })
}

/// The new order of a folder with the entries the filter hides: each stays
/// behind the one it was behind. `before` is the old order with all of them.
pub fn with_hidden(order: Vec<String>, before: &[Node], moved: &str) -> Vec<String> {
    let before = before.iter().map(|n| n.item.entry());
    with_missing(order, before.filter(|e| e != moved))
}

/// The new `order` of a folder whose stored order another program changed
/// meanwhile to `stored`: that stays, and only `moved` goes to its new place.
pub fn onto_stored(mut stored: Vec<String>, order: Vec<String>, moved: &str) -> Vec<String> {
    stored.retain(|e| e != moved);
    with_missing(stored, order.into_iter())
}

/// `order` with those of `all` it lacks, each behind the one before it in `all`.
fn with_missing(mut order: Vec<String>, all: impl Iterator<Item = String>) -> Vec<String> {
    let mut last: Option<String> = None;
    for entry in all {
        if !order.contains(&entry) {
            let at = last.and_then(|l| order.iter().position(|e| *e == l));
            order.insert(at.map_or(0, |i| i + 1), entry.clone());
        }
        last = Some(entry);
    }
    order
}

pub fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

/// One place up or down among the rows of its folder.
pub fn nudge(nodes: &[Node], item: &Item, down: bool) -> Option<Placement> {
    let siblings = children_of(nodes, item.parent())?;
    let at = siblings.iter().position(|n| n.item.id == item.id)?;
    let index = if down { at + 2 } else { at.checked_sub(1)? };
    (index <= siblings.len()).then(|| placement(nodes, item, item.parent(), index))?
}

/// The part of a row the pointer is over while something is dragged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zone {
    Before,
    After,
    First,
    Last,
}

/// `part` is how far down the row the pointer is, from 0 to 1.
pub fn zone(row: &Row, part: f32) -> Zone {
    if !row.item.is_folder() {
        return if part < 0.5 {
            Zone::Before
        } else {
            Zone::After
        };
    }
    match part {
        p if p < 0.25 => Zone::Before,
        p if p <= 0.75 => Zone::Last,
        _ if row.expanded && row.has_children => Zone::First,
        _ => Zone::After,
    }
}

/// Where `item` goes when it is dropped on a row.
pub fn dropped(nodes: &[Node], item: &Item, on: &Item, zone: Zone) -> Option<Placement> {
    if item.is_folder() && on.is_folder() && is_under(&on.id, &item.id) {
        return None;
    }
    match zone {
        Zone::First if on.is_folder() => placement(nodes, item, &on.id, 0),
        Zone::Last if on.is_folder() => placement(nodes, item, &on.id, usize::MAX),
        Zone::First | Zone::Last => None,
        Zone::Before | Zone::After => {
            let siblings = children_of(nodes, on.parent())?;
            let at = siblings.iter().position(|n| n.item.id == on.id)?;
            let index = at + usize::from(zone == Zone::After);
            placement(nodes, item, on.parent(), index)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(uuid: &str, title: &str, folder: &str) -> ObjectEntry {
        object(uuid, title, folder, ObjectType::Note)
    }

    fn object(uuid: &str, title: &str, folder: &str, kind: ObjectType) -> ObjectEntry {
        ObjectEntry {
            uuid: uuid.into(),
            title: title.into(),
            object_type: kind,
            virtual_path: (!folder.is_empty()).then(|| folder.into()),
            has_page: kind == ObjectType::Note,
            file: None,
        }
    }

    fn layout(pinned: &[&str], order: &[(&str, &[&str])]) -> TreeLayout {
        let list = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect();
        TreeLayout {
            pinned: list(pinned),
            order: order
                .iter()
                .map(|(p, l)| ((*p).to_owned(), list(l)))
                .collect(),
        }
    }

    fn set(of: &[&str]) -> HashSet<String> {
        of.iter().map(|s| (*s).to_owned()).collect()
    }

    fn tree(objects: &[ObjectEntry], layout: &TreeLayout, hidden: &[&str]) -> Vec<Node> {
        vault_tree(objects.iter(), layout, &set(hidden))
    }

    /// The rows as `name` with two spaces per level.
    fn drawn(nodes: &[Node], closed: &[&str]) -> Vec<String> {
        let rows = visible(nodes, &set(closed));
        let line = |r: &Row| format!("{}{}", "  ".repeat(r.item.depth), r.item.name);
        rows.iter().map(line).collect()
    }

    fn sample() -> Vec<ObjectEntry> {
        vec![
            note("u10", "Page 10", ""),
            note("u2", "Page 2", ""),
            note("a1", "Alpha", "tech/rust"),
            note("b1", "beta", "tech"),
            note("z1", "Zed", "art"),
        ]
    }

    #[test]
    fn folders_come_before_objects_and_numbers_count() {
        let t = tree(&sample(), &layout(&[], &[]), &[]);
        let wanted = [
            "art",
            "  Zed",
            "tech",
            "  rust",
            "    Alpha",
            "  beta",
            "Page 2",
            "Page 10",
        ];
        assert_eq!(drawn(&t, &[]), wanted);
        assert_eq!(
            drawn(&t, &["tech", "art"]),
            ["art", "tech", "Page 2", "Page 10"]
        );
    }

    #[test]
    fn the_order_list_comes_first_and_the_rest_follows() {
        let l = layout(
            &["empty"],
            &[("", &["u10", "tech/", "gone"]), ("tech", &["b1"])],
        );
        let t = tree(&sample(), &l, &[]);
        let wanted = [
            "Page 10", "tech", "  beta", "  rust", "art", "empty", "Page 2",
        ];
        assert_eq!(drawn(&t, &["art", "tech/rust"]), wanted);
    }

    #[test]
    fn equal_names_are_ordered_by_uuid() {
        let t = tree(
            &[note("b", "Same", ""), note("a", "Same", "")],
            &layout(&[], &[]),
            &[],
        );
        assert_eq!([&t[0].item.id, &t[1].item.id], ["a", "b"]);
    }

    #[test]
    fn a_folder_with_only_hidden_objects_has_no_row_but_counts_them() {
        let mut objects = sample();
        objects.push(object("f1", "map.png", "files", ObjectType::Attachment));
        objects.push(object("f2", "x.png", "art", ObjectType::Attachment));
        let t = tree(&objects, &layout(&[], &[]), &["Attachment"]);
        assert!(!drawn(&t, &[]).contains(&"files".to_owned()));
        assert_eq!(t[0].item.what, What::Folder { objects: 2 });
        let t = tree(&objects, &layout(&["files"], &[]), &["Attachment"]);
        assert!(drawn(&t, &[]).contains(&"files".to_owned()));
    }

    #[test]
    fn keys_go_round_the_ends_and_through_folders() {
        let t = tree(&sample(), &layout(&[], &[]), &[]);
        // art / Zed / tech / beta (rust is closed) ...
        let rows = visible(&t, &set(&["tech/rust"]));
        let names: Vec<&str> = rows.iter().map(|r| r.item.name.as_str()).collect();
        assert_eq!(
            names,
            ["art", "Zed", "tech", "rust", "beta", "Page 2", "Page 10"]
        );
        let at = |i, key| step(&rows, Some(i), key);
        assert_eq!(step(&rows, None, Key::Next), Some(Step::Focus(0)));
        assert_eq!(step(&rows, None, Key::Previous), Some(Step::Focus(6)));
        assert_eq!(at(6, Key::Next), Some(Step::Focus(0)));
        assert_eq!(at(0, Key::Previous), Some(Step::Focus(6)));
        assert_eq!(at(0, Key::Left), Some(Step::Fold(0, false)));
        assert_eq!(at(3, Key::Left), Some(Step::Focus(2)));
        assert_eq!(at(4, Key::Left), Some(Step::Focus(2)));
        assert_eq!(at(5, Key::Left), None);
        assert_eq!(at(3, Key::Right), Some(Step::Fold(3, true)));
        assert_eq!(at(2, Key::Right), Some(Step::Focus(3)));
        assert_eq!(at(5, Key::Right), None);
        assert_eq!(at(5, Key::Enter), Some(Step::Open(5)));
        assert_eq!(at(3, Key::Enter), Some(Step::Fold(3, true)));
        assert_eq!(at(2, Key::Space), Some(Step::Fold(2, false)));
        assert_eq!(at(5, Key::Space), None);
        assert_eq!(step(&[], None, Key::Next), None);
    }

    #[test]
    fn a_step_skips_what_opens_in_another_program() {
        let mut objects = sample();
        objects.push(object("f1", "a.zip", "", ObjectType::Attachment));
        objects.push(object("f2", "b.png", "", ObjectType::Attachment));
        let t = tree(&objects, &layout(&[], &[]), &[]);
        let rows = visible(&t, &set(&["tech"]));
        let steps = steppable(&rows, |uuid| uuid == "f2");
        assert_eq!(steps, ["z1", "f2", "u2", "u10"]);
        let to = |open, forward| neighbour(&steps, open, forward).unwrap();
        assert_eq!(to(Some("u10"), true), "z1");
        assert_eq!(to(Some("z1"), false), "u10");
        assert_eq!(to(None, true), "z1");
        assert_eq!(to(None, false), "u10");
        assert_eq!(neighbour(&[], None, true), None);
    }

    fn find(nodes: &[Node], id: &str) -> Item {
        let rows = visible(nodes, &HashSet::new());
        rows.into_iter().find(|r| r.item.id == id).unwrap().item
    }

    #[test]
    fn a_row_moves_within_its_folder_and_to_others() {
        let t = tree(&sample(), &layout(&[], &[]), &[]);
        let down = nudge(&t, &find(&t, "u2"), true).unwrap();
        assert_eq!(down.to, None);
        assert_eq!(down.order, ["art/", "tech/", "u10", "u2"]);
        let up = nudge(&t, &find(&t, "u2"), false).unwrap();
        assert_eq!(up.order, ["art/", "u2", "tech/", "u10"]);
        assert_eq!(nudge(&t, &find(&t, "art"), false), None);
        assert_eq!(nudge(&t, &find(&t, "u10"), true), None);

        let to = placement(&t, &find(&t, "u2"), "tech", 1).unwrap();
        assert_eq!(to.order, ["rust/", "u2", "b1"]);
        let moved = Move::Object {
            uuid: "u2".into(),
            to: Some("tech".into()),
        };
        assert_eq!(to.to, Some(moved));
        let out = placement(&t, &find(&t, "tech/rust"), "", 0).unwrap();
        let moved = Move::Folder {
            from: "tech/rust".into(),
            to: "rust".into(),
        };
        assert_eq!(out.to, Some(moved));
        assert_eq!(placement(&t, &find(&t, "tech"), "tech/rust", 0), None);
        assert_eq!(placement(&t, &find(&t, "u2"), "nowhere", 0), None);
    }

    #[test]
    fn hidden_entries_stay_behind_the_ones_they_were_behind() {
        let mut objects = sample();
        objects.push(object("f1", "Page 3.png", "", ObjectType::Attachment));
        let all = tree(&objects, &layout(&[], &[]), &[]);
        let shown = tree(&objects, &layout(&[], &[]), &["Attachment"]);
        let up = nudge(&shown, &find(&shown, "u10"), false).unwrap();
        assert_eq!(up.order, ["art/", "tech/", "u10", "u2"]);
        let whole = with_hidden(up.order, &all, "u10");
        assert_eq!(whole, ["art/", "tech/", "u10", "u2", "f1"]);
    }

    #[test]
    fn a_drop_depends_on_the_part_of_the_row() {
        let t = tree(&sample(), &layout(&[], &[]), &[]);
        let rows = visible(&t, &set(&["art"]));
        let row = |id: &str| rows.iter().find(|r| r.item.id == id).unwrap();
        assert_eq!(zone(row("u2"), 0.4), Zone::Before);
        assert_eq!(zone(row("u2"), 0.6), Zone::After);
        assert_eq!(zone(row("tech"), 0.1), Zone::Before);
        assert_eq!(zone(row("tech"), 0.5), Zone::Last);
        assert_eq!(zone(row("tech"), 0.9), Zone::First);
        assert_eq!(zone(row("art"), 0.9), Zone::After);

        let on =
            |item: &str, target: &str, zone| dropped(&t, &find(&t, item), &find(&t, target), zone);
        assert_eq!(
            on("u2", "tech", Zone::Last).unwrap().order,
            ["rust/", "b1", "u2"]
        );
        assert_eq!(
            on("u2", "tech", Zone::First).unwrap().order,
            ["u2", "rust/", "b1"]
        );
        assert_eq!(on("u10", "u2", Zone::After), None);
        assert_eq!(on("u10", "u10", Zone::Before), None);
        assert_eq!(on("tech", "tech/rust", Zone::Last), None);
        assert_eq!(on("tech", "a1", Zone::Before), None);
        assert_eq!(
            on("u10", "art", Zone::Before).unwrap().order,
            ["u10", "art/", "tech/", "u2"]
        );
    }

    #[test]
    fn closed_folders_follow_a_rename() {
        let closed = carry_closed(&set(&["a", "a/b", "ab", "c"]), "a", "x/y");
        assert_eq!(closed, set(&["x/y", "x/y/b", "ab", "c"]));
    }

    #[test]
    fn all_folders_are_known_with_those_between() {
        let paths = folder_paths(sample().iter(), &layout(&["x/y"], &[]));
        assert_eq!(paths, ["art", "tech", "tech/rust", "x", "x/y"]);
        assert_eq!(ancestors("a/b/c"), ["a", "a/b", "a/b/c"]);
        assert!(ancestors("").is_empty());
        assert!(is_under("a/b", "a") && is_under("a", "a") && !is_under("ab", "a"));
    }
}
