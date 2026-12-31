//! The page for workshop drawings: the part on paper, with views, sizes and tolerances. The sheets belong to the part, so they are saved
//! and undone like everything else, and they follow it: after every change of the part the same faces get their new sizes. Working out a
//! sheet takes longer than a picture of the window may, so it happens beside it, and the last one shows until the next is ready.
use crate::app::App;
use crate::kit::fmt;
use crate::num::{Info, N};
use crate::work::{Work, vec};
use app_doc::steps::Kind;
use app_doc::tables::material;
use app_doc::{At, Edge, Face, Key};
use app_engine::thread::Winding;
use app_paper::{Arrange, Bend, Body, Cell, Curve, Draw, Drawing, Form, Lack, Layer, Look, Machined, Measure, Paper, Ref, Sheet, Sits, Size, SizeId, Solids, Tag, Thread, Tolerance, ViewId, What, Wish};
use app_ui::el::Raw;
use app_ui::geom::{Pt, Rect, pt, rect};
use kern_math::{Transform, Vec2, Vec3};
use kern_script::kernel::EdgeKind;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

/// What the next click on the paper does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hand { Size, Section, Detail, Finish, Note, Datum, Form(Form) }
/// What is picked on the paper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On { View(ViewId), Size(SizeId), Cell(u8) }

/// What a solid of the drawing was made of. The same again gives the same drawing.
#[derive(Clone, PartialEq)]
struct Of { mesh: u64, id: u64, /** Copies of a part have the same. */ part: u64, /** Bodies that are one piece have the same. */ piece: Option<u64>, name: String, material: String, /** What it was given on top of its material. */ wear: Option<app_doc::Wear>, threads: Vec<Winding>, /** Where an assembly has it. */ place: Option<Transform>, /** Never cut, whatever its shape is. */ whole: Option<bool>, /** How far it moves when everything is pulled apart. */ apart: Option<Vec3> }
/// All of them, and what they are called together.
#[derive(Clone, Default, PartialEq)]
struct Made { name: String, list: Vec<Of> }

type Sheets = Vec<Arc<Sheet>>;
/// A change of the sheets that needs the solids, so it is made beside the window. It may run again if the sheets were changed meanwhile.
type Op = Arc<dyn Fn(&mut Sheets, &mut usize, &Solids) -> Result<Done, String> + Send + Sync>;
#[derive(Default)]
pub struct Done { pub pick: Option<On>, pub say: Option<String> }

/// A sheet as lines and triangles, ready for the window.
#[derive(Default)]
pub struct Drawn { pub page: Drawing, pub inks: Vec<Ink>, /** The parts that each section runs through: their row in the parts list, name, and whether they are left whole. */ pub cuts: Vec<(ViewId, Vec<(usize, String, bool)>)> }
pub struct Ink { pub of: Tag, pub layer: Layer, pub on: Rect, pub pen: f32, pub color: [u8; 3], pub lines: Vec<Vec<Pt>>, pub tris: Vec<[Pt; 3]> }

/// Where the paper stands: pixels for one millimetre, and the place of the paper in the middle of the stage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye { pub k: f32, pub c: Pt }

#[derive(Clone, Copy)]
enum Pull { Paper(Pt), View(ViewId, Vec2, Vec2), Size(SizeId, Vec2, Vec2) }

pub struct Page {
    pub work: u32,
    /// Which sheet shows.
    pub at: usize,
    of: Made, pub solids: Option<Arc<Solids>>, no: u64,
    pub busy: bool,
    /// What the drawing on the screen was made of.
    told: Option<(u64, Sheets, usize)>, full: bool,
    pub drawn: Option<Arc<Drawn>>, pub lacks: Option<Arc<Vec<Lack>>>,
    /// None: the whole sheet.
    pub eye: Option<Eye>,
    pub sel: Option<On>, pub hot: Option<Tag>, pub at_mm: Option<Vec2>,
    pub hand: Option<Hand>, /** The first of two lines. */ pub first: Option<(ViewId, Ref, Tag)>,
    pull: Option<Pull>,
    todo: VecDeque<Op>,
}

pub fn v2(p: Pt) -> Vec2 { Vec2::new(f64::from(p.x), f64::from(p.y)) }
fn flat(p: Vec2) -> Pt { pt(p.x as f32, p.y as f32) }
fn same(a: &Sheets, b: &Sheets) -> bool { a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b)) }

// ---- from the part to the drawing ----

fn sits(s: &kern_occt::show::Sits) -> Sits {
    use kern_occt::show::Sits as S;
    match *s {
        S::Plane { o, n } => Sits::Plane { o, n }, S::Cylinder { o, axis, r } => Sits::Cylinder { o, axis, r }, S::Cone { tip, axis, half } => Sits::Cone { tip, axis, half },
        S::Sphere { o, r } => Sits::Sphere { o, r }, S::Torus { o, axis, major, minor } => Sits::Torus { o, axis, major, minor }, S::Other => Sits::Other,
    }
}
/// `M8`, or `M8×1` where the pitch is not the usual one.
fn thread_name(w: &Winding) -> String {
    let d = 2.0 * w.crest;
    let usual = app_paper::coarse_pitch(d).is_some_and(|p| (p - w.pitch).abs() < 1e-6);
    format!("M{}{}{}", fmt(d, 2), if usual { String::new() } else { format!("×{}", fmt(w.pitch, 3)) }, if w.left { " LH" } else { "" })
}
/// A body for the drawing, exact where the kernel is.
/// `many`: one of a lot of parts, each of which is small on the paper.
fn body(s: &app_engine::Solid, of: &Of, many: bool) -> Result<Body, String> {
    fn e(e: impl std::fmt::Display) -> String { e.to_string() }
    let b = &s.body;
    let size = b.bounds().map_err(e)?.size().norm();
    let m = kern_occt::show::show(b, { let f = app_engine::shown::fine_for(size); if many { app_engine::shown::Fine { chord: f.chord * 8.0, small: 0.0, turn: 0.25 } } else { f } }).map_err(e)?;
    let info = b.edges().map_err(e)?;
    let no: Vec<u64> = s.faces.iter().map(Face::number).collect();
    let along = |f: usize, w: &Winding| m.face.iter().zip(&m.at).filter(|(g, _)| **g as usize == f).map(|(_, p)| (*p - w.o).dot(w.d)).fold((f64::MAX, f64::MIN), |a, x| (a.0.min(x), a.1.max(x)));
    let faces = m.faces.iter().enumerate().map(|(i, f)| {
        let thread = if let kern_occt::show::Sits::Cylinder { o, axis, r } = f.sits { of.threads.iter().find(|w| (r - w.face).abs() < 1e-4 && axis.cross(w.d).norm() < 1e-6 && (o - w.o).cross(w.d).norm() < 1e-4).and_then(|w| {
            let (lo, hi) = along(i, w);
            // another round face on the same axis has nothing to do with it
            (lo < w.len - 1e-6 && hi > 1e-6).then(|| Thread { name: thread_name(w), d: 2.0 * w.crest, depth: (w.len < hi - lo - 1e-3).then_some(w.len) })
        }) } else { None };
        app_paper::Face { id: no.get(i).copied().unwrap_or(0), sits: sits(&f.sits), thread }
    }).collect();
    let tol = size * 1e-6 + 1e-7;
    let edges = m.edges.iter().enumerate().map(|(i, l)| {
        let curve = match info.get(i).map(|q| q.kind) { Some(EdgeKind::Line { .. }) => Curve::Line, Some(EdgeKind::Circle { center, axis, r }) => Curve::Circle { o: center, axis, r }, _ => Curve::of(&l.pts, tol) };
        let id = match l.faces.map(|f| s.faces.get(f)) { [Some(a), Some(b)] => Edge::new(*a, *b, [0.0; 3]).number(), _ => 0 };
        app_paper::Edge { id, pts: l.pts.clone(), curve, faces: l.faces, bend: if l.sharp { Bend::Sharp } else { Bend::Smooth } }
    }).collect();
    let mass = b.mass().ok().filter(|_| material(&of.material).known()).map(|m| material(&of.material).grams(m.volume));
    Ok(Body { id: of.id, part: of.part, name: of.name.clone(), material: stuff_of(of), mass, at: m.at, out: m.out, face: m.face, tri: m.tri, faces, edges, place: of.place, whole: of.whole, piece: of.piece, apart: of.apart })
}
/// What the drawing says it is made of. Nothing if nobody has chosen that yet.
fn stuff_of(of: &Of) -> String { let m = material(&of.material); if m.known() { m.finished(of.wear) } else { String::new() } }
/// The same for all of them. Copies of a part are worked out once, several parts at the same time.
fn all_bodies(list: &[app_engine::Solid], of: &[Of], why: &mut Option<String>) -> Vec<Body> {
    let mut first: Vec<usize> = vec![];
    let mut seen: HashMap<u64, usize> = HashMap::new();
    let which: Vec<usize> = of.iter().enumerate().map(|(i, o)| *seen.entry(o.mesh).or_insert_with(|| { first.push(i); first.len() - 1 })).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let run = || { let mut l = vec![]; while let Some(&i) = first.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) { l.push((which[i], body(&list[i], &of[i], first.len() > 20))); } l };
    let many = std::thread::available_parallelism().map_or(2, |n| n.get()).min(first.len()).max(1);
    let made: Vec<(usize, Result<Body, String>)> = std::thread::scope(|s| { let l: Vec<_> = (1..many).map(|_| s.spawn(run)).collect(); let mut own = run(); for t in l { match t.join() { Ok(l) => own.extend(l), Err(e) => std::panic::resume_unwind(e) } } own });
    let mut done: Vec<Option<Body>> = vec![None; first.len()];
    for (i, b) in made { match b { Ok(b) => done[i] = Some(b), Err(e) => *why = Some(e) } }
    of.iter().zip(which).filter_map(|(o, i)| Some(Body { id: o.id, part: o.part, piece: o.piece, name: o.name.clone(), material: stuff_of(o), place: o.place, whole: o.whole, apart: o.apart, ..done[i].clone()? })).collect()
}
/// Screws, pins and the like are never cut along, whatever their heads look like. A pin holder is none.
fn never_cut(name: &str) -> bool {
    let first = name.split([',', '(']).next().unwrap_or("").to_lowercase();
    let words: Vec<&str> = first.split(|c: char| !c.is_alphabetic()).filter(|w| w.len() > 2 && !matches!(*w, "iso" | "din" | "ansi")).collect();
    first.starts_with("ring for a ") || words.last().is_some_and(|w| ["screw", "bolt", "pin", "nut", "washer", "rivet", "stud", "shaft", "axle", "dowel", "key", "rod", "insert"].iter().any(|k| w.strip_suffix('s').unwrap_or(w) == *k))
}
/// A number that stays the same as long as these do.
fn stable(l: &[u64]) -> u64 { l.iter().flat_map(|x| x.to_le_bytes()).fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)) }

impl Work {
    /// Its workshop drawing, that of the assembly if it is one.
    pub fn sheets(&self) -> &Vec<Arc<Sheet>> { self.asm.as_ref().map_or(&self.part.sheets, |a| &a.doc.sheets) }
    pub fn sheets_mut(&mut self) -> &mut Vec<Arc<Sheet>> { match &mut self.asm { Some(a) => &mut a.doc.sheets, None => &mut self.part.sheets } }
}

/// Triangles of a filled shape that may run around holes: in level strips from corner to corner, each as high as both of its sides reach.
fn cut(edge: &[Pt]) -> Vec<[Pt; 3]> {
    let mut p: Vec<Pt> = edge.to_vec();
    while p.len() > 1 && p[0] == p[p.len() - 1] { p.pop(); }
    if p.len() == 3 { return vec![[p[0], p[1], p[2]]]; }
    // every side from its upper end to its lower one
    let sides: Vec<(Pt, Pt)> = (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).filter(|(a, b)| a.y != b.y).map(|(a, b)| if a.y < b.y { (a, b) } else { (b, a) }).collect();
    let mut rows: Vec<f32> = sides.iter().flat_map(|s| [s.0.y, s.1.y]).collect();
    rows.sort_by(f32::total_cmp);
    rows.dedup();
    let at = |i: usize, y: f32| { let (a, b) = sides[i]; if y <= a.y { a.x } else if y >= b.y { b.x } else { a.x + (b.x - a.x) * ((y - a.y) / (b.y - a.y)) } };
    let mut out = vec![];
    let mut put = |l: usize, r: usize, y: f32, z: f32| {
        let (a, b, c, d) = (Pt { x: at(l, y), y }, Pt { x: at(r, y), y }, Pt { x: at(r, z), y: z }, Pt { x: at(l, z), y: z });
        if b.x > a.x { out.push([a, b, c]); }
        if c.x > d.x { out.push([a, c, d]); }
    };
    let mut open: Vec<(usize, usize, f32)> = vec![];
    for w in rows.windows(2) {
        let mid = 0.5 * (w[0] + w[1]);
        let mut on: Vec<(f32, usize)> = (0..sides.len()).filter(|i| sides[*i].0.y <= w[0] && sides[*i].1.y >= w[1]).map(|i| (at(i, mid), i)).collect();
        on.sort_by(|a, b| a.0.total_cmp(&b.0));
        // a way to a hole and back takes nothing away, the same place twice is no border
        let mut new: Vec<(usize, usize)> = vec![];
        for q in on.chunks_exact(2) { if let Some(l) = new.last_mut() && at(l.1, mid) == q[0].0 { l.1 = q[1].1; } else { new.push((q[0].1, q[1].1)); } }
        new.retain(|q| at(q.1, mid) > at(q.0, mid));
        open.retain(|&(l, r, y)| { let stays = new.contains(&(l, r)); if !stays { put(l, r, y, w[0]); } stays });
        for q in new { if !open.iter().any(|o| (o.0, o.1) == q) { open.push((q.0, q.1, w[0])); } }
    }
    if let Some(z) = rows.last() { for (l, r, y) in open { put(l, r, y, *z); } }
    out
}
fn inks(d: &Drawing) -> Vec<Ink> {
    d.items.iter().map(|i| {
        let b = i.bounds();
        let (pen, color) = match &i.draw { Draw::Line { pen, .. } => (*pen, [0; 3]), Draw::Text(t) => (t.pen, [0; 3]), Draw::Fill { color, .. } => (0.0, *color) };
        let run = |l: &Vec<Vec2>| l.iter().map(|p| flat(*p)).collect::<Vec<_>>();
        let (lines, tris) = match &i.draw { Draw::Fill { edge, .. } => (vec![], cut(&run(edge))), _ => (i.strokes(0.02).iter().map(run).collect(), vec![]) };
        Ink { of: i.of, layer: i.layer, on: rect(b.min.x as f32, b.min.y as f32, b.w() as f32, b.h() as f32), pen: pen as f32, color, lines, tris }
    }).collect()
}

/// Today, for the title block.
fn today() -> String { crate::fault::stamp(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())).chars().take(10).collect() }
/// A parts list on sheets of its own has as many of them as it needs, all of one paper. `at` is the sheet that shows.
fn keep_lists(l: &mut Sheets, at: &mut usize, all: &Solids) {
    let Some(first) = l.get(*at).filter(|s| s.list > 0).or_else(|| l.iter().find(|s| s.list > 0)).cloned() else { return };
    let need = first.list_pages(all);
    let now: Vec<u32> = l.iter().map(|s| s.list).filter(|n| *n > 0).collect();
    if now.iter().copied().eq(1..=need) && l.iter().all(|s| s.list == 0 || (s.paper, s.upright) == (first.paper, first.upright)) { return; }
    let from = l.iter().position(|s| s.list > 0).unwrap_or(l.len());
    let shown = l[*at].list;
    let mut pages: Vec<Arc<Sheet>> = (1..=need).map(|list| { let mut s = (*first).clone(); s.list = list; Arc::new(s) }).collect();
    let before = l[..*at].iter().filter(|s| s.list == 0).count();
    l.retain(|s| s.list == 0);
    *at = if shown > 0 { from + shown.min(need) as usize - 1 } else if before < from { before } else { before + pages.len() };
    let rest = l.split_off(from.min(l.len()));
    l.append(&mut pages);
    l.extend(rest);
}
/// Every sheet says which one of how many it is.
fn count(l: &mut Sheets) { let n = l.len() as u32; for (i, s) in l.iter_mut().enumerate() { let t = (i as u32 + 1, n); if (s.title.page, s.title.pages) != t { let s = Arc::make_mut(s); (s.title.page, s.title.pages) = t; } } }

fn others(l: &Sheets, at: usize) -> Vec<&Sheet> { l.iter().enumerate().filter(|s| s.0 != at).map(|s| &**s.1).collect() }

struct Came { of: Option<(Made, Arc<Solids>)>, was: Sheets, now: Sheets, at: usize, op: Option<(Op, Result<(Sheets, usize, Done), String>)>, drawn: Arc<Drawn>, lacks: Option<Arc<Vec<Lack>>>, why: Option<String> }

impl App {
    pub fn paper(&self) -> Option<&Page> { self.paper.as_ref().filter(|p| self.here == Some(p.work)) }
    /// The sheet that shows.
    pub fn sheet_now(&self) -> Option<&Arc<Sheet>> { self.work()?.sheets().get(self.paper()?.at) }

    pub fn open_paper(&mut self) {
        if self.paper().is_some() { return; }
        if self.work().is_some_and(|w| w.sketch.is_some()) { self.leave_sketch(true); }
        if self.tool().is_some() { self.leave_tool(true); }
        self.close_picture();
        self.close_trial();
        self.close_flat();
        self.close_print();
        (self.menu, self.ring, self.find, self.sheet, self.export) = (None, None, None, None, None);
        self.dirty = true;
        if self.work().is_none() { self.tell("Open a part first", None); return; }
        self.show_table(false);
        self.asm_halt();
        let (t, soon) = (self.t, self.asm().is_some() && !self.shapes_ready());
        let Some(w) = self.work_mut() else { return };
        let none = match &mut w.asm {
            Some(a) => { (a.joining, a.pull, a.hot, a.list, a.explode, a.apart, a.apart_to) = (None, None, None, false, false, 0.0, 0.0); a.sel.clear(); !soon && a.pieces.iter().all(|p| p.is().hide || a.doc.hidden(p.comp)) }
            None => w.shown.iter().all(|s| w.part.look(s.solid.id).hide),
        };
        if none { self.tell("There is nothing solid to draw yet", None); return; }
        w.film = None;
        w.sel.clear();
        w.cut.open = false;
        w.show_cut();
        w.paint(t, true);
        let work = w.id;
        self.paper = Some(Page { work, at: 0, of: Made::default(), solids: None, no: 0, busy: false, told: None, full: false, drawn: None, lacks: None, eye: None, sel: None, hot: None, at_mm: None, hand: None, first: None, pull: None, todo: VecDeque::new() });
        self.sized();
        self.paper_tick();
    }
    pub fn close_paper(&mut self) {
        if self.paper.take().is_none() { return; }
        (self.typing, self.live, self.grab) = (None, None, None);
        self.settle();
        self.sized();
    }

    /// What the drawing has to be made of, or nothing while the part is on its way.
    fn paper_of(&self) -> Option<(Made, Vec<app_engine::Solid>)> {
        let w = self.work()?;
        if let Some(a) = &w.asm { return if self.shapes_ready() { Some(self.paper_asm(a)) } else { None }; }
        if w.quick || w.pale || w.have != w.no || w.asked != w.no { return None; }
        let threads = w.drawn_threads();
        let shown = || w.shown.iter().filter(|s| !w.part.look(s.solid.id).hide);
        let list = shown().map(|s| { let id = s.solid.id; Of { mesh: s.seen.mesh.id, id: id.number(), part: id.number(), piece: None, name: if w.shown.len() == 1 { w.part.name.clone() } else { w.body_name(id) }, material: w.part.material_of(id).to_string(), wear: w.part.look(id).wear(), threads: threads.iter().filter(|t| t.body == id).copied().collect(), place: None, whole: None, apart: None } }).collect();
        Some((Made { name: w.part.name.clone(), list }, shown().map(|s| s.solid.clone()).collect()))
    }
    /// The same of an assembly: every body where the joints hold it. The numbers are those of the parts list in the window.
    fn paper_asm(&self, a: &crate::asm::Asm) -> (Made, Vec<app_engine::Solid>) {
        let told = self.parts_told();
        let mut times: HashMap<(u32, crate::asm::Which, u64), u64> = HashMap::new();
        let mut l: Vec<(Of, app_engine::Solid)> = a.pieces.iter().enumerate().filter(|(_, p)| !p.is().hide && !a.doc.hidden(p.comp)).map(|(i, p)| {
            let (f, body) = (p.is(), p.is().shown.solid.id.number());
            // the same part may stand several times in an assembly that is one component here
            let n = times.entry((p.comp.number(), p.which, body)).or_insert(0);
            *n += 1;
            let (of, row) = p.which;
            let one = [u64::from(p.comp.number()), u64::from(of), row.map_or(0, |r| r as u64 + 1), *n];
            let no = told.iter().position(|t| (t.of, t.row, t.only) == (of, row, p.only)).unwrap_or(told.len());
            let name = told.get(no).map_or_else(|| a.name(p.comp), |t| t.name.clone());
            let whole = never_cut(&name).then_some(true);
            let place = p.local.then(&a.doc.mech.world(p.comp).transform());
            (Of { mesh: f.shown.seen.mesh.id, id: stable(&[one[0], one[1], one[2], one[3], body]), part: no as u64 + 1, piece: Some(stable(&[one[0], one[1], one[2], one[3], p.only.map_or(0, |b| b.number())])), name, material: f.material.clone(), wear: f.wear, threads: f.threads.clone(), place: Some(place), whole, apart: a.ways.get(i).map(|w| *w * crate::asm::apart::FREE) }, f.shown.solid.clone())
        }).collect();
        l.sort_by_key(|x| x.0.part);
        let (list, solids) = l.into_iter().unzip();
        (Made { name: self.work().map_or(String::new(), |w| w.part.name.clone()), list }, solids)
    }

    /// Keeps the drawing up to date with the part and with the sheet.
    pub fn paper_tick(&mut self) {
        if self.paper.is_none() { return; }
        if self.paper().is_none() { self.close_paper(); return; }
        let now = self.paper_of();
        let Some(w) = self.work() else { return };
        let Some(p) = self.paper() else { return };
        if p.busy { return; }
        // where everything goes when it is pulled apart follows from where it stands
        let mut now = now;
        if now.as_ref().is_some_and(|o| p.solids.is_none() || o.0 != p.of) && w.asm.is_some() {
            if let Some(a) = self.work_mut().and_then(|w| w.asm.as_mut()) { a.plan_apart(); }
            now = self.paper_of();
        }
        let (Some(w), Some(p)) = (self.work(), self.paper()) else { return };
        let new = now.filter(|o| p.solids.is_none() || o.0 != p.of);
        if new.is_none() && p.solids.is_none() { return; }
        let was = w.sheets().clone();
        let at = p.at.min(was.len().saturating_sub(1));
        // what is missing is only looked for while the hand rests
        let full = p.pull.is_none();
        if new.is_none() && p.todo.is_empty() && p.told.as_ref().is_some_and(|t| t.0 == p.no && t.2 == at && same(&t.1, &was)) && (p.full || !full) { return; }
        let (old, wish) = (p.solids.clone(), Wish { third: self.set.third, ..Wish::default() });
        let (by, id) = (self.set.drawn_by.clone(), p.work);
        let Some(p) = &mut self.paper else { return };
        let op = p.todo.pop_front();
        p.busy = true;
        self.worker.quiet(move || {
            let (mut of, mut why) = (None, None);
            let all = match (new, old) {
                (Some((o, bodies)), _) => {
                    let all = Arc::new(Solids::new(&all_bodies(&bodies, &o.list, &mut why)).called(&o.name));
                    of = Some((o, all.clone()));
                    all
                }
                (None, Some(a)) => a,
                (None, None) => Arc::new(Solids::new(&[])),
            };
            let (mut now, mut at) = (was.clone(), at);
            if now.is_empty() {
                for mut s in Sheet::propose_all(&all, &wish) { (s.title.date, s.title.by) = (today(), by.clone()); now.push(Arc::new(s)); }
            } else if of.is_some() {
                for s in &mut now { let mut t = (**s).clone(); t.follow(&all); if t != **s { *s = Arc::new(t); } }
                keep_lists(&mut now, &mut at, &all);
                count(&mut now);
            }
            let op = op.map(|f| { let (mut l, mut i) = (now.clone(), at); let r = f(&mut l, &mut i, &all).map(|d| { keep_lists(&mut l, &mut i, &all); count(&mut l); (l, i, d) }); (f, r) });
            let mut show = &now;
            if let Some((_, Ok((l, i, _)))) = &op { (show, at) = (l, *i); }
            at = at.min(show.len().saturating_sub(1));
            let page = show[at].draw(&all);
            let lacks = full.then(|| Arc::new(show[at].missing_beside(&all, &others(show, at))));
            let cuts = if all.len() > 1 { show[at].views.iter().filter(|v| matches!(v.what, What::Section { .. })).map(|v| (v.id, show[at].cut_parts(&all, v.id))).collect() } else { vec![] };
            let drawn = Arc::new(Drawn { inks: inks(&page), page, cuts });
            let came = Came { of, was, now, at, op, drawn, lacks, why };
            move |a: &mut App| a.paper_came(id, came)
        });
    }
    fn paper_came(&mut self, id: u32, c: Came) {
        let clock = self.clock;
        let Some(p) = self.paper.as_mut().filter(|p| p.work == id) else { return };
        p.busy = false;
        self.dirty = true;
        if let Some((o, s)) = c.of { (p.of, p.solids, p.no) = (o, Some(s), p.no + 1); }
        let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { return };
        if !same(w.sheets(), &c.was) {
            // the sheet went on meanwhile: what shows is a little old, and the change is made once more on the new one
            if let Some((f, _)) = c.op { p.todo.push_front(f); } else { p.drawn = Some(c.drawn); }
            return;
        }
        if !same(&c.now, &c.was) { w.sheets_mut().clone_from(&c.now); self.file.touch(clock); }
        let mut told = c.now;
        let mut say = c.why.map(|e| format!("A part of it cannot be drawn: {e}"));
        match c.op {
            Some((_, Ok((l, _, d)))) => {
                w.past.begin(&w.mark());
                w.sheets_mut().clone_from(&l);
                told = l;
                if let Some(o) = d.pick { p.sel = Some(o); }
                // a new note is written right away
                if let Some(On::Size(id)) = d.pick && told.get(c.at).and_then(|s| s.get(id)).is_some_and(|q| matches!(&q.what, Measure::Note { text, .. } if text == "Note")) { self.focus = Some(app_ui::el::key("note")); }
                say = say.or(d.say);
            }
            Some((_, Err(e))) => say = Some(e),
            None => {}
        }
        p.at = c.at;
        (p.told, p.full) = (Some((p.no, told, c.at)), c.lacks.is_some());
        p.drawn = Some(c.drawn);
        if c.lacks.is_some() { p.lacks = c.lacks; }
        if p.pull.is_none() && self.typing.is_none() && self.live.is_none() { self.settle(); }
        if let Some(s) = say { self.tell(&s, None); }
    }
    /// The drawing on the screen is not the last one yet.
    pub fn paper_busy(&self) -> bool { self.paper().is_some_and(|p| p.busy || !p.todo.is_empty() || p.solids.is_none() || self.work().is_some_and(|w| p.told.as_ref().is_none_or(|t| !same(&t.1, w.sheets())))) }

    // ---- changing ----
    /// A change that needs the solids.
    pub fn paper_do(&mut self, f: impl Fn(&mut Sheet, &Solids) -> Result<Done, String> + Send + Sync + 'static) { self.paper_all(move |l, i, all| match l.get_mut(*i) { Some(s) => f(Arc::make_mut(s), all), None => Err("This sheet is gone".into()) }); }
    pub fn paper_all(&mut self, f: impl Fn(&mut Sheets, &mut usize, &Solids) -> Result<Done, String> + Send + Sync + 'static) { if let Some(p) = &mut self.paper { p.todo.push_back(Arc::new(f)); } self.dirty = true; self.paper_tick(); }
    /// A change that belongs to the gesture that goes on, until `settle`. The part stays as it is, so nothing is built.
    pub fn paper_change(&mut self, f: impl FnOnce(&mut Sheet)) {
        let Some(at) = self.paper().map(|p| p.at) else { return };
        let Some(w) = self.work_mut() else { return };
        if w.sheets().get(at).is_none() { return; }
        w.past.begin(&w.mark());
        if let Some(s) = w.sheets_mut().get_mut(at) { f(Arc::make_mut(s)); }
        self.dirty = true;
    }
    pub fn paper_set(&mut self, f: impl FnOnce(&mut Sheet)) { self.paper_change(f); self.settle(); }
    /// The same for something that may leave other sizes in its way.
    fn paper_tidy(&mut self, f: impl Fn(&mut Sheet) + Send + Sync + 'static) { self.paper_do(move |s, all| { f(s); s.arrange(all, Arrange::New); Ok(Done::default()) }); }
    pub fn size_set(&mut self, id: SizeId, f: impl Fn(&mut Size) + Send + Sync + 'static) { self.paper_tidy(move |s| if let Some(q) = s.get_mut(id) { f(q); }); }
    pub fn view_set(&mut self, id: ViewId, f: impl Fn(&mut app_paper::View) + Send + Sync + 'static) { self.paper_tidy(move |s| if let Some(v) = s.view_mut(id) { f(v); }); }

    /// Other paper, scale or angle. None keeps what is there; the scale by itself is chosen anew on paper of another size.
    pub fn paper_shape(&mut self, paper: Option<Paper>, upright: Option<bool>, scale: Option<f64>, third: Option<bool>) {
        if let Some(t) = third { self.set.third = t; self.keep_settings(); }
        if let Some(p) = &mut self.paper { p.eye = None; }
        self.paper_do(move |s, all| {
            let (p, u, t) = (paper.unwrap_or(s.paper), upright.unwrap_or(s.upright), third.unwrap_or(s.third));
            s.change(all, p, u, scale.or((paper.is_none() && upright.is_none()).then_some(s.scale)), t);
            Ok(Done::default())
        });
    }
    /// Lays the sheet out anew. What stands in the title block stays.
    pub fn paper_again(&mut self) {
        if let Some(p) = &mut self.paper { (p.eye, p.sel) = (None, None); }
        self.paper_do(|s, all| { let mut n = s.again(all, &Wish { third: s.third, ..Wish::default() }); (n.title, n.general) = (s.title.clone(), s.general); *s = n; Ok(Done { pick: None, say: Some("The sheet is laid out anew. Ctrl Z brings the old one back.".into()) }) });
    }
    pub fn paper_new(&mut self) {
        if let Some(p) = &mut self.paper { (p.eye, p.sel) = (None, None); }
        self.paper_all(|l, i, _| { let o = &l[*i]; let mut s = Sheet::new(o.paper, o.upright); (s.third, s.scale, s.title, s.general) = (o.third, if o.list > 0 { 1.0 } else { o.scale }, o.title.clone(), o.general); l.push(Arc::new(s)); *i = l.len() - 1; Ok(Done { pick: None, say: Some("A new empty sheet. Add views to it.".into()) }) });
    }
    pub fn paper_go(&mut self, i: usize) { if let Some(p) = &mut self.paper { (p.at, p.sel, p.hot, p.first, p.eye) = (i, None, None, None, None); } self.dirty = true; self.paper_tick(); }
    pub fn paper_drop(&mut self, i: usize) {
        if let Some(p) = &mut self.paper { (p.eye, p.sel) = (None, None); }
        // the pages of a list belong together
        if self.work().and_then(|w| w.sheets().get(i)).is_some_and(|s| s.list > 0) {
            self.paper_all(|l, at, _| { if l.iter().all(|s| s.list > 0) { return Err("A drawing has at least one sheet".into()); } *at = l[..*at].iter().filter(|s| s.list == 0).count(); l.retain(|s| s.list == 0); *at = (*at).min(l.len() - 1); Ok(Done { pick: None, say: Some("The parts list is gone. Ctrl Z brings it back.".into()) }) });
            return;
        }
        self.paper_all(move |l, at, _| { if l.len() < 2 { return Err("A drawing has at least one sheet".into()); } if i < l.len() { l.remove(i); } if *at > i || *at >= l.len() { *at -= 1; } Ok(Done::default()) });
    }
    pub fn paper_view(&mut self, what: What) {
        let shade = matches!(&what, What::From(l) if *l == Look::iso());
        self.paper_do(move |s, all| {
            let (id, paper, room) = s.roomy(all, |s| Ok(s.put(all, what.clone())))?;
            if shade && let Some(v) = s.view_mut(id) { (v.shade, v.hidden, v.marks) = (true, false, false); }
            Ok(Done { pick: Some(On::View(id)), say: grown(paper, room) })
        });
    }
    /// A sheet on which the assembly is pulled apart.
    pub fn paper_apart(&mut self) {
        if let Some(p) = &mut self.paper { (p.eye, p.sel) = (None, None); }
        self.paper_all(|l, at, all| {
            let o = &l[*at];
            let Some(mut s) = Sheet::propose_apart(all, &Wish { third: o.third, ..Wish::default() }) else { return Err("There is only one part, so nothing can be pulled apart".into()) };
            (s.title, s.general) = (o.title.clone(), o.general);
            // the list stays the last
            let i = l.iter().position(|s| s.list > 0).unwrap_or(l.len());
            l.insert(i, Arc::new(s));
            *at = i;
            Ok(Done { pick: None, say: Some("Pulled apart, on a sheet of its own".into()) })
        });
    }
    /// The table with all parts: on this sheet if it is short, else on sheets of its own.
    pub fn paper_parts(&mut self) {
        self.paper_all(|l, at, all| {
            if l.iter().any(|s| s.list > 0) {
                if l.iter().all(|s| s.list > 0) { return Err("A drawing has at least one sheet".into()); }
                *at = l[..*at].iter().filter(|s| s.list == 0).count().min(l.iter().filter(|s| s.list == 0).count() - 1);
                l.retain(|s| s.list == 0);
                return Ok(Done::default());
            }
            let (on, short) = (!l[*at].parts, l[*at].list_fits(all));
            let numbers = l.iter().any(|s| s.views.iter().any(|v| v.numbers));
            let s = Arc::make_mut(&mut l[*at]);
            s.parts = on && short;
            if !on || !numbers { if let Some(v) = s.views.first_mut() { v.numbers = on; } s.arrange(all, Arrange::New); }
            if !on || short { return Ok(Done::default()); }
            let mut page = Sheet::new(Paper::A4, true);
            (page.title, page.general, page.third, page.list) = (s.title.clone(), s.general, s.third, 1);
            l.push(Arc::new(page));
            Ok(Done { pick: None, say: Some("The parts list is long, so it has sheets of its own".into()) })
        });
    }
    pub fn paper_delete(&mut self) {
        let Some(o) = self.paper().and_then(|p| p.sel) else { return };
        match o {
            On::Size(id) => { self.paper_set(|s| s.remove(id)); self.tell_undo("The size is gone"); }
            On::View(id) => { let n = self.sheet_now().map_or(0, |s| s.kids(id).len()); self.paper_set(|s| s.remove_view(id)); self.tell_undo(if n > 0 { "The view is gone, with those made from it" } else { "The view is gone" }); }
            On::Cell(_) => return,
        }
        if let Some(p) = &mut self.paper { (p.sel, p.hot) = (None, None); }
    }
    fn tell_undo(&mut self, s: &str) {
        let is = |a: &App| a.work().map(|w| w.sheets().clone());
        let was = is(self);
        self.tell_until(s, ("Undo", crate::kit::act(|a| a.undo())), move |a| match (&is(a), &was) { (Some(a), Some(b)) => !same(a, b), _ => true });
    }
    pub fn paper_cure(&mut self, i: Option<usize>) {
        let Some(l) = self.paper().and_then(|p| p.lacks.clone()) else { return };
        self.paper_do(move |s, all| {
            let mut last = None;
            if s.list > 0 { return Ok(Done::default()); }
            match i { Some(i) => last = l.get(i).and_then(|l| s.cure(l)), None => for _ in 0..4 { let l = s.missing(all); let n = l.iter().filter_map(|l| s.cure(l)).count(); if n == 0 { break; } } }
            s.arrange(all, Arrange::New);
            Ok(Done { pick: last.map(On::Size), say: None })
        });
    }

    // ---- the paper on the stage ----
    pub fn paper_eye(&self) -> Eye {
        let r = self.stage();
        let s = self.paper().and_then(|p| p.drawn.as_ref().map(|d| pt(d.page.w as f32, d.page.h as f32))).or_else(|| self.sheet_now().map(|s| flat(s.size()))).unwrap_or(pt(420.0, 297.0));
        self.paper().and_then(|p| p.eye).unwrap_or(Eye { k: ((r.w - 40.0) / s.x).min((r.h - 40.0) / s.y).max(0.05), c: s * 0.5 })
    }
    pub fn paper_at(&self, p: Pt) -> Vec2 { let (r, e) = (self.stage(), self.paper_eye()); v2(e.c + (p - r.mid()) * (1.0 / e.k)) }
    /// Where a place of the paper shows in the window.
    pub fn paper_seen(&self, p: Vec2) -> Pt { let (r, e) = (self.stage(), self.paper_eye()); r.mid() + (flat(p) - e.c) * e.k }
    pub fn paper_fit(&mut self) { if let Some(p) = &mut self.paper { p.eye = None; } self.dirty = true; }
    /// What lies under a place of the paper: a line, a size, a field, else the view around it.
    fn paper_under(&self, at: Vec2) -> Option<Tag> {
        let d = self.paper()?.drawn.as_ref()?;
        let reach = f64::from(6.0 / self.paper_eye().k);
        let line = matches!(self.paper()?.hand, Some(Hand::Size | Hand::Finish | Hand::Datum | Hand::Form(_)));
        if let Some(i) = d.page.pick(at, reach) && (!line || matches!(i.of, Tag::Line { .. })) && !matches!(i.of, Tag::Frame) { return Some(i.of); }
        if line { return None; }
        if let Some(s) = self.sheet_now() && let Some(i) = Cell::ALL.iter().position(|c| s.cell_box(*c).has(at)) { return Some(Tag::Title(i as u8)); }
        d.page.views.iter().filter(|v| v.on.has(at)).min_by(|a, b| (a.on.w() * a.on.h()).total_cmp(&(b.on.w() * b.on.h()))).map(|v| Tag::View(v.view))
    }
    /// What is taken when this is clicked.
    pub fn paper_pick(tag: Tag) -> Option<On> { match tag { Tag::Size(s) => Some(On::Size(s)), Tag::Line { view, .. } | Tag::View(view) | Tag::From(view) => Some(On::View(view)), Tag::Title(i) => Some(On::Cell(i)), Tag::Frame | Tag::Part(_) => None } }

    /// The pointer over the page. True if nothing else may happen with it.
    pub fn paper_on_stage(&mut self, r: &Raw) -> bool {
        if self.paper().is_none() { return false; }
        match *r {
            Raw::Move(p, _) => {
                let at = self.paper_at(p);
                let hot = self.paper_under(at);
                let hand = self.paper().is_some_and(|p| p.hand.is_some());
                self.at = Some(p);
                self.still = true;
                if let Some(q) = &mut self.paper { q.at_mm = Some(at); if q.hot != hot || hand && q.first.is_some() { q.hot = hot; self.still = false; } }
            }
            Raw::Leave => { self.at = None; if let Some(p) = &mut self.paper { (p.hot, p.at_mm) = (None, None); } }
            Raw::Wheel(p, by, m) => {
                let k = (by.clamp(-160.0, 160.0) * if m.ctrl { 0.006 } else { 0.0016 }).exp();
                let k = if self.set.steer.flips() && !m.ctrl { k } else { 1.0 / k };
                let (e, at) = (self.paper_eye(), self.paper_at(p));
                let to = (e.k * k).clamp(0.05, 200.0);
                let mid = self.stage().mid();
                if let Some(q) = &mut self.paper { q.eye = Some(Eye { k: to, c: flat(at) - (p - mid) * (1.0 / to) }); }
            }
            Raw::Down(d) => {
                (self.menu, self.live) = (None, None);
                self.stop_typing();
                let (at, eye) = (self.paper_at(d.at), self.paper_eye());
                let on = self.paper_under(at).and_then(Self::paper_pick);
                let hand = self.paper().is_some_and(|p| p.hand.is_some());
                let pull = match on {
                    Some(On::View(v)) if d.button == 0 && !hand && self.paper().is_some_and(|p| !p.busy || p.told.is_some()) => self.sheet_now().and_then(|s| s.view(v)).map(|q| Pull::View(v, at, q.at)),
                    Some(On::Size(s)) if d.button == 0 && !hand => self.paper().and_then(|p| p.drawn.as_ref()?.page.sizes.iter().find(|m| m.size == s).map(|m| Pull::Size(s, at, m.on))),
                    _ => None,
                };
                if let Some(p) = &mut self.paper { p.pull = Some(pull.unwrap_or(Pull::Paper(eye.c))); }
                self.still = true;
            }
            Raw::Drag(d) => {
                if !d.moved { return true; }
                let (at, e) = (self.paper_at(d.at), self.paper_eye());
                match self.paper().and_then(|p| p.pull) {
                    Some(Pull::Paper(c)) => if let Some(p) = &mut self.paper { p.eye = Some(Eye { k: e.k, c: c - (d.at - d.from) * (1.0 / e.k) }); },
                    Some(Pull::View(v, from, was)) => { if let Some(p) = &mut self.paper { p.sel = Some(On::View(v)); } self.paper_change(|s| s.move_view(v, was + (at - from))); }
                    Some(Pull::Size(id, from, was)) => { let all = self.paper().and_then(|p| p.solids.clone()); if let Some(p) = &mut self.paper { p.sel = Some(On::Size(id)); } if let Some(all) = all { self.paper_change(|s| { let _ = s.move_size(&all, id, was + (at - from)); }); } }
                    None => {}
                }
                self.paper_tick();
            }
            Raw::Up(d) => {
                let pull = self.paper.as_mut().and_then(|p| p.pull.take());
                if d.moved { if !matches!(pull, Some(Pull::Paper(_)) | None) { self.settle(); } self.dirty = true; self.paper_tick(); return true; }
                if d.button != 0 { return true; }
                let at = self.paper_at(d.at);
                if let Some(h) = self.paper().and_then(|p| p.hand) { self.paper_hand_on(h, at); } else {
                    let on = self.paper_under(at).and_then(Self::paper_pick);
                    self.paper_select(on);
                    // a second click on a size writes into it
                    if d.double && let Some(On::Size(id)) = on && let Some(n) = self.size_drive(id) { self.right = true; self.sized(); let k = crate::num::place("paper", &n); self.type_into(n, k, None); }
                }
            }
        }
        true
    }
    pub fn paper_select(&mut self, on: Option<On>) {
        self.stop_typing();
        if let Some(p) = &mut self.paper { p.sel = on; }
        if on.is_some() { self.right = true; self.sized(); }
        if let Some(On::Cell(i)) = on && Cell::ALL.get(i as usize).is_some_and(|c| crate::view::paper::writes(*c)) { self.focus = Some(app_ui::el::key(("cell", i))); }
        self.dirty = true;
    }

    // ---- tools ----
    pub fn paper_hand(&mut self, h: Hand) { if let Some(p) = &mut self.paper { p.hand = if p.hand == Some(h) { None } else { Some(h) }; (p.first, p.sel) = (None, None); } self.dirty = true; }
    /// A click with a tool in the hand.
    fn paper_hand_on(&mut self, h: Hand, at: Vec2) {
        self.dirty = true;
        let Some(p) = self.paper() else { return };
        let (Some(d), Some(all), Some(sheet)) = (p.drawn.clone(), p.solids.clone(), self.sheet_now().cloned()) else { return };
        let reach = f64::from(7.0 / self.paper_eye().k);
        let hit = d.page.pick(at, reach).and_then(|i| if let Tag::Line { view, of } = i.of { let s = d.page.views.iter().find(|s| s.view == view)?; Some((view, sheet.solids_of(&all, view).line_ref(&s.look, of, s.view(at), 0.8 * reach / s.scale())?, i.of)) } else { None });
        let over = d.page.views.iter().find(|v| v.on.grown(3.0).has(at)).map(|v| (v.view, v.view(at)));
        let first = p.first;
        match h {
            Hand::Size => match (first, hit) {
                (None, None) => self.tell("Click a line of the part", None),
                (None, Some(hit)) => { if let Some(p) = &mut self.paper { p.first = Some(hit); } }
                // the second line, or the place where the size is to stand
                (Some((v, a, _)), hit) => {
                    let b = hit.filter(|h| h.0 == v).map(|h| h.1);
                    if hit.is_some() && b.is_none() { self.tell("Both lines have to be in the same view", None); return; }
                    let what = match b { Some(b) => sheet.between(&all, v, &a, &b, None), None => sheet.guess(&all, v, &a) };
                    match what {
                        Err(e) => { self.tell(&e, None); if let Some(p) = &mut self.paper { p.first = None; } }
                        Ok(m) => {
                            if let Some(p) = &mut self.paper { p.first = None; }
                            let to = b.is_none().then_some(at);
                            self.paper_do(move |s, all| { let id = s.measure(v, m.clone()); if let Some(to) = to { s.move_size(all, id, to)?; } s.arrange(all, Arrange::New); Ok(Done { pick: Some(On::Size(id)), say: None }) });
                        }
                    }
                }
            },
            Hand::Section => match over {
                None => self.tell("Click inside of a view", None),
                Some((v, q)) => { let hole = hit.map(|h| h.1); self.paper_put_down(); self.paper_do(move |s, all| { let (id, paper, room) = s.roomy(all, |s| s.cut_at(all, v, q, hole))?; Ok(Done { pick: Some(On::View(id)), say: grown(paper, room) }) }); }
            },
            Hand::Detail => match over {
                None => self.tell("Click what is to be shown larger", None),
                Some((v, q)) => {
                    let Some(look) = d.page.views.iter().find(|s| s.view == v).map(|s| (s.look, s.scale())) else { return };
                    let c = hit.map_or_else(|| Ref::place(look.0.space(q, all.bounds().center().dot(look.0.to))), |h| h.1);
                    self.paper_put_down();
                    self.paper_view(What::Detail { of: v, at: c, r: neat(12.0 / look.1) });
                }
            },
            Hand::Finish | Hand::Datum | Hand::Form(_) => {
                let Some((v, of, _)) = hit else { self.tell("Click a line of the face", None); return };
                let letter = ('A'..='Z').filter(|c| !"IOQ".contains(*c)).find(|c| !sheet.sizes.iter().any(|q| matches!(q.what, Measure::Datum { letter, .. } if letter == *c))).unwrap_or('A');
                let datums: Vec<char> = sheet.sizes.iter().filter_map(|q| if let Measure::Datum { letter, .. } = q.what { Some(letter) } else { None }).collect();
                let what = match h { Hand::Finish => Measure::Finish { of, ra: 1.6, machined: Machined::Yes }, Hand::Datum => Measure::Datum { of, letter }, Hand::Form(form) => Measure::Frame { of, form, value: 0.1, round: matches!(form, Form::Position | Form::Coaxial), most: false, to: if form.needs_datum() { datums.into_iter().take(if form == Form::Position { 3 } else { 1 }).collect() } else { vec![] } }, _ => return };
                let no = matches!(h, Hand::Form(f) if f.needs_datum()) && !sheet.sizes.iter().any(|q| matches!(q.what, Measure::Datum { .. }));
                self.paper_put_down();
                self.paper_do(move |s, all| {
                    if !s.can(all, v, &what) { return Err("This cannot be said about it in this view".into()); }
                    let id = s.measure(v, what.clone());
                    s.arrange(all, Arrange::New);
                    Ok(Done { pick: Some(On::Size(id)), say: no.then(|| "It still needs a reference face: choose Tolerance, then Reference face.".into()) })
                });
            }
            Hand::Note => {
                let view = hit.map(|h| h.0).or(over.map(|o| o.0)).or(sheet.views.first().map(|v| v.id));
                let Some(v) = view else { self.tell("Add a view first", None); return };
                let of = hit.map(|h| h.1);
                self.paper_put_down();
                self.paper_do(move |s, all| { let id = s.measure(v, Measure::Note { of, text: "Note".into() }); if of.is_none() { s.move_size(all, id, at)?; } s.arrange(all, Arrange::New); Ok(Done { pick: Some(On::Size(id)), say: None }) });
            }
        }
    }
    fn paper_put_down(&mut self) { if let Some(p) = &mut self.paper { (p.hand, p.first) = (None, None); } }

    /// Keys on this page. `None`: it is a key as everywhere.
    pub fn paper_key(&mut self, k: &str) -> Option<bool> {
        self.paper()?;
        Some(match k {
            "F6" | "Home" | "0" => { self.paper_fit(); true }
            "Del" | "Backspace" => { self.paper_delete(); true }
            "D" => { self.paper_hand(Hand::Size); true }
            "X" => { self.paper_hand(Hand::Section); true }
            "T" => { self.paper_hand(Hand::Note); true }
            "?" | "F1" | "Tab" => return None,
            _ => false,
        })
    }
    /// Lets go of one thing after another, at last of the page.
    pub fn paper_escape(&mut self) -> bool {
        let Some(p) = &mut self.paper else { return false };
        if p.first.take().is_some() || p.hand.take().is_some() || p.sel.take().is_some() { return true; }
        self.close_paper();
        true
    }

    // ---- sizes and the part ----
    /// The number of the part behind a size: change one and the other follows. None where nothing says it by itself.
    pub fn size_drive(&self, id: SizeId) -> Option<N> {
        // in an assembly a size may hang on several parts
        if self.asm().is_some() { return None; }
        let (w, sheet, d) = (self.work()?, self.sheet_now()?, self.paper()?.drawn.as_ref()?);
        let value = d.page.sizes.iter().find(|m| m.size == id)?.value;
        self.drive_of(w, &sheet.get(id)?.what, value)
    }
    fn drive_of(&self, w: &Work, m: &Measure, value: f64) -> Option<N> {
        if !matches!(m, Measure::Distance { .. } | Measure::Coordinate { .. } | Measure::Diameter { .. } | Measure::Radius { .. } | Measure::Angle { .. } | Measure::Hole { .. } | Measure::Circle { .. } | Measure::Chamfer { .. }) { return None; }
        let fits = |n: &N| self.info(n).is_some_and(|i| (i.value - value).abs() < 1e-6 * value.abs().max(1.0));
        let mut faces: Vec<Face> = vec![];
        for r in m.refs() {
            let Some(s) = w.shown.iter().find(|s| s.solid.id.number() == r.body) else { continue };
            let near = |f: &&Face| vec(f.near).dist(r.near);
            if let Some(f) = s.solid.faces.iter().filter(|f| f.number() == r.id).min_by(|a, b| near(a).total_cmp(&near(b))) { faces.push(*f); continue; }
            if let Ok(l) = s.solid.body.edges() { for q in l { if let [Some(a), Some(b)] = q.faces.map(|f| s.solid.faces.get(f)) && Edge::new(*a, *b, [0.0; 3]).number() == r.id { for f in [*a, *b] { if !faces.contains(&f) { faces.push(f); } } } } }
        }
        // what moves one of the faces, if it is that number
        let mut l: Vec<N> = faces.iter().filter_map(|f| crate::about::drive(w, f)).map(|d| d.n).filter(fits).collect();
        if l.is_empty() {
            // else the only number of these steps and their sketches that is as large
            let mut steps: Vec<u32> = faces.iter().map(|f| f.step).collect();
            for id in steps.clone() { if let Some(s) = w.part.step(id).and_then(|s| crate::about::sketch_of(&s.does)) { steps.push(s); } }
            steps.sort_unstable();
            steps.dedup();
            for id in steps { if let Some(s) = w.part.step(id) { l.extend(s.numbers().iter().map(|n| N::Doc(At::Step(id, n.0))).chain(s.sketch().into_iter().flat_map(|k| k.constraints().iter().filter(|c| c.kind.is_size() && !c.driven).map(|c| N::Doc(At::Step(id, Key("size", c.id.number())))))).filter(fits)); } }
        }
        l.dedup();
        // several that follow the same parameter are one: the parameter
        if l.len() > 1 { let of = |n: &N| if let N::Doc(at) = n { w.part.driver(at).map(|d| N::Doc(d.1)) } else { None }; if let Some(p) = of(&l[0]) && l.iter().all(|n| of(n).as_ref() == Some(&p)) && fits(&p) { l = vec![p]; } }
        if let [n] = &l[..] { Some(n.clone()) } else { None }
    }

    // ---- numbers of the sheet ----
    pub fn paper_info(&self, k: &str) -> Option<Info> {
        let s = self.sheet_now()?;
        let i = |value: f64, kind, min, max, name: &str| Some(Info { value, sign: "", kind, min, max, sum: None, drives: None, name: name.into() });
        match self.paper()?.sel? {
            On::Size(id) => { let q = s.get(id)?; match (k, &q.tolerance, &q.what) {
                ("paper up", Tolerance::Both(t), _) => i(*t, Kind::Length, 0.0, 1000.0, "Plus and minus"),
                ("paper up", Tolerance::Limits { up, .. } | Tolerance::Range { up, .. }, _) => i(*up, Kind::Length, -1000.0, 1000.0, "Upper limit"),
                ("paper lo", Tolerance::Limits { lo, .. } | Tolerance::Range { lo, .. }, _) => i(*lo, Kind::Length, -1000.0, 1000.0, "Lower limit"),
                ("paper form", _, Measure::Frame { value, .. }) => i(*value, Kind::Length, 0.0, 1000.0, "Tolerance"),
                ("paper ra", _, Measure::Finish { ra, .. }) => i(*ra, Kind::Count, 0.006, 100.0, "Ra"),
                _ => None,
            } }
            On::View(id) => match (k, &s.view(id)?.what) { ("paper r", What::Detail { r, .. }) => i(*r, Kind::Length, 0.1, 10000.0, "Radius of the circle"), _ => None },
            On::Cell(_) => None,
        }
    }
    pub fn paper_number(&mut self, k: &str, v: f64) {
        let Some(on) = self.paper().and_then(|p| p.sel) else { return };
        self.paper_change(|s| match on {
            On::Size(id) => if let Some(q) = s.get_mut(id) { match (k, &mut q.tolerance, &mut q.what) {
                ("paper up", Tolerance::Both(t), _) => *t = v,
                ("paper up", Tolerance::Limits { up, .. } | Tolerance::Range { up, .. }, _) => *up = v,
                ("paper lo", Tolerance::Limits { lo, .. } | Tolerance::Range { lo, .. }, _) => *lo = v,
                ("paper form", _, Measure::Frame { value, .. }) => *value = v,
                ("paper ra", _, Measure::Finish { ra, .. }) => *ra = v,
                _ => {}
            } },
            On::View(id) => if let Some(What::Detail { r, .. }) = s.view_mut(id).map(|v| &mut v.what) && k == "paper r" { *r = v; },
            On::Cell(_) => {}
        });
    }

    // ---- files ----
    pub fn paper_save(&mut self, end: &'static str) {
        let Some(w) = self.work() else { return };
        let name = format!("{}.{end}", crate::files::safe(self.sheet_now().map(|s| s.title.number.trim()).filter(|n| !n.is_empty()).unwrap_or(&w.part.name)));
        crate::dialog::save(self, if end == "pdf" { "Save the drawing" } else { "Save this sheet" }, &name, (if end == "pdf" { "PDF" } else { "DXF drawing" }, end), move |a, p| a.paper_write(p));
    }
    /// All sheets as a PDF, or this one as a DXF or SVG.
    pub fn paper_write(&mut self, to: PathBuf) {
        let (Some(p), Some(w)) = (self.paper(), self.work()) else { return };
        let (Some(all), sheets, at) = (p.solids.clone(), w.sheets().clone(), p.at) else { return };
        self.worker.later(move |_| {
            let end = to.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
            let one = |i: usize| sheets.get(i).map(|s| s.draw(&all)).unwrap_or_default();
            let bytes = match &end[..] { "dxf" => one(at).dxf().into_bytes(), "svg" => one(at).svg().into_bytes(), _ => { let l: Vec<Drawing> = (0..sheets.len()).map(one).collect(); app_paper::pdf(&l.iter().collect::<Vec<_>>()) } };
            let r = app_doc::file::replace(&to, &bytes);
            move |a: &mut App| a.exported(&to, r)
        });
    }
}

/// What is said when a new view did not fit on the sheet.
fn grown(paper: Option<Paper>, room: bool) -> Option<String> { match paper { Some(p) => Some(format!("It did not fit, so the paper is {} now. You can change it back under Sheet.", p.name())), None => (!room).then(|| NARROW.into()) } }
const NARROW: &str = "There is little room for it. Drag it, or choose larger paper.";
/// A length that is easy to read.
fn neat(v: f64) -> f64 { if v < 2.0 { (v * 10.0).round().max(1.0) / 10.0 } else { v.round() } }

/// How a size reads in a list: `⌀35 H7`.
pub fn reads(q: &Size, value: f64) -> String {
    let n = |v: f64| fmt(v, 3);
    let tol = match &q.tolerance { Tolerance::Fit { code, .. } => format!(" {code}"), Tolerance::Both(t) => format!(" ±{}", n(*t)), Tolerance::Limits { up, lo } => format!(" {}{} {}{}", if *up > 0.0 { "+" } else { "" }, n(*up), if *lo > 0.0 { "+" } else { "" }, n(*lo)), _ => String::new() };
    let main = match &q.what {
        Measure::Diameter { .. } | Measure::Hole { .. } | Measure::Circle { .. } => format!("⌀{}", n(value)),
        Measure::Radius { .. } => format!("R{}", n(value)), Measure::Angle { .. } | Measure::Turn { .. } => format!("{}°", fmt(value, 2)),
        Measure::Frame { form, value, to, .. } => format!("{} {}{}", form.sign(), n(*value), to.iter().map(|c| format!(" {c}")).collect::<String>()),
        Measure::Datum { letter, .. } => letter.to_string(), Measure::Finish { ra, .. } => format!("Ra {}", n(*ra)), Measure::Note { .. } => String::new(), _ => n(value),
    };
    match q.tolerance { Tolerance::Range { up, lo } => format!("{} to {}", n(value + lo), n(value + up)), Tolerance::Info => format!("({main})"), _ => main + &tol }
}
/// From where a view looks at the part.
fn look_of(s: &Sheet, v: &app_paper::View) -> Option<Look> {
    let (mut v, mut way) = (v, vec![]);
    while way.len() < 50 {
        match &v.what { What::From(l) => return Some(way.iter().rev().fold(*l, |l, d| l.beside(*d))), What::Beside { of, from } | What::Section { of, from, .. } => { way.push(*from); v = s.view(*of)?; } What::Detail { of, .. } => v = s.view(*of)? }
    }
    None
}
/// What a view is called in the list.
pub fn view_name(s: &Sheet, v: &app_paper::View) -> String {
    const NAMES: [&str; 6] = ["From the front", "From above", "From the right", "From the left", "From below", "From the back"];
    let look = look_of(s, v);
    match &v.what {
        What::Section { .. } => format!("Section {0}-{0}", v.name), What::Detail { .. } => format!("Detail {}", v.name),
        _ if !v.name.is_empty() => v.name.clone(),
        _ if s.is_apart(v.id) => "Pulled apart".into(),
        _ => { let to = |l: Look| l.to; let Some(l) = look else { return "View".into() }; [Look::FRONT, Look::ABOVE, Look::RIGHT, Look::LEFT, Look::BELOW, Look::BACK].iter().position(|q| to(*q).dist(l.to) < 1e-6).map_or_else(|| if l.to.dist(Vec3::ZERO) > 0.0 && l.to.x.abs() > 1e-6 && l.to.y.abs() > 1e-6 && l.to.z.abs() > 1e-6 { "3D view".into() } else { "View at an angle".into() }, |i| NAMES[i].into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_list_keeps_as_many_pages_as_it_needs() {
        let all = |n: u64| Solids::new(&(0..n).map(|i| Body { id: i + 1, part: i + 1, at: vec![kern_math::Vec3::ZERO, kern_math::Vec3::X, kern_math::Vec3::Y], out: vec![kern_math::Vec3::Z; 3], face: vec![0; 3], tri: vec![[0, 1, 2]], faces: vec![Default::default()], ..Body::default() }).collect::<Vec<_>>());
        let page = |list| { let mut s = Sheet::new(Paper::A4, true); s.list = list; Arc::new(s) };
        let lists = |l: &Sheets| l.iter().map(|s| s.list).collect::<Vec<_>>();
        let mut l: Sheets = vec![page(0), page(0), page(1), page(2), page(0)];
        let mut at = 4;
        keep_lists(&mut l, &mut at, &all(80));
        assert_eq!((lists(&l), at), (vec![0, 0, 1, 2, 3, 0], 5));
        // one looks at the last page, and it goes
        at = 4;
        keep_lists(&mut l, &mut at, &all(20));
        assert_eq!((lists(&l), at), (vec![0, 0, 1, 0], 2));
        // other paper for one page is other paper for all of them
        keep_lists(&mut l, &mut at, &all(80));
        Arc::make_mut(&mut l[3]).paper = Paper::A3;
        at = 3;
        keep_lists(&mut l, &mut at, &all(80));
        assert!(l.iter().filter(|s| s.list > 0).all(|s| s.paper == Paper::A3), "{:?}", lists(&l));
        // without a list nothing happens
        let mut l: Sheets = vec![page(0)];
        at = 0;
        keep_lists(&mut l, &mut at, &all(80));
        assert_eq!(lists(&l), [0]);
    }

    #[test]
    fn filled_shapes_become_triangles() {
        let area = |t: &[[Pt; 3]]| t.iter().map(|[a, b, c]| f64::from((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() / 2.0).sum::<f64>();
        // a square with a square hole, as one line around both
        let l: Vec<Pt> = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0), (0.0, 0.0), (3.0, 3.0), (3.0, 6.0), (6.0, 6.0), (6.0, 3.0), (3.0, 3.0), (0.0, 0.0)].map(|(x, y)| pt(x, y)).to_vec();
        assert!((area(&cut(&l)) - 91.0).abs() < 1e-3, "{:?}", cut(&l));
        let r: Vec<Pt> = l.iter().rev().copied().collect();
        assert!((area(&cut(&r)) - 91.0).abs() < 1e-3);
        assert_eq!(cut(&l[..2]).len(), 0);
        // an L
        let l = [(0.0, 0.0), (4.0, 0.0), (4.0, 1.0), (1.0, 1.0), (1.0, 4.0), (0.0, 4.0)].map(|(x, y)| pt(x, y));
        assert!((area(&cut(&l)) - 7.0).abs() < 1e-4);
    }
}
