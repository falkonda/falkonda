//! The page that shows a sheet flat: the blank that is cut before anything is bent, with its bend lines, the table of bends, and what a
//! press or a laser would trip over. The sheet lies on the ground and can be folded up again with a slider.
use ecad_say::{Said, say, word};
use crate::app::App;
use crate::kit::*;
use crate::num::{Info, N, doc};
use crate::work::{Laid, Work, coat, vec};
use crate::worker::Shown;
use app_doc::app_sketch::{Piece, Point2};
use app_doc::names::Body as Name;
use app_doc::metal::{Flange, Fold, Hem};
use app_doc::steps::*;
use app_doc::tables::material;
use app_doc::{At, Edge, Face};
use app_engine::Fault;
use app_doc::metal::{Brake, Chart, Gives, Sample};
use app_engine::metal::{Bit, Blank, Care, Metal, Trouble, k_from, tightest, unfold};
use app_engine::press::{self, PUNCHES, Plan, Pose, Stroke};
use app_paper::{Outline as Cuts, Trace};
use app_stage::cam::FLAT;
use app_stage::{EdgeLine, Item, Mesh, Surface, fill, mesh::corner};
use app_ui::el::{Phase, Raw};
use app_ui::geom::Pt;
use kern_math::{Frame, Vec2, Vec3};
use kern_occt::show::Sits;
use kern_script::kernel::{Bend as Joint, EdgeKind};
use std::f64::consts::FRAC_PI_2;
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::{Arc, mpsc::{Receiver, RecvTimeoutError, TryRecvError, channel}};

pub struct Page {
    pub work: u32,
    pub body: Name,
    /// The face that stays where it is, if somebody chose one.
    pub stays: Option<Face>,
    /// The next click chooses that face.
    pub hand: bool,
    pub pick: Option<usize>, pub hot: Option<usize>,
    /// The K factor of a body that no sheet step made, and the test strip with which it can be found.
    k: f64, pub strip: Option<Strip>,
    of: Option<(u64, Option<Face>, Metal)>,
    pub blank: Option<Result<Arc<Blank>, Fault>>, pub cares: Vec<Care>,
    net: Option<Arc<Net>>, pub frame: Option<Frame>,
    /// How far it is bent: 0 lies flat, 1 is the part.
    pub fold: f64, run: Option<(f64, f64, f64)>, drawn: Option<f64>,
    was: app_stage::Cam, turned: bool,
    /// The same sheet with every bend by itself, and the strokes that make the part, once they are found.
    split: Option<Arc<Blank>>, plan: Option<Arc<Plan>>, waits: Option<Receiver<Plan>>, brake: Option<Brake>,
    /// The stroke that is shown in the press, and whether the next ones follow by themselves.
    pub stroke: Option<usize>, pub plays: bool,
}
impl Page {
    fn sheet(&self) -> Option<&Arc<Blank>> { if let Some(Ok(b)) = &self.blank { Some(b) } else { None } }
    /// The bend under the pointer.
    pub fn hot_bend(&self) -> Option<usize> { self.sheet()?.zones.get(self.hot?)?.bend }
    /// Where it is going to: 0 flat, 1 bent.
    pub fn goal(&self) -> Option<f64> { self.run.map(|r| r.1) }
    pub fn plan(&self) -> Option<&Plan> { self.plan.as_deref() }
    /// It is still looked for.
    pub fn plans(&self) -> bool { self.waits.is_some() }
    /// The bends that are made before a stroke.
    fn before(&self, i: usize) -> Vec<usize> { self.plan().map_or(vec![], |p| p.strokes[..i].iter().flat_map(|s| s.parts.iter().copied()).collect()) }
    pub fn on_bend(&self) -> bool { self.hot_bend().is_some() }
}
/// A trial piece: how long it was, its two outside sizes after a bend of 90 degrees.
#[derive(Clone, Copy, Debug)]
pub struct Strip { pub flat: f64, pub a: f64, pub b: f64 }
/// So long it takes to fold it up or to lay it flat.
const TAKES: f64 = 900.0;

// ---- the sheet as triangles ----

/// The flat sheet cut into triangles that can bend: narrow strips across every bend.
struct Net { /** What is pressed into it: places with their height and the way out of the metal there. */ skin: Vec<(u32, Point2, f64, Vec3)>, skin_tri: Vec<[u32; 3]>, v: Vec<(u32, Point2)>, tri: Vec<[u32; 3]>, /** Pieces of the border: the zone, both ends, and the way out at each. */ rim: Vec<(u32, [Point2; 2], [Vec2; 2])>, lines: Vec<(u32, Vec<Point2>, bool)> }

/// What is left of a polygon on one side of a line.
fn side(p: &[Point2], o: Point2, n: Vec2) -> Vec<Point2> {
    let mut out = Vec::with_capacity(p.len() + 1);
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (x, y) = ((a - o).dot(n), (b - o).dot(n));
        if x >= 0.0 { out.push(a); }
        if (x > 0.0 && y < 0.0) || (x < 0.0 && y > 0.0) { out.push(a + (b - a) * (x / (x - y))); }
    }
    out
}
/// Where a line is cut so that it can bend: the parts of the way from `a` to `b`.
fn cuts(a: Point2, b: Point2, o: Point2, d: Vec2, long: f64, n: usize) -> Vec<Point2> {
    let (x, y) = ((a - o).dot(d), (b - o).dot(d));
    let mut k: Vec<f64> = if (y - x).abs() < 1e-9 { vec![] } else { (0..=n).map(|i| (long * i as f64 / n as f64 - x) / (y - x)).filter(|t| *t > 1e-6 && *t < 1.0 - 1e-6).collect() };
    k.sort_by(f64::total_cmp);
    std::iter::once(a).chain(k.into_iter().map(|t| a + (b - a) * t)).chain([b]).collect()
}
/// The middle of a closed line and how wide it is.
fn mid_of(p: &[Point2]) -> (Point2, Vec2) { let (lo, hi) = p.iter().fold((p[0], p[0]), |a, q| (a.0.min(*q), a.1.max(*q))); ((lo + hi) * 0.5, hi - lo) }
fn net(b: &Blank) -> Net {
    let mut out = Net { skin: vec![], skin_tri: vec![], v: vec![], tri: vec![], rim: vec![], lines: vec![] };
    for q in &b.forms { let from = out.skin.len() as u32; out.skin.extend(q.skin.iter().map(|(p, h, w)| (q.zone as u32, *p, *h, *w))); out.skin_tri.extend(q.tri.iter().map(|t| t.map(|i| i + from))); }
    let strips = |i: usize| { let z = &b.zones[i]; let (o, d, th) = z.across(); let l = b.long(z); (o, d, l, if l > 0.0 { (th.abs() / 0.12).ceil().max(1.0) as usize } else { 1 }) };
    // the lines where bends begin and end: only there two zones touch
    let seams: Vec<(Point2, Vec2)> = (0..b.zones.len()).flat_map(|i| { let (o, d, l, _) = strips(i); if l > 0.0 { vec![(o, d), (o + d * l, d)] } else { vec![] } }).collect();
    for (i, z) in b.zones.iter().enumerate() {
        let (o, d, long, n) = strips(i);
        for t in fill::triangles(&z.rings[0], &z.rings[1..]) {
            for k in 0..n {
                let mut p = t.to_vec();
                if n > 1 {
                    if k > 0 { p = side(&p, o + d * (long * k as f64 / n as f64), d); }
                    if k + 1 < n && p.len() > 2 { p = side(&p, o + d * (long * (k + 1) as f64 / n as f64), -d); }
                }
                if p.len() < 3 { continue; }
                let from = out.v.len() as u32;
                out.v.extend(p.iter().map(|q| (i as u32, *q)));
                // all run the same way round
                let up = app_engine::metal::area(&p) > 0.0;
                out.tri.extend((1..p.len() as u32 - 1).map(|j| if up { [from, from + j, from + j + 1] } else { [from, from + j + 1, from + j] }));
            }
        }
        for (r, ring) in z.rings.iter().enumerate() {
            // around a form the metal goes on
            let form = r > 0 && b.forms.iter().any(|q| q.zone == i && { let (m, s) = mid_of(ring); m.dist(q.mid()) < 0.05 && (s - q.size()).norm() < 0.2 });
            // where only a part of a side goes on in the next zone, it is cut there
            let ring: Vec<Point2> = (0..ring.len()).flat_map(|k| {
                let (p, q) = (ring[k], ring[(k + 1) % ring.len()]);
                let e = q - p;
                let l = e.norm2();
                let mut s: Vec<f64> = if l > 0.0 && seams.iter().any(|(o, d)| ((p - *o).dot(*d)).abs() < 1e-5 && ((q - *o).dot(*d)).abs() < 1e-5) {
                    b.zones.iter().enumerate().filter(|(k, _)| *k != i).flat_map(|(_, w)| w.rings.iter().flatten()).filter_map(|c| { let s = (*c - p).dot(e) / l; (s > 1e-6 && s < 1.0 - 1e-6 && (p + e * s).dist(*c) < 1e-5).then_some(s) }).collect()
                } else { vec![] };
                s.sort_by(f64::total_cmp);
                s.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
                std::iter::once(p).chain(s.into_iter().map(move |s| p + e * s)).collect::<Vec<_>>()
            }).collect();
            let ring = &ring;
            let m = ring.len();
            let turns = (app_engine::metal::area(ring) > 0.0) == (r == 0);
            let at = |j: usize| if turns { ring[j % m] } else { ring[(2 * m - j) % m] };
            // a piece is no border if the next zone goes on there
            let inner = |p: Point2, q: Point2| -> bool {
                if !seams.iter().any(|(o, d)| ((p - *o).dot(*d)).abs() < 1e-5 && ((q - *o).dot(*d)).abs() < 1e-5) { return false; }
                let c = (p + q) * 0.5;
                b.zones.iter().enumerate().filter(|(k, _)| *k != i).any(|(_, w)| w.rings.iter().any(|r| (0..r.len()).any(|k| { let (x, y) = (r[k], r[(k + 1) % r.len()]); let e = y - x; let l = e.norm2(); l > 0.0 && { let s = (c - x).dot(e) / l; (0.0..=1.0).contains(&s) && (x + e * s).dist(c) < 1e-5 } })))
            };
            let way: Vec<Vec2> = (0..m).map(|j| (at(j + 1) - at(j)).normalized().unwrap_or(Vec2::ZERO)).collect();
            let soft = |j: usize| way[j % m].dot(way[(j + 1) % m]) > 0.9;
            let out_of = |w: Vec2| Vec2::new(w.y, -w.x);
            let mut run: Vec<Point2> = vec![];
            for j in 0..m {
                let (p, q) = (at(j), at(j + 1));
                let line = cuts(p, q, o, d, long, n);
                if inner(p, q) { if run.len() > 1 { out.lines.push((i as u32, std::mem::take(&mut run), true)); } run.clear(); if z.bend.is_some() { out.lines.push((i as u32, line, false)); } continue; }
                // round borders shine as one face
                let (a, c) = (if soft(j + m - 1) { (way[(j + m - 1) % m] + way[j]).normalized().unwrap_or(way[j]) } else { way[j] }, if soft(j) { (way[j] + way[(j + 1) % m]).normalized().unwrap_or(way[j]) } else { way[j] });
                let l = p.dist(q).max(1e-12);
                if !form { for w in line.windows(2) { let at = |x: Point2| out_of((a + (c - a) * (x.dist(p) / l)).normalized().unwrap_or(way[j])); out.rim.push((i as u32, [w[0], w[1]], [at(w[0]), at(w[1])])); } }
                if run.is_empty() { run.push(p); }
                run.extend(&line[1..]);
                if !soft(j) { out.lines.push((i as u32, std::mem::replace(&mut run, vec![q]), true)); }
            }
            if run.len() > 1 { out.lines.push((i as u32, run, true)); }
        }
    }
    out
}
/// The sheet with every bend at `how` much of what it is in the end, seen from the ground it lies on. Every zone is a face of its own.
fn body_of(b: &Blank, n: &Net, how: &dyn Fn(usize) -> f64, home: &Frame) -> Mesh {
    let s = b.stands(how);
    let t = b.metal.t;
    let put = |z: u32, p: Point2, h: f64| home.to_local(b.place(z as usize, &s[z as usize], how, p, h));
    let mut v = Vec::with_capacity(n.v.len() * 2 + n.rim.len() * 4);
    for (z, p) in &n.v { v.push(corner(put(*z, *p, 0.0), home.dir_to_local(b.normal(*z as usize, &s[*z as usize], how, *p)), *z)); }
    for (z, p) in &n.v { v.push(corner(put(*z, *p, -t), -home.dir_to_local(b.normal(*z as usize, &s[*z as usize], how, *p)), *z)); }
    let k = n.v.len() as u32;
    let mut tri = n.tri.clone();
    tri.extend(n.tri.iter().map(|q| [q[0] + k, q[2] + k, q[1] + k]));
    for (z, p, w) in &n.rim {
        let from = v.len() as u32;
        for (h, i) in [(0.0, 0), (0.0, 1), (-t, 1), (-t, 0)] { v.push(corner(put(*z, p[i], h), home.dir_to_local(b.way(*z as usize, &s[*z as usize], how, p[i], w[i])), *z)); }
        tri.extend([[from, from + 2, from + 1], [from, from + 3, from + 2]]);
    }
    let from = v.len() as u32;
    for (z, p, h, w) in &n.skin {
        let (i, flat) = (*z as usize, Vec2::new(w.x, w.y));
        let out = b.way(i, &s[i], how, *p, flat) + b.normal(i, &s[i], how, *p) * w.z;
        v.push(corner(put(*z, *p, *h), home.dir_to_local(out), *z));
    }
    tri.extend(n.skin_tri.iter().map(|t| t.map(|i| i + from)));
    let mut edges = vec![];
    for (z, l, sharp) in &n.lines {
        for h in [0.0, -t] { edges.push(EdgeLine { pts: l.iter().map(|p| put(*z, *p, h)).collect(), sharp: *sharp, faces: [*z, *z] }); }
        if *sharp { edges.push(EdgeLine { pts: vec![put(*z, l[0], 0.0), put(*z, l[0], -t)], sharp: true, faces: [*z, *z] }); }
    }
    Mesh::new(v, tri, b.zones.len(), edges)
}
/// A bar with the same outline all along, in pieces. What of it is not asked for goes on out of the picture.
fn bar_of(line: &[Point2], pieces: &[(f64, f64)]) -> Mesh {
    let (mut v, mut tri, mut edges) = (vec![], vec![], vec![]);
    let turns = app_engine::metal::area(line) > 0.0;
    let line: Vec<Point2> = if turns { line.to_vec() } else { line.iter().rev().copied().collect() };
    let at = |x: f64, p: Point2| Vec3::new(x, p.x, p.y);
    for (a, b) in pieces {
        for t in fill::triangles(&line, &[]) { let up = app_engine::metal::area(&t) > 0.0; for (x, way) in [(*b, true), (*a, false)] { let from = v.len() as u32; v.extend(t.iter().map(|p| corner(at(x, *p), Vec3::X * if way { 1.0 } else { -1.0 }, 0))); tri.push(if way == up { [from, from + 1, from + 2] } else { [from, from + 2, from + 1] }); } }
        for i in 0..line.len() {
            let (p, q) = (line[i], line[(i + 1) % line.len()]);
            let w = (q - p).normalized().unwrap_or(Vec2::ZERO);
            let from = v.len() as u32;
            for (x, p) in [(*a, p), (*b, p), (*b, q), (*a, q)] { v.push(corner(at(x, p), Vec3::new(0.0, w.y, -w.x), 0)); }
            tri.extend([[from, from + 2, from + 1], [from, from + 3, from + 2]]);
            edges.push(EdgeLine { pts: vec![at(*a, p), at(*b, p)], sharp: true, faces: [0, 0] });
            for x in [*a, *b] { edges.push(EdgeLine { pts: vec![at(x, p), at(x, q)], sharp: true, faces: [0, 0] }); }
        }
    }
    Mesh::new(v, tri, 1, edges)
}
/// The upper and the lower tool for a stroke, where they stand then.
fn tools_of(b: &Blank, s: &Stroke, p: &Pose) -> [Mesh; 2] {
    let along = if p.x.cross(p.y).dot(p.z) > 0.0 { 1.0 } else { -1.0 };
    let pieces: Vec<(f64, f64)> = s.pieces.iter().map(|q| if along > 0.0 { *q } else { (-q.1, -q.0) }).collect();
    let (lo, hi) = pieces.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, q| (a.0.min(q.0), a.1.max(q.1)));
    let (v, t) = (0.5 * s.die, b.metal.t);
    let deep = v.max(0.5 * s.die) + t;
    let under = [(-v - 7.0, 0.0), (-v, 0.0), (0.0, -deep), (v, 0.0), (v + 7.0, 0.0), (v + 7.0, -deep - 12.0), (-v - 7.0, -deep - 12.0)].map(|q| Vec2::new(q.0, q.1 + p.low));
    [bar_of(&PUNCHES[s.punch].outline(s.back), &pieces), bar_of(&under, &[(lo - 5.0, hi + 5.0)])]
}
/// The press as the ground: its tip at the middle, x along the bend, z up.
fn frame_of(p: &Pose) -> Option<Frame> { Frame::new(p.o, p.z, if p.x.cross(p.y).dot(p.z) > 0.0 { p.x } else { -p.x }) }

// ---- files ----

/// The borders as a cutter goes along them, and the bend lines.
pub fn cuts_of(b: &Blank) -> Cuts {
    // on paper down is up
    let f = |p: Point2| Vec2::new(p.x, -p.y);
    let ring = |r: &Vec<Bit>| r.iter().map(|q| match q {
        Bit::One(Piece::Line { a, b }) => Trace::Line { a: f(*a), b: f(*b) },
        Bit::One(p @ Piece::Arc { a, c, r, .. }) => Trace::Arc { c: f(*c), r: *r, from: -(a.y - c.y).atan2(a.x - c.x), sweep: -p.sweep() },
        q => Trace::Run(q.points(5e-4).into_iter().map(f).collect()),
    }).collect::<Vec<_>>();
    let forms = b.forms.iter().map(|q| (q.layer().to_string(), ring(&q.ring))).collect();
    Cuts { forms, outside: b.rings[..1].iter().map(ring).collect(), holes: b.rings[1..].iter().map(ring).collect(), bends: b.bends.iter().flat_map(|q| q.at.iter().map(|l| (f(l.0), f(l.1), q.up))).collect() }
}
/// Numbers of bends as people count them.
pub fn numbers(l: &[usize]) -> String { l.iter().map(|i| (i + 1).to_string()).collect::<Vec<_>>().join(", ") }
pub fn way(up: bool) -> Said { if up { say!("Up") } else { say!("Down") } }
/// The table of bends for the one at the press.
fn table(b: &Blank, plan: &Plan) -> String {
    let mut s = String::from(ecad_say::code("Bend,Direction,Angle,Radius inside,Length,Allowance,Deduction,From x,From y,To x,To y,Stroke,Upper tool,Opening of the lower tool,Stop,In the way\r\n"));
    for (i, q) in b.bends.iter().enumerate() {
        let (Some(p), Some(l)) = (q.at.first(), q.at.last()) else { continue };
        let n = |v: f64| fmt(v, 3).replace('−', "-").replace('\u{2009}', "");
        // a bend that lies in several pieces may need several strokes
        let all: Vec<usize> = (0..plan.strokes.len()).filter(|k| plan.strokes[*k].bends.contains(&i)).collect();
        let of = all.first().map(|k| &plan.strokes[*k]);
        let join = |f: &dyn Fn(usize) -> String| all.iter().map(|k| f(*k)).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" + ").replace(',', ";");
        let _ = write!(s, "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\r\n", i + 1, way(q.up).english(), n(q.th.to_degrees()), n(q.r), n(q.long()), n(q.takes), n(q.less), n(p.0.x), n(p.0.y), n(l.1.x), n(l.1.y), join(&|k| (k + 1).to_string()), of.map_or("", |s| PUNCHES[s.punch].name), of.map_or(String::new(), |s| n(s.die)), join(&|k| plan.strokes[k].stop.map_or(String::new(), |v| n(v))), join(&|k| plan.say(k).map_or(String::new(), |s| s.english().into())));
    }
    s
}
fn grams_of(w: &Work, body: Name, b: &Blank) -> f64 { material(w.part.material_of(body)).grams(b.area * b.metal.t) }
/// Everything about the flat sheet in words, for a run without a window.
pub fn report(a: &App) -> Result<String, Said> {
    let (p, w) = (a.laid().ok_or(ecad_say::code("the flat pattern is not open"))?, a.work().ok_or(ecad_say::code("no part is open"))?);
    let b = match &p.blank { Some(Ok(b)) => b, Some(Err(f)) => return Err(f.why.clone()), None => return Err(ecad_say::code("it is not ready").into()) };
    let mut s = ecad_say::plain!("{}: {} × {} × {} mm, {} cut length, {}, K factor {}\n", w.body_name(p.body).english(), fmt(b.size.x, 3), fmt(b.size.y, 3), fmt(b.metal.t, 3), format_args!("{} mm", fmt(b.cut(), 1)), a.flat_weight().map_or(Said::same("no material yet"), grams).english(), fmt(b.metal.k, 3));
    for (i, q) in b.bends.iter().enumerate() { let _ = writeln!(s, "  {}: {} {}°, R{}, {} mm long, takes {} mm, deduction {} mm", i + 1, way(q.up).english(), fmt(q.th.to_degrees(), 2), fmt(q.r, 3), fmt(q.long(), 2), fmt(q.takes, 3), fmt(q.less, 3)); }
    for q in &b.forms { let m = q.mid(); let _ = writeln!(s, "  {} {}, {} high, at {}, {}", q.press.name(), way(q.up).inside().english(), fmt(q.tall, 2), fmt(m.x, 2), fmt(m.y, 2)); }
    if let Some(c) = &p.of.as_ref().and_then(|o| o.2.chart.clone()) { let _ = writeln!(s, "  Bend table: {}", c.name); }
    let plan = a.flat_plan_now();
    for (i, q) in plan.strokes.iter().enumerate() { let _ = writeln!(s, "  Stroke {}: bend {}{}, {}{}, opening {} mm{}{}", i + 1, numbers(&q.bends), if q.over && i > 0 { ", turned over" } else { "" }, PUNCHES[q.punch].name.to_lowercase(), if q.windows.is_empty() { String::new() } else { format!(" with {}", say!("{n} window|{n} windows", n = q.windows.len()).english()) }, fmt(q.die, 1), q.stop.map_or(String::new(), |v| format!(", stop at {} mm", fmt(v, 2))), plan.say(i).map_or(String::new(), |w| format!("\n  ! {}", w.english()))); }
    for c in &p.cares { let _ = writeln!(s, "  ! {}", c.say().english()); }
    Ok(s.trim_end().into())
}

/// What stands in a table for a bend with this K factor.
fn value_of(c: &Chart, r: f64, angle: f64, k: f64) -> f64 {
    let th = angle.to_radians();
    let takes = th * (r + k * c.t);
    let v = match c.gives { Gives::K => k, Gives::Allowance => takes, Gives::Deduction => 2.0 * (th / 2.0).tan().clamp(0.0, 1.0) * (r + c.t) - takes };
    (v * 1000.0).round() / 1000.0
}
/// The names of faces as numbers of the body that stands there.
fn named(w: &Work, faces: &[Face]) -> Vec<(Face, usize)> { w.part.brake.order.iter().filter_map(|f| Some((*f, faces.iter().position(|g| g == f && vec(g.near).dist(vec(f.near)) < 0.5).or_else(|| faces.iter().position(|g| g == f))?))).collect() }
fn planned(b: &Blank, brake: &Brake, faces: &[(Face, usize)]) -> Plan {
    let only = press::punch(&brake.punch);
    if faces.is_empty() { return press::order(b, only); }
    press::follow(b, &faces.iter().map(|f| f.1).collect::<Vec<_>>(), only)
}

// ---- what sheets know ----

impl Work {
    /// Whether the part is made of sheet metal.
    pub fn metal(&self) -> bool { self.part.steps.iter().any(|s| matches!(s.does, Does::Plate(_) | Does::Flange(_) | Does::Hem(_) | Does::Fold(_) | Does::Convert(_) | Does::Stamp(_) | Does::Morph(_))) }
    /// What holds for a body that is a sheet, as far as somebody said so.
    pub fn metal_of(&self, b: Name) -> Option<Metal> { self.built.as_ref()?.metals.get(&b).cloned() }
    /// The step that says how thick a sheet is and how it bends.
    pub fn rule_of(&self, b: Name) -> Option<u32> { let by = self.metal_of(b).map_or(0, |m| m.by); self.part.step(if by == 0 { b.step } else { by }).filter(|s| matches!(s.does, Does::Plate(_) | Does::Convert(_) | Does::Morph(_))).map(|s| s.id) }
    /// The edges of a face that a side can be folded up from. The narrow side of a sheet stands for its edge that is turned to the eye.
    pub fn sides(&self, f: &Face) -> Vec<Edge> { self.find_face(f).map_or(vec![], |(b, i)| self.sides_of(&self.shown[b], i)) }
    fn thick(&self, s: &Shown) -> Option<f64> { self.metal_of(s.solid.id).map(|m| m.t).or_else(|| Metal::guess(&s.solid.body)) }
    fn sides_of(&self, s: &Shown, i: usize) -> Vec<Edge> {
        let Some(t) = self.thick(s) else { return vec![] };
        let all = s.solid.body.edges().unwrap_or_default();
        let list: Vec<usize> = (0..all.len()).filter(|k| { let e = &all[*k]; e.faces.contains(&i) && matches!(e.kind, EdgeKind::Line { .. }) && e.bend == Joint::Convex && !e.inner }).collect();
        let long: Vec<usize> = list.iter().copied().filter(|k| (all[*k].len - t).abs() > 1e-4).collect();
        let name = |k: usize| match app_engine::pick_edge(&s.solid, k) { Some(Pick::Edge(e)) => Some(e), _ => None };
        // the narrow side has two edges as long as the sheet is thick
        if list.len() - long.len() >= 2 {
            let eye = self.eye().at;
            let out = |k: usize| { let e = &all[k]; let o = e.faces[usize::from(e.faces[0] == i)]; s.seen.faces.get(o).map_or(Vec3::Z, |q| q.out).dot((eye - e.mid).normalized().unwrap_or(Vec3::Z)) };
            return long.into_iter().max_by(|a, b| out(*a).total_cmp(&out(*b))).and_then(name).into_iter().collect();
        }
        long.into_iter().filter_map(name).collect()
    }
    /// All sides of the largest flat face that looks to the eye, as it was before the step in hand.
    fn all_rims(&self) -> Vec<Edge> {
        let eye = self.eye().at;
        let flat = |f: &kern_occt::show::ShownFace| matches!(f.sits, Sits::Plane { .. }) && f.out.dot(eye - f.spot) > 0.0;
        let one = self.before.iter().filter(|s| self.thick(s).is_some()).flat_map(|s| s.seen.faces.iter().enumerate().filter(|(_, f)| flat(f)).map(move |(i, _)| (s, i, s.solid.body.faces().ok().and_then(|l| l.get(i).map(|f| f.area)).unwrap_or(0.0)))).max_by(|a, b| a.2.total_cmp(&b.2));
        one.map_or(vec![], |(s, i, _)| self.sides_of(s, i))
    }
}

// ---- the page ----

impl App {
    pub fn all_sides(&mut self) {
        let l = self.work().map_or(vec![], Work::all_rims);
        if l.is_empty() { self.tell(say!("There is no flat face of a sheet to be seen"), None); return; }
        self.alter_tool(|d| if let Does::Flange(Flange { edges, .. }) | Does::Hem(Hem { edges, .. }) = d { *edges = l; });
    }
    pub fn laid(&self) -> Option<&Page> { self.flat.as_ref().filter(|p| self.here == Some(p.work)) }
    pub fn open_flat(&mut self, body: Option<Name>) {
        if self.laid().is_some() { self.close_flat(); return; }
        self.leave_open();
        if self.tool().is_some() { self.leave_tool(true); }
        (self.menu, self.ring, self.find, self.sheet, self.export) = (None, None, None, None, None);
        self.dirty = true;
        if self.work().is_none() { self.tell(say!("Open a part first"), None); return; }
        if self.work().is_some_and(|w| w.asm.is_some()) { self.tell(say!("Open one of its parts first: this lays one part flat at a time"), None); return; }
        self.show_table(false);
        self.close_picture();
        self.close_paper();
        self.close_trial();
        self.close_make();
        self.close_flat();
        self.close_print();
        self.close_mill();
        self.close_nest();
        self.close_differ();
        let t = self.t;
        let Some(w) = self.work_mut() else { return };
        // the body that is picked, or the first sheet that shows
        let picked = body.or_else(|| w.one().and_then(|p| w.body_of(&p.what)));
        let shows = |b: &Name| !w.part.look(*b).hide;
        let Some(body) = picked.or_else(|| w.bodies().into_iter().find(|b| shows(b) && w.metal_of(*b).is_some())).or_else(|| w.bodies().into_iter().find(shows)) else { self.tell(say!("There is no sheet to lay flat yet"), None); return };
        w.film = None;
        w.cut.open = false;
        w.sel.clear();
        w.scene.mode = app_stage::Mode::Normal;
        w.paint(t, true);
        let was = w.scene.cam;
        self.flat = Some(Page { work: w.id, body, stays: None, hand: false, pick: None, hot: None, k: Metal::default().k, strip: None, of: None, blank: None, cares: vec![], net: None, frame: None, fold: 1.0, run: None, drawn: None, was, turned: false, split: None, plan: None, waits: None, brake: None, stroke: None, plays: false });
        self.right = true;
        self.sized();
        self.flat_tick();
        if self.flat.as_ref().is_some_and(|p| matches!(p.blank, Some(Ok(_)))) { self.flat_fold(0.0); }
    }
    pub fn close_flat(&mut self) {
        let Some(p) = self.flat.take() else { return };
        self.dirty = true;
        let t = self.t;
        if let Some(w) = self.works.iter_mut().find(|w| w.id == p.work) {
            w.sel.clear();
            w.dress(t);
            w.paint(t, true);
            if p.turned { (w.scene.cam, w.flight) = (p.was, None); }
            w.moved = true;
        }
    }
    /// Lets it go flat or up again.
    pub fn flat_fold(&mut self, to: f64) {
        let (now, calm) = (self.clock, self.calm());
        let Some(p) = &mut self.flat else { return };
        if p.stroke.take().is_some() { (p.drawn, p.plays) = (None, false); self.flat_tick(); }
        let Some(p) = &mut self.flat else { return };
        p.run = Some((p.fold, to, now));
        if calm { p.fold = to; p.run = None; }
        self.dirty = true;
        self.flat_view(to);
    }
    /// Shows a stroke: the sheet in the press, and how it is bent there.
    pub fn flat_stroke(&mut self, i: Option<usize>) {
        let (now, calm) = (self.clock, self.calm());
        let Some(p) = &mut self.flat else { return };
        let i = i.filter(|i| p.plan().is_some_and(|q| *i < q.strokes.len()));
        if i.is_none() { let to = p.fold; self.flat_fold(if to > 0.5 { 1.0 } else { 0.0 }); return; }
        let fresh = p.stroke.is_none();
        (p.stroke, p.drawn, p.pick, p.hand) = (i, None, None, false);
        (p.fold, p.run) = if calm { (1.0, None) } else { (0.0, Some((0.0, 1.0, now + if fresh { 500.0 } else { 150.0 }))) };
        self.dirty = true;
        self.flat_tick();
        let ms = self.flight() * 1.6;
        let Some(w) = self.work_mut() else { return };
        if w.laid.is_none() { return; }
        // along the bend, so that one sees what comes near to the tools
        let cam = w.best(if fresh { -28f64 } else { w.scene.cam.yaw.to_degrees() }.to_radians(), if fresh { 16f64.to_radians() } else { w.scene.cam.pitch }, app_stage::cam::DEEP);
        w.fly(cam, now, ms);
    }
    /// One stroke after the other.
    pub fn flat_play(&mut self) { let on = self.flat.as_ref().is_some_and(|p| p.plays); if let Some(p) = &mut self.flat { p.plays = false; } if on { return; } self.flat_stroke(Some(0)); if !self.calm() && let Some(p) = &mut self.flat { p.plays = true; } }
    /// The strokes, worked out here and now if they are not there yet.
    pub fn flat_plan_now(&self) -> Arc<Plan> {
        let none = Arc::new(Plan::default());
        let (Some(p), Some(w)) = (self.laid(), self.work()) else { return none };
        if let Some(q) = &p.plan { return q.clone(); }
        let (Some(b), Some(s)) = (p.sheet(), w.shown.iter().find(|s| s.solid.id == p.body)) else { return none };
        Arc::new(planned(b, &w.part.brake, &named(w, &s.solid.faces)))
    }
    /// Makes a stroke earlier or later.
    pub fn flat_move(&mut self, i: usize, by: isize) {
        let (Some(p), Some(w)) = (self.laid(), self.work()) else { return };
        let (Some(plan), Some(s)) = (p.plan.clone(), w.shown.iter().find(|s| s.solid.id == p.body)) else { return };
        let Some(j) = i.checked_add_signed(by).filter(|j| *j < plan.strokes.len()) else { return };
        let mut all: Vec<Vec<Face>> = plan.strokes.iter().map(|q| q.faces.iter().filter_map(|f| s.solid.faces.get(*f).copied()).collect()).collect();
        all.swap(i, j);
        let order: Vec<Face> = all.into_iter().flatten().collect();
        let _ = self.edit(|p| { p.brake.order = order; Ok(()) });
        if let Some(p) = &mut self.flat && p.stroke == Some(i) { p.stroke = Some(j); }
        self.flat_tick();
    }
    /// Back to the order that is proposed, or only the tool is chosen.
    pub fn flat_propose(&mut self) { let _ = self.edit(|p| { p.brake.order.clear(); Ok(()) }); self.dirty = true; }
    pub fn flat_punch(&mut self, id: &'static str) { let _ = self.edit(|p| { p.brake.punch = id.into(); Ok(()) }); self.dirty = true; }
    /// Straight from above while it is flat, from the side while it stands.
    fn flat_view(&mut self, to: f64) {
        let (now, ms) = (self.clock, self.flight() * 1.6);
        let Some(w) = self.work_mut() else { return };
        if w.laid.is_none() { return; }
        let (yaw, pitch, fov) = if to < 0.5 { (-FRAC_PI_2, FRAC_PI_2, FLAT) } else { (-62f64.to_radians(), 34f64.to_radians(), app_stage::cam::DEEP) };
        let cam = w.best(yaw, pitch, fov);
        w.fly(cam, now, ms);
    }
    pub fn flat_slide(&mut self, to: f64) { if let Some(p) = &mut self.flat { p.plays = false; (p.fold, p.run) = (to.clamp(0.0, 1.0), None); } self.dirty = true; }
    /// Works it out again when the part, the face that stays or a number changed, and moves what is on its way. True while something moves.
    pub fn flat_tick(&mut self) -> bool {
        let (t, clock) = (self.t, self.clock);
        let Some(p) = self.flat.as_mut().filter(|p| self.here == Some(p.work)) else { return false };
        let Some(w) = self.works.iter_mut().find(|w| w.id == p.work) else { return false };
        let Some(i) = w.shown.iter().position(|s| s.solid.id == p.body) else {
            if w.have == w.no { self.close_flat(); self.tell(say!("The sheet is not there any more"), None); }
            return false;
        };
        let body = &w.shown[i].solid;
        let mut m = w.metal_of(p.body).unwrap_or_else(|| Metal { t: Metal::guess(&body.body).unwrap_or(0.0), ..Default::default() });
        if w.rule_of(p.body).is_none() { m.k = p.k; }
        if m.chart.is_none() { m.chart = Metal::chart_of(&w.part, p.body, m.t); }
        let of = (w.shown[i].seen.mesh.id, p.stays, m);
        if p.of.as_ref() != Some(&of) {
            let stays = p.stays.and_then(|f| w.find_face(&f)).filter(|q| q.0 == i).map(|q| q.1);
            let got = if of.2.t > 0.0 { unfold(&w.shown[i].solid.body, &of.2, stays) } else { Err(Fault::new(say!("This is not a sheet: nowhere are two flat faces behind each other"))) };
            p.cares = got.as_ref().map_or(vec![], |b| b.cares(tightest(material(w.part.material_of(p.body)).group)));
            (p.net, p.frame, p.split, p.plan, p.waits, p.brake) = (None, None, None, None, None, None);
            if let Ok(b) = &got {
                let [o, x, y, z] = b.home();
                p.net = Some(Arc::new(net(b)));
                p.split = Some(Arc::new(press::apart(b).0));
                p.frame = Frame::new(o + (x * b.size.x + y * b.size.y) * 0.5, z, x);
            } else if w.laid.is_some() { w.dress(t); w.paint(t, true); }
            p.pick = p.pick.filter(|i| got.as_ref().is_ok_and(|b| *i < b.bends.len()));
            (p.blank, p.of, p.drawn, p.hot) = (Some(got.map(Arc::new)), Some(of), None, None);
            self.dirty = true;
        }
        // the order of the bends is looked for beside everything else
        let mut fresh = false;
        if let Some(Ok(b)) = &p.blank && p.brake.as_ref() != Some(&w.part.brake) {
            let (b, brake, faces) = (b.clone(), w.part.brake.clone(), named(w, &w.shown[i].solid.faces));
            p.brake = Some(brake.clone());
            let (tx, rx) = channel();
            std::thread::spawn(move || { let _ = tx.send(planned(&b, &brake, &faces)); });
            p.waits = Some(rx);
            fresh = true;
        }
        if let Some(rx) = &p.waits {
            // most are found at once, and then nothing flickers
            match if fresh { rx.recv_timeout(std::time::Duration::from_millis(80)).map_err(|e| if e == RecvTimeoutError::Timeout { TryRecvError::Empty } else { TryRecvError::Disconnected }) } else { rx.try_recv() } {
                Ok(q) => { p.stroke = p.stroke.filter(|i| *i < q.strokes.len()); (p.plan, p.waits, p.drawn) = (Some(Arc::new(q)), None, p.drawn.filter(|_| p.stroke.is_none())); self.dirty = true; }
                Err(TryRecvError::Disconnected) => p.waits = None,
                Err(_) => {}
            }
        }
        let busy = if let Some((from, to, since)) = p.run {
            let k = ((clock - since) / TAKES).clamp(0.0, 1.0);
            let e = k * k * (3.0 - 2.0 * k);
            p.fold = from + (to - from) * e;
            if k >= 1.0 {
                p.run = None;
                if p.plays && let Some(i) = p.stroke { if p.plan().is_some_and(|q| i + 1 < q.strokes.len()) { (p.stroke, p.fold, p.drawn, p.run) = (Some(i + 1), 0.0, None, Some((0.0, 1.0, clock + 500.0))); } else { p.plays = false; } }
            }
            true
        } else { false };
        // in the press the ground is the tip of the upper tool
        let stands = p.stroke.and_then(|i| { let (b, s) = (p.split.as_ref()?, p.plan.as_ref()?.strokes.get(i)?); let q = press::pose(b, s, &p.before(i), p.fold)?; Some((i, q, frame_of(&q)?)) });
        if let (Some(Ok(b)), Some(n), Some(f)) = (&p.blank, &p.net, &p.frame) && (w.laid.is_none() || p.drawn != Some(p.fold)) {
            let first = w.laid.is_none();
            let (done, parts) = stands.as_ref().map_or((vec![], vec![]), |s| (p.before(s.0), p.plan.as_ref().map_or(vec![], |q| q.strokes[s.0].parts.clone())));
            let cut = p.split.clone().unwrap_or_else(|| b.clone());
            let at = |k: f64, f: &Frame| if stands.is_some() { body_of(&cut, n, &|j| if parts.contains(&j) { k } else if done.contains(&j) { 1.0 } else { 0.0 }, f) } else { body_of(b, n, &|_| k, f) };
            let f = stands.as_ref().map_or(f, |s| &s.2);
            let mesh = Arc::new(at(p.fold, f));
            // what has to fit into the view: the flat sheet, and all it reaches when it stands
            let reach = if first || p.drawn.is_none() { at(0.0, f).bounds.union(at(1.0, f).bounds) } else { w.laid.as_ref().map_or(mesh.bounds, |l| l.reach) };
            for i in &mut w.scene.items { i.visible = false; }
            let item = if let Some(l) = &w.laid { l.item } else { w.scene.items.push(Item { surface: coat(&w.part, p.body), ..Item::new(mesh.clone()) }); w.scene.items.len() - 1 };
            let q = &mut w.scene.items[item];
            q.set_mesh(mesh);
            q.visible = true;
            let tools = w.laid.as_ref().and_then(|l| l.tools);
            if let Some(k) = tools { for i in k { w.scene.items[i].visible = false; } }
            let tools = if let Some((i, q, _)) = &stands && let Some(s) = p.plan.as_ref().and_then(|p| p.strokes.get(*i)) {
                let made = tools_of(&cut, s, q).map(Arc::new);
                let steel = Surface { color: [0.42, 0.45, 0.5], metal: 0.6, rough: 0.45 };
                let k = tools.unwrap_or_else(|| made.each_ref().map(|m| { w.scene.items.push(Item { surface: steel, shadow: false, ..Item::new(m.clone()) }); w.scene.items.len() - 1 }));
                for (i, m) in k.iter().zip(made) { let q = &mut w.scene.items[*i]; q.set_mesh(m); q.visible = true; }
                Some(k)
            } else { tools };
            w.laid = Some(Laid { item, reach, tools });
            // the part was built again, and the view was made for that
            if first && p.turned && w.own_view { w.fit(true); }
            p.drawn = Some(p.fold);
            if !p.turned {
                // it goes to the ground, and the view with it, so that nothing jumps
                p.turned = true;
                let (z, at) = (f.dir_to_local(w.scene.cam.eye(1.0, 1.0, reach).z), f.to_local(w.scene.cam.t));
                (w.scene.cam.yaw, w.scene.cam.pitch, w.scene.cam.t) = (if z.x.hypot(z.y) < 1e-6 { -FRAC_PI_2 } else { z.y.atan2(z.x) }, z.z.clamp(-1.0, 1.0).asin(), at);
            }
            w.moved = true;
            self.flat_paint(true);
        }
        busy
    }
    /// The bend that is picked and the one under the pointer, or the face that would stay.
    fn flat_paint(&mut self, at_once: bool) {
        let t = self.t;
        let Some(p) = &self.flat else { return };
        let Some(Ok(b)) = &p.blank else { return };
        let mut c: Vec<(usize, [f32; 4])> = vec![];
        let mut put = |i: usize, k: app_ui::geom::Color, a: f32| c.push((i, [k.0[0], k.0[1], k.0[2], a]));
        // what is in the way of a stroke
        let hit: Vec<usize> = p.stroke.and_then(|i| p.plan()?.strokes.get(i)).map_or(vec![], |s| s.hits.iter().map(|h| h.1).collect());
        let bent: Vec<usize> = p.stroke.and_then(|i| p.plan()?.strokes.get(i)).map_or(vec![], |s| s.faces.clone());
        for (i, z) in b.zones.iter().enumerate() {
            if hit.contains(&z.face) { put(i, t.red, 0.6); continue; }
            if bent.contains(&z.face) { put(i, t.blue, 0.4); continue; }
            if p.stroke.is_some() { continue; }
            if p.hand { if p.hot == Some(i) { put(i, t.orange, 0.4); } else if z.face == b.base { put(i, t.orange, 0.2); } continue; }
            if z.bend.is_some() && z.bend == p.pick { put(i, t.blue, 0.5); } else if z.bend.is_some() && z.bend == p.hot.and_then(|h| b.zones.get(h)).and_then(|h| h.bend) { put(i, t.blue, 0.26); }
        }
        let id = p.work;
        if let Some(w) = self.works.iter_mut().find(|w| w.id == id) && let Some(l) = &w.laid { w.scene.items[l.item].faces.set(c.into_iter(), at_once); w.moved = true; }
    }
    fn flat_under(&self, at: Pt) -> Option<usize> {
        let w = self.work()?;
        let l = w.laid.as_ref()?;
        let (x, y) = w.local(at);
        w.scene.face(&w.eye(), x, y).filter(|h| h.item == l.item).map(|h| h.face as usize)
    }
    pub fn flat_on_stage(&mut self, r: &Raw) -> bool {
        if self.laid().is_none_or(|p| !matches!(p.blank, Some(Ok(_)))) { return false; }
        match r {
            Raw::Move(p, _) => {
                self.at = Some(*p);
                let hot = self.flat_under(*p);
                if let Some(p) = &mut self.flat && p.hot != hot { p.hot = hot; self.flat_paint(false); self.dirty = true; }
                true
            }
            Raw::Up(d) if d.phase != Phase::Stop && self.grab.is_some_and(|g| !g.moved && !g.tool) => {
                self.grab = None;
                if d.button != 0 { self.still = true; return true; }
                let hot = self.flat_under(d.at);
                let Some(p) = &self.flat else { return true };
                let Some(Ok(b)) = &p.blank else { return true };
                let zone = hot.and_then(|h| b.zones.get(h));
                if p.hand {
                    if let Some(z) = zone { if z.bend.is_some() { self.tell(say!("A bend cannot stay flat. Click a flat face"), None); } else { let i = z.face; self.flat_stays(i); } }
                } else { let bend = zone.and_then(|z| z.bend); self.flat_pick(bend); }
                true
            }
            _ => false,
        }
    }
    /// Shows a bend, or lets go of it.
    pub fn flat_pick(&mut self, i: Option<usize>) { if self.flat.as_ref().is_some_and(|p| p.stroke.is_some()) { self.flat_fold(0.0); } if let Some(p) = &mut self.flat { p.pick = i; p.hand = false; } self.flat_paint(false); self.dirty = true; }
    pub fn flat_hand(&mut self) { if let Some(p) = &mut self.flat { p.hand = !p.hand; } self.flat_paint(false); self.dirty = true; }
    fn flat_stays(&mut self, face: usize) {
        let Some(p) = &self.flat else { return };
        let Some(f) = self.work().and_then(|w| w.shown.iter().find(|s| s.solid.id == p.body)).and_then(|s| s.solid.faces.get(face)).copied() else { return };
        if let Some(p) = &mut self.flat { (p.stays, p.hand, p.pick) = (Some(f), false, None); }
        self.flat_tick();
        let to = self.flat.as_ref().map_or(0.0, |p| p.fold.round());
        self.flat_view(to);
        self.dirty = true;
    }
    /// Turns the sheet over: what went up goes down.
    pub fn flat_over(&mut self) {
        let Some(p) = &self.flat else { return };
        let (Some(Ok(b)), Some(w)) = (&p.blank, self.work()) else { return };
        let Some(s) = w.shown.iter().find(|s| s.solid.id == p.body) else { return };
        let base = &s.seen.faces[b.base];
        let Sits::Plane { o, n } = base.sits else { return };
        let other = s.seen.faces.iter().enumerate().filter(|(_, f)| matches!(f.sits, Sits::Plane { o: q, n: m } if n.dot(m) < -1.0 + 1e-6 && ((o - q).dot(n) - b.metal.t).abs() < 1e-4)).min_by(|x, y| x.1.spot.dist(base.spot).total_cmp(&y.1.spot.dist(base.spot))).map(|x| x.0);
        if let Some(i) = other { self.flat_stays(i); }
    }
    pub fn flat_key(&mut self, k: &str) -> Option<bool> {
        self.laid()?;
        let n = self.laid().and_then(|p| p.blank.as_ref()?.as_ref().ok()).map_or(0, |b| b.bends.len());
        Some(match k {
            "Down" | "Up" if self.laid().is_some_and(|p| p.stroke.is_some()) => { let p = self.laid()?; let (i, n) = (p.stroke?, p.plan()?.strokes.len()); self.flat_stroke(Some(if k == "Down" { (i + 1) % n } else { (i + n - 1) % n })); true }
            "Space" if self.laid().is_some_and(|p| p.stroke.is_some()) => { let i = self.laid()?.stroke; self.flat_stroke(i); true }
            "Space" => { let to = if self.flat.as_ref().is_some_and(|p| p.run.map_or(p.fold, |r| r.1) < 0.5) { 1.0 } else { 0.0 }; self.flat_fold(to); true }
            "Down" | "Up" if n > 0 => { let i = self.laid().and_then(|p| p.pick); self.flat_pick(Some(match (i, k) { (None, "Down") => 0, (None, _) => n - 1, (Some(i), "Down") => (i + 1) % n, (Some(i), _) => (i + n - 1) % n })); true }
            "Enter" => { self.flat_save(); true }
            _ => return None,
        })
    }
    pub fn flat_escape(&mut self) -> bool {
        let Some(p) = self.laid() else { return false };
        if p.stroke.is_some() { self.flat_fold(0.0); return true; }
        if p.hand || p.pick.is_some() { self.flat_pick(None); return true; }
        self.close_flat();
        true
    }
    pub fn flat_wake(&self) -> Option<f64> { let p = self.laid()?; if p.run.is_some() { Some(self.clock + 1.0) } else if p.waits.is_some() { Some(self.clock + 30.0) } else { None } }

    // ---- numbers ----
    pub fn flat_info(&self, k: &str) -> Option<Info> {
        let p = self.laid()?;
        let (value, kind, name) = match (k, &p.strip) {
            ("flat k", _) => (p.k, Kind::Plain, say!("K factor")),
            ("flat strip", Some(s)) => (s.flat, Kind::Length, say!("Length before bending")), ("flat one", Some(s)) => (s.a, Kind::Length, say!("First side, outside")), ("flat two", Some(s)) => (s.b, Kind::Length, say!("Second side, outside")),
            _ => return None,
        };
        Some(Info { value, sign: "", kind, min: 0.0, max: if kind == Kind::Plain { 1.0 } else { 10000.0 }, sum: None, drives: None, name: name.into() })
    }
    pub fn flat_number(&mut self, k: &str, v: f64) {
        if let Some(p) = &mut self.flat { match (k, &mut p.strip) { ("flat k", _) => p.k = v, ("flat strip", Some(s)) => s.flat = v, ("flat one", Some(s)) => s.a = v, ("flat two", Some(s)) => s.b = v, _ => {} } }
        self.dirty = true;
    }
    /// Where the K factor of the sheet that is shown is kept.
    pub fn flat_k(&self) -> Option<N> { let (p, w) = (self.laid()?, self.work()?); Some(w.rule_of(p.body).map_or(N::Own("flat k"), |id| doc(id, Key::new("k")))) }
    /// What the test strip says, with the metal as it is.
    pub fn flat_strip(&self) -> Option<(Strip, Option<f64>)> { let p = self.laid()?; let s = p.strip?; let m = &p.of.as_ref()?.2; Some((s, k_from(s.flat, s.a, s.b, FRAC_PI_2, m.r, m.t))) }
    /// Opens the test strip with what it would be now, or closes it.
    pub fn flat_try(&mut self) {
        let Some(p) = &mut self.flat else { return };
        p.strip = if p.strip.is_some() { None } else { p.of.as_ref().map(|o| { let m = &o.2; let (a, b) = (50.0, 50.0); let long = a + b - 2.0 * (m.r + m.t) + m.allowance(FRAC_PI_2, m.r); Strip { flat: (long * 100.0).round() / 100.0, a, b } }) };
        self.dirty = true;
    }
    pub fn flat_take_k(&mut self) {
        let Some((_, Some(k))) = self.flat_strip() else { return };
        let k = (k * 1000.0).round() / 1000.0;
        // where there is a bend table it becomes one of its rows
        if self.flat_chart().is_some() {
            let Some(r) = self.laid().and_then(|p| p.of.as_ref()).map(|o| o.2.r) else { return };
            self.flat_chart_set(move |c| { let v = value_of(c, r, 90.0, k); match c.rows.iter_mut().find(|s| (s.r - r).abs() < 1e-6 && (s.angle - 90.0).abs() < 1e-6) { Some(s) => s.v = v, None => c.rows.push(Sample { r, angle: 90.0, v }) } });
            if let Some(p) = &mut self.flat { p.strip = None; }
            self.tell_done(say!("The bend table has this bend now"));
            return;
        }
        let Some(n) = self.flat_k() else { return };
        if let Err(e) = self.set_num(&n, k, true) { self.tell(&e, None); return; }
        if let Some(p) = &mut self.flat { p.strip = None; }
        self.tell_done(say!("The K factor is {} now", fmt(k, 3)));
    }
    /// A number that would help with what was found, and what to write on the button.
    pub fn flat_help(&self, c: &Care) -> Option<(Said, Act)> {
        let (p, w) = (self.laid()?, self.work()?);
        let Some(Ok(b)) = &p.blank else { return None };
        let bend = b.bends.get(c.bend?)?;
        // the step that made this bend, by a round face of it
        let s = w.shown.iter().find(|s| s.solid.id == p.body)?;
        let own = bend.faces.iter().filter_map(|i| s.solid.faces.get(*i)).find_map(|f| w.part.step(f.step))?;
        let up = |v: f64| (v * 10.0 - 1e-6).ceil() / 10.0;
        let height = |v: f64| say!("Height {}", fmt(v, 1));
        let radius = |v: f64| Said::measure(ecad_say::plain!("R{}", fmt(v, 1)));
        let (at, v, say) = match (c.kind, &own.does) {
            (Trouble::Tight, Does::Flange(Flange { r: Some(_), .. }) | Does::Fold(Fold { r: Some(_), .. })) => (At::Step(own.id, Key::new("r")), up(c.need), radius(up(c.need))),
            (Trouble::Tight, Does::Plate(_) | Does::Flange(_) | Does::Fold(_)) => (At::Step(w.rule_of(p.body)?, Key::new("r")), up(c.need), radius(up(c.need))),
            (Trouble::Short, Does::Flange(q)) if (w.vals.num(&q.h).ok()? - c.is).abs() < 0.6 => (At::Step(own.id, Key::new("h")), up(c.need), height(up(c.need))),
            _ => return None,
        };
        Some((say, act(move |a| if let Err(e) = a.edit(|p| p.set_value(&at, v).map_err(Said::from)) { a.tell(&e, None); })))
    }

    // ---- the bend table of a workshop ----
    /// The one that holds for this sheet.
    pub fn flat_chart(&self) -> Option<&Chart> { let i = self.chart_no()?; self.work()?.part.charts.get(i) }
    fn chart_no(&self) -> Option<usize> {
        let (p, w) = (self.laid()?, self.work()?);
        let (t, of) = (p.of.as_ref()?.2.t, w.part.material_of(p.body));
        w.part.charts.iter().enumerate().filter(|c| (c.1.t - t).abs() < 0.011 && (c.1.of.is_empty() || c.1.of == of)).min_by_key(|c| c.1.of.is_empty()).map(|c| c.0)
    }
    /// Tables that this person keeps and that hold for this sheet.
    pub fn flat_shop(&self) -> Vec<Chart> {
        let (Some(p), Some(w)) = (self.laid(), self.work()) else { return vec![] };
        let Some(t) = p.of.as_ref().map(|o| o.2.t) else { return vec![] };
        let of = w.part.material_of(p.body);
        self.set.charts.iter().filter_map(|s| Chart::read(s).ok()?.into_iter().next()).filter(|c| c.fits(of, t)).collect()
    }
    /// Keeps a table for other parts too, in place of the one with its name, material and thickness.
    fn chart_keep(&mut self, c: &Chart) {
        if c.wrong().is_some() { return; }
        let same = |s: &String| Chart::read(s).ok().and_then(|l| l.into_iter().next()).is_some_and(|o| o.name == c.name && o.of == c.of && (o.t - c.t).abs() < 1e-6);
        let text = c.csv();
        match self.set.charts.iter().position(same) { Some(i) if self.set.charts[i] == text => return, Some(i) => self.set.charts[i] = text, None => self.set.charts.push(text) }
        self.keep_settings();
    }
    fn chart_put(&mut self, c: Chart) {
        let Some(w) = self.work() else { return };
        let _ = w;
        self.chart_keep(&c);
        let i = self.chart_no();
        let _ = self.edit(|p| { match i.filter(|i| p.charts[*i].of == c.of) { Some(i) => p.charts[i] = c, None => p.charts.push(c) } Ok(()) });
        self.dirty = true;
    }
    pub fn flat_chart_use(&mut self, c: Chart) { self.chart_put(c); }
    /// A new one, with the bends of this sheet as they are worked out now: numbers to write over.
    pub fn flat_chart_new(&mut self) {
        let Some((m, rows, of)) = self.laid().and_then(|p| { let m = &p.of.as_ref()?.2; let b = p.sheet()?; let mut l: Vec<(f64, f64, f64)> = b.bends.iter().filter(|q| q.r > 0.0).map(|q| (q.r, (q.th.to_degrees() * 100.0).round() / 100.0, q.k)).collect(); l.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))); l.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 0.05); l.truncate(12); if l.is_empty() { l.push((m.r, 90.0, m.k)); } Some((m.clone(), l, self.work()?.part.material_of(p.body).to_string())) }) else { return };
        let mut c = Chart { name: ecad_say::plain!("{} {} mm", material(&of).name, fmt(m.t, 2)), of, t: m.t, ..Default::default() };
        c.rows = rows.into_iter().map(|(r, angle, k)| Sample { r, angle, v: value_of(&c, r, angle, k) }).collect();
        self.chart_put(c);
    }
    pub fn flat_chart_set(&mut self, f: impl FnOnce(&mut Chart)) { if let Some(mut c) = self.flat_chart().cloned() { f(&mut c); self.chart_put(c); } }
    /// What the numbers mean. They are turned into the other kind, so the sheet stays as long as it was.
    pub fn flat_chart_gives(&mut self, g: Gives) { self.flat_chart_set(|c| { let k: Vec<Option<f64>> = c.rows.iter().map(|s| c.k_of(s)).collect(); c.gives = g; for i in 0..c.rows.len() { if let Some(k) = k[i] { let s = &c.rows[i]; let v = value_of(c, s.r, s.angle, k); c.rows[i].v = v; } } }); }
    /// One more row, for the next bend that is tried.
    pub fn flat_chart_row(&mut self) { self.flat_chart_set(|c| { let l = c.rows.last().cloned().unwrap_or_default(); let angle = [90.0, 45.0, 135.0, 30.0, 60.0, 120.0].into_iter().find(|a| !c.rows.iter().any(|s| (s.r - l.r).abs() < 1e-6 && (s.angle - a).abs() < 1e-6)).unwrap_or(75.0); let k = c.k(l.r, angle).map_or(0.44, |k| k.0); let v = value_of(c, l.r, angle, k); c.rows.push(Sample { r: l.r, angle, v }); }); }
    pub fn flat_chart_drop(&mut self) { if let Some(i) = self.chart_no() { let _ = self.edit(|p| { p.charts.remove(i); Ok(()) }); self.dirty = true; } }
    pub fn flat_chart_load(&mut self) { crate::dialog::chart(self, |a, p| a.flat_chart_read(&p)); }
    pub fn flat_chart_read(&mut self, p: &std::path::Path) {
        let got = std::fs::read(p).map_err(|e| Said::from(e.to_string())).and_then(|b| Chart::read(&String::from_utf8_lossy(&b)));
        let mut all = match got { Ok(l) => l, Err(e) => { self.tell(e, None); return; } };
        let Some((t, of)) = self.laid().and_then(|p| Some((p.of.as_ref()?.2.t, self.work()?.part.material_of(p.body).to_string()))) else { return };
        let stem = p.file_stem().map_or(word!("Bend table").to_string(), |s| s.to_string_lossy().into_owned());
        // a table that does not say for which sheet it is, is for this one
        for c in &mut all { if c.name.is_empty() { c.name = stem.clone(); } if c.t <= 0.0 { c.t = t; } if material(&c.of).id != c.of { let found = app_doc::materials::MATERIALS.iter().find(|m| m.name.eq_ignore_ascii_case(c.of.trim())).map_or("", |m| m.id); c.of = found.into(); } }
        if let Some((c, (i, why))) = all.iter().find_map(|c| Some((c, c.wrong()?))) { let name = Said::name(c.name.clone()); self.tell(if let Some(i) = i { say!("{name}, row {}: {why}", i + 1) } else { say!("{name}: {why}") }, None); return; }
        for c in &all { self.chart_keep(c); }
        match all.iter().filter(|c| c.fits(&of, t)).min_by_key(|c| c.of.is_empty()).cloned() {
            Some(c) => { let s = say!("{} holds for this sheet now", Said::name(c.name.clone())); self.chart_put(c); self.tell_done(s); }
            None => self.tell(say!("{n} table was kept, but it is not for {t} mm of {of}|{n} tables were kept, but none is for {t} mm of {of}", n = all.len(), t = fmt(t, 2), of = Said::known(material(&of).name)), None),
        }
    }
    pub fn flat_chart_save(&mut self) {
        let Some(c) = self.flat_chart().cloned() else { return };
        crate::dialog::save(self, say!("Save this table for others"), Said::name(format!("{}.csv", crate::files::safe(&c.name))), (say!("Table"), "csv"), move |a, p| { let r = app_doc::file::replace(&p, c.csv().as_bytes()); a.exported(&p, r); });
    }

    // ---- files ----
    fn flat_name(&self, end: &str) -> Option<String> {
        let (p, w) = (self.laid()?, self.work()?);
        let Some(Ok(b)) = &p.blank else { return None };
        let name = if w.shown.len() > 1 { ecad_say::plain!("{} {}", w.part.name, w.body_name(p.body).english()) } else { w.part.name.clone() };
        Some(ecad_say::plain!("{} flat {}mm.{end}", crate::files::safe(name), fmt(b.metal.t, 2)))
    }
    pub fn flat_save(&mut self) { if let Some(n) = self.flat_name("dxf") { crate::dialog::save(self, say!("Save for the laser"), Said::name(n), ("DXF", "dxf"), |a, p| a.flat_write(p)); } }
    pub fn flat_save_table(&mut self) { if let Some(n) = self.flat_name("csv") { crate::dialog::save(self, say!("Save the list of bends"), Said::name(n), (say!("Table"), "csv"), |a, p| a.flat_write(p)); } }
    /// The ending says what is written: a table, or else the drawing.
    pub fn flat_write(&mut self, p: PathBuf) {
        let Some(Some(Ok(b))) = self.laid().map(|p| &p.blank) else { self.tell(say!("There is no flat pattern to save"), None); return };
        let text = if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) { table(b, &self.flat_plan_now()) } else { cuts_of(b).dxf_on(&self.coats()) };
        let r = app_doc::file::replace(&p, text.as_bytes());
        self.exported(&p, r);
        self.dirty = true;
    }
    pub fn flat_weight(&self) -> Option<f64> { let (p, w) = (self.laid()?, self.work()?); if let Some(Ok(b)) = &p.blank { Some(grams_of(w, p.body, b)).filter(|g| *g > 0.0) } else { None } }
    /// Where a place of the flat sheet is on the stage while it lies flat.
    pub fn flat_at(&self, p: Point2) -> Option<Vec3> { let q = self.laid()?; let Some(Ok(b)) = &q.blank else { return None }; let [o, x, y, _] = b.home(); Some(q.frame.as_ref()?.to_local(o + x * p.x + y * p.y)) }
    /// The face that stays, in words.
    pub fn flat_face(&self) -> Option<Said> { let (p, w) = (self.laid()?, self.work()?); let Some(Ok(b)) = &p.blank else { return None }; let s = w.shown.iter().find(|s| s.solid.id == p.body)?; Some(crate::about::face_name(w, s.solid.faces.get(b.base)?).large()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_polygon_is_cut_along_a_line() {
        let p = [Vec2::ZERO, Vec2::new(4.0, 0.0), Vec2::new(4.0, 4.0), Vec2::new(0.0, 4.0)];
        let l = side(&p, Vec2::new(1.0, 0.0), Vec2::new(1.0, 0.0));
        assert!((app_engine::metal::area(&l) - 12.0).abs() < 1e-12);
        assert_eq!(cuts(Vec2::ZERO, Vec2::new(4.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(1.0, 0.0), 2.0, 2), vec![Vec2::ZERO, Vec2::new(1.0, 0.0), Vec2::new(2.0, 0.0), Vec2::new(3.0, 0.0), Vec2::new(4.0, 0.0)]);
    }
}
