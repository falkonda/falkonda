//! The page that lays curved faces flat, to cut them out of fabric, leather or veneer. What is asked for stands in the part; the flattening is
//! done beside the window, again after every change, and the last result stays until the next one is there.
use ecad_say::{Said, plain, say};
use crate::app::App;
use crate::kit::fmt;
use crate::num::Info;
use crate::paper::Eye;
use crate::work::{Sel, Work};
use app_doc::cloth::{Cloth as Asked, Cut as Drawn, Thread};
use app_doc::names::{Body as Name, Face};
use app_doc::steps::Kind as Is;
use app_flat::{Cut, Is as On, Kind, Order, Paper, Pattern, Sewing, Sewn, Skin, kind, sew};
use app_stage::mesh::corner;
use app_stage::{Bent, EdgeLine, Mesh, Mode};
use app_ui::el::{Phase, Raw};
use app_ui::geom::{Pt, pt};
use kern_math::{Vec2, Vec3};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// What a click on the shape does.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Hand { /** Takes a face, or leaves it out. */ Faces, /** Cuts an edge open, or joins it again. */ Seams, /** Draws a seam between two places. */ Draw }

/// The shape laid flat, and how it looks on the part. It stays the same when only an allowance changes.
pub struct Laid {
    pub p: Pattern, /** Which body, and its faces that are covered. */ pub body: Name, pub faces: Vec<usize>,
    mesh: Arc<Mesh>, bent: Arc<Bent>, /** So many lines are edges of the body. The others are drawn seams, by their place in the list. */ edges: usize, cuts: Vec<usize>,
    /// Places of each triangle on the part, its piece, and its corners there.
    tris: Vec<([Vec3; 3], usize, [u32; 3])>,
}
pub struct Done {
    lay: String, sew: String,
    pub laid: Arc<Laid>, pub sewn: Sewn,
    /// Where each piece lies in the flat picture, and how large all of it is.
    pub at: Vec<Vec2>, pub size: Vec2,
    /// What is filled of each piece: triangles with how much is asked of the stuff at their corners, from -1 to 1.
    pub fill: Vec<Vec<([Vec2; 3], [f32; 3])>>,
    /// The stuff it is cut from, and every line that is drawn on it with its layer.
    pub ground: Vec<Vec<[Vec2; 3]>>, pub lines: Vec<Vec<(usize, Vec<Vec2>)>>, pub sides: Vec<Vec<(usize, Vec<Vec2>)>>,
}
struct Run { key: (String, String), stop: Arc<AtomicBool>, since: f64 }

pub struct Page {
    pub work: u32,
    pub hand: Hand, /** The flat pieces show, else the shape. */ pub flat: bool,
    pub eye: Option<Eye>, pull: Option<Pt>,
    /// Where a seam begins that is being drawn.
    pub from: Option<Vec3>,
    run: Option<Run>, pub done: Option<Arc<Done>>, no: Option<(String, Said)>,
    /// What is pointed at and what is picked: a piece, or a seam.
    pub hot: Option<usize>, pub sel: Option<Pick>,
    /// The words for what is under the pointer.
    pub read: Option<Said>,
    shown: Option<u64>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick { Piece(usize), Seam(usize) }
impl Page {
    pub fn fault(&self) -> Option<&Said> { self.no.as_ref().map(|n| &n.1) }
    pub fn busy(&self) -> bool { self.run.is_some() }
}
impl Done {
    /// The stuff as it was asked for when this was worked out.
    pub fn how(&self) -> &app_flat::Stuff { &self.laid.p.how }
}

fn vec(p: [f64; 3]) -> Vec3 { Vec3::new(p[0], p[1], p[2]) }
fn pos(p: Vec3) -> [f64; 3] { [p.x, p.y, p.z] }
/// How much is asked of the stuff at a place: 1 is all it can give, minus is shrunk.
fn asked(s: &app_flat::Strain, how: &app_flat::Stuff) -> f32 {
    let w = s.worst(how) / how.give.max(1e-6);
    let lean = if how.law.even { 0.0 } else { s.slant / how.lean.max(1e-6) };
    if lean > w.abs() { lean as f32 } else { w as f32 }
}
/// A number that was not chosen is the usual one.
fn or(v: f64, usual: f64) -> f64 { if v >= 0.0 { v } else { usual } }
pub fn numbers(q: &Asked) -> [f64; 5] { let k = kind(&q.stuff); [or(q.thick, k.thick), or(q.give, 100.0 * 0.01 * k.give), or(q.lean, k.lean), or(q.allow, k.allow), or(q.hem, k.hem)] }
fn cut_of(c: &Drawn) -> Cut { Cut { at: vec(c.at), up: vec(c.up), from: c.from.map(vec), to: c.to.map(vec), shut: c.shut } }
fn drawn(c: &Cut) -> Drawn { let p = |v: Vec3| pos(v).map(|x| (x * 1e6).round() / 1e6); Drawn { at: p(c.at), up: pos(c.up), from: c.from.map(p), to: c.to.map(p), shut: c.shut } }

/// The body that is covered and its faces, by their places.
pub fn covers(w: &Work) -> Option<(usize, Vec<usize>)> {
    let q = &w.part.cloth;
    let fits = |s: &crate::worker::Shown| s.solid.body.mesh().is_none() && !w.part.look(s.solid.id).hide;
    let found: Vec<(usize, usize)> = q.faces.iter().filter_map(|f| w.find_face(f)).filter(|f| fits(&w.shown[f.0])).collect();
    let b = found.first().map(|f| f.0).or_else(|| q.body.and_then(|b| w.shown.iter().position(|s| s.solid.id == b && fits(s))))
        .or_else(|| { let size = |i: usize| { let s = w.shown[i].seen.mesh.bounds.size(); s.x * s.y * s.z }; (0..w.shown.len()).filter(|i| fits(&w.shown[*i])).max_by(|a, b| size(*a).total_cmp(&size(*b))) })?;
    let mut l: Vec<usize> = found.iter().filter(|f| f.0 == b).map(|f| f.1).collect();
    if q.faces.is_empty() { l = (0..w.shown[b].solid.faces.len()).collect(); }
    l.sort_unstable();
    l.dedup();
    Some((b, l))
}
struct Ask { at: usize, name: Name, body: kern_occt::Body, whole: Arc<Mesh>, faces: Vec<usize>, own: Option<(Vec<u32>, Vec<Cut>)>, fixed: Vec<u32>, how: app_flat::Stuff, folds: bool, sewing: Sewing }
impl Ask {
    fn of(w: &Work) -> Option<Self> {
        let q = &w.part.cloth;
        let (at, faces) = covers(w)?;
        let s = &w.shown[at];
        let edges: Vec<u32> = q.edges.iter().filter_map(|e| w.find_edge(e)).filter(|e| e.0 == at).map(|e| e.1 as u32).collect();
        let [thick, give, lean, allow, hem] = numbers(q);
        let thread = match q.thread { Thread::Long => None, Thread::X => Some(Vec3::X), Thread::Y => Some(Vec3::Y), Thread::Z => Some(Vec3::Z) };
        let (own, fixed) = if q.own { (Some((edges, q.cuts.iter().map(cut_of).collect())), vec![]) } else { (None, edges) };
        Some(Self { at, name: s.solid.id, body: s.solid.body.clone(), whole: s.seen.mesh.clone(), faces, own, fixed, how: app_flat::stuff(kind(&q.stuff), thick, q.inside, give, lean, thread, q.turn.to_radians()), folds: !q.sharp, sewing: Sewing { allow, hem, marks: q.marks } })
    }
    fn key(&self) -> (String, String) { (format!("{} {} {:?} {:?} {:?} {:?} {}", self.at, self.whole.id, self.faces, self.own, self.fixed, self.how, self.folds), format!("{:?}", self.sewing)) }
}

/// Lines one after another, from single steps.
fn strung(mut l: Vec<(u32, u32)>) -> Vec<Vec<u32>> {
    l.sort_unstable();
    let mut to: HashMap<u32, Vec<u32>> = HashMap::new();
    for (a, b) in &l { to.entry(*a).or_default().push(*b); to.entry(*b).or_default().push(*a); }
    let mut out = vec![];
    let mut ends: Vec<u32> = to.iter().filter(|t| t.1.len() != 2).map(|t| *t.0).collect();
    ends.sort_unstable();
    for s in ends.into_iter().chain(l.iter().map(|e| e.0)) {
        while let Some(mut b) = to.get_mut(&s).and_then(|l| l.pop()) {
            let (mut a, mut way) = (s, vec![s]);
            loop {
                if let Some(l) = to.get_mut(&b) && let Some(i) = l.iter().position(|x| *x == a) { l.swap_remove(i); }
                way.push(b);
                let Some(n) = to.get_mut(&b).filter(|l| l.len() == 1).and_then(|l| l.pop()) else { break };
                (a, b) = (b, n);
            }
            out.push(way);
        }
    }
    out
}
impl Laid {
    fn new(p: Pattern, name: Name, whole: &Mesh, faces: Vec<usize>) -> Self {
        let (mut v, mut tri, mut shade, mut tris) = (vec![], vec![], vec![], vec![]);
        // what is not covered stays as it is
        let mut on = vec![false; whole.faces];
        for f in &faces { if let Some(x) = on.get_mut(*f) { *x = true; } }
        for t in &whole.tri {
            if on.get(whole.v[t[0] as usize][6].to_bits() as usize).copied().unwrap_or(false) { continue; }
            let n = v.len() as u32;
            v.extend(t.map(|i| whole.v[i as usize]));
            shade.extend([-1.0; 3]);
            tri.push([n, n + 1, n + 2]);
        }
        for (i, l) in p.laid.iter().enumerate() {
            for t in &l.piece.tri {
                let n = v.len() as u32;
                let at = t.v.map(|k| p.skin.at[l.piece.of[k as usize] as usize]);
                for k in 0..3 {
                    v.push(corner(at[k], t.n[k], t.face));
                    // a piece that cannot lie flat is as bad as it gets. At nothing at all the stage would draw a line of equal height
                    shade.push(l.strain.get(t.v[k] as usize).map_or(1.0, |s| { let a = asked(s, &p.how).clamp(-1.0, 1.0); if a.abs() < 0.01 { 0.505 } else { 0.5 + 0.5 * a } }));
                }
                tri.push([n, n + 1, n + 2]);
                tris.push((at, i, t.v));
            }
        }
        let mut edges: Vec<EdgeLine> = whole.edges.iter().map(|e| EdgeLine { pts: e.pts.clone(), sharp: e.sharp, faces: e.faces }).collect();
        let many = edges.len();
        let mut cuts = vec![];
        for (no, line) in p.skin.lines.iter().enumerate() {
            let On::Cut(k) = line.is else { continue };
            if !p.open.get(no).copied().unwrap_or(false) { continue; }
            for l in strung(p.skin.on.iter().filter(|o| *o.1 == no as u32).map(|o| *o.0).collect()) { edges.push(EdgeLine { pts: l.iter().map(|i| p.skin.at[*i as usize]).collect(), sharp: true, faces: [u32::MAX; 2] }); cuts.push(k as usize); }
        }
        let bent = Bent::new(shade.iter().map(|s| [*s, 0.0, 0.0, 0.0]).collect(), vec![[0.0; 4]; edges.iter().map(|e| e.pts.len()).sum()]);
        Self { mesh: Arc::new(Mesh::new(v, tri, whole.faces, edges)), bent: Arc::new(bent), edges: many, cuts, tris, p, body: name, faces }
    }
    /// The lines of the mesh that are cut open.
    fn open(&self) -> impl Iterator<Item = usize> + '_ {
        let body = self.p.skin.lines.iter().zip(&self.p.open).filter_map(|(l, o)| match l.is { On::Edge(n) if *o => Some(n as usize), _ => None });
        body.chain(self.edges..self.edges + self.cuts.len())
    }
    /// Piece and strain at a place of the part.
    fn at(&self, p: Vec3) -> Option<(usize, Option<app_flat::Strain>)> {
        let (i, v, w) = self.tris.iter().map(|(t, i, v)| { let w = app_flat::skin::closest(p, *t); let q = t[0] * w[0] + t[1] * w[1] + t[2] * w[2]; (q.dist(p), *i, *v, w) }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|b| (b.1, b.2, b.3))?;
        let k = (0..3).max_by(|a, b| w[*a].total_cmp(&w[*b]))?;
        Some((i, self.p.laid[i].strain.get(v[k] as usize).copied()))
    }
    /// The middle of a piece on the part.
    pub fn middle(&self, piece: usize) -> Option<Vec3> {
        let (mut s, mut a) = (Vec3::ZERO, 0.0);
        for (t, _, _) in self.tris.iter().filter(|t| t.1 == piece) { let k = (t[1] - t[0]).cross(t[2] - t[0]).norm(); s += (t[0] + t[1] + t[2]) * (k / 3.0); a += k; }
        Some(self.p.skin.nearest(s * (1.0 / a.max(1e-300)))?.1)
    }
}
impl Done {
    fn new(key: (String, String), laid: Arc<Laid>, sewn: Sewn) -> Self {
        let (at, size) = app_flat::file::arrange(&sewn, 1.35 * app_flat::file::square(&sewn, 15.0), 15.0);
        let (mut fill, mut ground, mut lines, mut sides) = (vec![], vec![], vec![], vec![]);
        for (c, o) in sewn.cloths.iter().zip(&at) {
            let l = &laid.p.laid[c.of];
            fill.push(l.piece.tri.iter().map(|t| (t.v.map(|k| l.at[k as usize] + *o), t.v.map(|k| asked(&l.strain[k as usize], &laid.p.how)))).collect());
            let (mut out, mut holes) = (vec![], vec![]);
            let mut all = vec![];
            for q in app_flat::file::lines(c) {
                let d: Vec<Vec2> = q.dense(0.1).into_iter().map(|p| p + *o).collect();
                // the cut line around it comes last, its openings before
                if q.on == app_flat::file::CUT { if !out.is_empty() { holes.push(std::mem::take(&mut out)); } out = d[..d.len() - 1].to_vec(); }
                all.push((q.on, d));
            }
            ground.push(app_stage::fill::triangles(&out, &holes));
            lines.push(all);
            sides.push(c.sides.iter().map(|s| (s.seam, s.at.iter().map(|p| *p + *o).collect())).collect());
        }
        Self { lay: key.0, sew: key.1, laid, sewn, at, size, fill, ground, lines, sides }
    }
    /// The seam nearest to a place of the part.
    fn seam_at(&self, p: Vec3) -> Option<usize> {
        let at = &self.laid.p.skin.at;
        let far = |e: &(u32, u32)| { let (a, v) = (at[e.0 as usize], at[e.1 as usize] - at[e.0 as usize]); (a + v * ((p - a).dot(v) / v.dot(v).max(1e-300)).clamp(0.0, 1.0)).dist(p) };
        (0..self.sewn.seams.len()).map(|i| (self.sewn.seams[i].sides.iter().map(far).fold(f64::INFINITY, f64::min), i)).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    /// What is left of a drawn line without one of its seams.
    fn rest(&self, seam: usize, k: u32) -> Vec<Cut> {
        let sk = &self.laid.p.skin;
        let Some(c) = self.laid.p.seams.cuts.get(k as usize) else { return vec![] };
        let on = |e: &(u32, u32)| sk.on.get(&app_flat::skin::key(e.0, e.1)).is_some_and(|l| sk.lines[*l as usize].is == On::Cut(k));
        let p = |v: u32| sk.at[v as usize];
        self.sewn.seams.iter().enumerate().filter(|s| s.0 != seam).flat_map(|(_, s)| strung(s.sides.iter().filter(|e| on(e)).copied().collect())).map(|l| {
            // where it goes far around, its ends do not say which way, but a place soon after the first does
            let (a, b, m) = (p(l[0]), p(l[l.len() - 1]), p(l[(l.len() / 5).max(1)]));
            if l[0] == l[l.len() - 1] { Cut { at: m, up: c.up, from: None, to: None, shut: false } } else { Cut { at: m, up: c.up, from: Some(a), to: Some(b), shut: false } }
        }).collect()
    }
    /// The cloth of a piece, which is missing for pieces that cannot lie flat.
    pub fn cloth(&self, piece: usize) -> Option<usize> { self.sewn.cloths.iter().position(|c| c.of == piece) }
}

impl Done {
    /// What is asked of a piece where it is worst: minus where it shrinks.
    pub fn worst(&self, piece: usize) -> f32 { self.fill[piece].iter().flat_map(|f| f.1).fold(0.0, |a: f32, b| if b.abs() > a.abs() { b } else { a }) }
}
/// What speaks against it, the worst first.
#[derive(Clone, Debug, PartialEq)]
pub struct Point { pub bad: bool, pub say: Said, pub why: Said }
pub fn points(d: &Done, k: &Kind) -> Vec<Point> {
    let p = &d.laid.p;
    let mut l = vec![];
    let stuck = p.stuck();
    if stuck > 0 { l.push(Point { bad: true, say: say!("{n} piece is closed in itself|{n} pieces are closed in themselves", n = stuck), why: say!("It goes around like a ball or a tube, so it cannot lie flat. It needs one more seam.") }); }
    let over = p.over();
    if over > 0 { l.push(Point { bad: true, say: say!("{n} piece lies over itself|{n} pieces lie over themselves", n = over), why: say!("It cannot be cut out like this. One more seam through it helps.") }); }
    let load = p.load();
    let name = k.name.clone().inside();
    if load.is_finite() && load > 1.02 { l.push(Point { bad: load > 1.5, say: if load > 1.5 { say!("Too much for {name}") } else { say!("A little much for {name}") }, why: say!("It would fold or tear where it is red or dark blue. Add a seam there, or take a stuff that stretches more.") }); }
    l
}

impl App {
    pub fn cloths(&self) -> Option<&Page> { self.cloth.as_ref().filter(|p| self.here == Some(p.work)) }
    pub fn cloth_asked(&self) -> Option<&Asked> { Some(&self.work()?.part.cloth) }
    pub fn cloth_kind(&self) -> &'static Kind { kind(self.cloth_asked().map_or("", |q| &q.stuff)) }
    pub fn open_cloth(&mut self) {
        if self.cloths().is_some() { self.close_cloth(); return; }
        self.leave_open();
        if self.tool().is_some() { self.leave_tool(true); }
        (self.menu, self.ring, self.find, self.sheet, self.export) = (None, None, None, None, None);
        self.dirty = true;
        let Some(w) = self.work() else { self.tell(say!("Open a part first"), None); return };
        if w.asm.is_some() { self.tell(say!("Open one of its parts first: this covers one part at a time"), None); return; }
        if covers(w).is_none() { self.tell(if w.shown.iter().any(|s| s.solid.body.mesh().is_some()) { say!("A mesh has no faces to lay flat. Mesh to solid makes them first") } else { say!("There is nothing to lay flat yet") }, None); return; }
        // what is picked is what shall be covered
        let picked: Vec<Face> = w.sel.iter().filter_map(|p| match p.what { Sel::Face(f) => Some(f), _ => None }).collect();
        let body = w.sel.iter().find_map(|p| match p.what { Sel::Body(b) => Some(b), _ => None });
        self.show_table(false);
        self.close_picture();
        self.close_paper();
        self.close_flat();
        self.close_print();
        self.close_mill();
        self.close_nest();
        self.close_differ();
        self.close_trial();
        self.close_make();
        self.close_norms();
        self.close_wear();
        self.close_stock();
        let t = self.t;
        let Some(w) = self.work_mut() else { return };
        w.film = None;
        w.sel.clear();
        w.scene.mode = Mode::Normal;
        w.paint(t, true);
        let id = w.id;
        self.cloth = Some(Page { work: id, hand: Hand::Faces, flat: false, eye: None, pull: None, from: None, run: None, done: self.clothed.get(&id).cloned(), no: None, hot: None, sel: None, read: None, shown: None });
        if !picked.is_empty() { self.cloth_put(|q| (q.faces, q.body) = (picked, None)); } else if body.is_some() { self.cloth_put(|q| (q.faces, q.body) = (vec![], body)); }
        (self.left, self.right) = (true, true);
        self.sized();
        self.cloth_tick();
    }
    pub fn close_cloth(&mut self) {
        let Some(p) = self.cloth.take() else { return };
        if let Some(r) = &p.run { r.stop.store(true, Relaxed); }
        if let Some(d) = p.done { self.clothed.insert(p.work, d); }
        self.dirty = true;
        let t = self.t;
        if let Some(w) = self.works.iter_mut().find(|w| w.id == p.work) { w.sel.clear(); w.marks.clear(); w.seams.clear(); w.dress(t); w.paint(t, true); w.moved = true; }
    }

    // ---- what is asked ----
    pub fn cloth_change(&mut self, f: impl FnOnce(&mut Asked)) {
        let Some(w) = self.work_mut() else { return };
        w.past.begin(&w.mark());
        f(&mut w.part.cloth);
        self.dirty = true;
    }
    pub fn cloth_put(&mut self, f: impl FnOnce(&mut Asked)) { self.cloth_change(f); self.settle(); self.cloth_tick(); }
    /// Another stuff comes with its own numbers.
    pub fn cloth_stuff(&mut self, id: &'static str) { self.cloth_put(|q| { q.stuff = id.into(); (q.thick, q.give, q.lean, q.allow, q.hem) = (-1.0, -1.0, -1.0, -1.0, -1.0); }); }
    pub fn cloth_hand(&mut self, h: Hand) { if let Some(p) = &mut self.cloth { (p.hand, p.from, p.flat, p.read) = (h, None, false, None); } self.cloth_marks(); }
    pub fn cloth_flat(&mut self, flat: bool) { if let Some(p) = &mut self.cloth { (p.flat, p.from, p.hot, p.read) = (flat, None, None, None); } if let Some(w) = self.work_mut() { w.hot = None; } self.cloth_marks(); }
    pub fn cloth_pick(&mut self, s: Option<Pick>) { if let Some(p) = &mut self.cloth { p.sel = s; } self.cloth_marks(); }
    /// The seams that show become one's own list, so that single ones can be changed. False if there are none yet.
    fn cloth_own(&mut self) -> bool {
        if self.cloth_asked().is_some_and(|q| q.own) { return true; }
        let Some((w, d)) = self.work().zip(self.cloths().and_then(|p| p.done.as_ref())) else { return false };
        let Some(at) = w.shown.iter().position(|s| s.solid.id == d.laid.body) else { return false };
        let edges: Vec<_> = d.laid.p.seams.edges.iter().filter_map(|e| w.edge_name(at, *e as usize)).collect();
        let cuts: Vec<_> = d.laid.p.seams.cuts.iter().map(drawn).collect();
        self.cloth_change(|q| (q.own, q.edges, q.cuts) = (true, edges, cuts));
        true
    }
    /// The program looks for the seams again.
    pub fn cloth_propose(&mut self) { if let Some(p) = &mut self.cloth { (p.sel, p.from) = (None, None); } self.cloth_put(|q| { q.own = false; q.edges.clear(); q.cuts.clear(); }); }
    pub fn cloth_all(&mut self) { let b = self.cloths().and_then(|p| p.done.as_ref()).map(|d| d.laid.body); self.cloth_put(|q| (q.faces, q.body) = (vec![], b)); }
    /// Takes every face that goes on smoothly from those that are chosen.
    pub fn cloth_smooth(&mut self) {
        let Some(w) = self.work() else { return };
        let Some((b, l)) = covers(w) else { return };
        let s = &w.shown[b];
        let mut on = vec![false; s.solid.faces.len()];
        for f in &l { on[*f] = true; }
        loop {
            let mut more = false;
            for e in s.seen.mesh.edges.iter().filter(|e| !e.sharp) { let [x, y] = e.faces.map(|f| f as usize); if x < on.len() && y < on.len() && on[x] != on[y] { (on[x], on[y], more) = (true, true, true); } }
            if !more { break; }
        }
        let n = on.iter().filter(|x| **x).count() - l.len();
        let all: Vec<Face> = on.iter().enumerate().filter(|x| *x.1).map(|x| s.solid.faces[x.0]).collect();
        if n == 0 { self.tell(say!("Nothing else joins them smoothly"), None); return; }
        self.cloth_put(|q| q.faces = all);
        self.tell_done(say!("{n} face more|{n} faces more"));
    }
    /// Takes a face or leaves it out.
    pub fn cloth_face(&mut self, b: usize, i: usize) {
        let Some(w) = self.work() else { return };
        let Some((at, l)) = covers(w) else { return };
        let s = &w.shown[b];
        if s.solid.body.mesh().is_some() { self.tell(say!("A mesh has no faces to lay flat. Mesh to solid makes them first"), None); return; }
        let Some(f) = s.solid.faces.get(i).copied() else { return };
        let whole = w.part.cloth.faces.is_empty() || at != b;
        let mut faces: Vec<Face> = if whole { vec![f] } else { l.iter().filter(|k| **k != i).map(|k| s.solid.faces[*k]).collect() };
        if !whole && !l.contains(&i) { faces.push(f); }
        // none is the same as all, which nobody expects who leaves the last one out
        if faces.is_empty() { self.tell(say!("This is the last face. Whole body takes all of them"), Some((say!("Whole body"), crate::kit::act(|a| a.cloth_all())))); return; }
        self.cloth_put(|q| (q.faces, q.body) = (faces, None));
    }
    /// Cuts an edge open or joins it again.
    pub fn cloth_edge(&mut self, b: usize, e: usize, at: Vec3) {
        let Some(d) = self.cloths().and_then(|p| p.done.clone()).filter(|d| self.work().is_some_and(|w| w.shown.get(b).is_some_and(|s| s.solid.id == d.laid.body))) else { self.tell(say!("Wait until it lies flat"), None); return };
        if e >= d.laid.edges { if let Some(i) = d.seam_at(at) { self.cloth_drop(i); } return; }
        let of = self.work().map(|w| w.shown[b].seen.mesh.edges[e].faces);
        if of.is_none_or(|f| !f.iter().all(|f| d.laid.faces.contains(&(*f as usize)))) { self.tell(say!("This edge is the border already. Seams lie between two faces that are covered"), None); return; }
        let Some(name) = self.work().and_then(|w| w.edge_name(b, e)) else { return };
        if !self.cloth_own() { return; }
        let had = self.work().map(|w| w.part.cloth.edges.iter().position(|x| w.find_edge(x) == Some((b, e)))).unwrap_or_default();
        self.cloth_put(|q| if let Some(i) = had { q.edges.remove(i); } else { q.edges.push(name); });
    }
    /// What a seam of the pattern is on the part.
    fn cloth_line(&self, seam: usize) -> Vec<On> {
        let Some(d) = self.cloths().and_then(|p| p.done.as_ref()) else { return vec![] };
        let (Some(s), sk) = (d.sewn.seams.get(seam), &d.laid.p.skin) else { return vec![] };
        let mut l: Vec<u32> = s.sides.iter().filter_map(|e| sk.on.get(&app_flat::skin::key(e.0, e.1)).copied()).collect();
        l.sort_unstable();
        l.dedup();
        l.into_iter().map(|n| sk.lines[n as usize].is).collect()
    }
    /// Drawn seams that lie where nothing is covered.
    pub fn cloth_lost(&mut self) {
        let Some(l) = self.cloths().and_then(|p| p.done.as_ref()).map(|d| d.laid.p.lost.clone()) else { return };
        self.cloth_put(|q| { let mut i = 0; q.cuts.retain(|_| { i += 1; !l.contains(&(i - 1)) }); });
    }
    /// Takes a seam away. A drawn line may hold several of them: the others stay.
    pub fn cloth_drop(&mut self, seam: usize) {
        let Some(d) = self.cloths().and_then(|p| p.done.clone()) else { return };
        let lines = self.cloth_line(seam);
        if lines.is_empty() || !self.cloth_own() { return; }
        let b = self.work().and_then(covers).map(|c| c.0);
        let gone: Vec<bool> = self.work().map_or(vec![], |w| w.part.cloth.edges.iter().map(|x| w.find_edge(x).is_some_and(|e| Some(e.0) == b && lines.contains(&On::Edge(e.1 as u32)))).collect());
        let rest: Vec<(usize, Vec<Cut>)> = lines.iter().filter_map(|l| match l { On::Cut(k) => Some((*k as usize, d.rest(seam, *k))), _ => None }).collect();
        self.cloth_put(|q| {
            let mut i = 0;
            q.edges.retain(|_| { i += 1; !gone.get(i - 1).copied().unwrap_or(false) });
            for (k, l) in rest {
                let mut l = l.iter().map(drawn);
                // others may end at it, so its place is kept
                if let Some(c) = q.cuts.get_mut(k) { match l.next() { Some(n) => *c = n, None => c.shut = true } }
                q.cuts.extend(l);
            }
            while q.cuts.last().is_some_and(|c| c.shut) { q.cuts.pop(); }
        });
        if let Some(p) = &mut self.cloth { p.sel = None; }
    }
    /// A seam all around, in a plane across an axis. Through the place that was clicked, else through the middle.
    pub fn cloth_slice(&mut self, up: Vec3) {
        let Some(p) = self.cloths() else { return };
        let Some(d) = p.done.clone() else { self.tell(say!("Wait until it lies flat"), None); return };
        let at = p.from.or_else(|| { let b = kern_math::Aabb3::from_points(d.laid.p.skin.at.iter().copied()); (!b.is_empty()).then(|| b.center()) });
        let Some(at) = at else { return };
        self.cloth_add(Cut { at, up, from: None, to: None, shut: false }, &d.laid.p.skin);
    }
    /// A new seam, if it meets something.
    fn cloth_add(&mut self, c: Cut, s: &Skin) {
        if let Some(p) = &mut self.cloth { p.from = None; }
        if s.clone().slice(&c, On::Cut(u32::MAX), &|_| false).is_none() { self.tell(say!("This seam does not lie on the faces that are covered"), None); self.cloth_marks(); return; }
        if !self.cloth_own() { return; }
        self.cloth_put(|q| q.cuts.push(drawn(&c)));
    }
    /// The next end of a seam that is drawn.
    pub fn cloth_spot(&mut self, at: Vec3) {
        let Some(p) = &mut self.cloth else { return };
        let Some(d) = p.done.clone() else { self.tell(say!("Wait until it lies flat"), None); return };
        let s = &d.laid.p.skin;
        let Some((_, q, n)) = s.nearest(at).filter(|q| q.1.dist(at) < 0.5 + 1e-3 * s.area().sqrt()) else { self.tell(say!("Seams are drawn on the faces that are covered"), None); return };
        let Some(a) = p.from else { p.from = Some(q); self.dirty = true; return };
        if a.dist(q) < 1e-3 * s.area().sqrt() { p.from = None; self.dirty = true; return; }
        let m = s.nearest(a).map_or(n, |x| x.2);
        // ends on opposite sides say nothing about the way between them
        let up = if (n + m).norm() > 0.2 { n + m } else { (q - a).any_perp().unwrap_or(n) };
        match Cut::line(a, q, up) { Some(c) => self.cloth_add(c, s), None => p.from = None }
    }

    // ---- the pointer and the keys ----
    pub fn cloth_on_stage(&mut self, r: &Raw) -> bool {
        let Some(p) = self.cloths() else { return false };
        if self.tool().is_some() { return false; }
        let (flat, hand) = (p.flat, p.hand);
        if flat { return self.cloth_on_flat(r); }
        match r {
            Raw::Move(p, _) => { self.cloth_hover(*p); true }
            Raw::Up(d) if d.phase != Phase::Stop && self.grab.is_some_and(|g| !g.moved && !g.tool) => {
                self.grab = None;
                self.dirty = true;
                if d.button != 0 { return true; }
                match hand {
                    Hand::Faces => if let Some((b, i)) = self.work().and_then(|w| w.under(d.at, false, false)).and_then(|u| Some((u.body, u.face?))) { self.cloth_face(b, i); },
                    Hand::Seams => if let Some((b, e, at)) = self.work().and_then(|w| w.under_line(d.at)) { self.cloth_edge(b, e, at); },
                    Hand::Draw => { let at = self.work().and_then(|w| w.under_line(d.at).map(|l| l.2).or_else(|| Some(w.under(d.at, false, false)?.at))); if let Some(at) = at { self.cloth_spot(at); } }
                }
                true
            }
            _ => false,
        }
    }
    fn cloth_hover(&mut self, at: Pt) {
        self.at = Some(at);
        self.still = true;
        let t = self.t;
        let Some(hand) = self.cloths().map(|p| p.hand) else { return };
        let Some(w) = self.work_mut() else { return };
        if w.flight.is_some() { return; }
        let (line, face) = (if hand == Hand::Faces { None } else { w.under_line(at) }, w.under(at, false, false));
        // a seam under the pointer lights up, a face only where faces are taken
        let hot = if hand == Hand::Faces { face.as_ref().map(|f| (f.body, None, f.face)) } else { line.map(|l| (l.0, Some(l.1), None)) };
        let was = w.hot_line;
        let old = w.hot.as_ref().and_then(|h| h.face.map(|f| (h.body, None, Some(f))));
        w.hot_line = line.map(|l| (l.0, l.1));
        let spot = face.as_ref().map(|f| (f.body, f.at));
        w.hot = if hand == Hand::Faces { face } else { None };
        if w.hot_line != was || hand == Hand::Faces && old != hot { w.paint(t, false); }
        let body = spot.and_then(|(b, p)| Some((w.shown.get(b)?.solid.id, p)));
        let read = self.cloths().and_then(|p| p.done.as_ref()).zip(body).filter(|(d, b)| d.laid.body == b.0).and_then(|(d, (_, q))| {
            let on = self.work()?.under(at, false, false)?.face?;
            if !d.laid.faces.contains(&on) { return None; }
            let (i, s) = d.laid.at(q)?;
            let name = d.cloth(i).map(|c| d.sewn.cloths[c].name.clone());
            Some(match s { Some(s) => strain_say(&s, d.how(), name.as_deref()), None => say!("This piece cannot lie flat yet") })
        });
        let Some(p) = &mut self.cloth else { return };
        if read != p.read || p.from.is_some() || p.read.is_some() { p.read = read; self.still = false; }
    }
    fn cloth_on_flat(&mut self, r: &Raw) -> bool {
        match *r {
            Raw::Move(q, _) => { let hot = self.cloth_under(self.cloth_at(q)); self.at = Some(q); self.still = true; let hot = match hot { Some(Pick::Piece(i)) => Some(i), _ => None }; if let Some(p) = &mut self.cloth && p.hot != hot { p.hot = hot; self.still = false; } }
            Raw::Leave => { self.at = None; if let Some(p) = &mut self.cloth { p.hot = None; } }
            Raw::Wheel(q, by, m) => {
                let k = (by.clamp(-160.0, 160.0) * if m.ctrl { 0.006 } else { 0.0016 }).exp();
                let k = if self.set.steer.flips() && !m.ctrl { k } else { 1.0 / k };
                let (e, at, mid) = (self.cloth_eye(), self.cloth_at(q), self.stage().mid());
                let to = (e.k * k).clamp(0.005, 400.0);
                if let Some(p) = &mut self.cloth { p.eye = Some(Eye { k: to, c: pt(at.x as f32 - (q.x - mid.x) / to, at.y as f32 + (q.y - mid.y) / to) }); }
            }
            Raw::Down(_) => { (self.menu, self.live) = (None, None); self.stop_typing(); let c = self.cloth_eye().c; if let Some(p) = &mut self.cloth { p.pull = Some(c); } self.still = true; }
            Raw::Drag(d) => if d.moved { let e = self.cloth_eye(); if let Some(p) = &mut self.cloth && let Some(c) = p.pull { let by = d.at - d.from; p.eye = Some(Eye { k: e.k, c: pt(c.x - by.x / e.k, c.y + by.y / e.k) }); } },
            Raw::Up(d) => { let hit = self.cloth_under(self.cloth_at(d.at)); if let Some(p) = &mut self.cloth { p.pull = None; if !d.moved && d.button == 0 { p.sel = if p.sel == hit { None } else { hit }; } } self.dirty = true; }
        }
        true
    }
    // the flat picture: up is up there, down in the window
    fn cloth_size(&self) -> Vec2 { self.cloths().and_then(|p| p.done.as_ref()).map_or(Vec2::new(100.0, 100.0), |d| d.size) }
    pub fn cloth_eye(&self) -> Eye { let (r, s) = (self.stage(), self.cloth_size()); let k = ((r.w - 70.0) / s.x.max(1.0) as f32).min((r.h - 130.0) / s.y.max(1.0) as f32).clamp(0.005, 400.0); self.cloths().and_then(|p| p.eye).unwrap_or(Eye { k, c: pt(s.x as f32 * 0.5, s.y as f32 * 0.5 - 18.0 / k) }) }
    pub fn cloth_seen(&self, p: Vec2) -> Pt { let (r, e) = (self.stage(), self.cloth_eye()); let m = r.mid(); pt(m.x + (p.x as f32 - e.c.x) * e.k, m.y - (p.y as f32 - e.c.y) * e.k) }
    pub fn cloth_at(&self, p: Pt) -> Vec2 { let (r, e) = (self.stage(), self.cloth_eye()); let m = r.mid(); Vec2::new(f64::from(e.c.x + (p.x - m.x) / e.k), f64::from(e.c.y - (p.y - m.y) / e.k)) }
    pub fn cloth_fit(&mut self) { if let Some(p) = &mut self.cloth { p.eye = None; } self.dirty = true; }
    fn cloth_under(&self, at: Vec2) -> Option<Pick> {
        let d = self.cloths()?.done.as_ref()?;
        let near = 7.0 / f64::from(self.cloth_eye().k);
        let far = |l: &[Vec2]| l.windows(2).map(|w| { let v = w[1] - w[0]; let k = ((at - w[0]).dot(v) / v.dot(v).max(1e-300)).clamp(0.0, 1.0); (w[0] + v * k).dist(at) }).fold(f64::INFINITY, f64::min);
        let side = d.sides.iter().flatten().map(|s| (far(&s.1), s.0)).filter(|s| s.0 < near).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some(s) = side { return Some(Pick::Seam(s.1)); }
        d.sewn.cloths.iter().zip(&d.at).position(|(c, o)| c.cut.holds(at - *o)).map(Pick::Piece)
    }
    pub fn cloth_key(&mut self, k: &str) -> Option<bool> {
        let (flat, sel) = { let p = self.cloths()?; (p.flat, p.sel) };
        if self.tool().is_some() { return None; }
        Some(match k {
            "Space" => { self.cloth_flat(!flat); true }
            "F" => { self.cloth_hand(Hand::Faces); true }
            "S" => { self.cloth_hand(Hand::Seams); true }
            "D" => { self.cloth_hand(Hand::Draw); true }
            "P" => { self.cloth_propose(); true }
            "Del" | "Backspace" => if let Some(Pick::Seam(i)) = sel { self.cloth_drop(i); true } else { false },
            "F6" | "Home" | "0" if flat => { self.cloth_fit(); true }
            "X" if !flat => { self.start("section"); true }
            "F6" | "Home" | "0" | "?" | "F1" | "Tab" | "N" => return None,
            _ => false,
        })
    }
    pub fn cloth_escape(&mut self) -> bool {
        if self.cloths().is_none() || self.tool().is_some() { return false; }
        let Some(p) = &mut self.cloth else { return false };
        if p.from.take().is_some() { self.dirty = true; return true; }
        if p.sel.is_some() { self.cloth_pick(None); return true; }
        self.close_cloth();
        true
    }

    // ---- the work ----
    pub fn cloth_tick(&mut self) -> bool {
        if self.cloths().is_none() { return false; }
        let ready = self.work().is_some_and(|w| w.have == w.no && !w.quick && !w.pale) && !self.worker.building();
        if !ready { if let Some(r) = self.cloth.as_mut().and_then(|p| p.run.take()) { r.stop.store(true, Relaxed); } return false; }
        let Some(q) = self.work().and_then(Ask::of) else { self.close_cloth(); return false };
        let key = q.key();
        let clock = self.clock;
        let Some(p) = &mut self.cloth else { return false };
        if p.no.as_ref().is_some_and(|n| n.0 != key.0) { p.no = None; self.dirty = true; }
        let same = p.done.as_ref().is_some_and(|d| d.lay == key.0);
        let have = same && p.done.as_ref().is_some_and(|d| d.sew == key.1) || p.no.is_some();
        if let Some(r) = &p.run && (have || r.key != key) { r.stop.store(true, Relaxed); p.run = None; }
        if !have && p.run.is_none() {
            let stop = Arc::new(AtomicBool::new(false));
            p.run = Some(Run { key: key.clone(), stop: stop.clone(), since: clock });
            let (work, old) = (p.work, p.done.as_ref().filter(|_| same).map(|d| d.laid.clone()));
            self.dirty = true;
            self.worker.quiet(move || {
                let got: Result<Option<Done>, Said> = (|| {
                    if let Some(l) = old { let s = sew(&l.p.skin, &l.p.laid, &q.sewing); return Ok(Some(Done::new(key.clone(), l, s))); }
                    let i = app_engine::skin::skin(&q.body, &q.faces)?;
                    if i.tri.is_empty() { return Err(say!("There is nothing to lay flat on these faces")); }
                    let halt = stop.clone();
                    let Some(mut p) = app_flat::pattern(&i, &Order { how: q.how, sewing: q.sewing, own: q.own.clone(), folds: q.folds, fixed: q.fixed.clone(), stop: &move || halt.load(Relaxed) }) else { return Ok(None) };
                    let s = std::mem::take(&mut p.sewn);
                    Ok(Some(Done::new(key.clone(), Arc::new(Laid::new(p, q.name, &q.whole, q.faces.clone())), s)))
                })();
                move |a: &mut App| {
                    let Some(p) = a.cloth.as_mut().filter(|p| p.work == work && p.run.as_ref().is_some_and(|r| Arc::ptr_eq(&r.stop, &stop))) else { return };
                    p.run = None;
                    match got { Ok(Some(d)) => { p.done = Some(Arc::new(d)); (p.sel, p.hot) = (None, None); } Ok(None) => {} Err(e) => { p.no = Some((key.0.clone(), e)); p.done = None; } }
                    a.dirty = true;
                    a.cloth_tick();
                    // what the pointer reads belongs to the result before
                    if let Some(p) = &mut a.cloth { p.read = None; }
                    if let Some(at) = a.at.filter(|_| a.cloths().is_some_and(|p| !p.flat)) { a.cloth_hover(at); }
                }
            });
        }
        self.cloth_show();
        false
    }
    pub fn cloth_wake(&self) -> Option<f64> { self.cloths()?.run.as_ref().map(|_| self.clock + 100.0) }
    /// So long it has been at work, in seconds.
    pub fn cloth_since(&self) -> Option<f64> { Some((self.clock - self.cloths()?.run.as_ref()?.since) / 1000.0) }
    pub fn cloth_busy(&self) -> bool { !self.stuck() && self.cloths().is_some_and(|p| p.run.is_some() || p.done.is_none() && p.no.is_none()) }
    /// The colours on the part, and the seams.
    fn cloth_show(&mut self) {
        let t = self.t;
        let (Some(w), Some(p)) = (self.here.and_then(|id| self.works.iter_mut().find(|w| w.id == id)), self.cloth.as_mut()) else { return };
        let at = p.done.as_ref().and_then(|d| Some((w.shown.iter().position(|s| s.solid.id == d.laid.body && s.seen.mesh.edges.len() == d.laid.edges && s.seen.mesh.faces == d.laid.mesh.faces)?, d.laid.clone())));
        let mut again = false;
        for b in 0..w.shown.len().min(w.scene.items.len()) {
            let d = at.as_ref().filter(|a| a.0 == b).map(|a| &a.1);
            let mesh = d.map_or(&w.shown[b].seen.mesh, |d| &d.mesh).clone();
            let i = &mut w.scene.items[b];
            if i.mesh.id != mesh.id { i.set_mesh(mesh); again = true; }
            let mode = if d.is_some() { Mode::Values } else { Mode::Normal };
            let faint = at.as_ref().is_some_and(|a| a.0 != b);
            if i.bent.as_ref().map(|b| b.id) != d.map(|d| d.bent.id) || i.mode != mode || i.faint != faint { i.bent = d.map(|d| d.bent.clone()); (i.mode, i.swell, i.low, i.top) = (mode, 0.0, 0.0, 1.0); i.faint = faint; w.moved = true; self.dirty = true; }
        }
        let now = at.as_ref().map(|a| a.1.mesh.id);
        if again || p.shown != now { p.shown = now; self.cloth_marks(); if let Some(w) = self.work_mut() { w.paint(t, true); } }
    }
    fn cloth_marks(&mut self) {
        self.dirty = true;
        let t = self.t;
        // the two sides of the seam that is picked
        let picked = match self.cloths().and_then(|p| p.sel) { Some(Pick::Seam(i)) => self.cloth_line(i), _ => vec![] };
        let (Some(w), Some(p)) = (self.here.and_then(|id| self.works.iter_mut().find(|w| w.id == id)), self.cloth.as_ref()) else { return };
        w.seams.clear();
        if let Some(d) = &p.done && let Some(b) = w.shown.iter().position(|s| s.solid.id == d.laid.body) {
            let on = |e: usize| picked.iter().any(|s| match *s { On::Edge(n) => e == n as usize, On::Cut(k) => e >= d.laid.edges && d.laid.cuts[e - d.laid.edges] == k as usize });
            w.seams = d.laid.open().map(|e| (b, e, if on(e) { t.blue } else { t.green })).collect();
        }
        if p.hand != Hand::Faces { (w.hot, w.hot_line) = (None, None); }
        w.paint(t, false);
    }

    // ---- numbers ----
    pub fn cloth_info(&self, k: &str) -> Option<Info> {
        let q = self.cloth_asked()?;
        let i = |value: f64, kind, min, max, name: Said| Some(Info { value, sign: "", kind, min, max, sum: None, drives: None, name });
        let [thick, give, lean, allow, hem] = numbers(q);
        match k {
            "cloth thick" => i(thick, Is::Length, 0.0, 50.0, say!("Thickness")), "cloth give" => i(give, Is::Percent, 0.1, 100.0, say!("May stretch")), "cloth lean" => i(lean, Is::Angle, 0.1, 60.0, say!("Threads may lean")),
            "cloth allow" => i(allow, Is::Length, 0.0, 100.0, say!("Seam allowance")), "cloth hem" => i(hem, Is::Length, 0.0, 200.0, say!("Hem")), "cloth marks" => i(q.marks, Is::Length, 0.0, 1000.0, say!("From mark to mark")), "cloth turn" => i(q.turn, Is::Angle, -180.0, 180.0, say!("Thread turned by")),
            _ => None,
        }
    }
    pub fn cloth_number(&mut self, k: &str, v: f64) { self.cloth_change(|q| match k { "cloth thick" => q.thick = v, "cloth give" => q.give = v, "cloth lean" => q.lean = v, "cloth allow" => q.allow = v, "cloth hem" => q.hem = v, "cloth marks" => q.marks = v, "cloth turn" => q.turn = v, _ => {} }); }

    // ---- files ----
    pub fn cloth_paper(&self) -> Paper { let n = self.cloth_asked().map_or("", |q| &q.paper); Paper::ALL.into_iter().find(|p| p.name() == n).unwrap_or_default() }
    fn cloth_name(&self) -> String { plain!("{} pattern", crate::files::safe(&self.work().map_or_else(|| ecad_say::word!("Part").to_string(), |w| w.part.name.clone()))) }
    /// The pattern, if it is finished and can be cut out.
    pub fn cloth_ready(&self) -> Option<&Arc<Done>> { self.cloths().filter(|p| p.run.is_none() && p.no.is_none())?.done.as_ref().filter(|d| !d.sewn.cloths.is_empty()) }
    /// The file of this kind. Errors say what to do about it.
    pub fn cloth_file(&self, end: &str) -> Result<Vec<u8>, Said> {
        let d = self.cloth_ready().ok_or(say!("Nothing lies flat yet"))?;
        Ok(match end {
            "dxf" => app_flat::file::dxf(&d.sewn).into_bytes(), "svg" => app_flat::file::svg(&d.sewn).into_bytes(),
            _ => app_flat::file::print(&d.sewn, self.cloth_paper(), &self.work().map_or(String::new(), |w| w.part.name.clone())).ok_or(say!("That takes more than 400 pages. Choose larger paper, or save a DXF"))?,
        })
    }
    pub fn cloth_save(&mut self, end: &'static str) {
        if self.cloth_busy() { self.tell(say!("Wait until it lies flat"), None); return; }
        if self.cloth_ready().is_none() { self.tell(say!("No piece lies flat yet. Add a seam first"), None); return; }
        let name = format!("{}.{end}", self.cloth_name());
        crate::dialog::save(self, say!("Save the pattern"), Said::name(name), (match end { "pdf" => "PDF", "svg" => "SVG", _ => "DXF" }, end), move |a, p| a.cloth_save_to(&p, end));
    }
    pub fn cloth_save_to(&mut self, p: &Path, end: &str) {
        let left = self.cloths().and_then(|q| q.done.as_ref()).map_or(0, |d| d.laid.p.stuck());
        match self.cloth_file(end).and_then(|b| app_doc::file::replace(p, &b)) {
            Ok(()) => { let q = p.to_path_buf(); let at = crate::files::short(p); let told = if left > 0 { say!("Saved in {at}. {n} piece is missing, for it cannot lie flat|Saved in {at}. {n} pieces are missing, for they cannot lie flat", n = left) } else { say!("Saved in {at}") }; self.tell(told, Some((say!("Show it"), crate::kit::act(move |a| a.show_file(&q))))); }
            Err(e) => self.tell(say!("It could not be saved: {e}"), None),
        }
    }
    /// The pieces go onto sheets or a roll.
    pub fn cloth_nest(&mut self) {
        let Some(d) = self.cloth_ready().cloned() else { self.tell(say!("Wait until it lies flat"), None); return };
        self.close_cloth();
        self.open_nest();
        self.nest_cloth(d);
    }
}
/// What a place is asked, in words.
fn strain_say(s: &app_flat::Strain, how: &app_flat::Stuff, name: Option<&str>) -> Said {
    let w = 100.0 * s.worst(how);
    let mut l = vec![if w.abs() < 0.05 { say!("Lies as it is") } else if w > 0.0 { say!("Stretched by {} %", fmt(w, 1)) } else { say!("Shrunk by {} %", fmt(-w, 1)) }];
    if !how.law.even && s.slant.to_degrees() > 0.5 { l.push(say!("threads lean {}°", fmt(s.slant.to_degrees(), 1))); }
    if let Some(n) = name { l.push(say!("piece {n}")); }
    Said::join(l, ", ")
}
/// Everything the page says, as text, and the files if a folder is given.
pub fn report(a: &App, dir: Option<&Path>) -> Result<String, String> {
    let p = a.cloths().ok_or(ecad_say::code("no part is open, or nothing in it can be laid flat"))?;
    if let Some(e) = p.fault() { return Err(e.english().to_string()); }
    let d = p.done.as_ref().ok_or(ecad_say::code("it does not lie flat yet"))?;
    let (q, k) = (&d.laid.p, a.cloth_kind());
    let (most, least) = q.strain();
    let mut s = plain!("{}: {}, {}\n", k.name.english(), say!("{n} piece|{n} pieces", n = d.sewn.cloths.len()).english(), say!("{n} seam|{n} seams", n = d.sewn.seams.len()).english());
    let _ = writeln!(s, "stretched by {} %, shrunk by {} %, it may be {} %", fmt(100.0 * most, 2), fmt(-100.0 * least, 2), fmt(100.0 * d.how().give, 2));
    if !d.how().law.even { let _ = writeln!(s, "threads lean {}°, they may {}°", fmt(q.slant().to_degrees(), 1), fmt(d.how().lean.to_degrees(), 1)); }
    for c in &d.sewn.cloths { let b = c.cut.bounds().size(); let _ = writeln!(s, "piece {}: {} × {} mm", c.name, fmt(b.x, 1), fmt(b.y, 1)); }
    for m in &d.sewn.seams { let _ = writeln!(s, "seam {}: {} mm and {} mm", m.name, fmt(m.long[0], 2), fmt(m.long[1], 2)); }
    for n in points(d, k) { let _ = writeln!(s, "{}: {}. {}", if n.bad { "no" } else { "look" }, n.say.english(), n.why.english()); }
    if let Some(dir) = dir {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        for end in ["pdf", "dxf", "svg"] { let f: PathBuf = dir.join(format!("{}.{end}", a.cloth_name())); app_doc::file::replace(&f, &a.cloth_file(end).map_err(String::from)?)?; let _ = writeln!(s, "{}", f.display()); }
    }
    Ok(s)
}
