//! From a bent sheet back to the flat one it is cut from. It goes over one side of the sheet from face to face and lays each flat, so it works
//! for every body of one thickness, whoever made it. A bend becomes as long as the line in it that keeps its length.
use ecad_say::{Said, say};
use crate::fault::Fault;
use crate::place::flat;
use crate::run::metal::outward;
use app_doc::materials::Group;
use app_doc::metal::{Chart, Press, Relief};
use app_sketch::{Piece, Point2};
use kern_math::{Vec2, Vec3};
use kern_occt::Body;
use kern_occt::show::{Sits, lies, trace};
use kern_script::kernel::{Bend as Joint, EdgeKind};
use std::collections::{HashSet, VecDeque};
use std::f64::consts::TAU;
use std::sync::Arc;

mod crease;
mod forms;
pub use forms::{Formed, layer};
use crease::{Crease, trimmed};

/// Why a surface can't be bent.
pub(crate) const SKIN: Said = say!("This is a surface without thickness. Give it one with Thicken first");
/// What holds for a sheet: its thickness, the radius and the K factor of its bends, and how it is cut beside them.
#[derive(Clone, Debug, PartialEq)]
pub struct Metal {
    pub t: f64, pub r: f64, pub k: f64, pub relief: Relief, pub slot: f64, pub gap: f64,
    /// What a workshop measured. It goes before the K factor.
    pub chart: Option<Arc<Chart>>,
    /// The step that says all this, 0 for none.
    pub by: u32,
}
impl Default for Metal { fn default() -> Self { Self { t: 2.0, r: 2.0, k: 0.44, relief: Relief::Round, slot: 2.0, gap: 0.5, chart: None, by: 0 } } }
impl Metal {
    /// How thick a body is that nobody has said anything about: what lies behind most of its flat faces.
    pub fn guess(b: &Body) -> Option<f64> {
        // a surface has no thickness, also where two of its faces look at each other
        if b.sheet { return None; }
        let (all, info) = (lies(b).ok()?, b.faces().ok()?);
        let mut votes: Vec<(f64, f64)> = vec![];
        for (l, f) in all.iter().zip(info) {
            let Sits::Plane { o, n } = l.sits else { continue };
            let Some(t) = all.iter().filter_map(|k| match k.sits { Sits::Plane { o: p, n: m } if n.dot(m) < -1.0 + 1e-9 => Some((o - p).dot(n)), _ => None }).filter(|d| *d > 1e-6).min_by(f64::total_cmp) else { continue };
            match votes.iter_mut().find(|v| (v.0 - t).abs() < 1e-5) { Some(v) => v.1 += f.area, None => votes.push((t, f.area)) }
        }
        votes.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|v| v.0)
    }
    /// The bend table of a part that was measured for such a sheet. One for its own material goes before one for any.
    pub fn chart_of(part: &app_doc::Part, body: app_doc::names::Body, t: f64) -> Option<Arc<Chart>> {
        let of = part.material_of(body);
        part.charts.iter().filter(|c| c.fits(of, t)).min_by_key(|c| c.of.is_empty()).map(|c| Arc::new(c.clone()))
    }
    /// How much of the flat sheet a bend takes.
    pub fn allowance(&self, th: f64, r: f64) -> f64 { th * (r + self.k_at(th, r) * self.t) }
    /// The K factor of one bend: by the bend table if there is one.
    pub fn k_at(&self, th: f64, r: f64) -> f64 { self.chart.as_ref().and_then(|c| c.k(r, th.to_degrees())).map_or(self.k, |k| k.0) }
    /// Whether the bend table reaches this far. Without a table there is nothing to miss.
    pub fn told(&self, th: f64, r: f64) -> bool { self.chart.as_ref().and_then(|c| c.k(r, th.to_degrees())).is_none_or(|k| k.1) }
}
/// The K factor by a trial piece: a strip that was `flat` long and has two outside sizes after it was bent by `th`.
pub fn k_from(flat: f64, a: f64, b: f64, th: f64, r: f64, t: f64) -> Option<f64> {
    let k = ((flat - a - b + 2.0 * crate::run::metal::setback(th, r, t)) / th - r) / t;
    (0.0..=1.0).contains(&k).then_some(k)
}
/// The smallest radius inside of a bend, in thicknesses, that this kind of metal bears without cracks. Usual values for soft sheet.
pub fn tightest(g: Group) -> Option<f64> { match g { Group::Aluminium => Some(1.0), Group::Steel | Group::Copper => Some(0.5), Group::Stainless => Some(0.75), Group::Titanium => Some(2.5), _ => None } }
/// Openings of the lower tool that are sold.
const DIES: [f64; 13] = [4.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 25.0, 32.0, 40.0, 50.0, 63.0, 80.0];
/// The lower tool for a bend, and how long a side has to be so that it still rests on it.
pub fn die(t: f64, r: f64) -> (f64, f64) { let want = (6.0 * t).max(6.0 * r); let v = DIES.into_iter().find(|d| *d >= want - 1e-9).unwrap_or(want); (v, 0.7 * v) }

/// A piece of a border: a line, an arc, or places along a curve.
#[derive(Clone, Debug, PartialEq)]
pub enum Bit { One(Piece), Run(Vec<Point2>) }
impl Bit {
    pub fn start(&self) -> Point2 { match self { Bit::One(p) => p.start(), Bit::Run(l) => l[0] } }
    pub fn end(&self) -> Point2 { match self { Bit::One(p) => p.end(), Bit::Run(l) => l[l.len() - 1] } }
    /// Places along it, both ends with it, no further from it than `tol`.
    pub fn points(&self, tol: f64) -> Vec<Point2> {
        match self {
            Bit::Run(l) => l.clone(),
            Bit::One(Piece::Line { a, b }) => vec![*a, *b],
            Bit::One(p) => { let r = if let Piece::Arc { r, .. } = p { *r } else { 1.0 }; let step = 2.0 * (1.0 - (tol / r).min(0.5)).acos(); let n = (p.sweep().abs() / step).ceil().max(2.0) as usize; (0..=n).map(|i| if i == 0 { p.start() } else if i == n { p.end() } else { p.at(i as f64 / n as f64).0 }).collect() }
        }
    }
    pub(crate) fn moved(&self, to: &impl Fn(Point2) -> Point2) -> Self { match self { Bit::One(p) => Bit::One(p.moved(1.0, to)), Bit::Run(l) => Bit::Run(l.iter().map(|p| to(*p)).collect()) } }
}
pub fn points(ring: &[Bit], tol: f64) -> Vec<Point2> { let mut v: Vec<Point2> = vec![]; for b in ring { for p in b.points(tol) { if v.last().is_none_or(|q| q.dist(p) > 1e-9) { v.push(p); } } } if v.len() > 1 && v[0].dist(v[v.len() - 1]) < 1e-7 { v.pop(); } v }
pub fn area(p: &[Point2]) -> f64 { (0..p.len()).map(|i| p[i].cross(p[(i + 1) % p.len()])).sum::<f64>() / 2.0 }
pub(crate) fn within(p: &[Point2], q: Point2) -> bool { let mut c = false; for i in 0..p.len() { let (a, b) = (p[i], p[(i + 1) % p.len()]); if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (b.x - a.x) * (q.y - a.y) / (b.y - a.y) { c = !c; } } c }
pub(crate) fn apart(a: Point2, b: Point2, q: Point2) -> f64 { let d = b - a; let t = if d.norm2() > 0.0 { ((q - a).dot(d) / d.norm2()).clamp(0.0, 1.0) } else { 0.0 }; q.dist(a + d * t) }

/// One bend in the flat sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Bend {
    /// Its middle, in as many pieces as there is metal along it.
    pub at: Vec<(Point2, Point2)>,
    /// By how much it is bent, in radians, and the radius inside.
    pub th: f64, pub r: f64,
    /// Towards who looks at the flat sheet.
    pub up: bool,
    /// The K factor it was worked out with.
    pub k: f64,
    /// How much of the flat sheet it takes, and how much shorter than its two outside sizes the sheet is.
    pub takes: f64, pub less: f64,
    /// The faces of the body that belong to it.
    pub faces: Vec<usize>,
}
impl Bend { /** How long its middle is, across the bend. */ pub fn long_of(&self, t: f64) -> f64 { self.th.abs() * (self.r + self.k * t) } pub fn long(&self) -> f64 { self.at.iter().map(|l| l.0.dist(l.1)).sum() } }

/// A face of the body in the flat sheet.
#[derive(Clone, Debug)]
pub struct Zone {
    pub face: usize,
    /// Its borders as places, the outer one first.
    pub rings: Vec<Vec<Point2>>,
    /// The bend it belongs to.
    pub bend: Option<usize>,
    /// Where it hangs on, and the zone it hangs on: a place, the way along the edge and the way into this zone.
    root: (Option<usize>, Point2, Vec2, Vec2),
    /// By how much this face alone is bent, less than nothing for one that goes down.
    turn: f64,
}
impl Zone {
    /// The zone it hangs on.
    pub fn hangs(&self) -> Option<usize> { self.root.0 }
    /// Where a bend begins, the way across it, and by how much this part of it turns.
    pub fn across(&self) -> (Point2, Vec2, f64) { (self.root.1, self.root.3, self.turn) }
}

/// The flat sheet.
#[derive(Clone, Debug)]
pub struct Blank {
    pub metal: Metal,
    /// The way around it, then around every opening. Anticlockwise outside, clockwise inside.
    pub rings: Vec<Vec<Bit>>,
    pub bends: Vec<Bend>,
    pub zones: Vec<Zone>,
    /// What is pressed into it. Its borders are no cuts.
    pub forms: Vec<Formed>,
    /// The face that stays where it is.
    pub base: usize,
    pub size: Vec2,
    /// What is left of it after cutting, in square millimetres.
    pub area: f64,
    /// Where its place 0, 0 is in space while it lies flat, and its three directions: x, y and up.
    home: [Vec3; 4],
    /// Whether the body holds something that is not a sheet, so that this is not all of it.
    pub more: bool,
}

/// How a face goes over into the flat sheet.
#[derive(Clone, Copy)]
struct Lay { q: Vec3, t: Vec3, w: Vec3, p: Point2, x: Vec2, y: Vec2, roll: Option<Roll> }
#[derive(Clone, Copy)]
struct Roll { o: Vec3, from: Vec3, r: f64, keep: f64 }
impl Lay {
    fn round(&self, k: &Roll, v: Vec3) -> f64 { let d = v - k.o; let a = d.dot(self.w).atan2(d.dot(k.from)); if a < -1e-7 { a + TAU } else { a.max(0.0) } }
    fn at(&self, v: Vec3) -> Point2 {
        let along = self.p + self.x * (v - self.q).dot(self.t);
        match &self.roll { None => along + self.y * (v - self.q).dot(self.w), Some(k) => along + self.y * (self.round(k, v) * k.keep) }
    }
    /// The way that a way on it goes in the flat sheet.
    fn way(&self, at: Vec3, d: Vec3) -> Vec2 {
        let w = match &self.roll { None => self.w, Some(k) => { let (s, c) = self.round(k, at).sin_cos(); self.w * c - k.from * s } };
        self.x * d.dot(self.t) + self.y * d.dot(w)
    }
}

/// Lays a body flat. `stays` is the face that keeps its place; without one it is the largest, seen from the side to which most bends go.
pub fn unfold(b: &Body, m: &Metal, stays: Option<usize>) -> Result<Blank, Fault> {
    if b.sheet { return Err(Fault::new(SKIN)); }
    let odd = |e: kern_script::kernel::KernelError| Fault::new(crate::fault::sentence(&e.message));
    let (all, info) = (lies(b).map_err(odd)?, b.faces().map_err(odd)?);
    let behind = |f: usize| -> Option<usize> { let Sits::Plane { o, n } = all.get(f)?.sits else { return None }; (0..all.len()).filter(|k| matches!(all[*k].sits, Sits::Plane { o: p, n: k } if n.dot(k) < -1.0 + 1e-9 && ((o - p).dot(n) - m.t).abs() < 1e-5)).min_by(|a, c| info[*a].mid.dist(info[f].mid).total_cmp(&info[*c].mid.dist(info[f].mid))) };
    if let Some(f) = stays { return if behind(f).is_some() { from(b, m, f) } else { Err(Fault::new(say!("This face is no side of the sheet. Pick a broad flat one")).at(info[f].mid)) }; }
    let base = (0..all.len()).filter(|f| behind(*f).is_some()).max_by(|a, c| info[*a].area.total_cmp(&info[*c].area)).ok_or_else(|| Fault::new(say!("Nothing on it is {} thick, so it is not a sheet", crate::run::mm(m.t))))?;
    let one = match (from(b, m, base), behind(base)) { (Ok(q), _) => q, (Err(e), Some(f)) => return from(b, m, f).map_err(|_| e), (Err(e), None) => return Err(e) };
    let ups = one.bends.iter().filter(|b| b.up).count() * 2;
    let normal = |f: usize| if let Sits::Plane { n, .. } = all[f].sits { n } else { Vec3::Z };
    let n = normal(base);
    let turn = ups < one.bends.len() || ups == one.bends.len() && (n.z, n.x, n.y) < (-n.z, -n.x, -n.y);
    match behind(base).filter(|_| turn) { Some(f) => Ok(from(b, m, f).unwrap_or(one)), None => Ok(one) }
}

/// What a face hangs on in the flat sheet: a face beside it, or a sharp bend between them.
#[derive(Clone, Copy)]
enum Up { Face(usize), Sharp(usize) }

fn from(b: &Body, m: &Metal, base: usize) -> Result<Blank, Fault> {
    let odd = |e: kern_script::kernel::KernelError| Fault::new(crate::fault::sentence(&e.message));
    let (all, faces, edges) = (lies(b).map_err(odd)?, b.faces().map_err(odd)?, b.edges().map_err(odd)?);
    let Sits::Plane { o, n } = all[base].sits else { return Err(Fault::new(say!("Pick a flat face"))) };
    let here = flat(o, n);
    let mut lays: Vec<Option<Lay>> = vec![None; all.len()];
    let mut hung: Vec<(Option<Up>, Point2, Vec2, Vec2)> = vec![(None, Vec2::ZERO, Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)); all.len()];
    lays[base] = Some(Lay { q: here.origin(), t: here.x(), w: here.y(), p: Vec2::ZERO, x: Vec2::new(1.0, 0.0), y: Vec2::new(0.0, 1.0), roll: None });
    let mut of: Vec<Vec<usize>> = vec![vec![]; all.len()];
    for (i, e) in edges.iter().enumerate() { for f in e.faces { if !of[f].contains(&i) { of[f].push(i); } } }
    let see = forms::See { b, all, edges, of, t: m.t };
    let of = &see.of;
    let normal = |f: usize, at: Vec3| match all[f].sits { Sits::Plane { n, .. } => n, Sits::Cylinder { o, axis, .. } => { let d = at - o; let d = (d - axis * d.dot(axis)).normalized().unwrap_or(axis); if all[f].hollow { -d } else { d } } _ => Vec3::Z };
    let mut known: Vec<Option<Option<(f64, bool)>>> = vec![None; edges.len()];
    let crease = |e: usize| crease::turns(&see, e);
    let mut order = vec![base];
    let mut todo = VecDeque::from([base]);
    let mut inside: HashSet<usize> = HashSet::new();
    let mut creases: Vec<Crease> = vec![];
    let mut sharp: std::collections::HashMap<usize, usize> = Default::default();
    let mut pressed: Vec<(usize, forms::Raised)> = vec![];
    let mut off: HashSet<usize> = HashSet::new();
    while let Some(f) = todo.pop_front() {
        let Some(lay) = lays[f] else { continue };
        if lay.roll.is_none() {
            for r in forms::raised(&see, f, &|e| crease(e).is_some()) {
                if r.faces.iter().any(|g| lays[*g].is_some()) { continue; }
                off.extend(&r.faces);
                if !r.hole { inside.extend(&r.ring); }
                pressed.push((f, r));
            }
        }
        for &i in &of[f] {
            let e = &edges[i];
            if e.faces[0] == e.faces[1] { continue; }
            let g = see.other(i, f);
            if off.contains(&g) { continue; }
            let line = trace(b, i);
            let at = if let EdgeKind::Line { .. } = e.kind { (line[0] + line[1]) * 0.5 } else { line[line.len() / 2] };
            let mut bent = None;
            if e.bend != Joint::Smooth {
                if sharp.contains_key(&i) { continue; }
                let Some(t) = *known[i].get_or_insert_with(|| crease(i)) else { continue };
                bent = Some(t);
            }
            let same = bent.is_none() && matches!((all[f].sits, all[g].sits), (Sits::Plane { .. }, Sits::Plane { .. }));
            let mut made = None;
            let new = match (all[g].sits, e.kind) {
                (Sits::Plane { .. }, _) if same => lay,
                (Sits::Plane { .. } | Sits::Cylinder { .. }, EdgeKind::Line { dir }) => {
                    let w = outward(b, i, f, normal(f, at));
                    if let Sits::Cylinder { axis, .. } = all[g].sits && axis.cross(dir).norm() > 1e-6 { return Err(Fault::new(say!("Two bends run into each other here, so it cannot be laid flat")).at(at)); }
                    let (mut p, x, y) = (lay.at(at), lay.way(at, dir), lay.way(at, w));
                    let mut w = w;
                    if let Some((th, inner)) = bent {
                        // the bend begins where the inner side of it ends
                        let trim = if inner { 0.0 } else { m.t * (0.5 * th).tan() };
                        made = Some(Crease { f, g, th: if inner { th } else { -th }, trim, p: p - y * trim, x, y });
                        p = p + y * (m.allowance(th, 0.0) - 2.0 * trim);
                        w = -outward(b, i, g, normal(g, at));
                    }
                    let roll = if let Sits::Cylinder { o, axis, r } = all[g].sits {
                        let c = o + axis * (at - o).dot(axis);
                        let inner = if all[g].hollow { r } else { r - m.t };
                        if inner < -1e-6 { return Err(Fault::new(say!("This round face is bent tighter than a sheet of {} can be", crate::run::mm(m.t))).at(at)); }
                        Some(Roll { o: c, from: (at - c).normalized().unwrap_or(Vec3::Z), r, keep: inner.max(0.0) + m.k_at(if m.chart.is_some() { around(&see, g) } else { 1.0 }, inner.max(0.0)) * m.t })
                    } else { None };
                    if lays[g].is_none() { hung[g] = match &made { Some(c) => (Some(Up::Sharp(creases.len())), c.p + y * m.allowance(c.th.abs(), 0.0), x, y), None => (Some(Up::Face(f)), p, x, y) }; }
                    Lay { q: at, t: dir, w, p, x, y, roll }
                }
                _ => return Err(Fault::new(say!("This face is bent in two directions at once. Such a shape is drawn or pressed, it cannot be laid flat")).at(at)),
            };
            match &lays[g] {
                None => { if same { hung[g] = hung[f]; hung[g].0 = Some(Up::Face(f)); } lays[g] = Some(new); order.push(g); todo.push_back(g); }
                // reached a second time: it has to come to lie in the same place
                Some(had) => if line.iter().any(|p| had.at(*p).dist(new.at(*p)) > 1e-3) { return Err(Fault::new(say!("The sheet closes on itself here. It needs an open seam somewhere, so that it can be laid flat")).at(at)); },
            }
            inside.insert(i);
            if let Some(c) = made { sharp.insert(i, creases.len()); creases.push(c); }
        }
    }

    // the borders, with the metal on the left
    let mut rims: Vec<Vec<(usize, Bit)>> = vec![vec![]; all.len()];
    for (i, e) in b.parts.edges.iter().enumerate() {
        for s in &e.sides {
            let Some(lay) = &lays[s.face] else { continue };
            let mut line = trace(b, i);
            if line.len() < 2 { continue; }
            if s.reversed { line.reverse(); }
            rims[s.face].push((i, bit(lay, &edges[i].kind, &line)));
        }
    }
    let close = || Fault::new(say!("The border of the flat sheet does not close. Look for a face that is no part of the sheet"));
    let mut around: Vec<Vec<Vec<(usize, Bit)>>> = Vec::with_capacity(all.len());
    for r in rims { around.push(loops(r).ok_or_else(close)?.into_iter().map(|r| trimmed(r, &|e| sharp.get(&e).map_or(0.0, |c| creases[*c].trim))).collect()); }
    let mut free: Vec<Bit> = vec![];
    for (i, b) in around.iter().flatten().flatten() { if !inside.contains(i) { free.push(b.clone()); } }
    // a sharp bend is a strip between what is left of its two faces
    let mut strips: Vec<[Point2; 4]> = vec![[Vec2::ZERO; 4]; creases.len()];
    let mut ends: Vec<(Point2, Point2)> = vec![];
    for (e, c) in &sharp {
        let of = |f: usize| around[f].iter().flatten().find(|b| b.0 == *e).map(|b| (b.1.start(), b.1.end()));
        let (Some((p, q)), Some((r, s))) = (of(creases[*c].f), of(creases[*c].g)) else { return Err(close()) };
        strips[*c] = [q, p, s, r];
        ends.extend([(p, s), (r, q)]);
    }
    for (i, e) in ends.iter().enumerate() { if e.0.dist(e.1) > 1e-7 && !ends.iter().enumerate().any(|(j, o)| i != j && o.0.dist(e.1) < 1e-5 && o.1.dist(e.0) < 1e-5) { free.push(Bit::One(Piece::Line { a: e.0, b: e.1 })); } }

    // what was pressed into it
    let mut made: Vec<Formed> = vec![];
    let (mut lumps, mut extra) = (false, 0.0);
    for (f, r) in pressed {
        let (Some(lay), Sits::Plane { o, n }) = (&lays[f], all[f].sits) else { continue };
        let line = |e: usize, f: usize, over: bool| -> Option<Bit> { let s = b.parts.edges[e].sides.iter().find(|s| s.face == f)?; let mut l = trace(b, e); if s.reversed != over { l.reverse(); } Some(bit(lay, &edges[e].kind, &l)) };
        // seen from the sheet an opening runs the other way round
        let rim: Vec<Bit> = r.ring.iter().filter_map(|e| line(*e, edges[*e].faces.into_iter().find(|g| r.faces.contains(g))?, false)).collect();
        let under: Vec<Bit> = r.back.iter().filter_map(|e| line(*e, edges[*e].faces.into_iter().find(|g| !r.faces.contains(g))?, true)).collect();
        let Some(press) = r.press.clone() else {
            lumps = true;
            // the hole through a nut stays
            if !r.hole && r.ring.iter().chain(&r.back).any(|_| !under.is_empty()) { free.extend(under); }
            continue;
        };
        let Some(ring) = ring(rim).and_then(|mut l| if l.len() == 1 { l.pop() } else { None }) else { lumps = true; continue };
        let full = area(&points(&ring, 1e-4)).abs();
        let back = self::ring(under).map_or(0.0, |l| l.iter().map(|r| area(&points(r, 1e-4)).abs()).sum::<f64>());
        let middle = r.ring.iter().find_map(|e| if let EdgeKind::Circle { center, .. } = edges[*e].kind { Some(center) } else { None });
        let Some(([has, long], v, tri)) = forms::metal_in(&see, &r, o, n, middle) else { lumps = true; continue };
        extra += (has + full - back) * m.t;
        let circle = ring.iter().find_map(|b| if let Bit::One(Piece::Arc { c, .. }) = b { Some(*c) } else { None });
        let pilot = match (&press, circle) { (Press::Collar | Press::Dimple, Some(c)) if ring.iter().all(|b| matches!(b, Bit::One(Piece::Arc { c: d, .. }) if d.dist(c) < 1e-6)) => {
            // a collar is pulled out of the metal there is, a dimple is bent and keeps the length of its wall
            let pi = std::f64::consts::PI;
            Some((c, 2.0 * if press == Press::Collar { ((back - has).max(0.0) / pi).sqrt() } else { (back / pi).sqrt() - long }))
        }.filter(|p| p.1 > 0.05), _ => None };
        if let Some((c, d)) = pilot { let a = c + Vec2::new(0.5 * d, 0.0); free.push(Bit::One(Piece::Arc { a, b: a, c, r: 0.5 * d, left: false, full: true })); }
        let skin = v.into_iter().map(|(p, w)| { let d = lay.way(p, w); (lay.at(p), (p - o).dot(n), Vec3::new(d.x, d.y, w.dot(n))) }).collect();
        made.push(Formed { press, ring, up: r.up, tall: r.tall, pilot, zone: f, faces: r.faces, skin, tri });
    }
    let mut rings = ring(free).ok_or_else(close)?;
    rings.sort_by(|a, b| area(&points(b, 0.01)).total_cmp(&area(&points(a, 0.01))));
    if rings.is_empty() { return Err(Fault::new(say!("Nothing comes out of it"))); }

    // the bends
    let mut bends: Vec<Bend> = vec![];
    let mut zones: Vec<Zone> = vec![];
    let mut home = vec![usize::MAX; all.len()];
    let mut home_of = vec![usize::MAX; creases.len()];
    let (mut full, mut solid) = (0.0, extra);
    let along = |b: &Bend, mid: Point2, x: Vec2| b.at.first().is_some_and(|l| (l.1 - l.0).normalized().is_some_and(|d| d.cross(mid - l.0).abs() < 1e-4 && d.cross(x).abs() < 1e-6));
    for &f in &order {
        let Some(lay) = &lays[f] else { continue };
        for (i, c) in creases.iter().enumerate().filter(|c| c.1.g == f) {
            let [q, p, s, r] = strips[i];
            let (up, th) = (c.th > 0.0, c.th.abs());
            let (one, two) = ((p + s) * 0.5, (q + r) * 0.5);
            let no = bends.iter().position(|b| b.up == up && b.r == 0.0 && (b.th - th).abs() < 1e-6 && along(b, one, c.x));
            let no = match no { Some(k) => { bends[k].at.push((one, two)); bends[k].faces.push(f); k } None => { bends.push(Bend { at: vec![(one, two)], th, r: 0.0, up, k: m.k_at(th, 0.0), takes: 0.0, less: 0.0, faces: vec![f] }); bends.len() - 1 } };
            full += area(&[q, p, s, r]).abs();
            solid += m.t * m.t * (0.5 * th).tan() * one.dist(two);
            home_of[i] = zones.len();
            zones.push(Zone { face: c.f, rings: vec![vec![q, p, s, r]], bend: Some(no), root: (Some(home[c.f]), c.p, c.x, c.y), turn: c.th });
        }
        let borders = std::mem::take(&mut around[f]);
        let borders: Vec<Vec<Bit>> = borders.into_iter().map(|r| r.into_iter().map(|b| b.1).collect()).collect();
        let mut flat: Vec<Vec<Point2>> = borders.iter().map(|r| points(r, 0.01)).collect();
        flat.sort_by(|a, b| area(b).total_cmp(&area(a)));
        let own: f64 = borders.iter().map(|r| area(&points(r, 1e-4))).sum();
        full += own;
        let (mut no, mut turn) = (None, 0.0);
        if let Some(k) = &lay.roll {
            let th = flat.iter().flatten().map(|p| (*p - lay.p).dot(lay.y)).fold(0.0, f64::max) / k.keep;
            let up = all[f].hollow;
            let inner = if up { k.r } else { k.r - m.t };
            solid += own / k.keep * (inner + 0.5 * m.t) * m.t;
            turn = if up { th } else { -th };
            // where there is metal along its middle
            let mid = lay.p + lay.y * (0.5 * th * k.keep);
            let mut cut: Vec<f64> = flat.iter().flat_map(|r| (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()]))).map(|(a, b)| ((a - mid).dot(lay.x), (a - mid).dot(lay.y), (b - mid).dot(lay.x), (b - mid).dot(lay.y))).filter(|c| (c.1 > 0.0) != (c.3 > 0.0)).map(|c| c.0 + (c.2 - c.0) * -c.1 / (c.3 - c.1)).collect();
            cut.sort_by(f64::total_cmp);
            let at: Vec<(Point2, Point2)> = cut.chunks_exact(2).map(|c| (mid + lay.x * c[0], mid + lay.x * c[1])).collect();
            // a bend in several faces is one, whether they lie beside each other or one after the other
            let before = if let Some(Up::Face(p)) = hung[f].0 { Some(p) } else { None };
            let had = before.filter(|p| zones.get(home[*p]).is_some_and(|z| z.turn * turn > 0.0) && lays[*p].is_some_and(|l| l.roll.is_some_and(|q| (q.r - k.r).abs() < 1e-6 && (q.o - k.o).cross(lay.t).norm() < 1e-5))).and_then(|p| zones[home[p]].bend);
            no = Some(match had.or_else(|| bends.iter().position(|b| b.up == up && (b.th - th).abs() < 1e-6 && (b.r - inner).abs() < 1e-6 && along(b, mid, lay.x))) {
                Some(i) => { if had.is_some() { bends[i].th += th; } else { bends[i].at.extend(at); } bends[i].faces.push(f); i }
                None => { bends.push(Bend { at, th, r: inner, up, k: (k.keep - inner.max(0.0)) / m.t, takes: 0.0, less: 0.0, faces: vec![f] }); bends.len() - 1 }
            });
        } else { solid += own * m.t; }
        home[f] = zones.len();
        let (up, p, x, y) = hung[f];
        let up = up.map(|u| match u { Up::Face(f) => home[f], Up::Sharp(c) => home_of[c] });
        zones.push(Zone { face: f, rings: flat, bend: no, root: (up, p, x, y), turn });
    }
    for q in &mut made { q.zone = home[q.zone]; full += area(&points(&q.ring, 1e-4)).abs() - q.pilot.map_or(0.0, |p| 0.25 * std::f64::consts::PI * p.1 * p.1); }
    for b in &mut bends { b.takes = b.th * (b.r.max(0.0) + b.k * m.t); b.less = 2.0 * crate::run::metal::setback(b.th, b.r, m.t) - b.takes; b.at.sort_by(|a, c| (a.0.x, a.0.y).partial_cmp(&(c.0.x, c.0.y)).unwrap_or(std::cmp::Ordering::Equal)); }
    let real = b.mass().map_err(odd)?.volume;
    if real > 1.5 * solid || real < 0.5 * solid { return Err(Fault::new(say!("This is not one sheet of {}: most of it has another thickness", crate::run::mm(m.t))).at(faces[base].mid)); }

    // it lies along its longest straight side, with its corner in the beginning
    let long = rings[0].iter().filter_map(|b| if let Bit::One(Piece::Line { a, b }) = b { Some(*b - *a) } else { None }).fold(Vec2::new(1.0, 0.0) * 1e-9, |a, b| if b.norm() > a.norm() + 1e-6 { b } else { a });
    let long = long.normalized().unwrap_or(Vec2::new(1.0, 0.0));
    let long = [Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)].into_iter().find(|a| a.cross(long).abs() < 1e-9).unwrap_or(if long.x < 0.0 { -long } else { long });
    let turned = |p: Point2| Vec2::new(p.dot(long), long.cross(p));
    let (mut lo, mut hi) = (Vec2::new(f64::INFINITY, f64::INFINITY), Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY));
    for p in points(&rings[0], 1e-4) { let p = turned(p); lo = lo.min(p); hi = hi.max(p); }
    let to = |p: Point2| turned(p) - lo;
    for r in &mut rings { for b in r { *b = b.moved(&to); } }
    for b in &mut bends { for l in &mut b.at { *l = (to(l.0), to(l.1)); if (l.1.x - l.0.x, l.1.y - l.0.y) < (0.0, 0.0) { std::mem::swap(&mut l.0, &mut l.1); } } }
    for z in &mut zones { for r in &mut z.rings { for p in r { *p = to(*p); } } z.root = (z.root.0, to(z.root.1), turned(z.root.2), turned(z.root.3)); }
    for q in &mut made {
        for b in &mut q.ring { *b = b.moved(&to); }
        if let Some(p) = &mut q.pilot { p.0 = to(p.0); }
        for (p, _, w) in &mut q.skin { *p = to(*p); let d = turned(Vec2::new(w.x, w.y)); *w = Vec3::new(d.x, d.y, w.z); }
    }
    made.sort_by(|a, b| { let (a, b) = (a.mid(), b.mid()); (a.x, a.y).partial_cmp(&(b.x, b.y)).unwrap_or(std::cmp::Ordering::Equal) });
    let (x, y) = (here.x() * long.x + here.y() * long.y, here.y() * long.x - here.x() * long.y);
    let zero = here.origin() + x * lo.x + y * lo.y;
    zones[0].root = (None, Vec2::ZERO, Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0));
    Ok(Blank { metal: m.clone(), rings, bends, zones, forms: made, base, size: hi - lo, area: full, home: [zero, x, y, here.z()], more: lumps || (real - solid).abs() > 2e-3 * solid })
}
/// How far a round face and those that go on from it turn in all.
fn around(s: &forms::See, f: usize) -> f64 {
    let Sits::Cylinder { o, axis, r } = s.all[f].sits else { return 1.0 };
    let same = |g: usize| matches!(s.all[g].sits, Sits::Cylinder { o: p, axis: a, r: q } if (q - r).abs() < 1e-6 && a.cross(axis).norm() < 1e-7 && (p - o).cross(axis).norm() < 1e-5) && s.all[g].hollow == s.all[f].hollow;
    let (mut all, mut i) = (vec![f], 0);
    while i < all.len() { for e in &s.of[all[i]] { let g = s.other(*e, all[i]); if s.edges[*e].bend == Joint::Smooth && same(g) && !all.contains(&g) { all.push(g); } } i += 1; }
    let here = flat(o, axis);
    let mut w: Vec<f64> = all.iter().flat_map(|g| &s.of[*g]).flat_map(|e| trace(s.b, *e)).map(|p| { let d = p - o; d.dot(here.y()).atan2(d.dot(here.x())) }).collect();
    w.sort_by(f64::total_cmp);
    let Some((first, last)) = w.first().copied().zip(w.last().copied()) else { return 1.0 };
    TAU - w.windows(2).map(|p| p[1] - p[0]).fold(first + TAU - last, f64::max)
}

/// The borders of all faces that lie in one plane, looked at from the front of it. What two of them share is no border.
pub(crate) fn border(b: &Body, here: &kern_math::Frame) -> Option<Vec<Vec<Bit>>> {
    let (all, edges) = (lies(b).ok()?, b.edges().ok()?);
    let n = here.z();
    // a cut across a body is a face alone, and may look the other way
    let on: Vec<bool> = all.iter().map(|l| matches!(l.sits, Sits::Plane { n: m, o } if if b.sheet { m.dot(n).abs() > 1.0 - 1e-9 } else { m.dot(n) > 1.0 - 1e-9 && (o - here.origin()).dot(n).abs() < 1e-5 })).collect();
    let lay = Lay { q: here.origin(), t: here.x(), w: here.y(), p: Vec2::ZERO, x: Vec2::new(1.0, 0.0), y: Vec2::new(0.0, 1.0), roll: None };
    let mut free = vec![];
    for (i, e) in b.parts.edges.iter().enumerate() {
        let sides: Vec<_> = e.sides.iter().filter(|s| on[s.face]).collect();
        let [s] = sides[..] else { continue };
        let mut line = trace(b, i);
        if line.len() < 2 { continue; }
        if s.reversed { line.reverse(); }
        free.push(bit(&lay, &edges[i].kind, &line));
    }
    ring(free)
}

/// Places all along the edges of each face.
pub(crate) fn rims(b: &Body) -> Vec<Vec<Vec3>> {
    let mut out = vec![vec![]; b.parts.faces.len()];
    for (i, e) in b.parts.edges.iter().enumerate() { let l = trace(b, i); for s in &e.sides { out[s.face].extend_from_slice(&l); } }
    out
}

/// An edge as it lies in the flat sheet.
fn bit(lay: &Lay, kind: &EdgeKind, line: &[Vec3]) -> Bit {
    let p: Vec<Point2> = line.iter().map(|v| lay.at(*v)).collect();
    let straight = || Bit::One(Piece::Line { a: p[0], b: p[p.len() - 1] });
    match (kind, &lay.roll) {
        (EdgeKind::Line { .. }, _) => straight(),
        (EdgeKind::Circle { axis, .. }, Some(_)) if axis.cross(lay.t).norm() < 1e-7 => straight(),
        (EdgeKind::Circle { center, r, .. }, None) => {
            let (c, a, b, m) = (lay.at(*center), p[0], p[p.len() - 1], p[p.len() / 2]);
            let full = line[0].dist(line[line.len() - 1]) < 1e-7;
            let left = if full { let q = p[p.len() / 4]; (a - c).cross(q - c) > 0.0 } else { (m - a).cross(b - m) > 0.0 };
            Bit::One(Piece::Arc { a, b: if full { a } else { b }, c, r: *r, left, full })
        }
        _ => Bit::Run(dense(&p)),
    }
}
/// Three more places between every two, on a curve through all of them.
fn dense(p: &[Point2]) -> Vec<Point2> {
    let n = p.len();
    if n < 5 { return p.to_vec(); }
    let closed = p[0].dist(p[n - 1]) < 1e-7;
    let at = |i: isize| if closed { p[i.rem_euclid(n as isize - 1) as usize] } else { p[i.clamp(0, n as isize - 1) as usize] };
    // how fast it goes at a place, exact up to the fourth power
    let v = |i: usize| -> Vec2 {
        let k = i as isize;
        if closed || (2..n - 2).contains(&i) { return (at(k - 2) - at(k - 1) * 8.0 + at(k + 1) * 8.0 - at(k + 2)) / 12.0; }
        let w = |c: [f64; 5], s: f64| { let from = if i < 2 { 0 } else { n - 1 }; (0..5).fold(Vec2::ZERO, |a, j| a + p[if i < 2 { from + j } else { from - j }] * (c[j] * s)) / 12.0 };
        let s = if i < 2 { 1.0 } else { -1.0 };
        if i == 0 || i == n - 1 { w([-25.0, 48.0, -36.0, 16.0, -3.0], s) } else { w([-3.0, -10.0, 18.0, -6.0, 1.0], s) }
    };
    let mut out = vec![];
    for i in 0..n - 1 {
        let (a, b, u, w) = (p[i], p[i + 1], v(i), v(i + 1));
        for k in 0..4 { let t = k as f64 / 4.0; let (t2, t3) = (t * t, t * t * t); out.push(a * (2.0 * t3 - 3.0 * t2 + 1.0) + u * (t3 - 2.0 * t2 + t) + b * (3.0 * t2 - 2.0 * t3) + w * (t3 - t2)); }
    }
    out.push(p[n - 1]);
    out
}
/// How far two pieces of a border may be apart.
const GAP: f64 = 0.05;
/// Joins the pieces of borders end to end. Where several go on from one place it takes the one that turns most to the left, so that rings
/// which only touch stay apart.
fn loops(mut left: Vec<(usize, Bit)>) -> Option<Vec<Vec<(usize, Bit)>>> {
    let mut out = vec![];
    let ways = |b: &Bit| { let p = b.points(0.01); let k = p.len(); ((p[1] - p[0]).normalized().unwrap_or(Vec2::ZERO), (p[k - 1] - p[k - 2]).normalized().unwrap_or(Vec2::ZERO)) };
    while let Some(first) = left.pop() {
        let start = first.1.start();
        let mut row = vec![first];
        loop {
            let last = &row[row.len() - 1].1;
            let (end, d) = (last.end(), ways(last).1);
            if end.dist(start) < 1e-4 { break; }
            let turn = |b: &Bit| { let w = ways(b).0; d.cross(w).atan2(d.dot(w)) };
            let next = |near: f64| (0..left.len()).filter(|i| left[*i].1.start().dist(end) < near).max_by(|a, b| turn(&left[*a].1).total_cmp(&turn(&left[*b].1)));
            // files of others leave small gaps
            let near = || (0..left.len()).map(|i| (i, left[i].1.start().dist(end))).min_by(|a, b| a.1.total_cmp(&b.1)).filter(|n| n.1 < GAP);
            let i = match next(1e-4).or_else(|| next(2e-3)) { Some(i) => i, None => match near() { Some(n) if n.1 < end.dist(start) => n.0, _ if end.dist(start) < GAP => break, _ => return None } };
            row.push(left.swap_remove(i));
        }
        out.push(row);
    }
    Some(out)
}
fn ring(left: Vec<Bit>) -> Option<Vec<Vec<Bit>>> {
    Some(loops(left.into_iter().map(|b| (0, b)).collect())?.into_iter().map(|row| {
        let row: Vec<Bit> = row.into_iter().map(|b| b.1).collect();
        let (mut row, had): (Vec<Bit>, Vec<Bit>) = (Vec::with_capacity(row.len()), row);
        for (i, b) in had.iter().enumerate() {
            let (a, c) = (b.end(), had[(i + 1) % had.len()].start());
            row.push(b.clone());
            if a.dist(c) > 1e-4 { row.push(Bit::One(Piece::Line { a, b: c })); }
        }
        // pieces that go on straight become one
        let mut i = 0;
        while row.len() > 2 && i < row.len() {
            let j = (i + 1) % row.len();
            if let (Bit::One(Piece::Line { a, b }), Bit::One(Piece::Line { a: _, b: d })) = (&row[i], &row[j]) && (*b - *a).normalized().zip((*d - *b).normalized()).is_some_and(|(x, y)| x.dist(y) < 1e-6) {
                row[i] = Bit::One(Piece::Line { a: *a, b: *d });
                row.remove(j);
                if j < i { i -= 1; }
                continue;
            }
            i += 1;
        }
        row
    }).collect())
}

/// Where a zone stands in space while the sheet is on its way from flat to bent: a place on the skin and three directions.
#[derive(Clone, Copy, Debug)]
pub struct Stand { pub o: Vec3, pub x: Vec3, pub y: Vec3, pub n: Vec3 }

impl Blank {
    /// Where the place 0, 0 is in space while all lies flat, and the directions x, y and up.
    pub fn home(&self) -> [Vec3; 4] { self.home }
    /// How long a part of a bend is in the flat sheet.
    pub fn long(&self, z: &Zone) -> f64 { z.bend.map_or(0.0, |b| z.turn.abs() * (self.bends[b].r + self.bends[b].k * self.metal.t)) }
    /// The way in space that a way in the flat sheet goes at a place of a zone.
    pub fn way(&self, zone: usize, s: &Stand, how: &dyn Fn(usize) -> f64, p: Point2, d: Vec2) -> Vec3 { let z = &self.zones[zone]; let (e, w, _) = self.turned(z, s, how, p); e * d.dot(z.root.2) + w * d.dot(z.root.3) }
    /// Where all zones begin when every bend `i` is bent by `how(i)` of what it is in the end.
    pub fn stands(&self, how: &dyn Fn(usize) -> f64) -> Vec<Stand> {
        let [o, x, y, n] = self.home;
        let mut out: Vec<Stand> = Vec::with_capacity(self.zones.len());
        for z in &self.zones {
            let (up, p, ax, ay) = z.root;
            let s = match up {
                None => Stand { o, x, y, n },
                Some(u) => { let w = &self.zones[u]; let at = self.place(u, &out[u], how, p, 0.0); let (e, d, m) = self.turned(w, &out[u], how, p); Stand { o: at, x: e * ax.dot(w.root.2) + d * ax.dot(w.root.3), y: e * ay.dot(w.root.2) + d * ay.dot(w.root.3), n: m } }
            };
            out.push(s);
        }
        out
    }
    /// The angle at which a place of a zone stands, and how far the sheet turns there in all.
    fn wound(&self, z: &Zone, how: &dyn Fn(usize) -> f64, p: Point2) -> (f64, f64, f64) {
        let v = (p - z.root.1).dot(z.root.3);
        let Some(b) = z.bend else { return (v, 0.0, 0.0) };
        let th = z.turn * how(b);
        let long = z.turn.abs() * (self.bends[b].r + self.bends[b].k * self.metal.t);
        (v, th, long)
    }
    fn turned(&self, z: &Zone, s: &Stand, how: &dyn Fn(usize) -> f64, p: Point2) -> (Vec3, Vec3, Vec3) {
        let (v, th, long) = self.wound(z, how, p);
        let w = if long > 0.0 { th * v / long } else { 0.0 };
        (s.x, s.y * w.cos() + s.n * w.sin(), s.n * w.cos() - s.y * w.sin())
    }
    /// Where a place of the flat sheet is in space, `h` above the skin; the other side is at minus the thickness.
    pub fn place(&self, zone: usize, s: &Stand, how: &dyn Fn(usize) -> f64, p: Point2, h: f64) -> Vec3 {
        let z = &self.zones[zone];
        let (v, th, long) = self.wound(z, how, p);
        let u = (p - z.root.1).dot(z.root.2);
        if th.abs() < 1e-9 { return s.o + s.x * u + s.y * v + s.n * h; }
        // the line that keeps its length lies nearer to the inside
        let k = z.bend.map_or(self.metal.k, |b| self.bends[b].k);
        let keep = if z.turn > 0.0 { -k * self.metal.t } else { (k - 1.0) * self.metal.t };
        let r = long / th;
        let w = th * v / long;
        let q = r - (h - keep);
        s.o + s.x * u + s.y * (q * w.sin()) + s.n * (keep + r - q * w.cos())
    }
    pub fn normal(&self, zone: usize, s: &Stand, how: &dyn Fn(usize) -> f64, p: Point2) -> Vec3 { self.turned(&self.zones[zone], s, how, p).2 }

    pub fn weight(&self, density: f64) -> f64 { self.area * self.metal.t * density / 1000.0 }
    /// How far the cutter goes in all.
    pub fn cut(&self) -> f64 { self.rings.iter().map(|r| { let p = points(r, 1e-3); (0..p.len()).map(|i| p[i].dist(p[(i + 1) % p.len()])).sum::<f64>() }).sum() }
}

/// What a press or a cutter would trip over.
#[derive(Clone, Debug, PartialEq)]
pub struct Care { pub kind: Trouble, /** What it is, what is needed. */ pub is: f64, pub need: f64, /** Where in the flat sheet. */ pub at: Point2, pub bend: Option<usize>, pub ring: Option<usize> }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Trouble {
    /// The radius is smaller than the metal bears.
    Tight,
    /// An opening is pulled out of shape by a bend, or lies in it.
    Near,
    /// A side is too short to rest on the lower tool.
    Short,
    /// Little metal is left between an opening and the border.
    Thin,
    /// Two pieces lie on each other in the flat sheet.
    Over,
    /// A form is so near to a bend or a border that the tools meet.
    Form,
    /// The bend table of the workshop says nothing about this radius and angle.
    Table,
}
impl Care {
    pub fn say(&self) -> Said {
        let mm = |v: f64| crate::run::mm((v * 100.0).round() / 100.0);
        match self.kind {
            Trouble::Tight => say!("A radius of {} may crack. This metal wants at least {}", mm(self.is), mm(self.need)),
            Trouble::Near if self.is <= 0.0 => say!("A bend runs through an opening, which will not stay in shape. Keep {} between them", mm(self.need)),
            Trouble::Near => say!("An opening is {} from a bend and will be pulled out of shape. Keep {}", mm(self.is), mm(self.need)),
            Trouble::Short => say!("A side is {} long beside a bend. It has to reach across the tool, which takes {}", mm(self.is), mm(self.need)),
            Trouble::Thin => say!("Only {} of metal is left beside an opening. Keep at least {}", mm(self.is), mm(self.need)),
            Trouble::Form => say!("A form is only {} from a bend or an edge, so its tool has no room. Keep {}", mm(self.is), mm(self.need)),
            Trouble::Table => say!("The bend table says nothing about a bend of {:.0}°. The next best line was taken: bend one and measure it", self.is.to_degrees()),
            Trouble::Over => say!("Two pieces lie on each other in the flat sheet, so it cannot be cut from one piece"),
        }
    }
}

impl Blank {
    /// Goes through everything that is known to go wrong. `tight` is the smallest radius in thicknesses.
    pub fn cares(&self, tight: Option<f64>) -> Vec<Care> {
        let mut out: Vec<Care> = vec![];
        let t = self.metal.t;
        let rings: Vec<Vec<Point2>> = self.rings.iter().map(|r| points(r, 0.02)).collect();
        let sides = |r: &[Point2]| -> Vec<(Point2, Point2)> { (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()])).collect() };
        let outer = sides(&rings[0]);
        for (i, b) in self.bends.iter().enumerate() {
            let mid = b.at.first().map_or(Vec2::ZERO, |l| (l.0 + l.1) * 0.5);
            // what is folded all the way back is pressed flat anyway
            let hem = b.th > 2.9;
            if let Some(k) = tight.or((b.r == 0.0).then_some(0.5)) && !hem && b.r < k * t - 1e-6 { out.push(Care { kind: Trouble::Tight, is: b.r, need: k * t, at: mid, bend: Some(i), ring: None }); }
            for (j, r) in rings.iter().enumerate().skip(1) {
                // from the opening to where the bend begins
                let far = b.at.iter().flat_map(|l| r.iter().map(move |p| (apart(l.0, l.1, *p), *p))).min_by(|a, b| a.0.total_cmp(&b.0));
                let through = b.at.windows(2).any(|w| within(r, (w[0].1 + w[1].0) * 0.5));
                if let Some((d, p)) = far { let d = if through { 0.0 } else { d - 0.5 * b.takes }; if d < 2.0 * t - 1e-6 { out.push(Care { kind: Trouble::Near, is: d.max(0.0), need: 2.0 * t, at: p, bend: Some(i), ring: Some(j) }); } }
            }
            if !self.metal.told(b.th, b.r) { out.push(Care { kind: Trouble::Table, is: b.th, need: 0.0, at: mid, bend: Some(i), ring: None }); }
            // how far the sheet goes on square to the bend, on both sides, up to its border
            if hem { continue; }
            let (_, need) = die(t, b.r);
            let mut least: Option<(f64, Point2)> = None;
            for l in &b.at {
                let Some(d) = (l.1 - l.0).normalized() else { continue };
                for side in [d.perp(), -d.perp()] {
                    // the longest reach counts: one short corner is still held
                    let far = [0.1, 0.3, 0.5, 0.7, 0.9].into_iter().map(|k| { let p = l.0 + (l.1 - l.0) * k; let hit = outer.iter().filter_map(|(a, b)| { let (x, y) = ((*a - p).dot(d), (*b - p).dot(d)); if (x > 0.0) == (y > 0.0) { return None; } let s = (*a + (*b - *a) * (x / (x - y)) - p).dot(side); (s > 1e-6).then_some(s) }).fold(f64::INFINITY, f64::min); (hit, p + side * hit) }).filter(|h| h.0.is_finite()).max_by(|a, b| a.0.total_cmp(&b.0));
                    if let Some(f) = far && least.is_none_or(|l| f.0 < l.0) { least = Some(f); }
                }
            }
            // as an outside size
            if let Some((s, p)) = least { let s = s + 0.5 * b.less; if s < need - 1e-6 { out.push(Care { kind: Trouble::Short, is: s, need, at: p, bend: Some(i), ring: None }); } }
        }
        for (j, r) in rings.iter().enumerate().skip(1) {
            let far = r.iter().map(|p| (outer.iter().map(|s| apart(s.0, s.1, *p)).fold(f64::INFINITY, f64::min), *p)).min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((d, p)) = far && d < t - 1e-6 { out.push(Care { kind: Trouble::Thin, is: d, need: t, at: p, bend: None, ring: Some(j) }); }
        }
        for f in &self.forms {
            // the tool around a form needs about this much flat metal
            let need = 3.0 * t;
            let ring = points(&f.ring, 0.05);
            let bends = self.bends.iter().enumerate().flat_map(|(i, b)| b.at.iter().map(move |l| (Some(i), *l, 0.5 * b.takes)));
            let near = bends.chain(outer.iter().map(|l| (None, *l, 0.0))).flat_map(|(i, l, w)| ring.iter().map(move |p| (apart(l.0, l.1, *p) - w, *p, i))).min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((d, p, bend)) = near && d < need - 1e-6 { out.push(Care { kind: Trouble::Form, is: d.max(0.0), need, at: p, bend, ring: None }); }
        }
        if let Some(p) = crossed(&outer) { out.push(Care { kind: Trouble::Over, is: 0.0, need: 0.0, at: p, bend: None, ring: Some(0) }); }
        out
    }
}
/// The first place where a border runs through itself.
fn crossed(s: &[(Point2, Point2)]) -> Option<Point2> {
    let mut by: Vec<usize> = (0..s.len()).collect();
    let lo = |i: usize| s[i].0.x.min(s[i].1.x);
    by.sort_by(|a, b| lo(*a).total_cmp(&lo(*b)));
    for (k, &i) in by.iter().enumerate() {
        let hi = s[i].0.x.max(s[i].1.x);
        for &j in &by[k + 1..] {
            if lo(j) > hi { break; }
            let ((a, b), (c, d)) = (s[i], s[j]);
            let side = |p: Point2, q: Point2, r: Point2| (q - p).cross(r - p) / q.dist(p).max(1e-12);
            let (w, x, y, z) = (side(a, b, c), side(a, b, d), side(c, d, a), side(c, d, b));
            if w * x < 0.0 && y * z < 0.0 && [w, x, y, z].iter().all(|v| v.abs() > 1e-4) { return Some(a + (b - a) * (y / (y - z))); }
        }
    }
    None
}
/// The borders of one flat face, seen from outside of the body in [`flat`], each piece with the edge it comes from.
pub(crate) fn edge_lines(b: &Body, f: usize) -> Option<Vec<Vec<(usize, Bit)>>> {
    let Sits::Plane { o, n } = lies(b).ok()?[f].sits else { return None };
    let (edges, here) = (b.edges().ok()?, flat(o, n));
    let lay = Lay { q: here.origin(), t: here.x(), w: here.y(), p: Vec2::ZERO, x: Vec2::new(1.0, 0.0), y: Vec2::new(0.0, 1.0), roll: None };
    let mut out = vec![];
    for (i, e) in b.parts.edges.iter().enumerate() { for s in e.sides.iter().filter(|s| s.face == f) { let mut line = trace(b, i); if line.len() < 2 { continue; } if s.reversed { line.reverse(); } out.push((i, bit(&lay, &edges[i].kind, &line))); } }
    loops(out)
}
