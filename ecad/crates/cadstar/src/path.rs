//! Lines, arcs and areas.

use crate::tree::Node;
use ecad_geom::{Angle, Arc, Chain, Geometry, HAlign, Nm, Pt, VAlign, pt};
use ecad_import::outline;
use ecad_poly::PolySet;

/// How round lines may be off where they become straight ones.
pub const ERROR: f64 = 5_000.0;

/// Their unit in nanometres: a hundredth of a micron.
const UNIT: i64 = 10;

/// A length.
pub fn nm(v: i64) -> Nm {
    (v.saturating_mul(UNIT)).clamp(-2_000_000_000, 2_000_000_000) as Nm
}

/// Where a drawing is measured from. Theirs goes up, ours down.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub x: i64,
    pub y: i64,
}

impl Frame {
    /// The frame of a thing that has its origin at this place.
    pub fn at(n: Option<&Node>) -> Frame {
        n.map_or(Frame::default(), |n| Frame { x: n.int(0), y: n.int(1) })
    }

    pub fn point(self, n: &Node) -> Pt {
        pt(nm(n.int(0) - self.x), nm(self.y - n.int(1)))
    }

    /// The place that a thing says it is at.
    pub fn of(self, n: &Node) -> Pt {
        n.get("PT").map_or(pt(0, 0), |p| self.point(p))
    }
}

/// An angle, which older versions give in tenths of a degree.
pub fn angle(n: &Node, version: i64) -> Angle {
    n.get("ORIENT").map_or(Angle::ZERO, |o| turn(o.int(0), version))
}

pub fn turn(v: i64, version: i64) -> Angle {
    Angle(v as f64 / if version < 14 { 10.0 } else { 1000.0 }).normalized()
}

/// Which point of a text is at its place. Without a word it is the bottom left.
pub fn alignment(n: &Node) -> (HAlign, VAlign) {
    let word = n.get("ALIGN").map_or("BOTTOMLEFT", |a| a.text(0));
    let h = if word.ends_with("RIGHT") {
        HAlign::Right
    } else if word.ends_with("LEFT") {
        HAlign::Left
    } else {
        HAlign::Center
    };
    let v = if word.starts_with("TOP") {
        VAlign::Top
    } else if word.starts_with("CENTER") {
        VAlign::Center
    } else {
        VAlign::Bottom
    };
    (h, v)
}

/// How an area or a line is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Lines that need not be closed.
    Open,
    Outline,
    Solid,
    Hatched,
}

/// A way with straight and round parts.
#[derive(Clone, Debug, Default)]
pub struct Path {
    pub start: Pt,
    /// The end of each part, and its middle if it is round.
    pub parts: Vec<(Option<Pt>, Pt)>,
}

impl Path {
    pub fn read(n: &Node, frame: Frame) -> Path {
        let mut out = Path::default();
        let mut at = None;
        for part in &n.nodes {
            let last = |i: usize| part.all("PT").nth(i).map(|p| frame.point(p));
            let to_right = part.name.starts_with("CW");
            let next = match part.name.as_str() {
                "PT" => (None, frame.point(part)),
                "CWARC" | "ACWARC" => match (at, last(0), last(1)) {
                    (Some(from), Some(center), Some(end)) => (middle(from, center, end, to_right), end),
                    _ => continue,
                },
                "CWSEMI" | "ACWSEMI" => match (at, last(0)) {
                    (Some(from), Some(end)) => {
                        let center = pt(half(from.x, end.x), half(from.y, end.y));
                        (middle(from, center, end, to_right), end)
                    }
                    _ => continue,
                },
                _ => continue,
            };
            match at {
                None => out.start = next.1,
                Some(from) if from == next.1 && next.0.is_none() => {}
                Some(_) => out.parts.push(next),
            }
            at = Some(next.1);
        }
        out
    }

    pub fn is_closed(&self) -> bool {
        self.parts.last().is_some_and(|p| p.1 == self.start)
    }

    /// The ends of the parts, with where they begin.
    fn pieces(&self) -> impl Iterator<Item = (Pt, Option<Pt>, Pt)> + '_ {
        let from = std::iter::once(self.start).chain(self.parts.iter().map(|p| p.1));
        from.zip(&self.parts).map(|(a, (m, b))| (a, *m, *b))
    }

    /// Every part by itself, or a circle.
    pub fn lines(&self) -> Vec<Geometry> {
        if let Some(circle) = self.circle() {
            return vec![circle];
        }
        self.pieces().map(|(start, mid, end)| match mid {
            Some(mid) => Geometry::Arc(Arc { start, mid, end }),
            None => Geometry::Line(start, end),
        }).collect()
    }

    /// The circle that it is, if all its parts are half ones.
    pub fn circle(&self) -> Option<Geometry> {
        let [(Some(a), across), (Some(b), end)] = self.parts[..] else { return None };
        if end != self.start || a == b {
            return None;
        }
        let center = pt(half(self.start.x, across.x), half(self.start.y, across.y));
        let radius = ecad_poly::length(self.start - center);
        let is_on = |p: Pt| (ecad_poly::length(p - center) - radius).abs() <= 20;
        (radius > 0 && is_on(a) && is_on(b)).then_some(Geometry::Circle { center, radius })
    }

    /// The line around an area.
    pub fn chain(&self) -> Chain {
        let mut out = Chain::default();
        if self.parts.is_empty() {
            return out;
        }
        for (start, mid, end) in self.pieces() {
            match mid {
                Some(mid) => out.push_arc(Arc { start, mid, end }),
                None => out.push(start),
            }
        }
        if !self.is_closed() {
            out.push(self.parts.last().map_or(self.start, |p| p.1));
        }
        out
    }

    pub fn has_area(&self) -> bool {
        self.circle().is_some() || self.chain().flat(ERROR).len() > 2
    }
}

fn half(a: Nm, b: Nm) -> Nm {
    ((i64::from(a) + i64::from(b)) / 2) as Nm
}

/// The middle of an arc around a point. `None` if there is next to nothing between its ends and
/// the line.
fn middle(from: Pt, center: Pt, to: Pt, to_right: bool) -> Option<Pt> {
    let v = |p: Pt| (f64::from(p.x) - f64::from(center.x), f64::from(p.y) - f64::from(center.y));
    let ((ax, ay), (bx, by)) = (v(from), v(to));
    let radius = (ax.hypot(ay) + bx.hypot(by)) / 2.0;
    let (a, b) = (ay.atan2(ax), by.atan2(bx));
    // Ours go down, so that to the right is where angles grow.
    let mut sweep = if to_right { b - a } else { a - b }.rem_euclid(std::f64::consts::TAU);
    if from == to || sweep < 1e-9 {
        sweep = std::f64::consts::TAU;
    }
    let height = radius * (1.0 - (sweep / 2.0).cos());
    if height < 100.0 {
        return None;
    }
    let m = a + if to_right { sweep } else { -sweep } / 2.0;
    let p = pt(center.x + (radius * m.cos()).round() as Nm, center.y + (radius * m.sin()).round() as Nm);
    (p != from && p != to).then_some(p)
}

/// What is drawn, with its holes.
#[derive(Clone, Debug)]
pub struct Shape {
    pub kind: Kind,
    pub path: Path,
    pub holes: Vec<Path>,
    /// The name of its lines, if it is filled with some.
    pub hatch: String,
}

impl Shape {
    /// The shape of a figure, an area or some copper.
    pub fn of(n: &Node, frame: Frame) -> Option<Shape> {
        n.nodes.iter().find_map(|s| {
            let kind = match s.name.as_str() {
                "OPENSHAPE" => Kind::Open,
                "OUTLINE" => Kind::Outline,
                "SOLID" => Kind::Solid,
                "HATCHED" => Kind::Hatched,
                _ => return None,
            };
            let holes = s.all("CUTOUT").map(|c| Path::read(c, frame)).collect();
            Some(Shape { kind, path: Path::read(s, frame), holes, hatch: s.text(0).to_owned() })
        })
    }

    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        std::iter::once(&self.path).chain(&self.holes)
    }

    /// The area without its holes.
    pub fn area(&self) -> PolySet {
        let chains: Vec<Chain> = self.paths().filter(|p| p.has_area()).map(Path::chain).collect();
        outline::area(&chains)
    }

    /// The outline and the holes, for an area that has to be closed.
    pub fn chains(&self) -> Option<Vec<Chain>> {
        let mut all = self.paths().filter(|p| p.has_area()).map(Path::chain);
        let first = all.next().filter(|_| self.path.has_area())?;
        Some(std::iter::once(first).chain(all).collect())
    }
}
