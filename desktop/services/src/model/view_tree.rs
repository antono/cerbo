//! Views in the sidebar: another tree over the vault's objects. A view is
//! shown as the rows of `page_tree` and edited as the stored nodes that
//! `view_update` takes.

use super::page_tree::{FolderNode, InView, ObjectNode, Step, TreeNode};
use super::tree_drag::DropZone;
use cerbo_core::object::ObjectType;
use cerbo_core::view::{ResolvedNode, ViewMeta, ViewNode};

/// The view to show for a remembered id. `None` is the folder tree: for no id
/// and for the default view's own.
pub fn view_to_show<'a>(id: Option<&'a str>, views: &[ViewMeta]) -> Option<&'a str> {
    let id = id.filter(|id| !id.is_empty())?;
    let default = views.iter().any(|v| v.default && v.uuid.eq_ignore_ascii_case(id));
    (!default).then_some(id)
}

/// The views an object can be added to: all but the default one and `except`.
pub fn addable_views<'a>(views: &'a [ViewMeta], except: Option<&str>) -> Vec<&'a ViewMeta> {
    views.iter().filter(|v| !v.default && Some(v.uuid.as_str()) != except).collect()
}

/// The rows' tree of a view. Folder paths are made up from the indexes of the
/// stored node (`~0/1`), so they are unique and name no folder of the vault.
pub fn build_view_tree(nodes: &[ResolvedNode]) -> Vec<TreeNode> {
    walk(nodes, "~", Some(&[]), 0)
}

/// `at` leads to the parent; `None` below a query, whose finds are not stored.
fn walk(nodes: &[ResolvedNode], prefix: &str, at: Option<&[usize]>, depth: usize) -> Vec<TreeNode> {
    let node = |(i, node): (usize, &ResolvedNode)| {
        let at = at.map(|at| [at, &[i]].concat());
        let path = match (depth, &at) {
            (0, _) => format!("{prefix}{i}"),
            (_, Some(_)) => format!("{prefix}/{i}"),
            (_, None) => format!("{prefix}/q{i}"),
        };
        let object = |uuid: &str, title: &str, object_type, has_page, missing| {
            TreeNode::Object(ObjectNode {
                key: format!("v:{path}"),
                uuid: uuid.into(),
                title: title.into(),
                object_type,
                has_page,
                folder: None,
                depth,
                missing,
                at: at.clone(),
            })
        };
        let folder = |name: &str, children: Vec<TreeNode>, query, note| {
            let shown = children.iter().map(|c| if let TreeNode::Folder(f) = c { f.shown } else { 1 }).sum();
            TreeNode::Folder(FolderNode {
                path: path.clone(),
                name: name.into(),
                depth,
                pinned: false,
                shown,
                objects: shown,
                children,
                in_view: InView { at: at.clone(), query, note },
            })
        };
        match node {
            ResolvedNode::Page { uuid, missing: true, .. } => {
                object(uuid, "Missing page", ObjectType::Note, true, true)
            }
            ResolvedNode::Page { uuid, title, .. } => object(uuid, title, ObjectType::Note, true, false),
            ResolvedNode::Object { uuid, title, object_type } => object(uuid, title, *object_type, false, false),
            ResolvedNode::Folder { name, children } => {
                folder(name, walk(children, &path, at.as_deref(), depth + 1), false, None)
            }
            ResolvedNode::Query { name, children, total, error } => {
                let note = match error {
                    Some(e) => Some(format!("error: {e}")),
                    None if *total > children.len() => Some(format!("{} of {total}", children.len())),
                    None => None,
                };
                folder(name, walk(children, &path, None, depth + 1), true, note)
            }
        }
    };
    nodes.iter().enumerate().map(node).collect()
}

// ── Editing the stored nodes ────────────────────────────────────────────────
//
// `at` is the indexes from the root to a node. Each function answers the nodes
// after the change, or `None` when it changes nothing or `at` names nothing.

/// The children of the folder at `at`; of the root for no indexes.
fn level<'a>(nodes: &'a mut Vec<ViewNode>, at: &[usize]) -> Option<&'a mut Vec<ViewNode>> {
    at.iter().try_fold(nodes, |level, &i| match level.get_mut(i)? {
        ViewNode::Folder { children, .. } => Some(children),
        _ => None,
    })
}

fn node_at<'a>(nodes: &'a [ViewNode], at: &[usize]) -> Option<&'a ViewNode> {
    let (last, parents) = at.split_last()?;
    let level = parents.iter().try_fold(nodes, |level, &i| match level.get(i)? {
        ViewNode::Folder { children, .. } => Some(children.as_slice()),
        _ => None,
    })?;
    level.get(*last)
}

pub fn remove_at(nodes: &[ViewNode], at: &[usize]) -> Option<Vec<ViewNode>> {
    node_at(nodes, at)?;
    let (last, parents) = at.split_last()?;
    let mut next = nodes.to_vec();
    level(&mut next, parents)?.remove(*last);
    Some(next)
}

/// Swap the node with its neighbour; `None` at the end.
pub fn move_at(nodes: &[ViewNode], at: &[usize], step: Step) -> Option<Vec<ViewNode>> {
    let (&last, parents) = at.split_last()?;
    let mut next = nodes.to_vec();
    let siblings = level(&mut next, parents)?;
    let other = match step {
        Step::Up => last.checked_sub(1)?,
        Step::Down => last + 1,
    };
    if last.max(other) >= siblings.len() {
        return None;
    }
    siblings.swap(last, other);
    Some(next)
}

/// Add an object at the end of the root.
pub fn append_object(nodes: &[ViewNode], uuid: &str) -> Vec<ViewNode> {
    let mut next = nodes.to_vec();
    next.push(ViewNode::Object { uuid: uuid.into() });
    next
}

/// Whether the object stands directly in the root.
pub fn has_root_object(nodes: &[ViewNode], uuid: &str) -> bool {
    nodes.iter().any(|n| matches!(n, ViewNode::Object { uuid: u } if u == uuid))
}

/// `at` after the node at `removed` was taken out: a sibling after it, and
/// what is in that sibling, moved up by one.
fn after_removal(at: &[usize], removed: &[usize]) -> Vec<usize> {
    let mut at = at.to_vec();
    if let Some((&last, parents)) = removed.split_last()
        && at.len() > parents.len()
        && at.starts_with(parents)
        && last < at[parents.len()]
    {
        at[parents.len()] -= 1;
    }
    at
}

/// Drop the node at `from` on the node at `target`. Also `None` for a folder
/// dropped into itself.
pub fn drop_view_node(nodes: &[ViewNode], from: &[usize], target: &[usize], zone: DropZone) -> Option<Vec<ViewNode>> {
    let source = node_at(nodes, from)?.clone();
    node_at(nodes, target)?;
    if target.starts_with(from) {
        return None;
    }
    let mut next = remove_at(nodes, from)?;
    let mut parent = after_removal(target, from);
    let index = match zone {
        DropZone::InsideFirst => 0,
        DropZone::InsideLast => level(&mut next, &parent)?.len(),
        DropZone::Before => parent.pop()?,
        DropZone::After => parent.pop()? + 1,
    };
    let (&old_index, old_parent) = from.split_last()?;
    if parent == old_parent && index == old_index {
        return None;
    }
    level(&mut next, &parent)?.insert(index, source);
    Some(next)
}

/// Drop the node at `from` below the tree: last in the root.
pub fn drop_view_node_at_root(nodes: &[ViewNode], from: &[usize]) -> Option<Vec<ViewNode>> {
    if from.len() == 1 && from[0] + 1 == nodes.len() {
        return None;
    }
    let source = node_at(nodes, from)?.clone();
    let mut next = remove_at(nodes, from)?;
    next.push(source);
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::page_tree::tests::rows;
    use crate::model::page_tree::{TreeRow, visible_rows};
    use std::collections::HashSet;

    fn found(uuid: &str, title: &str) -> ResolvedNode {
        ResolvedNode::Page { uuid: uuid.into(), title: title.into(), missing: false }
    }

    fn resolved() -> Vec<ResolvedNode> {
        let query = |name: &str, children, total, error: Option<&str>| ResolvedNode::Query {
            name: name.into(),
            children,
            total,
            error: error.map(str::to_string),
        };
        vec![
            ResolvedNode::Folder { name: "Cities".into(), children: vec![found("a", "Berlin"), found("b", "Rome")] },
            found("a", "Berlin"),
            ResolvedNode::Page { uuid: "gone".into(), title: String::new(), missing: true },
            query("Open", vec![found("c", "Found")], 137, None),
            query("Broken", vec![], 0, Some("boom")),
            ResolvedNode::Object { uuid: "d".into(), title: "Library".into(), object_type: ObjectType::Database },
        ]
    }

    #[test]
    fn keeps_the_stored_order_with_unique_keys() {
        let tree = build_view_tree(&resolved());
        let all = visible_rows(&tree, &HashSet::new());
        let keys: Vec<String> = all.iter().map(TreeRow::key).collect();
        assert_eq!(keys, ["~0/", "v:~0/0", "v:~0/1", "v:~1", "v:~2", "~3/", "v:~3/q0", "~4/", "v:~5"]);
        assert_eq!(rows(&tree, &["~0"]).len(), all.len() - 2);
    }

    #[test]
    fn marks_what_is_special() {
        let tree = build_view_tree(&resolved());
        let TreeNode::Object(missing) = &tree[2] else { panic!("a page") };
        assert_eq!((missing.title.as_str(), missing.missing), ("Missing page", true));
        let TreeNode::Folder(open) = &tree[3] else { panic!("a query") };
        assert_eq!((open.in_view.query, open.in_view.note.as_deref(), open.shown), (true, Some("1 of 137"), 1));
        let TreeNode::Folder(broken) = &tree[4] else { panic!("a query") };
        assert_eq!(broken.in_view.note.as_deref(), Some("error: boom"));
        let TreeNode::Object(database) = &tree[5] else { panic!("an object") };
        assert_eq!((database.object_type, database.has_page), (ObjectType::Database, false));
    }

    #[test]
    fn knows_where_stored_nodes_are_and_that_finds_are_not_stored() {
        let tree = build_view_tree(&resolved());
        let child = |i: usize, j: usize| match &tree[i] {
            TreeNode::Folder(f) => match &f.children[j] {
                TreeNode::Object(o) => o.at.clone(),
                TreeNode::Folder(f) => f.in_view.at.clone(),
            },
            TreeNode::Object(_) => panic!("a folder"),
        };
        assert_eq!(child(0, 1), Some(vec![0, 1]));
        assert_eq!(child(3, 0), None);
        assert!(matches!(&tree[3], TreeNode::Folder(f) if f.in_view.at == Some(vec![3])));
    }

    /// `F:a,b` for a folder, the uuid for an object.
    fn stored(shape: &[&str]) -> Vec<ViewNode> {
        let object = |uuid: &str| ViewNode::Object { uuid: uuid.into() };
        shape
            .iter()
            .map(|s| match s.split_once(':') {
                Some((name, inside)) => ViewNode::Folder {
                    name: name.into(),
                    children: inside.split(',').filter(|u| !u.is_empty()).map(object).collect(),
                },
                None => object(s),
            })
            .collect()
    }

    #[test]
    fn removes_moves_and_appends() {
        let nodes = stored(&["F:a,b", "c"]);
        assert_eq!(remove_at(&nodes, &[0, 0]), Some(stored(&["F:b", "c"])));
        assert_eq!(remove_at(&nodes, &[5]), None);
        assert_eq!(remove_at(&nodes, &[1, 0]), None);
        assert_eq!(remove_at(&nodes, &[]), None);
        assert_eq!(move_at(&nodes, &[0, 0], Step::Down), Some(stored(&["F:b,a", "c"])));
        assert_eq!(move_at(&nodes, &[1], Step::Up), Some(stored(&["c", "F:a,b"])));
        assert_eq!(move_at(&nodes, &[0, 0], Step::Up), None);
        assert_eq!(move_at(&nodes, &[1], Step::Down), None);
        let more = append_object(&nodes, "z");
        assert_eq!(more, stored(&["F:a,b", "c", "z"]));
        assert!(has_root_object(&more, "z") && !has_root_object(&nodes, "a"));
    }

    #[test]
    fn drops_next_to_and_into_other_nodes() {
        let nodes = stored(&["F:a,b", "c", "d"]);
        let drop = |from: &[usize], target: &[usize], zone| drop_view_node(&nodes, from, target, zone);
        assert_eq!(drop(&[2], &[1], DropZone::Before), Some(stored(&["F:a,b", "d", "c"])));
        assert_eq!(drop(&[1], &[2], DropZone::After), Some(stored(&["F:a,b", "d", "c"])));
        assert_eq!(drop(&[1], &[0], DropZone::InsideLast), Some(stored(&["F:a,b,c", "d"])));
        assert_eq!(drop(&[0, 1], &[0], DropZone::InsideFirst), Some(stored(&["F:b,a", "c", "d"])));
        assert_eq!(drop(&[0, 1], &[1], DropZone::Before), Some(stored(&["F:a", "b", "c", "d"])));
        assert_eq!(drop(&[0], &[2], DropZone::After), Some(stored(&["c", "d", "F:a,b"])));
        assert_eq!(drop_view_node_at_root(&nodes, &[0, 0]), Some(stored(&["F:b", "c", "d", "a"])));
        let later = stored(&["c", "F:a"]);
        assert_eq!(drop_view_node(&later, &[0], &[1, 0], DropZone::After), Some(stored(&["F:a,c"])));
    }

    #[test]
    fn refuses_drops_that_change_nothing_or_make_no_sense() {
        let nodes = stored(&["F:a,b", "c", "d"]);
        for (from, target, zone) in [
            (&[0][..], &[0][..], DropZone::InsideLast),
            (&[0], &[0, 0], DropZone::Before),
            (&[0], &[1], DropZone::InsideLast),
            (&[1], &[1], DropZone::Before),
            (&[1], &[1], DropZone::After),
            (&[1], &[2], DropZone::Before),
            (&[0, 0], &[0, 1], DropZone::Before),
            (&[0, 1], &[0], DropZone::InsideLast),
            (&[7], &[1], DropZone::Before),
        ] {
            assert_eq!(drop_view_node(&nodes, from, target, zone), None, "{from:?} {zone:?} {target:?}");
        }
        assert_eq!(drop_view_node_at_root(&nodes, &[2]), None);
    }

    #[test]
    fn the_default_view_is_the_folder_tree() {
        const ALL: &str = "b3f0b1c2-0d4e-5a6b-8c7d-000000000137";
        let view = |uuid: &str, default| ViewMeta { uuid: uuid.into(), title: uuid.into(), default };
        let views = [view(ALL, true), view("trip", false)];
        let upper = ALL.to_uppercase();
        for id in [Some(ALL), Some(upper.as_str()), None, Some("")] {
            assert_eq!(view_to_show(id, &views), None);
        }
        assert_eq!(view_to_show(Some("trip"), &views), Some("trip"));
        assert_eq!(view_to_show(Some("gone"), &views), Some("gone"));
        assert_eq!(addable_views(&views, None), [&views[1]]);
        assert!(addable_views(&views, Some("trip")).is_empty());
    }
}
