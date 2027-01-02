//! What is on the paper: lines, letters and filled shapes, each with what it belongs to. x leads right and y down, in millimetres.

use crate::letters::strokes;
use crate::sheet::{SizeId, TableId, ViewId};
use crate::once::Of;
use crate::trace::{Rect, Trace};
use kern_math::Vec2;

/// What something on the paper belongs to, so that a window can point at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tag {
    Frame,
    /// A cell of the title block, by its number in [`crate::Cell::ALL`].
    Title(u8),
    /// A row of the parts list, counted from the bottom, or the number of a part beside a view.
    Part(u32),
    /// A line of a view and what of the part it shows.
    Line { view: ViewId, of: Of },
    /// Everything else that a view has by itself: hatching, centre lines, its name.
    View(ViewId),
    /// The line in another view that tells where this section or detail is taken.
    From(ViewId),
    Size(SizeId),
    /// A table that stands free, and what belongs to it in a view.
    Table(TableId),
}

/// Sorts of lines, as they are kept apart in a DXF.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Layer { Shade, Hatch, Thin, Centre, Hidden, Visible, Sizes, Frame }

/// How a line is broken into dashes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dash {
    #[default]
    None,
    /// Behind something.
    Hidden,
    /// Long and short in turn. The line has this many equal parts, and at the border between two of them, as at both ends, there is
    /// the middle of a long dash: so that a hole on it gets its cross.
    Chain(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// The left end of the line it stands on.
    pub at: Vec2,
    pub text: String,
    /// How high a capital is.
    pub h: f64,
    /// Counter-clockwise in radians.
    pub turn: f64,
    pub pen: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Line { trace: Trace, /** How thick, in millimetres. */ pen: f64, dash: Dash },
    Text(Text),
    Fill { edge: Vec<Vec2>, color: [u8; 3] },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item { pub of: Tag, pub layer: Layer, pub draw: Draw }

/// A sheet as it is printed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub w: f64,
    pub h: f64,
    pub name: String,
    pub items: Vec<Item>,
    /// Where the views stand, so that one can point at the part through the paper.
    pub views: Vec<crate::draw::Shown>,
    pub sizes: Vec<crate::draw::Measured>,
    pub tables: Vec<crate::tables::Placed>,
    /// What could not be drawn, and why.
    pub troubles: Vec<crate::stand::Trouble>,
    /// How the layers of a DXF are called, where a company has names of its own.
    pub coats: Vec<crate::rules::Coat>,
}

impl Text {
    pub fn new(at: Vec2, text: impl Into<String>, h: f64) -> Self { Self { at, text: text.into(), h, turn: 0.0, pen: h / 10.0 } }
    pub fn width(&self) -> f64 { crate::letters::text_width(&self.text, self.h) }
    /// The strokes it is written with.
    pub fn strokes(&self) -> Vec<Vec<Vec2>> { strokes(&self.text, self.h, self.at, self.turn) }
    /// The corners of the box around it, from the lower left one on. Letters like g reach below the line.
    pub fn frame(&self) -> [Vec2; 4] {
        let (s, c) = self.turn.sin_cos();
        let (x, y) = (Vec2::new(c, -s), Vec2::new(-s, -c));
        let low = if self.text.contains(|c| "gjpqy,;()[]{}µμçş".contains(c)) { -0.33 * self.h } else { 0.0 };
        [(0.0, low), (self.width(), low), (self.width(), self.h), (0.0, self.h)].map(|(u, v)| self.at + x * u + y * v)
    }
}

/// Tells where on a line one is after some way.
struct Way { k: Vec<f64>, s: Vec<f64> }
impl Way {
    fn new(t: &Trace) -> Self {
        let k = match t { Trace::Ellipse { .. } => (0..=96).map(|i| i as f64 / 96.0).collect(), Trace::Run(_) => t.steps(1.0), _ => vec![0.0, 1.0] };
        let mut s = vec![0.0];
        for w in k.windows(2) { let d = match t { Trace::Line { .. } | Trace::Arc { .. } => t.len(), _ => t.at(w[0]).dist(t.at(w[1])) }; s.push(s[s.len() - 1] + d); }
        Self { k, s }
    }
    fn all(&self) -> f64 { self.s[self.s.len() - 1] }
    fn at(&self, s: f64) -> f64 {
        let i = self.s.partition_point(|x| *x < s).clamp(1, self.s.len() - 1);
        let d = self.s[i] - self.s[i - 1];
        self.k[i - 1] + (self.k[i] - self.k[i - 1]) * if d > 0.0 { ((s - self.s[i - 1]) / d).clamp(0.0, 1.0) } else { 0.0 }
    }
}

impl Dash {
    /// The dashes themselves. `k` makes all of them longer, for thicker pens.
    pub fn pieces(self, t: &Trace, k: f64) -> Vec<Trace> {
        let whole = || vec![t.clone()];
        let way = Way::new(t);
        let l = way.all();
        if !(l > 0.0) || !l.is_finite() { return vec![]; }
        let cut = |from: f64, to: f64| t.part(way.at(from), way.at(to));
        let gap = k;
        match self {
            Dash::None => whole(),
            Dash::Hidden => {
                let one = 4.0 * k;
                if t.is_closed() {
                    let n = (l / one).round().max(3.0);
                    let d = l / n;
                    if d < 1.5 * gap { return whole(); }
                    return (0..n as usize).map(|i| cut(d * i as f64, d * (i + 1) as f64 - gap)).collect();
                }
                let n = ((l + gap) / one).round().max(1.0);
                if n < 2.0 { return whole(); }
                // it begins and ends with a dash, so that corners are closed
                let d = (l + gap) / n;
                (0..n as usize).map(|i| cut(d * i as f64, (d * (i + 1) as f64 - gap).min(l))).collect()
            }
            Dash::Chain(parts) => {
                let (parts, short) = (parts.max(1) as f64, k);
                let part = l / parts;
                let n = (part / (11.0 * k)).round().max(1.0);
                let long = part / n - 2.0 * gap - short;
                if long < 2.5 * k { return whole(); }
                let d = part / n;
                let count = (n * parts) as usize;
                let mut out = vec![];
                let closed = t.is_closed();
                for i in 0..=count {
                    let m = d * i as f64;
                    if closed && !matches!(t, Trace::Run(_)) && i == 0 { out.push(t.part(-way.at(0.5 * long), way.at(0.5 * long))); }
                    else if !(closed && i == count && !matches!(t, Trace::Run(_))) { out.push(cut((m - 0.5 * long).max(0.0), (m + 0.5 * long).min(l))); }
                    if i < count { out.push(cut(m + 0.5 * long + gap, m + 0.5 * long + gap + short)); }
                }
                out
            }
        }
    }
}

impl Item {
    /// Everything in it as runs of points, ready to be drawn: dashes one by one, letters as their strokes. `tol` is how far a straight
    /// piece may be off a round line. A filled shape gives its border.
    pub fn strokes(&self, tol: f64) -> Vec<Vec<Vec2>> {
        match &self.draw {
            Draw::Line { trace, pen, dash } => dash.pieces(trace, dash_scale(*pen, *dash)).iter().map(|t| t.points(tol)).collect(),
            Draw::Text(t) => t.strokes(),
            Draw::Fill { edge, .. } => vec![edge.clone()],
        }
    }
    pub fn bounds(&self) -> Rect {
        match &self.draw { Draw::Line { trace, .. } => trace.bounds(), Draw::Text(t) => Rect::of(t.frame()), Draw::Fill { edge, .. } => Rect::of(edge.iter().copied()) }
    }
    /// How far a point is from it: nothing inside of a text or a filled shape.
    pub fn distance(&self, p: Vec2) -> f64 {
        match &self.draw {
            Draw::Line { trace, .. } => trace.nearest(p).1,
            Draw::Text(t) => inside(&t.frame(), p),
            Draw::Fill { edge, .. } => inside(edge, p),
        }
    }
    pub(crate) fn is_finite(&self) -> bool {
        match &self.draw {
            Draw::Line { trace, pen, .. } => trace.is_finite() && pen.is_finite(),
            Draw::Text(t) => t.at.is_finite() && t.h.is_finite() && t.turn.is_finite() && t.pen.is_finite(),
            Draw::Fill { edge, .. } => edge.iter().all(|p| p.is_finite()),
        }
    }
}

/// Dashes grow with the pen: 3 mm long for thin lines of 0.25 mm.
pub(crate) fn dash_scale(pen: f64, dash: Dash) -> f64 { match dash { Dash::None => 1.0, _ => (pen / 0.25).clamp(0.5, 3.0) } }

fn inside(edge: &[Vec2], p: Vec2) -> f64 {
    let n = edge.len();
    let (mut odd, mut near) = (false, f64::INFINITY);
    for i in 0..n {
        let (a, b) = (edge[i], edge[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) { odd = !odd; }
        near = near.min(Trace::Line { a, b }.nearest(p).1);
    }
    if odd { 0.0 } else { near }
}

impl Drawing {
    /// What lies nearest to a point, no further away than `reach`. Lines of the part and sizes win over centre lines close by, and of
    /// two things equally near the one that is drawn in front.
    pub fn pick(&self, p: Vec2, reach: f64) -> Option<&Item> {
        let far = |i: &Item, d: f64| d + if matches!(i.of, Tag::View(_) | Tag::From(_)) { 0.35 * reach } else { 0.0 };
        self.items.iter().filter(|i| i.layer != Layer::Shade && i.layer != Layer::Hatch).map(|i| (i.distance(p), i)).filter(|x| x.0 <= reach).min_by(|a, b| far(a.1, a.0).total_cmp(&far(b.1, b.0)).then(b.1.layer.cmp(&a.1.layer))).map(|x| x.1)
    }
    /// The box around everything of one thing.
    pub fn bounds_of(&self, of: impl Fn(&Tag) -> bool) -> Option<Rect> {
        let r = self.items.iter().filter(|i| of(&i.of)).fold(Rect::EMPTY, |a, i| a.with(&i.bounds()));
        (!r.is_empty()).then_some(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashes_begin_and_end_the_line() {
        for l in [2.0, 5.0, 7.7, 100.0] {
            let t = Trace::line(Vec2::ZERO, Vec2::new(l, 0.0));
            for d in [Dash::Hidden, Dash::Chain(1), Dash::Chain(3)] {
                let p = d.pieces(&t, 1.0);
                assert!(p[0].at(0.0).x.abs() < 1e-9 && (p[p.len() - 1].at(1.0).x - l).abs() < 1e-9, "{l} {d:?}");
                for w in p.windows(2) { assert!((w[1].at(0.0).x - w[0].at(1.0).x - 1.0).abs() < 1e-9, "{l} {d:?} {p:?}"); }
                assert!(p.iter().all(|p| p.len() < 13.0));
            }
        }
        // a cross in the middle: a long dash runs over it
        let p = Dash::Chain(2).pieces(&Trace::line(Vec2::new(-20.0, 0.0), Vec2::new(20.0, 0.0)), 1.0);
        assert!(p.iter().any(|p| p.at(0.0).x < -2.0 && p.at(1.0).x > 2.0));
    }

    #[test]
    fn dashes_go_around_a_circle() {
        let c = Trace::Arc { c: Vec2::ZERO, r: 20.0, from: 0.3, sweep: std::f64::consts::TAU };
        let p = Dash::Chain(6).pieces(&c, 1.0);
        // over each of six holes lies the middle of a long dash
        for i in 0..6 { let t = 0.3 + std::f64::consts::TAU * i as f64 / 6.0; let q = Vec2::new(20.0 * t.cos(), 20.0 * t.sin()); assert!(p.iter().any(|p| p.len() > 3.0 && p.at(0.5).dist(q) < 1e-6), "{i}"); }
        let all: f64 = p.iter().map(|p| p.len()).sum();
        assert!(all < c.len() && all > 0.7 * c.len());
        let e = Trace::Ellipse { c: Vec2::ZERO, p: Vec2::new(30.0, 0.0), q: Vec2::new(0.0, 8.0), from: 0.0, sweep: 3.0 };
        let p = Dash::Hidden.pieces(&e, 1.0);
        assert!(p.iter().all(|x| (x.len() - p[0].len()).abs() < 0.05));
    }

    #[test]
    fn a_text_has_a_box_and_can_be_picked() {
        let t = Text { turn: std::f64::consts::FRAC_PI_2, ..Text::new(Vec2::new(10.0, 50.0), "100", 5.0) };
        let b = Rect::of(t.frame());
        assert!((b.max.y - 50.0).abs() < 1e-9 && (b.h() - t.width()).abs() < 1e-9 && (b.max.x - 10.0).abs() < 1e-9 && (b.w() - 5.0).abs() < 1e-9);
        let d = Drawing { items: vec![Item { of: Tag::Frame, layer: Layer::Sizes, draw: Draw::Text(t) }], ..Drawing::default() };
        assert!(d.pick(Vec2::new(8.0, 45.0), 0.5).is_some() && d.pick(Vec2::new(12.0, 45.0), 0.5).is_none());
    }
}
