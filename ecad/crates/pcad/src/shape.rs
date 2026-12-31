//! Lines, arcs, areas and texts, which boards and schematics have alike.

use crate::tree::Node;
use ecad_geom::{Angle, Arc, Chain, Geometry, HAlign, Nm, Pt, VAlign, pt};

/// How far lines may be from the arcs they stand for.
pub const ERROR: f64 = 2_000.0;

/// The width of a line that says none.
const USUAL_WIDTH: Nm = 254_000;

pub fn width(n: &Node) -> Nm {
    n.length("width").unwrap_or(USUAL_WIDTH).max(1_000)
}

pub fn degrees(n: &Node, name: &str) -> f64 {
    n.get(name).map_or(0.0, |a| a.number(0))
}

/// How far something is turned as one sees it from the front. What is on the back is turned first and
/// then mirrored.
pub fn angle(n: &Node) -> Angle {
    let turn = degrees(n, "rotation");
    Angle(if n.is("isflipped") { -turn } else { turn }).normalized()
}

fn on_circle(center: Pt, radius: f64, degrees: f64) -> Pt {
    let a = degrees.to_radians();
    pt(center.x + (radius * a.cos()).round() as Nm, center.y - (radius * a.sin()).round() as Nm)
}

/// Part of a circle, or all of it. Angles run counter-clockwise.
fn arc(center: Pt, radius: f64, start: f64, sweep: f64) -> Option<Geometry> {
    if radius < 100.0 {
        return None;
    }
    if sweep.abs() >= 359.99 {
        return Some(Geometry::Circle { center, radius: radius.round() as Nm });
    }
    let at = |part: f64| on_circle(center, radius, start + sweep * part);
    let (a, mid, end) = (at(0.0), at(0.5), at(1.0));
    if a == end || mid == a || mid == end {
        return None;
    }
    Some(Geometry::Arc(Arc { start: a, mid, end }))
}

/// A line or an arc.
pub fn stroke(n: &Node) -> Option<Geometry> {
    let points: Vec<Pt> = n.all("pt").map(Node::point).collect();
    match n.name.as_str() {
        "line" => match points[..] {
            [a, b, ..] if a != b => Some(Geometry::Line(a, b)),
            _ => None,
        },
        "arc" => {
            let radius = f64::from(n.length("radius")?);
            arc(*points.first()?, radius, degrees(n, "startangle"), degrees(n, "sweepangle"))
        }
        // The middle, where it begins and where it ends.
        "triplepointarc" => {
            let [center, a, b] = points[..] else { return None };
            let v = |p: Pt| (f64::from(p.x) - f64::from(center.x), f64::from(center.y) - f64::from(p.y));
            let ((ax, ay), (bx, by)) = (v(a), v(b));
            if a == b {
                return arc(center, ax.hypot(ay), 0.0, 360.0);
            }
            let (from, to) = (ay.atan2(ax), by.atan2(bx));
            let sweep = (to - from).rem_euclid(std::f64::consts::TAU);
            let mid = on_circle(center, (ax.hypot(ay) + bx.hypot(by)) / 2.0, (from + sweep / 2.0).to_degrees());
            Some(if mid == a || mid == b { Geometry::Line(a, b) } else { Geometry::Arc(Arc { start: a, mid, end: b }) })
        }
        _ => None,
    }
}

/// The corners of an area. `None` if they enclose nothing.
pub fn ring(n: &Node) -> Option<Vec<Pt>> {
    let mut points: Vec<Pt> = n.all("pt").map(Node::point).collect();
    points.dedup();
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    (points.len() > 2).then_some(points)
}

pub fn area(n: &Node) -> Option<Chain> {
    ring(n).map(Chain::from_points)
}

/// The sides of an `enhancedPolygon`: each corner says how much of a circle leads to the next, in
/// tenths of a degree.
pub fn sides(n: &Node) -> Vec<Geometry> {
    let corners: Vec<(Pt, f64)> = n.all("polypoint").map(|p| (p.point(), p.atoms.last().map_or(0.0, |_| turn(p)))).collect();
    let next = corners.iter().cycle().skip(1);
    corners.iter().zip(next).filter(|(a, b)| a.0 != b.0).map(|((a, sweep), (b, _))| bent(*a, *b, *sweep)).collect()
}

fn turn(p: &Node) -> f64 {
    let last = p.atoms.iter().rev().find_map(|a| a.text.parse::<f64>().ok());
    if p.atoms.len() < 3 { 0.0 } else { last.unwrap_or(0.0) / 10.0 }
}

/// A line that bends by this many degrees to the left.
fn bent(a: Pt, b: Pt, sweep: f64) -> Geometry {
    if sweep.abs() < 0.05 || sweep.abs() >= 360.0 {
        return Geometry::Line(a, b);
    }
    let (dx, dy) = (f64::from(b.x) - f64::from(a.x), f64::from(b.y) - f64::from(a.y));
    // How far the middle of the arc is from the line, to the right for one that bends to the left.
    let high = (sweep.to_radians() / 4.0).tan() / 2.0;
    let middle = |a: Nm, b: Nm| (f64::from(a) + f64::from(b)) / 2.0;
    let mid = pt((middle(a.x, b.x) - dy * high).round() as Nm, (middle(a.y, b.y) + dx * high).round() as Nm);
    if mid == a || mid == b { Geometry::Line(a, b) } else { Geometry::Arc(Arc { start: a, mid, end: b }) }
}

/// Which point of a text its place is.
pub fn alignment(n: &Node) -> (HAlign, VAlign) {
    let word = n.word("justify").to_ascii_lowercase();
    let h = if word.ends_with("right") {
        HAlign::Right
    } else if word.ends_with("center") {
        HAlign::Center
    } else {
        HAlign::Left
    };
    let v = if word.starts_with("upper") {
        VAlign::Top
    } else if word.is_empty() || word.starts_with("lower") {
        VAlign::Bottom
    } else {
        VAlign::Center
    };
    (h, v)
}
