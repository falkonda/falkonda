//! Exact solids. A file holds the solid as it is now and what changed with every step before it, so the shape after
//! any step can be brought back without building anything.
use crate::{Bad, Res, bad};
use cadmpeg_ir::CadIr;
use cadmpeg_ir::codec::write::{EncodeInput, Encoder};
use cadmpeg_ir::design::edit::ExtentIndex;
use cadmpeg_ir::design::evaluation::Evaluation;
use cadmpeg_ir::design::ids::FeatureId;
use cadmpeg_ir::design::refs::{Evaluated, Member, Position};
use cadmpeg_ir::design::scope::DesignScope;
use cadmpeg_ir::document::Topology;
use cadmpeg_ir::design::selection::{PathStep, StepRef};
use cadmpeg_ir::ids::{BodyId, OccurrenceId, ProductDefinitionId};
use cadmpeg_ir::products::{NestedOverride, Occurrence, ProductDefinition};
use cadmpeg_ir::topology::{Body as Told, BodyKind};
use cadmpeg_ir::transform::Transform;
use kern_math::Vec3;
use kern_occt::{Body, Occt};
use kern_script::{Kernel, kernel::Ctx};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::Mutex;

/// A solid of the file.
#[derive(Clone)]
pub struct Solid {
    pub id: BodyId,
    pub name: Option<String>,
    pub hidden: bool,
    pub body: Body,
}

/// What sets one shape apart from another: close to nothing that is built differently has all of these the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measure { pub volume: f64, pub area: f64, pub center: [f64; 3], pub low: [f64; 3], pub high: [f64; 3] }
impl Measure {
    pub fn of(b: &Body) -> Res<Self> {
        let (m, x) = (b.mass().map_err(|e| Bad(e.message))?, b.bounds().map_err(|e| Bad(e.message))?);
        let a = |p: kern_math::Vec3| [p.x, p.y, p.z];
        Ok(Self { volume: m.volume, area: m.area, center: a(m.center), low: a(x.min), high: a(x.max) })
    }
    /// The same shape, as well as two kernels agree about numbers.
    pub fn same(&self, o: &Self) -> bool {
        let size = (0..3).map(|i| self.high[i] - self.low[i]).fold(0.0, f64::max).max(1e-3);
        let near = |a: f64, b: f64, unit: f64| (a - b).abs() <= SAME * unit;
        // A long thin part has little volume: what counts is how far its surface could have moved.
        let skin = self.area.max(o.area);
        near(self.volume, o.volume, skin * size) && near(self.area, o.area, skin.max(size * size)) && (0..3).all(|i| near(self.center[i], o.center[i], 10.0 * size) && near(self.low[i], o.low[i], 10.0 * size) && near(self.high[i], o.high[i], 10.0 * size))
    }
}
const SAME: f64 = 1e-6;

/// Solids that were read before, so that a body that a step left alone is not read again.
#[derive(Default)]
pub struct Solids { known: Mutex<HashMap<BodyId, Vec<(Topology, Result<Body, String>)>>> }

/// A solid could not be read: which one, and why.
pub type Lost = (String, String);
/// Solids, what could not be read, and the number of surfaces.
pub type Shapes = (Vec<Solid>, Vec<Lost>, usize);

impl Solids {
    /// The solids among `bodies` of a state, and how many surfaces without a volume are among them. Wires that a program
    /// keeps for itself are left out.
    pub fn read(&self, of: &Topology, bodies: &[BodyId]) -> Shapes {
        let sheets = of.bodies.iter().filter(|b| bodies.contains(&b.id) && b.kind == BodyKind::Sheet).count();
        let wanted: Vec<&Told> = of.bodies.iter().filter(|b| bodies.contains(&b.id) && b.kind == BodyKind::Solid).collect();
        let index = match ExtentIndex::new(of) { Ok(i) => i, Err(e) => return (vec![], vec![("all".into(), e.to_string())], sheets) };
        let made: Vec<Result<Solid, Lost>> = wanted.par_iter().map(|t| {
            let name = || t.name.clone().unwrap_or_else(|| "a body".into());
            let body = index.records(std::slice::from_ref(&t.id)).map_err(|e| e.to_string()).and_then(|r| self.one(&t.id, r)).map_err(|e| (name(), e))?;
            Ok(Solid { id: t.id.clone(), name: t.name.clone(), hidden: t.visible == Some(false), body })
        }).collect();
        let (mut good, mut lost) = (vec![], vec![]);
        for m in made { match m { Ok(s) => good.push(s), Err(e) => lost.push(e) } }
        (good, lost, sheets)
    }
    fn one(&self, id: &BodyId, mut t: Topology) -> Result<Body, String> {
        // Names and colours do not change a shape.
        for b in &mut t.bodies { (b.name, b.color, b.visible) = (None, None, None); }
        for f in &mut t.faces { (f.name, f.color) = (None, None); }
        let lock = || self.known.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(b) = lock().get(id).and_then(|l| l.iter().find(|k| k.0 == t)).map(|k| k.1.clone()) { return b; }
        let made = solid(&t);
        lock().entry(id.clone()).or_default().push((t, made.clone()));
        made
    }
}

/// One body as a solid of the kernel.
fn solid(t: &Topology) -> Result<Body, String> {
    let text = step(t)?;
    let cx = Ctx::new(0, Default::default());
    let mut l = Occt.read(&cx, &text).map_err(|e| e.message)?;
    if l.len() != 1 { return Err(format!("it came out as {} bodies", l.len())); }
    let b = l.remove(0);
    let wrong = Occt.check(&b).map_err(|e| e.message)?;
    if wrong.is_empty() { Ok(b) } else { Err(wrong.join(", ")) }
}

/// The records of a state as a STEP file, exact in every number.
pub fn step(t: &Topology) -> Result<Vec<u8>, String> {
    let mut ir = CadIr::empty();
    ir.geometry = t.clone();
    crate::mend::seams(&mut ir.geometry);
    let mut out = vec![];
    cadmpeg_codec_step::StepCodec::default().plan(EncodeInput::new(&ir, None)).map_err(|e| e.to_string())?.write_to(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// All solids of a state as one STEP text, as a step of the part keeps them.
pub fn text(l: &[Solid]) -> Res<String> {
    let bodies: Vec<Body> = l.iter().map(|s| s.body.clone()).collect();
    let parts: Vec<kern_script::kernel::Part<Body>> = l.iter().zip(&bodies).map(|(s, b)| kern_script::kernel::Part { name: s.name.as_deref().unwrap_or("Body"), bodies: std::slice::from_ref(b) }).collect();
    let bytes = Occt.write(&Ctx::new(0, Default::default()), kern_script::kernel::Format::Step, &parts).map_err(|e| Bad(e.message))?;
    String::from_utf8(bytes).map_err(|_| bad("The solids could not be written as text."))
}

/// What a design was after each of its steps.
pub struct Past<'a> { ir: &'a CadIr, scope: &'a DesignScope, solids: &'a Solids, after: HashMap<FeatureId, &'a Evaluation>, last: Option<FeatureId> }

impl<'a> Past<'a> {
    pub fn new(ir: &'a CadIr, scope: &'a DesignScope, solids: &'a Solids) -> Self {
        let mut after = HashMap::new();
        for e in ir.design.evaluations.iter().filter(|e| e.scope == scope.definition && e.content.is_some()) {
            if let Evaluated::State(Position::After(Member::Feature(f))) = &e.of { after.insert(f.clone(), e); }
        }
        let last = scope.current.iter().find_map(|c| if let Position::After(Member::Feature(f)) = &c.at { Some(f.clone()) } else { None });
        Self { ir, scope, solids, after, last }
    }
    /// The solids as they are now. `false` if the file does not say which they are; then these are all it has.
    pub fn now(&self) -> Shapes {
        let all: Vec<BodyId> = match self.scope.current.last() { Some(c) => c.bodies.clone(), None => self.ir.geometry.bodies.iter().map(|b| b.id.clone()).collect() };
        self.solids.read(&self.ir.geometry, &all)
    }
    /// The solids right after a step. `None` when the file does not keep them.
    pub fn after(&self, f: &FeatureId) -> Option<Shapes> {
        if self.last.as_ref() == Some(f) { return Some(self.now()); }
        let e = self.after.get(f)?;
        let s = self.ir.resolved_evaluation_state(&e.id, &cadmpeg_core::decode::ResourceLimits::desktop()).ok()?;
        let t = s.records();
        let all: Vec<BodyId> = t.bodies.iter().map(|b| b.id.clone()).collect();
        Some(self.solids.read(t, &all))
    }
}

/// One copy of a component.
#[derive(Clone, Debug)]
pub struct Stand { pub of: ProductDefinitionId, pub at: Transform, /** The names of what it stands in, itself last. */ pub path: Vec<String>, pub hidden: bool }

/// Every place where a component stands, looking down from `top`. The first is `top` itself.
pub fn stands(ir: &CadIr, top: &ProductDefinitionId) -> Vec<Stand> {
    /// Something that a component changes about one of the copies inside it: the way that is left to it.
    type Change<'a> = (&'a [PathStep], &'a NestedOverride);
    struct Walk<'a> { defs: HashMap<&'a ProductDefinitionId, &'a ProductDefinition>, copies: HashMap<&'a OccurrenceId, &'a Occurrence>, path: Vec<String>, out: Vec<Stand> }
    fn go<'a>(w: &mut Walk<'a>, at: &ProductDefinitionId, here: Transform, hidden: bool, changes: &[Change<'a>]) {
        if w.path.len() > 64 || w.out.len() > 100_000 { return; }
        let Some(d) = w.defs.get(at).copied() else { return };
        w.out.push(Stand { of: d.id.clone(), at: here, path: w.path.clone(), hidden });
        for id in &d.occurrences {
            let Some(o) = w.copies.get(id).copied() else { continue };
            // What stands further out is asked first, and wins.
            let mine: Vec<Change<'a>> = changes.iter().filter(|c| matches!(c.0.first(), Some(PathStep { occurrence: StepRef::Occurrence(i), .. }) if i == id)).map(|c| (&c.0[1..], c.1)).collect();
            let (now, mut later): (Vec<_>, Vec<_>) = mine.into_iter().partition(|c| c.0.is_empty());
            later.extend(o.overrides.iter().map(|c| (&c.path.0[..], c)));
            if now.iter().find_map(|c| c.1.suppressed).or(o.suppressed) == Some(true) { continue; }
            let there = now.iter().find_map(|c| c.1.transform).or(o.transform).map_or(Some(here), |t| here.compose(t).ok());
            let Some(there) = there else { continue };
            let shown = now.iter().find_map(|c| c.1.visible).or(o.visible);
            let name = |d: &ProductDefinition| d.label.clone().or_else(|| d.source_name.clone());
            w.path.push(o.name.clone().or_else(|| w.defs.get(&o.prototype).and_then(|d| name(d))).unwrap_or_else(|| "Component".into()));
            go(w, &o.prototype, there, hidden || shown == Some(false), &later);
            w.path.pop();
        }
    }
    let mut w = Walk { defs: ir.model.product_definitions.iter().map(|d| (&d.id, d)).collect(), copies: ir.model.occurrences.iter().map(|o| (&o.id, o)).collect(), path: vec![], out: vec![] };
    go(&mut w, top, Transform::identity(), false, &[]);
    w.out
}

/// Every place where the bodies of a component stand, looking down from `top`.
pub fn places(ir: &CadIr, top: &ProductDefinitionId) -> Vec<(BodyId, Transform, Vec<String>, bool)> {
    let of: HashMap<_, _> = ir.model.product_definitions.iter().map(|d| (&d.id, &d.bodies)).collect();
    stands(ir, top).into_iter().flat_map(|s| of.get(&s.of).into_iter().flat_map(|l| l.iter()).map(move |b| (b.clone(), s.at, s.path.clone(), s.hidden)).collect::<Vec<_>>()).collect()
}

/// A placement as the kernel wants it.
pub fn rigid(t: &Transform) -> Option<kern_math::Transform> {
    if !t.is_proper_rigid() { return None; }
    let (turn, shift) = turned(t)?;
    let m = match turn { Some((d, w)) => kern_math::Transform::rotation(Vec3::ZERO, d, w)?, None => kern_math::Transform::IDENTITY };
    Some(m.then(&kern_math::Transform::translation(shift)))
}
/// A placement as a turn around a line through the middle, and a shift after it.
pub fn turned(t: &Transform) -> Option<(Option<(Vec3, f64)>, Vec3)> {
    let r = t.affine_rows();
    let shift = Vec3::new(r[0][3], r[1][3], r[2][3]);
    let v = Vec3::new(r[2][1] - r[1][2], r[0][2] - r[2][0], r[1][0] - r[0][1]);
    let cos = ((r[0][0] + r[1][1] + r[2][2] - 1.0) / 2.0).clamp(-1.0, 1.0);
    let angle = (v.norm() / 2.0).atan2(cos);
    if angle.abs() < 1e-12 { return Some((None, shift)); }
    // Half a turn has no direction in the differences; the sums have it.
    let d = v.normalized().filter(|_| v.norm() > 1e-6).or_else(|| (0..3).map(|c| Vec3::new(r[0][c] + f64::from(c == 0), r[1][c] + f64::from(c == 1), r[2][c] + f64::from(c == 2))).max_by(|a, b| a.norm().total_cmp(&b.norm())).and_then(|v| v.normalized()))?;
    Some((Some((d, angle)), shift))
}
/// A body where a component stands. `None` if the place is not a plain move.
pub fn placed(b: &Body, at: &Transform) -> Option<Body> {
    if *at == Transform::identity() { return Some(b.clone()); }
    let names = Occt.faces(b).map(|f| { let mut l: Vec<_> = f.iter().map(|f| (f.origin.feature, f.origin.feature)).collect(); l.sort_unstable(); l.dedup(); l }).unwrap_or_default();
    Occt.transform(&Ctx::new(0, Default::default()), b, &rigid(at)?, &names).ok()
}
