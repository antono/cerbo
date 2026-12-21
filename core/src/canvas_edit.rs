//! Changing a canvas (design D5): one set of operations for the desktop
//! editor and for agents.
//!
//! [`canvas_edit`] re-reads the canvas, applies every [`CanvasOp`] in order
//! to a copy, checks the board after each one, and writes it once in the
//! canonical form, or fails naming the first operation that could not be
//! applied (`operations[2] (removeNode): …`, counted from 0) and leaves the
//! file as it was. With `base_version` (the `version` of the read the
//! operations were built on) a canvas that changed since is refused.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::CerboContext;
use crate::canvas::{self, Canvas, CanvasObject, Edge, Node};

/// One change to a canvas. In JSON: `{"kind": "addNode", "node": {…}}`,
/// `{"kind": "updateNode", "id": "a", "fields": {"x": 10, "color": null}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum CanvasOp {
    /// Add a card on top of the others. Without an id it gets a new one.
    AddNode { node: Node },
    /// Merge `fields` over the card: a field given replaces its value, a
    /// `null` removes an optional field. `id` and `type` cannot change.
    UpdateNode { id: String, fields: Map<String, Value> },
    /// Remove a card and every edge from or to it.
    RemoveNode { id: String },
    /// Add an edge between two cards on the canvas. Without an id it gets a
    /// new one.
    AddEdge { edge: Edge },
    /// Merge `fields` over the edge, as `UpdateNode` does; `id` cannot change.
    UpdateEdge { id: String, fields: Map<String, Value> },
    RemoveEdge { id: String },
}

impl CanvasOp {
    /// The operation's JSON name (`addNode`, …), as errors name it.
    pub fn name(&self) -> &'static str {
        match self {
            CanvasOp::AddNode { .. } => "addNode",
            CanvasOp::UpdateNode { .. } => "updateNode",
            CanvasOp::RemoveNode { .. } => "removeNode",
            CanvasOp::AddEdge { .. } => "addEdge",
            CanvasOp::UpdateEdge { .. } => "updateEdge",
            CanvasOp::RemoveEdge { .. } => "removeEdge",
        }
    }
}

/// The canvas after an edit, and the ids of the nodes and edges the
/// `addNode`/`addEdge` operations added, in operation order.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CanvasEditResult {
    pub canvas: CanvasObject,
    pub added: Vec<String>,
}

/// Apply `ops` to canvas `uuid`, all or none, and reindex it (spec
/// `agent-canvas-tools`, "Editing a canvas"; `canvas-editor`, "Saving").
/// Refused when `base_version` is given and the file changed since (the
/// error starts with [`canvas::STALE_VERSION`]). An empty `ops` changes
/// nothing and writes nothing.
pub fn canvas_edit(
    ctx: &CerboContext,
    uuid: &str,
    ops: Vec<CanvasOp>,
    base_version: Option<&str>,
) -> Result<CanvasEditResult, String> {
    let uuid = canvas::canvas_id(uuid)?;
    let result = {
        let _guard = canvas::WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let current = canvas::canvas_read(ctx, &uuid)?;
        canvas::check_version(&current, base_version)?;
        let (board, added) = apply_ops(&current.canvas, ops)?;
        if board == current.canvas {
            Ok(CanvasEditResult { canvas: current, added })
        } else {
            canvas::write_unlocked(ctx, &current, board).map(|canvas| CanvasEditResult { canvas, added })
        }
    };
    if result.is_ok() {
        crate::object::sync_index(ctx, &uuid);
    }
    result
}

/// `ops` applied in order to a copy of `canvas`, checked after each, and the
/// ids they added. Pure: the desktop and tests can preview an edit with it.
pub fn apply_ops(canvas: &Canvas, ops: Vec<CanvasOp>) -> Result<(Canvas, Vec<String>), String> {
    let mut board = canvas.clone();
    let mut added = Vec::new();
    for (i, op) in ops.into_iter().enumerate() {
        let name = op.name();
        apply_op(&mut board, op, &mut added)
            .and_then(|()| board.validate())
            .map_err(|e| format!("operations[{i}] ({name}): {e}"))?;
    }
    Ok((board, added))
}

fn apply_op(board: &mut Canvas, op: CanvasOp, added: &mut Vec<String>) -> Result<(), String> {
    match op {
        CanvasOp::AddNode { mut node } => {
            if node.id.is_empty() {
                node.id = new_id(|id| board.node(id).is_some());
            } else if board.node(&node.id).is_some() {
                return Err(format!("there is already a node {:?}", node.id));
            }
            added.push(node.id.clone());
            board.nodes.push(node);
        }
        CanvasOp::UpdateNode { id, fields } => {
            let i = board.nodes.iter().position(|n| n.id == id).ok_or_else(|| no_node(&id))?;
            board.nodes[i] = merged(&board.nodes[i], fields, &["id", "type"])?;
        }
        CanvasOp::RemoveNode { id } => {
            let i = board.nodes.iter().position(|n| n.id == id).ok_or_else(|| no_node(&id))?;
            board.nodes.remove(i);
            board.edges.retain(|e| e.from_node != id && e.to_node != id);
        }
        CanvasOp::AddEdge { mut edge } => {
            if edge.id.is_empty() {
                edge.id = new_id(|id| board.edge(id).is_some());
            } else if board.edge(&edge.id).is_some() {
                return Err(format!("there is already an edge {:?}", edge.id));
            }
            added.push(edge.id.clone());
            board.edges.push(edge);
        }
        CanvasOp::UpdateEdge { id, fields } => {
            let i = board.edges.iter().position(|e| e.id == id).ok_or_else(|| no_edge(&id))?;
            board.edges[i] = merged(&board.edges[i], fields, &["id"])?;
        }
        CanvasOp::RemoveEdge { id } => {
            let i = board.edges.iter().position(|e| e.id == id).ok_or_else(|| no_edge(&id))?;
            board.edges.remove(i);
        }
    }
    Ok(())
}

fn no_node(id: &str) -> String {
    format!("there is no node {id:?} on the canvas")
}

fn no_edge(id: &str) -> String {
    format!("there is no edge {id:?} on the canvas")
}

/// `item` with `fields` merged over it: a value replaces, `null` removes.
/// The `fixed` fields may be given only with their current value.
fn merged<T: Serialize + serde::de::DeserializeOwned>(
    item: &T,
    fields: Map<String, Value>,
    fixed: &[&str],
) -> Result<T, String> {
    let Ok(Value::Object(mut map)) = serde_json::to_value(item) else {
        unreachable!("nodes and edges serialise to objects")
    };
    for (key, value) in fields {
        if fixed.contains(&key.as_str()) {
            if map.get(&key) != Some(&value) {
                return Err(format!("{key} cannot change"));
            }
            continue;
        }
        if value.is_null() {
            map.remove(&key);
        } else {
            map.insert(key, value);
        }
    }
    serde_json::from_value(Value::Object(map)).map_err(|e| e.to_string())
}

/// A new id in Obsidian's style, 16 hex digits, that `taken` does not know.
fn new_id(taken: impl Fn(&str) -> bool) -> String {
    loop {
        let id = Uuid::new_v4().simple().to_string()[..16].to_string();
        if !taken(&id) {
            return id;
        }
    }
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use crate::canvas::{canvas_create, canvas_read, CANVAS_FILE, STALE_VERSION};
    use crate::object::object_path;
    use serde_json::json;

    fn test_vault() -> (tempfile::TempDir, CerboContext) {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("v");
        crate::layout::make_test_vault(&dir);
        let ctx = CerboContext { config_dir: dir, cache_dir: tmp.path().join("cache") };
        (tmp, ctx)
    }

    fn ops(value: Value) -> Vec<CanvasOp> {
        serde_json::from_value(value).unwrap()
    }

    /// A canvas with text cards `a` and `b` and the edge `e` from a to b.
    fn board(ctx: &CerboContext) -> String {
        let uuid = canvas_create(ctx, "Map", None).unwrap();
        canvas_edit(
            ctx,
            &uuid,
            ops(json!([
                {"kind": "addNode", "node": {"id": "a", "type": "text", "text": "Ann", "x": 0, "y": 0, "width": 200, "height": 60, "custom": 137}},
                {"kind": "addNode", "node": {"id": "b", "type": "text", "text": "Book", "x": 300, "y": 0, "width": 200, "height": 60, "color": "2"}},
                {"kind": "addEdge", "edge": {"id": "e", "fromNode": "a", "toNode": "b", "label": "schema:author"}}
            ])),
            None,
        )
        .unwrap();
        uuid
    }

    fn file(ctx: &CerboContext, uuid: &str) -> String {
        std::fs::read_to_string(object_path(ctx, uuid).join(CANVAS_FILE)).unwrap()
    }

    #[test]
    fn add_node_and_edge_with_and_without_ids() {
        let (_tmp, ctx) = test_vault();
        let uuid = canvas_create(&ctx, "Map", None).unwrap();
        let result = canvas_edit(
            &ctx,
            &uuid,
            ops(json!([
                {"kind": "addNode", "node": {"type": "text", "text": "Ann", "x": 0, "y": 0, "width": 200, "height": 60}},
                {"kind": "addNode", "node": {"id": "book", "type": "link", "url": "https://example.org", "x": 300, "y": 0, "width": 200, "height": 60}},
            ])),
            None,
        )
        .unwrap();
        let first = result.added[0].clone();
        assert_eq!(first.len(), 16);
        assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(result.added[1], "book");
        let edge = canvas_edit(
            &ctx,
            &uuid,
            ops(json!([{"kind": "addEdge", "edge": {"fromNode": first, "toNode": "book", "toSide": "left"}}])),
            Some(&result.canvas.version),
        )
        .unwrap();
        let read = canvas_read(&ctx, &uuid).unwrap();
        assert_eq!(read.canvas.edges.len(), 1);
        assert_eq!(read.canvas.edges[0].id, edge.added[0]);
        assert_eq!(read.version, edge.canvas.version);
        assert_eq!(file(&ctx, &uuid), read.canvas.to_canonical_json());
    }

    #[test]
    fn update_node_merges_fields_and_null_removes_one() {
        let (_tmp, ctx) = test_vault();
        let uuid = board(&ctx);
        canvas_edit(
            &ctx,
            &uuid,
            ops(json!([{"kind": "updateNode", "id": "b", "fields": {"x": 137, "color": null, "type": "text"}}])),
            None,
        )
        .unwrap();
        let b = canvas_read(&ctx, &uuid).unwrap().canvas.node("b").unwrap().clone();
        assert_eq!((b.x, b.color, b.text.as_deref()), (137.0, None, Some("Book")));
        // Unknown fields of a card stay through an update.
        canvas_edit(&ctx, &uuid, ops(json!([{"kind": "updateNode", "id": "a", "fields": {"y": 5}}])), None).unwrap();
        assert_eq!(canvas_read(&ctx, &uuid).unwrap().canvas.node("a").unwrap().extra["custom"], 137);
    }

    #[test]
    fn update_node_cannot_change_id_or_type_or_drop_a_required_field() {
        let (_tmp, ctx) = test_vault();
        let uuid = board(&ctx);
        let before = file(&ctx, &uuid);
        for (fields, expect) in [
            (json!({"id": "z"}), "id cannot change"),
            (json!({"type": "group"}), "type cannot change"),
            (json!({"text": null}), "has no text"),
            (json!({"x": null}), "x"),
        ] {
            let err = canvas_edit(&ctx, &uuid, ops(json!([{"kind": "updateNode", "id": "a", "fields": fields}])), None)
                .unwrap_err();
            assert!(err.starts_with("operations[0] (updateNode): ") && err.contains(expect), "{err}");
        }
        assert_eq!(file(&ctx, &uuid), before);
    }

    #[test]
    fn remove_node_drops_its_edges() {
        let (_tmp, ctx) = test_vault();
        let uuid = board(&ctx);
        canvas_edit(&ctx, &uuid, ops(json!([{"kind": "removeNode", "id": "a"}])), None).unwrap();
        let canvas = canvas_read(&ctx, &uuid).unwrap().canvas;
        assert_eq!(canvas.nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["b"]);
        assert!(canvas.edges.is_empty());
    }

    #[test]
    fn update_and_remove_edge() {
        let (_tmp, ctx) = test_vault();
        let uuid = board(&ctx);
        canvas_edit(&ctx, &uuid, ops(json!([{"kind": "updateEdge", "id": "e", "fields": {"label": null, "toEnd": "none"}}])), None)
            .unwrap();
        let e = canvas_read(&ctx, &uuid).unwrap().canvas.edge("e").unwrap().clone();
        assert_eq!((e.label, e.to_end.as_deref()), (None, Some("none")));
        let err = canvas_edit(&ctx, &uuid, ops(json!([{"kind": "updateEdge", "id": "e", "fields": {"toNode": "zz"}}])), None)
            .unwrap_err();
        assert!(err.contains("\"zz\" is not on the canvas"), "{err}");
        canvas_edit(&ctx, &uuid, ops(json!([{"kind": "removeEdge", "id": "e"}])), None).unwrap();
        assert!(canvas_read(&ctx, &uuid).unwrap().canvas.edges.is_empty());
        let err = canvas_edit(&ctx, &uuid, ops(json!([{"kind": "removeEdge", "id": "e"}])), None).unwrap_err();
        assert!(err.contains("no edge \"e\""), "{err}");
    }

    #[test]
    fn one_bad_operation_leaves_the_canvas_unchanged_and_is_named() {
        let (_tmp, ctx) = test_vault();
        let uuid = board(&ctx);
        let before = file(&ctx, &uuid);
        let err = canvas_edit(
            &ctx,
            &uuid,
            ops(json!([
                {"kind": "updateNode", "id": "a", "fields": {"x": 50}},
                {"kind": "addEdge", "edge": {"fromNode": "a", "toNode": "ghost"}},
                {"kind": "removeNode", "id": "b"}
            ])),
            None,
        )
        .unwrap_err();
        assert!(err.starts_with("operations[1] (addEdge): "), "{err}");
        assert!(err.contains("\"ghost\""), "{err}");
        assert_eq!(file(&ctx, &uuid), before);
        let dup = canvas_edit(
            &ctx,
            &uuid,
            ops(json!([{"kind": "addNode", "node": {"id": "a", "type": "group", "x": 0, "y": 0, "width": 1, "height": 1}}])),
            None,
        )
        .unwrap_err();
        assert!(dup.contains("already a node \"a\""), "{dup}");
        assert_eq!(file(&ctx, &uuid), before);
    }

    #[test]
    fn a_stale_base_version_is_refused() {
        let (_tmp, ctx) = test_vault();
        let uuid = canvas_create(&ctx, "Map", None).unwrap();
        let old = canvas_read(&ctx, &uuid).unwrap().version;
        board_on(&ctx, &uuid);
        let before = file(&ctx, &uuid);
        let err = canvas_edit(&ctx, &uuid, ops(json!([{"kind": "removeNode", "id": "a"}])), Some(&old)).unwrap_err();
        assert!(err.starts_with(STALE_VERSION), "{err}");
        assert_eq!(file(&ctx, &uuid), before);
    }

    fn board_on(ctx: &CerboContext, uuid: &str) {
        let node = json!({"id": "a", "type": "group", "x": 0, "y": 0, "width": 1, "height": 1});
        canvas_edit(ctx, uuid, ops(json!([{"kind": "addNode", "node": node}])), None).unwrap();
    }

    #[test]
    fn a_note_cannot_be_edited_as_a_canvas() {
        let (_tmp, ctx) = test_vault();
        let note = crate::object::object_create(&ctx, None, crate::object::ObjectType::Note, "Ann".into()).unwrap();
        let err = canvas_edit(&ctx, &note, Vec::new(), None).unwrap_err();
        assert!(err.contains("is a note, not a canvas"), "{err}");
    }

    #[test]
    fn ops_have_their_json_names() {
        let op = CanvasOp::RemoveNode { id: "a".into() };
        assert_eq!(serde_json::to_value(&op).unwrap(), json!({"kind": "removeNode", "id": "a"}));
        assert_eq!(op.name(), "removeNode");
    }
}
