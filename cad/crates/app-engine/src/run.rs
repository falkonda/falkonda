//! Goes through the steps one after the other. Each takes the bodies as they are, changes them, and leaves behind what
//! later steps may want to know: its sketch, its plane, the shapes it added or took away.
pub mod beside;
pub mod bridge;
pub mod frame;
pub(crate) mod wood;
mod case;
mod circuit;
mod clay;
mod rib;
pub mod curve;
pub mod flex;
mod formula;
mod helper;
pub mod machine;
pub mod metal;
mod gear;
pub(crate) mod mould;
mod net;
mod norm;
pub mod plastic;
pub mod project;
mod meet;
mod convert;
mod morph;
mod stamp;
mod meshes;
mod score;
mod surface;

use ecad_say::{Said, say};
use crate::fault::{Do, Fault, Mend, Stop, most, no, sentence};
use crate::{lettering, repeat};
use crate::knows::{Caps, Knows, Lines, Pieces, mark};
use crate::place::pos;
use crate::shape::{Shape, chain, chosen, remember, way};
use crate::store::{Got, Key, Mix};
use crate::shown::{Fine, MANY};
use crate::{Built, Did, Done, Engine, Flat, Glimpse, Is, Order, Plan, Solid, Tool};
use app_doc::names::{Body as Name, Edge, Face};
use app_doc::steps::{Array, Blend, Chamfer, Combine, Does, Draft, Erase, Extrude, File, Fit, Grid, Head, Hole, Instead, Key as Which, Loft, Mirror, Move, Num, On, Outline, Pattern, Push, Revolve, Ring, Round, Round3, Shell, Simple, Solid as Lump, Split, Stands, Swap, Sweep, To};
use app_doc::tables::{INCHES, SCREWS, USUAL, USUAL_PIPE, pipe, screw};
use crate::points;
use app_doc::{At, Part, Step, Values};
use app_sketch::{Piece, Point2, Region};
use kern_math::{Aabb3, Frame, Transform, Vec3};
use kern_occt::show::{Sits, faced, features, lies, trace, turns};
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::{BoolOp, By, Chamfer as Bevel, Ctx, EdgeKind, KResult, Path, Profile, Seg2, Seg3, Strip, wound};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f64::consts::{PI, TAU};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// A body that an operation gave.
#[derive(Clone)]
pub struct Made { pub body: Body, pub key: Key }

/// What was found under a name, and where it is now.
#[derive(Clone, Debug)]
pub enum Found { Face(Face, Face), Edge(Edge, Edge) }

pub struct Run<'a> {
    pub(crate) eng: &'a Engine,
    pub(crate) part: &'a Part,
    pub(crate) how: &'a Order,
    pub(crate) v: Values,
    pub bodies: Vec<Solid>,
    /// The parts beside this one that it takes from. Nothing works on these: they are only looked at.
    pub near: beside::Near,
    flats: BTreeMap<u32, Arc<Flat>>,
    pub planes: BTreeMap<u32, Frame>,
    /// Axes with a step of their own: a point on each and its direction.
    pub(crate) axles: BTreeMap<u32, (Vec3, Vec3)>,
    pub(crate) dots: BTreeMap<u32, Vec3>,
    trails: BTreeMap<u32, Arc<Vec<project::Trail>>>,
    pub(crate) ways: BTreeMap<u32, Arc<curve::Way>>,
    /// The lines of nets: the number of each, and its two ends.
    nets: BTreeMap<u32, Arc<Vec<(u32, Vec3, Vec3)>>>,
    /// The bodies that are bars of a frame, and the plates that belong to them.
    pub(crate) bars: BTreeMap<Name, Arc<crate::bars::Bar>>,
    pub(crate) plates: BTreeMap<Name, frame::Plate>,
    /// The bodies that are boards of wood, and what is bought for each step that joins some.
    pub(crate) boards: BTreeMap<Name, Arc<app_wood::Board>>,
    pub(crate) fits: BTreeMap<u32, ((u32, u32), Vec<app_wood::Fit>)>,
    tools: BTreeMap<u32, Vec<Tool>>,
    /// Where holes begin, between them where a step has several.
    mouths: BTreeMap<u32, Vec3>,
    knows: HashMap<u32, Arc<Knows>>,
    /// What holds for the bodies that are sheets.
    pub(crate) metals: BTreeMap<Name, crate::metal::Metal>,
    /// Where hooks stand.
    pub(crate) hooks: Vec<plastic::Stood>,
    pub(crate) moulds: BTreeMap<u32, Arc<mould::Molded>>,
    remarks: Mutex<Vec<Fault>>,
    found: Mutex<Vec<Found>>,
    pub(crate) did: Did,
    /// The step in work is left out if it is not at hand already.
    only_kept: bool,
    /// Only the shapes a step would add or take away are of interest, and not what becomes of the bodies.
    only_tools: bool,
}
/// What one copy is made of when it is not like the others.
struct Special { of: Vec<Made>, knows: HashMap<u32, Arc<Knows>> }

pub(crate) fn at(id: u32, k: &'static str) -> At { At::Step(id, Which::new(k)) }
/// What the reading of a STEP file has to remark, in a few words behind the number: whether the shapes are missing as a whole.
const LOST: [(bool, &str); 2] = [(true, "shapes are missing"), (false, "shapes lack faces")];
/// A size as it is written: whole numbers without a point.
pub(crate) fn mm(v: f64) -> String { ecad_say::plain!("{} mm", app_doc::sums::number(v)) }
pub(crate) fn number(n: usize) -> u32 { u32::try_from(n).unwrap_or(u32::MAX) }

/// How much there is of a body: a surface has only its area.
pub(crate) fn amount(b: &Body) -> KResult<f64> { let m = b.mass()?; Ok(if b.sheet { m.area } else { m.volume }) }

impl<'a> Run<'a> {
    pub fn new(eng: &'a Engine, part: &'a Part, how: &'a Order) -> Self {
        Self { eng, part, how, v: part.values(), bodies: vec![], near: BTreeMap::new(), flats: BTreeMap::new(), planes: BTreeMap::new(), axles: BTreeMap::new(), dots: BTreeMap::new(), trails: BTreeMap::new(), mouths: BTreeMap::new(), ways: BTreeMap::new(), nets: BTreeMap::new(), bars: BTreeMap::new(), plates: BTreeMap::new(), boards: BTreeMap::new(), fits: BTreeMap::new(), tools: BTreeMap::new(), knows: HashMap::new(), metals: BTreeMap::new(), hooks: vec![], moulds: BTreeMap::new(), remarks: Mutex::default(), found: Mutex::default(), did: Did::default(), only_kept: false, only_tools: false }
    }

    /// `None` when it was stopped.
    pub fn all(mut self) -> Option<Built> {
        let start = Instant::now();
        let (mut steps, mut bad) = (vec![], BTreeSet::new());
        let upto = self.how.upto.unwrap_or(self.part.now).min(self.part.steps.len());
        for (i, s) in self.part.steps.iter().enumerate() {
            let t = Instant::now();
            let is = if i >= upto { Is::Later } else if s.off { Is::Off } else if let Some(w) = s.uses().into_iter().find(|u| bad.contains(u)) { Is::Waits(w) }
            else {
                self.how.at.store(s.id, Ordering::Relaxed);
                self.only_kept = self.how.quick && self.how.hand != s.id && matches!(s.does, Does::Round(_) | Does::Chamfer(_) | Does::Thread(_) | Does::Letters(_));
                let before = self.bodies.clone();
                let framed = (self.bars.clone(), self.plates.clone(), self.boards.clone());
                let is = self.step(s);
                if is.is_err() { (self.bars, self.plates, self.boards) = framed; }
                match is {
                    Ok(()) => Is::Fine,
                    Err(Stop::Cancelled) => return None,
                    Err(Stop::New) => { self.bodies = before; Is::Skipped }
                    Err(Stop::Fault(f)) => { self.bodies = before; Is::Fails(*f) }
                }
            };
            if !matches!(is, Is::Fine) { bad.insert(s.id); }
            let remarks = self.remarks.get_mut().map(std::mem::take).unwrap_or_default();
            let found = self.found.get_mut().map(std::mem::take).unwrap_or_default();
            steps.push(Done { id: s.id, is, ms: t.elapsed().as_secs_f64() * 1e3, remarks, bodies: self.bodies.clone(), found, did: std::mem::take(&mut self.did) });
        }
        self.how.at.store(0, Ordering::Relaxed);
        Some(Built { steps, bodies: self.bodies, near: self.near, flats: self.flats, planes: self.planes, axles: self.axles, dots: self.dots, trails: self.trails, tools: self.tools, metals: self.metals, moulds: self.moulds, bars: self.bars, plates: self.plates, boards: self.boards, fits: self.fits, values: self.v, ms: start.elapsed().as_secs_f64() * 1e3 })
    }

    // ---- small helpers ----
    pub fn remark(&self, f: Fault) { if let Ok(mut r) = self.remarks.lock() { r.push(f); } }
    pub fn found(&self, asked: &Face, is: Face) { if let Ok(mut r) = self.found.lock() { r.push(Found::Face(*asked, is)); } }
    pub fn found_edge(&self, asked: &Edge, is: Edge) { if let Ok(mut r) = self.found.lock() { r.push(Found::Edge(*asked, is)); } }
    pub fn flat(&self, s: u32) -> Do<Arc<Flat>> { self.flats.get(&s).cloned().ok_or_else(|| Fault::new(say!("Its sketch is gone")).into()) }
    pub(crate) fn num(&self, n: &Num) -> Do<f64> { self.v.num(n).map_err(|e| Fault::new(e).into()) }
    /// A size that has to be more than nothing.
    pub(crate) fn size(&self, id: u32, k: &'static str, n: &Num, usual: f64) -> Do<f64> {
        let v = self.num(n)?;
        if v > 1e-6 { return Ok(v); }
        Err(Fault::new(say!("The size has to be more than zero")).fix(say!("Use {}", mm(usual)), Mend::Set(at(id, k), usual)).into())
    }
    /// An angle to a face, in degrees.
    fn lean(&self, id: u32, n: &Num) -> Do<f64> {
        let v = self.num(n)?;
        if (0.5..=179.0).contains(&v) { Ok(v) } else { Err(Fault::new(say!("The angle has to be between 0.5° and 179°")).fix(say!("Use 30°"), Mend::Set(at(id, "angle"), 30.0)).into()) }
    }
    fn count(&self, id: u32, k: &'static str, n: &Num, least: u32, usual: u32) -> Do<u32> {
        let v = self.num(n)?.round();
        if v >= least as f64 && v <= 400.0 { return Ok(v as u32); }
        Err(Fault::new(say!("The count has to be between {least} and 400")).fix(say!("Use {usual}"), Mend::Set(at(id, k), usual as f64)).into())
    }
    pub(crate) fn know(&mut self, f: u32, k: Knows) { self.knows.insert(f, Arc::new(k)); }

    /// Work of the kernel, unless it was done before.
    pub(crate) fn op(&self, key: Key, f: u32, work: impl FnOnce(&Ctx) -> KResult<Vec<Body>>) -> Do<Vec<Made>> { Ok(self.near(key, f, |cx| Ok((work(cx)?, None)))?.0) }
    /// The same, and how far it is from the exact form at most, if it is not that.
    pub(crate) fn near(&self, key: Key, f: u32, work: impl FnOnce(&Ctx) -> KResult<(Vec<Body>, Option<f64>)>) -> Do<(Vec<Made>, Option<f64>)> {
        if self.how.cancel.is_cancelled() { return Err(Stop::Cancelled); }
        if self.only_kept && !self.eng.store.has(key) { return Err(Stop::New); }
        let got = self.eng.store.made(key, || {
            let cx = Ctx::new(f, self.how.cancel.clone()).briefly(self.how.brief);
            // whatever it says: what was given up did not fail
            let (bodies, off) = work(&cx).map_err(|e| if self.how.cancel.is_cancelled() { kern_script::KernelError::cancelled() } else { e })?;
            Ok(Got { bodies, remarks: cx.remarks(), nos: None, off })
        })?;
        for (r, _) in &got.remarks { self.remark(Fault::new(LOST.iter().find_map(|l| Some((l.0, r.strip_suffix(l.1)?.trim().parse::<usize>().ok()?))).map_or_else(|| Said::known(sentence(r)), |(whole, n)| if whole { say!("{n} of the shapes in the STEP file cannot be read and is missing|{n} of the shapes in the STEP file cannot be read and are missing") } else { say!("{n} of the shapes in the STEP file is shown without some faces|{n} of the shapes in the STEP file are shown without some faces") }))); }
        Ok((got.bodies.into_iter().enumerate().map(|(i, body)| Made { body, key: Mix::new("of").key(key).int(number(i)).done() }).collect(), got.off))
    }
    pub(crate) fn one(&self, key: Key, f: u32, work: impl FnOnce(&Ctx) -> KResult<Body>) -> Do<Made> {
        self.op(key, f, |cx| work(cx).map(|b| vec![b]))?.into_iter().next().ok_or_else(|| Fault::new(say!("Nothing solid comes out of it. Try other numbers")).into())
    }
    fn solid(&self, id: Name, m: Made) -> Do<Solid> {
        let faces = self.eng.store.named(m.key, || Ok(lies(&m.body)?.iter().map(|l| {
            let f = l.from.first().copied().unwrap_or(0);
            let (step, copy) = self.eng.name(f);
            Face { step, copy, comp: 0, side: self.knows.get(&f).map_or(app_doc::Side::Piece(0), |k| k.side(l)), near: pos(crate::knows::middle(l)) }
        }).collect()))?;
        Ok(Solid { id, body: m.body, key: m.key, faces })
    }
    fn bounds(b: &Body) -> Do<Aabb3> { Ok(b.bounds()?) }

    /// How far all bodies reach from a flat place in a direction. In steps, so that a cut through everything stays the
    /// same when the part only grows a little.
    fn far(&self, frame: &Frame, dir: Vec3) -> Do<f64> {
        let mut far = f64::NEG_INFINITY;
        for s in &self.bodies {
            let b = Self::bounds(&s.body)?;
            for i in 0..8 { let p = Vec3::new(if i & 1 == 0 { b.min.x } else { b.max.x }, if i & 2 == 0 { b.min.y } else { b.max.y }, if i & 4 == 0 { b.min.z } else { b.max.z }); far = far.max((p - frame.origin()).dot(dir)); }
        }
        Ok(if far < 1e-6 { 0.0 } else { ((far + 1.0) / 10.0).ceil() * 10.0 })
    }

    /// The same to where exactly they end.
    fn exit(&self, frame: &Frame, dir: Vec3) -> Do<f64> {
        let mut far = f64::NEG_INFINITY;
        for s in &self.bodies { for l in lies(&s.body)? { for p in &l.rim { far = far.max((*p - frame.origin()).dot(dir)); } } }
        if far > 1e-6 { Ok(far) } else { self.far(frame, dir) }
    }

    // ---- the steps ----
    fn step(&mut self, s: &Step) -> Do<()> {
        match &s.does {
            Does::Sketch(q) => {
                let frame = self.frame(&q.on)?;
                let texts = q.texts.iter().map(|t| lettering::Want::new(self.part, &self.v, t)).collect::<Result<_, _>>().map_err(|e| Fault::new(say!("A text does not work: {e}")))?;
                let copies = q.repeats.iter().map(|r| repeat::Copies::new(&self.v, r)).collect::<Result<_, _>>().map_err(|e| Fault::new(say!("A pattern does not work: {e}")))?;
                let plan = self.eng.plan(&q.draw.0, &self.v, texts, copies)?;
                let plan = if q.ties.is_empty() { plan } else { self.follow(s.id, &q.ties, &frame, plan)? };
                self.flats.insert(s.id, Arc::new(Flat { frame, plan }));
                Ok(())
            }
            Does::Beside(q) => self.neighbour(s, q),
            Does::Plane(p) => self.plane(s, p),
            Does::Axle(q) => self.axle(s, q),
            Does::Point(q) => self.point(s, q),
            // it changes nothing of the part, but its place and its numbers have to be there
            Does::Image(q) => { self.frame(&q.on)?; for n in [&q.x, &q.y, &q.turn] { self.num(n)?; } if self.num(&q.w)? < 1e-3 { return no(say!("A picture needs a width")); } Ok(()) }
            Does::Curve(c) => self.curve(s, c),
            Does::Meet(q) => self.meet(s, q),
            Does::Bridge(q) => self.bridge(s, q),
            Does::Extrude(e) => self.extrude(s, e),
            Does::Revolve(e) => self.revolve(s, e),
            Does::Sweep(e) => self.sweep(s, e),
            Does::Loft(e) => self.loft(s, e),
            Does::Simple(e) => self.simple(s, e),
            Does::Solid(e) => self.lump(s, e),
            Does::Clay(q) => self.clay(s, q),
            Does::Letters(e) => self.write(s, e),
            Does::Project(e) => self.project(s, e),
            Does::Rib(e) => self.rib(s, e),
            Does::Sheet(q) => self.skin(s, q),
            Does::Thicken(q) => self.thicken(s, q),
            Does::Sew(q) => self.sew(s, q),
            Does::Patch(q) => self.patch(s, q),
            Does::Ruled(q) => self.ruled(s, q),
            Does::Extend(q) => self.extend(s, q),
            Does::Span(q) => self.span(s, q),
            Does::Net(q) => self.net(s, q),
            Does::Match(q) => self.matched(s, q),
            Does::Untrim(q) => self.untrim(s, q),
            Does::Hole(h) => self.hole(s, h),
            Does::Round(Round { at, r, smooth, vary, ends }) => { let r = self.size(s.id, "r", r, 1.0)?; let w = vary.as_ref().map(|v| self.widths(s.id, r, v)).transpose()?; self.blend_edges(s, at, r, None, *smooth, w, *ends) }
            Does::Chamfer(Chamfer { at, r, other, angle, turn, ends }) => {
                let r = self.size(s.id, "r", r, 1.0)?;
                let by = match (angle, other) { (Some(a), _) => Second::Angle(self.lean(s.id, a)?, *turn), (_, Some(o)) => Second::Size(self.size(s.id, "r2", o, 1.0)?), _ => Second::Size(r) };
                self.blend_edges(s, at, r, Some(by), false, None, *ends)
            }
            Does::Shell(q) => self.shell(s, q),
            Does::Draft(q) => self.draft(s, q),
            Does::Erase(q) => self.erase(s, q),
            Does::Swap(q) => self.swap(s, q),
            Does::Push(q) => self.push(s, q),
            Does::Score(q) => self.score(s, q),
            Does::Thread(q) => self.thread(s, q),
            Does::Pattern(p) => self.pattern(s, p),
            Does::Mirror(m) => self.mirror(s, m),
            Does::Combine(c) => self.combine(s, c),
            Does::Split(q) => self.split(s, q),
            Does::Move(m) => self.shift(s, m),
            Does::File(q) => self.file(s, q),
            Does::Meshed(q) => self.meshed(s, q),
            Does::Flex(q) => self.flexed(s, q),
            Does::Case(c) => self.case(s, c),
            Does::Circuit(q) => self.circuit(s, q),
            Does::Norm(q) => self.norm(s, q),
            Does::Shaft(q) => self.bar_turned(s, q),
            Does::Spring(q) => self.coil_wound(s, q),
            Does::Gear(q) => self.gear(s, q),
            Does::Mould(q) => self.mould(s, q),
            Does::Plate(q) => self.plate(s, q),
            Does::Flange(q) => self.flange(s, q),
            Does::Hem(q) => self.hem(s, q),
            Does::Fold(q) => self.fold(s, q),
            Does::Convert(q) => self.convert(s, q),
            Does::Stamp(q) => self.stamp(s, q),
            Does::Morph(q) => self.morph(s, q),
            Does::Plastic(q) => self.plastic(s, q),
            Does::Frame(q) => self.frame_of(s, q),
            Does::Cap(q) => self.cap(s, q),
            Does::Gusset(q) => self.gusset(s, q),
            Does::Cabinet(q) => self.cabinet(s, q),
            Does::Chest(q) => self.chest(s, q),
            Does::Joinery(q) => self.joinery(s, q),
            Does::Banding(q) => self.banding(s, q),
        }
    }

    /// The shapes of a sketch that a step works on.
    fn shapes(&self, id: u32, plan: &Plan, wanted: &[app_doc::steps::Region]) -> Do<Vec<Shape>> {
        if plan.lines.is_empty() { return no(say!("Its sketch is empty")); }
        if plan.regions.list.is_empty() { return no(if plan.regions.gaps.is_empty() { say!("Its sketch has no closed shape") } else { say!("Its sketch has no closed shape: there is a gap in the outline") }); }
        let found: Vec<Region> = chosen(&plan.regions, wanted).filter(|f| !f.is_empty()).ok_or_else(|| Fault::new(say!("The shape it was made from is gone")).fix(say!("Use the largest shape"), Mend::Shapes(id, vec![remember(&plan.regions.list[0])])))?;
        Ok(found.iter().map(Shape::of).collect())
    }

    /// The shapes of a step, or the wall along their lines.
    fn drawn(&self, id: u32, plan: &Plan, wanted: &[app_doc::steps::Region], thin: Option<&Num>, stands: &Stands, lines: &[u32]) -> Do<Vec<Shape>> {
        let Some(t) = thin else { return self.shapes(id, plan, wanted) };
        let t = self.size(id, "t", t, 2.0)?;
        self.wall(id, &self.along(id, plan, wanted, lines)?, t, stands)
    }
    /// The lines that a wall or a rib follows.
    fn along(&self, id: u32, plan: &Plan, wanted: &[app_doc::steps::Region], lines: &[u32]) -> Do<Vec<(u32, Piece)>> {
        if plan.lines.is_empty() { return no(say!("Its sketch is empty")); }
        let mut on: BTreeSet<u32> = lines.iter().copied().collect();
        if !wanted.is_empty() { on.extend(self.shapes(id, plan, wanted)?.iter().flat_map(Shape::all).map(|l| l.0)); }
        // letters get no wall by themselves where something else is drawn
        let only = plan.lines.iter().all(|l| lettering::is_letter(l.0));
        let list: Vec<(u32, Piece)> = plan.lines.iter().filter(|l| if on.is_empty() { only || !lettering::is_letter(l.0) } else { on.contains(&l.0) }).cloned().collect();
        if list.is_empty() { return no(say!("The lines it was made from are gone")); }
        Ok(list)
    }
    /// A wall of the thickness `t` along lines.
    fn wall(&self, id: u32, list: &[(u32, Piece)], t: f64, stands: &Stands) -> Do<Vec<Shape>> {
        let (left, right) = match stands { Stands::Middle => (t / 2.0, t / 2.0), Stands::In => (t, 0.0), Stands::Out => (0.0, t) };
        let rows = if *stands == Stands::Middle { list.to_vec() } else {
            crate::shape::rows(list).ok_or_else(|| Fault::new(say!("Where lines branch there is no inside and no outside")).fix(say!("Put the wall in the middle"), Mend::Stand(id, Stands::Middle)))?
        };
        let all = app_sketch::wall(&rows, left, right).filter(|l| !l.is_empty()).ok_or_else(|| Fault::new(say!("One of its lines cannot get a wall of {}", mm(t))))?;
        Ok(all.iter().map(Shape::of).collect())
    }

    /// From where to where along the normal of `frame` something is pulled.
    fn reach(&self, id: u32, frame: &Frame, h: &Num, to: &To, flip: bool, how: &Blend, start: f64) -> Do<(f64, f64)> {
        let cut = *how == Blend::Cut;
        if self.bodies.is_empty() && matches!(how, Blend::Cut | Blend::Common) { return Err(Fault::new(if cut { say!("There is nothing to cut yet") } else { say!("There is nothing to overlap with yet") }).fix(say!("Raise it"), Mend::Result(id, Blend::Join)).into()); }
        // A cut goes into the material below, everything else rises.
        let dir = if cut != flip { -1.0 } else { 1.0 };
        let far = |to: &To| -> Do<(f64, f64)> { Ok(match to {
            To::Through => { let f = self.far(frame, frame.z() * dir)?; if f == 0.0 { return Err(self.beside(id, cut)); } (0.0, f * dir) }
            To::Face(f) => {
                let (b, i) = self.any_face(f)?;
                let Sits::Plane { o, n } = lies(&b.body)?[i].sits else { return no(say!("It can only go up to a flat face")) };
                if n.cross(frame.z()).norm() > 1e-6 { return no(say!("The face it goes up to is not parallel to where it starts")); }
                let z = frame.to_local(o).z;
                if z.abs() < 1e-6 { return no(say!("It starts on the face it should go up to")); }
                (0.0, z)
            }
            _ => {
                let v = self.num(h)?;
                // A height below nothing goes the other way.
                if v.abs() < 1e-4 { return Err(Fault::new(say!("It has no height yet")).fix(say!("Use 5 mm"), Mend::Set(at(id, "h"), 5.0)).into()); }
                match to { To::Both => (-0.5 * v.abs() * dir, 0.5 * v.abs() * dir), To::Two(n) => (-self.num(n)? * dir, v * dir), _ => (0.0, v * dir) }
            }
        }) };
        let (lo, hi) = far(to)?;
        // where it ends by itself, only its beginning moves
        let (a, b) = (start * dir, if matches!(to, To::Through | To::Face(_)) { 0.0 } else { start * dir });
        if start != 0.0 && b == 0.0 && (hi - lo) * (hi - lo - a) <= 0.0 { return Err(Fault::new(if *to == To::Through { say!("It begins behind the part") } else { say!("It begins behind the face it should go up to") }).fix(say!("Begin at the sketch"), Mend::Set(at(id, "start"), 0.0)).into()); }
        let (lo, hi) = (lo + a, hi + b);
        if (hi - lo).abs() < 1e-4 { return Err(Fault::new(say!("It has no height")).fix(say!("Use 5 mm"), Mend::Set(at(id, "h"), 5.0)).into()); }
        Ok((lo, hi))
    }
    fn beside(&self, id: u32, cut: bool) -> Stop { Fault::new(if cut { say!("It cuts nothing: the shape lies beside the part") } else { say!("There is nothing on this side") }).fix(say!("Other way"), Mend::Flip(id)).into() }

    pub(crate) fn caps(shapes: &[Shape]) -> (Lines, Caps) {
        let mut lines: Vec<(u32, Piece)> = vec![];
        for (n, p) in shapes.iter().flat_map(Shape::all) { if !lines.iter().any(|l| l.0 == *n && l.1 == *p) { lines.push((*n, p.clone())); } }
        (Arc::new(lines), Arc::new(shapes.iter().map(|s| (s.number(), s.all().map(|p| p.1.clone()).collect())).collect()))
    }

    fn pull(&mut self, s: &Step, frame: &Frame, shapes: &[Shape], (lo, hi): (f64, f64), taper: f64, start: f64) -> Do<Vec<Made>> {
        let f = self.eng.own(s.id, 0);
        let (lines, caps) = Self::caps(shapes);
        self.know(f, Knows::Pull { frame: *frame, lines, caps, lo, hi });
        let base = frame.with_origin(frame.origin() + frame.z() * lo);
        let dir = frame.z() * (hi - lo);
        if s.skin() { return shapes.par_iter().map(|q| self.one(q.mix(Mix::new("pull skin").frame(&base).vec(dir).int(f)).done(), f, |cx| Occt.pull(cx, &q.line(&base), dir))).collect(); }
        shapes.par_iter().map(|q| {
            let m = self.one(q.mix(Mix::new("pull").frame(&base).vec(dir).int(f)).done(), f, |cx| Occt.extrude(cx, &q.profile(base), dir))?;
            if taper.abs() < 1e-9 { return Ok(m); }
            let up = if hi > start { frame.z() } else { -frame.z() };
            let Some(rest) = Frame::new(frame.origin() + frame.z() * start, up, frame.x()) else { return Ok(m) };
            self.sized(Mix::new("taper").key(m.key).num(taper).done(), f, s.id, "taper", |_| None, |cx| {
                let walls: Vec<usize> = lies(&m.body)?.iter().enumerate().filter(|(_, l)| !matches!(l.sits, Sits::Plane { n, .. } if n.cross(up).norm() < 1e-6)).map(|l| l.0).collect();
                Occt.draft(cx, &m.body, &walls, &rest, taper.to_radians())
            })
        }).collect()
    }

    fn extrude(&mut self, s: &Step, e: &Extrude) -> Do<()> {
        let flat = self.flat(e.of)?;
        let shapes = if s.skin() { self.threads(s.id, &flat.plan, &e.shapes, &e.lines)? } else { self.drawn(s.id, &flat.plan, &e.shapes, e.thin.as_ref(), &e.stands, &e.lines)? };
        let start = self.num(&e.start)?;
        let span = self.reach(s.id, &flat.frame, &e.h, &e.to, e.flip, &e.result, start)?;
        let taper = if s.skin() { 0.0 } else { self.num(&e.taper)? };
        if taper.abs() > 60.0 { return Err(Fault::new(say!("The draft has to be between -60° and 60°")).fix(say!("Use 2°"), Mend::Set(at(s.id, "taper"), 2.0)).into()); }
        let tools = self.pull(s, &flat.frame, &shapes, span, taper, start * if s.does.down() { -1.0 } else { 1.0 })?;
        self.did = Did { frame: Some(flat.frame), shapes, span: Some(span), ..Did::default() };
        self.blend(s, tools, &e.result)
    }

    fn simple(&mut self, s: &Step, e: &Simple) -> Do<()> {
        let frame = self.frame(&e.on)?;
        let m = Point2::new(self.num(&e.x)?, self.num(&e.y)?);
        let shape = match e.shape {
            Outline::Rect => Shape::rect(m, self.size(s.id, "w", &e.w, 20.0)?, self.size(s.id, "l", &e.l, 12.0)?, self.num(&e.r)?.max(0.0)),
            Outline::Circle => Shape::circle(m, self.size(s.id, "d", &e.d, 14.0)?),
            Outline::Slot => Shape::slot(m, self.num(&e.l)?.max(0.0), self.size(s.id, "d", &e.d, 8.0)?),
        };
        let span = self.reach(s.id, &frame, &e.h, &e.to, e.flip, &e.result, 0.0)?;
        let shapes = vec![shape];
        let tools = self.pull(s, &frame, &shapes, span, 0.0, 0.0)?;
        self.did = Did { frame: Some(frame), shapes, span: Some(span), ..Did::default() };
        self.blend(s, tools, &e.result)
    }

    fn revolve(&mut self, s: &Step, e: &Revolve) -> Do<()> {
        let flat = self.flat(e.of)?;
        let shapes = if s.skin() { self.threads(s.id, &flat.plan, &e.shapes, &e.lines)? } else { self.drawn(s.id, &flat.plan, &e.shapes, e.thin.as_ref(), &e.stands, &e.lines)? };
        let z = flat.frame.z();
        let (o, d) = self.axis(&e.axis, flat.frame.origin())?;
        if d.dot(z).abs() > 1e-7 || (o - flat.frame.origin()).dot(z).abs() > 1e-5 { return no(say!("The axis has to lie in the sketch")); }
        let (a, u) = (flat.frame.to_local(o), flat.frame.dir_to_local(d));
        let side = |p: Point2| u.x * (p.y - a.y) - u.y * (p.x - a.x);
        let (mut lo, mut hi) = (0.0f64, 0.0f64);
        for (_, p) in shapes.iter().flat_map(Shape::all) { for q in p.trace(0.0, 1.0) { lo = lo.min(side(q)); hi = hi.max(side(q)); } }
        if lo < -1e-5 && hi > 1e-5 { return no(say!("The shape crosses the axis it turns around")); }
        let angle = self.num(&e.angle)?;
        if angle.abs() < 1e-6 || angle.abs() > 360.0 + 1e-9 { return Err(Fault::new(say!("The angle has to be between 0° and 360°")).fix(say!("Use 360°"), Mend::Set(at(s.id, "angle"), 360.0)).into()); }
        self.did = Did { frame: Some(flat.frame), shapes: shapes.clone(), axes: vec![(o, d)], ..Did::default() };
        let d = if (angle < 0.0) != e.flip { -d } else { d };
        let w = if angle.abs() > 360.0 - 1e-9 { TAU } else { angle.abs().to_radians() };
        let f = self.eng.own(s.id, 0);
        let (lines, caps) = Self::caps(&shapes);
        self.know(f, Knows::Turn { frame: flat.frame, lines, caps, o, axis: d });
        let tools = shapes.par_iter().map(|q| self.one(q.mix(Mix::new(if s.skin() { "turn skin" } else { "turn" }).frame(&flat.frame).vec(o).vec(d).num(w).int(f)).done(), f, |cx| if s.skin() { Occt.spin(cx, &q.line(&flat.frame), o, d, w) } else { Occt.revolve(cx, &q.profile(flat.frame), o, d, w) })).collect::<Do<Vec<_>>>()?;
        self.blend(s, tools, &e.result)
    }

    fn sweep(&mut self, s: &Step, e: &Sweep) -> Do<()> {
        // a wire needs no sketch, and a sketch that is put there may lie anywhere
        let there = e.put || e.wire.is_some();
        let (mut frame, shapes) = if let Some(d) = &e.wire { (Frame::WORLD, vec![self.wire(s.id, d, e.wall.as_ref())?]) } else {
            let flat = self.flat(e.of)?;
            (flat.frame, if s.skin() { self.threads(s.id, &flat.plan, &e.shapes, &[])? } else { self.shapes(s.id, &flat.plan, &e.shapes)? })
        };
        let off = |p: Vec3| if there { 0.0 } else { frame.to_local(p).z.abs() };
        let bow = if e.edges.is_empty() { self.ways.get(&e.along).cloned() } else { None };
        // lines that were projected onto the part are a way like its edges
        let trails = if e.edges.is_empty() { self.trails.get(&e.along).cloned() } else { None };
        let mut top = Vec3::Z;
        let path = if let Some(w) = &bow { w.path.clone() } else if e.edges.is_empty() && trails.is_none() {
            let by = self.flat(e.along)?;
            let z = by.frame.z();
            let up = |p: Point2| by.frame.to_world(Vec3::new(p.x, p.y, 0.0));
            let all: Vec<Piece> = by.plan.lines.iter().filter(|l| e.lines.is_empty() || e.lines.contains(&l.0)).map(|l| l.1.clone()).collect();
            if all.is_empty() { return no(say!("There is no line to go along")); }
            let Some(row) = chain(&all, |p| off(up(p))) else { return no(say!("The lines it goes along do not form one way")) };
            top = z;
            way(&by.frame, &row)
        } else {
            let mut segs = vec![];
            for q in &e.edges {
                let (b, i) = self.edge(q)?;
                let body = &self.bodies[b].body;
                let p = trace(body, i);
                let (Some(&a), Some(&z)) = (p.first(), p.last()) else { return no(say!("This edge is gone")) };
                segs.push(match body.edges()?[i].kind { EdgeKind::Line { .. } => Seg3::Line { a, b: z }, EdgeKind::Circle { .. } if a.dist(z) > 1e-6 => Seg3::Arc { a, mid: p[p.len() / 2], b: z }, _ => Seg3::Spline(p) });
            }
            for (_, p) in trails.iter().flat_map(|t| t.iter()) { segs.push(if let [a, b] = p[..] { Seg3::Line { a, b } } else { Seg3::Spline(p.clone()) }); }
            // Each goes on where the one before ended.
            let ends = |s: &Seg3| match s { Seg3::Line { a, b } | Seg3::Arc { a, b, .. } => (*a, *b), Seg3::Spline(p) | Seg3::Through(p) => (p[0], p[p.len() - 1]), Seg3::Nurbs(c) => c.ends(), h @ Seg3::Helix { .. } => { let p = Path { segs: vec![h.clone()] }; (path_end(&p, false).0, path_end(&p, true).0) } };
            let turn = |s: Seg3| match s { Seg3::Line { a, b } => Seg3::Line { a: b, b: a }, Seg3::Arc { a, mid, b } => Seg3::Arc { a: b, mid, b: a }, Seg3::Spline(mut p) => { p.reverse(); Seg3::Spline(p) } Seg3::Through(mut p) => { p.reverse(); Seg3::Through(p) } Seg3::Nurbs(c) => Seg3::Nurbs(c.reversed()), h => h };
            let mut row: Vec<Seg3> = vec![];
            let mut at: Option<Vec3> = None;
            while !segs.is_empty() {
                let d = |s: &Seg3| { let (a, b) = ends(s); match at { Some(p) => (a.dist(p), b.dist(p)), None => (off(a), off(b)) } };
                let i = (0..segs.len()).min_by(|x, y| { let (p, q) = (d(&segs[*x]), d(&segs[*y])); p.0.min(p.1).total_cmp(&q.0.min(q.1)) }).unwrap_or(0);
                let (p, q) = d(&segs[i]);
                if at.is_some() && p.min(q) > 1e-5 { return no(say!("The edges it goes along do not form one way")); }
                let g = segs.remove(i);
                let g = if q < p { turn(g) } else { g };
                at = Some(ends(&g).1);
                row.push(g);
            }
            Path { segs: row }
        };
        // a sketch at the far end of a curve goes along it from there
        let path = if bow.is_some() && !there && off(path_end(&path, false).0) > 1e-4 && off(path_end(&path, true).0) < 1e-4 { curve::backwards(&path).unwrap_or(path) } else { path };
        let (start, mut dir) = path_end(&path, false);
        // like the form of a thread it may stand in the plane through the axis
        let through = if e.axial { curve::upright(&path) } else { None };
        if let Some((f, _)) = &through { dir = f.z(); }
        if there && let Some((f, _)) = &through { frame = *f; } else if there {
            let w = curve::Way { path: path.clone(), up: bow.as_ref().map_or(top, |w| w.up), out: bow.as_ref().and_then(|w| w.out) };
            frame = w.square().ok_or_else(|| Fault::new(say!("The way has no direction where it begins")))?;
        }
        let lean = frame.z().angle(dir);
        let lean = lean.min(PI - lean);
        // A sketch that goes through the axis of a helix leans as much as the helix climbs.
        let helix = matches!(path.segs[..], [Seg3::Helix { .. }]);
        if frame.to_local(start).z.abs() > 1e-4 || lean > if helix { 0.6 } else { 1e-4 } {
            return Err(Fault::new(say!("The way has to begin on the shape and leave it at a right angle")).at(start).fix(say!("Put the shape there"), Mend::Put(s.id)).into());
        }
        if lean > 1e-4 {
            let to = if frame.z().dot(dir) < 0.0 { -dir } else { dir };
            if let Some(t) = frame.z().cross(to).normalized().and_then(|a| Transform::rotation(start, a, frame.z().angle(to))) { frame = Frame::new(t.point(frame.origin()), to, t.direction(frame.x())).unwrap_or(frame); }
            self.remark(Fault::new(if through.is_some() { say!("The shape was turned by {:.1}° to stand in the plane through the axis", lean.to_degrees()) } else { say!("The shape was turned by {:.1}° to stand square to the way", lean.to_degrees()) }));
        }
        let (end, out) = path_end(&path, true);
        let out = through.map_or(out, |t| t.1);
        let f = self.eng.own(s.id, 0);
        let (lines, _) = Self::caps(&shapes);
        self.know(f, Knows::Way { from: frame, lines, to: (end.dist(start) > 1e-6).then(|| Frame::from_z(end, out)).flatten() });
        let mix = path.segs.iter().fold(Mix::new(if s.skin() { "sweep skin" } else { "sweep" }).frame(&frame).int(f), |m, s| match s {
            Seg3::Line { a, b } => m.text("line").vec(*a).vec(*b), Seg3::Arc { a, mid, b } => m.text("arc").vec(*a).vec(*mid).vec(*b),
            Seg3::Spline(p) => p.iter().fold(m.text("spline"), |m, p| m.vec(*p)), Seg3::Through(p) => p.iter().fold(m.text("through"), |m, p| m.vec(*p)), Seg3::Nurbs(c) => c.poles.iter().fold(m.text("nurbs").int(c.degree as u32), |m, p| m.vec(*p)).nums(c.knots.iter().copied()).nums(c.weights.iter().copied()), Seg3::Helix { frame, r, pitch, turns, grow } => m.text("helix").frame(frame).nums([*r, *pitch, *turns, *grow]),
        });
        let tools = shapes.par_iter().map(|q| self.one(q.mix(mix.clone()).done(), f, |cx| if s.skin() { Occt.carry(cx, &q.line(&frame), &path) } else { Occt.sweep(cx, &q.profile(frame), &path) })).collect::<Do<Vec<_>>>().map_err(|x| match (x, &e.wire) {
            // a wire that is too thick anywhere: how thick it may be
            (Stop::Fault(f), Some(d)) => { let to = self.num(d).ok().and_then(|d| thinner(f.why.english(), d, &path)); Stop::Fault(Box::new(match to { Some(v) => f.fix(say!("Use {}", mm(v)), Mend::Set(at(s.id, "d"), v)), None => *f })) }
            (x, _) => x,
        })?;
        self.did = Did { frame: Some(frame), shapes, way: Some(path), ..Did::default() };
        self.blend(s, tools, &e.result)
    }

    /// What a wire or a tube looks like where it is cut through.
    fn wire(&self, id: u32, d: &Num, wall: Option<&Num>) -> Do<Shape> {
        let d = self.size(id, "d", d, 2.0)?;
        let ring = |n: u32, r: f64, left: bool| { let a = Point2::new(r, 0.0); (n, Piece::Arc { a, b: a, c: Point2::ZERO, r, left, full: true }) };
        let holes = if let Some(t) = wall {
            let t = self.size(id, "t", t, d / 8.0)?;
            if t > d / 2.0 - 1e-3 { return Err(Fault::new(say!("A wall of {} leaves no room in a tube of {}", mm(t), mm(d))).fix(say!("Use {}", mm(d / 8.0)), Mend::Set(at(id, "t"), d / 8.0)).into()); }
            vec![vec![ring(2, d / 2.0 - t, false)]]
        } else { vec![] };
        Ok(Shape { outer: vec![ring(1, d / 2.0, true)], holes })
    }

    fn loft(&mut self, s: &Step, e: &Loft) -> Do<()> {
        if !e.a.is_empty() || !e.b.is_empty() { return self.joined(s, e); }
        if e.through.len() < 2 { return no(say!("It needs at least two sketches")); }
        let mut rows = vec![];
        for id in &e.through {
            let flat = self.flat(*id)?;
            let shape = if s.skin() {
                let mut l = self.threads(s.id, &flat.plan, &[], &[])?;
                if l.len() != 1 { return no(match self.part.step(*id) { Some(s) => say!("The lines of {} do not form one way", &s.name), None => say!("The lines of a sketch do not form one way") }); }
                l.remove(0)
            } else { self.shapes(s.id, &flat.plan, &[])?.into_iter().next().ok_or_else(|| Fault::new(say!("Its sketch has no closed shape")))? };
            rows.push((flat.frame, shape));
        }
        let f = self.eng.own(s.id, 0);
        let (lines, _) = Self::caps(std::slice::from_ref(&rows[0].1));
        self.know(f, Knows::Way { from: rows[0].0, lines, to: rows.last().map(|r| r.0) });
        let key = rows.iter().fold(Mix::new(if s.skin() { "loft skin" } else { "loft" }).int(e.ruled as u32).int(f), |m, (fr, q)| q.mix(m.frame(fr))).done();
        let m = self.one(key, f, |cx| if s.skin() { Occt.stretch(cx, &rows.iter().map(|(fr, q)| q.line(fr)).collect::<Vec<_>>(), e.ruled) } else { Occt.loft(cx, &rows.iter().map(|(fr, q)| q.profile(*fr)).collect::<Vec<_>>(), e.ruled) })?;
        self.did.shapes = rows.into_iter().map(|r| r.1).collect();
        self.blend(s, vec![m], &e.result)
    }

    /// Balls, cones and rings.
    fn lump(&mut self, s: &Step, e: &Lump) -> Do<()> {
        let frame = self.frame(&e.on)?;
        self.did.frame = Some(frame);
        let frame = frame.with_origin(frame.to_world(Vec3::new(self.num(&e.x)?, self.num(&e.y)?, self.num(&e.z)?)));
        if self.bodies.is_empty() && matches!(e.result, Blend::Cut | Blend::Common) { return Err(Fault::new(say!("There is nothing to cut yet")).fix(say!("Raise it"), Mend::Result(s.id, Blend::Join)).into()); }
        let f = self.eng.own(s.id, 0);
        let d = self.size(s.id, "d", &e.d, 20.0)?;
        let mix = Mix::new("lump").frame(&frame).num(d).int(f);
        let m = match e.shape {
            Round3::Ball => self.one(mix.text("ball").done(), f, |cx| Occt.sphere(cx, &frame, d / 2.0))?,
            Round3::Cone => {
                let (d2, h) = (self.num(&e.d2)?.max(0.0), self.size(s.id, "h", &e.h, 20.0)?);
                if (d - d2).abs() < 1e-6 { self.one(mix.text("cylinder").num(h).done(), f, |cx| Occt.cylinder(cx, &frame, d / 2.0, h))? } else { self.one(mix.text("cone").nums([d2, h]).done(), f, |cx| Occt.cone(cx, &frame, d / 2.0, d2 / 2.0, h))? }
            }
            Round3::Ring => {
                let d2 = self.size(s.id, "d2", &e.d2, 4.0)?;
                if d2 >= d - 1e-6 { return Err(Fault::new(say!("The ring is thicker than it is wide")).fix(say!("Use {}", mm(d / 4.0)), Mend::Set(at(s.id, "d2"), d / 4.0)).into()); }
                self.one(mix.text("ring").num(d2).done(), f, |cx| Occt.torus(cx, &frame, d / 2.0, d2 / 2.0))?
            }
        };
        self.know_pieces(f, std::slice::from_ref(&m))?;
        self.blend(s, vec![m], &e.result)
    }
    fn know_pieces(&mut self, f: u32, all: &[Made]) -> Do<()> {
        let v = all.par_iter().map(|m| Ok(lies(&m.body)?.iter().map(|l| (l.sits, crate::knows::middle(l))).collect())).collect::<Do<Vec<Vec<_>>>>()?;
        self.know(f, Knows::Pieces(Arc::new(Pieces::new(v.concat()))));
        Ok(())
    }

    // ---- what becomes of a new shape ----
    pub(crate) fn blend(&mut self, s: &Step, tools: Vec<Made>, how: &Blend) -> Do<()> {
        self.tools.entry(s.id).or_default().extend(tools.iter().map(|t| Tool { body: t.body.clone(), key: t.key, how: how.clone() }));
        if tools.is_empty() || self.only_tools { return Ok(()); }
        let f = self.eng.own(s.id, 0);
        let boxes = tools.iter().map(|t| Self::bounds(&t.body)).collect::<Do<Vec<_>>>()?;
        let mut touched = vec![];
        for (i, b) in self.bodies.iter().enumerate() {
            // nothing grows together with a surface, and there is nothing to drill in it
            if b.body.sheet && b.body.mesh().is_none() && (*how == Blend::Join || matches!(s.does, Does::Hole(_))) { continue; }
            let q = Self::bounds(&b.body)?.inflate(1e-6); if boxes.iter().any(|b| q.intersects(b)) { touched.push(i); } }
        self.did.met.push((how.clone(), touched.iter().map(|i| self.bodies[*i].id).collect()));
        let mix = |what: &str, m: Mix| tools.iter().fold(m.text(what), |m, t| m.key(t.key)).int(f).done();
        let news: Vec<&Body> = tools.iter().map(|t| &t.body).collect();
        match how {
            Blend::New | Blend::Skin => { let new = tools.clone(); self.settle(s.id, vec![], new) }
            Blend::Join => {
                let old: Vec<&Body> = touched.iter().map(|i| &self.bodies[*i].body).collect();
                let out = if old.is_empty() && news.len() == 1 { tools.clone() } else {
                    let key = mix("join", touched.iter().fold(Mix::new("blend"), |m, i| m.key(self.bodies[*i].key)));
                    self.op(key, f, |cx| if old.is_empty() { Occt.boolean(cx, BoolOp::Union, &news[..1], &news[1..]) } else { Occt.boolean(cx, BoolOp::Union, &old, &news) })?
                };
                // Every old body is wholly in one of the new ones, which keeps its name.
                let (mut left, mut change) = (out.into_iter().map(Some).collect::<Vec<_>>(), vec![]);
                for i in &touched {
                    let p = lies(&self.bodies[*i].body)?.iter().find_map(|l| l.rim.first().copied());
                    let alone = left.len() == 1;
                    let hit = left.iter().position(|m| m.as_ref().is_some_and(|m| alone || p.is_some_and(|p| Occt.contains(&m.body, p).unwrap_or(false))));
                    change.push((*i, hit.and_then(|h| left[h].take()).into_iter().collect::<Vec<_>>()));
                }
                let new: Vec<Made> = left.into_iter().flatten().collect();
                if new.is_empty() && !self.changed(&change, 1e-9)? { self.remark(Fault::new(say!("It adds nothing: the shape lies inside the part"))); }
                self.settle(s.id, change, new)
            }
            Blend::Cut | Blend::Common => {
                let op = if *how == Blend::Cut { BoolOp::Difference } else { BoolOp::Intersection };
                let change = touched.par_iter().map(|i| {
                    let b = &self.bodies[*i];
                    let key = mix(if *how == Blend::Cut { "cut" } else { "common" }, Mix::new("blend").key(b.key));
                    Ok((*i, self.op(key, f, |cx| Occt.boolean(cx, op, &[&b.body], &news))?))
                }).collect::<Do<Vec<_>>>()?;
                if change.iter().all(|c| c.1.is_empty()) && !change.is_empty() { return no(if *how == Blend::Cut { say!("It would cut everything away") } else { say!("Nothing would be left: they do not overlap") }); }
                self.check_cut(s, &tools, &change)?;
                self.settle(s.id, change, vec![])
            }
        }
    }

    /// Whether there is more or less of the bodies than before, by more than this part of them.
    fn changed(&self, change: &[(usize, Vec<Made>)], by: f64) -> Do<bool> {
        for (i, out) in change {
            let was = amount(&self.bodies[*i].body)?;
            let is = out.iter().map(|m| amount(&m.body)).sum::<KResult<f64>>()?;
            if (was - is).abs() > by * was { return Ok(true); }
        }
        Ok(false)
    }

    /// Whether every tool has cut something, and whether one stopped just before it was through.
    fn check_cut(&mut self, s: &Step, tools: &[Made], change: &[(usize, Vec<Made>)]) -> Do<()> {
        // A body that is gone may have taken the marks of a tool with it.
        if change.iter().any(|c| c.1.is_empty()) { return Ok(()); }
        let left: BTreeSet<u32> = change.iter().flat_map(|c| &c.1).flat_map(|m| faced(&m.body)).collect();
        // a cut through a surface leaves no face behind
        let flat = change.iter().flat_map(|c| &c.1).any(|m| m.body.sheet);
        let mut lost: Vec<usize> = tools.iter().enumerate().filter(|(_, t)| !flat && !faced(&t.body).iter().any(|f| left.contains(f))).map(|t| t.0).collect();
        // Where it ends in the plane of a face that is there already, the face stays the old one and no mark is left. Then the size tells.
        let unmarked = lost.len() == tools.len();
        if !self.changed(change, if unmarked { 1e-6 } else { 1e-9 })? { return Err(match s.does { Does::Hole(_) => Fault::new(if tools.len() == 1 { say!("The hole is beside the part") } else { say!("The holes are beside the part") }).into(), Does::Letters(_) => Fault::new(say!("The letters lie beside the part")).into(), _ => self.beside(s.id, true) }); }
        if unmarked { lost.clear(); }
        let out: Vec<Body> = change.iter().flat_map(|c| &c.1).filter(|m| !m.body.sheet).map(|m| m.body.clone()).collect();
        let skin = || Occt.skin(&out, &tools.iter().map(|t| &t.body).collect::<Vec<_>>());
        if let Does::Letters(_) | Does::Project(_) = s.does {
            // it has said already which ones lie beside the part
            let letters = matches!(s.does, Does::Letters(_));
            if change.iter().any(|c| c.1.len() > 1) { self.remark(Fault::new(if letters { say!("The letters go right through, and pieces of the part come loose") } else { say!("The shape goes right through, and pieces of the part come loose") })); } else if let Some((_, t)) = skin() { self.remark(Fault::new(if letters { say!("Under the letters the part is only {t} thick") } else { say!("Under it the part is only {t} thick") })); }
            return Ok(());
        }
        if let [one] = lost[..] { self.remark(Fault::new(say!("Number {} of {} cuts nothing", one + 1, tools.len()))); } else if !lost.is_empty() { self.remark(Fault::new(say!("{} of {} cut nothing", lost.len(), tools.len()))); }
        if let Some((_, t)) = skin() { self.remark(Fault::new(say!("It stops {t} before it is through")).fix(say!("Cut all the way"), Mend::To(s.id, To::Through))); }
        Ok(())
    }

    /// Puts changed bodies in place. The largest piece of a body keeps its name; the others and all new ones are called
    /// after the step.
    pub(crate) fn settle(&mut self, id: u32, change: Vec<(usize, Vec<Made>)>, new: Vec<Made>) -> Do<()> {
        let (mut gone, mut extra) = (vec![], new);
        for (i, mut out) in change {
            if out.len() > 1 {
                let v = out.iter().map(|m| amount(&m.body)).collect::<KResult<Vec<f64>>>()?;
                let mut order: Vec<usize> = (0..out.len()).collect();
                order.sort_by(|a, b| v[*b].total_cmp(&v[*a]));
                let mut all: Vec<Option<Made>> = out.into_iter().map(Some).collect();
                out = order.into_iter().filter_map(|i| all[i].take()).collect();
            }
            let mut out = out.into_iter();
            match out.next() { Some(m) => self.bodies[i] = self.solid(self.bodies[i].id, m)?, None => gone.push(i) }
            extra.extend(out);
        }
        // a bar that became one with another body is still cut and bought, one that is gone is not
        if !self.bars.is_empty() || !self.plates.is_empty() || !self.boards.is_empty() {
            let used_up = matches!(self.part.step(id).map(|s| &s.does), Some(Does::Combine(c)) if matches!(c.result, Blend::Cut | Blend::Common));
            let now: BTreeSet<u32> = if used_up { BTreeSet::new() } else { self.bodies.iter().enumerate().filter(|(i, _)| !gone.contains(i)).flat_map(|(_, b)| features(&b.body)).collect() };
            for i in &gone { let b = &self.bodies[*i]; if !features(&b.body).iter().any(|f| now.contains(f)) { let id = b.id; self.bars.remove(&id); self.plates.remove(&id); self.boards.remove(&id); } }
        }
        let mut n = self.bodies.iter().filter(|b| b.id.step == id).map(|b| b.id.piece + 1).max().unwrap_or(0);
        for m in extra {
            let rule = self.metal_from(&m.body);
            let framed = self.framed_from(&m.body);
            let b = self.solid(Name { step: id, piece: n }, m)?;
            if let Some(q) = rule { self.metals.insert(b.id, q); }
            if let Some(q) = framed { if let Some(b_) = q.0 { self.bars.insert(b.id, b_); } if let Some(p) = q.1 { self.plates.insert(b.id, p); } if let Some(w) = q.2 { self.boards.insert(b.id, w); } }
            self.bodies.push(b);
            n += 1;
        }
        let mut i = 0..;
        self.bodies.retain(|_| !gone.contains(&i.next().unwrap_or(0)));
        Ok(())
    }

    /// The bar or the plate of a frame that a new body is a copy of.
    #[allow(clippy::type_complexity)]
    fn framed_from(&self, b: &Body) -> Option<(Option<Arc<crate::bars::Bar>>, Option<frame::Plate>, Option<Arc<app_wood::Board>>)> {
        if self.bars.is_empty() && self.plates.is_empty() && self.boards.is_empty() { return None; }
        let from: BTreeSet<u32> = features(b).into_iter().filter_map(|f| self.did.copies.iter().find(|c| c.0 == f).map(|c| c.1)).collect();
        let is = self.bodies.iter().find(|s| (self.bars.contains_key(&s.id) || self.plates.contains_key(&s.id) || self.boards.contains_key(&s.id)) && features(&s.body).iter().any(|f| from.contains(f)))?.id;
        let t = features(b).into_iter().find_map(|f| if let Some(Knows::Copy { back, .. }) = self.knows.get(&f).map(|k| &**k) { Some(back.inverse()) } else { None })?;
        Some((self.bars.get(&is).and_then(|b| b.moved(&t)).map(Arc::new), self.plates.get(&is).cloned(), self.boards.get(&is).and_then(|b| wood::moved(b, &t)).map(Arc::new)))
    }

    /// What holds for the sheet that a new body is a piece or a copy of.
    fn metal_from(&self, b: &Body) -> Option<crate::metal::Metal> {
        if self.metals.is_empty() { return None; }
        let from: BTreeSet<u32> = features(b).into_iter().map(|f| self.did.copies.iter().find(|c| c.0 == f).map_or(f, |c| c.1)).collect();
        self.bodies.iter().filter(|s| features(&s.body).iter().any(|f| from.contains(f))).find_map(|s| self.metals.get(&s.id)).cloned()
    }

    // ---- holes ----
    fn hole(&mut self, s: &Step, h: &Hole) -> Do<()> {
        let drawn = if h.of == 0 { None } else { Some(self.flat(h.of)?) };
        let frame = match &drawn { Some(f) => f.frame, None => self.frame(&h.on)? };
        self.did.frame = Some(frame);
        if self.bodies.is_empty() { return no(say!("There is nothing to drill yet")); }
        if self.bodies.iter().all(|b| b.body.sheet) { return no(say!("A surface has nothing to drill in. Give it a thickness first")); }
        // where the holes are, and by which number each is known
        let mut middles: Vec<(Point2, u32)> = vec![];
        if let Some(f) = &drawn {
            let l = if h.dots.is_empty() { points::usual(&f.plan) } else { h.dots.iter().filter_map(|n| Some(points::Dot { no: *n, p: points::at(&f.plan, *n)? })).collect() };
            if l.is_empty() { return Err(if h.dots.is_empty() { Fault::new(say!("Its sketch has no points. Draw points or circles where the holes should be")) } else { Fault::new(say!("The points it was made at are gone")).fix(say!("Use all points of the sketch"), Mend::Dots(s.id, vec![])) }.into()); }
            if l.len() < h.dots.len() { let n = h.dots.len() - l.len(); self.remark(Fault::new(if n == 1 { say!("One of its points is gone") } else { say!("{n} of its points are gone") }).fix(if n == 1 { say!("Forget it") } else { say!("Forget them") }, Mend::Dots(s.id, l.iter().map(|d| d.no).collect()))); }
            // a hole keeps its number when other points come and go, so that what stands on it stays there
            for d in l { if !middles.iter().any(|m| m.0.dist(d.p) < 1e-6) { middles.push((d.p, d.no.0 << 2 | d.no.1)); } }
        } else {
            if h.spots.is_empty() { return no(say!("Click where the hole should be")); }
            for (i, p) in h.spots.iter().enumerate() { middles.push((Point2::new(self.num(&p.x)?, self.num(&p.y)?), number(i))); }
        }
        let tube = if h.fit == Fit::Pipe { Some(pipe(&h.screw).ok_or_else(|| Fault::new(say!("There is no pipe thread {} in the table", h.screw)).fix(say!("Use {USUAL_PIPE}"), Mend::Size(s.id, USUAL_PIPE.into())))?) } else { None };
        let known = screw(&h.screw);
        if known.is_none() && !matches!(h.fit, Fit::Plain | Fit::Pipe) { return Err(Fault::new(say!("There is no screw {} in the table, only {}, and those in inches from {} to {}", h.screw, SCREWS.map(|s| s.name).join(", "), INCHES[0].name, INCHES[INCHES.len() - 1].name)).fix(say!("Use {USUAL}"), Mend::Size(s.id, USUAL.into())).into()); }
        let Some(q) = known.or_else(|| screw(USUAL)) else { return no(say!("The table of screws is empty")) };
        let into = if h.flip { frame.z() } else { -frame.z() };
        let deep = match &h.h { Some(n) => self.size(s.id, "h", n, 10.0)?, None => self.far(&frame, into)? };
        if deep == 0.0 { return Err(Fault::new(say!("The hole is beside the part")).fix(say!("Other way"), Mend::Flip(s.id)).into()); }
        // how much further from the axis its wall is for every millimetre on the way out
        let lean = match (&h.taper, &h.fit) {
            (Some(a), Fit::Plain) => {
                let v = self.num(a)?;
                if !(0.01..=150.0).contains(&v) { return Err(Fault::new(say!("The taper has to be between 0.01° and 150°")).fix(say!("Use 10°"), Mend::Set(at(s.id, "taper"), 10.0)).into()); }
                (v / 2.0).to_radians().tan()
            }
            _ => 0.0,
        };
        let said = match h.fit {
            Fit::Pipe => tube.map_or(0.0, |p| p.bore(0.0)),
            Fit::Plain => self.size(s.id, "d", &h.d, 8.0)?, Fit::Clear => q.clear, Fit::Thread => q.tap,
            Fit::Insert => match q.insert { Some(i) => i.0, None => return no(say!("There is no melt-in insert for {} in the table", q.name)) },
        };
        // where a tapered one ends that is measured at its narrow end: at the tip of the drill, or where it leaves the part
        let end = if h.h.is_some() || !h.small || lean == 0.0 { deep } else { self.exit(&frame, into)? };
        // `d` is how wide the bore begins, behind its seat
        let (seat, d) = match (&h.head, &h.fit) {
            // what holds the thread has no head in it
            (Head::None, _) | (_, Fit::Thread | Fit::Insert | Fit::Pipe) => (None, said + if h.small { 2.0 * lean * end } else { 0.0 }),
            (Head::Sunk, Fit::Plain) => { let t = self.size(s.id, "deep", &h.deep, 5.0)?; (Some((self.num(&h.seat)?, t)), said + if h.small { 2.0 * lean * (end - t) } else { 0.0 }) }
            // the bore goes on where the cone is as wide as that
            (Head::Cone, Fit::Plain) => { let w = self.num(&h.seat)?; let d = if h.small { (said + 2.0 * lean * end - lean * w) / (1.0 - lean).max(1e-3) } else { said }; (Some((w, (w - d) / 2.0)), d) }
            (Head::Sunk, _) => (Some(q.sunk), said),
            (Head::Cone, _) => (Some((q.cone, q.cone_deep(q.cone, said))), said),
        };
        if let Some((w, _)) = seat && w <= d + 1e-6 { return Err(Fault::new(say!("The seat is not wider than the bore")).fix(say!("Bore {}", mm((w * 0.6 * 2.0).round() / 2.0)), Mend::Set(at(s.id, "d"), (w * 0.6 * 2.0).round() / 2.0)).into()); }
        if let Some(p) = tube && h.h.is_some() && deep < p.deep - 1e-6 { self.remark(Fault::new(say!("{} needs {} of thread", p.name, mm(p.deep))).fix(say!("Use {}", mm(p.deep.ceil())), Mend::Set(at(s.id, "h"), p.deep.ceil()))); }
        if let (Fit::Insert, Some((_, least))) = (&h.fit, q.insert) && h.h.is_some() && deep < least - 1e-6 { self.remark(Fault::new(say!("The insert for {} needs a depth of {}", q.name, mm(least))).fix(say!("Use {}", mm(least)), Mend::Set(at(s.id, "h"), least))); }
        if let Some((_, t)) = seat && t >= deep - 1e-6 { return Err(Fault::new(say!("The seat is deeper than the hole")).fix(say!("Drill all the way"), Mend::To(s.id, To::Through)).into()); }
        // where it is narrowest, and how far down that is
        let begins = seat.map_or(0.0, |s| s.1);
        let mut last = (d / 2.0 - lean * (deep - begins), deep);
        if last.0 < 1e-3 {
            let point = begins + d / 2.0 / lean;
            // on its way through it only has to be open as far as the part goes
            if h.h.is_some() || point < self.exit(&frame, into)? + 1e-3 { return Err(Fault::new(say!("With this taper it comes to a point after {}", mm((point * 100.0).floor() / 100.0))).fix(say!("Measure it at the narrow end"), Mend::Small(s.id)).into()); }
            last = (1e-3, point - 1e-3 / lean);
        }
        let mut spots = vec![];
        for (m, _) in &middles {
            match &h.circle {
                None => spots.push(*m),
                Some(c) => {
                    let m = *m;
                    let (n, r, a) = (self.count(s.id, "n", &c.n, 1, 6)?, self.size(s.id, "circle", &c.d, 50.0)? / 2.0, self.num(&c.turn)?.to_radians());
                    let w = seat.map_or(d, |s| s.0);
                    if n > 1 && 2.0 * r * (std::f64::consts::PI / n as f64).sin() < w { self.remark(Fault::new(say!("{n} heads do not fit next to each other on ⌀{}", app_doc::sums::number(2.0 * r)))); }
                    spots.extend((0..n).map(|i| { let t = a + TAU * i as f64 / n as f64; Point2::new(m.x + r * t.cos(), m.y + r * t.sin()) }));
                }
            }
        }
        let place = |p: Point2| Frame::new(frame.to_world(Vec3::new(p.x, p.y, 0.0)), into, frame.x()).unwrap_or(frame);
        let own: Vec<u32> = (0..spots.len()).map(|i| self.eng.own(s.id, if h.circle.is_none() { middles[i].1 } else { number(i) })).collect();
        for (f, p) in own.iter().zip(&spots) { self.know(*f, Knows::Hole { frame: place(*p), seat: seat.filter(|_| h.head == Head::Sunk), sink: seat.filter(|_| h.head == Head::Cone).map(|s| s.1), deep: last.1, drill: tube.filter(|p| p.tapers()).map(|p| p.deep) }); }
        // Half of the hole, seen from the side: x leads outwards, y into the material.
        let (r, blind) = (d / 2.0, h.h.is_some());
        let mut row = vec![(0.0, 0.0)];
        match (seat, &h.head) { (Some((w, t)), Head::Sunk) => row.extend([(w / 2.0, 0.0), (w / 2.0, t), (r, t)]), (Some((w, t)), _) => row.extend([(w / 2.0, 0.0), (r, t)]), _ => row.push((r, 0.0)) }
        // the thread of a tapered pipe ends, and its drill goes on
        if let Some(p) = tube.filter(|p| p.tapers()) { let t = p.deep.min(deep); last.0 = p.bore(t) / 2.0; if t < deep - 1e-6 { row.push((last.0, t)); } }
        row.push(last);
        // A drill has a tip of 118 degrees.
        row.push((0.0, if blind { last.1 + last.0 / 59f64.to_radians().tan() } else { last.1 }));
        let row: Vec<Point2> = row.into_iter().map(|(x, y)| Point2::new(x, y)).collect();
        let first = own[0];
        let o = place(spots[0]).origin();
        self.mouths.insert(s.id, spots.iter().fold(Vec3::ZERO, |a, p| a + place(*p).origin()) * (1.0 / spots.len() as f64));
        // its wall is sewn together where the language does it too: a thread that can be cut here can be cut there
        let x = into.any_perp().unwrap_or(frame.x());
        let side = Frame::new(o, x.cross(into), x).unwrap_or(frame);
        let key = Mix::new("hole").frame(&side).nums(row.iter().flat_map(|p| [p.x, p.y])).int(first).done();
        let one = self.one(key, first, |cx| Occt.revolve(cx, &Profile { frame: side, outer: (0..row.len()).map(|i| Seg2::Line { a: row[i], b: row[(i + 1) % row.len()] }).collect(), holes: vec![] }, o, into, TAU))?;
        let tools = spots.par_iter().enumerate().map(|(i, p)| {
            if i == 0 { return Ok(one.clone()); }
            let (f, by) = (own[i], place(*p).origin() - o);
            self.one(Mix::new("shift").key(one.key).vec(by).int(f).done(), f, |cx| Occt.transform(cx, &one.body, &Transform::translation(by), &[(first, f)]))
        }).collect::<Do<Vec<_>>>()?;
        self.blend(s, tools, &Blend::Cut)?;
        self.did.drill = Some((d, last.0 * 2.0, tube.filter(|p| p.tapers()).map_or(last.1, |p| p.deep.min(last.1))));
        self.did.spots = middles.iter().map(|m| m.0).collect();
        if matches!(h.fit, Fit::Thread | Fit::Pipe) { self.did.threads = self.tapped(s, tube.map_or(q.name, |p| p.name)); }
        Ok(())
    }

    // ---- edges and walls ----
    /// Like [`Self::one`], for work whose size may be too large: the kernel then knows what would still work.
    fn sized(&self, key: Key, f: u32, id: u32, k: &'static str, why: impl Fn(&str) -> Option<Said>, work: impl FnOnce(&Ctx) -> KResult<Body>) -> Do<Made> {
        self.one(key, f, work).map_err(|e| self.fitting(key, id, k, why, e))
    }
    /// Offers the largest size that works, if the kernel found one.
    fn fitting(&self, key: Key, id: u32, k: &'static str, why: impl Fn(&str) -> Option<Said>, e: Stop) -> Stop {
        let Stop::Fault(mut f) = e else { return e };
        if let Some(e) = self.eng.store.why(key) {
            if let Some(w) = why(&e.message) { f.why = w; }
            if let Some(m) = most(&e) { *f = f.clone().fix(say!("Use {}", if matches!(k, "angle" | "taper") { ecad_say::plain!("{}°", app_doc::sums::number(m)) } else { mm(m) }), Mend::Set(at(id, k), m)); }
        }
        Stop::Fault(f)
    }

    fn blend_edges(&mut self, s: &Step, picks: &[app_doc::steps::Pick], r: f64, bevel: Option<Second>, smooth: bool, vary: Option<crate::vary::Widths>, ends: bool) -> Do<()> {
        // a smooth one and one that changes always go on
        let ends = ends && !smooth && vary.is_none();
        if self.bodies.is_empty() { return no(say!("There is nothing solid yet")); }
        let found = self.edges(s.id, picks)?;
        let f = self.eng.own(s.id, 0);
        let mut marks = vec![];
        for b in found.keys() {
            let b = &self.bodies[*b];
            for (i, e) in b.body.edges()?.iter().enumerate() { let mut n = [&b.faces[e.faces[0]], &b.faces[e.faces[1]]]; n.sort(); marks.push((mark(&n), trace(&b.body, i))); }
        }
        self.know(f, Knows::Blend(marks));
        // With two sizes it counts which side is which: the first is measured on the picked face, else on the one whose name comes first.
        let two = match bevel { Some(Second::Size(o)) => o != r, Some(Second::Angle(..)) => true, None => false };
        let turned = matches!(bevel, Some(Second::Angle(_, true)));
        let mine: Vec<(usize, usize)> = if two { picks.iter().filter_map(|p| match p { app_doc::steps::Pick::Face(f) => self.face(f).ok(), _ => None }).collect() } else { vec![] };
        let side = |b: usize, e: usize| -> KResult<Option<usize>> {
            if !two { return Ok(None); }
            let (q, [i, k]) = (&self.bodies[b], self.bodies[b].body.edges()?[e].faces);
            Ok(Some(match (mine.contains(&(b, i)), mine.contains(&(b, k))) { (true, false) => i, (false, true) => k, _ => if q.faces[k] < q.faces[i] { k } else { i } }).map(|f| if turned { i + k - f } else { f }))
        };
        self.did.on = found.iter().map(|(b, e)| (self.bodies[*b].id, e.clone())).collect();
        if two { self.did.sides = found.iter().map(|(b, e)| Ok((self.bodies[*b].id, e.iter().filter_map(|e| side(*b, *e).transpose()).collect::<KResult<Vec<_>>>()?))).collect::<KResult<Vec<_>>>()?; }
        // How far each edge is cut back on its other side. The faces can meet at any angle, but it has to be the same all along.
        let back = |b: usize, e: usize| -> Do<f64> {
            let a = match bevel { None => return Ok(0.0), Some(Second::Size(o)) => return Ok(o), Some(Second::Angle(a, _)) => a };
            let t = turns(&self.bodies[b].body, e).unwrap_or_default();
            let (lo, hi) = t.iter().fold((f64::MAX, 0.0f64), |b, v| (b.0.min(*v), b.1.max(*v)));
            if t.is_empty() || hi - lo > 1e-4 { return Err(Fault::new(say!("The faces do not meet at the same angle all along an edge here, so an angle says too little. Give it two sizes")).into()); }
            let whole = (lo + hi) / 2.0;
            if a.to_radians() > whole - 1f64.to_radians() { return Err(Fault::new(say!("The faces turn by {}° at an edge here, so the angle has to be smaller than that", app_doc::sums::number((whole.to_degrees() * 100.0).round() / 100.0))).into()); }
            Ok(r * a.to_radians().sin() / (whole - a.to_radians()).sin())
        };
        if let Some(Second::Angle(..)) = bevel { self.did.backs = found.iter().flat_map(|(b, e)| e.iter().map(|e| (*b, *e))).map(|(b, e)| back(b, e)).collect::<Do<Vec<_>>>()?; }
        let what = if bevel.is_some() { "chamfer" } else if vary.is_some() { "changing radius" } else if smooth { "smooth fillet" } else { "radius" };
        let change = found.par_iter().map(|(b, edges)| {
            let q = &self.bodies[*b];
            let sides = edges.iter().map(|e| side(*b, *e)).collect::<KResult<Vec<_>>>()?;
            let backs = edges.iter().map(|e| back(*b, *e)).collect::<Do<Vec<_>>>()?;
            let key = edges.iter().zip(&sides).fold(Mix::new(what).key(q.key).num(r).num(match bevel { Some(Second::Size(o)) => o, _ => 0.0 }).int(f), |m, (e, s)| { let m = m.int(number(*e)); if let Some(s) = s { m.int(number(*s)) } else { m } });
            let key = vary.iter().flat_map(|w| [&w.open, &w.rim]).fold(key, |m, l| l.at.iter().fold(m.int(u32::from(l.smooth)).int(number(l.at.len())), |m, p| m.num(p[0]).num(p[1])));
            let key = if turned || matches!(bevel, Some(Second::Angle(..))) { backs.iter().fold(key, |m, o| m.num(*o)) } else { key };
            let key = if ends { key.text("ends") } else { key }.done();
            let why = |m: &str| -> Option<Said> {
                if m.contains("already runs along") { return Some(if edges.len() == 1 { say!("This edge is already filleted by another step") } else { say!("These edges are already filleted by another step") }); }
                if m.contains("does not fit") { return Some(match what { "chamfer" => say!("A chamfer of {} does not fit here", mm(r)), "changing radius" => say!("A changing radius of {} does not fit here", mm(r)), "smooth fillet" => say!("A smooth fillet of {} does not fit here", mm(r)), _ => say!("A radius of {} does not fit here", mm(r)) }); }
                None
            };
            if let Some(w) = &vary {
                // the largest one that fits is that of the widest place, which is not always the first number
                let m = self.one(key, f, |cx| kern_occt::swell(cx, &q.body, edges, &|rim| w.of(rim))).map_err(|e| {
                    let Stop::Fault(mut f) = e else { return e };
                    let Some(e) = self.eng.store.why(key) else { return Stop::Fault(f) };
                    if let Some(m) = most(&e) { f.why = say!("This is too wide here. With the same proportions the widest place can have about {}", mm(m)); }
                    else if let Some(w) = why(&e.message) { f.why = w; }
                    Stop::Fault(f)
                })?;
                return Ok((*b, vec![m]));
            }
            let bevels = || edges.iter().zip(&sides).zip(&backs).map(|((e, s), o)| (*e, Bevel { d1: r, d2: *o, face: *s })).collect::<Vec<_>>();
            let m = self.sized(key, f, s.id, "r", why, |cx| match bevel {
                _ if ends => Occt.alone(cx, &q.body, &if bevel.is_some() { bevels().into_iter().map(|(e, b)| (e, Strip::Bevel(b))).collect() } else { edges.iter().map(|e| (*e, Strip::Round(r))).collect::<Vec<_>>() }),
                None => { let e: Vec<(usize, f64)> = edges.iter().map(|e| (*e, r)).collect(); if smooth { Occt.smooth(cx, &q.body, &e) } else { Occt.fillet(cx, &q.body, &e) } }
                Some(_) => Occt.chamfer(cx, &q.body, &bevels()),
            })?;
            Ok((*b, vec![m]))
        }).collect::<Do<Vec<_>>>()?;
        self.settle(s.id, change, vec![])
    }

    fn shell(&mut self, s: &Step, q: &Shell) -> Do<()> {
        if self.bodies.is_empty() { return no(say!("There is nothing solid yet")); }
        let t = self.size(s.id, "t", &q.t, 2.0)?;
        let mut found = self.faces(s.id, &q.open)?;
        if q.open.is_empty() { if self.bodies.len() > 1 { return no(say!("Pick a face of the body that should be hollow")); } found.insert(0, vec![]); }
        let f = self.eng.own(s.id, 0);
        let mut of = vec![];
        for b in found.keys() { let b = &self.bodies[*b]; for (l, n) in lies(&b.body)?.iter().zip(b.faces.iter()) { of.push((mark(&[n]), l.clone())); } }
        self.know(f, Knows::Inside { of: Arc::new(of), t });
        self.did.on = found.iter().map(|(b, e)| (self.bodies[*b].id, e.clone())).collect();
        let change = found.par_iter().map(|(b, open)| {
            let q = &self.bodies[*b];
            let key = open.iter().fold(Mix::new("shell").key(q.key).num(t).int(f), |m, i| m.int(number(*i))).done();
            let m = self.sized(key, f, s.id, "t", |m| (m.contains("does not fit") || m.contains("too thick")).then(|| say!("A wall of {} does not fit in here", mm(t))), |cx| Occt.shell(cx, &q.body, open, t))?;
            Ok((*b, vec![m]))
        }).collect::<Do<Vec<_>>>()?;
        self.settle(s.id, change, vec![])
    }

    fn draft(&mut self, s: &Step, q: &Draft) -> Do<()> {
        if q.faces.is_empty() { return no(say!("Pick the faces first")); }
        let angle = self.num(&q.angle)?;
        if angle.abs() < 1e-9 || angle.abs() > 60.0 { return Err(Fault::new(say!("The angle has to be between 0° and 60°")).fix(say!("Use 2°"), Mend::Set(at(s.id, "angle"), 2.0)).into()); }
        let rest = self.frame(&q.from)?;
        let found = self.faces(s.id, &q.faces)?;
        self.did = Did { frame: Some(rest), on: found.iter().map(|(b, e)| (self.bodies[*b].id, e.clone())).collect(), ..Did::default() };
        let f = self.eng.own(s.id, 0);
        let change = found.par_iter().map(|(b, faces)| {
            let q = &self.bodies[*b];
            let key = faces.iter().fold(Mix::new("draft").key(q.key).frame(&rest).num(angle).int(f), |m, i| m.int(number(*i))).done();
            let m = self.sized(key, f, s.id, "angle", |_| None, |cx| Occt.draft(cx, &q.body, faces, &rest, angle.to_radians()))?;
            Ok((*b, vec![m]))
        }).collect::<Do<Vec<_>>>()?;
        self.settle(s.id, change, vec![])
    }

    fn erase(&mut self, s: &Step, q: &Erase) -> Do<()> {
        if q.faces.is_empty() { return no(say!("Pick the faces first")); }
        let found = self.faces(s.id, &q.faces)?;
        self.did.on = found.iter().map(|(b, e)| (self.bodies[*b].id, e.clone())).collect();
        let f = self.eng.own(s.id, 0);
        let change = found.par_iter().map(|(b, faces)| {
            let q = &self.bodies[*b];
            let key = faces.iter().fold(Mix::new("erase").key(q.key).int(f), |m, i| m.int(number(*i))).done();
            let made = self.op(key, f, |cx| Occt.remove(cx, &q.body, faces));
            Ok((*b, made.map_err(|e| self.whole(s.id, &found, *b, f, e))?))
        }).collect::<Do<Vec<_>>>()?;
        self.settle(s.id, change, vec![])
    }

    /// Who picks one face of a hole mostly means the hole. Where all faces of the same steps can go, that is offered.
    fn whole(&self, id: u32, found: &BTreeMap<usize, Vec<usize>>, b: usize, f: u32, e: Stop) -> Stop {
        let Stop::Fault(fault) = e else { return e };
        let (q, on) = (&self.bodies[b], &found[&b]);
        let steps: BTreeSet<(u32, u32)> = on.iter().map(|i| (q.faces[*i].step, q.faces[*i].copy)).collect();
        let all: Vec<usize> = (0..q.faces.len()).filter(|i| steps.contains(&(q.faces[*i].step, q.faces[*i].copy))).collect();
        if all.len() == on.len() || all.len() == q.faces.len() { return Stop::Fault(fault); }
        let key = all.iter().fold(Mix::new("erase").key(q.key).int(f), |m, i| m.int(number(*i))).done();
        match self.op(key, f, |cx| Occt.remove(cx, &q.body, &all)) {
            Ok(_) => {
                let rest = found.iter().filter(|x| *x.0 != b).flat_map(|(o, l)| l.iter().map(|i| self.bodies[*o].faces[*i]));
                let faces = rest.chain(all.iter().map(|i| q.faces[*i])).collect();
                let say = if steps.len() == 1 { say!("Take all its {} faces", all.len()) } else { say!("Take all {} faces of these steps", all.len()) };
                fault.fix(say, Mend::Erase(id, faces)).into()
            }
            Err(Stop::Cancelled) => Stop::Cancelled,
            Err(_) => Stop::Fault(fault),
        }
    }

    fn push(&mut self, s: &Step, q: &Push) -> Do<()> {
        if q.faces.is_empty() { return no(say!("Pick the faces first")); }
        let d = self.num(&q.d)?;
        let found = self.faces(s.id, &q.faces)?;
        self.did.on = found.iter().map(|(b, e)| (self.bodies[*b].id, e.clone())).collect();
        if d.abs() < 1e-9 { return Ok(()); }
        let f = self.eng.own(s.id, 0);
        let change = found.par_iter().map(|(b, faces)| {
            let q = &self.bodies[*b];
            let key = faces.iter().fold(Mix::new("push").key(q.key).num(d).int(f), |m, i| m.int(number(*i))).done();
            let more = |w: &str| if w.contains("goes over smoothly") { Some(say!("The face runs smoothly into others that cannot follow. Pick those as well")) } else if w.contains("used up") { Some(say!("It cannot move that far: a face would vanish")) } else { None };
            Ok((*b, self.op(key, f, |cx| Occt.push(cx, &q.body, faces, d)).map_err(|e| self.fitting(key, s.id, "d", more, e))?))
        }).collect::<Do<Vec<_>>>()?;
        self.settle(s.id, change, vec![])
    }

    fn swap(&mut self, s: &Step, q: &Swap) -> Do<()> {
        if q.faces.is_empty() { return no(say!("Pick the faces first")); }
        let Some(by) = &q.by else { return no(say!("Pick the face or plane that takes their place")) };
        let found = self.faces(s.id, &q.faces)?;
        self.did.on = found.iter().map(|(b, e)| (self.bodies[*b].id, e.clone())).collect();
        // a face counts with its curve, a plane as it stands
        let other = if let On::Face(f) = by { Some(self.face(f)?) } else { None };
        if other.is_some_and(|(b, i)| found.get(&b).is_some_and(|l| l.contains(&i))) { return no(say!("A face cannot take its own place. Pick another one")); }
        let plane = if other.is_none() { Some(self.frame(by)?) } else { None };
        self.did.frame = plane;
        self.did.sides = other.iter().map(|(b, i)| (self.bodies[*b].id, vec![*i])).collect();
        let f = self.eng.own(s.id, 0);
        let change = found.par_iter().map(|(b, faces)| {
            let q = &self.bodies[*b];
            let key = Mix::new("swap").key(q.key).int(f);
            let key = match (&plane, other) { (Some(p), _) => key.frame(p), (_, Some((o, i))) => key.key(self.bodies[o].key).int(number(i)), _ => key };
            let key = faces.iter().fold(key, |m, i| m.int(number(*i))).done();
            let on = other.map(|(o, i)| (&self.bodies[o].body, [i]));
            Ok((*b, self.op(key, f, |cx| match (&on, &plane) { (Some((o, i)), _) => Occt.replace(cx, &q.body, faces, &By::Faces(o, i)), (_, Some(p)) => Occt.replace(cx, &q.body, faces, &By::Plane(*p)), _ => Ok(vec![]) })?))
        }).collect::<Do<Vec<_>>>()?;
        self.settle(s.id, change, vec![])
    }

    // ---- again and again ----
    /// Where the copies go, each with its place in both directions; the first one stays where it is.
    fn places(&self, s: &Step, how: &Array) -> Do<Vec<((u32, u32), Transform)>> {
        match how {
            Array::Ring(Ring { axis, n, turn }) => {
                let (o, d) = self.axis(axis, Vec3::ZERO)?;
                let (n, turn) = (self.count(s.id, "n", n, 2, 4)?, self.num(turn)?);
                if turn.abs() < 1e-6 { return Err(Fault::new(say!("The angle has to be more than zero")).fix(say!("Use 360°"), Mend::Set(at(s.id, "turn"), 360.0)).into()); }
                let step = if turn.abs() > 360.0 - 1e-6 { 360f64.copysign(turn) / n as f64 } else { turn / (n - 1) as f64 };
                (1..n).map(|i| Ok(((i, 0), Transform::rotation(o, d, (step * i as f64).to_radians()).ok_or_else(|| Fault::new(say!("There is no axis to turn around")))?))).collect()
            }
            Array::Grid(Grid { a, n, gap, b, m, gap2 }) => {
                let (u, v) = (self.axis(a, Vec3::ZERO)?.1, self.axis(b, Vec3::ZERO)?.1);
                let (n, m) = (self.count(s.id, "n", n, 1, 3)?, self.count(s.id, "m", m, 1, 1)?);
                let (g, k) = (self.num(gap)?, self.num(gap2)?);
                if n * m < 2 { return Err(Fault::new(say!("The count has to be at least 2")).fix(say!("Use 3"), Mend::Set(at(s.id, "n"), 3.0)).into()); }
                if n > 1 && g.abs() < 1e-6 || m > 1 && k.abs() < 1e-6 { return Err(Fault::new(say!("The copies need some space between them")).fix(say!("Use 20 mm"), Mend::Set(at(s.id, if n > 1 && g.abs() < 1e-6 { "gap" } else { "gap2" }), 20.0)).into()); }
                Ok((0..m).flat_map(|j| (0..n).map(move |i| (i, j))).skip(1).map(|(i, j)| ((i, j), Transform::translation(u * (g * i as f64) + v * (k * j as f64)))).collect())
            }
        }
    }

    /// Copies of shapes at other places, with names of their own. `from` counts what this step has copied so far.
    fn copies(&mut self, id: u32, of: &[Made], places: &[Transform], from: &mut u32) -> Do<Vec<Vec<Made>>> { self.copies_but(id, of, &places.iter().map(|t| Some(*t)).collect::<Vec<_>>(), from, &HashMap::new()) }
    /// The same, but some are left out and some are copies of something else, by their place in the list. What is left out keeps its names for itself.
    fn copies_but(&mut self, id: u32, of: &[Made], places: &[Option<Transform>], from: &mut u32, other: &HashMap<usize, Special>) -> Do<Vec<Vec<Made>>> {
        let src: Vec<u32> = of.iter().flat_map(|m| features(&m.body)).collect::<BTreeSet<_>>().into_iter().collect();
        let mut out = vec![];
        for (i, t) in places.iter().enumerate() {
            let first = *from;
            *from += src.len() as u32;
            let Some(t) = t else { continue };
            let own = other.get(&i);
            let mut map: Vec<(u32, u32)> = vec![];
            let list = own.map_or_else(|| src.clone(), |o| o.of.iter().flat_map(|m| features(&m.body)).collect::<BTreeSet<_>>().into_iter().collect());
            for f in list {
                let no = src.binary_search(&f).map_or_else(|_| 1 << 24 | (first + 1) << 8 | map.len() as u32, |k| first + 1 + k as u32);
                map.push((f, self.eng.own(id, no)));
            }
            for (a, b) in &map { if let Some(k) = own.map_or(&self.knows, |o| &o.knows).get(a).cloned() { self.know(*b, Knows::Copy { of: k, back: t.inverse() }); } }
            self.did.copies.extend(map.iter().map(|(a, b)| (*b, *a)));
            out.push((*t, map, own.map_or(of, |o| &o.of[..])));
        }
        out.par_iter().map(|(t, map, of)| of.par_iter().map(|m| {
            let has = features(&m.body);
            let map: Vec<(u32, u32)> = map.iter().filter(|p| has.binary_search(&p.0).is_ok()).copied().collect();
            self.moved(m, t, &map)
        }).collect()).collect()
    }
    /// What a step would add or take away if some of its numbers, or of the sketches it is made of, were other ones.
    fn instead(&self, id: u32, own: &[&Instead]) -> Do<(Vec<Tool>, HashMap<u32, Arc<Knows>>)> {
        let mut p = self.part.clone();
        let mut drawn = BTreeSet::new();
        for q in own {
            let Some(s) = p.step(q.of) else { continue };
            let sketch = s.sketch().is_some();
            let key = if q.key == "size" && sketch { Some(Which("size", q.no)) } else { s.numbers().iter().map(|n| n.0).find(|k| k.0 == q.key && k.1 == q.no) };
            let name = s.name.clone();
            let Some(key) = key else { self.remark(Fault::new(say!("A size of {name} that one copy had for itself is gone"))); continue };
            p.set_text(&At::Step(q.of, key), &q.is.0).map_err(Fault::new)?;
            if sketch { drawn.insert(q.of); }
        }
        let steps: Vec<Arc<Step>> = drawn.iter().chain([&id]).filter_map(|i| p.step(*i).cloned()).collect();
        let mut r = Run { bodies: self.bodies.clone(), flats: self.flats.clone(), planes: self.planes.clone(), axles: self.axles.clone(), dots: self.dots.clone(), trails: self.trails.clone(), mouths: self.mouths.clone(), ways: self.ways.clone(), knows: self.knows.clone(), metals: self.metals.clone(), only_tools: true, ..Run::new(self.eng, &p, self.how) };
        for s in &steps { r.step(s)?; }
        Ok((r.tools.remove(&id).unwrap_or_default(), r.knows))
    }
    fn moved(&self, m: &Made, t: &Transform, map: &[(u32, u32)]) -> Do<Made> {
        let key = map.iter().fold(Mix::new("move").key(m.key).vec(t.point(Vec3::ZERO)).vec(t.vector(Vec3::X)).vec(t.vector(Vec3::Y)).vec(t.vector(Vec3::Z)), |k, (a, b)| k.int(*a).int(*b)).done();
        self.one(key, map.first().map_or(0, |p| p.1), |cx| Occt.transform(cx, &m.body, t, map))
    }

    /// The bodies with these names.
    fn named(&self, all: &[Name]) -> Do<Vec<usize>> {
        let mut v = vec![];
        for b in all { match self.bodies.iter().position(|s| s.id == *b) { Some(i) => if !v.contains(&i) { v.push(i) }, None => return no(say!("The body it works on is gone")) } }
        Ok(v)
    }

    fn repeat(&mut self, s: &Step, what: &[u32], bodies: &[Name], places: &[Option<Transform>], other: &[(usize, Vec<Instead>)], join: bool) -> Do<()> {
        if what.is_empty() && bodies.is_empty() { return no(say!("Pick what to repeat first")); }
        let which = self.named(bodies)?;
        let mut from = 0;
        for id in what {
            let Some(tools) = self.tools.get(id).cloned().filter(|t| !t.is_empty()) else { return no(match self.part.step(*id) { Some(s) => say!("{} cannot be repeated on its own, only shapes and holes can", &s.name), None => say!("This step cannot be repeated on its own, only shapes and holes can") }) };
            // In the order they were made, the same kind together.
            let mut own = vec![];
            for (i, o) in other {
                let sketches = self.part.step(*id).map(|s| s.uses()).unwrap_or_default();
                let mine: Vec<&Instead> = o.iter().filter(|q| q.of == *id || sketches.contains(&q.of)).collect();
                if mine.is_empty() { continue; }
                let (tools, knows) = self.instead(*id, &mine).map_err(|e| match e { Stop::Fault(f) => Fault { why: say!("One copy has a size that does not work: {}", f.why), fixes: vec![], ..*f }.into(), e => e })?;
                own.push((*i, tools, knows));
            }
            let made = |g: &[Tool]| -> Vec<Made> { g.iter().map(|t| Made { body: t.body.clone(), key: t.key }).collect() };
            for (k, group) in tools.chunk_by(|a, b| a.how == b.how).enumerate() {
                let of = made(group);
                let special = own.iter().map(|(i, t, knows)| (*i, Special { of: t.chunk_by(|a, b| a.how == b.how).nth(k).map(made).unwrap_or_default(), knows: knows.clone() })).collect();
                let all = self.copies_but(s.id, &of, places, &mut from, &special)?.into_iter().flatten().collect();
                self.blend(s, all, &group[0].how)?;
            }
        }
        for i in which {
            let of = Made { body: self.bodies[i].body.clone(), key: self.bodies[i].key };
            let all: Vec<Made> = self.copies_but(s.id, std::slice::from_ref(&of), places, &mut from, &HashMap::new())?.into_iter().flatten().collect();
            // surfaces stay side by side
            if join && !of.body.sheet {
                let f = self.eng.own(s.id, 0);
                let key = all.iter().fold(Mix::new("grow").key(of.key), |m, t| m.key(t.key)).int(f).done();
                let out = self.op(key, f, |cx| Occt.boolean(cx, BoolOp::Union, &[&of.body], &all.iter().map(|m| &m.body).collect::<Vec<_>>()))?;
                self.settle(s.id, vec![(i, out)], vec![])?;
            } else { self.settle(s.id, vec![], all)?; }
        }
        Ok(())
    }
    fn pattern(&mut self, s: &Step, p: &Pattern) -> Do<()> {
        let all = self.places(s, &p.how)?;
        if let Array::Ring(r) = &p.how { let (n, turn) = (all.len() + 1, self.num(&r.turn)?); self.did.gap = if turn.abs() > 360.0 - 1e-6 { 360f64.copysign(turn) / n as f64 } else { turn / (n - 1) as f64 }; }
        // each copy with what is said about it alone
        let (mut places, mut own) = (vec![], vec![]);
        let mut middle = None::<Aabb3>;
        for b in p.what.iter().filter_map(|id| self.tools.get(id)).flatten().map(|t| &t.body).chain(self.bodies.iter().filter(|b| p.bodies.contains(&b.id)).map(|b| &b.body)) { let b = Self::bounds(b)?; middle = Some(middle.map_or(b, |m| m.union(b))); }
        // a hole is seen where it begins, not in the middle of the part
        let mouths: Vec<Vec3> = p.what.iter().filter_map(|id| self.mouths.get(id).copied()).collect();
        let middle = if p.bodies.is_empty() && !mouths.is_empty() && mouths.len() == p.what.len() { mouths.iter().fold(Vec3::ZERO, |a, q| a + *q) * (1.0 / mouths.len() as f64) } else { middle.map_or(Vec3::ZERO, |b| b.center()) };
        self.did.places.push(((0, 0), middle, true));
        for (i, (at, t)) in all.into_iter().enumerate() {
            let o = p.other.iter().find(|o| o.at == at);
            let t = match o { Some(o) => t.then(&Transform::translation(Vec3::new(self.num(&o.x)?, self.num(&o.y)?, self.num(&o.z)?))), None => t };
            let there = !p.skip.contains(&at);
            self.did.places.push((at, t.point(middle), there));
            if let Some(o) = o && !o.own.is_empty() && there { own.push((i, o.own.clone())); }
            places.push(there.then_some(t));
        }
        if places.iter().all(Option::is_none) { self.remark(Fault::new(say!("All copies are left out"))); }
        self.did.axes = match &p.how { Array::Ring(r) => vec![self.axis(&r.axis, Vec3::ZERO)?], Array::Grid(g) => vec![self.axis(&g.a, Vec3::ZERO)?, self.axis(&g.b, Vec3::ZERO)?] };
        self.repeat(s, &p.what, &p.bodies, &places, &own, false)
    }
    fn mirror(&mut self, s: &Step, m: &Mirror) -> Do<()> {
        let f = self.frame(&m.about)?;
        self.did.frame = Some(f);
        let t = Transform::mirror(f.origin(), f.z()).ok_or_else(|| Fault::new(say!("There is no plane to mirror at")))?;
        self.repeat(s, &m.what, &m.bodies, &[Some(t)], &[], m.join)
    }

    // ---- whole bodies ----
    fn combine(&mut self, s: &Step, c: &Combine) -> Do<()> {
        let (to, with) = (self.named(&c.to)?, self.named(&c.with)?);
        let with: Vec<usize> = with.into_iter().filter(|i| !to.contains(i)).collect();
        if to.is_empty() || with.is_empty() { return no(say!("It needs two bodies")); }
        let f = self.eng.own(s.id, 0);
        let op = match c.result { Blend::Cut => BoolOp::Difference, Blend::Common => BoolOp::Intersection, _ => BoolOp::Union };
        if to.iter().chain(&with).any(|i| self.bodies[*i].body.sheet && self.bodies[*i].body.mesh().is_some()) { return no(say!("The mesh has holes, so it has no inside. Use Repair mesh first")); }
        if op == BoolOp::Union && to.iter().chain(&with).any(|i| self.bodies[*i].body.sheet) { return no(if to.iter().chain(&with).all(|i| self.bodies[*i].body.sheet) { say!("Surfaces are not combined but sewn: use Sew") } else { say!("A surface cannot be joined to a solid. Give it a thickness first") }); }
        let key = to.iter().chain(&with).fold(Mix::new("combine").text(match op { BoolOp::Union => "join", BoolOp::Difference => "cut", BoolOp::Intersection => "common" }).int(number(to.len())).int(f), |m, i| m.key(self.bodies[*i].key)).done();
        let (a, b): (Vec<&Body>, Vec<&Body>) = (to.iter().map(|i| &self.bodies[*i].body).collect(), with.iter().map(|i| &self.bodies[*i].body).collect());
        let out = self.op(key, f, |cx| Occt.boolean(cx, op, &a, &b))?;
        if out.is_empty() { return no(say!("Nothing would be left")); }
        let mut change = vec![(to[0], out)];
        change.extend(to[1..].iter().map(|i| (*i, vec![])));
        if !c.keep { change.extend(with.iter().map(|i| (*i, vec![]))); }
        self.settle(s.id, change, vec![])
    }

    fn split(&mut self, s: &Step, q: &Split) -> Do<()> {
        let mut which: Vec<usize> = if q.bodies.is_empty() { (0..self.bodies.len()).collect() } else { self.named(&q.bodies)? };
        if which.is_empty() { return no(say!("There is nothing solid yet")); }
        if q.of != 0 {
            let (wall, frame, span, shape) = self.blade(s, q.of, &which)?;
            (self.did.frame, self.did.span, self.did.shapes) = (Some(frame), Some(span), vec![shape]);
            return self.cleave(s, q, which, wall).map_err(|e| match e { Stop::Fault(f) if f.why.contains("does not go through") => no::<()>(say!("The lines do not go through the part")).unwrap_err(), e => e });
        }
        if let Some(b) = &q.with {
            let [o] = self.sheets(&[*b], say!("Pick a surface or a plane to split with, or subtract it with Combine"))?[..] else { return no(say!("The surface to split with is gone")) };
            which.retain(|i| *i != o);
            if which.is_empty() { return no(say!("There is nothing else that it could split")); }
            let all = (0..self.bodies[o].faces.len()).collect();
            self.did.sides = vec![(self.bodies[o].id, (0..self.bodies[o].faces.len()).collect())];
            return self.cleave(s, q, which, (self.bodies[o].body.clone(), self.bodies[o].key, all));
        }
        // a curved face cuts with its own shape, a flat one with its whole plane
        if let On::Face(f) = &q.by && let (o, i) = self.face(f)? && !matches!(lies(&self.bodies[o].body)?[i].sits, Sits::Plane { .. }) {
            if q.bodies.is_empty() { which.retain(|i| *i != o); }
            if which.is_empty() || which.contains(&o) { return no(say!("A curved face cannot split its own body. Pick the other bodies, or copy it with Surface first")); }
            self.did.sides = vec![(self.bodies[o].id, vec![i])];
            return self.cleave(s, q, which, (self.bodies[o].body.clone(), self.bodies[o].key, vec![i]));
        }
        let by = self.frame(&q.by)?;
        self.did.frame = Some(by);
        let f = self.eng.own(s.id, 0);
        self.know(f, Knows::Slice { n: by.z() });
        let all = which.par_iter().map(|i| {
            let b = &self.bodies[*i];
            if b.body.mesh().is_some() {
                let half = |k: usize, n: &str| self.op(Mix::new(n).key(b.key).frame(&by).int(f).done(), f, |cx| Ok(Occt.split(cx, &b.body, &By::Plane(by))?[k].clone()));
                let (up, down) = rayon::join(|| half(1, "net above"), || half(0, "net below"));
                return Ok((*i, up?, down?));
            }
            let q = Self::bounds(&b.body)?;
            // A block that covers everything on the upper side.
            let l = ((q.size().norm() + q.center().dist(by.origin())) * 1.2 / 10.0).ceil() * 10.0 + 10.0;
            let block = self.one(Mix::new("side").frame(&by).num(l).int(f).done(), f, |cx| Occt.cuboid(cx, &by.with_origin(by.origin() - by.x() * l - by.y() * l), Vec3::new(2.0 * l, 2.0 * l, 2.0 * l)))?;
            let half = |op: BoolOp, n: &str| self.op(Mix::new(n).key(b.key).key(block.key).int(f).done(), f, |cx| Occt.boolean(cx, op, &[&b.body], &[&block.body]));
            let (up, down) = rayon::join(|| half(BoolOp::Intersection, "above"), || half(BoolOp::Difference, "below"));
            Ok((*i, up?, down?))
        }).collect::<Do<Vec<_>>>()?;
        if all.iter().all(|a| a.1.is_empty() || a.2.is_empty()) { return no(say!("The plane does not meet the part")); }
        self.halves(s, q, all)
    }

    /// Cuts these bodies with faces of another one, which stays.
    fn cleave(&mut self, s: &Step, q: &Split, which: Vec<usize>, (tool, key, faces): (Body, Key, Vec<usize>)) -> Do<()> {
        // both sides of a cut have the same shape in the same place, so each gets names of its own
        let (f, g) = (self.eng.own(s.id, 0), self.eng.own(s.id, 1));
        let all = which.par_iter().map(|i| {
            let b = &self.bodies[*i];
            let key = faces.iter().fold(Mix::new("cleave").key(b.key).key(key).int(f).int(g), |m, i| m.int(number(*i)));
            // worked out once for both sides
            let both = std::sync::OnceLock::new();
            let side = |front: bool| self.op(key.clone().int(u32::from(front)).done(), f, |cx| {
                let [back, before] = both.get_or_init(|| Occt.split(cx, &b.body, &By::Faces(&tool, &faces))).as_ref().map_err(Clone::clone)?;
                if !front { return Ok(back.clone()); }
                before.iter().map(|b| Occt.transform(cx, b, &Transform::IDENTITY, &features(b).into_iter().map(|x| (x, if x == f { g } else { x })).collect::<Vec<_>>())).collect()
            });
            Ok((*i, side(true)?, side(false)?))
        }).collect::<Do<Vec<_>>>().map_err(|e| match e { Stop::Fault(f) if f.why.contains("ends inside") => Stop::Fault(Box::new(Fault { why: f.why.clone().sentence().then(say!("Make it larger with Extend"), " "), ..*f })), e => e })?;
        if all.iter().all(|a| a.1.is_empty() || a.2.is_empty()) { return no(say!("The surface does not go through the part")); }
        for (f, side) in [(f, 2), (g, 1)] {
            let mut v = vec![];
            for a in &all { for m in if side == 1 { &a.1 } else { &a.2 } { v.extend(lies(&m.body)?.iter().filter(|l| l.from.first() == Some(&f)).map(|l| (l.sits, crate::knows::middle(l)))); } }
            self.know(f, Knows::Pieces(Arc::new(Pieces::new(v))));
        }
        let front: Vec<Key> = all.iter().flat_map(|a| a.1.iter().map(|m| m.key)).collect();
        let whole: Vec<Name> = all.iter().filter(|a| a.2.is_empty()).map(|a| self.bodies[a.0].id).collect();
        self.halves(s, q, all)?;
        self.did.before = self.bodies.iter().filter(|b| front.contains(&b.key) || whole.contains(&b.id)).map(|b| b.id).collect();
        Ok(())
    }
    /// Keeps both parts of each body or one of them: first those before the cut, then those behind it.
    fn halves(&mut self, s: &Step, q: &Split, all: Vec<(usize, Vec<Made>, Vec<Made>)>) -> Do<()> {
        let change = all.into_iter().filter(|a| q.one || !a.1.is_empty() && !a.2.is_empty()).map(|(i, up, down)| (i, if q.one { if q.flip { down } else { up } } else { up.into_iter().chain(down).collect() })).collect();
        self.settle(s.id, change, vec![])
    }

    fn shift(&mut self, s: &Step, m: &Move) -> Do<()> {
        let which = self.named(&m.bodies)?;
        if which.is_empty() { return no(say!("Pick a body first")); }
        let turn = self.num(&m.turn)?;
        let (o, d) = self.axis(&m.axis, Vec3::ZERO)?;
        self.did.axes = vec![(o, d)];
        let k = if m.each { Vec3::new(self.num(&m.sx)?, self.num(&m.sy)?, self.num(&m.sz)?) } else { let k = self.num(&m.size)?; Vec3::new(k, k, k) } / 100.0;
        if k.x.min(k.y).min(k.z) <= 0.0 { return no(say!("The size has to be more than 0 percent")); }
        // Together they have one middle, so that they still fit each other afterwards.
        let middle = if (k - Vec3::new(1.0, 1.0, 1.0)).norm() < 1e-12 { None } else { Some(middle(which.iter().map(|i| &self.bodies[*i].body))?) };
        self.did.middle = middle;
        let even = (k.x - k.y).abs().max((k.x - k.z).abs()) < 1e-12;
        let grow = middle.filter(|_| even).and_then(|c| Transform::scaling(c, k.x)).unwrap_or(Transform::IDENTITY);
        let press = middle.filter(|_| !even);
        let t = if turn.abs() > 1e-9 { grow.then(&Transform::rotation(o, d, turn.to_radians()).unwrap_or(Transform::IDENTITY)) } else { grow };
        let t = t.then(&Transform::translation(Vec3::new(self.num(&m.x)?, self.num(&m.y)?, self.num(&m.z)?)));
        if t == Transform::IDENTITY && press.is_none() && !m.copy { return Ok(()); }
        let mut from = 0;
        let (mut change, mut new) = (vec![], vec![]);
        let kept = press.map(|_| self.knows.clone());
        let sheets: Vec<Name> = which.iter().map(|i| self.bodies[*i].id).collect();
        for i in which {
            let mut of = Made { body: self.bodies[i].body.clone(), key: self.bodies[i].key };
            if let (Some(c), Some(was)) = (press, &kept) {
                let f = features(&of.body);
                of = self.one(Mix::new("press").key(of.key).vec(c).vec(k).done(), self.eng.own(s.id, 0), |cx| Occt.scale(cx, &of.body, c, k))?;
                for f in f { if let Some(q) = was.get(&f) { self.know(f, Knows::Pressed { of: q.clone(), at: c, k }); } }
            }
            if m.copy { new.extend(self.copies(s.id, &[of], &[t], &mut from)?.into_iter().flatten()); continue; }
            // Its faces are still called after the steps that made them.
            let map: Vec<(u32, u32)> = features(&of.body).into_iter().map(|f| (f, self.eng.moved(s.id, f))).collect();
            for (a, b) in &map { if let Some(k) = self.knows.get(a).cloned() { self.know(*b, Knows::Copy { of: k, back: t.inverse() }); } }
            change.push((i, vec![self.moved(&of, &t, &map)?]));
        }
        // the others, and the originals of copies, are as they were
        if let Some(was) = kept { for (f, q) in was { self.knows.insert(f, q); } }
        self.settle(s.id, change, new)?;
        if !m.copy { for id in &sheets { if let Some(b) = self.bars.get(id) { match b.moved(&t).filter(|_| press.is_none()) { Some(b) => { self.bars.insert(*id, Arc::new(b)); } None => { self.bars.remove(id); } } } } }
        // in a sheet everything that is a length goes along, and with another size in each direction what lies across it says how much
        for b in self.bodies.iter().filter(|b| if m.copy { b.id.step == s.id } else { sheets.contains(&b.id) }) {
            let Some(q) = self.metals.get_mut(&b.id) else { continue };
            let k = if even { k.x } else { crate::metal::Metal::guess(&b.body).map_or(1.0, |t| t / q.t) };
            for v in [&mut q.t, &mut q.r, &mut q.slot, &mut q.gap] { *v *= k; }
            q.chart = crate::metal::Metal::chart_of(self.part, b.id, q.t);
        }
        Ok(())
    }

    fn file(&mut self, s: &Step, q: &File) -> Do<()> {
        let f = self.eng.own(s.id, 0);
        let key = file_key(self.eng, s.id, &q.data);
        if self.only_kept && !self.eng.store.has(key) { return Err(Stop::New); }
        let got = self.eng.store.made(key, || {
            let cx = Ctx::new(f, self.how.cancel.clone()).briefly(self.how.brief);
            if q.is_mesh() { let bodies = meshes::read(&cx, &q.data)?; let nos = (0..bodies.len()).map(number).collect(); return Ok(Got { bodies, remarks: vec![], nos: Some(nos), off: None }); }
            // Surfaces without a volume are bodies too: they are seen and can be measured, but nothing is cut or joined with them.
            let all = kern_occt::file::read(&cx, q.data.as_bytes(), &Look { eng: self.eng, how: self.how, step: s.id, fine: OnceLock::new() })?;
            for (whole, says) in LOST {
                let n = all.lost.iter().filter(|l| l.faces.is_none() == whole).count();
                if n > 0 { cx.remark(ecad_say::plain!("{n} {says}"), "write the file again, as AP214 or AP242"); }
            }
            let (nos, bodies) = all.pieces.into_iter().map(|p| (number(p.nth), p.body)).unzip();
            Ok(Got { bodies, remarks: cx.remarks(), nos: Some(nos), off: None })
        }).map_err(|e| match Stop::from(e) { Stop::Fault(f) => Fault { why: say!("{} cannot be read: {}", q.name, f.why), ..*f }.into(), e => e })?;
        self.how.tell(0, 0);
        for (r, _) in &got.remarks { self.remark(Fault::new(LOST.iter().find_map(|l| Some((l.0, r.strip_suffix(l.1)?.trim().parse::<usize>().ok()?))).map_or_else(|| Said::known(sentence(r)), |(whole, n)| if whole { say!("{n} of the shapes in the STEP file cannot be read and is missing|{n} of the shapes in the STEP file cannot be read and are missing") } else { say!("{n} of the shapes in the STEP file is shown without some faces|{n} of the shapes in the STEP file are shown without some faces") }))); }
        let nos = got.nos.unwrap_or_default();
        let all: Vec<Made> = got.bodies.into_iter().zip(&nos).map(|(body, i)| Made { body, key: Mix::new("of").key(key).int(*i).done() }).collect();
        if all.is_empty() { return no(say!("There is no shape in {}", q.name)); }
        self.know_pieces(f, &all)?;
        self.tools.insert(s.id, all.iter().map(|t| Tool { body: t.body.clone(), key: t.key, how: Blend::New }).collect());
        // Each is called after its place in the file, also where one before it could not be read: its name and colour go by that.
        let new = all.into_par_iter().zip(&nos).map(|(m, i)| self.solid(Name { step: s.id, piece: *i }, m)).collect::<Do<Vec<Solid>>>()?;
        self.bodies.extend(new);
        Ok(())
    }
}

/// Meshes of a file step as an OBJ file.
pub(crate) fn mesh_text(data: &str) -> Option<String> { meshes::text(data) }
/// What a file that was read is found by.
pub(crate) fn file_key(eng: &Engine, step: u32, data: &Arc<String>) -> Key { Mix::new("file").key(eng.text(data)).int(eng.own(step, 0)).done() }

/// What a chamfer does on its other side: a size, or an angle to the first one. With `true` the first side is the other one.
#[derive(Clone, Copy)]
enum Second { Size(f64), Angle(f64, bool) }

/// Shows the bodies of a large file as soon as they are there. They are made ready for the stage right where they were read, so that
/// no core waits for the last one.
struct Look<'a> { eng: &'a Engine, how: &'a Order, step: u32, fine: OnceLock<Fine> }
impl kern_occt::file::Eyes for Look<'_> {
    fn heard(&self, done: usize, of: usize) { self.how.tell(done, of); }
    fn begins(&self, reach: Aabb3, faces: usize) {
        let Some(eyes) = self.how.eyes.as_ref().filter(|_| faces > MANY && !reach.is_empty()) else { return };
        let size = reach.size();
        if self.fine.set(self.eng.fine(size.x.max(size.y).max(size.z).max(1.0), faces)).is_ok() { eyes(Glimpse::All(reach)); }
    }
    fn ready(&self, body: &Body, places: &[(usize, Transform)]) {
        let (Some(eyes), Some(fine)) = (&self.how.eyes, self.fine.get()) else { return };
        if let Ok(seen) = self.eng.seen_of(body, *fine) { eyes(Glimpse::Body(seen, places.iter().map(|(nth, t)| (Name { step: self.step, piece: number(*nth) }, *t)).collect())); }
    }
}

/// Where a way begins or ends, and its direction there.
pub(crate) fn path_end(p: &Path, last: bool) -> (Vec3, Vec3) {
    let Some(s) = (if last { p.segs.last() } else { p.segs.first() }) else { return (Vec3::ZERO, Vec3::Z) };
    let dir = |a: Vec3, b: Vec3| (b - a).normalized().unwrap_or(Vec3::Z);
    match s {
        Seg3::Line { a, b } => (if last { *b } else { *a }, dir(*a, *b)),
        Seg3::Arc { a, mid, b } => {
            // The tangent stands on the line to the middle of the circle.
            let (u, v) = (*mid - *a, *b - *a);
            let n = u.cross(v);
            let c = *a + (v.cross(n) * u.norm2() + n.cross(u) * v.norm2()) / (-2.0 * n.norm2()).min(-1e-300) * -1.0;
            let p = if last { *b } else { *a };
            (p, n.cross(p - c).normalized().unwrap_or(Vec3::Z))
        }
        Seg3::Spline(p) | Seg3::Through(p) => if last { (p[p.len() - 1], dir(p[p.len() - 2], p[p.len() - 1])) } else { (p[0], dir(p[0], p[1])) },
        Seg3::Nurbs(c) => { let (a, b) = c.ends(); if last { (b, dir(c.reversed().ahead(), b)) } else { (a, dir(a, c.ahead())) } }
        Seg3::Helix { frame, r, pitch, turns, grow } => { let w = wound(*r, *pitch, *grow, if last { TAU * turns } else { 0.0 }); (frame.to_world(w[0]), frame.dir_to_world(w[1]).normalized().unwrap_or(Vec3::Z)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_knows_its_ends() {
        let r = std::f64::consts::FRAC_1_SQRT_2 * 10.0;
        let arc = Path { segs: vec![Seg3::Arc { a: Vec3::new(10.0, 0.0, 3.0), mid: Vec3::new(r, r, 3.0), b: Vec3::new(0.0, 10.0, 3.0) }] };
        assert!(path_end(&arc, false).1.dist(Vec3::Y) < 1e-9, "{:?}", path_end(&arc, false));
        assert!(path_end(&arc, true).1.dist(-Vec3::X) < 1e-9);
        assert_eq!(path_end(&arc, true).0, Vec3::new(0.0, 10.0, 3.0));
    }

    #[test]
    fn sizes_are_written_short() { assert_eq!((mm(5.0), mm(5.25)), ("5 mm".into(), "5.25 mm".into())); }
}

/// The thickest wire that stays clear of itself, a little thinner than it could just be, by what the kernel said about one of `d`.
fn thinner(why: &str, d: f64, path: &Path) -> Option<f64> {
    let after = |w: &str| why.split_once(w)?.1.split_whitespace().next()?.trim_end_matches([',', '.']).parse::<f64>().ok();
    let most = if let Some(have) = after("the shape is ") { d * after("the pitch is ").or_else(|| after("the turns are "))? / have }
        else if let (true, [Seg3::Helix { r, turns, grow, .. }]) = (why.contains("the axis of the helix"), &path.segs[..]) { 2.0 * r.min(r + grow * turns) }
        else { 2.0 * after("with radius ")? };
    let v = most * 0.95;
    let step = if v > 1.0 { 10.0 } else { 100.0 };
    Some((v * step + 1e-6).floor() / step).filter(|v| *v > 0.0 && *v < d)
}

/// The middle of the mass of all of them, for surfaces that of their area.
pub(crate) fn middle<'b>(all: impl Iterator<Item = &'b Body>) -> KResult<Vec3> {
    let (mut at, mut sum) = (Vec3::ZERO, 0.0);
    for b in all { let k = b.mass()?; let much = if k.volume > 0.0 { k.volume } else { k.area }; at = at + k.center * much; sum += much; }
    Ok(at / sum)
}
