//! Where a row dragged over the folder tree lands.

use super::page_tree::{Placement, TreeItem, TreeNode, TreeRow, children_of, is_under, placement};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropZone {
    Before,
    After,
    InsideFirst,
    InsideLast,
}

/// The zone at height `y` of a row that spans `top` to `top + height`. A folder
/// takes a drop inside; an object and a view's query only next to them.
pub fn drop_zone(row: &TreeRow, top: f64, height: f64, y: f64) -> DropZone {
    let at = if height > 0.0 { (y - top) / height } else { 0.5 };
    match row {
        TreeRow::Folder(f) if !f.in_view.query => match at {
            _ if at < 0.25 => DropZone::Before,
            _ if at <= 0.75 => DropZone::InsideLast,
            // Below the row of an open folder is above its first child.
            _ if f.expanded && f.has_children => DropZone::InsideFirst,
            _ => DropZone::After,
        },
        _ if at < 0.5 => DropZone::Before,
        _ => DropZone::After,
    }
}

/// `None` when the drop is refused or changes nothing.
pub fn drop_placement(tree: &[TreeNode], item: &TreeItem, target: &TreeRow, zone: DropZone) -> Option<Placement> {
    if let (TreeItem::Folder { path }, TreeRow::Folder(over)) = (item, target)
        && is_under(&over.path, path)
    {
        return None;
    }
    if matches!(zone, DropZone::InsideFirst | DropZone::InsideLast) {
        let TreeRow::Folder(folder) = target else { return None };
        let last = children_of(tree, &folder.path)?.len();
        return placement(tree, item, &folder.path, if zone == DropZone::InsideFirst { 0 } else { last });
    }
    let siblings = children_of(tree, target.parent())?;
    let at = siblings.iter().position(|n| n.entry_key() == target.entry_key())?;
    placement(tree, item, target.parent(), if zone == DropZone::Before { at } else { at + 1 })
}

/// A drop below the tree: last at the top level.
pub fn drop_at_root(tree: &[TreeNode], item: &TreeItem) -> Option<Placement> {
    placement(tree, item, "", tree.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::page_tree::Move;
    use crate::model::page_tree::tests::{layout, page, rows, tree};

    fn fixture() -> (Vec<TreeNode>, Vec<TreeRow>) {
        let objects =
            [page("Alpha", None), page("Beta", None), page("Own", Some("notes")), page("Deep", Some("notes/rust"))];
        let tree = tree(&objects, &layout(&[], &["archive"]));
        let rows = rows(&tree, &[]);
        (tree, rows)
    }

    fn row<'a>(rows: &'a [TreeRow], key: &str) -> &'a TreeRow {
        rows.iter().find(|r| r.key() == key).unwrap()
    }

    #[test]
    fn a_row_has_two_or_three_zones() {
        let (_, rows) = fixture();
        // A row of 20 px from y = 100.
        let at = |r: &TreeRow, y| drop_zone(r, 100.0, 20.0, y);
        let alpha = row(&rows, "alpha");
        assert_eq!([101.0, 109.0].map(|y| at(alpha, y)), [DropZone::Before; 2]);
        assert_eq!([111.0, 119.0].map(|y| at(alpha, y)), [DropZone::After; 2]);
        let empty = row(&rows, "archive/");
        assert_eq!(
            [103.0, 110.0, 117.0].map(|y| at(empty, y)),
            [DropZone::Before, DropZone::InsideLast, DropZone::After]
        );
        let open = row(&rows, "notes/");
        assert_eq!(at(open, 117.0), DropZone::InsideFirst);
        let TreeRow::Folder(mut notes) = open.clone() else { panic!("a folder") };
        notes.expanded = false;
        assert_eq!(at(&TreeRow::Folder(notes.clone()), 117.0), DropZone::After);
        notes.in_view.query = true;
        let query = TreeRow::Folder(notes);
        assert_eq!([102.0, 109.0, 118.0].map(|y| at(&query, y)), [DropZone::Before, DropZone::Before, DropZone::After]);
    }

    #[test]
    fn a_drop_places_an_object() {
        let (tree, rows) = fixture();
        let alpha = row(&rows, "alpha").item();
        let order = |key, zone| drop_placement(&tree, &alpha, row(&rows, key), zone).map(|p| p.order);
        let after = drop_placement(&tree, &alpha, row(&rows, "own"), DropZone::After).unwrap();
        assert_eq!(after.moved, Some(Move::Object { uuid: "alpha".into(), to: Some("notes".into()) }));
        assert_eq!(after.order, ["rust/", "own", "alpha"]);
        assert_eq!(order("own", DropZone::Before).unwrap(), ["rust/", "alpha", "own"]);
        assert_eq!(order("notes/", DropZone::InsideLast).unwrap(), ["rust/", "own", "alpha"]);
        assert_eq!(order("notes/", DropZone::InsideFirst).unwrap(), ["alpha", "rust/", "own"]);
        assert_eq!(order("beta", DropZone::InsideLast), None, "an object has no inside");
        for (key, zone) in [("alpha", DropZone::Before), ("alpha", DropZone::After), ("beta", DropZone::Before)] {
            assert_eq!(order(key, zone), None, "it is there already");
        }
    }

    #[test]
    fn a_folder_moves_but_not_into_itself() {
        let (tree, rows) = fixture();
        let notes = row(&rows, "notes/").item();
        for (key, zone) in
            [("notes/", DropZone::InsideLast), ("notes/rust/", DropZone::Before), ("deep", DropZone::After)]
        {
            assert_eq!(drop_placement(&tree, &notes, row(&rows, key), zone), None);
        }
        let rust = row(&rows, "notes/rust/").item();
        let moved = drop_placement(&tree, &rust, row(&rows, "archive/"), DropZone::InsideLast).unwrap().moved;
        assert_eq!(moved, Some(Move::Folder { from: "notes/rust".into(), to: "archive/rust".into() }));
    }

    #[test]
    fn below_the_tree_is_last_at_the_top() {
        let (tree, rows) = fixture();
        let placed = drop_at_root(&tree, &row(&rows, "own").item()).unwrap();
        assert_eq!(placed.moved, Some(Move::Object { uuid: "own".into(), to: None }));
        assert_eq!(placed.order.last().unwrap(), "own");
    }
}
