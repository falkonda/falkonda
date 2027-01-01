//! The page that shows a sheet flat: the blank that is cut before anything is bent, with its bend lines, the table of bends, and what a
//! press or a laser would trip over. The sheet lies on the ground and can be folded up again with a slider.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::*;
use crate::num::{Info, N, doc};
use crate::work::{Laid, Work, coat};
use crate::worker::Shown;
use app_doc::app_sketch::{Piece, Point2};
use app_doc::names::Body as Name;
use app_doc::metal::{Flange, Fold, Hem};
use app_doc::steps::*;
use app_doc::tables::material;
use app_doc::{At, Edge, Face};
use app_engine::Fault;
use app_engine::metal::{Bit, Blank, Care, Metal, Trouble, k_from, tightest, unfold};
use app_paper::{Outline as Cuts, Trace};
use app_stage::cam::FLAT;
use app_stage::{EdgeLine, Item, Mesh, fill, mesh::corner};
use app_ui::el::{Phase, Raw};
use app_ui::geom::Pt;
use kern_math::{Frame, Vec2, Vec3};
use kern_occt::show::Sits;
use kern_script::kernel::{Bend as Joint, EdgeKind};
use std::f64::consts::FRAC_PI_2;
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::Arc;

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
}
impl Page {
    fn sheet(&self) -> Option<&Arc<Blank>> { if let Some(Ok(b)) = &self.blank { Some(b) } else { None } }
    /// The bend under the pointer.
    pub fn hot_bend(&self) -> Option<usize> { self.sheet()?.zones.get(self.hot?)?.bend }
    /// Where it is going to: 0 flat, 1 bent.
    pub fn goal(&self) -> Option<f64> { self.run.map(|r| r.1) }
    pub fn on_bend(&self) -> bool { self.hot_bend().is_some() }
}
/// A trial piece: how long it was, its two outside sizes after a bend of 90 degrees.
#[derive(Clone, Copy, Debug)]
pub struct Strip { pub flat: f64, pub a: f64, pub b: f64 }
/// So long it takes to fold it up or to lay it flat.
const TAKES: f64 = 900.0;

// ---- the sheet as triangles ----

/// The flat sheet cut into triangles that can bend: narrow strips across every bend.
struct Net { v: Vec<(u32, Point2)>, tri: Vec<[u32; 3]>, /** Pieces of the border: the zone, both ends, and the way out at each. */ rim: Vec<(u32, [Point2; 2], [Vec2; 2])>, lines: Vec<(u32, Vec<Point2>, bool)> }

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
fn net(b: &Blank) -> Net {
    let mut out = Net { v: vec![], tri: vec![], rim: vec![], lines: vec![] };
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
                for w in line.windows(2) { let at = |x: Point2| out_of((a + (c - a) * (x.dist(p) / l)).normalized().unwrap_or(way[j])); out.rim.push((i as u32, [w[0], w[1]], [at(w[0]), at(w[1])])); }
                if run.is_empty() { run.push(p); }
                run.extend(&line[1..]);
                if !soft(j) { out.lines.push((i as u32, std::mem::replace(&mut run, vec![q]), true)); }
            }
            if run.len() > 1 { out.lines.push((i as u32, run, true)); }
        }
    }
    out
}
/// The sheet bent by `fold` of what it is in the end, seen from the ground it lies on. Every zone is a face of its own.
fn body_of(b: &Blank, n: &Net, fold: f64, home: &Frame) -> Mesh {
    let how = move |_: usize| fold;
    let s = b.stands(&how);
    let t = b.metal.t;
    let put = |z: u32, p: Point2, h: f64| home.to_local(b.place(z as usize, &s[z as usize], &how, p, h));
    let mut v = Vec::with_capacity(n.v.len() * 2 + n.rim.len() * 4);
    for (z, p) in &n.v { v.push(corner(put(*z, *p, 0.0), home.dir_to_local(b.normal(*z as usize, &s[*z as usize], &how, *p)), *z)); }
    for (z, p) in &n.v { v.push(corner(put(*z, *p, -t), -home.dir_to_local(b.normal(*z as usize, &s[*z as usize], &how, *p)), *z)); }
    let k = n.v.len() as u32;
    let mut tri = n.tri.clone();
    tri.extend(n.tri.iter().map(|q| [q[0] + k, q[2] + k, q[1] + k]));
    for (z, p, w) in &n.rim {
        let from = v.len() as u32;
        for (h, i) in [(0.0, 0), (0.0, 1), (-t, 1), (-t, 0)] { v.push(corner(put(*z, p[i], h), home.dir_to_local(b.way(*z as usize, &s[*z as usize], &how, p[i], w[i])), *z)); }
        tri.extend([[from, from + 2, from + 1], [from, from + 3, from + 2]]);
    }
    let mut edges = vec![];
    for (z, l, sharp) in &n.lines {
        for h in [0.0, -t] { edges.push(EdgeLine { pts: l.iter().map(|p| put(*z, *p, h)).collect(), sharp: *sharp, faces: [*z, *z] }); }
        if *sharp { edges.push(EdgeLine { pts: vec![put(*z, l[0], 0.0), put(*z, l[0], -t)], sharp: true, faces: [*z, *z] }); }
    }
    Mesh::new(v, tri, b.zones.len(), edges)
}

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
    Cuts { outside: b.rings[..1].iter().map(ring).collect(), holes: b.rings[1..].iter().map(ring).collect(), bends: b.bends.iter().flat_map(|q| q.at.iter().map(|l| (f(l.0), f(l.1), q.up))).collect() }
}
pub fn way(up: bool) -> Said { if up { say!("Up") } else { say!("Down") } }
/// The table of bends for the one at the press.
fn table(b: &Blank) -> String {
    let mut s = String::from(ecad_say::code("Bend,Direction,Angle,Radius inside,Length,Allowance,Deduction,From x,From y,To x,To y\r\n"));
    for (i, q) in b.bends.iter().enumerate() {
        let (Some(p), Some(l)) = (q.at.first(), q.at.last()) else { continue };
        let n = |v: f64| fmt(v, 3).replace('−', "-").replace('\u{2009}', "");
        let _ = write!(s, "{},{},{},{},{},{},{},{},{},{},{}\r\n", i + 1, way(q.up).english(), n(q.th.to_degrees()), n(q.r), n(q.long()), n(q.takes), n(q.less), n(p.0.x), n(p.0.y), n(l.1.x), n(l.1.y));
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
    for c in &p.cares { let _ = writeln!(s, "  ! {}", c.say().english()); }
    Ok(s.trim_end().into())
}

// ---- what sheets know ----

impl Work {
    /// Whether the part is made of sheet metal.
    pub fn metal(&self) -> bool { self.part.steps.iter().any(|s| matches!(s.does, Does::Plate(_) | Does::Flange(_) | Does::Hem(_) | Does::Fold(_))) }
    /// What holds for a body that is a sheet, as far as somebody said so.
    pub fn metal_of(&self, b: Name) -> Option<Metal> { self.built.as_ref()?.metals.get(&b).cloned() }
    /// The step that says how thick a sheet is and how it bends.
    pub fn rule_of(&self, b: Name) -> Option<u32> { self.part.step(b.step).filter(|s| matches!(s.does, Does::Plate(_))).map(|s| s.id) }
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
        self.flat = Some(Page { work: w.id, body, stays: None, hand: false, pick: None, hot: None, k: Metal::default().k, strip: None, of: None, blank: None, cares: vec![], net: None, frame: None, fold: 1.0, run: None, drawn: None, was, turned: false });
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
        p.run = Some((p.fold, to, now));
        if calm { p.fold = to; p.run = None; }
        self.dirty = true;
        self.flat_view(to);
    }
    /// Straight from above while it is flat, from the side while it stands.
    fn flat_view(&mut self, to: f64) {
        let (now, ms) = (self.clock, self.flight() * 1.6);
        let Some(w) = self.work_mut() else { return };
        if w.laid.is_none() { return; }
        let (yaw, pitch, fov) = if to < 0.5 { (-FRAC_PI_2, FRAC_PI_2, FLAT) } else { (-62f64.to_radians(), 34f64.to_radians(), app_stage::cam::DEEP) };
        let cam = w.best(yaw, pitch, fov);
        w.fly(cam, now, ms);
    }
    pub fn flat_slide(&mut self, to: f64) { if let Some(p) = &mut self.flat { (p.fold, p.run) = (to.clamp(0.0, 1.0), None); } self.dirty = true; }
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
        let of = (w.shown[i].seen.mesh.id, p.stays, m);
        if p.of.as_ref() != Some(&of) {
            let stays = p.stays.and_then(|f| w.find_face(&f)).filter(|q| q.0 == i).map(|q| q.1);
            let got = if of.2.t > 0.0 { unfold(&w.shown[i].solid.body, &of.2, stays) } else { Err(Fault::new(say!("This is not a sheet: nowhere are two flat faces behind each other"))) };
            p.cares = got.as_ref().map_or(vec![], |b| b.cares(tightest(material(w.part.material_of(p.body)).group)));
            (p.net, p.frame) = (None, None);
            if let Ok(b) = &got {
                let [o, x, y, z] = b.home();
                p.net = Some(Arc::new(net(b)));
                p.frame = Frame::new(o + (x * b.size.x + y * b.size.y) * 0.5, z, x);
            } else if w.laid.is_some() { w.dress(t); w.paint(t, true); }
            p.pick = p.pick.filter(|i| got.as_ref().is_ok_and(|b| *i < b.bends.len()));
            (p.blank, p.of, p.drawn, p.hot) = (Some(got.map(Arc::new)), Some(of), None, None);
            self.dirty = true;
        }
        let busy = if let Some((from, to, since)) = p.run {
            let k = ((clock - since) / TAKES).clamp(0.0, 1.0);
            let e = k * k * (3.0 - 2.0 * k);
            p.fold = from + (to - from) * e;
            if k >= 1.0 { p.run = None; }
            true
        } else { false };
        if let (Some(Ok(b)), Some(n), Some(f)) = (&p.blank, &p.net, &p.frame) && (w.laid.is_none() || p.drawn != Some(p.fold)) {
            let first = w.laid.is_none();
            let mesh = Arc::new(body_of(b, n, p.fold, f));
            // what has to fit into the view: the flat sheet, and all it reaches when it stands
            let reach = if first || p.drawn.is_none() { body_of(b, n, 0.0, f).bounds.union(body_of(b, n, 1.0, f).bounds) } else { w.laid.as_ref().map_or(mesh.bounds, |l| l.reach) };
            for i in &mut w.scene.items { i.visible = false; }
            let item = if let Some(l) = &w.laid { l.item } else { w.scene.items.push(Item { surface: coat(&w.part, p.body), ..Item::new(mesh.clone()) }); w.scene.items.len() - 1 };
            let q = &mut w.scene.items[item];
            q.set_mesh(mesh);
            q.visible = true;
            w.laid = Some(Laid { item, reach });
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
        for (i, z) in b.zones.iter().enumerate() {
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
    pub fn flat_pick(&mut self, i: Option<usize>) { if let Some(p) = &mut self.flat { p.pick = i; p.hand = false; } self.flat_paint(false); self.dirty = true; }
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
            "Space" => { let to = if self.flat.as_ref().is_some_and(|p| p.run.map_or(p.fold, |r| r.1) < 0.5) { 1.0 } else { 0.0 }; self.flat_fold(to); true }
            "Down" | "Up" if n > 0 => { let i = self.laid().and_then(|p| p.pick); self.flat_pick(Some(match (i, k) { (None, "Down") => 0, (None, _) => n - 1, (Some(i), "Down") => (i + 1) % n, (Some(i), _) => (i + n - 1) % n })); true }
            "Enter" => { self.flat_save(); true }
            _ => return None,
        })
    }
    pub fn flat_escape(&mut self) -> bool {
        let Some(p) = self.laid() else { return false };
        if p.hand || p.pick.is_some() { self.flat_pick(None); return true; }
        self.close_flat();
        true
    }
    pub fn flat_wake(&self) -> Option<f64> { self.laid()?.run.map(|_| self.clock + 1.0) }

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
        let (Some((_, Some(k))), Some(n)) = (self.flat_strip(), self.flat_k()) else { return };
        let k = (k * 1000.0).round() / 1000.0;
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

    // ---- files ----
    fn flat_name(&self, end: &str) -> Option<String> {
        let (p, w) = (self.laid()?, self.work()?);
        let Some(Ok(b)) = &p.blank else { return None };
        let name = if w.shown.len() > 1 { ecad_say::plain!("{} {}", w.part.name, w.body_name(p.body).english()) } else { w.part.name.clone() };
        Some(ecad_say::plain!("{} flat {}mm.{end}", crate::files::safe(name), fmt(b.metal.t, 2)))
    }
    pub fn flat_save(&mut self) { if let Some(n) = self.flat_name("dxf") { crate::dialog::save(self, say!("Save for the laser"), Said::name(n), ("DXF", "dxf"), |a, p| a.flat_write(p)); } }
    pub fn flat_save_table(&mut self) { if let Some(n) = self.flat_name("csv") { crate::dialog::save(self, say!("Save the bend table"), Said::name(n), (say!("Table"), "csv"), |a, p| a.flat_write(p)); } }
    /// The ending says what is written: a table, or else the drawing.
    pub fn flat_write(&mut self, p: PathBuf) {
        let Some(Some(Ok(b))) = self.laid().map(|p| &p.blank) else { self.tell(say!("There is no flat pattern to save"), None); return };
        let text = if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) { table(b) } else { cuts_of(b).dxf() };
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
