//! Diagrams the assistant draws on a page of the open document.
//!
//! The model does not draw: it names blocks (a box, a decision, a store…), the connectors
//! between them and, if it wants, lines drawn by hand, in a grid of its own. Scout gives every
//! block its size and place, finds each connector a way around the blocks, and then checks
//! what it drew as if somebody else had: every connector from its block to its block, in
//! straight stretches, through no block, along no other connector. What the check finds is
//! told to the model, which gets one chance to correct its description (`report`).
//!
//! Everything here is in units of the height of a letter of the diagram's text. The reader's
//! side scales the result into free space on the page.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use serde_json::{json, Value};

use crate::models::{DiagramEdge, DiagramNode, DiagramSpec, DiagramStroke, Drawing, Shape};

pub const MAX_NODES: usize = 24;
pub const MAX_EDGES: usize = 40;
const MAX_STROKES: usize = 30;
const MAX_STROKE_NUMBERS: usize = 400;
const MAX_TEXT_CHARS: usize = 60;
const MAX_LABEL_CHARS: usize = 28;
const MAX_TITLE_CHARS: usize = 70;
/// Columns and rows a diagram may have.
const MAX_GRID: i32 = 12;
/// Connectors that cross, from which the model is asked to arrange its blocks better.
const MANY_CROSSINGS: u32 = 3;

/// The width of a letter and the height of a line, in letter heights.
const CHAR: f64 = 0.58;
const LINE: f64 = 1.3;
/// Letters to a line of a block's text, and lines to a block.
const WRAP: usize = 16;
const MAX_LINES: usize = 4;
/// Room around the diagram, and between the cells of its grid.
const MARGIN: i32 = 2;
const GAP_X: i32 = 6;
const GAP_Y: i32 = 4;

const COLORS: [&str; 5] = ["yellow", "green", "blue", "pink", "purple"];

fn one_line(v: Option<&Value>, max: usize) -> String {
    let s = match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

fn color(v: Option<&Value>) -> String {
    let c = one_line(v, 20).to_ascii_lowercase();
    if COLORS.contains(&c.as_str()) {
        c
    } else {
        String::new()
    }
}

fn whole(v: Option<&Value>) -> Option<i32> {
    let n = v?.as_f64().or_else(|| v?.as_str()?.trim().parse().ok())?;
    n.is_finite().then(|| n.round().clamp(-1000.0, 1000.0) as i32)
}

fn list<'a>(v: &'a Value, keys: &[&str]) -> &'a [Value] {
    keys.iter().find_map(|k| v.get(k).and_then(Value::as_array)).map_or(&[], Vec::as_slice)
}

/// A diagram as the model described it, tidied: known shapes and colours, texts of a length
/// that fits a block, no more blocks and connectors than one diagram holds. None when it
/// describes nothing to draw.
pub fn spec(v: &Value) -> Option<DiagramSpec> {
    let nodes: Vec<DiagramNode> = list(v, &["nodes", "blocks"])
        .iter()
        .take(MAX_NODES)
        .filter_map(|n| {
            let id = one_line(n.get("id"), 24);
            let shape = match one_line(n.get("shape").or(n.get("kind")), 20).to_ascii_lowercase().as_str() {
                "round" | "rounded" | "pill" | "terminal" | "start" | "end" => "round",
                "ellipse" | "circle" | "oval" => "ellipse",
                "diamond" | "decision" | "rhombus" => "diamond",
                "cylinder" | "database" | "db" | "store" | "storage" => "cylinder",
                "note" | "comment" => "note",
                "text" | "label" | "plain" => "text",
                _ => "box",
            };
            (!id.is_empty()).then(|| DiagramNode {
                id,
                text: one_line(n.get("text").or(n.get("label")), MAX_TEXT_CHARS),
                shape: shape.into(),
                color: color(n.get("color").or(n.get("colour"))),
                col: whole(n.get("col").or(n.get("column"))),
                row: whole(n.get("row")),
            })
        })
        .collect();
    let edges: Vec<DiagramEdge> = list(v, &["edges", "connectors", "links"])
        .iter()
        .take(MAX_EDGES)
        .filter_map(|e| {
            let from = one_line(e.get("from").or(e.get("source")), 24);
            let to = one_line(e.get("to").or(e.get("target")), 24);
            let style = one_line(e.get("style"), 20).to_ascii_lowercase();
            let arrow = match one_line(e.get("arrow"), 20).to_ascii_lowercase().as_str() {
                "none" | "no" | "false" => "none",
                "both" => "both",
                _ if e.get("arrow") == Some(&Value::Bool(false)) => "none",
                _ => "end",
            };
            (!from.is_empty() && !to.is_empty()).then(|| DiagramEdge {
                from,
                to,
                label: one_line(e.get("label").or(e.get("text")), MAX_LABEL_CHARS),
                dashed: e.get("dashed") == Some(&Value::Bool(true)) || matches!(style.as_str(), "dashed" | "dotted"),
                arrow: arrow.into(),
                color: color(e.get("color").or(e.get("colour"))),
            })
        })
        .collect();
    let strokes: Vec<DiagramStroke> = list(v, &["strokes", "freehand", "lines"])
        .iter()
        .take(MAX_STROKES)
        .filter_map(|s| {
            let points = s.get("points").and_then(Value::as_array).or(s.as_array())?;
            let mut numbers: Vec<f64> = points.iter().filter_map(Value::as_f64).filter(|n| n.is_finite()).collect();
            numbers.truncate(MAX_STROKE_NUMBERS);
            numbers.truncate(numbers.len() / 2 * 2);
            (numbers.len() >= 4)
                .then(|| DiagramStroke { points: numbers, color: color(s.get("color").or(s.get("colour"))) })
        })
        .collect();
    if nodes.is_empty() && strokes.is_empty() {
        return None;
    }
    let flow = match one_line(v.get("flow").or(v.get("direction")), 20).to_ascii_lowercase().as_str() {
        "right" | "lr" | "horizontal" | "left-to-right" | "across" => "right",
        _ => "down",
    };
    Some(DiagramSpec { title: one_line(v.get("title"), MAX_TITLE_CHARS), flow: flow.into(), nodes, edges, strokes })
}

/// The description as the model may write it, to show it its own earlier turns.
pub fn spec_json(s: &DiagramSpec, into: &mut Value) {
    let mut put = |key: &str, v: Value| into[key] = v;
    if !s.title.is_empty() {
        put("title", json!(s.title));
    }
    if s.flow == "right" {
        put("flow", json!("right"));
    }
    let nodes: Vec<Value> = s
        .nodes
        .iter()
        .map(|n| {
            let mut o = json!({ "id": n.id, "text": n.text });
            if n.shape != "box" {
                o["shape"] = json!(n.shape);
            }
            if !n.color.is_empty() {
                o["color"] = json!(n.color);
            }
            if let (Some(c), Some(r)) = (n.col, n.row) {
                o["col"] = json!(c);
                o["row"] = json!(r);
            }
            o
        })
        .collect();
    let edges: Vec<Value> = s
        .edges
        .iter()
        .map(|e| {
            let mut o = json!({ "from": e.from, "to": e.to });
            if !e.label.is_empty() {
                o["label"] = json!(e.label);
            }
            if e.dashed {
                o["dashed"] = json!(true);
            }
            if e.arrow != "end" {
                o["arrow"] = json!(e.arrow);
            }
            if !e.color.is_empty() {
                o["color"] = json!(e.color);
            }
            o
        })
        .collect();
    if !nodes.is_empty() {
        put("nodes", json!(nodes));
    }
    if !edges.is_empty() {
        put("edges", json!(edges));
    }
    if !s.strokes.is_empty() {
        let strokes: Vec<Value> = s
            .strokes
            .iter()
            .map(|k| {
                let mut o = json!({ "points": k.points });
                if !k.color.is_empty() {
                    o["color"] = json!(k.color);
                }
                o
            })
            .collect();
        put("strokes", json!(strokes));
    }
}

// ---- the blocks: their text, size and place

/// A block's text in lines that fit it. True when some of it had to go.
fn wrap(text: &str) -> (Vec<String>, bool) {
    let mut lines: Vec<String> = vec![];
    let mut line = String::new();
    for word in text.split_whitespace() {
        let mut word = word.to_string();
        loop {
            let letters = word.chars().count();
            if line.is_empty() && letters > WRAP {
                lines.push(word.chars().take(WRAP).collect());
                word = word.chars().skip(WRAP).collect();
            } else if line.is_empty() {
                line = word;
                break;
            } else if line.chars().count() + 1 + letters <= WRAP {
                line.push(' ');
                line.push_str(&word);
                break;
            } else {
                lines.push(std::mem::take(&mut line));
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    let cut = lines.len() > MAX_LINES;
    if cut {
        lines.truncate(MAX_LINES);
        lines[MAX_LINES - 1].push('…');
    }
    (lines, cut)
}

/// The size of a block around its text: even numbers, so that the middle of each side is on
/// the lattice the connectors run on.
fn size(shape: &str, lines: &[String]) -> (i32, i32) {
    let tw = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f64 * CHAR;
    let th = lines.len().max(1) as f64 * LINE;
    let (w, h) = match shape {
        "diamond" => (tw * 1.5 + 2.4, th * 1.7 + 1.4),
        "ellipse" => (tw * 1.3 + 2.0, th * 1.4 + 1.2),
        "cylinder" => (tw + 2.0, th + 2.6),
        "text" => (tw + 0.8, th + 0.4),
        _ => (tw + 2.0, th + 1.2),
    };
    let even = |v: f64, least: i32| ((v / 2.0).ceil() as i32 * 2).max(least);
    (even(w, 4), even(h, 2))
}

/// A block where it is drawn: its middle and its size, on the lattice.
#[derive(Debug, Clone)]
struct Placed {
    lines: Vec<String>,
    cx: i32,
    cy: i32,
    w: i32,
    h: i32,
}

impl Placed {
    fn left(&self) -> i32 {
        self.cx - self.w / 2
    }
    fn right(&self) -> i32 {
        self.cx + self.w / 2
    }
    fn top(&self) -> i32 {
        self.cy - self.h / 2
    }
    fn bottom(&self) -> i32 {
        self.cy + self.h / 2
    }
    /// The middle of a side (0 right, 1 bottom, 2 left, 3 top), where connectors meet the block.
    fn port(&self, side: usize) -> (i32, i32) {
        match side {
            0 => (self.right(), self.cy),
            1 => (self.cx, self.bottom()),
            2 => (self.left(), self.cy),
            _ => (self.cx, self.top()),
        }
    }
}

/// The way out of a side, and the way a line runs: right, down, left, up.
const DIRS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// Where each block goes in the grid, as (col, row) from 0 in half cells (a layer with fewer
/// blocks than the widest sits in the middle of it). The model's own places when it gave one
/// to every block; else the blocks in layers along the connectors.
fn cells(s: &DiagramSpec, edges: &[(usize, usize)], problems: &mut Vec<String>) -> Vec<(i32, i32)> {
    let n = s.nodes.len();
    let given: Vec<Option<(i32, i32)>> = s.nodes.iter().map(|b| b.col.zip(b.row)).collect();
    let mut cells: Vec<(i32, i32)> = if n > 0 && given.iter().all(Option::is_some) {
        let all: Vec<(i32, i32)> = given.into_iter().flatten().collect();
        let (c0, r0) = (all.iter().map(|c| c.0).min().unwrap_or(0), all.iter().map(|c| c.1).min().unwrap_or(0));
        let mut out = vec![];
        for (i, (c, r)) in all.into_iter().enumerate() {
            let (c, r) = (c - c0, r - r0);
            if c >= MAX_GRID || r >= MAX_GRID {
                problems.push(format!(
                    "Block \"{}\" is too far out (the grid has {MAX_GRID} columns and rows): it was brought in.",
                    s.nodes[i].id
                ));
            }
            out.push((2 * c.min(MAX_GRID - 1), 2 * r.min(MAX_GRID - 1)));
        }
        out
    } else {
        layers(n, edges, s.flow == "right")
    };
    // Two blocks in one cell: the later one moves along its row.
    let mut taken: HashMap<(i32, i32), usize> = HashMap::new();
    for i in 0..n {
        if let Some(&first) = taken.get(&cells[i]) {
            problems.push(format!(
                "Blocks \"{}\" and \"{}\" are in the same cell (col {}, row {}): give each block a cell of its own.",
                s.nodes[first].id,
                s.nodes[i].id,
                cells[i].0 / 2,
                cells[i].1 / 2
            ));
            while taken.contains_key(&cells[i]) {
                cells[i].0 += 2;
            }
        }
        taken.insert(cells[i], i);
    }
    cells
}

/// The blocks in layers: each one a layer after the last block that leads to it, and within a
/// layer near the blocks that lead to it. A connector that closes a loop does not count.
fn layers(n: usize, edges: &[(usize, usize)], across: bool) -> Vec<(i32, i32)> {
    let mut out: Vec<Vec<usize>> = vec![vec![]; n];
    for &(a, b) in edges {
        out[a].push(b);
    }
    // Depth first: a connector to a block still being walked from goes back, and is left out.
    let mut state = vec![0u8; n];
    let mut order: Vec<usize> = vec![];
    let mut forward: Vec<(usize, usize)> = vec![];
    for root in 0..n {
        if state[root] != 0 {
            continue;
        }
        let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
        state[root] = 1;
        while let Some(&mut (at, ref mut next)) = stack.last_mut() {
            if let Some(&to) = out[at].get(*next) {
                *next += 1;
                match state[to] {
                    0 => {
                        forward.push((at, to));
                        state[to] = 1;
                        stack.push((to, 0));
                    }
                    2 => forward.push((at, to)),
                    _ => {}
                }
            } else {
                state[at] = 2;
                order.push(at);
                stack.pop();
            }
        }
    }
    order.reverse();
    let mut layer = vec![0usize; n];
    for &at in &order {
        for &(a, b) in &forward {
            if a == at {
                layer[b] = layer[b].max(layer[at] + 1);
            }
        }
    }
    let depth = layer.iter().copied().max().map_or(0, |d| d + 1);
    let mut place = vec![0f64; n];
    let mut rows: Vec<Vec<usize>> = vec![vec![]; depth];
    for i in 0..n {
        rows[layer[i]].push(i);
    }
    let widest = rows.iter().map(Vec::len).max().unwrap_or(1);
    let mut cells = vec![(0, 0); n];
    for (l, row) in rows.iter_mut().enumerate() {
        let before = |i: usize| -> f64 {
            let from: Vec<f64> = forward.iter().filter(|e| e.1 == i).map(|e| place[e.0]).collect();
            if from.is_empty() {
                f64::MAX
            } else {
                from.iter().sum::<f64>() / from.len() as f64
            }
        };
        let keys: HashMap<usize, f64> = row.iter().map(|&i| (i, before(i))).collect();
        row.sort_by(|a, b| keys[a].partial_cmp(&keys[b]).unwrap_or(std::cmp::Ordering::Equal).then(a.cmp(b)));
        let shift = widest - row.len();
        for (k, &i) in row.iter().enumerate() {
            let along = (2 * k + shift) as i32;
            place[i] = along as f64;
            cells[i] = if across { (2 * l as i32, along) } else { (along, 2 * l as i32) };
        }
    }
    cells
}

// ---- the connectors: a way for each, around the blocks

/// A connector as drawn: from a block to a block, through these points.
#[derive(Debug, Clone)]
struct Route {
    from: usize,
    to: usize,
    points: Vec<(i32, i32)>,
}

struct Lattice {
    w: i32,
    h: i32,
    /// Points a block lies on.
    blocked: Vec<bool>,
    /// The connectors through each point: which one, and whether it runs across there.
    used: HashMap<(i32, i32), Vec<(usize, bool)>>,
}

impl Lattice {
    fn new(w: i32, h: i32, blocks: &[Placed]) -> Self {
        let mut blocked = vec![false; ((w + 1) * (h + 1)) as usize];
        for b in blocks {
            for y in b.top().max(0)..=b.bottom().min(h) {
                for x in b.left().max(0)..=b.right().min(w) {
                    blocked[(y * (w + 1) + x) as usize] = true;
                }
            }
        }
        Self { w, h, blocked, used: HashMap::new() }
    }

    fn free(&self, (x, y): (i32, i32)) -> bool {
        x >= 0 && y >= 0 && x <= self.w && y <= self.h && !self.blocked[(y * (self.w + 1) + x) as usize]
    }

    /// What it costs a connector to pass a point where others are: little to join one that
    /// goes to the same block, more to cross one, most to run along one it has nothing to do with.
    fn others(&self, at: (i32, i32), across: bool, kin: &dyn Fn(usize) -> bool) -> u32 {
        let Some(there) = self.used.get(&at) else { return 0 };
        there
            .iter()
            .map(|&(e, a)| {
                if a != across {
                    8
                } else if kin(e) {
                    2
                } else {
                    30
                }
            })
            .sum()
    }

    /// The cheapest way from a side of one block to a side of another: few bends, no block
    /// in the way, other connectors crossed only when it saves a long way round.
    fn route(&self, from: &Placed, to: &Placed, kin: &dyn Fn(usize) -> bool) -> Option<Vec<(i32, i32)>> {
        const BEND: u32 = 3;
        let goals: Vec<((i32, i32), usize)> = (0..4).map(|side| (to.port(side), (side + 2) % 4)).collect();
        let ahead = |(x, y): (i32, i32)| {
            goals.iter().map(|&((gx, gy), _)| (gx - x).abs() + (gy - y).abs()).min().unwrap_or(0) as u32
        };
        let key = |(x, y): (i32, i32), dir: usize| ((y * (self.w + 1) + x) as usize) * 4 + dir;
        let mut best: HashMap<usize, u32> = HashMap::new();
        let mut came: HashMap<usize, usize> = HashMap::new();
        let mut heap = BinaryHeap::new();
        let mut starts: HashMap<usize, (i32, i32)> = HashMap::new();
        for (side, &(dx, dy)) in DIRS.iter().enumerate() {
            let port = from.port(side);
            let at = (port.0 + dx, port.1 + dy);
            if !self.free(at) {
                continue;
            }
            let cost = 1 + self.others(at, side % 2 == 0, kin);
            best.insert(key(at, side), cost);
            starts.insert(key(at, side), port);
            heap.push(Reverse((cost + ahead(at), cost, at, side)));
        }
        while let Some(Reverse((_, cost, at, dir))) = heap.pop() {
            if best.get(&key(at, dir)).is_some_and(|&b| b < cost) {
                continue;
            }
            for (turn, &(dx, dy)) in DIRS.iter().enumerate() {
                if turn == (dir + 2) % 4 {
                    continue;
                }
                let next = (at.0 + dx, at.1 + dy);
                let bend = if turn == dir { 0 } else { BEND };
                if goals.contains(&(next, turn)) {
                    // Arrived: back along the way it came.
                    let mut points = vec![next, at];
                    let mut k = key(at, dir);
                    while let Some(&before) = came.get(&k) {
                        let p = before / 4;
                        points.push(((p as i32) % (self.w + 1), (p as i32) / (self.w + 1)));
                        k = before;
                    }
                    points.push(starts[&k]);
                    points.reverse();
                    return Some(straighten(points));
                }
                if !self.free(next) {
                    continue;
                }
                let cost = cost + 1 + bend + self.others(next, turn % 2 == 0, kin);
                let k = key(next, turn);
                if best.get(&k).is_none_or(|&b| cost < b) {
                    best.insert(k, cost);
                    came.insert(k, key(at, dir));
                    heap.push(Reverse((cost + ahead(next), cost, next, turn)));
                }
            }
        }
        None
    }

    /// Remembers where a connector runs, for those drawn after it.
    fn take(&mut self, edge: usize, points: &[(i32, i32)]) {
        for pair in points.windows(2) {
            let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
            let across = y0 == y1;
            let steps = (x1 - x0).abs().max((y1 - y0).abs());
            for k in 0..=steps {
                let at = (x0 + (x1 - x0).signum() * k, y0 + (y1 - y0).signum() * k);
                let there = self.used.entry(at).or_default();
                if !there.contains(&(edge, across)) {
                    there.push((edge, across));
                }
            }
        }
    }
}

/// The corners of a path, without the points on the straight stretches between them.
fn straighten(points: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
    let mut out: Vec<(i32, i32)> = vec![];
    for p in points {
        if out.last() == Some(&p) {
            continue;
        }
        if out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            if (a.0 == b.0 && b.0 == p.0) || (a.1 == b.1 && b.1 == p.1) {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

// ---- the check

/// The straight stretches of a connector, each from the lower end to the higher.
fn stretches(r: &Route) -> Vec<((i32, i32), (i32, i32))> {
    r.points.windows(2).map(|p| (p[0].min(p[1]), p[0].max(p[1]))).collect()
}

/// Looks at the connectors as drawn, knowing nothing of how they were found: that each goes
/// from its block to its block in straight stretches, through no block, and along no connector
/// it has nothing to do with. Returns what is wrong, and how many times connectors cross.
fn audit(names: &[&str], blocks: &[Placed], routes: &[Route]) -> (Vec<String>, u32) {
    let mut wrong = vec![];
    let name = |r: &Route| format!("{} → {}", names[r.from], names[r.to]);
    let on_border = |b: &Placed, (x, y): (i32, i32)| {
        let inside = x >= b.left() && x <= b.right() && y >= b.top() && y <= b.bottom();
        inside && (x == b.left() || x == b.right() || y == b.top() || y == b.bottom())
    };
    for r in routes {
        let (Some(&first), Some(&last)) = (r.points.first(), r.points.last()) else { continue };
        if r.points.len() < 2 || !on_border(&blocks[r.from], first) || !on_border(&blocks[r.to], last) {
            wrong.push(format!("The connector {} does not reach both its blocks.", name(r)));
        }
        if r.points.windows(2).any(|p| p[0].0 != p[1].0 && p[0].1 != p[1].1) {
            wrong.push(format!("The connector {} is not made of straight stretches.", name(r)));
        }
        for (i, b) in blocks.iter().enumerate() {
            // Through a block: a stretch with a part strictly inside it.
            let through = stretches(r).iter().any(|&((x0, y0), (x1, y1))| {
                if y0 == y1 {
                    y0 > b.top() && y0 < b.bottom() && x1 > b.left() && x0 < b.right()
                } else {
                    x0 > b.left() && x0 < b.right() && y1 > b.top() && y0 < b.bottom()
                }
            });
            if through {
                wrong.push(format!("The connector {} goes through the block \"{}\".", name(r), names[i]));
            }
        }
    }
    let mut crossings = 0;
    for (i, a) in routes.iter().enumerate() {
        for b in &routes[i + 1..] {
            let kin = a.from == b.from || a.from == b.to || a.to == b.from || a.to == b.to;
            let mut along = false;
            for &((ax0, ay0), (ax1, ay1)) in &stretches(a) {
                for &((bx0, by0), (bx1, by1)) in &stretches(b) {
                    let (a_across, b_across) = (ay0 == ay1, by0 == by1);
                    if a_across != b_across {
                        let ((hx0, hy, hx1), (vx, vy0, vy1)) = if a_across {
                            ((ax0, ay0, ax1), (bx0, by0, by1))
                        } else {
                            ((bx0, by0, bx1), (ax0, ay0, ay1))
                        };
                        if vx > hx0 && vx < hx1 && hy > vy0 && hy < vy1 {
                            crossings += 1;
                        }
                    } else if a_across && ay0 == by0 {
                        along |= ax1.min(bx1) - ax0.max(bx0) >= 1;
                    } else if !a_across && ax0 == bx0 {
                        along |= ay1.min(by1) - ay0.max(by0) >= 1;
                    }
                }
            }
            if along && !kin {
                wrong.push(format!(
                    "The connectors {} and {} run along the same line, which reads as if they were joined.",
                    name(a),
                    name(b)
                ));
            }
        }
    }
    (wrong, crossings)
}

// ---- the whole

fn rect(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// Draws a diagram from its description: the blocks in their places, each connector on its
/// way, the lines drawn by hand where the model put them. `problems` says what the check found
/// and what of the description could not be drawn.
pub fn lay_out(s: &DiagramSpec) -> Drawing {
    let mut problems: Vec<String> = vec![];
    // Blocks by name: the first of a name counts.
    let mut index: HashMap<&str, usize> = HashMap::new();
    for (i, n) in s.nodes.iter().enumerate() {
        if index.contains_key(n.id.as_str()) {
            problems.push(format!("Two blocks are called \"{}\": connectors go to the first of them.", n.id));
        } else {
            index.insert(&n.id, i);
        }
    }
    let mut ends: Vec<(usize, usize, &DiagramEdge)> = vec![];
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    for e in &s.edges {
        match (index.get(e.from.as_str()), index.get(e.to.as_str())) {
            (Some(&a), Some(&b)) if a == b => problems
                .push(format!("The connector {} → {} goes from a block to itself: it was left out.", e.from, e.to)),
            (Some(&a), Some(&b)) => {
                if seen.insert((a, b)) {
                    ends.push((a, b, e));
                }
            }
            (from, _) => {
                let missing = if from.is_none() { &e.from } else { &e.to };
                problems.push(format!(
                    "The connector {} → {} names a block \"{missing}\" that is not among the blocks: it was left out.",
                    e.from, e.to
                ));
            }
        }
    }
    let pairs: Vec<(usize, usize)> = ends.iter().map(|e| (e.0, e.1)).collect();
    let cells = cells(s, &pairs, &mut problems);

    // The size of every block, and of the cells that hold them.
    let mut texts: Vec<Vec<String>> = vec![];
    let mut sizes: Vec<(i32, i32)> = vec![];
    for n in &s.nodes {
        let (lines, cut) = wrap(&n.text);
        if cut {
            problems.push(format!("The text of block \"{}\" is too long for a block: it was cut.", n.id));
        }
        sizes.push(size(&n.shape, &lines));
        texts.push(lines);
    }
    let cw = sizes.iter().map(|s| s.0).max().unwrap_or(6) + GAP_X;
    let ch = sizes.iter().map(|s| s.1).max().unwrap_or(4) + GAP_Y;
    let reach =
        |k: usize| s.strokes.iter().flat_map(|l| l.points.iter().skip(k).step_by(2)).fold(0f64, |a, &b| a.max(b));
    let span = |cells: i32, drawn: f64| cells.max(drawn.ceil() as i32).clamp(1, MAX_GRID);
    let cols = span(cells.iter().map(|c| (c.0 + 3) / 2).max().unwrap_or(0), reach(0));
    let rows = span(cells.iter().map(|c| (c.1 + 3) / 2).max().unwrap_or(0), reach(1));
    let title_height = if s.title.is_empty() { 0 } else { 3 };
    let title_width = (s.title.chars().count() as f64 * CHAR * 1.2).ceil() as i32 + 2 * MARGIN;
    let grid = cols * cw;
    let width = (grid + 2 * MARGIN).max(title_width);
    // The grid in the middle, on the lattice.
    let left = (width - grid) / 2;
    let top = MARGIN + title_height;
    let height = top + rows * ch + MARGIN;
    let blocks: Vec<Placed> = (0..s.nodes.len())
        .map(|i| Placed {
            lines: texts[i].clone(),
            cx: left + (cells[i].0 + 1) * cw / 2,
            cy: top + (cells[i].1 + 1) * ch / 2,
            w: sizes[i].0,
            h: sizes[i].1,
        })
        .collect();

    // The connectors, the short ones first: the long ones find their way around them.
    let mut lattice = Lattice::new(width, height, &blocks);
    let mut order: Vec<usize> = (0..ends.len()).collect();
    let far = |&(a, b, _): &(usize, usize, &DiagramEdge)| {
        (blocks[a].cx - blocks[b].cx).abs() + (blocks[a].cy - blocks[b].cy).abs()
    };
    order.sort_by_key(|&i| (far(&ends[i]), i));
    let mut routes: Vec<(usize, Route)> = vec![];
    for i in order {
        let (a, b, e) = ends[i];
        let kin = |other: usize| {
            let (c, d, _) = ends[other];
            c == a || c == b || d == a || d == b
        };
        match lattice.route(&blocks[a], &blocks[b], &kin) {
            Some(points) => {
                lattice.take(i, &points);
                routes.push((i, Route { from: a, to: b, points }));
            }
            None => {
                problems.push(format!("No way was found for the connector {} → {}: it was left out.", e.from, e.to))
            }
        }
    }
    routes.sort_by_key(|r| r.0);
    let names: Vec<&str> = s.nodes.iter().map(|n| n.id.as_str()).collect();
    let drawn: Vec<Route> = routes.iter().map(|r| r.1.clone()).collect();
    let (wrong, crossings) = audit(&names, &blocks, &drawn);
    problems.extend(wrong);

    // What is drawn, from the bottom up: lines by hand, connectors, blocks, the words on connectors.
    let mut shapes: Vec<Shape> = vec![];
    for line in &s.strokes {
        let points = line
            .points
            .chunks(2)
            .flat_map(|p| {
                [
                    (left as f64 + p[0] * cw as f64).clamp(0.0, width as f64),
                    (top as f64 + p[1] * ch as f64).clamp(0.0, height as f64),
                ]
            })
            .collect();
        shapes.push(Shape { kind: "stroke".into(), points, color: line.color.clone(), ..Default::default() });
    }
    let boxes: Vec<(f64, f64, f64, f64)> = blocks
        .iter()
        .map(|b| (b.left() as f64 - 0.3, b.top() as f64 - 0.3, b.w as f64 + 0.6, b.h as f64 + 0.6))
        .collect();
    let mut labels: Vec<Shape> = vec![];
    for (i, r) in &routes {
        let e = ends[*i].2;
        shapes.push(Shape {
            kind: "line".into(),
            points: r.points.iter().flat_map(|&(x, y)| [x as f64, y as f64]).collect(),
            dashed: e.dashed,
            arrow: if e.arrow == "none" { String::new() } else { e.arrow.clone() },
            color: e.color.clone(),
            ..Default::default()
        });
        if e.label.is_empty() {
            continue;
        }
        // The words of a connector, on its longest stretch that has room for them.
        let (w, h) = (e.label.chars().count() as f64 * CHAR + 0.8, LINE + 0.1);
        let mut parts = stretches(r);
        parts.sort_by_key(|&((x0, y0), (x1, y1))| Reverse((x1 - x0) + (y1 - y0)));
        let at = |&((x0, y0), (x1, y1)): &((i32, i32), (i32, i32))| {
            ((x0 + x1) as f64 / 2.0 - w / 2.0, (y0 + y1) as f64 / 2.0 - h / 2.0, w, h)
        };
        let clear = |b: &(f64, f64, f64, f64)| {
            !boxes.iter().any(|n| rect(*b, *n)) && !labels.iter().any(|l| rect(*b, (l.x, l.y, l.w, l.h)))
        };
        let Some(spot) = parts.iter().map(at).find(clear).or(parts.first().map(at)) else { continue };
        labels.push(Shape {
            kind: "label".into(),
            x: spot.0.clamp(0.0, (width as f64 - w).max(0.0)),
            y: spot.1,
            w,
            h,
            text: e.label.clone(),
            size: 0.9,
            color: e.color.clone(),
            ..Default::default()
        });
    }
    for (n, b) in s.nodes.iter().zip(&blocks) {
        shapes.push(Shape {
            kind: n.shape.clone(),
            x: b.left() as f64,
            y: b.top() as f64,
            w: b.w as f64,
            h: b.h as f64,
            text: b.lines.join("\n"),
            color: n.color.clone(),
            size: 1.0,
            ..Default::default()
        });
    }
    shapes.extend(labels);
    if !s.title.is_empty() {
        shapes.push(Shape {
            kind: "title".into(),
            x: 0.0,
            y: MARGIN as f64 - 0.6,
            w: width as f64,
            h: 2.0,
            text: s.title.clone(),
            size: 1.2,
            ..Default::default()
        });
    }
    Drawing {
        width: width as f64,
        height: height as f64,
        shapes,
        blocks: s.nodes.len() as u32,
        connectors: routes.len() as u32,
        crossings,
        problems,
        looked: String::new(),
    }
}

/// Whether the model should have another go at its description.
pub fn wants_mending(d: &Drawing) -> bool {
    !d.problems.is_empty() || d.crossings >= MANY_CROSSINGS
}

/// What the check found in the diagrams of an answer, said to the model that described them.
/// None when there is nothing to correct.
pub fn report(drawings: &[&Drawing]) -> Option<String> {
    let mut found: Vec<String> = vec![];
    for d in drawings.iter().filter(|d| wants_mending(d)) {
        found.extend(d.problems.iter().cloned());
        if d.crossings >= MANY_CROSSINGS {
            found.push(format!(
                "{} connectors cross one another: place the blocks so that fewer do, with a \"col\" and a \"row\" for every block.",
                d.crossings
            ));
        }
    }
    if found.is_empty() {
        return None;
    }
    let mut s =
        String::from("Scout drew the diagram from your description and checked the result. This is what it found:\n");
    for f in &found {
        s.push_str("- ");
        s.push_str(f);
        s.push('\n');
    }
    s.push_str(
        "Write your answer again, in full, with the description corrected: every connector between blocks that \
         exist, every block in a cell of its own (or with no \"col\" and \"row\" at all, and Scout places them). \
         Do not mention this check in the answer.",
    );
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn described(v: Value) -> DiagramSpec {
        spec(&v).expect("a diagram")
    }

    fn lines(d: &Drawing) -> Vec<&Shape> {
        d.shapes.iter().filter(|s| s.kind == "line").collect()
    }

    fn block<'a>(d: &'a Drawing, text: &str) -> &'a Shape {
        d.shapes.iter().find(|s| s.text == text && s.kind != "label").expect("the block")
    }

    #[test]
    fn a_description_is_tidied() {
        let s = described(json!({
            "title": "  How it\nworks ", "flow": "LR",
            "nodes": [
                {"id": 1, "label": "Input", "shape": "Start", "color": "Green"},
                {"id": "b", "text": "Is it valid?", "shape": "decision", "colour": "red", "col": "2", "row": 1.2},
                {"text": "no name"},
            ],
            "edges": [
                {"source": "1", "target": "b", "text": "tokens", "style": "dotted"},
                {"from": "b", "to": "1", "arrow": false},
                {"from": "b"},
            ],
            "strokes": [[0, 0, 1, 1], {"points": [0, 0, 1, 1, 2], "color": "pink"}, [1, 1]],
        }));
        assert_eq!(
            (s.title.as_str(), s.flow.as_str(), s.nodes.len(), s.edges.len(), s.strokes.len()),
            ("How it works", "right", 2, 2, 2)
        );
        assert_eq!(
            (s.nodes[0].id.as_str(), s.nodes[0].shape.as_str(), s.nodes[0].color.as_str()),
            ("1", "round", "green")
        );
        assert_eq!(
            (s.nodes[1].shape.as_str(), s.nodes[1].color.as_str(), s.nodes[1].col, s.nodes[1].row),
            ("diamond", "", Some(2), Some(1))
        );
        assert_eq!((s.edges[0].label.as_str(), s.edges[0].dashed, s.edges[0].arrow.as_str()), ("tokens", true, "end"));
        assert_eq!(s.edges[1].arrow, "none");
        assert_eq!((s.strokes[1].points.len(), s.strokes[1].color.as_str()), (4, "pink"));
        // Nothing to draw is no diagram, and there is a limit to what one holds.
        assert!(spec(&json!({"title": "empty", "edges": [{"from": "a", "to": "b"}]})).is_none());
        let many: Vec<Value> = (0..60).map(|i| json!({"id": i, "text": "x".repeat(200)})).collect();
        let big = described(json!({ "nodes": many }));
        assert_eq!((big.nodes.len(), big.nodes[0].text.len()), (MAX_NODES, MAX_TEXT_CHARS));
        // It reads back as it may be written.
        let mut again = json!({});
        spec_json(&s, &mut again);
        assert_eq!(spec(&again), Some(s));
    }

    #[test]
    fn text_is_set_in_lines_that_fit_a_block() {
        assert_eq!(wrap("Scaled dot-product attention").0, ["Scaled", "dot-product", "attention"]);
        assert_eq!(wrap("a b c").0, ["a b c"]);
        assert_eq!(wrap("Pneumonoultramicroscopic word").0, ["Pneumonoultramic", "roscopic word"]);
        let (lines, cut) = wrap(&"several words ".repeat(12));
        assert!(cut && lines.len() == MAX_LINES && lines[3].ends_with('…'));
        assert!(wrap("  ").0.is_empty());
        // Every block is an even number of units each way, whatever its shape.
        for shape in ["box", "round", "ellipse", "diamond", "cylinder", "note", "text"] {
            let (w, h) = size(shape, &wrap("Is the input valid?").0);
            assert!(w % 2 == 0 && h % 2 == 0 && w >= 4 && h >= 2, "{shape}: {w}x{h}");
        }
    }

    #[test]
    fn blocks_are_laid_in_layers_along_the_connectors() {
        let d = lay_out(&described(json!({
            "nodes": [{"id": "a", "text": "Read"}, {"id": "b", "text": "Check"}, {"id": "c", "text": "Store"}, {"id": "d", "text": "Report"}],
            "edges": [{"from": "a", "to": "b"}, {"from": "b", "to": "c"}, {"from": "b", "to": "d"}, {"from": "d", "to": "a", "label": "again"}],
        })));
        assert_eq!((d.blocks, d.connectors, d.problems.clone()), (4, 4, vec![]));
        let (a, b, c, e) = (block(&d, "Read"), block(&d, "Check"), block(&d, "Store"), block(&d, "Report"));
        // Down the page: each layer under the one before, the two that follow "Check" side by side.
        assert!(a.y < b.y && b.y < c.y && (c.y - e.y).abs() < 1e-9 && c.x != e.x, "{a:?} {b:?} {c:?} {e:?}");
        assert!((a.x + a.w / 2.0 - (b.x + b.w / 2.0)).abs() < 1e-9, "a block over the one it leads to");
        // Across the page with "flow": "right".
        let across = lay_out(&described(json!({
            "flow": "right",
            "nodes": [{"id": "a", "text": "Read"}, {"id": "b", "text": "Check"}],
            "edges": [{"from": "a", "to": "b"}],
        })));
        assert!(
            block(&across, "Read").x < block(&across, "Check").x
                && block(&across, "Read").y == block(&across, "Check").y
        );
        // A straight connector between neighbours: two points, from side to side.
        let only = lines(&across)[0];
        assert_eq!(only.points.len(), 4);
        assert_eq!((only.points[1], only.arrow.as_str()), (only.points[3], "end"));
    }

    #[test]
    fn a_connector_goes_around_the_block_in_its_way() {
        // Three in a row, and a connector from the first to the last.
        let d = lay_out(&described(json!({
            "nodes": [
                {"id": "a", "text": "First", "col": 0, "row": 0},
                {"id": "b", "text": "Second", "col": 1, "row": 0},
                {"id": "c", "text": "Third", "col": 2, "row": 0},
            ],
            "edges": [{"from": "a", "to": "b"}, {"from": "b", "to": "c"}, {"from": "a", "to": "c", "label": "skips"}],
        })));
        assert_eq!((d.connectors, d.crossings, d.problems.clone()), (3, 0, vec![]));
        let around = lines(&d)[2];
        let middle = block(&d, "Second");
        assert!(around.points.len() >= 8, "it bends: {:?}", around.points);
        for p in around.points.chunks(2) {
            let inside = p[0] > middle.x && p[0] < middle.x + middle.w && p[1] > middle.y && p[1] < middle.y + middle.h;
            assert!(!inside, "{p:?} is in the block");
        }
        // Its words are on it, and on no block.
        let words = d.shapes.iter().find(|s| s.kind == "label").unwrap();
        assert_eq!(words.text, "skips");
        for b in d.shapes.iter().filter(|s| matches!(s.kind.as_str(), "box")) {
            assert!(!rect((words.x, words.y, words.w, words.h), (b.x, b.y, b.w, b.h)));
        }
        // Everything is on the sheet.
        for s in &d.shapes {
            assert!(s.x >= 0.0 && s.y >= 0.0 && s.x + s.w <= d.width && s.y + s.h <= d.height, "{s:?}");
            for p in s.points.chunks(2) {
                assert!(p[0] >= 0.0 && p[0] <= d.width && p[1] >= 0.0 && p[1] <= d.height);
            }
        }
    }

    #[test]
    fn what_is_wrong_with_a_description_is_said() {
        let d = lay_out(&described(json!({
            "nodes": [
                {"id": "a", "text": "One", "col": 0, "row": 0},
                {"id": "b", "text": "Two", "col": 0, "row": 0},
                {"id": "a", "text": "One again", "col": 3, "row": 0},
                {"id": "c", "text": &"elaborate ".repeat(6), "col": 1, "row": 30},
            ],
            "edges": [{"from": "a", "to": "b"}, {"from": "a", "to": "zz"}, {"from": "b", "to": "b"}, {"from": "a", "to": "b"}],
        })));
        let said = d.problems.join("\n");
        for part in [
            "Two blocks are called \"a\"",
            "names a block \"zz\" that is not among the blocks",
            "from a block to itself",
            "Blocks \"a\" and \"b\" are in the same cell (col 0, row 0)",
            "Block \"c\" is too far out",
            "The text of block \"c\" is too long",
        ] {
            assert!(said.contains(part), "missing: {part}\n{said}");
        }
        // What can be drawn is drawn: the one connector that makes sense, once.
        assert_eq!((d.blocks, d.connectors), (4, 1));
        assert!(wants_mending(&d));
        let told = report(&[&d]).unwrap();
        assert!(told.contains("- Two blocks are called \"a\"") && told.contains("Write your answer again"));
        // A sound diagram needs no second go.
        let fine = lay_out(&described(
            json!({"nodes": [{"id": "a", "text": "One"}, {"id": "b", "text": "Two"}], "edges": [{"from": "a", "to": "b"}]}),
        ));
        assert!(!wants_mending(&fine) && report(&[&fine]).is_none());
    }

    #[test]
    fn the_check_sees_what_a_drawing_gets_wrong() {
        let blocks: Vec<Placed> =
            [(4, 4), (16, 4), (28, 4)].iter().map(|&(cx, cy)| Placed { lines: vec![], cx, cy, w: 4, h: 2 }).collect();
        let names = ["a", "b", "c"];
        let route = |from: usize, to: usize, points: &[(i32, i32)]| Route { from, to, points: points.to_vec() };
        // Straight through the block in the middle.
        let (wrong, _) = audit(&names, &blocks, &[route(0, 2, &[(6, 4), (26, 4)])]);
        assert_eq!(wrong, ["The connector a → c goes through the block \"b\"."]);
        // Ends in the air, and runs at a slant.
        let (wrong, _) = audit(&names, &blocks, &[route(0, 1, &[(6, 4), (10, 8)])]);
        assert!(
            wrong[0].contains("does not reach both its blocks") && wrong[1].contains("not made of straight stretches")
        );
        // Two that cross are counted; two strangers along one line are a fault, two to one block are not.
        let over = route(0, 2, &[(4, 3), (4, 0), (28, 0), (28, 3)]);
        let up = route(1, 1, &[(16, 3), (16, -2)]);
        assert_eq!(audit(&names, &blocks, &[over.clone(), up]).1, 1);
        let blocks4: Vec<Placed> = [(4, 4), (16, 4), (28, 4), (40, 4)]
            .iter()
            .map(|&(cx, cy)| Placed { lines: vec![], cx, cy, w: 4, h: 2 })
            .collect();
        let names4 = ["a", "b", "c", "d"];
        let other = route(1, 3, &[(16, 3), (16, 0), (40, 0), (40, 3)]);
        let (wrong, _) = audit(&names4, &blocks4, &[over.clone(), other]);
        assert_eq!(
            wrong,
            ["The connectors a → c and b → d run along the same line, which reads as if they were joined."]
        );
        let kin = route(1, 2, &[(16, 3), (16, 0), (28, 0), (28, 3)]);
        assert!(audit(&names4, &blocks4, &[over, kin]).0.is_empty());
    }

    #[test]
    fn connectors_keep_out_of_one_anothers_way() {
        // A grid of six with connectors every way: the router's own drawing passes the check.
        let d = lay_out(&described(json!({
            "nodes": [
                {"id": "a", "text": "Client", "col": 0, "row": 0}, {"id": "b", "text": "Gateway", "col": 1, "row": 0},
                {"id": "c", "text": "Cache", "shape": "cylinder", "col": 2, "row": 0},
                {"id": "d", "text": "Worker", "col": 0, "row": 1}, {"id": "e", "text": "Allowed?", "shape": "diamond", "col": 1, "row": 1},
                {"id": "f", "text": "Store", "shape": "cylinder", "col": 2, "row": 1},
            ],
            "edges": [
                {"from": "a", "to": "b"}, {"from": "b", "to": "c"}, {"from": "b", "to": "e"}, {"from": "e", "to": "d", "label": "yes"},
                {"from": "e", "to": "f", "label": "no"}, {"from": "a", "to": "f"}, {"from": "c", "to": "d"}, {"from": "d", "to": "a", "dashed": true},
            ],
        })));
        assert_eq!(d.connectors, 8);
        assert!(d.problems.is_empty(), "{:?}", d.problems);
        assert!(d.crossings <= 3, "{} crossings", d.crossings);
        assert!(lines(&d).iter().any(|l| l.dashed));
    }

    #[test]
    fn lines_by_hand_are_drawn_in_the_grid() {
        let d = lay_out(&described(json!({
            "nodes": [{"id": "a", "text": "Here", "col": 0, "row": 0}],
            "strokes": [{"points": [0, 0, 1, 1, 2.5, 0.5, 99, -4], "color": "pink"}],
        })));
        let hand = d.shapes.iter().find(|s| s.kind == "stroke").unwrap();
        assert_eq!((hand.points.len(), hand.color.as_str()), (8, "pink"));
        // The sheet grows to hold it, as far as a sheet goes, and nothing leaves it.
        let b = block(&d, "Here");
        assert!(d.width > 2.0 * (b.w + GAP_X as f64));
        assert!(hand.points.chunks(2).all(|p| p[0] >= 0.0 && p[0] <= d.width && p[1] >= 0.0 && p[1] <= d.height));
        // Lines alone are a drawing too.
        let alone = lay_out(&described(json!({"strokes": [[0, 0, 2, 1, 3, 3]]})));
        assert_eq!((alone.blocks, alone.shapes.len()), (0, 1));
        assert!(alone.width > 0.0 && alone.height > 0.0);
    }
}
