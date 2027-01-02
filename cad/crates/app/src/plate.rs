//! What stands on the stage while a part is printed: the printer's plate with its name, the nozzle, and the colours of the strands.
use ecad_say::{Said, say};
use app_print::{Kind, Printer};
use app_stage::mesh::corner;
use app_stage::{EdgeLine, Item, Mesh, Skins, Surface, Tris};
use app_ui::geom::{Color, rgb};
use kern_math::{Aabb3, Vec3};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// What the time goes into, in the order of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group { Walls, Filling, Flat, Hold, First, Clean, Moves }
pub const GROUPS: usize = 7;
impl Group {
    pub const ALL: [Group; GROUPS] = [Group::Walls, Group::Filling, Group::Flat, Group::Hold, Group::First, Group::Clean, Group::Moves];
    pub fn name(self) -> Said { match self { Group::Walls => say!("Walls"), Group::Filling => say!("Infill"), Group::Flat => say!("Top and bottom"), Group::Hold => say!("Support"), Group::First => say!("First layer"), Group::Clean => say!("Cleaning the nozzle"), Group::Moves => say!("Moves in between") } }
    /// Where a strand belongs. All of the first layer counts as one, because it is laid slowly.
    pub fn of(k: Kind, first: bool) -> Group { if first { return Group::First; } match k { Kind::Outer | Kind::Inner => Group::Walls, Kind::Infill => Group::Filling, Kind::Solid | Kind::Iron => Group::Flat, Kind::Tower => Group::Clean, Kind::Support => Group::Hold, Kind::Brim => Group::First } }
}
pub fn kind_name(k: Kind) -> Said { match k { Kind::Outer => say!("Outer wall"), Kind::Inner => say!("Inner wall"), Kind::Infill => say!("Infill"), Kind::Solid => say!("Top and bottom"), Kind::Support => say!("Support"), Kind::Brim => say!("Brim"), Kind::Iron => say!("Smoothing"), Kind::Tower => say!("Cleaning the nozzle") } }

/// The colours of the page. Each kind of strand has its own, quiet enough that the shape is still seen.
pub struct Inks { pub plate: Color, pub ink: Color, pub wall: Color, pub wall2: Color, pub fill: Color, pub flat: Color, pub hold: Color, pub first: Color, pub clean: Color, pub moves: Color, pub dim: Color }
static DAY: Inks = Inks { plate: rgb(0xc3c6c6), ink: rgb(0x2a3036), wall: rgb(0xf1efe9), wall2: rgb(0xd3d0c8), fill: rgb(0xf4c19b), flat: rgb(0xae8bc4), hold: rgb(0x6fa275), first: rgb(0x8b6b8a), clean: rgb(0x322832), moves: rgb(0xa3c1db), dim: rgb(0xd9dbdc) };
static NIGHT: Inks = Inks { plate: rgb(0x3a3d41), ink: rgb(0xdfe4e8), wall: rgb(0xe6e4de), wall2: rgb(0xb9b6ae), fill: rgb(0xc0a568), flat: rgb(0x958fc2), hold: rgb(0xb3d1a6), first: rgb(0xb27962), clean: rgb(0x781e8c), moves: rgb(0x706792), dim: rgb(0x6a6f75) };
pub fn inks(dark: bool) -> &'static Inks { if dark { &NIGHT } else { &DAY } }
impl Inks {
    pub fn of(&self, g: Group) -> Color { match g { Group::Walls => self.wall, Group::Filling => self.fill, Group::Flat => self.flat, Group::Hold => self.hold, Group::First => self.first, Group::Clean => self.clean, Group::Moves => self.moves } }
}
fn paint(c: Color, metal: f32, rough: f32) -> Surface { Surface { color: [c.0[0], c.0[1], c.0[2]], metal, rough } }

/// The surfaces of the strands by their number: the kinds, then the first layer. With one group lit the others step back.
/// Several filaments show their own colours, until one group is lit.
pub fn skins(q: &Inks, lit: Option<Group>, spools: &[[u8; 3]]) -> Option<Arc<Skins>> {
    if lit.is_none() && !spools.is_empty() { return Skins::new(spools.iter().flat_map(|c| std::iter::repeat_n(Some(Surface { color: c.map(crate::spools::light), metal: 0.0, rough: 0.46 }), app_print::LOOKS_EACH as usize)).collect()); }
    let one = |c: Color, g: Group| Some(paint(if lit.is_none_or(|l| l == g) { c } else { q.dim }, 0.0, 0.46));
    let mut l: Vec<Option<Surface>> = Kind::ALL.iter().map(|k| { let g = Group::of(*k, false); one(if *k == Kind::Inner { q.wall2 } else { q.of(g) }, g) }).collect();
    l.push(one(q.first, Group::First));
    let one = l.len();
    Skins::new((0..one * spools.len().max(1)).map(|i| l[i % one]).collect())
}
/// A ball around 0.
pub fn ball(r: f64) -> Mesh {
    let (n, m) = (32u32, 16u32);
    let (mut v, mut tri) = (vec![], vec![]);
    for i in 0..=n { for j in 0..=m { let ((s, c), (t, k)) = ((f64::from(i) / f64::from(n) * TAU).sin_cos(), (f64::from(j) / f64::from(m) * PI).sin_cos()); let d = Vec3::new(c * t, s * t, -k); v.push(corner(d * r, d, 0)); } }
    for i in 0..n { for j in 0..m { let (a, b) = (i * (m + 1) + j, (i + 1) * (m + 1) + j); tri.extend([[a, b, b + 1], [a, b + 1, a + 1]]); } }
    Mesh::bare(v, tri, 1, vec![])
}
/// A thing that is only looked at: nothing cuts it, picks it or falls on it.
pub fn looks(m: Arc<Mesh>, c: Color, metal: f32, rough: f32) -> Item { Item { surface: paint(c, metal, rough), cut: false, cap: false, shadow: false, ghost: true, show_edges: false, ..Item::new(m) } }
pub const GREY: Surface = Surface { color: [0.84, 0.84, 0.83], metal: 0.0, rough: 0.5 };

/// How far the plate goes on around the room that can be printed on, and at the front, where its name stands.
pub const RIM: f64 = 4.0;
pub const LIP: f64 = 15.0;
const THICK: f64 = 3.2;

/// A flat piece with round corners and a broken upper edge. Its upper side is at 0.
fn plank(lo: [f64; 2], hi: [f64; 2]) -> Mesh {
    let (r, c, steps) = (7.0, 0.5, 8);
    let ring = |d: f64| -> Vec<(Vec3, Vec3)> {
        [(hi[0] - r, lo[1] + r, -90.0), (hi[0] - r, hi[1] - r, 0.0), (lo[0] + r, hi[1] - r, 90.0), (lo[0] + r, lo[1] + r, 180.0)].into_iter().flat_map(|(x, y, a): (f64, f64, f64)| (0..=steps).map(move |i| {
            let (s, k) = (a + f64::from(i) * 90.0 / f64::from(steps)).to_radians().sin_cos();
            (Vec3::new(x + k * (r - d), y + s * (r - d), 0.0), Vec3::new(k, s, 0.0))
        })).collect()
    };
    let (a, b) = (ring(c), ring(0.0));
    let n = a.len() as u32;
    let mut v = vec![corner(Vec3::new((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, 0.0), Vec3::Z, 0)];
    v.extend(a.iter().map(|p| corner(p.0, Vec3::Z, 0)));
    let mut tri: Vec<[u32; 3]> = (0..n).map(|i| [0, 1 + i, 1 + (i + 1) % n]).collect();
    let from = v.len() as u32;
    for (p, q) in a.iter().zip(&b) { for (at, z, s, u) in [(p, 0.0, 0.6, 0.8), (q, -c, 0.6, 0.8), (q, -c, 1.0, 0.0), (q, -THICK, 1.0, 0.0)] { v.push(corner(at.0 + Vec3::Z * z, at.1 * s + Vec3::Z * u, 1)); } }
    for i in 0..n { for j in [0, 2] { let (u, w) = (from + i * 4 + j, from + (i + 1) % n * 4 + j); tri.extend([[u, u + 1, w + 1], [u, w + 1, w]]); } }
    let edge = EdgeLine { pts: a.iter().chain(&a[..1]).map(|p| p.0).collect(), sharp: true, faces: [0, 1] };
    Mesh::new(v, tri, 2, vec![edge])
}
/// A line every 10 mm, and those every 50 mm.
fn grid(p: &Printer) -> [Mesh; 2] {
    let [w, d, _] = p.plate;
    let (mut thin, mut bold) = (vec![], vec![]);
    let mut line = |a: [f64; 2], b: [f64; 2], strong: bool| if strong { &mut bold } else { &mut thin }.push(EdgeLine { pts: vec![Vec3::new(a[0], a[1], 0.02), Vec3::new(b[0], b[1], 0.02)], sharp: true, faces: [0, 0] });
    let at = |long: f64| { let n = (long / 10.0 + 1e-6).floor() as u32; (0..=n).map(|i| (f64::from(i) * 10.0, i % 5 == 0)).chain((long - f64::from(n) * 10.0 > 0.01).then_some((long, true))).collect::<Vec<_>>() };
    for (x, s) in at(w) { line([x, 0.0], [x, d], s); }
    for (y, s) in at(d) { line([0.0, y], [w, y], s); }
    [Mesh::bare(vec![], vec![], 1, thin), Mesh::bare(vec![], vec![], 1, bold)]
}
/// The plate of a printer with its lines. Only the plate itself can be touched, so that the view turns around it.
pub fn plate(p: &Printer, q: &Inks) -> Vec<Item> {
    let slab = Arc::new(plank([-RIM, -LIP], [p.plate[0] + RIM, p.plate[1] + RIM]));
    let mut l = vec![Item { shadow: true, ghost: false, show_edges: true, edge_alpha: 0.35, ..looks(slab, q.plate, 0.1, 0.62) }];
    for (m, a) in grid(p).into_iter().zip([0.16, 0.42]) { l.push(Item { ink: Some([q.ink.0[0], q.ink.0[1], q.ink.0[2], 1.0]), width: 1.0, edge_alpha: a, show_edges: true, ..looks(Arc::new(m), q.ink, 0.0, 1.0) }); }
    l
}
/// Drafting letters that lie on the plate. `end`: they end at `x`.
fn words(out: &mut Vec<[f32; 7]>, s: &str, x: f64, y: f64, high: f64, end: bool, c: Color) {
    let (rows, wide) = crate::letter::all().lines(s);
    let (k, w) = (high / 10.0, high * 0.055);
    let x = if end { x - f64::from(wide) * k } else { x };
    for l in rows { for e in l.windows(2) {
        let [a, b] = [e[0], e[1]].map(|p| (x + f64::from(p[0]) * k, y + (10.0 - f64::from(p[1])) * k));
        let long = (b.0 - a.0).hypot(b.1 - a.1).max(1e-9);
        let d = ((b.0 - a.0) / long * w, (b.1 - a.1) / long * w);
        let q = [(a.0 - d.0 * 0.6 + d.1, a.1 - d.1 * 0.6 - d.0), (b.0 + d.0 * 0.6 + d.1, b.1 + d.1 * 0.6 - d.0), (b.0 + d.0 * 0.6 - d.1, b.1 + d.1 * 0.6 + d.0), (a.0 - d.0 * 0.6 - d.1, a.1 - d.1 * 0.6 + d.0)];
        for i in [0, 1, 2, 0, 2, 3] { out.push([q[i].0 as f32, q[i].1 as f32, 0.03, c.0[0], c.0[1], c.0[2], c.0[3]]); }
    } }
}
/// The name of the printer, its size, and a number at every 50 mm.
pub fn names(p: &Printer, q: &Inks) -> Tris {
    let mut v = vec![];
    let [w, d, h] = p.plate;
    let n = |v: f64| crate::kit::fmt(v, 0);
    words(&mut v, p.name, 1.0, -10.2, 6.4, false, q.ink.fade(0.85));
    words(&mut v, &app_ui::tongue::shown(&say!("{} × {}, {} high", n(w), n(d), n(h))), w - 1.0, -10.2, 4.6, true, q.ink.fade(0.6));
    for i in 1..((w - 4.0) / 50.0).ceil() as u32 { let x = f64::from(i) * 50.0; words(&mut v, &n(x), x + 1.4, 1.6, 3.6, false, q.ink.fade(0.5)); }
    for i in 1..((d - 4.0) / 50.0).ceil() as u32 { let y = f64::from(i) * 50.0; words(&mut v, &n(y), 1.6, y + 1.4, 3.6, false, q.ink.fade(0.5)); }
    Tris { v, top: false }
}
/// All of the plate.
pub fn room(p: &Printer) -> Aabb3 { Aabb3 { min: Vec3::new(-RIM, -LIP, -THICK), max: Vec3::new(p.plate[0] + RIM, p.plate[1] + RIM, 0.0) } }

/// A brass nozzle: a cone, a hexagon's room and the thread above it. Its tip is at 0.
pub fn nozzle() -> Mesh {
    let prof = [(0.36, 0.0, 0.0, -1.0), (0.36, 0.0, 0.8, -0.6), (2.5, 2.7, 0.8, -0.6), (2.5, 2.7, 0.0, -1.0), (3.9, 2.7, 0.0, -1.0), (3.9, 2.7, 1.0, 0.0), (3.9, 6.0, 1.0, 0.0), (3.9, 6.0, 0.0, 1.0), (3.0, 6.0, 0.0, 1.0), (3.0, 6.0, 1.0, 0.0), (3.0, 12.5, 1.0, 0.0), (3.0, 12.5, 0.0, 1.0), (0.0, 12.5, 0.0, 1.0)];
    let (n, m) = (24u32, prof.len() as u32);
    let (mut v, mut tri) = (vec![], vec![]);
    for i in 0..=n { let (s, c) = (f64::from(i) / f64::from(n) * TAU).sin_cos(); for p in prof { v.push(corner(Vec3::new(c * p.0, s * p.0, p.1), Vec3::new(c * p.2, s * p.2, p.3), 0)); } }
    for i in 0..n { for j in 0..m - 1 { let (a, b) = (i * m + j, (i + 1) * m + j); tri.extend([[a, b, b + 1], [a, b + 1, a + 1]]); } }
    Mesh::bare(v, tri, 1, vec![])
}

/// Curtains from the rim of everything that leans out too far down to the plate: where support will stand. `lean` in degrees from upright.
pub fn props(points: &[Vec3], tri: &[[u32; 3]], lean: f64) -> Option<Mesh> {
    let least = -lean.to_radians().sin() - 1e-6;
    let mut rim: std::collections::HashSet<(u32, u32)> = std::collections::HashSet::new();
    for t in tri {
        let [a, b, c] = t.map(|i| points[i as usize]);
        let n = (b - a).cross(c - a);
        if n.norm() < 1e-12 || n.z / n.norm() > least || (a.z + b.z + c.z) / 3.0 < 0.6 { continue; }
        for (p, q) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] { if !rim.remove(&(q, p)) { rim.insert((p, q)); } }
    }
    let (mut v, mut out) = (vec![], vec![]);
    let mut rim: Vec<(u32, u32)> = rim.into_iter().collect();
    rim.sort_unstable();
    for (p, q) in rim {
        let (a, b) = (points[p as usize], points[q as usize]);
        let d = Vec3::new(b.x - a.x, b.y - a.y, 0.0);
        let Some(d) = d.normalized() else { continue };
        let (n, i) = (Vec3::new(-d.y, d.x, 0.0), v.len() as u32);
        for (s, z) in [(a, a.z - 0.15), (b, b.z - 0.15), (b, 0.02), (a, 0.02)] { v.push(corner(Vec3::new(s.x, s.y, z), n, 0)); }
        out.extend([[i, i + 1, i + 2], [i, i + 2, i + 3]]);
    }
    (!out.is_empty()).then(|| Mesh::bare(v, out, 1, vec![]))
}

/// One strand as a round rod, a little thicker than it is and at least so thick, so that it shows among the others.
pub fn rod(r: &app_print::Run, z: f64, least: f64) -> Mesh {
    const N: u32 = 6;
    let n = r.p.len();
    let (wide, high) = ((0.58 * r.w).max(least / 2.0), (0.66 * r.h).max(least / 2.0));
    let p = |i: usize| Vec3::new(f64::from(r.p[i][0]), f64::from(r.p[i][1]), z);
    let (mut v, mut tri) = (vec![], vec![]);
    let all = if r.closed { n + 1 } else { n };
    for i in 0..all {
        let k = i % n;
        let (a, b) = if r.closed { ((k + n - 1) % n, (k + 1) % n) } else { (k.saturating_sub(1), (k + 1).min(n - 1)) };
        let (u, w) = ((p(k) - p(a)).normalized(), (p(b) - p(k)).normalized());
        let (u, w) = (u.or(w).unwrap_or(Vec3::X), w.or(u).unwrap_or(Vec3::X));
        let d = (u + w).normalized().unwrap_or(Vec3::new(-u.y, u.x, 0.0));
        let side = Vec3::new(d.y, -d.x, 0.0);
        let k2 = (1.0 / d.dot(u).abs().max(0.4)).min(1.6);
        for j in 0..=N { let (s, c) = (f64::from(j) / f64::from(N) * TAU + PI).sin_cos(); v.push(corner(p(k) + side * (c * wide * k2) + Vec3::Z * (s * high), side * c + Vec3::Z * s, 0)); }
    }
    for i in 0..(all as u32).saturating_sub(1) { for j in 0..N { let (a, b) = (i * (N + 1) + j, (i + 1) * (N + 1) + j); tri.extend([[a, a + 1, b + 1], [a, b + 1, b]]); } }
    Mesh::bare(v, tri, 1, vec![])
}
