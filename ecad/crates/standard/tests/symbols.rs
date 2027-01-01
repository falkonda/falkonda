//! What every symbol of ours has to fulfil.

use ecad_sexpr::{Doc, NodeId};
use std::collections::BTreeSet;

type Point = (f64, f64);

fn numbers(doc: &Doc, node: NodeId) -> Vec<f64> {
    (0..9).map_while(|i| doc.text(doc.arg(node, i)?).parse().ok()).collect()
}

fn point(doc: &Doc, node: NodeId, name: &str) -> Point {
    let all = numbers(doc, doc.find(node, name).unwrap());
    (all[0], all[1])
}

fn far(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn from_line(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 { 0.0 } else { ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length };
    let t = t.clamp(0.0, 1.0);
    far(p, (a.0 + t * dx, a.1 + t * dy))
}

/// The shortest way from a point to what is drawn.
fn from_drawing(doc: &Doc, unit: NodeId, p: Point) -> f64 {
    let mut best = f64::MAX;
    for shape in doc.children(unit) {
        let ways: Vec<f64> = match doc.head(shape).unwrap_or_default() {
            "polyline" => {
                let points = doc.find(shape, "pts").unwrap();
                let points: Vec<Point> = doc
                    .find_all(points, "xy")
                    .map(|xy| numbers(doc, xy))
                    .map(|n| (n[0], n[1]))
                    .collect();
                points.windows(2).map(|w| from_line(p, w[0], w[1])).collect()
            }
            "rectangle" => {
                let (a, c) = (point(doc, shape, "start"), point(doc, shape, "end"));
                let (b, d) = ((c.0, a.1), (a.0, c.1));
                [(a, b), (b, c), (c, d), (d, a)].map(|(a, b)| from_line(p, a, b)).to_vec()
            }
            "circle" => {
                let radius = numbers(doc, doc.find(shape, "radius").unwrap())[0];
                // On its edge, or anywhere on a dot.
                let way = far(p, point(doc, shape, "center")) - radius;
                vec![if radius < 0.3 { way.max(0.0) } else { way.abs() }]
            }
            "arc" => {
                let all = ["start", "mid", "end"].map(|n| point(doc, shape, n));
                all.map(|a| far(a, p)).to_vec()
            }
            // Bridges of copper are nothing but their pins.
            "pin" => {
                let (at, [x, y, _]) = (inner(doc, shape), at(doc, shape));
                if far(at, p) < 1e-9 { vec![] } else { vec![from_line(p, at, (x, y))] }
            }
            _ => vec![],
        };
        best = ways.into_iter().fold(best, f64::min);
    }
    best
}

fn at(doc: &Doc, pin: NodeId) -> [f64; 3] {
    numbers(doc, doc.find(pin, "at").unwrap()).try_into().unwrap()
}

fn inner(doc: &Doc, pin: NodeId) -> Point {
    let [x, y, turn] = at(doc, pin);
    let length = numbers(doc, doc.find(pin, "length").unwrap())[0];
    let (sin, cos) = turn.to_radians().sin_cos();
    (x + length * cos, y + length * sin)
}

#[test]
fn every_symbol_can_be_used() {
    let mut wrong = Vec::new();
    for library in ecad_standard::symbols() {
        let mut names = BTreeSet::new();
        for (name, text) in &library.symbols {
            let mut say = |what: String| wrong.push(format!("{}:{name}: {what}", library.name));
            if !names.insert(name) {
                say("is there twice".into());
            }
            let doc = Doc::parse(text.clone()).unwrap();
            let symbol = doc.find(doc.root(), "symbol").unwrap();
            let property = |field: &str| {
                doc.find_all(symbol, "property")
                    .find(|&p| doc.text(doc.arg(p, 0).unwrap()) == field)
                    .map(|p| doc.text(doc.arg(p, 1).unwrap()).into_owned())
            };
            for field in ["Reference", "Value", "Description", "ki_keywords"] {
                if property(field).is_none_or(|t| t.is_empty()) {
                    say(format!("has no {field}"));
                }
            }
            let units: Vec<NodeId> = doc.find_all(symbol, "symbol").collect();
            for &unit in &units {
                // What belongs to several parts, as a common anode, stands in each.
                let mut used = BTreeSet::new();
                for pin in doc.find_all(unit, "pin") {
                    let number = doc.text(doc.arg(doc.find(pin, "number").unwrap(), 0).unwrap());
                    let [x, y, _] = at(&doc, pin);
                    // Two of a name are joined, as the nails of a case.
                    if !used.insert(format!("{number} {x} {y}")) {
                        say(format!("has pin {number} twice"));
                    }
                    if [x, y].iter().any(|v| (v / 1.27 - (v / 1.27).round()).abs() > 1e-6) {
                        say(format!("pin {number} is beside the grid"));
                    }
                    let place = inner(&doc, pin);
                    let way = units.iter().map(|&u| from_drawing(&doc, u, place));
                    let way = way.fold(f64::MAX, f64::min);
                    // One that leads nowhere or that nobody sees needs no end.
                    let is_unseen = doc.text(doc.arg(pin, 0).unwrap()) == "no_connect"
                        || doc.find(pin, "hide").is_some();
                    if way > 0.03 && !is_unseen {
                        say(format!("pin {number} ends {way:.3} mm before the drawing"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}\n{} in all", wrong.join("\n"), wrong.len());
}
