//! The page for workshop drawings: the part on paper, with views, sizes and tolerances. The sheets belong to the part, so they are saved
//! and undone like everything else, and they follow it: after every change of the part the same faces get their new sizes. Working out a
//! sheet takes longer than a picture of the window may, so it happens beside it, and the last one shows until the next is ready.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::fmt;
use crate::num::{Info, N};
use crate::work::{Work, vec};
use app_doc::steps::Kind;
use app_doc::tables::material;
use app_doc::{At, Edge, Face, Key};
use app_engine::thread::Winding;
use app_paper::{Arrange, Bend, Body, Breach, On as Where, Curve, Draw, Drawing, Form, Lack, Layer, Look, Machined, Measure, Paper, Ref, Sheet, Sits, Size, SizeId, Solids, Tag, Thread, Tolerance, ViewId, What, Wish, Change, Lists, TableId, Unit, Value};
use app_ui::el::Raw;
use app_ui::geom::{Pt, Rect, pt, rect};
use kern_math::{Transform, Vec2, Vec3};
use kern_script::kernel::EdgeKind;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

/// What the next click on the paper does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hand { Size, Section, Detail, Finish, Note, Datum, Form(Form), /** From where a hole table counts. */ Zero(TableId), /** Straight onto a slanted face. */ Straight, /** A section from place to place. */ Way, /** Around what stays of a view. */ Crop }
/// What is picked on the paper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On { View(ViewId), Size(SizeId), Cell(u8), Table(TableId), /** The change that is about to be written down. */ Change, /** What the company has on all of its drawings. */ Template, /** What it wants to see on them. */ Rules }

/// What a solid of the drawing was made of. The same again gives the same drawing.
#[derive(Clone, PartialEq)]
pub(crate) struct Of { /** What holds for it as sheet metal. */ metal: Option<app_engine::metal::Metal>, mesh: u64, /** How long a bar is cut, and its ends. */ cut: Option<(f64, Said)>, /** A board: along its grain, across it, how thick, and its bands. */ wood: Option<([f64; 3], String)>, id: u64, /** Copies of a part have the same. */ part: u64, /** Bodies that are one piece have the same. */ piece: Option<u64>, name: String, material: String, /** What it was given on top of its material. */ wear: Option<app_doc::Wear>, threads: Vec<Winding>, /** Where an assembly has it. */ place: Option<Transform>, /** Never cut, whatever its shape is. */ whole: Option<bool>, /** How far it moves when everything is pulled apart. */ apart: Option<Vec3>, /** A cable: what it is made from, and its grams if they are known. */ cable: Option<(Said, Option<f64>)> }
/// The bars among them as the saw needs them, with the numbers of the parts list.
fn cut_list(of: &[Of]) -> Option<app_paper::List> {
    let mut seen: Vec<(&Of, u32)> = vec![];
    for q in of { if let Some(s) = seen.iter_mut().find(|s| s.0.part == q.part) { s.1 += 1; } else { seen.push((q, 1)); } }
    let rows: Vec<Vec<Value>> = seen.iter().enumerate().filter_map(|(i, (q, n))| { let (long, ends) = q.cut.as_ref()?; Some(vec![Value::Count(i as u32 + 1), Value::Text(q.name.clone()), Value::Length((long * 10.0).round() / 10.0), Value::Text(ends.english().into()), Value::Count(*n)]) }).collect();
    (!rows.is_empty()).then(|| app_paper::List { name: "Cut list".into(), head: ["No.", "Profile", "Length", "Ends", "Count"].map(String::from).to_vec(), rows })
}
/// The boards among them, with the numbers of the parts list.
fn board_list(of: &[Of]) -> Option<app_paper::List> {
    let mut seen: Vec<(&Of, u32)> = vec![];
    for q in of { if let Some(s) = seen.iter_mut().find(|s| s.0.part == q.part) { s.1 += 1; } else { seen.push((q, 1)); } }
    let long = |v: f64| Value::Length((v * 10.0).round() / 10.0);
    let rows: Vec<Vec<Value>> = seen.iter().enumerate().filter_map(|(i, (q, n))| { let (s, band) = q.wood.as_ref()?; Some(vec![Value::Count(i as u32 + 1), Value::Text(q.name.clone()), long(s[0]), long(s[1]), long(s[2]), Value::Text(if band.is_empty() { "–".into() } else { band.clone() }), Value::Count(*n)]) }).collect();
    (!rows.is_empty()).then(|| app_paper::List { name: "Boards".into(), head: ["No.", "Board", "Along grain", "Across", "Thick", "Band", "Count"].map(String::from).to_vec(), rows })
}
/// All of them, and what they are called together.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Made { name: String, list: Vec<Of>, /** The sizes of the part, if it has several. */ sizes: Option<app_paper::List> }

type Sheets = Vec<Arc<Sheet>>;
/// A change of the sheets that needs the solids, so it is made beside the window. It may run again if the sheets were changed meanwhile.
type Op = Arc<dyn Fn(&mut Sheets, &mut usize, &Solids) -> Result<Done, Said> + Send + Sync>;
#[derive(Default)]
pub struct Done { pub pick: Option<On>, pub say: Option<Said> }

/// A sheet as lines and triangles, ready for the window.
#[derive(Default)]
pub struct Drawn { pub page: Drawing, pub inks: Vec<Ink>, /** The parts that each section runs through: their row in the parts list, name, and whether they are left whole. */ pub cuts: Vec<(ViewId, Vec<(usize, String, bool)>)> }
pub struct Ink { pub of: Tag, pub layer: Layer, pub on: Rect, pub pen: f32, pub color: [u8; 3], pub lines: Vec<Vec<Pt>>, pub tris: Vec<[Pt; 3]> }

/// Where the paper stands: pixels for one millimetre, and the place of the paper in the middle of the stage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye { pub k: f32, pub c: Pt }

#[derive(Clone, Copy)]
enum Pull { Paper(Pt), View(ViewId, Vec2, Vec2), Size(SizeId, Vec2, Vec2), Table(TableId, Vec2, Vec2), /** A line by hand, and whether it has begun. */ Line(bool) }

pub struct Page {
    pub work: u32,
    /// Which sheet shows.
    pub at: usize,
    of: Made, pub solids: Option<Arc<Solids>>, no: u64,
    pub busy: bool,
    /// What the drawing on the screen was made of.
    told: Option<(u64, Sheets, usize)>, full: bool,
    pub drawn: Option<Arc<Drawn>>, pub lacks: Option<Arc<Vec<Lack>>>,
    /// What breaks the rules of the company on this sheet, and how much on which other ones.
    pub breaches: Option<Arc<Vec<Breach>>>, pub broken: Vec<(usize, usize)>,
    /// What is different on all sheets since the last change was written down, and the words somebody has written about it.
    pub changed: Arc<Vec<String>>, pub words: String,
    /// None: the whole sheet.
    pub eye: Option<Eye>,
    pub sel: Option<On>, pub hot: Option<Tag>, pub at_mm: Option<Vec2>,
    pub hand: Option<Hand>, /** The first of two lines. */ pub first: Option<(ViewId, Ref, Tag)>,
    /// The line of a tool that needs more than one place, on the paper, with what lies there for a section.
    pub trail: Vec<Vec2>, way: Vec<(ViewId, Ref)>,
    pull: Option<Pull>,
    todo: VecDeque<Op>,
}

pub fn v2(p: Pt) -> Vec2 { Vec2::new(f64::from(p.x), f64::from(p.y)) }
pub fn flat(p: Vec2) -> Pt { pt(p.x as f32, p.y as f32) }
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
fn body(s: &app_engine::Solid, of: &Of, many: bool) -> Result<Body, Said> {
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
    let mass = if let Some(c) = &of.cable { c.1 } else { b.mass().ok().filter(|_| material(&of.material).known()).map(|m| material(&of.material).grams(m.volume)) };
    Ok(Body { cut: of.cut.as_ref().map(|c| (c.0, c.1.english().to_string())), id: of.id, part: of.part, name: of.name.clone(), material: stuff_of(of), mass, at: m.at, out: m.out, face: m.face, tri: m.tri, faces, edges, place: of.place, whole: of.whole, piece: of.piece, apart: of.apart })
}
/// What the drawing says it is made of. Nothing if nobody has chosen that yet.
fn stuff_of(of: &Of) -> String { if let Some(c) = &of.cable { return c.0.english().to_string(); } let m = material(&of.material); if m.known() { m.finished(of.wear) } else { String::new() } }
/// The same for all of them. Copies of a part are worked out once, several parts at the same time.
fn all_bodies(list: &[app_engine::Solid], of: &[Of], why: &mut Option<String>) -> Vec<Body> {
    let mut first: Vec<usize> = vec![];
    let mut seen: HashMap<u64, usize> = HashMap::new();
    let which: Vec<usize> = of.iter().enumerate().map(|(i, o)| *seen.entry(o.mesh).or_insert_with(|| { first.push(i); first.len() - 1 })).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let run = || { let mut l = vec![]; while let Some(&i) = first.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) { l.push((which[i], body(&list[i], &of[i], first.len() > 20))); } l };
    let many = std::thread::available_parallelism().map_or(2, |n| n.get()).min(first.len()).max(1);
    let made: Vec<(usize, Result<Body, Said>)> = std::thread::scope(|s| { let l: Vec<_> = (1..many).map(|_| s.spawn(run)).collect(); let mut own = run(); for t in l { match t.join() { Ok(l) => own.extend(l), Err(e) => std::panic::resume_unwind(e) } } own });
    let mut done: Vec<Option<Body>> = vec![None; first.len()];
    for (i, b) in made { match b { Ok(b) => done[i] = Some(b), Err(e) => *why = Some(e.into()) } }
    of.iter().zip(which).filter_map(|(o, i)| Some(Body { cut: o.cut.as_ref().map(|c| (c.0, c.1.english().to_string())), id: o.id, part: o.part, piece: o.piece, name: o.name.clone(), material: stuff_of(o), place: o.place, whole: o.whole, apart: o.apart, ..done[i].clone()? })).collect()
}
/// Screws, pins and the like are never cut along, whatever their heads look like. A pin holder is none.
pub(crate) fn never_cut(name: &str) -> bool {
    let first = name.split([',', '(']).next().unwrap_or("").to_lowercase();
    let words: Vec<&str> = first.split(|c: char| !c.is_alphabetic()).filter(|w| w.len() > 2 && !matches!(*w, "iso" | "din" | "ansi")).collect();
    first.starts_with("ring for a ") || words.last().is_some_and(|w| ["screw", "bolt", "pin", "nut", "washer", "rivet", "stud", "shaft", "axle", "dowel", "key", "rod", "insert"].iter().any(|k| w.strip_suffix('s').unwrap_or(w) == *k))
}
/// A number that stays the same as long as these do.
pub(crate) fn stable(l: &[u64]) -> u64 { l.iter().flat_map(|x| x.to_le_bytes()).fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)) }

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
pub fn inks(d: &Drawing) -> Vec<Ink> {
    d.items.iter().map(|i| {
        let b = i.bounds();
        let (pen, color) = match &i.draw { Draw::Line { pen, .. } => (*pen, [0; 3]), Draw::Text(t) => (t.pen, [0; 3]), Draw::Fill { color, .. } => (0.0, *color) };
        let run = |l: &Vec<Vec2>| l.iter().map(|p| flat(*p)).collect::<Vec<_>>();
        let (lines, tris) = match &i.draw { Draw::Fill { edge, .. } => (vec![], cut(&run(edge))), _ => (i.strokes(0.02).iter().map(run).collect(), vec![]) };
        Ink { of: i.of, layer: i.layer, on: rect(b.min.x as f32, b.min.y as f32, b.w() as f32, b.h() as f32), pen: pen as f32, color, lines, tris }
    }).collect()
}

/// Today, for the title block.
pub fn today() -> String { crate::fault::stamp(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())).chars().take(10).collect() }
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

/// The STEP files that a part is made of, by their steps.
fn step_files(p: &app_doc::Part) -> Vec<(u32, Arc<String>)> { p.steps.iter().filter_map(|s| match &s.does { app_doc::Does::File(f) if !s.off && app_doc::pmi::has_some(&f.data) => Some((s.id, f.data.clone())), _ => None }).collect() }
/// Sizes and tolerances that came with STEP files go onto new sheets, where they hold on to the same faces.
fn bring_sizes(l: &mut [Sheet], all: &Solids, bodies: &[app_engine::Solid], files: &[(u32, Arc<String>)]) -> Option<Said> {
    let mut sum = app_paper::Taken::default();
    let mut drawn = 0;
    for (step, data) in files {
        let found = app_doc::pmi::read(data);
        drawn += found.drawn;
        sum.left += found.left;
        // the faces of a file are counted through all of its solids
        let at: HashMap<u32, (usize, usize)> = bodies.iter().enumerate().flat_map(|(b, s)| s.faces.iter().enumerate().filter_map(move |(i, f)| match f.side { app_doc::names::Side::Piece(k) if f.step == *step && f.copy == 0 => Some((k, (b, i))), _ => None })).collect();
        let from: Vec<usize> = found.counts.iter().scan(0, |n, c| { let i = *n; *n += c; Some(i) }).collect();
        let here = |l: &[(usize, usize)]| l.iter().filter_map(|(s, f)| at.get(&((from.get(*s)? + f) as u32)).copied()).collect::<Vec<_>>();
        let told: Vec<app_paper::Told> = found.told.iter().map(|t| app_paper::Told { a: here(&t.a), b: here(&t.b), ..t.clone() }).collect();
        let t = app_paper::take(l, all, &told);
        sum = app_paper::Taken { there: sum.there + t.there, left: sum.left + t.left, other: sum.other + t.other };
    }
    let more = Said::join([(sum.left > 0).then(|| say!("{} could not be placed", sum.left)), (sum.other > 0).then(|| say!("{n} says another size than the shape has|{n} say another size than the shape has", n = sum.other))].into_iter().flatten(), ", ");
    if sum.there + sum.left > 0 { { let on = say!("{n} size or tolerance of the file is on the drawing|{n} sizes and tolerances of the file are on the drawing", n = sum.there); Some(if more.is_empty() { on } else { on.then(more, ". ") }) } }
    else if drawn > 0 { Some(say!("The {drawn} notes in this file are only drawn beside the part, not tied to its faces, so they cannot be taken over")) } else { None }
}
/// The sizes and tolerances of the sheets, tied to the faces of the bodies as they are listed here, and how many have no word in a file.
pub(crate) fn carried(of: &Made, bodies: &[app_engine::Solid], sheets: &[Arc<Sheet>]) -> (Vec<app_paper::Told>, usize) {
    let mut why = None;
    let l = all_bodies(bodies, &of.list, &mut why);
    // with a body missing the others would be counted wrong
    if l.len() != bodies.len() { return (vec![], sheets.iter().map(|s| s.sizes.len()).sum()); }
    app_paper::carried(&sheets.iter().map(|s| &**s).collect::<Vec<_>>(), &Solids::new(&l))
}
/// What is different since the last change was written down.
fn differences(l: &[Arc<Sheet>], all: &Solids) -> Vec<String> {
    let many = l.iter().filter(|s| s.list == 0).count() > 1;
    l.iter().enumerate().filter(|s| s.1.list == 0).flat_map(|(i, s)| s.changed(all).into_iter().map(move |t| if many { format!("Sheet {}: {t}", i + 1) } else { t })).collect()
}

struct Came { of: Option<(Made, Arc<Solids>)>, was: Sheets, now: Sheets, at: usize, op: Option<(Op, Result<(Sheets, usize, Done), Said>)>, drawn: Arc<Drawn>, lacks: Option<Arc<Vec<Lack>>>, breaches: Option<Arc<Vec<Breach>>>, broken: Vec<(usize, usize)>, changed: Vec<String>, why: Option<Said>, /** What became of the sizes that a STEP file brought. */ brought: Option<Said> }

impl Page {
    /// Whether a line is being drawn with the button held.
    pub fn by_hand(&self) -> bool { matches!(self.pull, Some(Pull::Line(true))) }
}

impl App {
    pub fn paper(&self) -> Option<&Page> { self.paper.as_ref().filter(|p| self.here == Some(p.work)) }
    /// The sheet that shows.
    pub fn sheet_now(&self) -> Option<&Arc<Sheet>> { self.work()?.sheets().get(self.paper()?.at) }

    pub fn open_paper(&mut self) {
        self.close_howto();
        self.close_stack();
        if self.paper().is_some() { return; }
        self.leave_open();
        if self.tool().is_some() { self.leave_tool(true); }
        self.close_picture();
        self.close_trial();
        self.close_make();
        self.close_flat();
        self.close_print();
        self.close_mill();
        self.close_nest();
        self.close_differ();
        (self.menu, self.ring, self.find, self.sheet, self.export) = (None, None, None, None, None);
        self.dirty = true;
        if self.work().is_none() { self.tell(say!("Open a part first"), None); return; }
        self.show_table(false);
        self.asm_halt();
        let (t, soon) = (self.t, self.asm().is_some() && !self.shapes_ready());
        let Some(w) = self.work_mut() else { return };
        let none = match &mut w.asm {
            Some(a) => { (a.joining, a.pull, a.hot, a.list, a.explode, a.apart, a.apart_to) = (None, None, None, false, false, 0.0, 0.0); (a.want, a.swap) = (None, None); a.sel.clear(); !soon && a.pieces.iter().all(|p| p.is().hide || a.doc.hidden(p.comp)) }
            None => w.shown.iter().all(|s| w.part.look(s.solid.id).hide),
        };
        if none { self.tell(say!("There is nothing solid to draw yet"), None); return; }
        w.film = None;
        w.sel.clear();
        w.cut.open = false;
        w.show_cut();
        w.paint(t, true);
        let work = w.id;
        self.paper = Some(Page { work, at: 0, of: Made::default(), solids: None, no: 0, busy: false, told: None, full: false, drawn: None, lacks: None, changed: Arc::default(), words: String::new(), eye: None, sel: None, hot: None, at_mm: None, hand: None, first: None, trail: vec![], way: vec![], breaches: None, broken: vec![], pull: None, todo: VecDeque::new() });
        self.sized();
        self.paper_tick();
    }
    pub fn close_paper(&mut self) {
        let Some(p) = self.paper.take() else { return };
        if let Some(w) = self.works.iter_mut().find(|w| w.id == p.work) { w.table.drawn = false; w.rows_changed(); }
        (self.typing, self.live, self.grab) = (None, None, None);
        self.settle();
        self.sized();
    }

    /// What the drawing has to be made of, or nothing while the part is on its way.
    pub(crate) fn paper_of(&self) -> Option<(Made, Vec<app_engine::Solid>)> {
        let w = self.work()?;
        if let Some(a) = &w.asm { return if self.shapes_ready() { Some(self.paper_asm(a)) } else { None }; }
        if w.quick || w.pale || w.have != w.no || w.asked != w.no { return None; }
        let threads = w.drawn_threads();
        let shown = || w.shown.iter().filter(|s| !w.part.look(s.solid.id).hide);
        // bars and plates that are alike share a row, as in the cut list, and have the same number
        let cuts = w.built.as_ref().filter(|b| !b.bars.is_empty() || !b.plates.is_empty()).map(|b| app_engine::cuts::list(&w.part, b)).unwrap_or_default();
        let mut alike: HashMap<app_doc::names::Body, (u64, String, Option<(f64, Said)>)> = HashMap::new();
        for r in &cuts.rows { for b in &r.bodies { alike.insert(*b, (r.bodies[0].number(), r.name.clone(), Some((r.cut.len, r.ends_told())))); } }
        for r in &cuts.plates { for b in &r.bodies { alike.insert(*b, (r.bodies[0].number(), r.name.clone(), None)); } }
        let planks = w.sawn();
        let mut wood: HashMap<app_doc::names::Body, ([f64; 3], String)> = HashMap::new();
        for r in &planks.rows { for b in &r.bodies { alike.insert(*b, (r.bodies[0].number(), r.name().into(), None)); wood.insert(*b, ([r.panel.l, r.panel.w, r.panel.t], r.panel.bands_told().into())); } }
        let order: HashMap<u64, usize> = cuts.rows.iter().map(|r| r.bodies[0]).chain(cuts.plates.iter().map(|r| r.bodies[0])).chain(planks.rows.iter().map(|r| r.bodies[0])).enumerate().map(|(i, b)| (b.number(), i)).collect();
        let mut l: Vec<(Of, app_engine::Solid)> = shown().map(|s| { let id = s.solid.id; let own = alike.remove(&id); let (part, name, cut) = own.unwrap_or_else(|| (id.number(), if w.shown.len() == 1 { w.part.name.clone() } else { String::from(w.body_name(id)) }, None)); (Of { metal: w.metal_of(id), mesh: s.seen.mesh.id, id: id.number(), part, piece: None, name, cut, wood: wood.remove(&id), material: w.part.material_of(id).to_string(), wear: w.part.look(id).wear(), threads: threads.iter().filter(|t| t.body == id).copied().collect(), place: None, whole: None, apart: None, cable: None }, s.solid.clone()) }).collect();
        if !order.is_empty() { l.sort_by_key(|x| order.get(&x.0.part).copied().unwrap_or(usize::MAX)); }
        let (list, solids) = l.into_iter().unzip();
        Some((Made { name: w.part.name.clone(), list, sizes: w.sizes_list() }, solids))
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
            let (of, row, flip) = p.which;
            let one = [u64::from(p.comp.number()), u64::from(of), row.map_or(0, |r| r as u64 + 1), *n];
            let like = |t: &crate::asm::list::Told| (t.of, t.row, t.only) == (of, row, p.only);
            let no = told.iter().position(|t| like(t) && t.flip == flip).or_else(|| told.iter().position(like)).unwrap_or(told.len());
            let name = told.get(no).map_or_else(|| String::from(a.name(p.comp)), |t| String::from(t.name.clone()));
            let whole = never_cut(&name).then_some(true);
            let place = p.local.then(&a.doc.mech.world(p.comp).transform());
            (Of { metal: None, cut: None, wood: None, mesh: f.shown.seen.mesh.id, id: stable(&[one[0], one[1], one[2], one[3], body]), part: no as u64 + 1, piece: Some(stable(&[one[0], one[1], one[2], one[3], p.only.map_or(0, |b| b.number())])), name, material: f.material.clone(), wear: f.wear, threads: f.threads.clone(), place: Some(place), whole, apart: a.ways.get(i).map(|w| *w * crate::asm::apart::FREE), cable: None }, f.shown.solid.clone())
        }).collect();
        // cables come after the parts, each one with a number of its own
        let (made, no) = a.cable_bodies();
        let mut had: Vec<u32> = vec![];
        for (i, c) in made.iter().enumerate() {
            if !had.contains(&c.cable) { had.push(c.cable); }
            let one = [u64::from(c.cable), u64::MAX, i as u64];
            let faces = (0..64).map(|i| Face { step: c.cable, side: app_doc::Side::Wall(i), copy: i, near: [0.0; 3], comp: 0 }).collect();
            let solid = app_engine::Solid { id: app_doc::Body { step: c.cable, piece: i as u32 }, body: c.body.clone(), key: Default::default(), faces: Arc::new(faces) };
            // numbers of shapes go up from one, so these come from the other end
            l.push((Of { metal: None, cut: None, wood: None, mesh: u64::MAX - (no << 16) - i as u64, id: stable(&one), part: (told.len() + 1 + had.len()) as u64, piece: Some(stable(&one[..2])), name: a.doc.cables.get(&c.cable).map_or_else(String::new, |c| c.name.clone()), material: String::new(), wear: None, threads: vec![], place: None, whole: Some(true), apart: None, cable: a.doc.cables.get(&c.cable).zip(a.cables.runs.get(&c.cable)).map(|(c, r)| (crate::asm::flat::made(c, r), crate::asm::flat::grams(c, r))) }, solid));
        }
        l.sort_by_key(|x| x.0.part);
        let (list, solids) = l.into_iter().unzip();
        (Made { name: self.work().map_or(String::new(), |w| w.part.name.clone()), list, sizes: None }, solids)
    }

    /// Keeps the drawing up to date with the part and with the sheet.
    pub fn paper_tick(&mut self) {
        if self.paper.is_none() { return; }
        if self.paper().is_none() { self.close_paper(); return; }
        // what the sizes weigh is only worked out where it is asked for
        if let Some(w) = self.work_mut() { let on = w.sheets().iter().any(|s| s.tables.iter().any(|t| t.what == Lists::Own(crate::variants::SIZES.into()))); if on != w.table.drawn { w.table.drawn = on; w.rows_changed(); } }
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
        let (old, wish, both) = (p.solids.clone(), Wish { third: self.set.third, unit: unit(self.set.inches), template: if was.is_empty() { self.template_new() } else { None }, rules: if was.is_empty() { self.rules_new() } else { None }, ..Wish::default() }, self.set.both);
        let (by, id, hands) = (self.set.drawn_by.clone(), p.work, self.hands());
        let files = if was.is_empty() && w.asm.is_none() { step_files(&w.part) } else { vec![] };
        let Some(p) = &mut self.paper else { return };
        let op = p.todo.pop_front();
        p.busy = true;
        self.worker.quiet(move || {
            let (mut of, mut why, mut brought, mut faces) = (None, None, None, vec![]);
            let all = match (new, old) {
                (Some((o, bodies)), _) => {
                    let mut all = Solids::new(&all_bodies(&bodies, &o.list, &mut why)).called(&o.name);
                    // a part from one sheet has a flat pattern too
                    if let ([one], [of]) = (&bodies[..], &o.list[..]) && of.place.is_none() && let Some(b) = crate::blank::blank(one, of.id, of.metal.as_ref()) { all = all.with_blank(b); }
                    for l in [cut_list(&o.list), board_list(&o.list)].into_iter().flatten() { all = all.with_list(l); }
                    if let Some(l) = &o.sizes { all = all.with_list(l.clone()); }
                    let all = Arc::new(all);
                    of = Some((o, all.clone()));
                    if !files.is_empty() && all.len() == bodies.len() { faces = bodies; }
                    all
                }
                (None, Some(a)) => a,
                (None, None) => Arc::new(Solids::new(&[])),
            };
            let (mut now, mut at) = (was.clone(), at);
            if now.is_empty() {
                let mut l = Sheet::propose_all(&all, &wish);
                if !faces.is_empty() { brought = bring_sizes(&mut l, &all, &faces, &files); }
                for mut s in l { if both { s.set_unit(&all, wish.unit, true); } (s.title.date, s.title.by) = (today(), by.clone()); s.mend_all(&all, &hands); now.push(Arc::new(s)); }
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
            let breaches = full.then(|| Arc::new(show[at].breaches(&all, &hands)));
            let broken = if full { show.iter().enumerate().filter(|s| s.0 != at).map(|(i, s)| (i, s.breaches(&all, &hands).iter().filter(|b| !breaches.as_ref().is_some_and(|l| l.iter().any(|q| q.what == b.what && matches!(q.on, Where::Sheet | Where::Field(_))))).count())).filter(|s| s.1 > 0).collect() } else { vec![] };
            let changed = if full { differences(show, &all) } else { vec![] };
            let cuts = if all.len() > 1 { show[at].views.iter().filter(|v| matches!(v.what, What::Section { .. })).map(|v| (v.id, show[at].cut_parts(&all, v.id))).collect() } else { vec![] };
            let drawn = Arc::new(Drawn { inks: inks(&page), page, cuts });
            let came = Came { of, was, now, at, op, drawn, lacks, breaches, broken, changed, why: why.map(Said::from), brought };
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
        let mut say = c.why.map(|e| say!("A part of it cannot be drawn: {e}")).or(c.brought);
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
        if c.lacks.is_some() { (p.lacks, p.changed) = (c.lacks, Arc::new(c.changed)); (p.breaches, p.broken) = (c.breaches, c.broken); }
        if p.pull.is_none() && self.typing.as_ref().is_none_or(|t| t.was.is_none()) && self.live.as_ref().is_none_or(|l| !l.moving) { self.settle(); }
        if let Some(s) = say { self.tell(&s, None); }
    }
    /// The drawing on the screen is not the last one yet.
    pub fn paper_busy(&self) -> bool { !self.stuck() && self.paper().is_some_and(|p| p.busy || !p.todo.is_empty() || p.solids.is_none() || self.work().is_some_and(|w| p.told.as_ref().is_none_or(|t| !same(&t.1, w.sheets())))) }

    // ---- changing ----
    /// A change that needs the solids.
    pub fn paper_do(&mut self, f: impl Fn(&mut Sheet, &Solids) -> Result<Done, Said> + Send + Sync + 'static) { self.paper_all(move |l, i, all| match l.get_mut(*i) { Some(s) => f(Arc::make_mut(s), all), None => Err(say!("This sheet is gone")) }); }
    pub fn paper_all(&mut self, f: impl Fn(&mut Sheets, &mut usize, &Solids) -> Result<Done, Said> + Send + Sync + 'static) { if let Some(p) = &mut self.paper { p.todo.push_back(Arc::new(f)); } self.dirty = true; self.paper_tick(); }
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
    /// Millimetres or inches, on every sheet of the drawing. The part stays as it is.
    pub fn paper_unit(&mut self, inches: bool, both: bool) {
        (self.set.inches, self.set.both) = (inches, both);
        self.keep_settings();
        self.paper_all(move |l, _, all| { for s in l.iter_mut() { Arc::make_mut(s).set_unit(all, unit(inches), both); } Ok(Done::default()) });
    }
    /// How many decimals sizes have, on every sheet.
    pub fn paper_places(&mut self, n: Option<u8>) { self.paper_all(move |l, _, all| { for s in l.iter_mut() { let s = Arc::make_mut(s); s.places = n; s.arrange(all, Arrange::New); } Ok(Done::default()) }); }
    /// Lays the sheet out anew. What stands in the title block stays.
    pub fn paper_again(&mut self) {
        if let Some(p) = &mut self.paper { (p.eye, p.sel) = (None, None); }
        self.paper_do(|s, all| { *s = s.anew(all, &Wish { third: s.third, ..Wish::default() }); Ok(Done { pick: None, say: Some(say!("The sheet is laid out anew. Ctrl Z brings the old one back.")) }) });
    }
    pub fn paper_new(&mut self) {
        if let Some(p) = &mut self.paper { (p.eye, p.sel) = (None, None); }
        self.paper_all(|l, i, _| { let o = &l[*i]; let mut s = Sheet::new(o.paper, o.upright); s.like(o); s.scale = if o.list > 0 { 1.0 } else { o.scale }; l.push(Arc::new(s)); *i = l.len() - 1; Ok(Done { pick: None, say: Some(say!("A new empty sheet. Add views to it.")) }) });
    }
    pub fn paper_go(&mut self, i: usize) { if let Some(p) = &mut self.paper { (p.at, p.sel, p.hot, p.first, p.eye) = (i, None, None, None, None); } self.dirty = true; self.paper_tick(); }
    pub fn paper_drop(&mut self, i: usize) {
        if let Some(p) = &mut self.paper { (p.eye, p.sel) = (None, None); }
        // the pages of a list belong together
        if self.work().and_then(|w| w.sheets().get(i)).is_some_and(|s| s.list > 0) {
            self.paper_all(|l, at, _| { if l.iter().all(|s| s.list > 0) { return Err(say!("A drawing has at least one sheet")); } *at = l[..*at].iter().filter(|s| s.list == 0).count(); l.retain(|s| s.list == 0); *at = (*at).min(l.len() - 1); Ok(Done { pick: None, say: Some(say!("The parts list is gone. Ctrl Z brings it back.")) }) });
            return;
        }
        self.paper_all(move |l, at, _| { if l.len() < 2 { return Err(say!("A drawing has at least one sheet")); } if i < l.len() { l.remove(i); } if *at > i || *at >= l.len() { *at -= 1; } Ok(Done::default()) });
    }
    pub fn paper_view(&mut self, what: What) {
        let shade = matches!(&what, What::From(l) if *l == Look::iso());
        self.paper_do(move |s, all| {
            let (id, paper, room) = s.roomy(all, |s| Ok(s.put(all, what.clone())))?;
            if shade && let Some(v) = s.view_mut(id) { (v.shade, v.hidden, v.marks) = (true, false, false); }
            Ok(Done { pick: Some(On::View(id)), say: grown(paper, room).map(Said::from) })
        });
    }
    /// A sheet on which the assembly is pulled apart.
    pub fn paper_apart(&mut self) {
        if let Some(p) = &mut self.paper { (p.eye, p.sel) = (None, None); }
        self.paper_all(|l, at, all| {
            let o = &l[*at];
            let Some(mut s) = Sheet::propose_apart(all, &Wish { third: o.third, unit: o.unit, template: o.template.clone(), ..Wish::default() }) else { return Err(say!("There is only one part, so nothing can be pulled apart")) };
            s.like(o);
            // the list stays the last
            let i = l.iter().position(|s| s.list > 0).unwrap_or(l.len());
            l.insert(i, Arc::new(s));
            *at = i;
            Ok(Done { pick: None, say: Some(say!("Pulled apart, on a sheet of its own")) })
        });
    }
    /// The sheet that a bent part is cut from, with a table of its bends: here if there is room for it, else on a sheet of its own.
    pub fn paper_flat(&mut self) {
        if let Some(p) = &mut self.paper { (p.eye, p.sel) = (None, None); }
        self.paper_all(|l, at, all| {
            if !all.unfolds() { return Err(say!("This part is not bent from one sheet, so there is nothing to lay flat")); }
            let shows = |s: &Sheet| s.views.iter().find(|v| v.flat).map(|v| v.id);
            if let Some((i, v)) = l.iter().enumerate().find_map(|(i, s)| Some((i, shows(s)?))) { *at = i; return Ok(Done { pick: Some(On::View(v)), say: Some(say!("The flat pattern is here already")) }); }
            let tight = |s: &Sheet| s.draw(all).sizes.iter().filter(|q| q.tight).count();
            let mut s = (*l[*at]).clone();
            if s.list == 0 && let Ok((id, true)) = s.put_flat(all) && tight(&s) <= tight(&l[*at]) {
                l[*at] = Arc::new(s);
                return Ok(Done { pick: Some(On::View(id)), say: None });
            }
            let o = &l[*at];
            let Some(mut s) = Sheet::propose_flat(all, &Wish { third: o.third, unit: o.unit, template: o.template.clone(), ..Wish::default() }) else { return Err(say!("This part can not be laid flat")) };
            s.like(o);
            let i = l.iter().position(|s| s.list > 0).unwrap_or(l.len());
            l.insert(i, Arc::new(s));
            *at = i;
            Ok(Done { pick: None, say: Some(say!("The flat pattern, on a sheet of its own")) })
        });
    }
    /// The table with the bends of the flat pattern, together with that if it is not there yet.
    pub fn paper_bends(&mut self) {
        if self.paper().is_some_and(|p| self.work().and_then(|w| w.sheets().get(p.at)).is_none_or(|s| s.bend_view().is_none())) { return self.paper_flat(); }
        self.paper_do(|s, all| {
            let v = s.bend_view().ok_or(say!("The bend table is there already. Click it to change it."))?;
            let (id, paper, room) = s.roomy(all, |s| s.bend_table(all, v))?;
            Ok(Done { pick: Some(On::Table(id)), say: grown(paper, room).map(Said::from) })
        });
    }
    /// The table with all parts: on this sheet if it is short, else on sheets of its own.
    pub fn paper_parts(&mut self) {
        self.paper_all(|l, at, all| {
            if l.iter().any(|s| s.list > 0) {
                if l.iter().all(|s| s.list > 0) { return Err(say!("A drawing has at least one sheet")); }
                *at = l[..*at].iter().filter(|s| s.list == 0).count().min(l.iter().filter(|s| s.list == 0).count() - 1);
                l.retain(|s| s.list == 0);
                return Ok(Done::default());
            }
            let (on, short) = (!l[*at].parts, l[*at].list_fits(all));
            let numbers = l.iter().any(|s| s.views.iter().any(|v| v.numbers));
            let s = Arc::make_mut(&mut l[*at]);
            s.parts = on && short;
            if !on || !numbers { if let Some(v) = s.views.first_mut() { v.numbers = on; } if on { s.number_rest(all); } else { for v in &mut s.views { v.numbers = false; } } s.arrange(all, Arrange::New); }
            if !on || short { return Ok(Done::default()); }
            let mut page = Sheet::new(s.paper.kind()[0], true);
            page.like(s);
            page.list = 1;
            l.push(Arc::new(page));
            Ok(Done { pick: None, say: Some(say!("The parts list is long, so it has sheets of its own")) })
        });
    }
    /// A table with all holes of the view that is picked, or of the one that looks into most of them.
    pub fn paper_holes(&mut self) {
        let picked = match self.paper().and_then(|p| p.sel) { Some(On::View(v)) => Some(v), _ => None };
        self.paper_do(move |s, all| {
            if s.list > 0 { return Err(say!("This sheet holds the parts list. Take one with views.")); }
            let Some(v) = picked.or_else(|| s.hole_view(all)) else {
                return Err(if s.tables.iter().any(|t| matches!(t.what, Lists::Holes { .. })) { say!("The views that look into holes have their table already. Click it to change it.") } else { say!("No view on this sheet looks into a hole. Add the view from that side first.") }.into());
            };
            let (id, paper, room) = s.roomy(all, |s| s.hole_table(all, v))?;
            Ok(Done { pick: Some(On::Table(id)), say: grown(paper, room).map(Said::from) })
        });
    }
    /// A list that came with the part, on the sheet or off it.
    pub fn paper_list(&mut self, name: String) {
        self.paper_do(move |s, all| {
            if let Some(id) = s.tables.iter().find(|t| t.what == Lists::Own(name.clone())).map(|t| t.id) { s.remove_table(id); return Ok(Done::default()); }
            let (id, paper, room) = s.roomy(all, |s| s.own_table(all, &name))?;
            Ok(Done { pick: Some(On::Table(id)), say: grown(paper, room).map(Said::from) })
        });
    }
    /// The list of the changes, on this sheet or off it.
    pub fn paper_changes(&mut self) {
        self.paper_do(|s, all| {
            if let Some(id) = s.tables.iter().find(|t| t.what == Lists::Changes).map(|t| t.id) { s.remove_table(id); return Ok(Done::default()); }
            let (id, paper, room) = s.roomy(all, |s| Ok(s.list_changes(all)))?;
            Ok(Done { pick: Some(On::Table(id)), say: grown(paper, room).map(Said::from) })
        });
    }
    /// Writes a change down on all sheets: with the words somebody wrote, else with what is different.
    pub fn paper_revise(&mut self) {
        let (words, by) = (self.paper().map_or(String::new(), |p| p.words.trim().to_string()), self.set.drawn_by.clone());
        self.paper_all(move |l, at, all| {
            let first = l.iter().all(|s| s.changes.is_empty());
            let what = if !words.is_empty() { words.clone() } else if first { "First issue".to_string() } else { differences(l, all).join(", ") };
            if what.is_empty() { return Err(say!("Write what has changed.")); }
            let Some(now) = l.get(*at) else { return Err(say!("This sheet is gone")) };
            let by = if now.title.by.trim().is_empty() { by.clone() } else { now.title.by.clone() };
            let c = Change { letter: now.next_change(), what, date: today(), by };
            for s in l.iter_mut() { Arc::make_mut(s).note_change(all, &c); }
            // one list is enough for a drawing: it grows where it is
            let on = l.iter().position(|s| s.tables.iter().any(|t| t.what == Lists::Changes)).or_else(|| if first { l.iter().position(|s| s.list == 0) } else { None });
            let mut say = say!("Written down as {}", c.letter);
            if let Some(i) = on {
                let (_, paper, room) = Arc::make_mut(&mut l[i]).roomy(all, |s| Ok(s.list_changes(all)))?;
                if let Some(t) = grown(paper, room) { say = say.sentence().then(t, " "); }
            }
            Ok(Done { pick: None, say: Some(say) })
        });
        if let Some(p) = &mut self.paper { p.words.clear(); }
    }
    /// Other words for a change that is written down already, on all sheets.
    pub fn change_words(&mut self, i: usize, f: impl Fn(&mut Change) + Send + Sync + 'static) {
        self.paper_all(move |l, _, all| {
            for s in l.iter_mut() { let s = Arc::make_mut(s); if let Some(c) = s.changes.get_mut(i) { f(c); } s.arrange(all, Arrange::New); }
            Ok(Done::default())
        });
    }
    pub fn table_set(&mut self, id: TableId, f: impl Fn(&mut app_paper::Table) + Send + Sync + 'static) { self.paper_tidy(move |s| if let Some(t) = s.table_mut(id) { f(t); }); }

    pub fn paper_delete(&mut self) {
        let Some(o) = self.paper().and_then(|p| p.sel) else { return };
        match o {
            On::Size(id) => { self.paper_set(|s| s.remove(id)); self.tell_undo(say!("The size is gone")); }
            On::View(id) => { let n = self.sheet_now().map_or(0, |s| s.kids(id).len()); self.paper_set(|s| s.remove_view(id)); self.tell_undo(if n > 0 { say!("The view is gone, with those made from it") } else { say!("The view is gone") }); }
            On::Table(id) => { self.paper_set(|s| s.remove_table(id)); self.tell_undo(say!("The table is gone")); }
            On::Cell(_) | On::Change | On::Template | On::Rules => return,
        }
        if let Some(p) = &mut self.paper { (p.sel, p.hot) = (None, None); }
    }
    fn tell_undo(&mut self, s: Said) {
        let is = |a: &App| a.work().map(|w| w.sheets().clone());
        let was = is(self);
        self.tell_until(s, (say!("Undo"), crate::kit::act(|a| a.undo())), move |a| match (&is(a), &was) { (Some(a), Some(b)) => !same(a, b), _ => true });
    }
    pub fn paper_cure(&mut self, i: Option<usize>) {
        let Some(l) = self.paper().and_then(|p| p.lacks.clone()) else { return };
        self.paper_do(move |s, all| {
            if s.list > 0 { return Ok(Done::default()); }
            let one = i.and_then(|i| l.get(i));
            if i.is_some() && one.is_none() { return Ok(Done::default()); }
            let add = |s: &mut Sheet| { let last = s.cure_all(all, one); s.arrange(all, Arrange::New); last };
            // a view needs room of its own, sizes alone never change the paper
            let view = one.map_or_else(|| l.iter().any(|l| l.onto.is_some()), |l| l.onto.is_some());
            let (last, paper, room) = if view { s.roomy(all, |s| Ok((add(s), true)))? } else { (add(s), None, true) };
            Ok(Done { pick: last.filter(|_| one.is_some()).map(|l| match l { Ok(q) => On::Size(q), Err(v) => On::View(v) }), say: grown(paper, room) })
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
        let line = matches!(self.paper()?.hand, Some(Hand::Size | Hand::Finish | Hand::Datum | Hand::Form(_) | Hand::Zero(_) | Hand::Straight));
        if let Some(i) = d.page.pick(at, reach) && (!line || matches!(i.of, Tag::Line { .. })) && !matches!(i.of, Tag::Frame) { return Some(i.of); }
        if line { return None; }
        if let Some(t) = d.page.tables.iter().find(|t| t.on.has(at)) { return Some(Tag::Table(t.table)); }
        if let Some(s) = self.sheet_now() && let Some(i) = s.cell_at(at) { return Some(Tag::Title(i)); }
        d.page.views.iter().filter(|v| v.on.has(at)).min_by(|a, b| (a.on.w() * a.on.h()).total_cmp(&(b.on.w() * b.on.h()))).map(|v| Tag::View(v.view))
    }
    /// What is taken when this is clicked.
    pub fn paper_pick(tag: Tag) -> Option<On> { match tag { Tag::Size(s) => Some(On::Size(s)), Tag::Table(t) => Some(On::Table(t)), Tag::Line { view, .. } | Tag::View(view) | Tag::From(view) => Some(On::View(view)), Tag::Title(i) => Some(On::Cell(i)), Tag::Frame | Tag::Part(_) => None } }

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
                if let Some(q) = &mut self.paper { q.at_mm = Some(at); if q.hot != hot || hand && (q.first.is_some() || !q.trail.is_empty()) { q.hot = hot; self.still = false; } }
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
                let crop = d.button == 0 && self.paper().is_some_and(|p| p.hand == Some(Hand::Crop));
                let pull = match on {
                    _ if crop => Some(Pull::Line(false)),
                    Some(On::View(v)) if d.button == 0 && !hand && self.paper().is_some_and(|p| !p.busy || p.told.is_some()) => self.sheet_now().and_then(|s| s.view(v)).map(|q| Pull::View(v, at, q.at)),
                    Some(On::Size(s)) if d.button == 0 && !hand => self.paper().and_then(|p| p.drawn.as_ref()?.page.sizes.iter().find(|m| m.size == s).map(|m| Pull::Size(s, at, m.on))),
                    Some(On::Table(s)) if d.button == 0 && !hand => self.paper().and_then(|p| p.drawn.as_ref()?.page.tables.iter().find(|m| m.table == s).map(|m| Pull::Table(s, at, m.on.min))),
                    _ => None,
                };
                if let Some(p) = &mut self.paper { p.pull = Some(pull.unwrap_or(Pull::Paper(eye.c))); }
                self.still = true;
            }
            Raw::Drag(d) => {
                if !d.moved { return true; }
                let (at, from, e) = (self.paper_at(d.at), self.paper_at(d.from), self.paper_eye());
                match self.paper().and_then(|p| p.pull) {
                    Some(Pull::Paper(c)) => if let Some(p) = &mut self.paper { p.eye = Some(Eye { k: e.k, c: c - (d.at - d.from) * (1.0 / e.k) }); },
                    Some(Pull::View(v, from, was)) => { if let Some(p) = &mut self.paper { p.sel = Some(On::View(v)); } self.paper_change(|s| s.move_view(v, was + (at - from))); }
                    Some(Pull::Size(id, from, was)) => { let all = self.paper().and_then(|p| p.solids.clone()); if let Some(p) = &mut self.paper { p.sel = Some(On::Size(id)); } if let Some(all) = all { self.paper_change(|s| { let _ = s.move_size(&all, id, was + (at - from)); }); } }
                    Some(Pull::Table(id, from, was)) => { let all = self.paper().and_then(|p| p.solids.clone()); if let Some(p) = &mut self.paper { p.sel = Some(On::Table(id)); } if let Some(all) = all { self.paper_change(|s| s.move_table(&all, id, was + (at - from))); } }
                    Some(Pull::Line(begun)) => if let Some(p) = &mut self.paper {
                        // a hand that pulls begins anew
                        if !begun { p.trail = vec![from]; p.pull = Some(Pull::Line(true)); }
                        if p.trail.last().is_none_or(|q| q.dist(at) * f64::from(e.k) > 2.0) { p.trail.push(at); }
                        self.dirty = true;
                    },
                    None => {}
                }
                self.paper_tick();
            }
            Raw::Up(d) => {
                let pull = self.paper.as_mut().and_then(|p| p.pull.take());
                // also when nothing was dragged: what was typed before may have come onto the sheet while the button was down
                if pull.is_some() { self.settle(); }
                if let Some(Pull::Line(true)) = pull { self.paper_crop(true); return true; }
                if d.moved { self.dirty = true; self.paper_tick(); return true; }
                if d.button != 0 { return true; }
                let at = self.paper_at(d.at);
                if d.double && self.paper().is_some_and(|p| matches!(p.hand, Some(Hand::Way | Hand::Crop))) { self.paper_line_end(); } else if let Some(h) = self.paper().and_then(|p| p.hand) { self.paper_hand_on(h, at); } else {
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
        if let Some(On::Cell(i)) = on && self.sheet_now().is_some_and(|s| crate::view::paper::writes(s, i)) { self.focus = Some(app_ui::el::key(("cell", i))); }
        self.dirty = true;
    }

    // ---- tools ----
    pub fn paper_hand(&mut self, h: Hand) { if let Some(p) = &mut self.paper { p.hand = if p.hand == Some(h) { None } else { Some(h) }; (p.first, p.sel) = (None, None); (p.trail, p.way) = (vec![], vec![]); } self.dirty = true; }
    /// The same, but it never puts the tool down.
    pub fn paper_take(&mut self, h: Hand) { if self.paper().is_some_and(|p| p.hand != Some(h)) { self.paper_hand(h); } }
    /// A click with a tool in the hand.
    fn paper_hand_on(&mut self, h: Hand, at: Vec2) {
        self.dirty = true;
        let Some(p) = self.paper() else { return };
        let (Some(d), Some(all), Some(sheet)) = (p.drawn.clone(), p.solids.clone(), self.sheet_now().cloned()) else { return };
        let reach = f64::from(7.0 / self.paper_eye().k);
        let hit = d.page.pick(at, reach).and_then(|i| if let Tag::Line { view, of } = i.of { let s = d.page.views.iter().find(|s| s.view == view)?; let (look, q) = s.there(at); Some((view, sheet.solids_of(&all, view).line_ref(&look, of, q, 0.8 * reach / s.scale())?, i.of)) } else { None });
        let over = d.page.views.iter().find(|v| v.on.grown(3.0).has(at)).map(|v| (v.view, v.there(at).1));
        let first = p.first;
        match h {
            Hand::Size => match (first, hit) {
                (None, None) => self.tell(say!("Click a line of the part"), None),
                (None, Some(hit)) => { if let Some(p) = &mut self.paper { p.first = Some(hit); } }
                // the second line, or the place where the size is to stand
                (Some((v, a, _)), hit) => {
                    let b = hit.filter(|h| h.0 == v).map(|h| h.1);
                    if hit.is_some() && b.is_none() { self.tell(say!("Both lines have to be in the same view"), None); return; }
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
                None => self.tell(say!("Click inside of a view"), None),
                Some((v, q)) => { let hole = hit.map(|h| h.1); self.paper_put_down(); self.paper_do(move |s, all| { let (id, paper, room) = s.roomy(all, |s| s.cut_at(all, v, q, hole))?; Ok(Done { pick: Some(On::View(id)), say: grown(paper, room).map(Said::from) }) }); }
            },
            Hand::Detail => match over {
                None => self.tell(say!("Click what is to be shown larger"), None),
                Some((v, q)) => {
                    let Some(look) = d.page.views.iter().find(|s| s.view == v).map(|s| (s.there(at).0, s.scale())) else { return };
                    let c = hit.map_or_else(|| Ref::place(look.0.space(q, all.bounds().center().dot(look.0.to))), |h| h.1);
                    self.paper_put_down();
                    self.paper_view(What::Detail { of: v, at: c, r: neat(12.0 / look.1) });
                }
            },
            Hand::Straight => {
                let Some((v, of, _)) = hit else { self.tell(say!("Click the line of a slanted face, or of a hole in it"), None); return };
                self.paper_put_down();
                self.paper_do(move |s, all| {
                    let (l, paper, room) = s.roomy(all, |s| s.straight_on(all, v, &of))?;
                    let say = grown(paper, room).or((l.len() > 1).then(|| say!("The face leans in this view too, so there is a view from the side first")));
                    Ok(Done { pick: l.last().map(|v| On::View(*v)), say })
                });
            }
            Hand::Way => {
                let now = p.way.first().map(|w| w.0);
                // the line goes on in the view in which it began
                let v = now.or(over.map(|o| o.0));
                let Some((v, q)) = v.and_then(|v| d.page.views.iter().find(|s| s.view == v).filter(|s| s.on.grown(12.0).has(at)).map(|s| (v, s.there(at).1))) else { self.tell(if now.is_some() { say!("Stay in the same view") } else { say!("Click inside of a view") }, None); return };
                let k = self.sheet_now().map_or(1.0, |s| d.page.views.iter().find(|x| x.view == v).map_or(s.scale, |x| x.scale()));
                let Some((r, on)) = sheet.spot_near(&all, v, q, reach / k).and_then(|r| Some((r, sheet.spot_on(&all, v, &r)?))) else { return };
                let reach = reach.min(3.0);
                let Some(p) = &mut self.paper else { return };
                if p.trail.last().is_some_and(|l| l.dist(on) < reach) { self.paper_line_end(); return; }
                p.trail.push(on);
                p.way.push((v, r));
            }
            Hand::Crop => {
                let Some(p) = &mut self.paper else { return };
                if p.trail.len() > 2 && p.trail[0].dist(at) < reach { self.paper_line_end(); return; }
                p.trail.push(at);
            }
            Hand::Zero(id) => {
                let Some(on) = hit.map(|h| h.1).or_else(|| over.and_then(|(v, q)| sheet.hole_at(&all, v, q))) else { self.tell(say!("Click a hole or a straight edge of the part"), None); return };
                self.paper_put_down();
                self.paper_do(move |s, all| { s.zero_at(all, id, on)?; s.arrange(all, Arrange::New); Ok(Done { pick: Some(On::Table(id)), say: None }) });
            }
            Hand::Finish | Hand::Datum | Hand::Form(_) => {
                let Some((v, of, _)) = hit else { self.tell(say!("Click a line of the face"), None); return };
                let letter = ('A'..='Z').filter(|c| !"IOQ".contains(*c)).find(|c| !sheet.sizes.iter().any(|q| matches!(q.what, Measure::Datum { letter, .. } if letter == *c))).unwrap_or('A');
                let datums: Vec<char> = sheet.sizes.iter().filter_map(|q| if let Measure::Datum { letter, .. } = q.what { Some(letter) } else { None }).collect();
                let what = match h { Hand::Finish => Measure::Finish { of, ra: 1.6, machined: Machined::Yes }, Hand::Datum => Measure::Datum { of, letter }, Hand::Form(form) => Measure::Frame { of, form, value: 0.1, round: matches!(form, Form::Position | Form::Coaxial), most: false, to: if form.needs_datum() { datums.into_iter().take(if form == Form::Position { 3 } else { 1 }).collect() } else { vec![] } }, _ => return };
                let no = matches!(h, Hand::Form(f) if f.needs_datum()) && !sheet.sizes.iter().any(|q| matches!(q.what, Measure::Datum { .. }));
                self.paper_put_down();
                self.paper_do(move |s, all| {
                    if !s.can(all, v, &what) { return Err(say!("This cannot be said about it in this view")); }
                    let id = s.measure(v, what.clone());
                    s.arrange(all, Arrange::New);
                    Ok(Done { pick: Some(On::Size(id)), say: no.then(|| say!("It still needs a reference face: choose Tolerance, then Reference face.")) })
                });
            }
            Hand::Note => {
                let view = hit.map(|h| h.0).or(over.map(|o| o.0)).or(sheet.views.first().map(|v| v.id));
                let Some(v) = view else { self.tell(say!("Add a view first"), None); return };
                let of = hit.map(|h| h.1);
                self.paper_put_down();
                self.paper_do(move |s, all| { let id = s.measure(v, Measure::Note { of, text: "Note".into() }); if of.is_none() { s.move_size(all, id, at)?; } s.arrange(all, Arrange::New); Ok(Done { pick: Some(On::Size(id)), say: None }) });
            }
        }
    }
    fn paper_put_down(&mut self) { if let Some(p) = &mut self.paper { (p.hand, p.first) = (None, None); (p.trail, p.way) = (vec![], vec![]); } }
    /// The line has all of its places.
    pub fn paper_line_end(&mut self) {
        self.dirty = true;
        let Some(p) = self.paper() else { return };
        match p.hand {
            Some(Hand::Way) => {
                let way: Vec<Ref> = p.way.iter().map(|w| w.1).collect();
                let Some(v) = p.way.first().map(|w| w.0).filter(|_| way.len() > 1) else { self.tell(say!("Click at least two places, such as the middles of two holes"), None); return };
                self.paper_put_down();
                self.paper_do(move |s, all| { let (id, paper, room) = s.roomy(all, |s| s.cut_along(all, v, &way))?; Ok(Done { pick: Some(On::View(id)), say: grown(paper, room) }) });
            }
            Some(Hand::Crop) => self.paper_crop(false),
            _ => {}
        }
    }
    /// Cuts the view off in which the line was drawn.
    fn paper_crop(&mut self, wavy: bool) {
        self.dirty = true;
        let Some(p) = &mut self.paper else { return };
        let l = std::mem::take(&mut p.trail);
        if l.len() < 3 { self.tell(say!("Draw around what shall stay, or click its corners one after the other"), None); return; }
        let on = app_paper::Rect { min: l.iter().fold(l[0], |a, p| Vec2::new(a.x.min(p.x), a.y.min(p.y))), max: l.iter().fold(l[0], |a, p| Vec2::new(a.x.max(p.x), a.y.max(p.y))) };
        // the view of which most lies inside
        let much = |v: &app_paper::Shown| (v.on.max.x.min(on.max.x) - v.on.min.x.max(on.min.x)).max(0.0) * (v.on.max.y.min(on.max.y) - v.on.min.y.max(on.min.y)).max(0.0);
        let Some(v) = p.drawn.as_ref().and_then(|d| d.page.views.iter().filter(|v| much(v) > 0.0).max_by(|a, b| much(a).total_cmp(&much(b))).map(|v| v.view)) else { self.tell(say!("There is no view inside of this line"), None); return };
        self.paper_put_down();
        self.paper_do(move |s, all| { s.crop(all, v, &l, wavy)?; Ok(Done { pick: Some(On::View(v)), say: None }) });
    }
    /// Leaves out what is the same for a long way, or shows all of it again. Without a view it is the one that is picked, or the first.
    pub fn paper_shorten(&mut self, id: Option<ViewId>) {
        if let Some(p) = &mut self.paper { p.eye = None; }
        let id = id.or(match self.paper().and_then(|p| p.sel) { Some(On::View(v)) => Some(v), _ => None });
        self.paper_do(move |s, all| {
            let Some(id) = id.or(s.views.first().map(|v| v.id)) else { return Err(say!("Add a view first")) };
            let k = s.shorten_or_not(all, id)?;
            Ok(Done { pick: Some(On::View(id)), say: k.map(|k| say!("The sheet has the scale {} now. You can change it under Sheet.", app_paper::scale_name(k))) })
        });
    }

    /// Keys on this page. `None`: it is a key as everywhere.
    pub fn paper_key(&mut self, k: &str) -> Option<bool> {
        self.paper()?;
        Some(match k {
            "F6" | "Home" | "0" => { self.paper_fit(); true }
            "Enter" if self.paper().is_some_and(|p| !p.trail.is_empty()) => { self.paper_line_end(); true }
            "Del" | "Backspace" if self.paper().is_some_and(|p| !p.trail.is_empty()) => { self.paper_line_back(); true }
            "Del" | "Backspace" => { self.paper_delete(); true }
            "D" => { self.paper_hand(Hand::Size); true }
            "X" => { self.paper_hand(Hand::Section); true }
            "T" => { self.paper_hand(Hand::Note); true }
            "?" | "F1" | "Tab" => return None,
            _ => false,
        })
    }
    /// Takes the last place of the line back.
    fn paper_line_back(&mut self) -> bool { self.dirty = true; self.paper.as_mut().is_some_and(|p| { p.way.pop(); p.trail.pop().is_some() }) }
    /// Lets go of one thing after another, at last of the page.
    pub fn paper_escape(&mut self) -> bool {
        if self.paper_line_back() { return true; }
        let Some(p) = &mut self.paper else { return false };
        if p.first.take().is_some() || p.hand.take().is_some() || p.sel.take().is_some() { return true; }
        self.close_paper();
        true
    }

    // ---- sizes and the part ----
    /// The number of the part behind a size: change one and the other follows. None where nothing says it by itself.
    pub fn size_drive(&self, id: SizeId) -> Option<N> {
        if self.paper().is_some_and(|p| p.sel == Some(On::Size(id))) && let Some(n) = self.size_in_hand() { return Some(n); }
        // in an assembly a size may hang on several parts
        if self.asm().is_some() { return None; }
        let (w, sheet, d) = (self.work()?, self.sheet_now()?, self.paper()?.drawn.as_ref()?);
        let value = d.page.sizes.iter().find(|m| m.size == id)?.value;
        self.drive_of(w, &sheet.get(id)?.what, value)
    }
    /// The number of the part that is being typed or slid beside the sheet. The part shows it before the drawing does, so the two
    /// do not agree for a while, and its field has to stay: without it Enter would reach nothing.
    pub fn size_in_hand(&self) -> Option<N> {
        let here = |n: &N, at: u64| (matches!(n, N::Doc(_)) && at == crate::num::place("paper", n)).then(|| n.clone());
        self.typing.as_ref().and_then(|t| here(&t.n, t.place)).or_else(|| self.live.as_ref().filter(|l| l.moving).and_then(|l| here(&l.n, l.place)))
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
        let u = s.unit.mm();
        let i = |value: f64, kind, min: f64, max: f64, name: Said| { let u = if kind == Kind::Length { u } else { 1.0 }; Some(Info { value: value / u, sign: "", kind, min: min / u, max: max / u, sum: None, drives: None, name: name.into() }) };
        match self.paper()?.sel? {
            On::Size(id) => { let q = s.get(id)?; match (k, &q.tolerance, &q.what) {
                ("paper up", Tolerance::Both(t), _) => i(*t, Kind::Length, 0.0, 1000.0, say!("Plus and minus")),
                ("paper up", Tolerance::Limits { up, .. } | Tolerance::Range { up, .. }, _) => i(*up, Kind::Length, -1000.0, 1000.0, say!("Upper limit")),
                ("paper lo", Tolerance::Limits { lo, .. } | Tolerance::Range { lo, .. }, _) => i(*lo, Kind::Length, -1000.0, 1000.0, say!("Lower limit")),
                ("paper form", _, Measure::Frame { value, .. }) => i(*value, Kind::Length, 0.0, 1000.0, say!("Tolerance")),
                ("paper ra", _, Measure::Finish { ra, .. }) => i(*ra, Kind::Count, 0.006, 100.0, say!("Ra")),
                _ => None,
            } }
            On::View(id) => match (k, &s.view(id)?.what) { ("paper r", What::Detail { r, .. }) => i(*r, Kind::Length, 0.1, 10000.0, say!("Radius of the circle")), (k, _) => { let b = *s.view(s.broken_by(id)?)?.breaks.get(gap(k)?)?; i(b.to - b.from, Kind::Length, 0.1, 1e6, say!("Left out")) } },
            On::Cell(_) | On::Table(_) | On::Change | On::Template | On::Rules => None,
        }
    }
    /// One division of the scale of a number: a tolerance in inches is counted in thousandths.
    pub fn paper_step(&self, k: &str) -> Option<f64> { (matches!(k, "paper up" | "paper lo" | "paper form") && self.sheet_now()?.unit == Unit::Inch).then_some(0.001) }
    pub fn paper_number(&mut self, k: &str, v: f64) {
        let Some(on) = self.paper().and_then(|p| p.sel) else { return };
        // a sheet in inches is told inches
        let v = if k == "paper ra" { v } else { v * self.sheet_now().map_or(1.0, |s| s.unit.mm()) };
        self.paper_change(|s| match on {
            On::Size(id) => if let Some(q) = s.get_mut(id) { match (k, &mut q.tolerance, &mut q.what) {
                ("paper up", Tolerance::Both(t), _) => *t = v,
                ("paper up", Tolerance::Limits { up, .. } | Tolerance::Range { up, .. }, _) => *up = v,
                ("paper lo", Tolerance::Limits { lo, .. } | Tolerance::Range { lo, .. }, _) => *lo = v,
                ("paper form", _, Measure::Frame { value, .. }) => *value = v,
                ("paper ra", _, Measure::Finish { ra, .. }) => *ra = v,
                _ => {}
            } },
            On::View(id) if gap(k).is_some() => {
                // both sides of it move by the same
                if let Some(b) = s.broken_by(id).and_then(|i| s.view_mut(i)).zip(gap(k)).and_then(|(v, i)| v.breaks.get_mut(i)) { let m = 0.5 * (b.from + b.to); (b.from, b.to) = (m - 0.5 * v, m + 0.5 * v); }
            }
            On::View(id) => if let Some(What::Detail { r, .. }) = s.view_mut(id).map(|v| &mut v.what) && k == "paper r" { *r = v; },
            On::Cell(_) | On::Table(_) | On::Change | On::Template | On::Rules => {}
        });
    }

    // ---- files ----
    pub fn paper_save(&mut self, end: &'static str) {
        let Some(w) = self.work() else { return };
        let of = self.sheet_now().map(|s| s.title.number.trim()).filter(|n| !n.is_empty()).unwrap_or(&w.part.name);
        let table = self.paper_table().filter(|_| end == "csv").zip(self.sheet_now()).map_or(String::new(), |(t, s)| format!(" {}", s.table_name(t).english().to_lowercase()));
        let name = format!("{}.{end}", crate::files::safe(Said::from(&format!("{of}{table}"))));
        let (say, kind) = match end { "pdf" => (say!("Save the drawing"), say!("PDF")), "csv" => (say!("Save the table"), say!("Table")), _ => (say!("Save this sheet"), say!("DXF drawing")) };
        crate::dialog::save(self, say, Said::from(&name), (kind, end), move |a, p| a.paper_write(p));
    }
    /// The table that is picked, or the first one on the sheet.
    fn paper_table(&self) -> Option<TableId> { match self.paper()?.sel { Some(On::Table(t)) => Some(t), _ => self.sheet_now()?.tables.first().map(|t| t.id) } }
    /// All sheets as a PDF, this one as a DXF or SVG, or a table of it as a CSV.
    pub fn paper_write(&mut self, to: PathBuf) {
        let (Some(p), Some(w)) = (self.paper(), self.work()) else { return };
        let (Some(all), sheets, at) = (p.solids.clone(), w.sheets().clone(), p.at) else { return };
        let table = self.paper_table();
        self.worker.later(move |_| {
            let end = to.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
            let one = |i: usize| sheets.get(i).map(|s| s.draw(&all)).unwrap_or_default();
            let bytes = match &end[..] { "dxf" => one(at).dxf().into_bytes(), "svg" => one(at).svg().into_bytes(), "csv" => sheets.get(at).zip(table).map_or(vec![], |(s, t)| table_csv(&s.table_rows(&all, t))), _ => { let l: Vec<Drawing> = (0..sheets.len()).map(one).collect(); app_paper::pdf(&l.iter().collect::<Vec<_>>()) } };
            let r = app_doc::file::replace(&to, &bytes);
            move |a: &mut App| a.exported(&to, r.map_err(Said::from))
        });
    }
}

/// The names of the numbers that say how long the gaps of a view are.
pub const GAPS: [&str; 4] = ["paper gap 1", "paper gap 2", "paper gap 3", "paper gap 4"];
fn gap(k: &str) -> Option<usize> { GAPS.iter().position(|g| *g == k) }

/// A table for a spreadsheet: with the mark by which Excel knows its signs, and a minus it can count with.
fn table_csv(rows: &[Vec<String>]) -> Vec<u8> {
    let q = |s: &String| { let s = s.replace('−', "-"); if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s } };
    format!("\u{feff}{}", rows.iter().map(|r| r.iter().map(q).collect::<Vec<_>>().join(",") + "\r\n").collect::<String>()).into_bytes()
}
/// What is said when a new view did not fit on the sheet.
fn grown(paper: Option<Paper>, room: bool) -> Option<Said> { match paper { Some(p) => Some(say!("It did not fit, so the paper is {} now. You can change it back under Sheet.", p.name())), None => (!room).then(|| NARROW) } }
const NARROW: Said = say!("There is little room for it. Drag it, or choose larger paper.");
/// A length that is easy to read.
fn neat(v: f64) -> f64 { if v < 2.0 { (v * 10.0).round().max(1.0) / 10.0 } else { v.round() } }

/// How a size reads in a list: `⌀35 H7`.
pub fn reads(s: &Sheet, q: &Size, value: f64) -> Said {
    let n = |v: f64| s.length(Some(q), v);
    let zone = |v: f64| s.zone(v).split(' ').next().unwrap_or("").to_string();
    let tol = match &q.tolerance { Tolerance::Fit { code, .. } => format!(" {code}"), Tolerance::Both(t) => format!(" ±{}", zone(*t)), Tolerance::Limits { up, lo } => { let f = |v: f64| format!("{}{}", if v > 0.0 { "+" } else if v < 0.0 { "−" } else { "" }, zone(v.abs())); format!(" {} {}", f(*up), f(*lo)) } _ => String::new() };
    let main = match &q.what {
        Measure::Diameter { .. } | Measure::Hole { .. } | Measure::Circle { .. } => format!("⌀{}", n(value)),
        Measure::Radius { .. } => format!("R{}", n(value)), Measure::Angle { .. } | Measure::Turn { .. } => format!("{}°", fmt(value, 2)),
        Measure::Frame { form, value, to, .. } => format!("{} {}{}", form.sign(), zone(*value), to.iter().map(|c| format!(" {c}")).collect::<String>()),
        Measure::Datum { letter, .. } => letter.to_string(), Measure::Finish { ra, .. } => format!("Ra {}", fmt(*ra, 3)), Measure::Note { .. } => String::new(), _ => n(value),
    };
    match q.tolerance { Tolerance::Range { up, lo } => say!("{} to {}", n(value + lo), n(value + up)), Tolerance::Info => Said::name(format!("({main})")), _ => Said::name(main + &tol) }
}
fn unit(inches: bool) -> Unit { if inches { Unit::Inch } else { Unit::Mm } }
/// From where a view looks at the part.
fn look_of(s: &Sheet, v: &app_paper::View) -> Option<Look> {
    let (mut v, mut way) = (v, vec![]);
    while way.len() < 50 {
        match &v.what { What::From(l) => return Some(way.iter().rev().fold(*l, |l, d| l.beside(*d))), What::Beside { of, from, .. } | What::Section { of, from, .. } => { way.push(*from); v = s.view(*of)?; } What::Detail { of, .. } => v = s.view(*of)? }
    }
    None
}
/// What a view is called in the list.
pub fn view_name(s: &Sheet, v: &app_paper::View) -> Said {
    const NAMES: [Said; 6] = [say!("From the front"), say!("From above"), say!("From the right"), say!("From the left"), say!("From below"), say!("From the back")];
    let look = look_of(s, v);
    match &v.what {
        What::Section { .. } => say!("Section {v}-{v}", v = v.name), What::Detail { .. } => say!("Detail {}", v.name),
        What::Beside { onto: Some(_), .. } if !v.name.is_empty() => say!("View {}", v.name),
        _ if !v.name.is_empty() => Said::from(v.name.clone()),
        _ if s.is_apart(v.id) => say!("Pulled apart"),
        _ => { let to = |l: Look| l.to; let Some(l) = look else { return say!("View") }; [Look::FRONT, Look::ABOVE, Look::RIGHT, Look::LEFT, Look::BELOW, Look::BACK].iter().position(|q| to(*q).dist(l.to) < 1e-6).map_or_else(|| if l.to.dist(Vec3::ZERO) > 0.0 && l.to.x.abs() > 1e-6 && l.to.y.abs() > 1e-6 && l.to.z.abs() > 1e-6 { say!("3D view") } else { say!("View at an angle") }, |i| NAMES[i].clone()) }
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
