//! The page that lays flat parts onto sheets for a laser, a torch or a jet of water. It finds what is flat by itself, one lot for each
//! material and thickness, looks for the best places beside the window, and writes the files for the machine.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::fmt;
use crate::num::Info;
use crate::paper::Eye;
use app_doc::materials::{Group as Family, material};
use app_doc::steps::Kind as Is;
use app_engine::cutout::{Care, Cutout, cutout};
use app_engine::metal::{Bit, Metal, points};
use app_nest::cut::{Bill, Bridges, Job, Kind, Machine, Process, Stuff, bill, job};
use app_nest::file::{self, For};
use app_nest::{Ask, Nest, Part, Ring, Stock, Turn, Watch, Way, nest};
use app_sketch::Piece;
use app_ui::el::Raw;
use app_ui::geom::{Pt, pt};
use kern_math::Vec2;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Off the true line at most, where it is no arc.
const TOL: f64 = 0.01;
/// So long the cutter takes for a sheet in the window, ms.
const SHOWN: f64 = 14_000.0;

/// How it is shown: what is filled, and the lines.
pub struct Look { pub tri: Vec<[Vec2; 3]>, pub rings: Vec<Vec<Vec2>>, pub marks: Vec<Vec<Vec2>> }
/// One flat part.
pub struct Flat { pub id: u64, pub name: Said, pub material: String, pub cut: Cutout, pub part: Part, pub count: usize, pub grams: f64, pub look: Look, /** The middle of its widest place, and how wide that is. */ free: (Vec2, f64), bends: Vec<Way>, /** Screws, pins and the like, that nobody cuts out of a sheet. */ bought: bool, /** Its grain runs along x, and has to run along the sheet. */ pub grain: bool }
/// What is no flat part, and why.
pub struct Out { pub name: Said, pub count: usize, pub why: Said }
/// What the cutter does on a sheet, as places one after another.
pub struct Path2 { pub kind: Kind, pub at: Vec<Vec2>, pub long: f64 }
/// A finished lot.
pub struct Done { pub ask: Ask, /** Which flat part each part of it is. */ pub of: Vec<usize>, pub nest: Nest, pub machine: Machine, pub jobs: Vec<Job>, pub ways: Vec<Vec<Path2>>, pub bill: Bill }
/// Parts of one material and one thickness.
pub struct Lot { pub material: String, pub thick: f64, pub flats: Vec<usize>, pub done: Option<Arc<Done>>, /** The best so far, while it still looks. */ pub live: Option<Arc<(Nest, Ask, Vec<usize>)>>, /** How often it was looked at again. */ rounds: u32 }
struct Run { lot: usize, stop: Arc<AtomicBool>, slot: Arc<Mutex<Option<Nest>>>, ask: Arc<Ask>, of: Vec<usize>, no: u64, since: f64, ms: f64 }
struct Item { id: u64, name: Said, material: String, count: usize, body: kern_occt::Body, metal: Option<Metal>, bought: bool, /** How it lies as a board of wood, and whether its grain counts. */ wood: Option<(app_wood::Board, bool)> }

/// What was chosen for this work. It stays when the page is closed.
#[derive(Clone, Default)]
pub struct Chosen { pub off: HashSet<u64>, pub on: HashSet<u64>, pub counts: HashMap<u64, usize>, pub sets: usize }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Again { Longer, Stop }

pub struct Page {
    pub work: u32,
    /// What it was made from. Something else is looked through again.
    from: Option<u64>, finding: Option<u64>,
    pub flats: Arc<Vec<Flat>>, pub out: Vec<Out>, pub lots: Vec<Lot>, pub ready: bool,
    pub chosen: Chosen,
    run: Option<Run>, no: u64,
    /// Lot and sheet that show.
    pub at: (usize, usize),
    pub eye: Option<Eye>, pull: Option<Pt>, pub hot: Option<usize>, pub sel: Option<usize>,
    /// How far the cutter is, from 0 to 1.
    pub play: Option<f64>, pub going: bool, pub travel: bool,
    /// A part of the sheet that a note is about.
    pub spot: Option<usize>,
    /// The pieces of a cover that lie here instead of the part itself.
    pub sewn: Option<Arc<crate::cloth::Done>>,
    /// So many pieces were kept while the page is open. They are there only after this was cut.
    pub noted: usize,
}

/// The way around, as the engine for sheets takes it.
pub fn ring_of(l: &[Bit]) -> Ring {
    let mut v: Vec<(Vec2, f64)> = vec![];
    for b in l {
        match b {
            Bit::One(Piece::Line { a, .. }) => v.push((*a, 0.0)),
            Bit::One(p @ Piece::Arc { a, c, .. }) => { let s = p.sweep(); let n = if s.abs() > 3.0 { 2 } else { 1 }; let k = (s / n as f64 / 4.0).tan(); for i in 0..n { v.push((*c + app_nest::ring::turned(*a - *c, s * i as f64 / n as f64), k)); } }
            Bit::Run(q) => { let l = app_paper::arcs(q, TOL); v.extend(&l[..l.len().saturating_sub(1)]); }
            q => { let l = q.points(TOL); v.extend(l[..l.len().saturating_sub(1)].iter().map(|p| (*p, 0.0))); }
        }
    }
    Ring(v)
}
/// The middle of the largest circle that fits onto it, about, and its radius.
fn widest(p: &Part) -> (Vec2, f64) {
    let b = p.outer.bounds();
    let s = b.size();
    let away = |q: Vec2| if p.outer.holds(q) && !p.holes.iter().any(|h| h.holds(q)) { p.holes.iter().map(|h| h.far(q)).fold(p.outer.far(q), f64::min) } else { 0.0 };
    let mut best = (b.mid(), 0.0);
    let (mut lo, mut d) = (b.lo, s);
    for _ in 0..3 {
        for i in 0..=16 { for j in 0..=16 { let q = lo + Vec2::new(d.x * f64::from(i) / 16.0, d.y * f64::from(j) / 16.0); let r = away(q); if r > best.1 { best = (q, r); } } }
        d = d * 0.2; lo = best.0 - d * 0.5;
    }
    best
}
fn flat_of(i: Item) -> Result<Flat, Out> {
    let bad = |why: Said| Out { name: i.name.clone(), count: i.count, why };
    if material(&i.material).group == Family::Board { return Err(bad(say!("A circuit board is made by its own factory"))); }
    if i.body.mesh().is_some() { return Err(bad(say!("It is a mesh. Mesh to solid makes a solid of it first"))); }
    let wood = i.wood.as_ref().and_then(|(b, grain)| Some((app_engine::boards::read(&i.body, b).filter(|p| !p.leans)?, *grain)));
    let grain = wood.as_ref().is_some_and(|q| q.1);
    let cut = match &wood { Some((p, _)) => crate::wood::cutout(p), None => cutout(&i.body, i.metal.as_ref()).map_err(|f| bad(f.why))? };
    let part = Part { name: i.name.english().to_string(), outer: ring_of(&cut.outer), holes: cut.holes.iter().map(|h| ring_of(h)).collect(), marks: cut.marks.iter().map(|m| { let r = ring_of(m); let mut l = r.0; if let Some(p) = l.first().copied() { l.push((p.0, 0.0)); } Way(l) }).collect(), count: 1, turn: Turn::Any, over: false };
    let long = cut.size.x.max(cut.size.y);
    let fine = (long / 2000.0).clamp(0.01, 0.2);
    let line = |l: &Vec<Bit>| points(l, fine);
    let (outer, holes): (Vec<Vec2>, Vec<Vec<Vec2>>) = (line(&cut.outer), cut.holes.iter().map(line).collect());
    let look = Look { tri: app_stage::fill::triangles(&outer, &holes), marks: cut.marks.iter().map(|m| { let mut l = line(m); l.extend(l.first().copied()); l }).collect(), rings: std::iter::once(outer).chain(holes).collect() };
    let bends = cut.bends.iter().map(|b| Way(vec![(b.0, 0.0), (b.1, 0.0)]))
        // what is pressed into it is marked like a bend
        .chain(cut.forms.iter().map(|q| { let mut l = ring_of(&q.1).0; if let Some(p) = l.first().copied() { l.push((p.0, 0.0)); } Way(l) })).collect();
    Ok(Flat { id: i.id, name: i.name, grams: material(&i.material).grams(part.area() * cut.thick), material: i.material, free: widest(&part), cut, part, count: i.count, look, bends, bought: i.bought, grain })
}
/// The pieces of a cover, with the marks that fit onto each other.
fn sewn_flats(d: &crate::cloth::Done, k: &app_flat::Kind, thick: f64) -> Vec<Flat> {
    d.sewn.cloths.iter().enumerate().map(|(i, c)| {
        let b = c.cut.bounds();
        // in the pattern the thread runs upwards, on a roll from left to right
        let put = |p: Vec2| if k.thread { Vec2::new(p.y - b.lo.y, b.hi.x - p.x) } else { p - b.lo };
        let way = |l: &[Vec2]| Way(l.iter().map(|p| (put(*p), 0.0)).collect());
        let ring = |r: &Ring| Ring(r.0.iter().map(|p| (put(p.0), p.1)).collect());
        let fine = |r: &Ring| { let mut l = r.0.clone(); l.extend(l.first().copied()); let mut l = app_flat::file::Line { on: 0, at: l, closed: false }.dense(0.1); l.pop(); l };
        let marks: Vec<Way> = c.marks.iter().map(|m| way(m)).collect();
        let part = Part { name: say!("Piece {}", c.name).into(), outer: ring(&c.cut), holes: c.holes.iter().map(ring).collect(), marks, count: 1, turn: if k.thread { Turn::Half } else { Turn::Any }, over: false };
        let (outer, holes): (Vec<Vec2>, Vec<Vec<Vec2>>) = (fine(&part.outer), part.holes.iter().map(fine).collect());
        let look = Look { tri: app_stage::fill::triangles(&outer, &holes), marks: part.marks.iter().map(|m| m.0.iter().map(|p| p.0).collect()).collect(), rings: std::iter::once(outer).chain(holes).collect() };
        let cut = Cutout { thick, outer: vec![], holes: vec![vec![]; c.holes.len()], marks: vec![], bends: vec![], forms: vec![], size: if k.thread { Vec2::new(b.size().y, b.size().x) } else { b.size() }, cares: vec![] };
        Flat { id: hash(("cloth", i)), name: say!("Piece {}", c.name), material: format!("cloth:{}", k.id), free: widest(&part), cut, part, count: 1, grams: 0.0, look, bends: vec![], bought: false, grain: k.thread }
    }).collect()
}
/// What a cover is made of, if the lot is one.
pub fn cloth_of(material: &str) -> Option<&'static app_flat::Kind> { material.strip_prefix("cloth:").map(app_flat::kind) }
pub fn stuff(id: &str) -> Stuff { if id.starts_with("cloth:") { return Stuff::Plastic; } match material(id).group { Family::Aluminium => Stuff::Aluminium, Family::Steel | Family::Iron => Stuff::Steel, Family::Copper => Stuff::Brass, Family::Stainless | Family::Titanium | Family::Other => Stuff::Stainless, Family::Wood => Stuff::Wood, _ => if material(id).known() { Stuff::Plastic } else { Stuff::Steel } } }
fn stuff_id(s: Stuff) -> &'static str { match s { Stuff::Steel => "steel", Stuff::Stainless => "stainless", Stuff::Aluminium => "aluminium", Stuff::Brass => "brass", Stuff::Wood => "wood", Stuff::Plastic => "plastic" } }
/// Whether it looks like a plate at first sight: thin, and most of its skin lies on its two sides. It decides only whether the tool stands in the bar;
/// what can be cut is found out by `cutout`.
pub fn looks_flat(m: &app_stage::Mesh) -> bool {
    let (lo, hi) = (m.bounds.min, m.bounds.max);
    let mut d = [(hi.x - lo.x, 0), (hi.y - lo.y, 1), (hi.z - lo.z, 2)];
    d.sort_by(|a, b| a.0.total_cmp(&b.0));
    if d[0].0 > 50.0 || d[0].0 > 0.5 * d[1].0 { return false; }
    let ends = [[lo.x, lo.y, lo.z][d[0].1], [hi.x, hi.y, hi.z][d[0].1]];
    let (mut all, mut flat) = (0.0, 0.0);
    for q in &m.tri {
        let [a, b, c] = q.map(|i| m.at(i));
        let size = (b - a).cross(c - a).norm();
        all += size;
        if ends.iter().any(|e| q.iter().all(|i| (m.v[*i as usize][d[0].1] as f64 - e).abs() < 0.01)) { flat += size; }
    }
    flat > 0.5 * all
}
/// What speaks against cutting this material like this.
pub fn against(p: Process, id: &str, thick: f64) -> Option<Said> {
    if let Some(k) = cloth_of(id) {
        return match p {
            Process::Laser if matches!(k.id, "vinyl" | "film") => Some(say!("Vinyl is PVC. Never cut it with a laser: it gives off chlorine, which is poisonous and eats the machine. Print the pattern and cut it by hand")),
            Process::Plasma => Some(say!("Plasma burns it. Take a laser, or print the pattern and cut it by hand")),
            Process::Water if matches!(k.id, "leather" | "paper" | "veneer") => Some(say!("Water spoils it. Take a laser, or print the pattern and cut it by hand")),
            _ => None,
        };
    }
    let s = stuff(id);
    let m = material(id);
    match p {
        Process::Laser if id.contains("pvc") || m.name.contains("PVC") => Some(say!("Never cut PVC with a laser: it gives off chlorine, which is poisonous and eats the machine. Water cuts it")),
        Process::Plasma if matches!(s, Stuff::Wood | Stuff::Plastic) => Some(say!("Plasma cuts only what leads electricity. Take a laser or water")),
        Process::Laser if thick > match s { Stuff::Steel => 25.0, Stuff::Stainless | Stuff::Aluminium => 16.0, Stuff::Brass => 10.0, Stuff::Wood | Stuff::Plastic => 20.0 } => Some(say!("Too thick for most lasers. Water cuts it")),
        Process::Plasma if thick < 0.8 => Some(say!("Too thin for plasma, it would warp and melt away. Take a laser")),
        _ => None,
    }
}
impl Lot {
    pub fn name(&self) -> Said { say!("{}, {} mm", self.said(), fmt(self.thick, 2)) }
    pub fn said(&self) -> Said { if let Some(k) = cloth_of(&self.material) { return k.name.clone(); } let m = material(&self.material); if m.known() { crate::stock::called(m) } else { say!("No material") } }
    /// What it came to so far.
    pub fn nest(&self) -> Option<(&Nest, &Ask, &[usize])> { self.live.as_ref().map(|l| (&l.0, &l.1, &l.2[..])).or_else(|| self.done.as_ref().map(|d| (&d.nest, &d.ask, &d.of[..]))) }
}
impl Page {
    pub fn looking(&self) -> Option<(usize, f64)> { self.run.as_ref().map(|r| (r.lot, r.ms)) }
    pub fn takes(&self, f: &Flat) -> bool { !self.chosen.off.contains(&f.id) && (!f.bought || self.chosen.on.contains(&f.id)) }
    pub fn many(&self, f: &Flat) -> usize { self.chosen.counts.get(&f.id).copied().unwrap_or(f.count) }
    pub fn sets(&self) -> usize { self.chosen.sets.max(1) }
    /// All sheets there are, lot after lot.
    pub fn sheets(&self) -> Vec<(usize, usize)> { self.lots.iter().enumerate().flat_map(|(i, l)| (0..l.nest().map_or(0, |n| n.0.sheets.len())).map(move |k| (i, k))).collect() }
    pub fn lot(&self) -> Option<&Lot> { self.lots.get(self.at.0) }
    /// Something is asked of this lot.
    fn wants(&self, l: &Lot) -> bool { l.flats.iter().any(|f| self.takes(&self.flats[*f]) && self.many(&self.flats[*f]) > 0) }
    pub fn finding_none(&self) -> bool { self.finding.is_none() }
    fn stop(&mut self) { if let Some(r) = self.run.take() { r.stop.store(true, Relaxed); if let Some(l) = self.lots.get_mut(r.lot) { l.live = None; } } }
}
fn hash(l: impl std::hash::Hash) -> u64 { use std::hash::{DefaultHasher, Hasher}; let mut h = DefaultHasher::new(); l.hash(&mut h); h.finish() }

impl App {
    pub fn nests(&self) -> Option<&Page> { self.nest.as_ref().filter(|p| self.here == Some(p.work)) }
    pub fn open_nest(&mut self) {
        if self.nests().is_some() { self.close_nest(); return; }
        self.leave_open();
        if self.tool().is_some() { self.leave_tool(true); }
        (self.menu, self.ring, self.find, self.sheet, self.export) = (None, None, None, None, None);
        self.dirty = true;
        if self.work().is_none() { self.tell(say!("Open a part or an assembly first"), None); return; }
        self.show_table(false);
        self.close_picture();
        self.close_paper();
        self.close_trial();
        self.close_flat();
        self.close_norms();
        self.close_wear();
        self.close_stock();
        self.close_print();
        self.close_mill();
        self.close_differ();
        self.close_make();
        let Some(w) = self.work_mut() else { return };
        w.film = None;
        w.sel.clear();
        let id = w.id;
        let chosen = self.nest_kept.get(&id).cloned().unwrap_or_default();
        self.nest = Some(Page { work: id, from: None, finding: None, flats: Arc::default(), out: vec![], lots: vec![], ready: false, chosen, run: None, no: 0, at: (0, 0), eye: None, pull: None, hot: None, sel: None, play: None, going: false, travel: false, spot: None, noted: 0, sewn: None });
        (self.left, self.right) = (true, true);
        self.sized();
        self.nest_tick(0.0);
    }
    pub fn close_nest(&mut self) {
        let Some(mut p) = self.nest.take() else { return };
        p.stop();
        self.nest_kept.insert(p.work, p.chosen);
        self.dirty = true;
    }

    // ---- what is flat ----
    /// All bodies that could be cut, each once, and what they all depend on. None while something is still being built.
    fn nest_items(&self) -> Option<u64> {
        let w = self.work()?;
        if let Some(a) = &w.asm {
            if !self.shapes_ready() || a.pieces.is_empty() && !a.doc.comps.is_empty() { return None; }
            return Some(hash(a.pieces.iter().filter(|p| !p.is().hide && !a.doc.hidden(p.comp)).map(|p| (p.which, p.body, Arc::as_ptr(&p.form) as usize, p.is().material.as_str())).collect::<Vec<_>>()));
        }
        let sewn = self.nests().and_then(|p| p.sewn.as_ref()).map(|d| Arc::as_ptr(d) as usize);
        if sewn.is_some() { return Some(hash(sewn)); }
        (w.have == w.no && !w.quick && !self.worker.building()).then(|| hash((w.no, w.shown.len())))
    }
    fn nest_take(&self) -> Vec<Item> {
        let Some(w) = self.work() else { return vec![] };
        let Some(a) = &w.asm else {
            let shows: Vec<_> = w.shown.iter().filter(|s| !w.part.look(s.solid.id).hide).collect();
            return shows.iter().map(|s| { let id = s.solid.id; let name = if shows.len() == 1 { Said::name(w.part.name.clone()) } else { w.body_name(id) }; Item { id: hash(id), bought: w.part.norm_name(id).is_some() || crate::paper::never_cut(name.english()), name, material: w.part.material_of(id).to_string(), count: 1, body: s.solid.body.clone(), metal: w.built.as_ref().and_then(|b| b.metals.get(&id).cloned()), wood: w.wood_of(id, false) } }).collect();
        };
        let mut l: Vec<Item> = vec![];
        let mut at: HashMap<u64, usize> = HashMap::new();
        for p in a.pieces.iter().filter(|p| !p.is().hide && !a.doc.hidden(p.comp)) {
            let f = p.is();
            let id = hash((p.which, p.body));
            if let Some(i) = at.get(&id) { l[*i].count += 1; continue; }
            at.insert(id, l.len());
            let part = self.works.iter().find(|w| w.id == p.which.0);
            let own = part.map_or_else(|| say!("Part"), |w| Said::name(w.part.name.clone()));
            let name = if p.form.len() == 1 { own } else if f.name.is_empty() { say!("{own}, body {}", p.body + 1) } else { own.then(f.name.clone(), ", ") };
            // the other hand is a part of its own
            let name = if p.which.2 { say!("{name}, mirrored") } else { name };
            l.push(Item { id, bought: part.is_some_and(|w| w.part.norm_name(f.shown.solid.id).is_some()) || crate::paper::never_cut(name.english()), name, material: f.material.clone(), count: 1, body: f.shown.solid.body.clone(), metal: f.metal.clone(), wood: part.and_then(|w| w.wood_of(f.shown.solid.id, p.which.2)) });
        }
        l
    }
    /// Lays the pieces of a cover onto sheets or a roll.
    pub fn nest_cloth(&mut self, d: Arc<crate::cloth::Done>) { if let Some(p) = &mut self.nest { p.sewn = Some(d); } self.nest_tick(0.0); }
    fn nest_find(&mut self, from: u64) {
        let sewn = self.nests().and_then(|p| p.sewn.clone()).map(|d| (d, self.cloth_kind(), self.cloth_asked().map_or(1.0, |q| crate::cloth::numbers(q)[0])));
        let items = if sewn.is_some() { vec![] } else { self.nest_take() };
        let Some(p) = &mut self.nest else { return };
        p.stop();
        p.finding = Some(from);
        let work = p.work;
        self.worker.quiet(move || {
            use rayon::prelude::*;
            let mut flats = vec![];
            let mut out: Vec<Out> = vec![];
            if let Some((d, k, thick)) = &sewn { flats = sewn_flats(d, k, *thick); }
            let all: Vec<Result<Flat, Out>> = items.into_par_iter().filter(|i| !i.body.sheet || i.metal.is_some()).map(flat_of).collect();
            for r in all { match r { Ok(f) => flats.push(f), Err(o) => out.push(o) } }
            let mut lots: Vec<Lot> = vec![];
            for (i, f) in flats.iter().enumerate() {
                match lots.iter_mut().find(|l| l.material == f.material && (l.thick - f.cut.thick).abs() < 0.005) { Some(l) => l.flats.push(i), None => lots.push(Lot { material: f.material.clone(), thick: (f.cut.thick * 1000.0).round() / 1000.0, flats: vec![i], done: None, live: None, rounds: 0 }) }
            }
            // the lot with the most parts first
            lots.sort_by_key(|l| std::cmp::Reverse(l.flats.iter().map(|f| if flats[*f].bought { 0 } else { flats[*f].count }).sum::<usize>()));
            move |a: &mut App| {
                let Some(p) = a.nest.as_mut().filter(|p| p.work == work && p.finding == Some(from)) else { return };
                (p.from, p.finding, p.ready) = (Some(from), None, true);
                (p.flats, p.out, p.lots) = (Arc::new(flats), out, lots);
                (p.at, p.eye, p.hot, p.sel, p.spot) = ((0, 0), None, None, None, None);
                a.dirty = true;
            }
        });
    }

    // ---- what is asked ----
    pub fn nest_process(&self) -> Process { match &self.set.cut.process[..] { "plasma" => Process::Plasma, "water" => Process::Water, _ => Process::Laser } }
    fn nest_key(&self, l: &Lot, what: &str) -> String { format!("{} {} {} {what}", &self.set.cut.process, stuff_id(stuff(&l.material)), fmt(l.thick, 3)) }
    /// A number of one's own for this kind of sheet.
    fn nest_own(&self, l: &Lot, what: &str) -> Option<f64> { let k = self.nest_key(l, what); self.set.cut.own.iter().find(|o| o.0 == k).map(|o| o.1) }
    fn price_key(&self, l: &Lot) -> String { format!("{} {} {} {}x{}", self.money().id(), l.material, fmt(l.thick, 3), fmt(self.set.cut.w, 0), fmt(self.set.cut.h, 0)) }
    fn hour_key(&self) -> String { format!("{} {}", self.money().id(), self.set.cut.process) }
    /// What a sheet costs, and an hour of the machine. 0 while nobody has said it.
    pub fn sheet_price(&self, l: &Lot) -> f64 { let k = self.price_key(l); self.set.cut.sheets.iter().find(|p| p.0 == k).map_or(0.0, |p| p.1) }
    pub fn hour_price(&self) -> f64 { let k = self.hour_key(); self.set.cut.hours.iter().find(|p| p.0 == k).map_or(0.0, |p| p.1) }
    pub fn nest_machine(&self, l: &Lot) -> Machine {
        let mut m = Machine::usual(self.nest_process(), stuff(&l.material), l.thick);
        for (k, v) in [("kerf", &mut m.kerf), ("lead", &mut m.lead), ("speed", &mut m.speed), ("pierce", &mut m.pierce)] { if let Some(x) = self.nest_own(l, k) { *v = x; } }
        let c = &self.set.cut;
        m.bridges = match c.bridges { 0 => Bridges::None, 1 => Bridges::Small, _ => Bridges::All };
        (m.trim, m.centre, m.hour) = (c.trim, c.centre, self.hour_price());
        m
    }
    pub fn nest_gap(&self, l: &Lot) -> f64 { self.nest_own(l, "gap").unwrap_or_else(|| self.nest_machine(l).gap(l.thick)) }
    pub fn nest_edge(&self, l: &Lot) -> f64 { self.nest_own(l, "edge").unwrap_or_else(|| self.nest_gap(l).max(5.0)) }
    fn rest_key(l: &Lot) -> String { format!("{} {}", l.material, fmt(l.thick, 3)) }
    /// Pieces that were kept from before for this kind of sheet, with their place in the list.
    pub fn nest_rests(&self, l: &Lot) -> Vec<(usize, f64, f64)> { let k = Self::rest_key(l); let n = self.set.cut.rests.len().saturating_sub(self.nests().map_or(0, |p| p.noted)); self.set.cut.rests.iter().take(n).enumerate().filter(|r| r.1.0 == k).filter_map(|(i, r)| { let (w, h) = r.1.split_once('x')?; Some((i, w.parse().ok()?, h.parse().ok()?)) }).collect() }
    fn nest_ask(&self, l: &Lot) -> Option<(Ask, Vec<usize>)> {
        let p = self.nests()?;
        let c = &self.set.cut;
        let (mut parts, mut of) = (vec![], vec![]);
        for i in &l.flats {
            let f = &p.flats[*i];
            let n = if p.takes(f) { p.many(f) * p.sets() } else { 0 };
            if n == 0 { continue; }
            let mut q = f.part.clone();
            (q.count, q.turn) = (n, match c.turn { 0 | 1 if f.grain => Turn::Half, 0 => Turn::Any, 1 => Turn::Quarter, 2 => Turn::Half, _ => Turn::Fixed });
            // the thread has to run along the roll
            if f.part.turn == Turn::Half && q.turn != Turn::Fixed { q.turn = Turn::Half; }
            if c.bends { q.marks.extend(f.bends.iter().cloned()); }
            if c.names { q.marks.extend(name_on(f)); }
            // what is written on it has to stay on top
            q.over = c.over && f.part.marks.is_empty() && !c.names && !(c.bends && !f.bends.is_empty());
            parts.push(q);
            of.push(*i);
        }
        if parts.is_empty() { return None; }
        let mut stock: Vec<Stock> = self.nest_rests(l).into_iter().map(|(_, w, h)| Stock { name: ecad_say::plain!("Rest {} × {}", fmt(w, 0), fmt(h, 0)), w, h, count: Some(1), price: 0.0, rest: true }).collect();
        stock.push(Stock { name: format!("{} × {}", fmt(c.w, 0), fmt(c.h, 0)), w: c.w, h: c.h, count: None, price: self.sheet_price(l), rest: false });
        Some((Ask { parts, stock, gap: self.nest_gap(l), edge: self.nest_edge(l), inside: c.inside, seed: 1 }, of))
    }
    /// After something was changed: what no longer fits is looked for again.
    pub fn nest_refresh(&mut self) {
        self.dirty = true;
        let Some(p) = self.nests() else { return };
        let mut fresh = vec![];
        for (i, l) in p.lots.iter().enumerate() {
            let ask = self.nest_ask(l);
            let same = |a: &Ask| ask.as_ref().is_some_and(|q| q.0.parts == a.parts && q.0.gap == a.gap && q.0.edge == a.edge && q.0.inside == a.inside && q.0.stock.len() == a.stock.len() && q.0.stock.iter().zip(&a.stock).all(|(x, y)| (x.w, x.h) == (y.w, y.h)));
            let run = p.run.as_ref().filter(|r| r.lot == i).is_some_and(|r| !same(&r.ask));
            let old = l.done.as_ref().is_some_and(|d| !same(&d.ask));
            fresh.push((run, old));
        }
        let Some(p) = &mut self.nest else { return };
        if fresh.iter().any(|f| f.0) { p.stop(); }
        for (l, f) in p.lots.iter_mut().zip(&fresh) { if f.1 { (l.done, l.live, l.rounds) = (None, None, 0); } }
        (p.hot, p.spot, p.play, p.going) = (None, None, None, false);
        self.nest_tick(0.0);
    }
    pub fn nest_set(&mut self, f: impl FnOnce(&mut crate::set::Cutting)) { f(&mut self.set.cut); self.keep_settings(); self.nest_refresh(); }
    pub fn nest_choose(&mut self, f: impl FnOnce(&mut Chosen)) { if let Some(p) = &mut self.nest { f(&mut p.chosen); } self.nest_refresh(); }
    pub fn nest_toggle(&mut self, i: usize) {
        let Some((id, on, bought)) = self.nests().and_then(|p| p.flats.get(i).map(|f| (f.id, p.takes(f), f.bought))) else { return };
        self.nest_choose(|c| if on { c.on.remove(&id); if !bought { c.off.insert(id); } } else { c.off.remove(&id); if bought { c.on.insert(id); } });
    }

    // ---- the work ----
    pub fn nest_tick(&mut self, ms: f64) -> bool {
        if self.nest.as_ref().is_some_and(|p| !self.works.iter().any(|w| w.id == p.work)) { self.close_nest(); }
        if self.nests().is_none() { return false; }
        if let Some(from) = self.nest_items() { if let Some(p) = self.nests() && p.from != Some(from) && p.finding != Some(from) { self.nest_find(from); } }
        // the best so far
        if let Some(p) = &mut self.nest && let Some(r) = &p.run {
            let n = r.slot.lock().ok().and_then(|mut s| s.take());
            if let Some(n) = n && let Some(l) = p.lots.get_mut(r.lot) && l.done.as_ref().is_none_or(|d| n.beats(&d.nest, &d.ask)) { l.live = Some(Arc::new((n, (*r.ask).clone(), r.of.clone()))); self.dirty = true; }
        }
        self.nest_next();
        let calm = self.calm();
        let Some(p) = &mut self.nest else { return false };
        if p.going && let Some(k) = &mut p.play { *k += if calm { 1.0 } else { ms / SHOWN }; if *k >= 1.0 { *k = 1.0; p.going = false; } self.dirty = true; return p.going; }
        false
    }
    pub fn nest_wake(&self) -> Option<f64> { self.nests()?.run.as_ref().map(|_| self.clock + 150.0) }
    /// Begins the next piece of work, if none is going on.
    fn nest_next(&mut self) {
        let Some(p) = self.nests() else { return };
        if p.run.is_some() || p.finding.is_some() || !p.ready { return; }
        let begin = p.lots.iter().enumerate().find_map(|(i, l)| { let m = self.nest_machine(l); let price = self.sheet_price(l); (p.wants(l) && l.done.as_ref().is_none_or(|d| d.machine != m || d.ask.stock.last().is_some_and(|s| s.price != price))).then_some(i) });
        if let Some(i) = begin { self.nest_run(i, None); }
    }
    /// Looks for places, or only works out the cuts again if it has them. `longer` looks again from another beginning and keeps the better one.
    fn nest_run(&mut self, lot: usize, longer: Option<f64>) {
        let Some(l) = self.nests().and_then(|p| p.lots.get(lot)) else { return };
        let Some((mut ask, of)) = self.nest_ask(l) else { return };
        let (m, had) = (self.nest_machine(l), l.done.as_ref().map(|d| d.nest.clone()));
        let many: usize = ask.parts.iter().map(|p| p.count).sum();
        let secs = longer.unwrap_or(if had.is_some() { 0.0 } else { (1.5 + many as f64 * 0.15).min(self.set.cut.secs) });
        let clock = self.clock;
        let Some(p) = &mut self.nest else { return };
        if let Some(l) = p.lots.get_mut(lot) { if longer.is_some() { l.rounds += 1; } ask.seed = 1 + u64::from(l.rounds); }
        p.no += 1;
        let (stop, slot, ask) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)), Arc::new(ask));
        p.run = Some(Run { lot, stop: stop.clone(), slot: slot.clone(), ask: ask.clone(), of: of.clone(), no: p.no, since: clock, ms: secs * 1000.0 });
        let (no, work) = (p.no, p.work);
        self.worker.quiet(move || {
            let hands = std::thread::available_parallelism().map_or(2, |n| n.get()).saturating_sub(1).max(1);
            let new = (secs > 0.0).then(|| nest(&ask, &Watch { stop: &stop, time: Duration::from_secs_f64(secs), better: &|n| if let Ok(mut s) = slot.lock() { *s = Some(n.clone()); }, hands }));
            let n = match (new, had) { (Some(n), Some(h)) => if n.beats(&h, &ask) { n } else { h }, (Some(n), None) | (None, Some(n)) => n, (None, None) => Nest::default() };
            let jobs: Vec<Job> = { use rayon::prelude::*; (0..n.sheets.len()).into_par_iter().map(|i| job(&n, &ask, i, &m)).collect() };
            let ways = jobs.iter().map(|j| j.cuts.iter().flat_map(|c| c.runs.iter().map(|r| { let at = r.whole().points(0.05); Path2 { kind: c.kind, long: at.windows(2).map(|w| w[0].dist(w[1])).sum(), at } })).collect()).collect();
            let bill = bill(&n, &ask, &jobs, &m);
            let done = Done { ask: (*ask).clone(), of, nest: n, machine: m, jobs, ways, bill };
            move |a: &mut App| {
                let Some(p) = a.nest.as_mut().filter(|p| p.work == work && p.run.as_ref().is_some_and(|r| r.no == no)) else { return };
                p.run = None;
                if let Some(l) = p.lots.get_mut(lot) { (l.done, l.live) = (Some(Arc::new(done)), None); }
                if p.at.0 == lot { p.at.1 = p.at.1.min(p.lots[lot].nest().map_or(0, |n| n.0.sheets.len().saturating_sub(1))); }
                (p.hot, p.spot) = (None, None);
                a.dirty = true;
                a.nest_next();
            }
        });
        self.dirty = true;
    }
    pub fn nest_again(&mut self, how: Again) {
        let Some(p) = &mut self.nest else { return };
        match how {
            // it stops soon, and what it has is kept
            Again::Stop => if let Some(r) = &p.run { r.stop.store(true, Relaxed); },
            Again::Longer => if p.run.is_none() { let i = p.at.0; let more = 20.0 * f64::from(1 + p.lots.get(i).map_or(0, |l| l.rounds)).min(6.0); self.nest_run(i, Some(more)); },
        }
        self.dirty = true;
    }
    /// How far the search is, from 0 to 1.
    pub fn nest_share(&self) -> Option<f64> { let r = self.nests()?.run.as_ref()?; Some(if r.ms <= 0.0 { 1.0 } else { ((self.clock - r.since) / r.ms).clamp(0.0, 1.0) }) }
    pub fn nest_busy(&self) -> bool { self.nests().is_some_and(|p| !p.ready || p.finding.is_some() || p.run.is_some() || p.lots.iter().any(|l| p.wants(l) && l.done.is_none())) }

    // ---- the sheet that shows ----
    pub fn nest_now(&self) -> Option<(&Nest, &Ask, &[usize], usize)> { let p = self.nests()?; let (n, a, of) = p.lot()?.nest()?; (p.at.1 < n.sheets.len()).then_some((n, a, of, p.at.1)) }
    fn nest_size(&self) -> Pt { self.nest_now().map_or(pt(self.set.cut.w as f32, self.set.cut.h as f32), |(n, a, _, i)| { let s = &a.stock[n.sheets[i].stock]; pt(s.w as f32, s.h as f32) }) }
    pub fn nest_eye(&self) -> Eye { let (r, s) = (self.stage(), self.nest_size()); self.nests().and_then(|p| p.eye).unwrap_or(Eye { k: ((r.w - 56.0) / s.x).min((r.h - 96.0) / s.y).max(0.005), c: s * 0.5 }) }
    /// On the sheet up is up, in the window it is down.
    pub fn nest_seen(&self, p: Vec2) -> Pt { let (r, e) = (self.stage(), self.nest_eye()); let m = r.mid(); pt(m.x + (p.x as f32 - e.c.x) * e.k, m.y - (p.y as f32 - e.c.y) * e.k) }
    pub fn nest_at(&self, p: Pt) -> Vec2 { let (r, e) = (self.stage(), self.nest_eye()); let m = r.mid(); Vec2::new(f64::from(e.c.x + (p.x - m.x) / e.k), f64::from(e.c.y - (p.y - m.y) / e.k)) }
    pub fn nest_fit(&mut self) { if let Some(p) = &mut self.nest { p.eye = None; } self.dirty = true; }
    pub fn nest_go(&mut self, lot: usize, sheet: usize) { if let Some(p) = &mut self.nest { if p.at.0 != lot { p.sel = None; } (p.at, p.eye, p.hot, p.spot, p.play, p.going) = ((lot, sheet), None, None, None, None, false); } self.stop_typing(); self.dirty = true; }
    fn nest_step(&mut self, by: isize) { let Some(p) = self.nests() else { return }; let l = p.sheets(); if l.is_empty() { return; } let i = l.iter().position(|s| *s == p.at).unwrap_or(0) as isize; let q = l[(i + by).rem_euclid(l.len() as isize) as usize]; self.nest_go(q.0, q.1); }
    /// Which part lies there.
    fn nest_under(&self, at: Vec2) -> Option<usize> {
        let (n, a, _, i) = self.nest_now()?;
        n.sheets[i].spots.iter().position(|s| { let q = s.at.back().put(at); let p = &a.parts[s.part]; p.outer.bounds().holds(q) && p.outer.holds(q) && !p.holes.iter().any(|h| h.holds(q)) })
    }
    pub fn nest_on_stage(&mut self, r: &Raw) -> bool {
        if self.nests().is_none() { return false; }
        match *r {
            Raw::Move(p, _) => { let hot = self.nest_under(self.nest_at(p)); self.at = Some(p); self.still = true; if let Some(q) = &mut self.nest && q.hot != hot { q.hot = hot; self.still = false; } }
            Raw::Leave => { self.at = None; if let Some(p) = &mut self.nest { p.hot = None; } }
            Raw::Wheel(p, by, m) => {
                let k = (by.clamp(-160.0, 160.0) * if m.ctrl { 0.006 } else { 0.0016 }).exp();
                let k = if self.set.steer.flips() && !m.ctrl { k } else { 1.0 / k };
                let (e, at, mid) = (self.nest_eye(), self.nest_at(p), self.stage().mid());
                let to = (e.k * k).clamp(0.005, 200.0);
                if let Some(q) = &mut self.nest { q.eye = Some(Eye { k: to, c: pt(at.x as f32 - (p.x - mid.x) / to, at.y as f32 + (p.y - mid.y) / to) }); }
            }
            Raw::Down(_) => { (self.menu, self.live) = (None, None); self.stop_typing(); let c = self.nest_eye().c; if let Some(p) = &mut self.nest { p.pull = Some(c); } self.still = true; }
            Raw::Drag(d) => { if d.moved { let e = self.nest_eye(); if let Some(p) = &mut self.nest && let Some(c) = p.pull { let by = d.at - d.from; p.eye = Some(Eye { k: e.k, c: pt(c.x - by.x / e.k, c.y + by.y / e.k) }); } } }
            Raw::Up(d) => {
                let hit = self.nest_under(self.nest_at(d.at)).and_then(|i| { let (n, _, of, s) = self.nest_now()?; of.get(n.sheets[s].spots[i].part).copied() });
                if let Some(p) = &mut self.nest { p.pull = None; if !d.moved && d.button == 0 { p.sel = hit; p.spot = None; } }
            }
        }
        true
    }
    pub fn nest_play(&mut self) { if let Some(p) = &mut self.nest { if p.lots.get(p.at.0).is_none_or(|l| l.done.is_none()) { return; } if p.going { p.going = false; } else { if p.play.is_none_or(|k| k >= 1.0) { p.play = Some(0.0); } p.going = true; } } self.dirty = true; }
    pub fn nest_key_down(&mut self, k: &str) -> Option<bool> {
        self.nests()?;
        Some(match k {
            "F6" | "Home" | "0" => { self.nest_fit(); true }
            "Space" => { self.nest_play(); true }
            "Left" | "PageUp" => { self.nest_step(-1); true }
            "Right" | "PageDown" => { self.nest_step(1); true }
            "T" => { if let Some(p) = &mut self.nest { p.travel = !p.travel; } self.dirty = true; true }
            "?" | "F1" | "Tab" => return None,
            _ => false,
        })
    }
    pub fn nest_escape(&mut self) -> bool {
        if self.nests().is_none() { return false; }
        let Some(p) = &mut self.nest else { return false };
        if p.play.take().is_some() || p.spot.take().is_some() || p.sel.take().is_some() { p.going = false; self.dirty = true; return true; }
        self.close_nest();
        true
    }

    // ---- numbers ----
    pub fn nest_info(&self, k: &str) -> Option<Info> {
        let i = |value: f64, kind, min, max, name: Said| Some(Info { value, sign: "", kind, min, max, sum: None, drives: None, name });
        let c = &self.set.cut;
        match k { "nest w" => return i(c.w, Is::Length, 20.0, 20000.0, say!("Length of a sheet")), "nest h" => return i(c.h, Is::Length, 20.0, 20000.0, say!("Width of a sheet")), "nest hour" => return i(self.hour_price(), Is::Plain, 0.0, 1e6, say!("An hour of the machine")), "nest sets" => return i(self.nests()?.sets() as f64, Is::Count, 1.0, 10000.0, say!("How many of all")), _ => {} }
        let p = self.nests()?;
        if let Some(q) = k.strip_prefix("nest count ") { let f = p.flats.get(q.parse::<usize>().ok()?)?; return i(p.many(f) as f64, Is::Count, 0.0, 10000.0, say!("How many")); }
        let l = p.lot()?;
        let m = self.nest_machine(l);
        match k {
            "nest gap" => i(self.nest_gap(l), Is::Length, 0.0, 200.0, say!("Between two parts")), "nest edge" => i(self.nest_edge(l), Is::Length, 0.0, 200.0, say!("Along the edge")),
            "nest kerf" => i(m.kerf, Is::Length, 0.0, 10.0, say!("Width of the cut")), "nest lead" => i(m.lead, Is::Length, 0.0, 50.0, say!("Way in")),
            "nest speed" => i(m.speed * 0.06, Is::Plain, 0.001, 200.0, say!("Speed, metres a minute")), "nest pierce" => i(m.pierce, Is::Plain, 0.0, 600.0, say!("Seconds to get through")),
            "nest price" => i(self.sheet_price(l), Is::Plain, 0.0, 1e7, say!("Price of a sheet")),
            _ => None,
        }
    }
    pub fn nest_number(&mut self, k: &str, v: f64) {
        if let Some(q) = k.strip_prefix("nest count ") { let Some(id) = q.parse::<usize>().ok().and_then(|i| self.nests()?.flats.get(i).map(|f| f.id)) else { return }; self.nest_choose(|c| { c.counts.insert(id, v.round().max(0.0) as usize); }); return; }
        let put = |l: &mut Vec<(String, f64)>, k: String| match l.iter_mut().find(|p| p.0 == k) { Some(p) => p.1 = v, None => l.push((k, v)) };
        match k {
            "nest sets" => self.nest_choose(|c| c.sets = v.round().max(1.0) as usize),
            "nest w" => self.nest_set(|c| c.w = v), "nest h" => self.nest_set(|c| c.h = v),
            "nest hour" => { let k = self.hour_key(); self.nest_set(|c| put(&mut c.hours, k)); }
            "nest price" => { let Some(k) = self.nests().and_then(|p| p.lot()).map(|l| self.price_key(l)) else { return }; self.nest_set(|c| put(&mut c.sheets, k)); }
            _ => {
                let Some(what) = k.strip_prefix("nest ") else { return };
                let Some(k) = self.nests().and_then(|p| p.lot()).map(|l| self.nest_key(l, what)) else { return };
                let v = if what == "speed" { v / 0.06 } else { v };
                self.nest_set(|c| match c.own.iter_mut().find(|p| p.0 == k) { Some(p) => p.1 = v, None => c.own.push((k, v)) });
            }
        }
    }
    /// Whether numbers of one's own are used for the kind of sheet that shows.
    pub fn nest_changed(&self) -> bool { self.nests().and_then(|p| p.lot()).is_some_and(|l| ["gap", "edge", "kerf", "lead", "speed", "pierce"].iter().any(|k| self.nest_own(l, k).is_some())) }
    pub fn nest_usual(&mut self) { let Some(k) = self.nests().and_then(|p| p.lot()).map(|l| self.nest_key(l, "")) else { return }; self.nest_set(|c| c.own.retain(|o| !o.0.starts_with(&k))); }
    /// What is left of the last sheet: its size.
    pub fn nest_rest(&self) -> Option<(f64, f64)> { let d = self.nests()?.lot()?.done.as_ref()?; d.nest.rest(&d.ask).map(|r| (r.1, r.2)) }
    pub fn nest_keep_rest(&mut self) {
        let Some((k, (w, h))) = self.nests().and_then(|p| p.lot()).map(Self::rest_key).zip(self.nest_rest()) else { return };
        let (w, h) = (w.floor(), h.floor());
        self.set.cut.rests.push((k, format!("{w}x{h}")));
        self.keep_settings();
        // this layout stays as it is: the piece is there only after it was cut
        if let Some(p) = &mut self.nest { p.noted += 1; }
        self.dirty = true;
        self.tell(&say!("A piece of {} × {} is noted. The next time it is used up first", fmt(w, 0), fmt(h, 0)), None);
    }
    pub fn nest_drop_rest(&mut self, i: usize) { self.nest_set(|c| if i < c.rests.len() { c.rests.remove(i); }); }

    // ---- files ----
    fn nest_name(&self) -> String { crate::files::safe(self.work().map_or(say!("Parts"), |w| Said::name(w.part.name.clone()))) }
    pub fn nest_save(&mut self) {
        if self.nest_busy() { self.tell(say!("Wait until every sheet is laid out"), None); return; }
        let Some(p) = self.nests() else { return };
        let n = p.sheets().len();
        if n == 0 { self.tell(say!("There is nothing to cut yet"), None); return; }
        let end = if self.set.cut.svg { "svg" } else { "dxf" };
        let name = format!("{}.{end}", self.nest_name());
        crate::dialog::save(self, if n == 1 { say!("Save the sheet") } else { say!("Save the sheets, one file for each") }, Said::name(name), (if end == "svg" { Said::same("SVG") } else { say!("DXF drawing") }, end), move |a, p| a.nest_write(&p));
    }
    /// All sheets as files beside each other. One alone gets the name as it is.
    fn nest_files(&self, to: &Path) -> Vec<(PathBuf, String)> {
        let Some(p) = self.nests() else { return vec![] };
        let svg = to.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
        let whom = if self.set.cut.machine { For::Machine } else { For::Shop };
        let all: Vec<(&Lot, &Done, usize)> = p.lots.iter().filter_map(|l| Some((l, l.done.as_deref()?))).flat_map(|(l, d)| (0..d.nest.sheets.len()).map(move |i| (l, d, i))).collect();
        let stem = to.file_stem().map_or(ecad_say::code("Parts").to_string(), |s| s.to_string_lossy().into_owned());
        all.iter().map(|(l, d, i)| {
            let path = if all.len() == 1 { to.to_path_buf() } else { to.with_file_name(format!("{}.{}", crate::files::safe(ecad_say::plain!("{stem}, {} {} mm, sheet {}", l.said().english(), fmt(l.thick, 2), i + 1)), if svg { "svg" } else { "dxf" })) };
            (path, if svg { file::svg(&d.nest, &d.ask, *i, &d.jobs[*i], whom) } else { file::dxf(&d.nest, &d.ask, *i, &d.jobs[*i], whom) })
        }).collect()
    }
    pub fn nest_write(&mut self, to: &Path) {
        let l = self.nest_files(to);
        let mut r = Ok(());
        for (p, s) in &l { r = r.and_then(|()| app_doc::file::replace(p, s.as_bytes()).map_err(Said::from)); }
        if let Some((p, _)) = l.first() { let p = p.clone(); self.exported(&p, r); if l.len() > 1 && let Some(s) = &mut self.say { s.text = say!("{} files are in {}", l.len(), p.parent().map_or(String::new(), crate::files::short)); } }
    }
}
/// The name of a part in thin letters where there is most room. None if that is too small to be read.
fn name_on(f: &Flat) -> Vec<Way> {
    let (at, r) = f.free;
    let wide = app_paper::text_width(f.name.english(), 1.0);
    let h = (0.9 * r / (0.5 * wide).hypot(0.5)).min(8.0);
    if h < 2.0 { return vec![]; }
    app_paper::strokes(f.name.english(), h, Vec2::new(-0.5 * wide * h, 0.5 * h), 0.0).into_iter().map(|l| Way(app_paper::arcs(&l.iter().map(|p| at + Vec2::new(p.x, -p.y)).collect::<Vec<_>>(), 0.02))).collect()
}
pub fn cares_of(f: &Flat) -> Vec<Said> { f.cut.cares.iter().map(|c: &Care| c.say()).collect() }
/// What a sheet is called. Its own name is for the files.
pub fn sheet_name(s: &Stock) -> Said { if s.rest { say!("Rest {} × {}", fmt(s.w, 0), fmt(s.h, 0)) } else { Said::name(s.name.clone()) } }

/// All of it in words, for a run without a window.
pub fn report(a: &App, dir: Option<&Path>) -> Result<String, String> {
    use std::fmt::Write;
    let p = a.nests().ok_or(ecad_say::code("The page for sheets is not open"))?;
    let mut s = String::new();
    for l in &p.lots {
        let Some(d) = &l.done else { continue };
        let n = &d.nest;
        let _ = writeln!(s, "{}: {} on {}, {} % used, {} to cut{}", l.name().english(), say!("{n} part|{n} parts", n = n.parts()).english(), say!("{n} sheet|{n} sheets", n = n.sheets.len()).english(), fmt(100.0 * n.share(&d.ask), 1), app_print::hours(d.bill.secs).english(), if d.bill.machine + d.bill.sheets > 0.0 { format!(", {}", a.money().say(d.bill.machine + d.bill.sheets)) } else { String::new() });
        for (i, h) in n.sheets.iter().enumerate() { let _ = writeln!(s, "  sheet {}: {}, {}, {} m of cuts, {} starts", i + 1, d.ask.stock[h.stock].name, say!("{n} part|{n} parts", n = h.spots.len()).english(), fmt(d.jobs[i].cut / 1000.0, 1), d.jobs[i].starts); }
        if let Some(r) = n.rest(&d.ask) { let _ = writeln!(s, "  left for next time: {} × {}", fmt(r.1, 0), fmt(r.2, 0)); }
        for (i, c) in &n.left { let _ = writeln!(s, "  no place for {c} × {}: larger than the sheet", d.ask.parts[*i].name); }
        if let Some(w) = against(d.machine.process, &l.material, l.thick) { let _ = writeln!(s, "  {}", w.english()); }
        let wrong = app_nest::wrong(n, &d.ask);
        if !wrong.is_empty() { return Err(format!("{}: {wrong:?}", l.name().english())); }
    }
    for o in &p.out { let _ = writeln!(s, "Not on a sheet: {} × {}. {}", o.count, o.name.english(), o.why.english()); }
    if s.is_empty() { s.push_str(ecad_say::code("Nothing here is flat\n")); }
    if let Some(dir) = dir {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        for (p, t) in a.nest_files(&dir.join(format!("{}.{}", a.nest_name(), if a.set.cut.svg { "svg" } else { "dxf" }))) { app_doc::file::replace(&p, t.as_bytes())?; let _ = writeln!(s, "{}", p.display()); }
    }
    Ok(s)
}
