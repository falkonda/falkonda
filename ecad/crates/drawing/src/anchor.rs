//! Places of the board that sizes and arrows hold on to, so that they follow when the board changes.

use crate::plate::Facts;
use crate::sheet::P2;
use ecad_board::{Board, Footprint, Geometry, Layer, Pad};
use ecad_geom::{Pt, Rect, Vec2, pt};
use std::fmt;

/// A place of the board. Written as `J1.3`, `H1`, `edge 0,1` or `12.5,30`.
#[derive(Clone, PartialEq, Debug)]
pub enum Anchor {
    /// The middle of a pad or hole of a part. One without a name is told by its number in the footprint, as `#2`.
    Pad(String, String),
    /// Where a part is, or its hole if it has only one.
    Part(String),
    /// The corner, end or middle of the outline that is nearest to here: 0,0 is the upper left corner of the board
    /// and 1,1 the lower right one.
    Edge(P2),
    /// A place that nothing holds, in the coordinates of the board's file.
    Spot(P2),
}

impl fmt::Display for Anchor {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Anchor::Pad(part, pad) => write!(f, "{part}.{pad}"),
            Anchor::Part(part) => f.write_str(part),
            Anchor::Edge([x, y]) => write!(f, "edge {},{}", short(*x), short(*y)),
            Anchor::Spot([x, y]) => write!(f, "{},{}", short(*x), short(*y)),
        }
    }
}

fn short(v: f64) -> f64 {
    (v * 1e4).round() / 1e4
}

fn two(text: &str) -> Option<P2> {
    let (x, y) = text.split_once(',')?;
    let one = |t: &str| t.trim().parse::<f64>().ok().filter(|v| v.is_finite() && v.abs() < 2000.0);
    Some([one(x)?, one(y)?])
}

impl Anchor {
    /// Reads what [`fmt::Display`] writes, and `left`, `top`, `right`, `bottom` for the outline, as in
    /// `edge left bottom`.
    pub fn parse(text: &str) -> Result<Anchor, String> {
        let text = text.trim();
        if let Some(rest) = text.strip_prefix("edge ") {
            if let Some(at) = two(rest) {
                return Ok(Anchor::Edge(at));
            }
            let mut at = [0.5, 0.5];
            for word in rest.split_whitespace() {
                match word {
                    "left" => at[0] = 0.0,
                    "right" => at[0] = 1.0,
                    "top" => at[1] = 0.0,
                    "bottom" => at[1] = 1.0,
                    other => return Err(format!("{other} is no place of the outline: say left, right, top or bottom")),
                }
            }
            return Ok(Anchor::Edge(at));
        }
        if let Some(at) = two(text) {
            return Ok(Anchor::Spot(at));
        }
        match text.rsplit_once('.') {
            _ if text.is_empty() => Err("a place is missing".to_owned()),
            Some((part, pad)) if !part.is_empty() && !pad.is_empty() => Ok(Anchor::Pad(part.to_owned(), pad.to_owned())),
            _ => Ok(Anchor::Part(text.to_owned())),
        }
    }

    /// Where it is now. `None` if the part or pad is gone.
    pub fn place(&self, facts: &Facts) -> Option<Pt> {
        let board = facts.board;
        match self {
            Anchor::Pad(part, pad) => pad_of(part_of(board, part)?, pad).map(|p| p.position),
            Anchor::Part(part) => {
                let f = part_of(board, part)?;
                Some(match &f.pads[..] {
                    [only] => only.position,
                    _ => f.transform.translate,
                })
            }
            Anchor::Edge([x, y]) => {
                let (min, (w, h)) = (facts.bounds.min.vec(), facts.bounds.size());
                let wish = min + Vec2::new(x * w as f64, y * h as f64);
                facts.corners.iter().copied().min_by(|a, b| (a.vec() - wish).length().total_cmp(&(b.vec() - wish).length()))
            }
            Anchor::Spot([x, y]) => Some(pt((x * 1e6).round() as i32, (y * 1e6).round() as i32)),
        }
    }

    /// The hole or round piece of the outline that is there: its middle and its radius in nanometres.
    pub fn round(&self, facts: &Facts) -> Option<(Pt, f64)> {
        let board = facts.board;
        let of_pad = |p: &Pad| {
            let d = p.drill.filter(|d| !d.slot)?;
            Some((p.position, f64::from(d.size.x) / 2.0))
        };
        match self {
            Anchor::Pad(part, pad) => of_pad(pad_of(part_of(board, part)?, pad)?),
            Anchor::Part(part) => part_of(board, part)?.pads.iter().filter_map(of_pad).max_by(|a, b| a.1.total_cmp(&b.1)),
            Anchor::Edge(_) | Anchor::Spot(_) => {
                let at = self.place(facts)?;
                // Its middle, or a place on it.
                let far = |r: &(Pt, f64)| {
                    let d = at.distance(r.0);
                    d.min((d - r.1).abs())
                };
                facts.rounds.iter().copied().filter(|r| far(r) < 2_000.0).min_by(|a, b| far(a).total_cmp(&far(b)))
            }
        }
    }

    /// The nearest place that something holds, not further away than `reach` nanometres.
    pub fn near(facts: &Facts, at: Pt, reach: f64) -> Option<(Anchor, Pt)> {
        let mut best: Option<(f64, Anchor, Pt)> = None;
        let mut take = |d: f64, p: Pt, anchor: &dyn Fn() -> Anchor| {
            if d <= reach && best.as_ref().is_none_or(|b| d < b.0) {
                best = Some((d, anchor(), p));
            }
        };
        for f in &facts.board.footprints {
            for (i, p) in f.pads.iter().enumerate() {
                let d = at.distance(p.position);
                if d <= reach {
                    take(d, p.position, &|| pad_anchor(facts, f, i));
                }
            }
        }
        let (min, (w, h)) = (facts.bounds.min, facts.bounds.size());
        let part = |v: i32, from: i32, long: i64| if long == 0 { 0.0 } else { (f64::from(v) - f64::from(from)) / long as f64 };
        for c in &facts.corners {
            take(at.distance(*c), *c, &|| Anchor::Edge([part(c.x, min.x, w), part(c.y, min.y, h)]));
        }
        best.map(|(_, a, p)| (a, p))
    }
}

/// The round hole or round piece of the outline that is here, or not further away than `reach` nanometres.
pub fn near_round(facts: &Facts, at: Pt, reach: f64) -> Option<Anchor> {
    let mut best: Option<(f64, Anchor)> = None;
    let mut take = |middle: Pt, r: f64, anchor: &dyn Fn() -> Anchor| {
        let d = at.distance(middle);
        // Of several around the pointer the smallest one, but a line right under it before what it encloses.
        let on_line = (d - r).abs();
        let cost = if on_line <= reach { on_line } else if d <= r { reach + r } else { return };
        if best.as_ref().is_none_or(|b| cost < b.0) {
            best = Some((cost, anchor()));
        }
    };
    for f in &facts.board.footprints {
        for (i, p) in f.pads.iter().enumerate() {
            if let Some(d) = p.drill.filter(|d| !d.slot) {
                take(p.position, f64::from(d.size.x) / 2.0, &|| pad_anchor(facts, f, i));
            }
        }
    }
    let (min, (w, h)) = (facts.bounds.min, facts.bounds.size());
    let part = |v: i32, from: i32, long: i64| if long == 0 { 0.0 } else { (f64::from(v) - f64::from(from)) / long as f64 };
    for (middle, r) in &facts.rounds {
        take(*middle, *r, &|| {
            let by_edge = Anchor::Edge([part(middle.x, min.x, w), part(middle.y, min.y, h)]);
            let leads_back = by_edge.place(facts) == Some(*middle);
            if leads_back { by_edge } else { Anchor::Spot([middle.x, middle.y].map(|v| f64::from(v) / 1e6)) }
        });
    }
    best.map(|b| b.1)
}

/// The place of a pad in words that lead back to it.
fn pad_anchor(facts: &Facts, f: &Footprint, i: usize) -> Anchor {
    let (p, name) = (&f.pads[i], f.reference().to_owned());
    let known = [
        (f.pads.len() == 1).then(|| Anchor::Part(name.clone())),
        (!p.number.is_empty()).then(|| Anchor::Pad(name.clone(), p.number.clone())),
        Some(Anchor::Pad(name.clone(), format!("#{}", i + 1))),
    ];
    // Several parts may have the same name, and several pads the same number.
    let leads_back = |a: &Anchor| !name.is_empty() && a.place(facts) == Some(p.position) && Anchor::parse(&a.to_string()).as_ref() == Ok(a);
    let spot = [p.position.x, p.position.y].map(|v| f64::from(v) / 1e6);
    known.into_iter().flatten().find(leads_back).unwrap_or(Anchor::Spot(spot))
}

fn part_of<'a>(board: &'a Board, name: &str) -> Option<&'a Footprint> {
    board.footprints.iter().find(|f| f.reference().eq_ignore_ascii_case(name))
}

fn pad_of<'a>(f: &'a Footprint, name: &str) -> Option<&'a Pad> {
    let by_place = || name.strip_prefix('#')?.parse::<usize>().ok()?.checked_sub(1);
    f.pads.iter().find(|p| p.number == name).or_else(|| f.pads.get(by_place()?))
}

/// Corners, ends, middles of the outline, and the middles of its arcs.
pub fn corners(board: &Board, bounds: Rect) -> Vec<Pt> {
    let mut out = Vec::new();
    let middle = |a: Pt, b: Pt| (a.vec() + b.vec()).scaled(0.5).round();
    let shapes = board.shapes.iter().chain(board.footprints.iter().flat_map(|f| &f.shapes));
    for s in shapes.filter(|s| s.layers.contains(Layer::EDGE)) {
        match &s.geometry {
            Geometry::Line(a, b) => out.extend([*a, *b, middle(*a, *b)]),
            Geometry::Arc(a) => {
                out.extend([a.start, a.mid, a.end]);
                out.extend(a.circle().map(|c| c.center.round()));
            }
            Geometry::Circle { center, radius } => {
                let r = *radius;
                out.push(*center);
                out.extend([pt(r, 0), pt(-r, 0), pt(0, r), pt(0, -r)].map(|d| *center + d));
            }
            Geometry::Rect { radius: 0, .. } | Geometry::Polygon(_) => {
                let (all, _) = ecad_scene::path(&s.geometry);
                // More of them than this are a curve.
                if all.len() <= 64 {
                    out.extend(all.iter().copied());
                    out.extend(all.iter().zip(all.iter().cycle().skip(1)).map(|(a, b)| middle(*a, *b)));
                }
            }
            Geometry::Ellipse { center, .. } => out.push(*center),
            Geometry::Bezier(p) => out.extend([p[0], p[3]]),
            Geometry::Rect { .. } => {}
        }
    }
    // Where the straight sides of a board with round corners would meet.
    let (a, b) = (bounds.min, bounds.max);
    let m = middle(a, b);
    out.extend([a, pt(b.x, a.y), b, pt(a.x, b.y), pt(m.x, a.y), pt(m.x, b.y), pt(a.x, m.y), pt(b.x, m.y)]);
    out.sort_by_key(|p| (p.x, p.y));
    out.dedup();
    out
}

/// The round pieces of the outline.
pub fn rounds(board: &Board) -> Vec<(Pt, f64)> {
    let shapes = board.shapes.iter().chain(board.footprints.iter().flat_map(|f| &f.shapes));
    let of = |g: &Geometry| -> Vec<(Pt, f64)> {
        match g {
            Geometry::Circle { center, radius } => vec![(*center, f64::from(*radius))],
            Geometry::Arc(a) => a.circle().map(|c| (c.center.round(), c.radius)).into_iter().collect(),
            Geometry::Rect { a, b, radius, angle } if *radius > 0 && angle.0 == 0.0 => {
                let r = Rect::of([*a, *b]).grown(-*radius);
                [r.min, pt(r.max.x, r.min.y), r.max, pt(r.min.x, r.max.y)].map(|c| (c, f64::from(*radius))).to_vec()
            }
            _ => Vec::new(),
        }
    };
    shapes.filter(|s| s.layers.contains(Layer::EDGE)).flat_map(|s| of(&s.geometry)).collect()
}
