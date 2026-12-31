//! The board as data: what a change means for the stored canvas, which cards
//! move together, and how a deletion or a new card changes it.

use cerbo_core::canvas::{Canvas, Edge, Node, NodeType, STALE_VERSION};
use cerbo_core::canvas_edit::CanvasOp;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// What is selected, by id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    pub cards: BTreeSet<String>,
    pub edges: BTreeSet<String>,
}

impl Selection {
    pub fn card(id: &str) -> Self {
        Self { cards: BTreeSet::from([id.to_owned()]), ..Self::default() }
    }

    pub fn edge(id: &str) -> Self {
        Self { edges: BTreeSet::from([id.to_owned()]), ..Self::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty() && self.edges.is_empty()
    }

    /// The id of the only thing selected, when it is a card.
    pub fn only_card(&self) -> Option<&str> {
        (self.cards.len() == 1 && self.edges.is_empty()).then(|| self.cards.first().map(String::as_str)).flatten()
    }

    pub fn only_edge(&self) -> Option<&str> {
        (self.edges.len() == 1 && self.cards.is_empty()).then(|| self.edges.first().map(String::as_str)).flatten()
    }

    /// Forget what is not on the board any more.
    pub fn keep_on(&mut self, board: &Canvas) {
        self.cards.retain(|id| board.node(id).is_some());
        self.edges.retain(|id| board.edge(id).is_some());
    }
}

/// An id for a new card or edge: 16 hex digits.
pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..16].to_owned()
}

/// Whether a save was refused because the canvas changed since it was read.
pub fn is_stale(error: &str) -> bool {
    error.starts_with(STALE_VERSION)
}

fn contains(outer: &Node, inner: &Node) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

fn area(node: &Node) -> f64 {
    node.width * node.height
}

/// The group each card is in: the smallest one that holds all of it. A group is
/// only in a larger one, so two equal groups are never in each other.
pub fn group_parents(nodes: &[Node]) -> BTreeMap<String, String> {
    let groups: Vec<&Node> = nodes.iter().filter(|n| n.node_type == NodeType::Group).collect();
    let parent = |node: &Node| {
        groups
            .iter()
            .filter(|g| g.id != node.id && contains(g, node))
            .filter(|g| node.node_type != NodeType::Group || area(g) > area(node))
            .min_by(|a, b| area(a).total_cmp(&area(b)))
            .map(|g| g.id.clone())
    };
    nodes.iter().filter_map(|n| Some((n.id.clone(), parent(n)?))).collect()
}

/// `cards` and every card inside the groups among them.
pub fn with_contents(nodes: &[Node], cards: &BTreeSet<String>) -> BTreeSet<String> {
    let parents = group_parents(nodes);
    let inside = |id: &str| {
        let (mut at, mut seen) = (id, HashSet::new());
        loop {
            if cards.contains(at) {
                return true;
            }
            match parents.get(at) {
                Some(parent) if seen.insert(at) => at = parent,
                _ => return false,
            }
        }
    };
    nodes.iter().filter(|n| inside(&n.id)).map(|n| n.id.clone()).collect()
}

/// The order cards are drawn in, as indexes: groups first, the largest at the
/// back, then the others as stored.
pub fn draw_order(nodes: &[Node]) -> Vec<usize> {
    let is_group = |i: &usize| nodes[*i].node_type == NodeType::Group;
    let (mut groups, others): (Vec<usize>, Vec<usize>) = (0..nodes.len()).partition(is_group);
    groups.sort_by(|a, b| area(&nodes[*b]).total_cmp(&area(&nodes[*a])));
    groups.extend(others);
    groups
}

/// The board without some cards and edges, and without every edge of a removed
/// card. Cards inside a removed group stay where they are.
pub fn without(board: &Canvas, gone: &Selection) -> Canvas {
    let mut board = board.clone();
    board.nodes.retain(|n| !gone.cards.contains(&n.id));
    board.edges.retain(|e| {
        !gone.edges.contains(&e.id) && !gone.cards.contains(&e.from_node) && !gone.cards.contains(&e.to_node)
    });
    board
}

/// The stored number when only noise differs, else whole pixels.
fn pixels(now: f64, stored: Option<f64>) -> f64 {
    match stored {
        Some(stored) if (stored - now).abs() < 1e-6 => stored,
        _ => now.round(),
    }
}

/// `node` as it is saved: whole pixels, except where nothing moved.
fn saved(node: &Node, base: Option<&Node>) -> Node {
    Node {
        x: pixels(node.x, base.map(|b| b.x)),
        y: pixels(node.y, base.map(|b| b.y)),
        width: pixels(node.width, base.map(|b| b.width)),
        height: pixels(node.height, base.map(|b| b.height)),
        ..node.clone()
    }
}

/// The fields that differ; a removed one is `null`.
fn changed(before: serde_json::Result<Value>, after: serde_json::Result<Value>) -> Map<String, Value> {
    let object = |v: serde_json::Result<Value>| match v {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    };
    let (before, mut after) = (object(before), object(after));
    for key in before.keys() {
        after.entry(key.clone()).or_insert(Value::Null);
    }
    after.retain(|key, value| before.get(key) != Some(value));
    after
}

/// The fewest operations that turn `base` into `now`. Fields this program does
/// not know are never named, so they stay.
pub fn board_ops(base: &Canvas, now: &Canvas) -> Vec<CanvasOp> {
    let mut ops = Vec::new();
    let gone: HashSet<&str> = base.nodes.iter().filter(|n| now.node(&n.id).is_none()).map(|n| n.id.as_str()).collect();
    for edge in &base.edges {
        let with_card = gone.contains(edge.from_node.as_str()) || gone.contains(edge.to_node.as_str());
        if now.edge(&edge.id).is_none() && !with_card {
            ops.push(CanvasOp::RemoveEdge { id: edge.id.clone() });
        }
    }
    ops.extend(
        base.nodes.iter().filter(|n| gone.contains(n.id.as_str())).map(|n| CanvasOp::RemoveNode { id: n.id.clone() }),
    );

    let mut updates = Vec::new();
    for node in &now.nodes {
        let stored = base.node(&node.id);
        let node = saved(node, stored);
        let Some(stored) = stored else {
            ops.push(CanvasOp::AddNode { node });
            continue;
        };
        let fields = changed(serde_json::to_value(stored), serde_json::to_value(&node));
        if !fields.is_empty() {
            updates.push(CanvasOp::UpdateNode { id: node.id, fields });
        }
    }
    ops.append(&mut updates);
    for edge in &now.edges {
        // An edge of a card that is gone went with it.
        if now.node(&edge.from_node).is_none() || now.node(&edge.to_node).is_none() {
            continue;
        }
        let Some(stored) = base.edge(&edge.id) else {
            ops.push(CanvasOp::AddEdge { edge: edge.clone() });
            continue;
        };
        let fields = changed(serde_json::to_value(stored), serde_json::to_value(edge));
        if !fields.is_empty() {
            updates.push(CanvasOp::UpdateEdge { id: edge.id.clone(), fields });
        }
    }
    ops.append(&mut updates);
    ops
}

/// A card with nothing in it yet.
pub fn blank_card(node_type: NodeType, size: (f64, f64), middle: (f64, f64)) -> Node {
    Node {
        id: new_id(),
        node_type,
        x: (middle.0 - size.0 / 2.0).round(),
        y: (middle.1 - size.1 / 2.0).round(),
        width: size.0,
        height: size.1,
        color: None,
        text: None,
        file: None,
        subpath: None,
        url: None,
        label: None,
        background: None,
        background_style: None,
        extra: BTreeMap::new(),
    }
}

pub fn new_edge(from: (&str, &str), to: (&str, &str)) -> Edge {
    Edge {
        id: new_id(),
        from_node: from.0.into(),
        from_side: Some(from.1.into()),
        from_end: None,
        to_node: to.0.into(),
        to_side: Some(to.1.into()),
        to_end: None,
        color: None,
        label: None,
        extra: BTreeMap::new(),
    }
}

/// The boards before and after each change the person made, so that it can be
/// taken back. An outside change ends it: its steps would undo the change of
/// somebody else.
#[derive(Debug, Default)]
pub struct Undo {
    past: Vec<Canvas>,
    future: Vec<Canvas>,
}

impl Undo {
    const STEPS: usize = 137;

    /// Remember the board before a change.
    pub fn push(&mut self, before: Canvas) {
        self.future.clear();
        self.past.push(before);
        if self.past.len() > Self::STEPS {
            self.past.remove(0);
        }
    }

    pub fn undo(&mut self, now: &Canvas) -> Option<Canvas> {
        let before = self.past.pop()?;
        self.future.push(now.clone());
        Some(before)
    }

    pub fn redo(&mut self, now: &Canvas) -> Option<Canvas> {
        let after = self.future.pop()?;
        self.past.push(now.clone());
        Some(after)
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn clear(&mut self) {
        self.past.clear();
        self.future.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::canvas_edit::apply_ops;
    use serde_json::json;

    /// A red group with two cards, a card outside, edges and unknown fields.
    fn board() -> Canvas {
        serde_json::from_value(json!({
            "nodes": [
                {"id": "idea", "type": "text", "x": 137.5, "y": 40.25, "width": 250, "height": 60, "text": "Idea", "future": {"a": 1}},
                {"id": "g", "type": "group", "x": 100, "y": 0, "width": 600, "height": 400, "color": "1", "label": "Inbox"},
                {"id": "ann", "type": "file", "x": 400, "y": 100, "width": 200, "height": 137, "file": "cerbo:///0137ab00-0000-4000-8000-000000000137"},
                {"id": "web", "type": "link", "x": 900, "y": 0, "width": 300, "height": 200, "url": "https://example.org"},
            ],
            "edges": [
                {"id": "e1", "fromNode": "idea", "fromSide": "right", "toNode": "ann", "toSide": "left", "label": "schema:about"},
                {"id": "e2", "fromNode": "ann", "toNode": "web", "toEnd": "none", "fromEnd": "arrow", "color": "#ff0000", "x_note": true},
            ],
        }))
        .unwrap()
    }

    fn node<'a>(board: &'a mut Canvas, id: &str) -> &'a mut Node {
        board.nodes.iter_mut().find(|n| n.id == id).unwrap()
    }

    /// The operations as JSON, after a check that they give the board.
    fn ops(now: &Canvas) -> Value {
        let ops = board_ops(&board(), now);
        let (saved, _) = apply_ops(&board(), ops.clone()).unwrap();
        assert_eq!(board_ops(&saved, now), [], "saving once is enough");
        serde_json::to_value(ops).unwrap()
    }

    fn ids(set: &[&str]) -> BTreeSet<String> {
        set.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn nothing_edited_nothing_saved() {
        assert_eq!(ops(&board()), json!([]));
        assert_eq!(board_ops(&Canvas::default(), &Canvas::default()), []);
    }

    #[test]
    fn a_move_is_one_update_in_whole_pixels() {
        let mut now = board();
        (node(&mut now, "web").x, node(&mut now, "web").y) = (1000.4, 137.0);
        assert_eq!(ops(&now), json!([{"kind": "updateNode", "id": "web", "fields": {"x": 1000, "y": 137}}]));
    }

    #[test]
    fn a_group_moves_with_what_is_wholly_in_it() {
        let mut now = board();
        assert_eq!(with_contents(&now.nodes, &ids(&["g"])), ids(&["ann", "g", "idea"]));
        assert_eq!(with_contents(&now.nodes, &ids(&["ann"])), ids(&["ann"]));
        for id in with_contents(&now.nodes, &ids(&["g"])) {
            node(&mut now, &id).x += 10.0;
        }
        let expected = json!([
            {"kind": "updateNode", "id": "idea", "fields": {"x": 148}},
            {"kind": "updateNode", "id": "g", "fields": {"x": 110}},
            {"kind": "updateNode", "id": "ann", "fields": {"x": 410}},
        ]);
        assert_eq!(ops(&now), expected);
    }

    #[test]
    fn a_resize_saves_width_and_height() {
        let mut now = board();
        (node(&mut now, "idea").width, node(&mut now, "idea").height) = (300.0, 90.0);
        assert_eq!(ops(&now), json!([{"kind": "updateNode", "id": "idea", "fields": {"width": 300, "height": 90}}]));
    }

    #[test]
    fn a_deleted_card_takes_its_edges_and_a_group_only_itself() {
        let now = without(&board(), &Selection::card("ann"));
        assert!(now.edges.is_empty());
        assert_eq!(ops(&now), json!([{"kind": "removeNode", "id": "ann"}]));
        let now = without(&board(), &Selection::card("g"));
        assert_eq!((now.node("ann").unwrap().x, now.edges.len()), (400.0, 2));
        assert_eq!(ops(&now), json!([{"kind": "removeNode", "id": "g"}]));
        let now = without(&board(), &Selection::edge("e1"));
        assert_eq!(ops(&now), json!([{"kind": "removeEdge", "id": "e1"}]));
    }

    #[test]
    fn a_new_card_comes_before_the_edge_to_it() {
        let mut now = board();
        let mut card = blank_card(NodeType::Text, (250.0, 60.0), (125.0, 530.0));
        card.text = Some("New".into());
        let edge = new_edge((&card.id, "right"), ("web", "left"));
        let expected = json!([
            {"kind": "addNode", "node": {"id": card.id, "type": "text", "x": 0, "y": 500, "width": 250, "height": 60, "text": "New"}},
            {"kind": "addEdge", "edge": {"id": edge.id, "fromNode": card.id, "fromSide": "right", "toNode": "web", "toSide": "left"}},
        ]);
        now.nodes.push(card);
        now.edges.push(edge);
        assert_eq!(ops(&now), expected);
    }

    #[test]
    fn a_removed_field_is_null_and_unknown_ones_stay() {
        let mut now = board();
        node(&mut now, "idea").text = Some("Better idea".into());
        node(&mut now, "idea").extra.clear();
        assert_eq!(
            ops(&now),
            json!([{"kind": "updateNode", "id": "idea", "fields": {"text": "Better idea", "future": null}}])
        );
        let mut now = board();
        now.edges[1].label = Some("schema:author".into());
        assert_eq!(ops(&now), json!([{"kind": "updateEdge", "id": "e2", "fields": {"label": "schema:author"}}]));
        let (saved, _) = apply_ops(&board(), board_ops(&board(), &now)).unwrap();
        assert_eq!(saved.edges[1].extra["x_note"], json!(true));
        let mut now = board();
        (now.edges[0].to_node, now.edges[0].to_side) = ("web".into(), Some("top".into()));
        assert_eq!(
            ops(&now),
            json!([{"kind": "updateEdge", "id": "e1", "fields": {"toNode": "web", "toSide": "top"}}])
        );
    }

    #[test]
    fn a_smaller_group_is_in_a_larger_one_and_twins_in_neither() {
        let group = |id: &str, at: f64, size: f64| Node {
            id: id.into(),
            ..blank_card(NodeType::Group, (size, size), (at + size / 2.0, at + size / 2.0))
        };
        let card = Node { id: "card".into(), ..blank_card(NodeType::Text, (10.0, 10.0), (25.0, 25.0)) };
        let nodes = [card, group("inner", 10.0, 100.0), group("outer", 0.0, 500.0), group("twin", 10.0, 100.0)];
        let parents = group_parents(&nodes);
        assert_eq!((parents["inner"].as_str(), parents["twin"].as_str()), ("outer", "outer"));
        assert_eq!(parents.get("outer"), None);
        assert!(["inner", "twin"].contains(&parents["card"].as_str()));
        assert_eq!(draw_order(&nodes), [2, 1, 3, 0]);
    }

    #[test]
    fn undo_and_redo_walk_the_same_boards() {
        let (mut undo, one) = (Undo::default(), board());
        let two = without(&one, &Selection::card("ann"));
        undo.push(one.clone());
        assert_eq!(undo.undo(&two), Some(one.clone()));
        assert!(!undo.can_undo());
        assert_eq!(undo.redo(&one), Some(two.clone()));
        assert_eq!(undo.undo(&two), Some(one.clone()));
        undo.push(one);
        assert!(!undo.can_redo(), "a new change forgets what was undone");
    }

    #[test]
    fn ids_and_stale_errors() {
        let id = new_id();
        assert!(id.len() == 16 && id.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(id, new_id());
        assert!(is_stale(&format!("{STALE_VERSION}: canvas x is at version 137, not 1")));
        assert!(!is_stale("edge \"x\": its toNode \"ghost\" is not on the canvas"));
    }
}
