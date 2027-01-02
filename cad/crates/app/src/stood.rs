//! An assembly on the page that asks what it stands. While that page is open the visible bodies stand there in their places as those of a
//! part do (`Work::shown`), so faces are pointed at, coloured and bent the same way. What each of them is lies beside it in `Work::bench`.
use ecad_say::{Said, say};
use crate::app::App;
use crate::asm::{Asm, Piece};
use crate::work::Work;
use crate::worker::Shown;
use app_doc::Part;
use app_doc::app_joint::{CompId, Kind};
use app_doc::norms::Make;
use app_doc::steps::On;
use app_trial::Stock;
use kern_math::{Transform, Vec3};
use std::collections::HashMap;
use std::sync::Arc;

/// What stands there as the body with the same number in `Work::shown`.
#[derive(Clone)]
pub struct Stood {
    pub comp: CompId,
    /// Its number among the pieces of the assembly.
    pub piece: usize,
    pub name: String, pub material: String,
    /// The part it belongs to, where a material is chosen for it.
    pub of: u32,
    /// A screw or a bearing counts as something simpler. `spare`: a ball or a ring that belongs to one and does not count by itself.
    pub stock: Option<Stock>, pub spare: bool,
    was: (u64, Transform),
}

/// Where a piece is in the assembly.
fn place(a: &Asm, p: &Piece) -> Transform { p.local.then(&a.doc.mech.world(p.comp).transform()) }

/// A standard part as the question takes it, at its place in its part.
fn stock(make: Make, len: f64, t: &Transform) -> Option<Stock> {
    let (o, z) = (t.point(Vec3::ZERO), t.direction(Vec3::Z));
    let (o, z) = ([o.x, o.y, o.z], [z.x, z.y, z.z]);
    let screw = |q: &app_doc::tables::Screw, wide: f64, high: f64, cone: bool| Some(Stock::Screw { o, z, d: q.d, pitch: q.pitch, len, wide, high, cone });
    match make {
        Make::Cap { q, .. } => screw(q, q.head.0, q.head.1, false),
        Make::Button { q, w, k, .. } => screw(q, w, k, false),
        Make::Hex { q, s, k } => screw(q, s, k, false),
        Make::Sunk { q, sharp, .. } => screw(q, sharp, 0.0, true),
        Make::Ball { d, w, b } => Some(Stock::Bearing { o, z, d, w, b }),
        _ => None,
    }
}

impl App {
    /// The bodies of an assembly in their places. `old` ones are kept where nothing changed, so that their answers still fit.
    pub fn bench_of(&self, a: &Asm, old: (&[Shown], &[Stood])) -> (Vec<Shown>, Vec<Stood>) {
        let norms: HashMap<u32, &Part> = self.works.iter().filter(|w| w.asm.is_none() && w.part.is_norm().is_some()).map(|w| (w.id, &w.part)).collect();
        let list = a.pieces.iter().enumerate().filter(|(_, p)| !p.is().hide && !a.doc.hidden(p.comp));
        list.zip(a.placed()).map(|((i, p), said)| {
            let (f, t) = (p.is(), place(a, p));
            let was = (f.shown.seen.mesh.id, t);
            let norm = norms.get(&p.which.0).filter(|_| p.which.1.is_none()).and_then(|q| { let (_, n) = q.is_norm()?; Some((*q, n, n.make()?)) });
            let own = norm.and_then(|(q, n, m)| {
                let zero = |v: &app_doc::steps::Num| q.values().num(v).is_ok_and(|v| v == 0.0);
                if n.on == On::Top && !n.flip && zero(&n.x) && zero(&n.y) { stock(m, q.values().num(&n.len).unwrap_or(0.0), &t) } else { None }
            });
            let ball = matches!(own, Some(Stock::Bearing { .. }));
            let spare = ball && p.body > 0;
            let stood = Stood { comp: p.comp, piece: i, name: said.name, material: f.material.clone(), of: p.which.0, stock: own.filter(|_| !spare), spare, was };
            let had = old.1.iter().position(|o| o.was == was && o.comp == p.comp);
            let shown = had.and_then(|k| old.0.get(k).cloned()).unwrap_or_else(|| {
                let s = &f.shown;
                let mut solid = s.solid.clone();
                solid.faces = Arc::new(solid.faces.iter().map(|q| { let v = t.point(Vec3::new(q.near[0], q.near[1], q.near[2])); app_doc::Face { comp: p.comp.number(), near: [v.x, v.y, v.z], ..*q } }).collect());
                Shown { seen: Arc::new(s.seen.moved(&s.solid.body, &t)), solid, chains: s.chains.clone() }
            });
            (shown, stood)
        }).unzip()
    }
    /// Keeps what stands there as the assembly is now. True if something is new.
    pub fn bench_tick(&mut self) -> bool {
        if self.test().is_none() || !self.shapes_ready() { return false; }
        let Some(w) = self.work() else { return false };
        let Some(a) = &w.asm else { return false };
        let list = || a.pieces.iter().enumerate().filter(|(_, p)| !p.is().hide && !a.doc.hidden(p.comp));
        if w.benched && list().count() == w.bench.len() && list().zip(&w.bench).all(|((i, p), b)| i == b.piece && p.comp == b.comp && p.is().material == b.material && b.was == (p.is().shown.seen.mesh.id, place(a, p))) { return false; }
        let (shown, bench) = self.bench_of(a, (&w.shown, &w.bench));
        let t = self.t;
        let Some(w) = self.work_mut() else { return false };
        (w.shown, w.bench, w.benched) = (shown, bench, true);
        w.hot = None;
        w.dress(t);
        w.paint(t, true);
        self.dirty = true;
        true
    }
}

impl Work {
    /// The assembly whose pieces stand on the stage. Not while its bodies are looked at like those of a part.
    pub fn mounts(&self) -> Option<&Asm> { self.asm.as_deref().filter(|_| !self.benched) }
    /// The bench is cleared, and the assembly stands there as before.
    pub fn leave_bench(&mut self) { if self.benched { self.benched = false; self.bench.clear(); self.shown.clear(); self.scene.items.clear(); self.sel.clear(); self.hot = None; } }
    /// Takes these bodies off the stage for a while, and brings back those from before.
    pub fn put_aside(&mut self, l: Vec<usize>) {
        if l.is_empty() && self.aside.is_empty() { return; }
        for i in self.aside.iter().filter(|i| !l.contains(i)) { if let (Some(s), Some(q)) = (self.shown.get(*i), self.scene.items.get_mut(*i)) { q.visible = !self.part.look(s.solid.id).hide; } }
        for i in &l { if let Some(q) = self.scene.items.get_mut(*i) { q.visible = false; } }
        self.aside = l;
        self.moved = true;
    }
    /// What the body with this number on the stage is made of, and what it is called.
    pub fn made_of(&self, i: usize) -> &str { match self.bench.get(i) { Some(b) => &b.material, None => self.part.material_of(self.shown[i].solid.id) } }
    pub fn called(&self, i: usize) -> Said { match self.bench.get(i) { Some(b) => Said::name(b.name.clone()), None => self.body_name(self.shown[i].solid.id) } }
    /// Whether a body does not count here: hidden, or a surface with nothing in it.
    pub fn idle(&self, i: usize) -> bool { let s = &self.shown[i]; s.solid.body.sheet || match self.bench.get(i) { Some(b) => b.spare, None => self.part.look(s.solid.id).hide } }
}

/// The joints that turn, with the bodies on their two sides by their numbers in `which`: its number and name, a place on its line and where that goes.
pub fn hinges(a: &Asm, bench: &[Stood], which: &[usize]) -> Vec<(u32, Said, [Vec<usize>; 2], Vec3, Vec3)> {
    let m = &a.doc.mech;
    m.joints().iter().filter(|j| j.on && matches!(j.kind, Kind::Turning | Kind::Cylinder)).map(|j| {
        let of = |c: CompId| -> Vec<usize> { which.iter().enumerate().filter(|(_, w)| m.is_in(bench[**w].comp, c)).map(|w| w.0).collect() };
        let t = m.world(j.a.on).transform();
        let o = t.point(j.a.at);
        (j.id.number(), if j.name.is_empty() { say!("a joint") } else { Said::name(j.name.clone()) }, [of(j.a.on), of(j.b.on)], o, t.point(j.a.at + j.a.z) - o)
    }).collect()
}

/// The bodies that a joint lets move against each other, by their numbers in `which`.
pub fn moves(a: &Asm, bench: &[Stood], which: &[usize]) -> Vec<(usize, usize)> {
    let m = &a.doc.mech;
    let mut out = vec![];
    for j in m.joints().iter().filter(|j| j.on && j.kind != Kind::Rigid) {
        let of = |c: CompId| -> Vec<usize> { which.iter().enumerate().filter(|(_, w)| m.is_in(bench[**w].comp, c)).map(|w| w.0).collect() };
        let (x, y) = (of(j.a.on), of(j.b.on));
        for p in &x { for q in &y { let k = (*p.min(q), *p.max(q)); if p != q && !out.contains(&k) { out.push(k); } } }
    }
    out
}
