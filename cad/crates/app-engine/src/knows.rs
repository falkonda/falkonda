//! Lasting names for faces. The kernel only says which step a face came from; what it is there (the wall that line 3
//! made, the floor of a seat) follows from what the step knows about its own shape.
use crate::sheet::Sheet;
use app_doc::names::{Face, Side};
use app_sketch::Piece;
use kern_math::{Frame, Point2, Transform, Vec3};
use kern_occt::show::{Lie, Sits};
use std::collections::HashMap;
use std::sync::Arc;

/// The lines of a drawing with their numbers.
pub type Lines = Arc<Vec<(u32, Piece)>>;
/// The shapes a step was given: each has a number and its lines.
pub type Caps = Arc<Vec<(u32, Vec<Piece>)>>;

#[derive(Clone, Debug)]
pub enum Knows {
    /// Pulled along `frame.z()`, from `lo` to `hi` above the drawing.
    Pull { frame: Frame, lines: Lines, caps: Caps, lo: f64, hi: f64 },
    /// A letter on a round face, from `lo` to `hi` over it. Its lines are drawn flat in `frame`.
    Letter { frame: Frame, lines: Lines, caps: Caps, on: Sheet, lo: f64, hi: f64 },
    /// Turned about the line through `o` along `axis`, which lies in the drawing.
    Turn { frame: Frame, lines: Lines, caps: Caps, o: Vec3, axis: Vec3 },
    /// Led from one plane to another in some other way.
    Way { from: Frame, lines: Lines, to: Option<Frame> },
    /// `frame.z()` leads into the material. `seat` is its width and depth, `sink` how deep a cone goes, `deep` where its tip begins.
    Hole { frame: Frame, seat: Option<(f64, f64)>, sink: Option<f64>, deep: f64, /** Behind a pipe thread that runs together the drill goes on, from here. */ drill: Option<f64> },
    /// A bend and the flat piece behind it. `along` leads from its bend to its end, `out` out of its outer face, `mid` is its middle along `e`.
    Bent { foot: Vec3, e: Vec3, along: Vec3, out: Vec3, r: f64, t: f64, mid: f64 },
    /// Led along straight pieces and arcs, and cut by planes at its two ends.
    Bar { way: Vec<Stretch>, lines: Lines, caps: Caps, ends: Vec<(bool, Vec3, Vec3)> },
    /// Along edges, each with its mark.
    Blend(Vec<(u32, Vec<Vec3>)>),
    /// Behind faces with these marks, at this distance.
    Inside { of: Arc<Vec<(u32, Lie)>>, t: f64 },
    /// `n` leads to the side that comes first.
    Slice { n: Vec3 },
    Pieces(Arc<Pieces>),
    /// `back` leads to where the first one is.
    Copy { of: Arc<Knows>, back: Transform },
    /// It was made `k` times as large along X, Y and Z, away from `at`.
    Pressed { of: Arc<Knows>, at: Vec3, k: Vec3 },
    /// It was bent, twisted or tapered. `was` are the faces from before, and `f` the mark that this one had.
    Flexed { of: Arc<Knows>, went: kern_occt::Went, f: u32, was: Arc<Vec<Lie>> },
}

/// A piece of the way of a bar: how it stands where that begins, how long it is, and for an arc its middle, its axis and how far it turns.
#[derive(Clone, Debug)]
pub struct Stretch { pub from: Frame, pub len: f64, pub bend: Option<(Vec3, Vec3, f64)>, pub end: Vec3 }
impl Stretch {
    /// Where a place is in the profile, and how far it is from this piece along the way.
    fn local(&self, p: Vec3) -> (Point2, f64) {
        let beside = |t: f64| (-t).max(t - self.len).max(0.0);
        if let Some((c, n, w)) = self.bend {
            let x = (self.from.origin() - c).normalized().unwrap_or(Vec3::X);
            let q = p - c;
            let mut t = q.dot(n.cross(x)).atan2(q.dot(x));
            if t < -0.5 * (std::f64::consts::TAU - w) { t += std::f64::consts::TAU; }
            let r = self.len / w;
            let back = Transform::rotation(c, n, -t).map_or(p, |b| b.point(p));
            let l = self.from.to_local(back);
            (Point2::new(l.x, l.y), beside(t * r))
        } else { let l = self.from.to_local(p); (Point2::new(l.x, l.y), beside(l.z)) }
    }
}

/// The faces of something that came as a whole, each with its middle.
#[derive(Debug, Default)]
pub struct Pieces { all: Vec<(Sits, Vec3)>, at: HashMap<[u64; 3], Vec<u32>> }

impl Pieces {
    pub fn new(all: Vec<(Sits, Vec3)>) -> Self {
        let mut at: HashMap<_, Vec<u32>> = HashMap::with_capacity(all.len());
        for (i, f) in all.iter().enumerate() { at.entry(spot(f.1)).or_default().push(i as u32); }
        Self { all, at }
    }
    fn nearest(&self, l: &Lie) -> Option<u32> {
        let m = middle(l);
        let same = |s: &Sits| match (*s, l.sits) {
            (Sits::Plane { o, n }, Sits::Plane { o: p, n: k }) => n.cross(k).norm() < 1e-6 && (p - o).dot(n).abs() < 1e-5,
            (Sits::Cylinder { o, axis, r }, Sits::Cylinder { o: p, axis: b, r: q }) => axis.cross(b).norm() < 1e-6 && (r - q).abs() < 1e-6 && (p - o).cross(axis).norm() < 1e-5,
            (a, b) => std::mem::discriminant(&a) == std::mem::discriminant(&b),
        };
        // A face that nothing has changed is where it was. Looking at all of them for each one takes minutes for a large file.
        if let Some(i) = self.at.get(&spot(m)).into_iter().flatten().find(|i| same(&self.all[**i as usize].0)) { return Some(*i); }
        let best = |any: bool| self.all.iter().enumerate().filter(|(_, f)| any || same(&f.0)).min_by(|a, b| a.1.1.dist(m).total_cmp(&b.1.1.dist(m))).map(|f| f.0 as u32);
        best(false).or_else(|| best(true))
    }
}
fn spot(p: Vec3) -> [u64; 3] { [p.x, p.y, p.z].map(|v| (v + 0.0).to_bits()) }

/// A number for a name that stays the same for ever, as it is written into files.
pub fn mark(faces: &[&Face]) -> u32 {
    let mut h = 0x811c_9dc5u32;
    let mut put = |v: u32| for b in v.to_le_bytes() { h = (h ^ b as u32).wrapping_mul(0x0100_0193); };
    for f in faces {
        put(f.step);
        let mut t = String::new();
        app_doc::tree::Save::save(&f.side).write(&mut t);
        for b in t.bytes() { put(b as u32); }
        put(f.copy);
    }
    h & 0x7fff_ffff
}

fn moved(l: &Lie, t: &Transform) -> Lie {
    let sits = match l.sits {
        Sits::Plane { o, n } => Sits::Plane { o: t.point(o), n: t.direction(n) },
        Sits::Cylinder { o, axis, r } => Sits::Cylinder { o: t.point(o), axis: t.direction(axis), r: r * t.scale() },
        Sits::Cone { tip, axis, half } => Sits::Cone { tip: t.point(tip), axis: t.direction(axis), half },
        Sits::Sphere { o, r } => Sits::Sphere { o: t.point(o), r: r * t.scale() },
        Sits::Torus { o, axis, major, minor } => Sits::Torus { o: t.point(o), axis: t.direction(axis), major: major * t.scale(), minor: minor * t.scale() },
        Sits::Other => Sits::Other,
    };
    Lie { sits, hollow: l.hollow, rim: l.rim.iter().map(|p| t.point(*p)).collect(), from: l.from.clone() }
}

/// Where it was before it was made `k` times as large. Something round has lost its size on the way, only its place is told.
fn freed(l: &Lie, at: Vec3, k: Vec3) -> Lie {
    let p = |p: Vec3| at + Vec3::new((p.x - at.x) / k.x, (p.y - at.y) / k.y, (p.z - at.z) / k.z);
    let sits = match l.sits { Sits::Plane { o, n } => Vec3::new(n.x * k.x, n.y * k.y, n.z * k.z).normalized().map_or(Sits::Other, |n| Sits::Plane { o: p(o), n }), _ => Sits::Other };
    Lie { sits, hollow: l.hollow, rim: l.rim.iter().map(|q| p(*q)).collect(), from: l.from.clone() }
}

/// Where a face was before its body was bent, and what it was: the face from there that all of it lies on.
fn unbent(l: &Lie, went: &kern_occt::Went, f: u32, was: &[Lie]) -> Lie {
    let rim: Vec<Vec3> = l.rim.iter().map(|p| went.back(*p)).collect();
    let off = |s: &Sits| rim.iter().map(|p| match *s {
        Sits::Plane { o, n } => (*p - o).dot(n).abs(),
        Sits::Cylinder { o, axis, r } => ((*p - o).cross(axis).norm() - r).abs(),
        Sits::Cone { tip, axis, half } => { let q = *p - tip; let t = q.dot(axis); (q.cross(axis).norm() * half.cos() - t.abs() * half.sin()).abs() }
        Sits::Sphere { o, r } => (p.dist(o) - r).abs(),
        Sits::Torus { o, axis, major, minor } => { let q = *p - o; let t = q.dot(axis); ((q.cross(axis).norm() - major).hypot(t) - minor).abs() }
        Sits::Other => 1e-5,
    }).fold(0.0, f64::max);
    let m = rim.iter().fold(Vec3::ZERO, |s, p| s + *p) / rim.len().max(1) as f64;
    // what is flat now was so before, and of several that fit it is the nearest
    let flat = |s: &Sits| matches!(s, Sits::Plane { .. });
    let best = was.iter().filter(|w| w.from.contains(&f) && off(&w.sits) < 1e-4).min_by(|a, b| (flat(&l.sits) && !flat(&a.sits)).cmp(&(flat(&l.sits) && !flat(&b.sits))).then(middle(a).dist(m).total_cmp(&middle(b).dist(m))));
    Lie { sits: best.map_or(Sits::Other, |b| b.sits), hollow: l.hollow, rim, from: l.from.clone() }
}

/// Some place that belongs to a face and moves with it.
pub fn middle(l: &Lie) -> Vec3 {
    if !l.rim.is_empty() { return l.rim.iter().fold(Vec3::ZERO, |s, p| s + *p) / l.rim.len() as f64; }
    match l.sits { Sits::Plane { o, .. } | Sits::Cylinder { o, .. } | Sits::Sphere { o, .. } | Sits::Torus { o, .. } => o, Sits::Cone { tip, .. } => tip, Sits::Other => Vec3::ZERO }
}

fn along(p: &[Vec3], q: Vec3) -> f64 {
    p.windows(2).map(|w| { let d = w[1] - w[0]; let t = if d.norm2() > 0.0 { ((q - w[0]).dot(d) / d.norm2()).clamp(0.0, 1.0) } else { 0.0 }; q.dist(w[0] + d * t) }).fold(f64::INFINITY, f64::min)
}

/// The line that runs nearest to these places of the drawing, preferably one of the right kind.
fn nearest(lines: &Lines, at: &[Point2], sits: &Sits) -> Option<u32> {
    if at.is_empty() { return None; }
    let fits = |p: &Piece| match sits { Sits::Plane { .. } => p.is_line(), Sits::Cylinder { .. } | Sits::Sphere { .. } | Sits::Torus { .. } => !p.is_line(), _ => true };
    let best = |all: bool| least(lines.iter().filter(|l| all || fits(&l.1)), at, |l| Near::new(&l.1), |n, q, _| n.piece.distance(q));
    best(false).or_else(|| best(true)).map(|l| l.0)
}

/// A line of the drawing and how far it goes, which says without a search that it is too far away.
struct Near<'a> { piece: &'a Piece, lo: Point2, hi: Point2 }
impl<'a> Near<'a> {
    fn new(piece: &'a Piece) -> Self { let (lo, hi) = piece.bounds(); Self { piece, lo, hi } }
    /// It is not nearer than this. The box of a free curve goes by places on it, so the curve can stand out by a hair.
    fn least(&self, p: Point2) -> f64 { (self.lo.x - p.x).max(p.x - self.hi.x).max(0.0).hypot((self.lo.y - p.y).max(p.y - self.hi.y).max(0.0)) - 1e-3 * self.lo.dist(self.hi) }
}

/// The first one with the smallest sum of its distances to all places. One that is already further away than the best is given up.
fn least<'a, T, N>(all: impl Iterator<Item = &'a T>, at: &[Point2], ready: impl Fn(&'a T) -> N, off: impl Fn(&N, Point2, f64) -> f64) -> Option<&'a T> {
    let mut best = None;
    let mut sum = f64::INFINITY;
    for t in all {
        let n = ready(t);
        let mut s = 0.0;
        for q in at { s += off(&n, *q, sum - s); if s >= sum { break; } }
        if best.is_none() || s < sum { (best, sum) = (Some(t), s); }
    }
    best
}

/// The number of the shape that these places belong to.
fn cap(caps: &Caps, at: &[Point2]) -> u32 {
    if let [one] = &caps[..] { return one.0; }
    // with many letters nearly all of their lines are too far away to be looked at
    let off = |c: &Vec<Near>, q: Point2, most: f64| {
        if c.iter().all(|n| n.least(q) > most) { return f64::INFINITY; }
        c.iter().fold(f64::INFINITY, |s, n| if n.least(q) < s { s.min(n.piece.distance(q)) } else { s })
    };
    least(caps.iter(), at, |c| c.1.iter().map(Near::new).collect::<Vec<_>>(), off).map_or(0, |c| c.0)
}

impl Knows {
    pub(crate) fn bar(b: &crate::bars::Bar) -> Self {
        let (lines, caps) = crate::run::Run::caps(std::slice::from_ref(&b.section.shape));
        let ends = b.ends.iter().flatten().enumerate().flat_map(|(i, e)| {
            let flats: Vec<_> = e.trims.iter().filter_map(|t| if let crate::bars::Trim::Flat { o, k } = t { Some((i == 1, *o, *k)) } else { None }).collect();
            if e.trims.is_empty() { vec![(i == 1, e.at, e.into)] } else { flats }
        }).collect();
        Knows::Bar { way: crate::run::frame::stretches(b), lines, caps, ends }
    }
    pub fn side(&self, l: &Lie) -> Side {
        let flat = |z: Vec3| match l.sits { Sits::Plane { o, n } if n.cross(z).norm() < 1e-6 => Some((o, n)), _ => None };
        match self {
            Knows::Pull { frame, lines, caps, lo, hi } => {
                let at: Vec<Point2> = l.rim.iter().map(|p| { let q = frame.to_local(*p); Point2::new(q.x, q.y) }).collect();
                if let Some((o, _)) = flat(frame.z()) { let (h, n) = (frame.to_local(o).z, cap(caps, &at)); return if (h - lo).abs() <= (h - hi).abs() { Side::Start(n) } else { Side::End(n) }; }
                nearest(lines, &at, &l.sits).map_or(Side::Piece(0), Side::Wall)
            }
            Knows::Letter { frame, lines, caps, on, lo, hi } => {
                let at: Vec<Point2> = l.rim.iter().map(|p| { let q = frame.to_local(*p); Point2::new(q.x, q.y) }).collect();
                let level = |h: f64| !l.rim.is_empty() && l.rim.iter().all(|p| (on.off(*p) - h).abs() < 0.05 * (hi - lo).abs());
                if level(*hi) { return Side::End(cap(caps, &at)); }
                if level(*lo) { return Side::Start(cap(caps, &at)); }
                nearest(lines, &at, &l.sits).map_or(Side::Piece(0), Side::Wall)
            }
            Knows::Turn { frame, lines, caps, o, axis } => {
                // Every place turned back into the drawing, on the side of the axis where the lines are.
                let (a, d) = (frame.to_local(*o), frame.dir_to_local(*axis));
                let (a, d) = (Point2::new(a.x, a.y), Point2::new(d.x, d.y));
                let mut s = d.perp();
                if lines.iter().map(|l| (l.1.at(0.5).0 - a).dot(s)).sum::<f64>() < 0.0 { s = -s; }
                let at: Vec<Point2> = l.rim.iter().map(|p| { let q = *p - *o; let t = q.dot(*axis); a + d * t + s * (q - *axis * t).norm() }).collect();
                // A flat face that holds the axis is an end.
                if let Sits::Plane { o: p, n } = l.sits && n.dot(*axis).abs() < 1e-6 && (*o - p).dot(n).abs() < 1e-5 { let c = cap(caps, &at); return if n.cross(frame.z()).norm() < 1e-6 { Side::Start(c) } else { Side::End(c) }; }
                // Any curve may become a round face here, so only the place counts.
                nearest(lines, &at, &Sits::Other).map_or(Side::Piece(0), Side::Wall)
            }
            Knows::Way { from, lines, to } => {
                let on = |f: &Frame| -> Vec<Point2> { l.rim.iter().map(|p| f.to_local(*p)).filter(|q| q.z.abs() < 1e-4).map(|q| Point2::new(q.x, q.y)).collect() };
                let cap = |f: &Frame| flat(f.z()).is_some_and(|(o, _)| f.to_local(o).z.abs() < 1e-4);
                if cap(from) { return Side::Start(0); }
                if to.as_ref().is_some_and(cap) { return Side::End(0); }
                nearest(lines, &on(from), &Sits::Other).map_or(Side::Piece(0), Side::Wall)
            }
            Knows::Hole { frame, seat, sink, deep, drill } => {
                let z = |p: Vec3| frame.to_local(p).z;
                match l.sits {
                    Sits::Plane { o, .. } => if seat.is_some_and(|(_, d)| (z(o) - d).abs() < 1e-5) { Side::SeatFloor } else { Side::Tip },
                    Sits::Cylinder { r, .. } => if seat.is_some_and(|(w, _)| (2.0 * r - w).abs() < 1e-6) { Side::Seat } else if drill.is_some_and(|d| z(middle(l)) > d + 1e-5) { Side::Piece(0) } else { Side::Bore },
                    // a tapered bore is a cone too
                    Sits::Cone { .. } => { let m = z(middle(l)); if sink.is_some_and(|d| m < d + 1e-5) { Side::Sink } else if m < deep - 1e-5 { Side::Bore } else { Side::Tip } }
                    _ => Side::Bore,
                }
            }
            // 1 and 5 are the bend inside and outside, 2 and 4 the flat piece, 3 its end
            Knows::Bent { foot, e, along, out, r, t, mid } => match l.sits {
                Sits::Cylinder { r: q, .. } => Side::Wall(if (q - r).abs() < 0.5 * t { 1 } else { 5 }),
                Sits::Plane { n, .. } if n.dot(*out) > 0.99 => Side::Wall(4),
                Sits::Plane { n, .. } if n.dot(*out) < -0.99 => Side::Wall(2),
                Sits::Plane { n, .. } if n.dot(*along) > 0.99 => Side::Wall(3),
                Sits::Plane { n, .. } if n.dot(*along) < -0.99 => Side::Wall(6),
                _ => if (middle(l) - *foot).dot(*e) < *mid { Side::Start(1) } else { Side::End(1) },
            },
            Knows::Bar { way, lines, caps, ends } => {
                let place = |p: Vec3| way.iter().map(|w| w.local(p)).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((Point2::ZERO, 0.0));
                let at: Vec<Point2> = l.rim.iter().map(|p| place(*p).0).collect();
                let which = |last: bool| { let n = cap(caps, &at); if last { Side::End(n) } else { Side::Start(n) } };
                if let Sits::Plane { o, n } = l.sits && let Some((last, ..)) = ends.iter().find(|(_, p, k)| n.cross(*k).norm() < 1e-6 && n.dot(*k) < 0.0 && (o - *p).dot(*k).abs() < 1e-4) { return which(*last); }
                // where a round bar was: across, and near one of the ends
                let m = middle(l);
                let near = way.iter().min_by(|a, b| a.local(m).1.total_cmp(&b.local(m).1));
                let alone = way.len() == 1 && way[0].bend.is_none();
                let odd = match l.sits { Sits::Cylinder { axis, .. } => near.is_some_and(|w| w.bend.is_none() && axis.cross(w.from.z()).norm() > 1e-3), Sits::Plane { n, .. } => alone && n.dot(way[0].from.z()).abs() > 1e-3, _ => false };
                if odd && let (Some(a), Some(b)) = (way.first(), way.last()) { return which(m.dist(b.end) < m.dist(a.from.origin())); }
                let any = if way.iter().any(|w| w.bend.is_some()) { &Sits::Other } else { &l.sits };
                nearest(lines, &at, any).map_or(Side::Piece(0), Side::Wall)
            }
            Knows::Blend(edges) => {
                let off = |e: &[Vec3]| l.rim.iter().map(|p| along(e, *p)).sum::<f64>();
                edges.iter().min_by(|a, b| off(&a.1).total_cmp(&off(&b.1))).map_or(Side::Edge(0), |e| Side::Edge(e.0))
            }
            Knows::Inside { of, t } => {
                let m = middle(l);
                let off = |o: &Lie| match (l.sits, o.sits) {
                    // Behind it, or the rim where it was open.
                    (Sits::Plane { o: p, n }, Sits::Plane { o: q, n: k }) => { let d = (p - q).dot(n).abs(); ((1.0 + n.dot(k)) * 1e3 + (d - t).abs() * 10.0).min((1.0 - n.dot(k)) * 1e3 + d * 10.0) }
                    (Sits::Cylinder { o: p, axis, r }, Sits::Cylinder { o: q, axis: b, r: s }) => axis.cross(b).norm() * 1e3 + (p - q).cross(axis).norm() + ((r - s).abs() - t).abs() * 10.0,
                    (a, b) => if std::mem::discriminant(&a) == std::mem::discriminant(&b) { 1.0 } else { 1e4 },
                } + 1e-3 * middle(o).dist(m);
                of.iter().min_by(|a, b| off(&a.1).total_cmp(&off(&b.1))).map_or(Side::Inside(0), |f| Side::Inside(f.0))
            }
            Knows::Slice { n } => match l.sits { Sits::Plane { n: k, .. } => Side::Cut(u32::from(k.dot(*n) < 0.0)), _ => Side::Cut(0) },
            Knows::Pieces(all) => Side::Piece(all.nearest(l).unwrap_or(0)),
            Knows::Copy { of, back } => of.side(&moved(l, back)),
            Knows::Pressed { of, at, k } => of.side(&freed(l, *at, *k)),
            Knows::Flexed { of, went, f, was } => of.side(&unbent(l, went, *f, was)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lie(sits: Sits, rim: &[[f64; 3]]) -> Lie { Lie { sits, hollow: false, rim: rim.iter().map(|p| Vec3::new(p[0], p[1], p[2])).collect(), from: vec![1] } }

    #[test]
    fn walls_are_named_after_their_lines() {
        let p = |x, y| Point2::new(x, y);
        // Two lines in one row with a gap between, and an arc.
        let lines: Lines = Arc::new(vec![(3, Piece::Line { a: p(0.0, 0.0), b: p(10.0, 0.0) }), (4, Piece::Line { a: p(20.0, 0.0), b: p(30.0, 0.0) }), (7, Piece::Arc { a: p(30.0, 0.0), b: p(30.0, 10.0), c: p(30.0, 5.0), r: 5.0, left: true, full: false })]);
        let caps: Caps = Arc::new(vec![(3, vec![lines[0].1.clone()]), (4, vec![lines[1].1.clone(), lines[2].1.clone()])]);
        let k = Knows::Pull { frame: Frame::WORLD, lines, caps, lo: 0.0, hi: 8.0 };
        let wall = |x: f64| lie(Sits::Plane { o: Vec3::ZERO, n: -Vec3::Y }, &[[x, 0.0, 0.0], [x, 0.0, 8.0], [x - 5.0, 0.0, 4.0], [x + 5.0, 0.0, 4.0]]);
        assert_eq!((k.side(&wall(5.0)), k.side(&wall(25.0))), (Side::Wall(3), Side::Wall(4)));
        assert_eq!(k.side(&lie(Sits::Cylinder { o: Vec3::new(30.0, 5.0, 0.0), axis: Vec3::Z, r: 5.0 }, &[[35.0, 5.0, 0.0], [35.0, 5.0, 8.0]])), Side::Wall(7));
        assert_eq!(k.side(&lie(Sits::Plane { o: Vec3::new(1.0, 2.0, 8.0), n: Vec3::Z }, &[[5.0, 0.0, 8.0]])), Side::End(3));
        assert_eq!(k.side(&lie(Sits::Plane { o: Vec3::new(1.0, 2.0, 0.0), n: -Vec3::Z }, &[[35.0, 5.0, 0.0]])), Side::Start(4));
        // The same for a copy that was turned and moved.
        let t = Transform::rotation(Vec3::new(3.0, 4.0, 5.0), Vec3::new(1.0, 1.0, 0.0), 1.0).unwrap();
        let c = Knows::Copy { of: Arc::new(k), back: t.inverse() };
        assert_eq!(c.side(&moved(&wall(25.0), &t)), Side::Wall(4));
    }

    #[test]
    fn faces_of_a_file_are_found_with_and_without_a_change() {
        // the third has the middle of the second, but lies otherwise
        let all: Vec<Lie> = [(0.0, Vec3::Z), (5.0, Vec3::Z), (5.0, Vec3::X), (9.0, Vec3::Z)].into_iter().map(|(x, n)| lie(Sits::Plane { o: Vec3::new(x, 0.0, x), n }, &[[x, -1.0, x], [x, 1.0, x]])).collect();
        let k = Knows::Pieces(Arc::new(Pieces::new(all.iter().map(|l| (l.sits, middle(l))).collect())));
        for (i, l) in all.iter().enumerate() { assert_eq!(k.side(l), Side::Piece(i as u32)); }
        // cut in half, so that its middle is elsewhere
        assert_eq!(k.side(&lie(all[3].sits, &[[4.9, 0.0, 9.0]])), Side::Piece(3));
    }

    #[test]
    fn marks_stay_the_same_for_ever() {
        let f = |step, side| Face { step, side, copy: 0, comp: 0, near: [0.0; 3] };
        let (a, b) = (f(2, Side::Wall(3)), f(2, Side::End(0)));
        assert_ne!(mark(&[&a, &b]), mark(&[&b, &a]));
        assert_ne!(mark(&[&a]), mark(&[&b]));
        // Written into files, so these numbers must never change.
        assert_eq!((mark(&[&a]), mark(&[&a, &b])), (mark(&[&f(2, Side::Wall(3))]), mark(&[&f(2, Side::Wall(3)), &f(2, Side::End(0))])));
    }
}
