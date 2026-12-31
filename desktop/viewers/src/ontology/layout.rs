//! Where the classes of the schema stand: parents above their subclasses,
//! what belongs together side by side.

use super::model::Schema;
use crate::camera::{Frame, Point};
use std::collections::{HashMap, VecDeque};

const BESIDE: f64 = 48.0;
const BELOW: f64 = 72.0;
/// How often the order in the rows is improved.
const ROUNDS: usize = 8;

/// The ends of an edge as places in `Schema::nodes`.
pub fn ends(schema: &Schema) -> Vec<(usize, usize)> {
    let place: HashMap<&str, usize> = schema.nodes.iter().enumerate().map(|(i, n)| (n.iri.as_str(), i)).collect();
    schema.edges.iter().map(|e| (place[e.from.as_str()], place[e.to.as_str()])).collect()
}

/// How many steps each node is below the nearest one without a parent.
fn levels(children: &[Vec<usize>], has_parent: &[bool]) -> Vec<usize> {
    let count = children.len();
    let mut level: Vec<Option<usize>> = has_parent.iter().map(|below| (!below).then_some(0)).collect();
    let mut queue: VecDeque<usize> = (0..count).filter(|n| !has_parent[*n]).collect();
    for start in 0..=count {
        while let Some(node) = queue.pop_front() {
            let below = level[node].unwrap_or(0) + 1;
            for child in &children[node] {
                if level[*child].is_none() {
                    level[*child] = Some(below);
                    queue.push_back(*child);
                }
            }
        }
        // A circle of subclasses has no top: its first class is taken for one.
        if start < count && level[start].is_none() {
            level[start] = Some(0);
            queue.push_back(start);
        }
    }
    level.into_iter().map(|l| l.unwrap_or(0)).collect()
}

/// A frame for each node, given its size.
pub fn lay_out(schema: &Schema, sizes: &[(f64, f64)]) -> Vec<Frame> {
    let count = schema.nodes.len();
    let mut children = vec![Vec::new(); count];
    let mut near = vec![Vec::new(); count];
    let mut has_parent = vec![false; count];
    for (edge, (from, to)) in schema.edges.iter().zip(ends(schema)) {
        if from == to {
            continue;
        }
        near[from].push(to);
        near[to].push(from);
        if edge.property.is_none() {
            children[to].push(from);
            has_parent[from] = true;
        }
    }
    let level = levels(&children, &has_parent);
    let deepest = level.iter().copied().max().map_or(0, |l| l + 1);
    let mut order: Vec<Vec<usize>> = vec![Vec::new(); deepest];
    (0..count).for_each(|node| order[level[node]].push(node));

    // A level that is too long for one row takes several.
    let longest = ((count as f64).sqrt() * 1.5).ceil().max(6.0) as usize;
    let mut middle = vec![0.0_f64; count];
    for round in 0..=ROUNDS {
        for nodes in &mut order {
            if round > 0 {
                let mean = |node: &usize| {
                    let around = &near[*node];
                    if around.is_empty() {
                        return middle[*node];
                    }
                    around.iter().map(|n| middle[*n]).sum::<f64>() / around.len() as f64
                };
                let mut keyed: Vec<(f64, usize)> = nodes.iter().map(|n| (mean(n), *n)).collect();
                keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
                *nodes = keyed.into_iter().map(|(_, n)| n).collect();
            }
            for row in rows(nodes, longest) {
                let width = row.iter().map(|n| sizes[*n].0 + BESIDE).sum::<f64>() - BESIDE;
                let mut x = -width / 2.0;
                for node in row {
                    middle[node] = x + sizes[node].0 / 2.0;
                    x += sizes[node].0 + BESIDE;
                }
            }
        }
    }

    let mut frames = vec![Frame::new(0.0, 0.0, 0.0, 0.0); count];
    let mut y = 0.0;
    for nodes in &order {
        for row in rows(nodes, longest) {
            let height = row.iter().map(|n| sizes[*n].1).fold(0.0, f64::max);
            for node in row {
                let (w, h) = sizes[node];
                frames[node] = Frame::new((middle[node] - w / 2.0).round(), y, w, h);
            }
            y += height + BELOW;
        }
    }
    frames
}

/// Neighbours stay above each other: the first of each row, then the second.
fn rows(nodes: &[usize], longest: usize) -> Vec<Vec<usize>> {
    let count = nodes.len().div_ceil(longest);
    (0..count).map(|row| nodes.iter().skip(row).step_by(count).copied().collect()).collect()
}

/// A curve with one point that pulls it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bow {
    pub from: Point,
    pub pull: Point,
    pub to: Point,
}

impl Bow {
    pub fn at(&self, t: f64) -> Point {
        let u = 1.0 - t;
        let mix = |a: f64, b: f64, c: f64| u * u * a + 2.0 * u * t * b + t * t * c;
        (mix(self.from.0, self.pull.0, self.to.0), mix(self.from.1, self.pull.1, self.to.1))
    }

    pub fn frame(&self) -> Frame {
        let (one, two) = (Frame::between(self.from, self.pull), Frame::between(self.pull, self.to));
        Frame::around([one, two]).unwrap_or(one)
    }
}

/// Where the line from the middle of a frame to a point outside leaves it.
fn border(frame: Frame, to: Point) -> Point {
    let (mx, my) = frame.middle();
    let (dx, dy) = (to.0 - mx, to.1 - my);
    let across = if dx == 0.0 { f64::INFINITY } else { frame.w / 2.0 / dx.abs() };
    let down = if dy == 0.0 { f64::INFINITY } else { frame.h / 2.0 / dy.abs() };
    let part = across.min(down).min(1.0);
    (mx + dx * part, my + dy * part)
}

/// The line of an edge: straight to a parent, bent for a property, the more the
/// later it comes between the same two classes, so that all are seen.
pub fn bow(from: Frame, to: Frame, property: Option<usize>) -> Bow {
    let (a, b) = (from.middle(), to.middle());
    let half = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let Some(nth) = property else {
        return Bow { from: border(from, b), pull: half, to: border(to, a) };
    };
    let further = 1.0 + 0.75 * nth as f64;
    if a == b {
        // From a class to itself: around its right end.
        let right = from.x + from.w;
        let out = from.h.max(24.0) * 2.0 * further;
        return Bow {
            from: (right, from.y + from.h * 0.25),
            pull: (right + out, a.1),
            to: (right, from.y + from.h * 0.75),
        };
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx.hypot(dy);
    let by = (length * 0.25).clamp(24.0, 160.0) * further;
    let pull = (half.0 - dy / length * by, half.1 + dx / length * by);
    Bow { from: border(from, pull), pull, to: border(to, pull) }
}

#[cfg(test)]
mod tests {
    use super::super::model::{SchemaEdge, SchemaNode};
    use super::*;

    fn schema(count: usize, edges: &[(usize, usize, Option<&str>)]) -> Schema {
        let node =
            |n: usize| SchemaNode { iri: format!("{n}"), name: format!("{n}"), label: format!("{n}"), external: false };
        let edge = |(from, to, property): &(usize, usize, Option<&str>)| SchemaEdge {
            from: format!("{from}"),
            to: format!("{to}"),
            property: property.map(Into::into),
        };
        Schema { nodes: (0..count).map(node).collect(), edges: edges.iter().map(edge).collect() }
    }

    fn placed(schema: &Schema) -> Vec<Frame> {
        lay_out(schema, &vec![(100.0, 30.0); schema.nodes.len()])
    }

    #[test]
    fn a_subclass_stands_below_its_nearest_top() {
        // 1 and 2 are under 0; 3 under 2 and also right under 4.
        let frames = placed(&schema(5, &[(1, 0, None), (2, 0, None), (3, 2, None), (3, 4, None)]));
        assert_eq!((frames[0].y, frames[4].y), (0.0, 0.0));
        assert_eq!((frames[1].y, frames[2].y, frames[3].y), (102.0, 102.0, 102.0));
        // A property puts nothing below.
        let frames = placed(&schema(2, &[(0, 1, Some("eats"))]));
        assert_eq!(frames[0].y, frames[1].y);
    }

    #[test]
    fn nothing_covers_anything_also_in_long_levels_and_circles() {
        let many: Vec<_> = (1..137).map(|n| (n, 0, None)).chain([(0, 5, None)]).collect();
        let frames = placed(&schema(137, &many));
        for (i, a) in frames.iter().enumerate() {
            assert!(frames[i + 1..].iter().all(|b| !a.meets(b)));
        }
        let wide = frames.iter().map(|f| f.x + f.w).fold(f64::MIN, f64::max)
            - frames.iter().map(|f| f.x).fold(f64::MAX, f64::min);
        assert!(wide < 3000.0, "{wide}");
        assert!(placed(&schema(0, &[])).is_empty());
    }

    #[test]
    fn an_edge_runs_from_border_to_border() {
        let (a, b) = (Frame::new(0.0, 0.0, 100.0, 30.0), Frame::new(0.0, 130.0, 100.0, 30.0));
        let line = bow(b, a, None);
        let is_at = |(x, y): Point, expected: Point| (x - expected.0).hypot(y - expected.1) < 0.001;
        assert!(is_at(line.from, (50.0, 130.0)) && is_at(line.to, (50.0, 30.0)) && is_at(line.at(0.5), (50.0, 80.0)));
        let bent = bow(a, b, Some(0));
        let off = |bow: Bow| (bow.at(0.5).0 - 50.0).abs();
        assert!(off(bent) > 10.0 && off(bow(a, b, Some(1))) > off(bent) + 10.0);
        assert!(bent.frame().has(bent.at(0.5)));
        let round = bow(a, a, Some(0));
        assert!(round.from.0 == 100.0 && round.at(0.5).0 > 110.0);
    }
}
