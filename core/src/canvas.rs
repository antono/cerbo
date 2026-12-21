//! Canvases: an object of type `Canvas` (`cerbo:Canvas`) that lays cards out
//! on a board and links them with edges (spec `canvas-object`):
//!
//! ```text
//! vault/<uuid>/
//!   meta.ttl      title and type, like every object
//!   canvas.json   the board, in JSON Canvas 1.0 (https://jsoncanvas.org)
//! ```
//!
//! A node (card) is `text`, `file` (a vault object as `cerbo:///<uuid>`),
//! `link` (a URL) or `group`; nodes and edges keep every field they carry,
//! known or not ([`Node::extra`], [`Edge::extra`]). The node array order is
//! the z-order and is never changed.
//!
//! Every write produces one canonical form (design D2,
//! [`Canvas::to_canonical_json`]): `nodes` then `edges`, one node or edge per
//! line, known keys in JSON Canvas order and other keys after them by name,
//! so a changed card is one changed line in history. Writes are validated
//! ([`Canvas::validate`]); changes go through [`crate::canvas_edit`].
//!
//! The `version` of a canvas is a fingerprint of its `canvas.json`
//! ([`canvas_version`]); a write built on an older read passes it as
//! `base_version` and is refused when the file changed since.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::CerboContext;
use crate::object::{object_path, ObjectMeta, ObjectType};

/// File name of the board inside a canvas's object directory.
pub const CANVAS_FILE: &str = "canvas.json";

/// The sides an edge may leave or reach a card by.
pub const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];
/// The ends an edge may have.
pub const ENDS: [&str; 2] = ["none", "arrow"];
/// How a group's background image is laid out.
pub const BACKGROUND_STYLES: [&str; 3] = ["cover", "ratio", "repeat"];

/// One write at a time, so a read-change-write never loses another's change.
pub(crate) static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// The kind of a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeType {
    /// Markdown in `text`.
    Text,
    /// A vault object in `file` (`cerbo:///<uuid>`), optionally a `subpath`.
    File,
    /// A web page in `url`.
    Link,
    /// A box around other cards, optionally with a `label` and a background.
    Group,
}

impl NodeType {
    pub fn as_str(&self) -> &'static str {
        match self {
            NodeType::Text => "text",
            NodeType::File => "file",
            NodeType::Link => "link",
            NodeType::Group => "group",
        }
    }
}

/// A card. Coordinates and sizes are pixels; whole numbers are written
/// without a fraction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    /// Empty only in an edit that asks for a new id.
    #[serde(default)]
    pub id: String,
    #[serde(rename = "type")]
    pub node_type: NodeType,
    #[serde(serialize_with = "number")]
    pub x: f64,
    #[serde(serialize_with = "number")]
    pub y: f64,
    #[serde(serialize_with = "number")]
    pub width: f64,
    #[serde(serialize_with = "number")]
    pub height: f64,
    /// A preset `"1"`–`"6"` or a hex colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subpath: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default, rename = "backgroundStyle", skip_serializing_if = "Option::is_none")]
    pub background_style: Option<String>,
    /// Every field JSON Canvas 1.0 does not define, kept as it is.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Node {
    /// The uuid of the vault object a `file` card names, lowercase; `None`
    /// for other cards and for a `file` that is not a `cerbo:///<uuid>` link.
    pub fn object_uuid(&self) -> Option<String> {
        (self.node_type == NodeType::File)
            .then(|| self.file.as_deref().and_then(crate::database::page_link_uuid))
            .flatten()
    }
}

/// A line between two cards.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    /// Empty only in an edit that asks for a new id.
    #[serde(default)]
    pub id: String,
    #[serde(rename = "fromNode")]
    pub from_node: String,
    #[serde(default, rename = "fromSide", skip_serializing_if = "Option::is_none")]
    pub from_side: Option<String>,
    /// `none` (the default) or `arrow`.
    #[serde(default, rename = "fromEnd", skip_serializing_if = "Option::is_none")]
    pub from_end: Option<String>,
    #[serde(rename = "toNode")]
    pub to_node: String,
    #[serde(default, rename = "toSide", skip_serializing_if = "Option::is_none")]
    pub to_side: Option<String>,
    /// `arrow` (the default) or `none`.
    #[serde(default, rename = "toEnd", skip_serializing_if = "Option::is_none")]
    pub to_end: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Every field JSON Canvas 1.0 does not define, kept as it is.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A board: JSON Canvas 1.0. `Canvas::default()` is the empty board.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Canvas {
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub edges: Vec<Edge>,
    /// Top-level fields other than `nodes` and `edges`, kept as they are.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// The known keys of a node and of an edge, in the order the canonical form
/// writes them (JSON Canvas 1.0 order).
const NODE_KEYS: [&str; 14] = [
    "id", "type", "x", "y", "width", "height", "color", "text", "file", "subpath", "url", "label", "background",
    "backgroundStyle",
];
const EDGE_KEYS: [&str; 9] = ["id", "fromNode", "fromSide", "fromEnd", "toNode", "toSide", "toEnd", "color", "label"];

impl Canvas {
    /// Parse `canvas.json` text. Only the structure is checked here (JSON,
    /// node types, the fields every node and edge must have); see
    /// [`Canvas::validate`] for the rest.
    pub fn from_json(text: &str) -> Result<Canvas, String> {
        serde_json::from_str(text).map_err(|e| format!("{CANVAS_FILE} is not valid JSON Canvas: {e}"))
    }

    /// The canonical file form (design D2): `nodes` then `edges`, one node or
    /// edge per line in array order, known keys first in JSON Canvas order,
    /// other keys after by name (also inside nested values), trailing newline.
    pub fn to_canonical_json(&self) -> String {
        let mut out = String::from("{\n");
        let nodes: Vec<String> = self.nodes.iter().map(|n| object_line(n, &NODE_KEYS)).collect();
        let edges: Vec<String> = self.edges.iter().map(|e| object_line(e, &EDGE_KEYS)).collect();
        out.push_str(&array_field("nodes", &nodes));
        out.push_str(",\n");
        out.push_str(&array_field("edges", &edges));
        for (key, value) in &self.extra {
            out.push_str(",\n");
            out.push_str(&json_string(key));
            out.push_str(": ");
            out.push_str(&canonical_value(value));
        }
        out.push_str("\n}\n");
        out
    }

    /// Check what a stored canvas must hold (spec "Valid canvas"): node and
    /// edge ids present and unique, each edge between nodes on the canvas,
    /// each node with its type's field (`text`, `file`, `url`), sides, ends
    /// and background styles from JSON Canvas. The error names the node or
    /// edge.
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        for node in &self.nodes {
            if node.id.is_empty() {
                return Err("a node has no id".into());
            }
            if !ids.insert(node.id.as_str()) {
                return Err(format!("two nodes have the id {:?}", node.id));
            }
            let required = match node.node_type {
                NodeType::Text => Some(("text", node.text.is_some())),
                NodeType::File => Some(("file", node.file.is_some())),
                NodeType::Link => Some(("url", node.url.is_some())),
                NodeType::Group => None,
            };
            if let Some((field, false)) = required {
                return Err(format!("{} node {:?} has no {field}", node.node_type.as_str(), node.id));
            }
            for (name, value) in [("x", node.x), ("y", node.y), ("width", node.width), ("height", node.height)] {
                if !value.is_finite() {
                    return Err(format!("node {:?} has no valid {name}", node.id));
                }
            }
            check_one_of(&format!("node {:?}", node.id), "backgroundStyle", &node.background_style, &BACKGROUND_STYLES)?;
        }
        let mut edge_ids = HashSet::new();
        for edge in &self.edges {
            if edge.id.is_empty() {
                return Err("an edge has no id".into());
            }
            if !edge_ids.insert(edge.id.as_str()) {
                return Err(format!("two edges have the id {:?}", edge.id));
            }
            let name = format!("edge {:?}", edge.id);
            for (field, node) in [("fromNode", &edge.from_node), ("toNode", &edge.to_node)] {
                if !ids.contains(node.as_str()) {
                    return Err(format!("{name}: its {field} {node:?} is not on the canvas"));
                }
            }
            check_one_of(&name, "fromSide", &edge.from_side, &SIDES)?;
            check_one_of(&name, "toSide", &edge.to_side, &SIDES)?;
            check_one_of(&name, "fromEnd", &edge.from_end, &ENDS)?;
            check_one_of(&name, "toEnd", &edge.to_end, &ENDS)?;
        }
        Ok(())
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn edge(&self, id: &str) -> Option<&Edge> {
        self.edges.iter().find(|e| e.id == id)
    }
}

fn check_one_of(item: &str, field: &str, value: &Option<String>, allowed: &[&str]) -> Result<(), String> {
    match value {
        Some(v) if !allowed.contains(&v.as_str()) => {
            Err(format!("{item}: {field} {v:?} is not one of {}", allowed.join(", ")))
        }
        _ => Ok(()),
    }
}

/// `"name": [` the lines `]`, or `"name": []` when there are none.
fn array_field(name: &str, lines: &[String]) -> String {
    if lines.is_empty() {
        return format!("\"{name}\": []");
    }
    format!("\"{name}\": [\n{}\n]", lines.join(",\n"))
}

/// One node or edge as one line: `known` keys in their order, then the
/// others by name.
fn object_line(item: &impl Serialize, known: &[&str]) -> String {
    let Ok(Value::Object(map)) = serde_json::to_value(item) else {
        unreachable!("nodes and edges serialise to objects")
    };
    let keys = known
        .iter()
        .filter(|k| map.contains_key(**k))
        .copied()
        .chain({
            let mut rest: Vec<&str> = map.keys().map(String::as_str).filter(|k| !known.contains(k)).collect();
            rest.sort();
            rest
        });
    let fields: Vec<String> = keys.map(|k| format!("{}:{}", json_string(k), canonical_value(&map[k]))).collect();
    format!("{{{}}}", fields.join(","))
}

/// Compact JSON with object keys sorted at every level, so the same value
/// always gives the same text.
fn canonical_value(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let fields: Vec<String> =
                keys.into_iter().map(|k| format!("{}:{}", json_string(k), canonical_value(&map[k]))).collect();
            format!("{{{}}}", fields.join(","))
        }
        Value::Array(items) => format!("[{}]", items.iter().map(canonical_value).collect::<Vec<_>>().join(",")),
        other => other.to_string(),
    }
}

fn json_string(s: &str) -> String {
    Value::String(s.to_string()).to_string()
}

/// Write whole numbers without a fraction (`250`, not `250.0`).
fn number<S: serde::Serializer>(value: &f64, s: S) -> Result<S::Ok, S::Error> {
    if value.fract() == 0.0 && value.abs() < 9.0e15 {
        s.serialize_i64(*value as i64)
    } else {
        s.serialize_f64(*value)
    }
}

/// The `version` of a canvas file's text: 16 hex digits of its SHA-256.
/// Pass it back as `base_version` to refuse a write built on an older read.
pub fn canvas_version(text: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(text.as_bytes());
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// A canvas as clients read it: the object, the `version` of its file, and
/// the board (`nodes`, `edges` and any other top-level field, side by side).
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasObject {
    pub uuid: String,
    pub title: String,
    pub version: String,
    pub canvas: Canvas,
}

/// The object's own keys in a read result. A board's top-level field of the
/// same name (another tool may write `"version": "1.0"`) stays in the file
/// but is left out of the result, so it cannot hide the object's value.
const OBJECT_KEYS: [&str; 3] = ["uuid", "title", "version"];

impl Serialize for CanvasObject {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let extra: Vec<_> = self.canvas.extra.iter().filter(|(k, _)| !OBJECT_KEYS.contains(&k.as_str())).collect();
        let mut map = s.serialize_map(Some(5 + extra.len()))?;
        map.serialize_entry("uuid", &self.uuid)?;
        map.serialize_entry("title", &self.title)?;
        map.serialize_entry("version", &self.version)?;
        map.serialize_entry("nodes", &self.canvas.nodes)?;
        map.serialize_entry("edges", &self.canvas.edges)?;
        for (key, value) in extra {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

/// Read canvas `uuid`: refused when the object is not a canvas (the error
/// names what it is) or its file is not a valid canvas. A missing
/// `canvas.json` reads as an empty board. Reading never changes the file.
pub fn canvas_read(ctx: &CerboContext, uuid: &str) -> Result<CanvasObject, String> {
    let uuid = canvas_id(uuid)?;
    canvas_read_at(&object_path(ctx, &uuid), &uuid)
}

/// [`canvas_read`] of the canvas `uuid` in object directory `dir`; the
/// semantic index reads canvases this way, without a context.
pub fn canvas_read_at(dir: &Path, uuid: &str) -> Result<CanvasObject, String> {
    let meta = ObjectMeta::read_from_file(&dir.join("meta.ttl")).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("object {uuid} not found"),
        _ => format!("canvas {uuid}: {e}"),
    })?;
    if meta.object_type != ObjectType::Canvas {
        return Err(format!("{uuid} is a {}, not a canvas", meta.object_type.label().to_lowercase()));
    }
    let text = match std::fs::read_to_string(dir.join(CANVAS_FILE)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Canvas::default().to_canonical_json(),
        Err(e) => return Err(format!("canvas {uuid}: {CANVAS_FILE}: {e}")),
    };
    let canvas = Canvas::from_json(&text).map_err(|e| format!("canvas {uuid}: {e}"))?;
    canvas.validate().map_err(|e| format!("canvas {uuid}: {CANVAS_FILE}: {e}"))?;
    Ok(CanvasObject { uuid: uuid.to_string(), title: meta.title, version: canvas_version(&text), canvas })
}

/// Replace the board of canvas `uuid` with `canvas`, in canonical form, and
/// reindex it. Refused, with the file unchanged, when the object is not a
/// canvas, `canvas` is not valid, or `base_version` is given and is not the
/// file's version any more. Returns the canvas as written.
pub fn canvas_write(
    ctx: &CerboContext,
    uuid: &str,
    canvas: &Canvas,
    base_version: Option<&str>,
) -> Result<CanvasObject, String> {
    let uuid = canvas_id(uuid)?;
    let result = {
        let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let current = canvas_read(ctx, &uuid)?;
        check_version(&current, base_version)?;
        write_unlocked(ctx, &current, canvas.clone())
    };
    crate::object::sync_index(ctx, &uuid);
    result
}

/// Refuse when `base_version` is given and is not `current`'s version.
pub(crate) fn check_version(current: &CanvasObject, base_version: Option<&str>) -> Result<(), String> {
    match base_version {
        Some(v) if v != current.version => Err(format!(
            "{STALE_VERSION}: canvas {} is at version {}, not {v}; read it again and redo the change",
            current.uuid, current.version
        )),
        _ => Ok(()),
    }
}

/// How an error refusing a stale `base_version` starts, so callers can tell
/// it from other errors.
pub const STALE_VERSION: &str = "the canvas changed since it was read";

/// Validate and write `canvas` as the board of `current`; the caller holds
/// [`WRITE_LOCK`] and reindexes.
pub(crate) fn write_unlocked(
    ctx: &CerboContext,
    current: &CanvasObject,
    canvas: Canvas,
) -> Result<CanvasObject, String> {
    canvas.validate()?;
    let text = canvas.to_canonical_json();
    crate::fsio::write_atomic_str(&object_path(ctx, &current.uuid).join(CANVAS_FILE), &text)
        .map_err(|e| format!("canvas {}: {CANVAS_FILE}: {e}", current.uuid))?;
    Ok(CanvasObject { uuid: current.uuid.clone(), title: current.title.clone(), version: canvas_version(&text), canvas })
}

/// Create an empty canvas titled `title` in folder `virtual_path` (spec
/// `canvas-object`, "Canvas storage"). Returns its id.
pub fn canvas_create(ctx: &CerboContext, title: &str, virtual_path: Option<String>) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("the title must not be empty".to_string());
    }
    let path = virtual_path.filter(|p| !p.is_empty());
    if let Some(p) = &path {
        crate::vault::validate_virtual_path(p).map_err(|e| format!("invalid virtualPath {p:?}: {e}"))?;
    }
    let uuid = crate::object::object_create(ctx, None, ObjectType::Canvas, title.to_string())?;
    if path.is_some() {
        crate::page::page_update_virtual_path(ctx, uuid.clone(), path)?;
    }
    Ok(uuid)
}

/// A canvas id, lowercase and hyphenated.
pub(crate) fn canvas_id(uuid: &str) -> Result<String, String> {
    Uuid::parse_str(uuid).map(|u| u.hyphenated().to_string()).map_err(|_| format!("not a canvas id: {uuid}"))
}

#[cfg(test)]
// Fixtures write files directly; the atomic-write rule guards vault code, not setup.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    fn test_vault() -> (tempfile::TempDir, CerboContext) {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("v");
        crate::layout::make_test_vault(&dir);
        let ctx = CerboContext { config_dir: dir, cache_dir: tmp.path().join("cache") };
        (tmp, ctx)
    }

    const NOTE: &str = "00000000-0000-4000-8000-000000000137";

    fn sample() -> &'static str {
        r##"{"edges":[{"toNode":"b","id":"e1","fromNode":"a","label":"schema:about","x-weight":{"z":1,"a":[2,{"d":1,"c":2}]}}],
"nodes":[
 {"type":"text","text":"Idea","id":"a","x":0,"y":0,"width":250,"height":60,"zeta":true,"alpha":"kept"},
 {"id":"b","type":"file","file":"cerbo:///00000000-0000-4000-8000-000000000137","x":300.5,"y":-20,"width":400,"height":400,"color":"4"},
 {"id":"g","type":"group","x":-50,"y":-50,"width":900,"height":600,"label":"Box","backgroundStyle":"cover"}
],"version":"1.0"}"##
    }

    #[test]
    fn the_canonical_form_has_one_line_per_node_and_edge_in_order() {
        let canvas = Canvas::from_json(sample()).unwrap();
        assert_eq!(
            canvas.to_canonical_json(),
            r##"{
"nodes": [
{"id":"a","type":"text","x":0,"y":0,"width":250,"height":60,"text":"Idea","alpha":"kept","zeta":true},
{"id":"b","type":"file","x":300.5,"y":-20,"width":400,"height":400,"color":"4","file":"cerbo:///00000000-0000-4000-8000-000000000137"},
{"id":"g","type":"group","x":-50,"y":-50,"width":900,"height":600,"label":"Box","backgroundStyle":"cover"}
],
"edges": [
{"id":"e1","fromNode":"a","toNode":"b","label":"schema:about","x-weight":{"a":[2,{"c":2,"d":1}],"z":1}}
],
"version": "1.0"
}
"##
        );
    }

    #[test]
    fn a_round_trip_keeps_unknown_fields_and_order() {
        let canvas = Canvas::from_json(sample()).unwrap();
        let again = Canvas::from_json(&canvas.to_canonical_json()).unwrap();
        assert_eq!(again, canvas);
        assert_eq!(again.nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["a", "b", "g"]);
        assert_eq!(again.nodes[0].extra["alpha"], "kept");
        assert_eq!(again.edges[0].extra["x-weight"]["z"], 1);
        assert_eq!(again.extra["version"], "1.0");
        assert_eq!(again.to_canonical_json(), canvas.to_canonical_json());
    }

    #[test]
    fn a_top_level_version_field_does_not_hide_the_fingerprint() {
        let (_tmp, ctx) = test_vault();
        let uuid = canvas_create(&ctx, "Map", None).unwrap();
        let text = r#"{"nodes":[],"edges":[],"version":"1.0","title":"Other","uuid":"x","kept":1}"#;
        std::fs::write(object_path(&ctx, &uuid).join(CANVAS_FILE), text).unwrap();
        let read = canvas_read(&ctx, &uuid).unwrap();
        let json = serde_json::to_string(&read).unwrap();
        assert_eq!(json.matches("\"version\"").count(), 1, "{json}");
        let value: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["version"], canvas_version(text));
        assert_eq!(value["title"], "Map");
        assert_eq!(value["uuid"], uuid.as_str());
        assert_eq!(value["kept"], 1);
        // The file's own field stays, and the fingerprint is accepted as base.
        assert_eq!(read.canvas.extra["version"], "1.0");
        canvas_write(&ctx, &uuid, &read.canvas, Some(&read.version)).unwrap();
        assert!(std::fs::read_to_string(object_path(&ctx, &uuid).join(CANVAS_FILE)).unwrap().contains("\"version\": \"1.0\""));
    }

    #[test]
    fn the_same_canvas_from_two_key_orders_gives_the_same_bytes() {
        let one = r#"{"nodes":[{"id":"a","type":"link","url":"https://example.org","x":1,"y":2,"width":3,"height":4,"m":{"b":1,"a":2}}],"edges":[]}"#;
        let two = r#"{"edges":[],"nodes":[{"m":{"a":2,"b":1},"height":4,"width":3,"y":2,"x":1,"url":"https://example.org","type":"link","id":"a"}]}"#;
        let a = Canvas::from_json(one).unwrap().to_canonical_json();
        assert_eq!(a, Canvas::from_json(two).unwrap().to_canonical_json());
        assert_eq!(a.lines().count(), 6, "{a}");
    }

    #[test]
    fn the_empty_canvas() {
        assert_eq!(Canvas::default().to_canonical_json(), "{\n\"nodes\": [],\n\"edges\": []\n}\n");
        assert_eq!(Canvas::from_json("{}").unwrap(), Canvas::default());
    }

    #[test]
    fn a_file_card_names_its_object() {
        let canvas = Canvas::from_json(sample()).unwrap();
        assert_eq!(canvas.node("b").unwrap().object_uuid().as_deref(), Some(NOTE));
        assert_eq!(canvas.node("a").unwrap().object_uuid(), None);
    }

    fn invalid(json: &str) -> String {
        Canvas::from_json(json).and_then(|c| c.validate()).unwrap_err()
    }

    #[test]
    fn each_invalid_case_is_refused() {
        let n = |id: &str| format!(r#"{{"id":"{id}","type":"group","x":0,"y":0,"width":1,"height":1}}"#);
        let e = |id: &str, to: &str| format!(r#"{{"id":"{id}","fromNode":"a","toNode":"{to}"}}"#);
        let board = |nodes: &[String], edges: &[String]| {
            format!(r#"{{"nodes":[{}],"edges":[{}]}}"#, nodes.join(","), edges.join(","))
        };
        assert!(invalid(&board(&[n("a"), n("a")], &[])).contains("two nodes have the id \"a\""));
        assert!(invalid(&board(&[n("a"), n("b")], &[e("e", "b"), e("e", "a")])).contains("two edges have the id \"e\""));
        let missing = invalid(&board(&[n("a")], &[e("e1", "zz")]));
        assert!(missing.contains("edge \"e1\"") && missing.contains("\"zz\""), "{missing}");
        assert!(invalid(&board(&[n("")], &[])).contains("no id"));
        let text = r#"{"nodes":[{"id":"t","type":"text","x":0,"y":0,"width":1,"height":1}]}"#;
        assert!(invalid(text).contains("text node \"t\" has no text"));
        let file = r#"{"nodes":[{"id":"f","type":"file","x":0,"y":0,"width":1,"height":1}]}"#;
        assert!(invalid(file).contains("has no file"));
        let link = r#"{"nodes":[{"id":"l","type":"link","x":0,"y":0,"width":1,"height":1}]}"#;
        assert!(invalid(link).contains("has no url"));
        assert!(invalid(r#"{"nodes":[{"id":"a","type":"text","text":"","y":0,"width":1,"height":1}]}"#).contains("x"));
        assert!(invalid(r#"{"nodes":[{"id":"a","type":"sketch","x":0,"y":0,"width":1,"height":1}]}"#).contains("sketch"));
        let side = board(&[n("a")], &[r#"{"id":"e","fromNode":"a","toNode":"a","toSide":"middle"}"#.into()]);
        assert!(invalid(&side).contains("toSide"));
        assert!(invalid("[1,2]").contains("not valid JSON Canvas"));
    }

    #[test]
    fn versions_follow_the_text() {
        let v = canvas_version("{}");
        assert_eq!(v.len(), 16);
        assert!(v.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(v, canvas_version("{}"));
        assert_ne!(v, canvas_version("{ }"));
    }

    #[test]
    fn a_new_canvas_is_empty_with_its_class_and_folder() {
        let (_tmp, ctx) = test_vault();
        let uuid = canvas_create(&ctx, "Dashin map", Some("projects/2026".into())).unwrap();
        let dir = object_path(&ctx, &uuid);
        let meta = std::fs::read_to_string(dir.join("meta.ttl")).unwrap();
        assert!(meta.contains("Canvas") && meta.contains("Dashin map"), "{meta}");
        let meta = ObjectMeta::read_from_file(&dir.join("meta.ttl")).unwrap();
        assert_eq!((meta.object_type, meta.virtual_path.as_deref()), (ObjectType::Canvas, Some("projects/2026")));
        assert_eq!(std::fs::read_to_string(dir.join(CANVAS_FILE)).unwrap(), Canvas::default().to_canonical_json());
        assert!(!dir.join("page.md").exists());
        let read = canvas_read(&ctx, &uuid).unwrap();
        assert_eq!((read.title.as_str(), read.canvas.nodes.len(), read.canvas.edges.len()), ("Dashin map", 0, 0));
        assert!(canvas_create(&ctx, " ", None).is_err());
        assert!(canvas_create(&ctx, "X", Some("/bad".into())).is_err());
    }

    #[test]
    fn object_create_of_a_canvas_writes_an_empty_board() {
        let (_tmp, ctx) = test_vault();
        let uuid = crate::object::object_create(&ctx, None, ObjectType::Canvas, "Board".into()).unwrap();
        let text = std::fs::read_to_string(object_path(&ctx, &uuid).join(CANVAS_FILE)).unwrap();
        assert_eq!(Canvas::from_json(&text).unwrap(), Canvas::default());
    }

    #[test]
    fn reading_a_note_as_a_canvas_says_what_it_is() {
        let (_tmp, ctx) = test_vault();
        let note = crate::object::object_create(&ctx, None, ObjectType::Note, "Ann".into()).unwrap();
        assert_eq!(canvas_read(&ctx, &note).unwrap_err(), format!("{note} is a note, not a canvas"));
        assert!(canvas_read(&ctx, "137").unwrap_err().contains("not a canvas id"));
    }

    #[test]
    fn an_invalid_stored_canvas_is_reported_and_left_alone() {
        let (_tmp, ctx) = test_vault();
        let uuid = canvas_create(&ctx, "Map", None).unwrap();
        let path = object_path(&ctx, &uuid).join(CANVAS_FILE);
        std::fs::write(&path, "{\"nodes\": [oops").unwrap();
        assert!(canvas_read(&ctx, &uuid).unwrap_err().contains("not valid JSON Canvas"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"nodes\": [oops");
    }

    #[test]
    fn a_write_is_canonical_validated_and_checks_the_version() {
        let (_tmp, ctx) = test_vault();
        let uuid = canvas_create(&ctx, "Map", None).unwrap();
        let path = object_path(&ctx, &uuid).join(CANVAS_FILE);
        let before = canvas_read(&ctx, &uuid).unwrap();
        let board = Canvas::from_json(sample()).unwrap();

        let written = canvas_write(&ctx, &uuid, &board, Some(&before.version)).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, board.to_canonical_json());
        assert_eq!(written.version, canvas_version(&text));
        assert_eq!(canvas_read(&ctx, &uuid).unwrap().canvas, board);

        // A stale version and an invalid board leave the file as it is.
        let stale = canvas_write(&ctx, &uuid, &Canvas::default(), Some(&before.version)).unwrap_err();
        assert!(stale.starts_with(STALE_VERSION), "{stale}");
        let mut bad = board.clone();
        bad.edges[0].to_node = "nowhere".into();
        let err = canvas_write(&ctx, &uuid, &bad, None).unwrap_err();
        assert!(err.contains("edge \"e1\""), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }
}
