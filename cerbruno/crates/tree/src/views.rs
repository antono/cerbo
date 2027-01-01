//! The tree of a view, and edits of the nodes the view stores.

use cerbo_core::object::ObjectType;
use cerbo_core::view::{ResolvedNode, ViewNode};

use crate::model::{Info, Item, Node, What, Zone};

/// The rows of a view. Their ids are places in it (`~0/1`), as one object can
/// stand in several. `kind` knows the type of an object, which the nodes of
/// those with a page do not say.
pub fn view_tree(nodes: &[ResolvedNode], kind: &dyn Fn(&str) -> Option<ObjectType>) -> Vec<Node> {
    walk(nodes, kind, "~", Some(&[]), 0)
}

fn walk(
    nodes: &[ResolvedNode],
    kind: &dyn Fn(&str) -> Option<ObjectType>,
    prefix: &str,
    at: Option<&[usize]>,
    depth: usize,
) -> Vec<Node> {
    let build = |(i, node): (usize, &ResolvedNode)| {
        let id = format!("{prefix}{i}");
        let at: Option<Vec<usize>> = at.map(|at| at.iter().copied().chain([i]).collect());
        let inside = format!("{id}/");
        let (name, what, children) = match node {
            ResolvedNode::Folder { name, children } => {
                let children = walk(children, kind, &inside, at.as_deref(), depth + 1);
                (name.clone(), What::Folder { objects: 0 }, children)
            }
            ResolvedNode::Query {
                name,
                children,
                total,
                error,
            } => {
                let info = match error {
                    Some(error) => Some(Info::Error(error.clone())),
                    None if *total > children.len() => Some(Info::Shown(children.len(), *total)),
                    None => None,
                };
                let children = walk(children, kind, &inside, None, depth + 1);
                (name.clone(), What::Query(info), children)
            }
            ResolvedNode::Page {
                uuid,
                title,
                missing,
            } => {
                let title = if *missing { "Missing page" } else { title };
                let kind = kind(uuid).unwrap_or(ObjectType::Note);
                let what = object(uuid, kind, true, *missing);
                (title.to_owned(), what, Vec::new())
            }
            ResolvedNode::Object {
                uuid,
                title,
                object_type,
            } => (
                title.clone(),
                object(uuid, *object_type, false, false),
                Vec::new(),
            ),
        };
        let item = Item {
            id,
            name,
            depth,
            what,
            at,
        };
        Node { item, children }
    };
    nodes.iter().enumerate().map(build).collect()
}

fn object(uuid: &str, kind: ObjectType, has_page: bool, missing: bool) -> What {
    What::Object {
        uuid: uuid.to_owned(),
        kind,
        has_page,
        missing,
        folder: String::new(),
    }
}

/// The list of nodes that holds the one at `path`.
fn siblings<'a>(nodes: &'a mut Vec<ViewNode>, path: &[usize]) -> Option<&'a mut Vec<ViewNode>> {
    let (_, folders) = path.split_last()?;
    folders
        .iter()
        .try_fold(nodes, |level, i| match level.get_mut(*i) {
            Some(ViewNode::Folder { children, .. }) => Some(children),
            _ => None,
        })
}

fn node_at<'a>(nodes: &'a [ViewNode], path: &[usize]) -> Option<&'a ViewNode> {
    let (last, folders) = path.split_last()?;
    let level = folders
        .iter()
        .try_fold(nodes, |level, i| match level.get(*i) {
            Some(ViewNode::Folder { children, .. }) => Some(children.as_slice()),
            _ => None,
        })?;
    level.get(*last)
}

pub fn removed(nodes: &[ViewNode], path: &[usize]) -> Option<Vec<ViewNode>> {
    let mut nodes = nodes.to_vec();
    let level = siblings(&mut nodes, path)?;
    let last = *path.last()?;
    (last < level.len()).then(|| level.remove(last))?;
    Some(nodes)
}

/// The node changed places with the one above or below, and its new path.
pub fn swapped(
    nodes: &[ViewNode],
    path: &[usize],
    down: bool,
) -> Option<(Vec<ViewNode>, Vec<usize>)> {
    let mut nodes = nodes.to_vec();
    let last = *path.last()?;
    let to = if down { last + 1 } else { last.checked_sub(1)? };
    let level = siblings(&mut nodes, path)?;
    if last.max(to) >= level.len() {
        return None;
    }
    level.swap(last, to);
    let mut path = path.to_vec();
    path.pop();
    path.push(to);
    Some((nodes, path))
}

pub fn appended(nodes: &[ViewNode], uuid: &str) -> Vec<ViewNode> {
    let node = ViewNode::Object {
        uuid: uuid.to_owned(),
    };
    nodes.iter().cloned().chain([node]).collect()
}

/// The node at `from` dropped on the one at `on`. None when that changes
/// nothing or puts a folder into itself.
pub fn dropped(
    nodes: &[ViewNode],
    from: &[usize],
    on: &[usize],
    zone: Zone,
) -> Option<Vec<ViewNode>> {
    let node = node_at(nodes, from)?.clone();
    let target = node_at(nodes, on)?;
    if on.starts_with(from) {
        return None;
    }
    // Once the node is out, what came after it in its folder is one place up.
    let mut on = on.to_vec();
    let level = from.len() - 1;
    if on.len() > level && on[..level] == from[..level] && from[level] < on[level] {
        on[level] -= 1;
    }
    let to = match (zone, target) {
        (Zone::Before, _) => on,
        (Zone::After, _) => {
            *on.last_mut()? += 1;
            on
        }
        (Zone::First, ViewNode::Folder { .. }) => {
            on.push(0);
            on
        }
        (Zone::Last, ViewNode::Folder { children, .. }) => {
            let mine = from.len() == on.len() + 1 && from[..level] == on[..];
            on.push(children.len() - usize::from(mine));
            on
        }
        _ => return None,
    };
    insert(nodes, from, &to, node)
}

/// The node at `from` as the last one of the view.
pub fn dropped_last(nodes: &[ViewNode], from: &[usize]) -> Option<Vec<ViewNode>> {
    let node = node_at(nodes, from)?.clone();
    let to = nodes.len() - usize::from(from.len() == 1);
    insert(nodes, from, &[to], node)
}

fn insert(
    nodes: &[ViewNode],
    from: &[usize],
    to: &[usize],
    node: ViewNode,
) -> Option<Vec<ViewNode>> {
    if from == to {
        return None;
    }
    let mut nodes = removed(nodes, from)?;
    let level = siblings(&mut nodes, to)?;
    level.insert((*to.last()?).min(level.len()), node);
    Some(nodes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::visible;
    use std::collections::HashSet;

    fn o(uuid: &str) -> ViewNode {
        ViewNode::Object { uuid: uuid.into() }
    }

    fn f(name: &str, children: Vec<ViewNode>) -> ViewNode {
        ViewNode::Folder {
            name: name.into(),
            children,
        }
    }

    /// a, F(b, c, G()), d
    fn sample() -> Vec<ViewNode> {
        vec![o("a"), f("F", vec![o("b"), o("c"), f("G", vec![])]), o("d")]
    }

    #[test]
    fn rows_know_their_place_and_those_of_a_query_have_none() {
        let page = |uuid: &str| ResolvedNode::Page {
            uuid: uuid.into(),
            title: uuid.to_uppercase(),
            missing: uuid == "gone",
        };
        let nodes = [
            ResolvedNode::Folder {
                name: "F".into(),
                children: vec![page("a"), page("gone")],
            },
            ResolvedNode::Query {
                name: "Q".into(),
                children: vec![page("a")],
                total: 137,
                error: None,
            },
            ResolvedNode::Query {
                name: "Bad".into(),
                children: vec![],
                total: 0,
                error: Some("no".into()),
            },
        ];
        let kind = |uuid: &str| (uuid == "a").then_some(ObjectType::Memory);
        let rows = visible(&view_tree(&nodes, &kind), &HashSet::new());
        let ids: Vec<&str> = rows.iter().map(|r| r.item.id.as_str()).collect();
        assert_eq!(ids, ["~0", "~0/0", "~0/1", "~1", "~1/0", "~2"]);
        assert_eq!(rows[1].item.at, Some(vec![0, 0]));
        assert_eq!(rows[2].item.name, "Missing page");
        let kind_of = |row: usize| match rows[row].item.what {
            What::Object { kind, .. } => Some(kind),
            _ => None,
        };
        assert_eq!(kind_of(1), Some(ObjectType::Memory));
        assert_eq!(kind_of(2), Some(ObjectType::Note));
        assert_eq!(rows[3].item.at, Some(vec![1]));
        assert_eq!(rows[3].item.what, What::Query(Some(Info::Shown(1, 137))));
        assert_eq!(rows[4].item.at, None);
        assert_eq!(
            rows[5].item.what,
            What::Query(Some(Info::Error("no".into())))
        );
    }

    #[test]
    fn a_node_is_removed_swapped_and_added() {
        let v = sample();
        let out = removed(&v, &[1, 0]).unwrap();
        assert_eq!(out[1], f("F", vec![o("c"), f("G", vec![])]));
        assert_eq!(removed(&v, &[7]), None);
        let (down, path) = swapped(&v, &[1, 0], true).unwrap();
        assert_eq!(down[1], f("F", vec![o("c"), o("b"), f("G", vec![])]));
        assert_eq!(path, [1, 1]);
        assert_eq!(swapped(&v, &[0], false), None);
        assert_eq!(swapped(&v, &[2], true), None);
        assert_eq!(appended(&v, "e").last(), Some(&o("e")));
    }

    #[test]
    fn a_node_is_dropped_before_after_and_inside() {
        let v = sample();
        let on = |from: &[usize], on: &[usize], zone| dropped(&v, from, on, zone);
        assert_eq!(
            on(&[0], &[2], Zone::After).unwrap(),
            [v[1].clone(), o("d"), o("a")]
        );
        assert_eq!(
            on(&[0], &[1], Zone::Last).unwrap()[0],
            f("F", vec![o("b"), o("c"), f("G", vec![]), o("a")])
        );
        assert_eq!(
            on(&[2], &[1], Zone::First).unwrap()[1],
            f("F", vec![o("d"), o("b"), o("c"), f("G", vec![])])
        );
        assert_eq!(
            on(&[1, 0], &[1, 1], Zone::After).unwrap()[1],
            f("F", vec![o("c"), o("b"), f("G", vec![])])
        );
        assert_eq!(on(&[1, 1], &[0], Zone::Before).unwrap()[0], o("c"));
        assert_eq!(
            on(&[1, 0], &[1], Zone::Last).unwrap()[1],
            f("F", vec![o("c"), f("G", vec![]), o("b")])
        );
        // Nothing changes, or a folder would be in itself.
        assert_eq!(on(&[0], &[0], Zone::After), None);
        assert_eq!(on(&[0], &[1], Zone::Before), None);
        assert_eq!(on(&[1, 0], &[1], Zone::First), None);
        assert_eq!(on(&[1, 2], &[1], Zone::Last), None);
        assert_eq!(on(&[1], &[1, 2], Zone::Last), None);
        assert_eq!(on(&[0], &[2], Zone::Last), None);
    }

    #[test]
    fn a_node_is_dropped_below_the_tree() {
        let v = sample();
        assert_eq!(dropped_last(&v, &[0]).unwrap()[2], o("a"));
        assert_eq!(dropped_last(&v, &[1, 1]).unwrap()[3], o("c"));
        assert_eq!(dropped_last(&v, &[2]), None);
    }
}
