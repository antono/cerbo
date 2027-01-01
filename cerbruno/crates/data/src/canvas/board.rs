//! The cards and edges of a board: what lies in a group, what a change to them
//! is in core's operations, and where an edge runs.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use cerbo_core::canvas::{Canvas, Edge, Node, NodeType};
use cerbo_core::canvas_edit::{CanvasOp, apply_ops};
use serde_json::{Map, Value, json};

/// Cards and edges, such as the selected ones.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Picked {
    pub cards: BTreeSet<String>,
    pub edges: BTreeSet<String>,
}

impl Picked {
    pub fn len(&self) -> usize {
        self.cards.len() + self.edges.len()
    }

    pub fn card(id: &str) -> Picked {
        Picked {
            cards: BTreeSet::from([id.to_owned()]),
            ..Picked::default()
        }
    }

    pub fn edge(id: &str) -> Picked {
        Picked {
            edges: BTreeSet::from([id.to_owned()]),
            ..Picked::default()
        }
    }

    /// Forget what is no longer on `board`.
    pub fn keep_in(&mut self, board: &Canvas) {
        self.cards.retain(|id| node(board, id).is_some());
        self.edges
            .retain(|id| board.edges.iter().any(|e| e.id == *id));
    }
}

pub fn node<'a>(board: &'a Canvas, id: &str) -> Option<&'a Node> {
    board.nodes.iter().find(|n| n.id == id)
}

pub fn is_group(node: &Node) -> bool {
    node.node_type == NodeType::Group
}

/// Left, top, width and height on the board.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn of(node: &Node) -> Rect {
        Rect {
            x: node.x,
            y: node.y,
            w: node.width,
            h: node.height,
        }
    }

    /// The box between two corners.
    pub fn between(a: [f64; 2], b: [f64; 2]) -> Rect {
        Rect {
            x: a[0].min(b[0]),
            y: a[1].min(b[1]),
            w: (a[0] - b[0]).abs(),
            h: (a[1] - b[1]).abs(),
        }
    }

    fn area(self) -> f64 {
        self.w * self.h
    }

    pub fn middle(self) -> [f64; 2] {
        [self.x + self.w / 2.0, self.y + self.h / 2.0]
    }

    /// Whether `inner` lies in it wholly; the borders may touch.
    fn contains(self, inner: Rect) -> bool {
        inner.x >= self.x
            && inner.y >= self.y
            && inner.x + inner.w <= self.x + self.w
            && inner.y + inner.h <= self.y + self.h
    }

    pub fn meets(self, other: Rect) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }

    /// Whether `at` is in it, or `around` it.
    pub fn holds(self, at: [f64; 2], around: f64) -> bool {
        at[0] >= self.x - around
            && at[1] >= self.y - around
            && at[0] <= self.x + self.w + around
            && at[1] <= self.y + self.h + around
    }

    /// The middle of a side.
    pub fn side(self, side: Side) -> [f64; 2] {
        let [x, y] = self.middle();
        match side {
            Side::Top => [x, self.y],
            Side::Right => [self.x + self.w, y],
            Side::Bottom => [x, self.y + self.h],
            Side::Left => [self.x, y],
        }
    }
}

/// The box around every card.
pub fn bounds(board: &Canvas) -> Option<Rect> {
    let mut boxes = board.nodes.iter().map(Rect::of);
    let first = boxes.next()?;
    Some(boxes.fold(first, |all, one| {
        let (right, bottom) = (
            (all.x + all.w).max(one.x + one.w),
            (all.y + all.h).max(one.y + one.h),
        );
        let (x, y) = (all.x.min(one.x), all.y.min(one.y));
        Rect {
            x,
            y,
            w: right - x,
            h: bottom - y,
        }
    }))
}

/// The group each card lies in: the smallest that holds all of it. A group
/// lies only in a larger one, so no two hold each other.
fn parents(board: &Canvas) -> HashMap<&str, &str> {
    let groups: Vec<&Node> = board.nodes.iter().filter(|n| is_group(n)).collect();
    let parent = |card: &'_ Node| {
        let own = Rect::of(card);
        groups
            .iter()
            .filter(|g| g.id != card.id && Rect::of(g).contains(own))
            .filter(|g| !is_group(card) || Rect::of(g).area() > own.area())
            .min_by(|a, b| Rect::of(a).area().total_cmp(&Rect::of(b).area()))
            .map(|g| g.id.as_str())
    };
    let cards = board.nodes.iter();
    cards
        .filter_map(|card| Some((card.id.as_str(), parent(card)?)))
        .collect()
}

/// `cards` and everything in the groups among them, however deep.
pub fn carried(board: &Canvas, cards: &BTreeSet<String>) -> HashSet<String> {
    let parents = parents(board);
    let moves = |id: &str| {
        let mut at = Some(id);
        while let Some(id) = at {
            if cards.contains(id) {
                return true;
            }
            at = parents.get(id).copied();
        }
        false
    };
    let ids = board.nodes.iter().map(|n| n.id.clone());
    ids.filter(|id| moves(id)).collect()
}

/// Groups from the largest down, which is how they are drawn: the smaller one
/// lies on the larger one.
pub fn groups(board: &Canvas) -> Vec<&Node> {
    let mut groups: Vec<&Node> = board.nodes.iter().filter(|n| is_group(n)).collect();
    groups.sort_by(|a, b| Rect::of(b).area().total_cmp(&Rect::of(a).area()));
    groups
}

/// Take `picked` off the board. A card takes its edges with it, a group leaves
/// its cards.
pub fn remove(board: &mut Canvas, picked: &Picked) {
    board.nodes.retain(|n| !picked.cards.contains(&n.id));
    let gone = |id: &String| picked.cards.contains(id);
    board
        .edges
        .retain(|e| !picked.edges.contains(&e.id) && !gone(&e.from_node) && !gone(&e.to_node));
}

/// The operations that make `now` out of `before`: removed edges, removed
/// cards, new cards, changed cards, new edges, changed edges. Every step leaves
/// a valid board.
pub fn ops(before: &Canvas, now: &Canvas) -> Vec<CanvasOp> {
    let mut ops = Vec::new();
    let old_cards: BTreeMap<_, _> = before.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let old_edges: BTreeMap<_, _> = before.edges.iter().map(|e| (e.id.as_str(), e)).collect();
    let cards: HashSet<_> = now.nodes.iter().map(|n| n.id.as_str()).collect();
    let edges: HashSet<_> = now.edges.iter().map(|e| e.id.as_str()).collect();
    // The edges of a removed card go with it.
    let hangs = |e: &Edge| cards.contains(&*e.from_node) && cards.contains(&*e.to_node);
    for edge in &before.edges {
        if !edges.contains(&*edge.id) && hangs(edge) {
            ops.push(CanvasOp::RemoveEdge {
                id: edge.id.clone(),
            });
        }
    }
    let gone = before.nodes.iter().filter(|n| !cards.contains(&*n.id));
    ops.extend(gone.map(|n| CanvasOp::RemoveNode { id: n.id.clone() }));
    let new = now.nodes.iter().filter(|n| !old_cards.contains_key(&*n.id));
    ops.extend(new.map(|n| CanvasOp::AddNode { node: n.clone() }));
    for card in &now.nodes {
        let old = old_cards.get(&*card.id).filter(|old| **old != card);
        if let Some(old) = old {
            let (id, fields) = (card.id.clone(), changed(json!(old), json!(card)));
            ops.push(CanvasOp::UpdateNode { id, fields });
        }
    }
    let new = now.edges.iter().filter(|e| !old_edges.contains_key(&*e.id));
    ops.extend(new.map(|e| CanvasOp::AddEdge { edge: e.clone() }));
    for edge in &now.edges {
        let old = old_edges.get(&*edge.id).filter(|old| **old != edge);
        if let Some(old) = old {
            let (id, fields) = (edge.id.clone(), changed(json!(old), json!(edge)));
            ops.push(CanvasOp::UpdateEdge { id, fields });
        }
    }
    ops
}

/// The fields of `now` that differ; one that is gone is null.
fn changed(before: Value, now: Value) -> Map<String, Value> {
    let (Value::Object(before), Value::Object(now)) = (before, now) else {
        return Map::new();
    };
    let gone = before.keys().filter(|key| !now.contains_key(*key));
    let gone = gone.map(|key| (key.clone(), Value::Null));
    let new = now
        .iter()
        .filter(|(key, value)| before.get(*key) != Some(value));
    let new = new.map(|(key, value)| (key.clone(), value.clone()));
    gone.chain(new).collect()
}

/// `theirs` with everything that `mine` changed since `before`, and what has no
/// place there any more, in words for the person. Where both changed the same,
/// mine stays.
pub fn rebased(before: &Canvas, mine: &Canvas, theirs: &Canvas) -> (Canvas, Vec<String>) {
    let mut before = before.clone();
    // What is new here and there already came with a save whose answer was
    // lost. It is not to be added again.
    let cards = theirs.nodes.iter();
    let cards = cards.filter(|n| mine.node(&n.id).is_some() && before.node(&n.id).is_none());
    let cards: Vec<Node> = cards.cloned().collect();
    before.nodes.extend(cards);
    let edges = theirs.edges.iter();
    let edges = edges.filter(|e| mine.edge(&e.id).is_some() && before.edge(&e.id).is_none());
    let edges: Vec<Edge> = edges.cloned().collect();
    before.edges.extend(edges);

    let mut board = theirs.clone();
    let mut lost = Vec::new();
    for op in ops(&before, mine) {
        if let Some(words) = rewritten(&before, theirs, &op) {
            lost.push(format!(
                "What you deleted was changed there, so it stays: {words}"
            ));
            continue;
        }
        lost.extend(overwritten(&before, theirs, &op));
        match apply_ops(&board, vec![op.clone()]) {
            Ok((made, _)) => board = made,
            Err(_) => lost.extend(homeless(&mut board, &before, mine, &op)),
        }
    }
    (board, lost)
}

/// The fields of cards and edges that somebody wrote, and what a message calls
/// them.
const WORDS: [(&str, &str); 4] = [
    ("text", "text"),
    ("label", "label"),
    ("url", "address"),
    ("file", "object"),
];

/// What `field` of a card or an edge has now, if somebody else wrote it.
fn written<'a>(was: &Value, is: &'a Value, field: &str) -> Option<&'a str> {
    let now = is[field].as_str().filter(|now| !now.is_empty())?;
    (was[field] != is[field]).then_some(now)
}

/// The words that somebody else gave what `op` deletes. A card takes its edges
/// with it, so theirs count too.
fn rewritten(before: &Canvas, theirs: &Canvas, op: &CanvasOp) -> Option<String> {
    let new = |was: Value, is: Value| {
        let mut fields = WORDS.iter();
        fields.find_map(|(field, _)| written(&was, &is, field).map(str::to_owned))
    };
    let of_edge = |id: &str| new(json!(before.edge(id)), json!(theirs.edge(id)));
    match op {
        CanvasOp::RemoveNode { id } => {
            let own = new(json!(before.node(id)), json!(theirs.node(id)));
            let mut edges = theirs.edges.iter().filter(|e| hangs_on(e, id));
            own.or_else(|| edges.find_map(|e| of_edge(&e.id)))
        }
        CanvasOp::RemoveEdge { id } => of_edge(id),
        _ => None,
    }
}

fn hangs_on(edge: &Edge, card: &str) -> bool {
    edge.from_node == card || edge.to_node == card
}

/// The words that somebody else gave a card or an edge which got others here.
fn overwritten(before: &Canvas, theirs: &Canvas, op: &CanvasOp) -> Vec<String> {
    let (was, is, mine) = match op {
        CanvasOp::UpdateNode { id, fields } => {
            (json!(before.node(id)), json!(theirs.node(id)), fields)
        }
        CanvasOp::UpdateEdge { id, fields } => {
            (json!(before.edge(id)), json!(theirs.edge(id)), fields)
        }
        _ => return Vec::new(),
    };
    let told = WORDS.iter().filter_map(|(field, name)| {
        let mine = mine.get(*field)?;
        let other = written(&was, &is, field).filter(|other| mine != other)?;
        Some(format!("Your {name} replaced this one: {other}"))
    });
    told.collect()
}

/// What to say of an operation that `board` does not take, because what it is
/// about was deleted. A card with a new text comes back instead, with its
/// edges.
fn homeless(board: &mut Canvas, before: &Canvas, mine: &Canvas, op: &CanvasOp) -> Option<String> {
    match op {
        CanvasOp::UpdateNode { id, fields } => {
            let card = node(mine, id)?;
            if fields.contains_key("text") {
                board.nodes.push(card.clone());
                // New edges have operations of their own.
                let old = mine.edges.iter().filter(|e| {
                    hangs_on(e, id) && before.edge(&e.id).is_some() && board.edge(&e.id).is_none()
                });
                let has = |id: &str| board.node(id).is_some();
                let old = old.filter(|e| has(&e.from_node) && has(&e.to_node));
                let old: Vec<Edge> = old.cloned().collect();
                board.edges.extend(old);
                return None;
            }
            let name = [&card.text, &card.label, &card.url, &card.file];
            let name = name.into_iter().flatten().next();
            let name = name.map_or("", String::as_str);
            Some(format!("A card you changed was deleted: {name}"))
        }
        CanvasOp::AddEdge { edge } => Some(edge_gone(edge)),
        CanvasOp::UpdateEdge { id, .. } => mine.edge(id).map(edge_gone),
        // It is gone, as it should be.
        CanvasOp::RemoveNode { .. } | CanvasOp::RemoveEdge { .. } => None,
        CanvasOp::AddNode { node } => Some(format!(
            "A new card was not taken: {}",
            node.text.as_deref().unwrap_or_default()
        )),
    }
}

fn edge_gone(edge: &Edge) -> String {
    let label = edge.label.as_deref().unwrap_or("without a label");
    format!("An edge or one of its cards was deleted: {label}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Top, Side::Right, Side::Bottom, Side::Left];

    /// As JSON Canvas names it.
    pub fn name(self) -> &'static str {
        match self {
            Side::Top => "top",
            Side::Right => "right",
            Side::Bottom => "bottom",
            Side::Left => "left",
        }
    }

    pub fn named(name: Option<&str>) -> Option<Side> {
        Side::ALL.into_iter().find(|s| Some(s.name()) == name)
    }
}

/// The sides of two boxes that face each other, across the larger of the two
/// distances between their middles.
pub fn facing(from: Rect, to: Rect) -> (Side, Side) {
    let ([ax, ay], [bx, by]) = (from.middle(), to.middle());
    let (dx, dy) = (bx - ax, by - ay);
    if dx.abs() >= dy.abs() {
        if dx >= 0.0 {
            (Side::Right, Side::Left)
        } else {
            (Side::Left, Side::Right)
        }
    } else if dy >= 0.0 {
        (Side::Bottom, Side::Top)
    } else {
        (Side::Top, Side::Bottom)
    }
}

/// A curve from one side to another: its start, two control points, its end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curve(pub [[f64; 2]; 4]);

impl Curve {
    pub fn new((from, from_side): ([f64; 2], Side), (to, to_side): ([f64; 2], Side)) -> Curve {
        Curve([from, bent(from, from_side, to), bent(to, to_side, from), to])
    }

    /// Where `edge` runs: between the sides it names, else those that face
    /// each other.
    pub fn of(board: &Canvas, edge: &Edge) -> Option<Curve> {
        let from = Rect::of(node(board, &edge.from_node)?);
        let to = Rect::of(node(board, &edge.to_node)?);
        let (from_side, to_side) = facing(from, to);
        let from_side = Side::named(edge.from_side.as_deref()).unwrap_or(from_side);
        let to_side = Side::named(edge.to_side.as_deref()).unwrap_or(to_side);
        Some(Curve::new(
            (from.side(from_side), from_side),
            (to.side(to_side), to_side),
        ))
    }

    pub fn at(&self, t: f64) -> [f64; 2] {
        let u = 1.0 - t;
        let parts = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        let sum = |axis: usize| (0..4).map(|i| parts[i] * self.0[i][axis]).sum();
        [sum(0), sum(1)]
    }

    /// How far `from` is from the curve.
    pub fn distance(&self, from: [f64; 2]) -> f64 {
        const STEPS: usize = 48;
        let points: Vec<_> = (0..=STEPS)
            .map(|i| self.at(i as f64 / STEPS as f64))
            .collect();
        let apart = |pair: &[[f64; 2]]| to_line(from, pair[0], pair[1]);
        points.windows(2).map(apart).fold(f64::MAX, f64::min)
    }
}

/// The control point of an end at `at`: straight out of its side.
fn bent(at: [f64; 2], side: Side, other: [f64; 2]) -> [f64; 2] {
    // An end that looks away from the other makes a wider bow.
    let out = |distance: f64| {
        if distance >= 0.0 {
            0.5 * distance
        } else {
            0.25 * 25.0 * (-distance).sqrt()
        }
    };
    let [x, y] = at;
    match side {
        Side::Top => [x, y - out(y - other[1])],
        Side::Right => [x + out(other[0] - x), y],
        Side::Bottom => [x, y + out(other[1] - y)],
        Side::Left => [x - out(x - other[0]), y],
    }
}

fn to_line(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length).clamp(0.0, 1.0)
    };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}

/// The property an edge label names, by the rule of core's index: a whole
/// `http(s)` address, bare or in `<>`, or a name with a prefix the vault knows.
pub fn label_iri(label: &str, prefixes: &BTreeMap<String, String>) -> Option<String> {
    let label = label.trim();
    let bare = label.strip_prefix('<').and_then(|l| l.strip_suffix('>'));
    let bare = bare.unwrap_or(label);
    if bare.starts_with("http://") || bare.starts_with("https://") {
        let odd = |c: char| c.is_whitespace() || "<>\"{}|^`\\".contains(c);
        return (!bare.contains(odd)).then(|| bare.to_owned());
    }
    let (prefix, local) = label.split_once(':')?;
    if local.is_empty() || local.contains(char::is_whitespace) {
        return None;
    }
    prefixes.get(prefix).map(|ns| format!("{ns}{local}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(value: Value) -> Canvas {
        serde_json::from_value(value).unwrap()
    }

    fn board() -> Canvas {
        canvas(json!({
            "nodes": [
                {"id": "in", "type": "text", "x": 10, "y": 10, "width": 100, "height": 50, "text": "In", "mine": 137},
                {"id": "big", "type": "group", "x": 0, "y": 0, "width": 1000, "height": 1000, "color": "1"},
                {"id": "small", "type": "group", "x": 5, "y": 5, "width": 200, "height": 200},
                {"id": "out", "type": "link", "x": 2000, "y": 10, "width": 320, "height": 100, "url": "https://example.org"},
            ],
            "edges": [
                {"id": "e1", "fromNode": "in", "toNode": "out", "label": "about", "own": [1, 2]},
                {"id": "e2", "fromNode": "out", "toNode": "big"},
            ],
            "kept": true
        }))
    }

    /// The operations as JSON, checked to make `now` out of `before`.
    fn told(before: &Canvas, now: &Canvas) -> Value {
        let ops = ops(before, now);
        let (made, _) = apply_ops(before, ops.clone()).unwrap();
        assert_eq!(&made, now);
        serde_json::to_value(ops).unwrap()
    }

    #[test]
    fn the_smallest_group_holds_a_card() {
        let board = board();
        let parents = parents(&board);
        assert_eq!(parents.get("in"), Some(&"small"));
        assert_eq!(parents.get("small"), Some(&"big"));
        assert_eq!((parents.get("big"), parents.get("out")), (None, None));
        let mut moved: Vec<_> = carried(&board, &BTreeSet::from(["big".to_owned()]))
            .into_iter()
            .collect();
        moved.sort();
        assert_eq!(moved, ["big", "in", "small"]);
    }

    #[test]
    fn two_equal_groups_do_not_hold_each_other() {
        let twin = |id| json!({"id": id, "type": "group", "x": 0, "y": 0, "width": 9, "height": 9});
        let board = canvas(json!({"nodes": [twin("a"), twin("b")]}));
        assert!(parents(&board).is_empty());
    }

    #[test]
    fn only_what_changed_is_sent() {
        let before = board();
        assert_eq!(told(&before, &before), json!([]));
        let mut now = before.clone();
        now.nodes[0].x = 137.0;
        now.edges[0].label = None;
        assert_eq!(
            told(&before, &now),
            json!([
                {"kind": "updateNode", "id": "in", "fields": {"x": 137}},
                {"kind": "updateEdge", "id": "e1", "fields": {"label": null}},
            ])
        );
    }

    #[test]
    fn a_removed_card_takes_its_edges() {
        let before = board();
        let mut now = before.clone();
        remove(&mut now, &Picked::card("out"));
        assert_eq!(
            told(&before, &now),
            json!([{"kind": "removeNode", "id": "out"}])
        );
        let mut now = before.clone();
        remove(&mut now, &Picked::card("big"));
        assert_eq!(now.nodes.len(), 3, "a group leaves its cards");
        let mut now = before.clone();
        remove(&mut now, &Picked::edge("e1"));
        assert_eq!(
            told(&before, &now),
            json!([{"kind": "removeEdge", "id": "e1"}])
        );
    }

    #[test]
    fn new_cards_come_before_their_edges() {
        let before = board();
        let mut now = before.clone();
        let mut card = before.nodes[0].clone();
        card.id = "new".into();
        now.nodes.push(card);
        let mut edge = before.edges[0].clone();
        (edge.id, edge.to_node) = ("e3".into(), "new".into());
        now.edges.push(edge);
        let told = told(&before, &now);
        assert_eq!(
            (&told[0]["kind"], &told[1]["kind"]),
            (&json!("addNode"), &json!("addEdge"))
        );
    }

    #[test]
    fn changes_are_made_again_to_a_newer_board() {
        let before = board();
        let (mut mine, mut theirs) = (before.clone(), before.clone());
        // Here: a card moved, a new one with an edge, a deleted edge.
        mine.nodes[0].x = 137.0;
        let mut card = before.nodes[0].clone();
        card.id = "new".into();
        mine.nodes.push(card);
        let mut edge = before.edges[0].clone();
        (edge.id, edge.to_node) = ("e3".into(), "new".into());
        mine.edges.push(edge);
        mine.edges.retain(|e| e.id != "e2");
        // There: the same card got another text, one more moved.
        theirs.nodes[0].text = Some("Theirs".into());
        theirs.nodes[3].y = 500.0;
        let (made, lost) = rebased(&before, &mine, &theirs);
        assert_eq!(lost, Vec::<String>::new());
        let moved = &made.nodes[0];
        assert_eq!((moved.x, moved.text.as_deref()), (137.0, Some("Theirs")));
        assert_eq!(made.nodes[3].y, 500.0);
        let edges: Vec<_> = made.edges.iter().map(|e| &*e.id).collect();
        assert_eq!((made.nodes.len(), edges), (5, vec!["e1", "e3"]));

        // A save that got there without an answer is not made twice.
        mine.nodes[4].text = Some("More".into());
        let (again, lost) = rebased(&before, &mine, &made);
        assert!(lost.is_empty() && again.nodes.len() == 5 && again.edges.len() == 2);
        assert_eq!(again.nodes[4].text.as_deref(), Some("More"));
    }

    #[test]
    fn a_change_without_a_place_is_told() {
        let before = board();
        let (mut mine, mut theirs) = (before.clone(), before.clone());
        remove(&mut theirs, &Picked::card("out"));
        mine.nodes[3].x = 0.0;
        mine.edges[0].label = Some("schema:author".into());
        let (made, lost) = rebased(&before, &mine, &theirs);
        assert_eq!(made, theirs);
        assert_eq!(
            lost,
            [
                "A card you changed was deleted: https://example.org",
                "An edge or one of its cards was deleted: schema:author",
            ]
        );
        // Deleted here and there: nothing to say.
        assert_eq!(rebased(&before, &theirs, &theirs), (theirs, Vec::new()));
    }

    #[test]
    fn no_text_is_lost_between_two() {
        let before = board();
        let (mut mine, mut theirs) = (before.clone(), before.clone());
        mine.nodes[0].text = Some("Mine".into());
        theirs.nodes[0].text = Some("Theirs".into());
        let (made, lost) = rebased(&before, &mine, &theirs);
        assert_eq!(made.nodes[0].text.as_deref(), Some("Mine"));
        assert_eq!(lost, ["Your text replaced this one: Theirs"]);
        // The card is gone there: it comes back with the text.
        remove(&mut theirs, &Picked::card("in"));
        let (made, lost) = rebased(&before, &mine, &theirs);
        let back = made.node("in").and_then(|n| n.text.as_deref());
        assert_eq!((back, lost.len()), (Some("Mine"), 0));
    }

    #[test]
    fn what_was_rewritten_elsewhere_is_not_deleted() {
        let before = board();
        let without = |card| {
            let mut mine = before.clone();
            remove(&mut mine, &Picked::card(card));
            mine
        };
        let mut theirs = before.clone();
        theirs.nodes[0].text = Some("Theirs".into());
        let (made, lost) = rebased(&before, &without("in"), &theirs);
        assert_eq!(made, theirs);
        let stays = "What you deleted was changed there, so it stays: ";
        assert_eq!(lost, [format!("{stays}Theirs")]);

        // A label that would go with a card, or with the edge itself.
        let mut theirs = before.clone();
        theirs.edges[0].label = Some("by".into());
        let mut no_edge = before.clone();
        remove(&mut no_edge, &Picked::edge("e1"));
        for mine in [without("out"), no_edge] {
            let (made, lost) = rebased(&before, &mine, &theirs);
            assert_eq!(made, theirs);
            assert_eq!(lost, [format!("{stays}by")]);
        }

        // A card that was only moved there is deleted.
        let mut theirs = before.clone();
        theirs.nodes[0].x = 137.0;
        let (made, lost) = rebased(&before, &without("in"), &theirs);
        assert!(made.node("in").is_none() && lost.is_empty());
    }

    #[test]
    fn replaced_labels_and_addresses_are_told() {
        let before = board();
        let named = |name: &str| {
            let mut board = before.clone();
            board.nodes[2].label = Some(format!("{name} group"));
            board.nodes[3].url = Some(format!("https://example.org/{name}"));
            board.edges[0].label = Some(format!("{name} edge"));
            board
        };
        let (mine, theirs) = (named("mine"), named("theirs"));
        let (made, lost) = rebased(&before, &mine, &theirs);
        assert_eq!(made, mine);
        assert_eq!(
            lost,
            [
                "Your label replaced this one: theirs group",
                "Your address replaced this one: https://example.org/theirs",
                "Your label replaced this one: theirs edge",
            ]
        );
        // The same words here and there are no loss.
        assert_eq!(rebased(&before, &mine, &mine), (mine.clone(), Vec::new()));
    }

    #[test]
    fn a_card_that_comes_back_has_its_edges() {
        let before = board();
        let (mut mine, mut theirs) = (before.clone(), before.clone());
        mine.nodes[0].text = Some("Mine".into());
        remove(&mut theirs, &Picked::card("in"));
        let (made, lost) = rebased(&before, &mine, &theirs);
        assert_eq!(made.edge("e1"), before.edge("e1"));
        assert_eq!((made.edges.len(), lost.len()), (2, 0));
        // Not one to a card that is gone for good.
        remove(&mut theirs, &Picked::card("out"));
        let (made, _) = rebased(&before, &mine, &theirs);
        assert!(made.node("in").is_some() && made.edges.is_empty());
        // Two that come back have the one between them.
        mine.nodes[3].text = Some("Mine too".into());
        let (made, _) = rebased(&before, &mine, &theirs);
        assert!(made.edge("e1").is_some());
    }

    #[test]
    fn an_edge_joins_the_sides_that_face() {
        let at = |x, y| Rect {
            x,
            y,
            w: 100.0,
            h: 50.0,
        };
        assert_eq!(
            facing(at(0.0, 0.0), at(300.0, 60.0)),
            (Side::Right, Side::Left)
        );
        assert_eq!(
            facing(at(300.0, 0.0), at(0.0, 60.0)),
            (Side::Left, Side::Right)
        );
        assert_eq!(
            facing(at(0.0, 0.0), at(60.0, 300.0)),
            (Side::Bottom, Side::Top)
        );
        assert_eq!(
            facing(at(0.0, 300.0), at(60.0, 0.0)),
            (Side::Top, Side::Bottom)
        );
    }

    #[test]
    fn a_curve_leaves_its_side_and_passes_the_middle() {
        let curve = Curve::new(([0.0, 0.0], Side::Right), ([200.0, 100.0], Side::Left));
        assert_eq!(
            curve.0,
            [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [200.0, 100.0]]
        );
        assert_eq!(curve.at(0.5), [100.0, 50.0]);
        assert!(curve.distance([100.0, 50.0]) < 0.1);
        assert!(curve.distance([100.0, 90.0]) > 10.0);
    }

    #[test]
    fn labels_that_name_a_property() {
        let known = ("hw".to_owned(), "https://example.org/hw#".to_owned());
        let prefixes = BTreeMap::from([known]);
        let iri = |label| label_iri(label, &prefixes);
        assert_eq!(iri("hw:gpu").as_deref(), Some("https://example.org/hw#gpu"));
        let bare = Some("https://example.org/a");
        assert_eq!(iri("<https://example.org/a>").as_deref(), bare);
        assert_eq!(iri(" https://example.org/a ").as_deref(), bare);
        for plain in ["about", "note: see", "zz:thing", "hw:", "https://a b"] {
            assert_eq!(iri(plain), None, "{plain}");
        }
    }
}
