//! Three-way merge of a `canvas.json` changed on both sides of a sync (spec
//! `canvas-object`, "Canvases merge by card in sync"; design D4). Sync calls
//! [`merge_canvas`] in its step 2, next to the table merge
//! ([`crate::database::merge_table_csv`]); what it cannot merge stays a text
//! conflict.
//!
//! ```text
//! for each id in base ∪ ours ∪ theirs (nodes, then edges):
//!   only added on one side          → keep
//!   added on both, equal            → keep; different → conflict
//!   removed on one, unchanged other → remove; changed other → conflict
//!   changed on both                 → per field: one side changed → take it;
//!                                     both same → take; both different → conflict
//! order: ours' order, then theirs-only items after their nearest preceding
//!        item that is in the result (else at the end)
//! after: the result must be a valid canvas (an edge to a removed node → conflict)
//! ```
//!
//! Top-level fields other than `nodes` and `edges` merge field by field the
//! same way. The result is in the canonical form
//! ([`Canvas::to_canonical_json`]).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::canvas::{Canvas, CANVAS_FILE};
use crate::layout::VAULT_DATA_DIRS;

/// A node or an edge as its JSON fields.
type Item = Map<String, Value>;

/// Whether `rel` (a path in the vault repository) is a canvas's own file:
/// `canvas.json` directly in an object folder, in the vault or the trash.
pub fn is_canvas_path(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    parts.len() == 3 && VAULT_DATA_DIRS.contains(&parts[0]) && !parts[1].is_empty() && parts[2] == CANVAS_FILE
}

/// Merge three versions of a `canvas.json` by node and edge id and field by
/// field. `None` when they cannot be merged cleanly: a field changed
/// differently on both sides, an item added on both sides differently, an
/// item removed on one side and changed on the other, a result that is not a
/// valid canvas (an edge left pointing at a removed node), or a side that is
/// not JSON Canvas or repeats an id. A missing `base` is the empty canvas.
pub fn merge_canvas(base: Option<&str>, ours: &str, theirs: &str) -> Option<String> {
    let base = match base {
        Some(text) => Canvas::from_json(text).ok()?,
        None => Canvas::default(),
    };
    let (ours, theirs) = (Canvas::from_json(ours).ok()?, Canvas::from_json(theirs).ok()?);

    let nodes = merge_list(&base.nodes, &ours.nodes, &theirs.nodes)?;
    let edges = merge_list(&base.edges, &ours.edges, &theirs.edges)?;
    let mut extra = BTreeMap::new();
    let keys: BTreeSet<&String> = base.extra.keys().chain(ours.extra.keys()).chain(theirs.extra.keys()).collect();
    for key in keys {
        if let Some(value) = pick(base.extra.get(key), ours.extra.get(key), theirs.extra.get(key))? {
            extra.insert(key.clone(), value);
        }
    }

    let merged = Canvas { nodes, edges, extra };
    merged.validate().ok()?;
    Some(merged.to_canonical_json())
}

/// Merge one list (nodes or edges) by id; see the module doc for the rules
/// and the order.
fn merge_list<T: Serialize + DeserializeOwned>(base: &[T], ours: &[T], theirs: &[T]) -> Option<Vec<T>> {
    let (base, ours, theirs) = (items(base)?, items(ours)?, items(theirs)?);
    let index = |list: &[(String, Item)]| -> HashMap<String, Item> { list.iter().cloned().collect() };
    let (base_by_id, ours_by_id, theirs_by_id) = (index(&base), index(&ours), index(&theirs));

    // Every id that is still on the canvas after the merge, with its fields.
    let mut merged: HashMap<&str, Item> = HashMap::new();
    for (id, _) in ours.iter().chain(theirs.iter()) {
        if merged.contains_key(id.as_str()) {
            continue;
        }
        if let Some(item) = merge_item(base_by_id.get(id), ours_by_id.get(id), theirs_by_id.get(id))? {
            merged.insert(id, item);
        }
    }

    // Ours' order, then each item only theirs has after the nearest item
    // before it in theirs that is already placed, else at the end.
    let mut order: Vec<&str> = ours.iter().map(|(id, _)| id.as_str()).filter(|id| merged.contains_key(id)).collect();
    for (i, (id, _)) in theirs.iter().enumerate() {
        if ours_by_id.contains_key(id) || !merged.contains_key(id.as_str()) {
            continue;
        }
        let at = theirs[..i]
            .iter()
            .rev()
            .find_map(|(before, _)| order.iter().position(|placed| placed == before))
            .map_or(order.len(), |pos| pos + 1);
        order.insert(at, id);
    }

    order
        .into_iter()
        .map(|id| serde_json::from_value(Value::Object(merged.remove(id)?)).ok())
        .collect()
}

/// The items of a list as `(id, fields)`; `None` when an id is missing,
/// empty or repeated.
fn items<T: Serialize>(list: &[T]) -> Option<Vec<(String, Item)>> {
    let mut seen = HashSet::new();
    list.iter()
        .map(|item| {
            let Value::Object(fields) = serde_json::to_value(item).ok()? else { return None };
            let id = fields.get("id")?.as_str()?.to_string();
            (!id.is_empty() && seen.insert(id.clone())).then_some((id, fields))
        })
        .collect()
}

/// One item over the three sides: `Some(Some(fields))` keeps it,
/// `Some(None)` drops it, `None` is a conflict.
fn merge_item(base: Option<&Item>, ours: Option<&Item>, theirs: Option<&Item>) -> Option<Option<Item>> {
    match (ours, theirs) {
        (Some(o), Some(t)) => match base {
            // Added on both sides: only the same item.
            None => (o == t).then(|| Some(o.clone())),
            Some(b) => {
                let mut out = Item::new();
                let keys: BTreeSet<&String> = b.keys().chain(o.keys()).chain(t.keys()).collect();
                for key in keys {
                    if let Some(value) = pick(b.get(key), o.get(key), t.get(key))? {
                        out.insert(key.clone(), value);
                    }
                }
                Some(Some(out))
            }
        },
        // On one side only: added there, or removed on the other side, which
        // is taken only when this side left it as it was.
        (Some(present), None) | (None, Some(present)) => match base {
            None => Some(Some(present.clone())),
            Some(b) if b == present => Some(None),
            Some(_) => None,
        },
        (None, None) => Some(None),
    }
}

/// Three-way choice between `ours` and `theirs` over `base`: the side that
/// changed, the shared value, or `None` when both changed differently. An
/// absent value (`None` inside) is a removed field.
fn pick<T: PartialEq + Clone>(base: Option<&T>, ours: Option<&T>, theirs: Option<&T>) -> Option<Option<T>> {
    if ours == theirs {
        Some(ours.cloned())
    } else if base == ours {
        Some(theirs.cloned())
    } else if base == theirs {
        Some(ours.cloned())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(id: &str, x: i64, y: i64) -> String {
        format!(r#"{{"id":"{id}","type":"text","text":"{id}","x":{x},"y":{y},"width":250,"height":60}}"#)
    }

    fn edge(id: &str, from: &str, to: &str) -> String {
        format!(r#"{{"id":"{id}","fromNode":"{from}","toNode":"{to}"}}"#)
    }

    fn board(nodes: &[String], edges: &[String]) -> String {
        format!(r#"{{"nodes":[{}],"edges":[{}]}}"#, nodes.join(","), edges.join(","))
    }

    fn ids(merged: &str) -> (Vec<String>, Vec<String>) {
        let canvas = Canvas::from_json(merged).unwrap();
        (canvas.nodes.into_iter().map(|n| n.id).collect(), canvas.edges.into_iter().map(|e| e.id).collect())
    }

    fn base() -> String {
        board(&[text("a", 0, 0), text("b", 300, 0), text("c", 600, 0)], &[edge("e1", "a", "b")])
    }

    #[test]
    fn two_cards_moved_on_two_devices_keep_both_moves() {
        let ours = board(&[text("a", 10, 137), text("b", 300, 0), text("c", 600, 0)], &[edge("e1", "a", "b")]);
        let theirs = board(&[text("a", 0, 0), text("b", 300, 137), text("c", 600, 0)], &[edge("e1", "a", "b")]);
        let merged = Canvas::from_json(&merge_canvas(Some(&base()), &ours, &theirs).unwrap()).unwrap();
        assert_eq!((merged.node("a").unwrap().x, merged.node("a").unwrap().y), (10.0, 137.0));
        assert_eq!((merged.node("b").unwrap().x, merged.node("b").unwrap().y), (300.0, 137.0));
    }

    #[test]
    fn different_fields_of_one_card_changed_on_each_side_merge() {
        let ours = base().replace(r#""id":"a","type":"text","text":"a""#, r#""id":"a","type":"text","text":"Idea""#);
        let theirs = base().replace(r#""text":"a","x":0,"y":0,"width":250,"height":60"#, r#""text":"a","x":0,"y":0,"width":250,"height":60,"color":"4""#);
        let merged = Canvas::from_json(&merge_canvas(Some(&base()), &ours, &theirs).unwrap()).unwrap();
        let a = merged.node("a").unwrap();
        assert_eq!((a.text.as_deref(), a.color.as_deref()), (Some("Idea"), Some("4")));
    }

    #[test]
    fn the_same_card_moved_differently_on_both_devices_is_a_conflict() {
        let ours = board(&[text("a", 10, 10), text("b", 300, 0), text("c", 600, 0)], &[edge("e1", "a", "b")]);
        let theirs = board(&[text("a", 137, 137), text("b", 300, 0), text("c", 600, 0)], &[edge("e1", "a", "b")]);
        assert_eq!(merge_canvas(Some(&base()), &ours, &theirs), None);
    }

    #[test]
    fn the_same_change_on_both_sides_is_taken() {
        let moved = board(&[text("a", 137, 137), text("b", 300, 0), text("c", 600, 0)], &[edge("e1", "a", "b")]);
        let merged = merge_canvas(Some(&base()), &moved, &moved).unwrap();
        assert_eq!(merged, Canvas::from_json(&moved).unwrap().to_canonical_json());
    }

    #[test]
    fn an_edge_to_a_node_removed_elsewhere_is_a_conflict() {
        // Ours removes card c; theirs connects b to c.
        let ours = board(&[text("a", 0, 0), text("b", 300, 0)], &[edge("e1", "a", "b")]);
        let theirs = board(&[text("a", 0, 0), text("b", 300, 0), text("c", 600, 0)], &[edge("e1", "a", "b"), edge("e2", "b", "c")]);
        assert_eq!(merge_canvas(Some(&base()), &ours, &theirs), None);
        assert_eq!(merge_canvas(Some(&base()), &theirs, &ours), None);
    }

    #[test]
    fn additions_on_both_sides_are_kept() {
        let ours = board(&[text("a", 0, 0), text("b", 300, 0), text("c", 600, 0), text("o", 0, 137)], &[edge("e1", "a", "b"), edge("eo", "a", "o")]);
        let theirs = board(&[text("a", 0, 0), text("b", 300, 0), text("c", 600, 0), text("t", 0, -137)], &[edge("e1", "a", "b"), edge("et", "c", "t")]);
        let merged = merge_canvas(Some(&base()), &ours, &theirs).unwrap();
        // Theirs' new items go after their neighbour in theirs (c, e1).
        assert_eq!(ids(&merged), (vec!["a".into(), "b".into(), "c".into(), "t".into(), "o".into()], vec!["e1".into(), "et".into(), "eo".into()]));
    }

    #[test]
    fn the_same_item_added_on_both_sides_is_kept_once_and_different_ones_conflict() {
        let both = board(&[text("a", 0, 0), text("b", 300, 0), text("c", 600, 0), text("n", 1, 1)], &[edge("e1", "a", "b")]);
        assert_eq!(ids(&merge_canvas(Some(&base()), &both, &both).unwrap()).0, ["a", "b", "c", "n"]);
        let other = board(&[text("a", 0, 0), text("b", 300, 0), text("c", 600, 0), text("n", 2, 2)], &[edge("e1", "a", "b")]);
        assert_eq!(merge_canvas(Some(&base()), &both, &other), None);
    }

    #[test]
    fn a_removal_of_an_unchanged_item_is_applied() {
        // Theirs removes card c and edge e1; ours moves card a.
        let ours = board(&[text("a", 137, 0), text("b", 300, 0), text("c", 600, 0)], &[edge("e1", "a", "b")]);
        let theirs = board(&[text("a", 0, 0), text("b", 300, 0)], &[]);
        let merged = merge_canvas(Some(&base()), &ours, &theirs).unwrap();
        assert_eq!(ids(&merged), (vec!["a".into(), "b".into()], vec![]));
        assert_eq!(Canvas::from_json(&merged).unwrap().node("a").unwrap().x, 137.0);
    }

    #[test]
    fn a_removed_item_changed_on_the_other_side_is_a_conflict() {
        let ours = board(&[text("a", 0, 0), text("b", 300, 0)], &[edge("e1", "a", "b")]);
        let theirs = board(&[text("a", 0, 0), text("b", 300, 0), text("c", 600, 137)], &[edge("e1", "a", "b")]);
        assert_eq!(merge_canvas(Some(&base()), &ours, &theirs), None);
        assert_eq!(merge_canvas(Some(&base()), &theirs, &ours), None);
    }

    #[test]
    fn a_field_removed_on_one_side_is_removed() {
        let base = board(&[text("a", 0, 0).replace("\"height\":60", "\"height\":60,\"color\":\"2\"")], &[]);
        let ours = board(&[text("a", 0, 0)], &[]);
        let theirs = board(&[text("a", 0, 0).replace("\"height\":60", "\"height\":60,\"color\":\"2\"").replace("\"x\":0", "\"x\":137")], &[]);
        let merged = Canvas::from_json(&merge_canvas(Some(&base), &ours, &theirs).unwrap()).unwrap();
        let a = merged.node("a").unwrap();
        assert_eq!((a.color.as_deref(), a.x), (None, 137.0));
    }

    #[test]
    fn the_order_is_ours_then_theirs_only_items_after_their_neighbour() {
        // Ours puts c on top; theirs adds t1 after a, t2 after t1 and t0 first.
        let ours = board(&[text("b", 300, 0), text("a", 0, 0), text("c", 600, 0)], &[edge("e1", "a", "b")]);
        let theirs = board(
            &[text("t0", 0, 1), text("a", 0, 0), text("t1", 0, 2), text("t2", 0, 3), text("b", 300, 0), text("c", 600, 0)],
            &[edge("e1", "a", "b")],
        );
        let merged = merge_canvas(Some(&base()), &ours, &theirs).unwrap();
        assert_eq!(ids(&merged).0, ["b", "a", "t1", "t2", "c", "t0"]);
    }

    #[test]
    fn unchanged_order_and_fields_give_the_canonical_form() {
        let ours = base();
        let theirs = base().replace("\"nodes\"", "\"version\":\"1.0\",\"nodes\"");
        let merged = merge_canvas(Some(&base()), &ours, &theirs).unwrap();
        let canvas = Canvas::from_json(&merged).unwrap();
        assert_eq!(canvas.extra["version"], "1.0");
        assert_eq!(merged, canvas.to_canonical_json());
    }

    #[test]
    fn a_missing_base_is_the_empty_canvas() {
        let ours = board(&[text("a", 0, 0)], &[]);
        let theirs = board(&[text("b", 0, 0)], &[]);
        assert_eq!(ids(&merge_canvas(None, &ours, &theirs).unwrap()).0, ["a", "b"]);
        let moved = board(&[text("a", 137, 0)], &[]);
        assert_eq!(merge_canvas(None, &ours, &moved), None);
    }

    #[test]
    fn unparseable_input_or_repeated_ids_is_a_conflict() {
        let ok = base();
        assert_eq!(merge_canvas(Some(&ok), "not json", &ok), None);
        assert_eq!(merge_canvas(Some(&ok), &ok, "{\"nodes\":[{\"id\":\"a\"}]}"), None);
        assert_eq!(merge_canvas(Some("{"), &ok, &ok), None);
        let twice = board(&[text("a", 0, 0), text("a", 1, 1)], &[]);
        assert_eq!(merge_canvas(Some(&ok), &twice, &ok), None);
        let unknown_type = ok.replace("\"type\":\"text\",\"text\":\"c\"", "\"type\":\"shape\",\"text\":\"c\"");
        assert_eq!(merge_canvas(Some(&ok), &unknown_type, &ok), None);
    }

    #[test]
    fn canvas_paths_are_canvas_json_in_object_folders() {
        assert!(is_canvas_path("vault/137/canvas.json"));
        assert!(is_canvas_path("trash/20261205-137/canvas.json"));
        for rel in ["vault/137/page.md", "vault/137/sub/canvas.json", "canvas.json", "other/137/canvas.json", "vault//canvas.json"] {
            assert!(!is_canvas_path(rel), "{rel}");
        }
    }
}
