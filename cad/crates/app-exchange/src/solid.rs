//! Exact solids. A file holds the solid as it is now and what changed with every step before it, so the shape after
//! any step can be brought back without building anything.
use ecad_say::{Said, code, plain, say, word};
use crate::{Bad, Res, bad};
use cadmpeg_ir::CadIr;
use cadmpeg_ir::codec::write::{EncodeInput, Encoder};
use cadmpeg_ir::queries::ExtentIndex;
use cadmpeg_ir::design::evaluation::Evaluation;
use cadmpeg_ir::design::ids::FeatureId;
use cadmpeg_ir::design::refs::{Evaluated, Member, Position};
use cadmpeg_ir::design::scope::DesignScope;
use cadmpeg_ir::brep::Topology;
use cadmpeg_ir::design::selection::{PathStep, StepRef};
use cadmpeg_ir::ids::{BodyId, OccurrenceId, ProductDefinitionId, RegionId};
use cadmpeg_ir::design::nested_override::NestedOverride;
use cadmpeg_ir::products::{Occurrence, ProductDefinition};
use cadmpeg_ir::topology::{Body as Told, BodyKind};
use cadmpeg_ir::transform::Transform;
use kern_math::Vec3;
use kern_occt::{Body, Occt};
use kern_script::{Kernel, kernel::{Ctx, FaceKind}};
use occt_shapefix::ShapeFixShape;
use std::collections::{HashMap, HashSet};
use std::panic::AssertUnwindSafe;
use crate::objects::Objects;
use std::sync::{Arc, Mutex, OnceLock};

/// A solid of the file.
#[derive(Clone)]
pub struct Solid {
    pub id: BodyId,
    pub name: Option<String>,
    pub hidden: bool,
    pub body: Body,
    /// As it lies in the file, if a component stands elsewhere with it.
    pub lay: Option<Body>,
    /// Which part of the body it is, if that came out as several solids.
    pub piece: Option<RegionId>,
}

/// What sets one shape apart from another: close to nothing that is built differently has all of these the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measure { pub volume: f64, pub area: f64, pub center: [f64; 3], pub low: [f64; 3], pub high: [f64; 3], /** How far its edges may lie beside its faces, where that is more than usual. */ pub loose: f64, /** Whether it has free-form faces. How far these reach is only known roughly. */ pub free: bool, /** Whether these stand for what winds around an axis, which no such face can be exactly. */ pub wavy: bool }
impl Measure {
    pub fn of(b: &Body) -> Res<Self> {
        let (m, x) = (b.mass().map_err(|e| Bad(e.message))?, b.bounds().map_err(|e| Bad(e.message))?);
        let a = |p: kern_math::Vec3| [p.x, p.y, p.z];
        Ok(Self { volume: m.volume, area: m.area, center: a(m.center), low: a(x.min), high: a(x.max), loose: loose(b), free: b.faces().is_ok_and(|f| f.iter().any(|f| matches!(f.kind, FaceKind::Other))), wavy: false })
    }
    /// How much volume a wrong place of its surface could make.
    pub fn room(&self) -> f64 { self.area.max(1e-6) * (0..3).map(|i| self.high[i] - self.low[i]).fold(1e-3, f64::max) }
    /// The same shape, as well as two kernels agree about numbers.
    pub fn same(&self, o: &Self) -> bool {
        let size = (0..3).map(|i| self.high[i] - self.low[i]).fold(0.0, f64::max).max(1e-3);
        // In a coarse file nothing is known better than its edges are.
        let loose = self.loose.max(o.loose);
        let near = |a: f64, b: f64, unit: f64, loosely: f64| (a - b).abs() <= SAME * unit + 2.0 * loose * loosely;
        // A long thin part has little volume: what counts is how far its surface could have moved.
        let skin = self.area.max(o.area);
        let spot = |a: f64, b: f64| near(a, b, 10.0 * size, 1.0);
        let end = |a: f64, b: f64| spot(a, b) || self.free && o.free && (a - b).abs() <= 0.05 * size;
        // The faces of a spring in the file have small waves, and these count as area.
        let wavy = if self.free && o.free && (self.wavy || o.wavy) { 10.0 } else { 1.0 };
        near(self.volume, o.volume, skin * size, skin) && near(self.area, o.area, wavy * skin.max(size * size), skin.max(size * size) / size) && (0..3).all(|i| spot(self.center[i], o.center[i]) && end(self.low[i], o.low[i]) && end(self.high[i], o.high[i]))
    }
}
const SAME: f64 = 1e-6;
fn loose(b: &Body) -> f64 { let t = b.parts.edges.iter().map(|e| occt_topo::brep::tool::tolerance_edge(&e.edge)).fold(0.0, f64::max); if t > 1e-5 { t.min(1e-2) } else { 0.0 } }

/// Solids that were read before, so that a body that a step left alone is not read again.
#[derive(Default)]
pub struct Solids { known: Mutex<HashMap<BodyId, Vec<(Topology, Result<Body, String>)>>>, flawed: Mutex<HashSet<BodyId>>, meshes: OnceLock<Vec<crate::mesh::Body>> }

/// A solid could not be read: which one, and why.
pub type Lost = (String, String);
/// Solids, what could not be read, and the number of surfaces.
pub type Shapes = (Vec<Solid>, Vec<Lost>, usize);

impl Solids {
    /// The solids among `bodies` of a state, and how many surfaces without a volume are among them. Wires that a program
    /// keeps for itself are left out.
    pub fn read(&self, of: &Topology, bodies: &[BodyId]) -> Shapes {
        let sheets = of.bodies.iter().filter(|b| bodies.contains(&b.id) && b.kind == BodyKind::Sheet).count();
        let wanted: Vec<&Told> = of.bodies.iter().filter(|b| bodies.contains(&b.id) && matches!(b.kind, BodyKind::Solid | BodyKind::General)).collect();
        let index = match ExtentIndex::new(of) { Ok(i) => i, Err(e) => return (vec![], vec![("all".into(), e.to_string())], sheets) };
        let made: Vec<Result<Vec<Solid>, Lost>> = each(&wanted, |t| {
            let name = || t.name.clone().unwrap_or_else(|| word!("a body").into());
            let mine = |body, piece| Solid { id: t.id.clone(), name: t.name.clone(), hidden: t.visible == Some(false), body, lay: None, piece };
            let own = index.records(std::slice::from_ref(&t.id)).map_err(|e| (name(), e.to_string()))?;
            // (a shape of nothing but wires is no solid, whatever it is called)
            if own.faces.is_empty() { return Ok(vec![]); }
            let many = if own.regions.len() > 1 { lumps(&own) } else { vec![] };
            match self.one(&t.id, own) {
                Ok(b) => Ok(vec![mine(b, None)]),
                // Pieces that lie apart can be one body in a file. Here each is a solid of its own.
                Err(e) if many.is_empty() || !e.starts_with(SEVERAL) => Err((name(), e)),
                Err(_) => many.into_iter().map(|(id, r, t)| self.one(&id, t).map(|b| mine(b, Some(r))).map_err(|e| (name(), e))).collect(),
            }
        });
        let (mut good, mut lost) = (vec![], vec![]);
        for m in made { match m { Ok(s) => good.extend(s), Err(e) => lost.push(e) } }
        (good, lost, sheets)
    }
    /// Those that are only a skin as one STEP text with their number: surfaces, and solids that `there` lacks since they could not be closed.
    /// `at` says where components stand with theirs.
    pub fn skins(of: &Topology, bodies: &[BodyId], there: &[Solid], at: &HashMap<BodyId, Transform>) -> Option<(String, usize)> {
        let l: Vec<BodyId> = of.bodies.iter().filter(|b| bodies.contains(&b.id) && b.visible != Some(false) && matches!(b.kind, BodyKind::Solid | BodyKind::General | BodyKind::Sheet) && !there.iter().any(|s| s.id == b.id)).map(|b| b.id.clone()).collect();
        if l.is_empty() { return None; }
        let index = ExtentIndex::new(of).ok()?;
        let mut whole = index.records(&l).ok()?;
        for b in &mut whole.bodies { if let Some(m) = at.get(&b.id) { b.transform = Some(match b.transform { Some(t) => m.compose(t).ok()?, None => *m }); } }
        let whole = step(&whole).ok()?;
        Some((String::from_utf8(whole).ok()?, l.len()))
    }
    fn one(&self, id: &BodyId, mut t: Topology) -> Result<Body, String> {
        // Names and colours do not change a shape.
        for b in &mut t.bodies { (b.name, b.color, b.visible) = (None, None, None); }
        for f in &mut t.faces { (f.name, f.color) = (None, None); }
        let lock = || self.known.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(b) = lock().get(id).and_then(|l| l.iter().find(|k| k.0 == t)).map(|k| k.1.clone()) { return b; }
        let made = solid(&t).map(|(b, fine)| { if !fine { self.flawed.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(id.clone()); } b });
        lock().entry(id.clone()).or_default().push((t, made.clone()));
        made
    }
    /// What is to be said about solids that have small flaws, if some of these do.
    pub fn flaws(&self, l: &[Solid]) -> Option<String> {
        let f = self.flawed.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match l.iter().filter(|s| f.contains(&s.id)).count() { 0 => None, 1 => Some(word!("A solid has small flaws in the file, at the edges of its faces. It is shown as it is, but later steps can fail there.").into()), n => Some(String::from(say!("{n} solids have small flaws in the file, at the edges of their faces. They are shown as they are, but later steps can fail there."))) }
    }
}

/// Does something with all of them at the same time, on threads of its own. The writer of STEP waits on the shared threads, and while one
/// of these waits it would begin with the next body: with hundreds of them one lay on top of the other until the stack was full.
fn each<T: Sync, R: Send>(l: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let many = std::thread::available_parallelism().map_or(1, usize::from).min(l.len());
    if many < 2 { return l.iter().map(f).collect(); }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let (f, next) = (&f, &next);
    let mut all: Vec<(usize, R)> = std::thread::scope(|s| {
        let hands: Vec<_> = (0..many).map(|_| std::thread::Builder::new().stack_size(16 << 20).spawn_scoped(s, move || {
            let mut own = vec![];
            while let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed) && let Some(x) = l.get(i) { own.push((i, f(x))); }
            own
        }).expect("a thread")).collect();
        hands.into_iter().flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    all.sort_by_key(|x| x.0);
    all.into_iter().map(|x| x.1).collect()
}

const SEVERAL: &str = code("it came out as");
/// Every piece of a body as a body by itself.
fn lumps(t: &Topology) -> Vec<(BodyId, RegionId, Topology)> {
    let Some(old) = t.bodies.first().cloned() else { return vec![] };
    let mut all = t.clone();
    let mut ids = vec![];
    all.bodies.clear();
    for (i, r) in all.regions.iter_mut().enumerate() {
        let Ok(id) = BodyId::mint(format!("exchange:lump:body#{i}")) else { return vec![] };
        r.body = id.clone();
        all.bodies.push(Told { id: id.clone(), ..old.clone() });
        ids.push((id, r.id.clone()));
    }
    let Ok(index) = ExtentIndex::new(&all) else { return vec![] };
    ids.into_iter().filter_map(|(id, r)| Some((id.clone(), r, index.records(std::slice::from_ref(&id)).ok()?))).collect()
}
/// One body as a solid of the kernel, and whether it is quite sound.
fn solid(t: &Topology) -> Result<(Body, bool), String> {
    let made = upright(t);
    // its faces may all look inwards, and a file of surfaces does not say so
    let bad = match &made { Ok((b, _)) => !b.sheet && b.mass().is_ok_and(|m| m.volume < 0.0), Err(_) => t.bodies.first().is_some_and(|b| b.id.as_str().contains("iges") || b.id.as_str().starts_with("exchange:join")) };
    // two surfaces that lie on each other close, but there is nothing between them
    if let Ok((b, _)) = &made && t.bodies.first().is_some_and(|b| b.id.as_str().contains("iges") || b.id.as_str().starts_with("exchange:join")) && !b.sheet && b.mass().is_ok_and(|m| m.volume.abs() < 1e-7 * m.area.powf(1.5)) { return Err(word!("it has no inside").into()); }
    if !bad { return made; }
    let mut o = t.clone();
    crate::join::inside_out(&mut o);
    match upright(&o) { Ok((b, fine)) if b.mass().is_ok_and(|m| m.volume > 0.0) => Ok((b, fine)), _ => made }
}
fn upright(t: &Topology) -> Result<(Body, bool), String> {
    // (what can be told exactly is no gap that has to be spanned)
    let mut t = t.clone();
    crate::known::turned(&mut t);
    crate::mend::arcs(&mut t);
    crate::mend::turned(&mut t);
    let t = &t;
    let text = written_as(t, false)?;
    let made = shaped(t, &text, false);
    // Where the kernel cannot use the rule of a face, the face is spanned between its edges.
    if matches!(made, Ok((_, true))) || !crate::mend::holes(t, true) { return made; }
    // (often there is nothing to span, and reading the same again takes seconds)
    let every = written_as(t, true)?;
    if every == text { return made; }
    match shaped(t, &every, true) { Ok(b) if made.is_err() || b.1 => Ok(b), _ => made }
}
fn shaped(t: &Topology, text: &[u8], every: bool) -> Result<(Body, bool), String> {
    let cx = Ctx::new(0, Default::default());
    let mut l = Occt.read(&cx, text).map_err(|e| e.message)?;
    if l.len() != 1 { return Err(String::from(say!("{SEVERAL} {} bodies", l.len()))); }
    let b = l.remove(0);
    let wrong = Occt.check(&b).map_err(|e| e.message)?;
    if wrong.is_empty() { return Ok((b, !crate::mend::holes(t, every))); }
    if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("flaws of {}: {wrong:?} volume {:?}", t.bodies.first().map_or("", |b| b.id.as_str()), b.mass().map(|m| (m.volume, m.area)).ok()); }
    // Coarse files let edges run a little beside their faces, or cross where they meet. That can be put right.
    let healed = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let mut f = ShapeFixShape::new();
        f.init(&b.shape);
        f.set_precision(1e-6);
        f.set_max_tolerance(1e-2);
        f.perform();
        f.shape().clone()
    })).ok().filter(|s| s.shape_type() == b.shape.shape_type()).map(|s| Body::made(s, 0));
    let near = |h: &Body| match (Measure::of(h), Measure::of(&b)) { (Ok(x), Ok(y)) => (x.volume - y.volume).abs() <= 1e-3 * y.volume.abs() && (x.area - y.area).abs() <= 1e-3 * y.area, _ => false };
    if let Some(h) = healed.filter(near) && Occt.check(&h).is_ok_and(|w| w.is_empty()) { return Ok((h, true)); }
    // A closed solid with small flaws is still the solid of the file. Leaving it out would be the greater mistake.
    if sound_enough(&b) { Ok((b, false)) } else { Err(wrong.join(", ")) }
}
/// Whether a solid has a volume and no gaps, whatever its faces are like in the small.
fn sound_enough(b: &Body) -> bool { !b.sheet && b.parts.open_edges() == 0 && b.mass().is_ok_and(|m| m.volume > 0.0 && m.volume.is_finite()) }

/// The records of a state as a STEP file, exact in every number.
pub fn step(t: &Topology) -> Result<Vec<u8>, String> { written_as(t, false) }
fn written_as(t: &Topology, every: bool) -> Result<Vec<u8>, String> {
    let mut ir = CadIr::empty();
    ir.geometry = t.clone();
    crate::known::turned(&mut ir.geometry);
    crate::mend::arcs(&mut ir.geometry);
    crate::mend::sided(&mut ir);
    crate::mend::fill(&mut ir.geometry, every);
    crate::meet::edges(&mut ir.geometry);
    crate::mend::seams(&mut ir.geometry);
    crate::tip::tips(&mut ir.geometry);
    crate::turn::edges(&mut ir.geometry);
    crate::slit::lines(&mut ir.geometry);
    crate::turn::seams(&mut ir.geometry);
    let ir = laid(&ir);
    let mut out = vec![];
    cadmpeg_codec_step::StepCodec::default().plan(EncodeInput::new(ir.as_ref(), None)).map_err(|e| e.to_string())?.write_to(&mut out).map_err(|e| e.to_string())?;
    Ok(plain(out))
}

/// STEP has no word for where an open surface stands beside others, and the writer leaves that out: all would lie around the origin. So
/// their points say it.
fn laid(ir: &CadIr) -> std::borrow::Cow<'_, CadIr> {
    use cadmpeg_core::decode::{DecodeArena, DecodeContext, DecodePolicy};
    let l: std::collections::BTreeMap<BodyId, Transform> = ir.geometry.bodies.iter().filter(|b| b.kind != BodyKind::Solid).filter_map(|b| Some((b.id.clone(), b.transform.filter(|t| *t != Transform::identity())?))).collect();
    if l.is_empty() { return std::borrow::Cow::Borrowed(ir); }
    let arena = DecodeArena::default();
    let made = DecodeContext::for_loaded_input(&arena, &DecodePolicy::default(), 1 << 26).and_then(|c| cadmpeg_lower::placed_bodies::placed_bodies(&c, ir, "exchange:laid", l));
    match made { Ok(p) => { for (b, why) in &p.kept { crate::loud(|| plain!("{b} stays where it is: {why}")); } p.document } Err(e) => { crate::loud(|| plain!("surfaces stay where they are: {e}")); std::borrow::Cow::Borrowed(ir) } }
}

/// The kernel does not know `SEAM_EDGE`, the word for the edge where a closed surface meets itself, and leaves the face out.
/// `ORIENTED_EDGE` says the same without naming the curve on the surface, which the edge itself has too.
fn plain(step: Vec<u8>) -> Vec<u8> {
    const SEAM: &[u8] = b"SEAM_EDGE(";
    if !step.windows(SEAM.len()).any(|w| w == SEAM) { return step; }
    let mut out = Vec::with_capacity(step.len());
    for line in step.split_inclusive(|b| *b == b'\n') {
        let cut = line.windows(SEAM.len()).position(|w| w == SEAM).and_then(|at| Some((at, line.iter().rposition(|b| *b == b',')?)));
        match cut {
            Some((at, end)) => { out.extend_from_slice(&line[..at]); out.extend_from_slice(b"ORIENTED_EDGE("); out.extend_from_slice(&line[at + SEAM.len()..end]); out.extend_from_slice(b");\n"); }
            None => out.extend_from_slice(line),
        }
    }
    out
}

/// All solids of a state as one STEP text, as a step of the part keeps them.
pub fn text(l: &[Solid]) -> Res<String> { written(&l.iter().map(|s| (s.name.as_deref().unwrap_or(word!("Body")), &s.body)).collect::<Vec<_>>()) }
pub fn written(l: &[(&str, &Body)]) -> Res<String> {
    let parts: Vec<kern_script::kernel::Part<Body>> = l.iter().map(|(n, b)| kern_script::kernel::Part { name: n, bodies: std::slice::from_ref(*b) }).collect();
    let bytes = Occt.write(&Ctx::new(0, Default::default()), kern_script::kernel::Format::Step, &parts).map_err(|e| Bad(e.message))?;
    String::from_utf8(bytes).map_err(|_| bad(word!("The solids could not be written as text.")))
}

/// What a design was after each of its steps.
pub struct Past<'a> { ir: &'a CadIr, scope: &'a DesignScope, solids: &'a Solids, after: HashMap<FeatureId, &'a Evaluation>, last: Option<FeatureId>, /** The shapes of its objects, as every step after them asks again. */ own: Mutex<HashMap<FeatureId, Option<Arc<Shapes>>>>, /** With FreeCAD, where every object has a shape of its own. */ pub objects: Option<Objects> }

impl<'a> Past<'a> {
    pub fn new(ir: &'a CadIr, scope: &'a DesignScope, solids: &'a Solids) -> Self {
        let mut after = HashMap::new();
        for e in ir.design.evaluations.iter().filter(|e| e.scope == scope.definition && e.content.is_some()) {
            if let Evaluated::State(Position::After(Member::Feature(f))) = &e.of { after.insert(f.clone(), e); }
        }
        let last = scope.current.iter().find_map(|c| if let Position::After(Member::Feature(f)) = &c.at { Some(f.clone()) } else { None });
        Self { ir, scope, solids, after, last, own: Mutex::default(), objects: Objects::new(ir, scope) }
    }
    /// The solids as they are now. `false` if the file does not say which they are; then these are all it has.
    pub fn now(&self) -> Shapes {
        let all = self.all();
        let (mut good, lost, sheets) = self.solids.read(&self.ir.geometry, &all);
        if let Some(o) = &self.objects { for s in &mut good { if s.name.is_none() { s.name = o.name(&s.id).cloned(); } } }
        good.extend(self.meshes().iter().flatten().flat_map(|m| &m.0).cloned());
        (good, lost, sheets + self.meshes().iter().filter(|m| m.is_err()).count())
    }
    fn all(&self) -> Vec<BodyId> {
        match (&self.objects, self.scope.current.last()) { (Some(o), _) => o.now.clone(), (_, Some(c)) => c.bodies.clone(), _ => self.ir.geometry.bodies.iter().map(|b| b.id.clone()).collect() }
    }
    /// The bodies of the file that are only triangles, as solids.
    pub fn meshes(&self) -> &[crate::mesh::Body] { self.solids.meshes.get_or_init(|| crate::mesh::bodies(self.ir)) }
    pub fn flaws(&self, l: &[Solid]) -> Option<String> { self.solids.flaws(l) }
    /// What there is besides the solids at the end, see [`Solids::skins`].
    /// One text for each time that some of them stand somewhere: what stands in three places is in three texts.
    pub fn skins(&self, there: &[Solid]) -> Vec<String> {
        /// More copies of single surfaces than this only make a part slow.
        const COPIES: usize = 64;
        let mut all = self.all();
        let mut rounds: Vec<HashMap<BodyId, Transform>> = vec![];
        let spots = places(self.ir, &self.scope.definition);
        // Gone only if it is hidden wherever it stands.
        all.retain(|b| !spots.iter().any(|s| s.0 == *b) || spots.iter().any(|s| s.0 == *b && !s.3));
        for (b, t, _, _) in spots.into_iter().filter(|s| !s.3) {
            if rounds.iter().any(|r| r.get(&b) == Some(&t)) { continue; }
            match rounds.iter().position(|r| !r.contains_key(&b)) {
                Some(i) => { rounds[i].insert(b, t); }
                None if rounds.len() < COPIES => rounds.push(HashMap::from([(b, t)])),
                None => {}
            }
        }
        if rounds.is_empty() { rounds.push(HashMap::new()); }
        let mut texts: Vec<String> = rounds.iter().enumerate().filter_map(|(i, at)| {
            // What stands nowhere by a place of its own is where the file has it, once.
            let l: Vec<BodyId> = all.iter().filter(|b| i == 0 || at.contains_key(b)).cloned().collect();
            Some(Solids::skins(&self.ir.geometry, &l, there, at)?.0)
        }).collect();
        texts.extend(self.meshes().iter().filter_map(|m| m.as_ref().err()).map(|m| m.text.clone()));
        texts
    }
    /// The solids right after a step. `None` when the file does not keep them.
    pub fn after(&self, f: &FeatureId) -> Option<Shapes> {
        if let Some(o) = &self.objects { return o.after(f, &|g| self.own(g)); }
        if self.last.as_ref() == Some(f) { return Some(self.now()); }
        self.stored(f)
    }
    /// What an object of FreeCAD is that has faces and no volume, in its place.
    pub fn sheet(&self, f: &FeatureId) -> Option<Body> {
        let now = self.scope.current.iter().find(|c| matches!(&c.at, Position::After(Member::Feature(g)) if g == f))?;
        let at = places(self.ir, &self.scope.definition).into_iter().filter(|p| now.bodies.contains(&p.0)).map(|p| (p.0, p.1)).rev().collect();
        let mut of = self.ir.geometry.clone();
        for b in of.bodies.iter_mut().filter(|b| now.bodies.contains(&b.id)) { b.visible = None; }
        let text = Solids::skins(&of, &now.bodies, &[], &at)?.0;
        Occt.read(&Ctx::new(0, Default::default()), text.as_bytes()).ok()?.into_iter().find(|b| b.sheet)
    }
    /// The solids that one object of FreeCAD has.
    pub fn of(&self, f: &FeatureId) -> Vec<Solid> { if self.objects.is_some() { self.own(f).map(|s| s.0.clone()).unwrap_or_default() } else { vec![] } }
    /// The shapes of one object of FreeCAD.
    fn own(&self, f: &FeatureId) -> Option<Arc<Shapes>> {
        let lock = || self.own.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(s) = lock().get(f) { return s.clone(); }
        let made = self.first(f).map(Arc::new);
        lock().insert(f.clone(), made.clone());
        made
    }
    fn first(&self, f: &FeatureId) -> Option<Shapes> {
        let now = self.scope.current.iter().find(|c| matches!(&c.at, Position::After(Member::Feature(g)) if g == f));
        now.map(|c| self.solids.read(&self.ir.geometry, &c.bodies)).or_else(|| self.stored(f))
    }
    fn stored(&self, f: &FeatureId) -> Option<Shapes> {
        let e = self.after.get(f)?;
        let s = self.ir.resolved_evaluation_state(&e.id, &cadmpeg_core::decode::ResourceLimits::desktop()).ok()?;
        let t = s.records();
        let all: Vec<BodyId> = t.bodies.iter().map(|b| b.id.clone()).collect();
        Some(self.solids.read(t, &all))
    }
}

/// One copy of a component.
#[derive(Clone, Debug)]
pub struct Stand { pub of: ProductDefinitionId, pub at: Transform, /** The names of what it stands in, itself last. */ pub path: Vec<String>, /** The same as the file calls them. */ pub way: Vec<OccurrenceId>, pub hidden: bool }

/// Every place where a component stands, looking down from `top`. The first is `top` itself.
pub fn stands(ir: &CadIr, top: &ProductDefinitionId) -> Vec<Stand> {
    /// Something that a component changes about one of the copies inside it: the way that is left to it.
    type Change<'a> = (&'a [PathStep], &'a NestedOverride);
    struct Walk<'a> { defs: HashMap<&'a ProductDefinitionId, &'a ProductDefinition>, copies: HashMap<&'a OccurrenceId, &'a Occurrence>, path: Vec<String>, way: Vec<OccurrenceId>, out: Vec<Stand> }
    fn go<'a>(w: &mut Walk<'a>, at: &ProductDefinitionId, here: Transform, hidden: bool, changes: &[Change<'a>]) {
        if w.path.len() > 64 || w.out.len() > 100_000 { return; }
        let Some(d) = w.defs.get(at).copied() else { return };
        w.out.push(Stand { of: d.id.clone(), at: here, path: w.path.clone(), way: w.way.clone(), hidden });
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
            // FreeCAD gives no names here but its own numbers. A copy has one of its own.
            let own = match o.name.as_deref().and_then(|n| n.strip_prefix("fcstd:native:object#")) { Some(n) => Some(n.to_string()).filter(|n| w.defs.get(&o.prototype).is_none_or(|d| d.source_name.as_ref() != Some(n))), None => o.name.clone() };
            w.path.push(own.or_else(|| w.defs.get(&o.prototype).and_then(|d| name(d))).unwrap_or_else(|| word!("Component").into()));
            w.way.push(id.clone());
            go(w, &o.prototype, there, hidden || shown == Some(false), &later);
            w.path.pop();
            w.way.pop();
        }
    }
    let mut w = Walk { defs: ir.model.product_definitions.iter().map(|d| (&d.id, d)).collect(), copies: ir.model.occurrences.iter().map(|o| (&o.id, o)).collect(), path: vec![], way: vec![], out: vec![] };
    go(&mut w, top, Transform::identity(), false, &[]);
    w.out
}

/// Every place where the bodies of a component stand, looking down from `top`.
pub fn places(ir: &CadIr, top: &ProductDefinitionId) -> Vec<(BodyId, Transform, Vec<String>, bool)> {
    let of: HashMap<_, _> = ir.model.product_definitions.iter().map(|d| (&d.id, &d.bodies)).collect();
    stands(ir, top).into_iter().flat_map(|s| of.get(&s.of).into_iter().flat_map(|l| l.iter()).map(move |b| (b.clone(), s.at, s.path.clone(), s.hidden)).collect::<Vec<_>>()).collect()
}

/// A placement as the kernel wants it: turned and shifted, and with it mirrored or in another size.
pub fn rigid(t: &Transform) -> Option<kern_math::Transform> {
    let (plain, change) = parted(t)?;
    let (turn, shift) = turned(&plain)?;
    let m = match turn { Some((d, w)) => kern_math::Transform::rotation(Vec3::ZERO, d, w)?, None => kern_math::Transform::IDENTITY };
    let m = m.then(&kern_math::Transform::translation(shift));
    Some(change.map_or(m, |c| c.then(&m)))
}
/// Takes a placement apart: how the shape itself is changed around its own middle, mirrored or made larger, and the plain move after
/// it. `None` if it is stretched or sheared.
pub fn parted(t: &Transform) -> Option<(Transform, Option<kern_math::Transform>)> {
    if t.is_proper_rigid() { return Some((*t, None)); }
    let r = t.affine_rows();
    let c: [Vec3; 3] = std::array::from_fn(|c| Vec3::new(r[0][c], r[1][c], r[2][c]));
    let size = c[0].norm();
    // Single numbers of a file may be rounded.
    let near = |a: f64| a.abs() <= 1e-6 * size * size;
    if size < 1e-9 || !near(c[1].norm2() - size * size) || !near(c[2].norm2() - size * size) || !near(c[0].dot(c[1])) || !near(c[1].dot(c[2])) || !near(c[2].dot(c[0])) { return None; }
    let x = c[0].normalized()?;
    let y = (c[1] - x * c[1].dot(x)).normalized()?;
    let turned_over = x.cross(y).dot(c[2]) < 0.0;
    let z = x.cross(y);
    let x = if turned_over { -x } else { x };
    let z = if turned_over { -z } else { z };
    let row = |i: usize, v: fn(Vec3) -> f64| [v(x), v(y), v(z), r[i][3]];
    let plain = Transform::affine([row(0, |v| v.x), row(1, |v| v.y), row(2, |v| v.z)])?;
    let mut change = if (size - 1.0).abs() > 1e-9 { kern_math::Transform::scaling(Vec3::ZERO, size)? } else { kern_math::Transform::IDENTITY };
    if turned_over { change = change.then(&kern_math::Transform::mirror(Vec3::ZERO, Vec3::X)?); }
    Some((plain, (change != kern_math::Transform::IDENTITY).then_some(change)))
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
/// A body where a component stands. `None` if it is stretched there.
pub fn placed(b: &Body, at: &Transform) -> Option<Body> {
    if *at == Transform::identity() { return Some(b.clone()); }
    changed(b, &rigid(at)?)
}
/// A body moved, mirrored or in another size.
pub fn changed(b: &Body, to: &kern_math::Transform) -> Option<Body> {
    let names = Occt.faces(b).map(|f| { let mut l: Vec<_> = f.iter().map(|f| (f.origin.feature, f.origin.feature)).collect(); l.sort_unstable(); l.dedup(); l }).unwrap_or_default();
    Occt.transform(&Ctx::new(0, Default::default()), b, to, &names).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_placement_comes_apart() {
        let put = |r: [[f64; 4]; 3]| Transform::affine(r).unwrap();
        // Turned about z, mirrored, twice as large and shifted.
        let t = put([[0.0, -2.0, 0.0, 5.0], [2.0, 0.0, 0.0, 6.0], [0.0, 0.0, -2.0, 7.0]]);
        let m = rigid(&t).unwrap();
        for p in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(1.0, 2.0, 3.0)] {
            let r = t.affine_rows();
            let want = Vec3::new(r[0][0] * p.x + r[0][1] * p.y + r[0][2] * p.z + r[0][3], r[1][0] * p.x + r[1][1] * p.y + r[1][2] * p.z + r[1][3], r[2][0] * p.x + r[2][1] * p.y + r[2][2] * p.z + r[2][3]);
            assert!(m.point(p).dist(want) < 1e-9, "{p:?}");
        }
        assert!(parted(&t).unwrap().0.is_proper_rigid() && m.is_mirrored());
        assert!(parted(&put([[1.0, 0.0, 0.0, 0.0], [0.0, 2.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]])).is_none(), "stretched");
        assert!(parted(&Transform::identity()).unwrap().1.is_none());
    }
    #[test]
    fn the_seam_word_is_replaced() {
        let is = b"#45 = SEAM_EDGE('',*,*,#28,.T.,#21);\n#49 = EDGE_LOOP('',(#45));\n".to_vec();
        assert_eq!(String::from_utf8(plain(is)).unwrap(), "#45 = ORIENTED_EDGE('',*,*,#28,.T.);\n#49 = EDGE_LOOP('',(#45));\n");
    }
}
