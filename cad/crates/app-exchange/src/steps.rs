//! The steps. Every step of the file is said again in the words of the part, built, and held against the solid that
//! the other program stored after it. What gives the same solid stays and can be edited. Where a step has no match, the exact solid
//! from the file takes over, and editing goes on from there.
use ecad_say::{code, plain, say, word};
use crate::report::{How, Report};
use crate::sketch::{Drawn, Turn, draw, point3, vec3};
use crate::look::{Looks, dress};
use crate::solid::{Measure, Past, Solid, Solids, placed, places, text, turned};
use crate::sums::{Said, Sums};
use app_doc::names::{Body as Name, Face};
use app_doc::steps::{self as st, Array, Axis, Blend, Num, On, Outline, Pick, To};
use app_doc::{Does, Part};
use app_engine::{Built, Engine, Is, Order, flat, pick_edge, pick_face};
use app_sketch::{EntityId, Point2, Regions, Sketch};
use cadmpeg_ir::CadIr;
use cadmpeg_ir::design::construction::FrameValue;
use cadmpeg_ir::design::container::{Container, Rollback};
use cadmpeg_ir::design::feature::{Feature, FeatureOperation as Op};
use cadmpeg_ir::design::ids::{ContainerId, FeatureId, SketchId};
use cadmpeg_ir::design::ops::body::{Combine, Kept, Pattern, PatternSeeds, Split, SplitMode, SplitTool, ScaleFactors, TransformMode, TransformStep};
use cadmpeg_ir::design::ops::datum::DatumElement;
use cadmpeg_ir::design::ops::dressup::{Draft, DraftAngle, Chamfer, ChamferSize, Fillet, FilletSet, FilletSize, Hole, HoleHead, HolePositions, HoleShape, ShellFeature};
use cadmpeg_ir::design::ops::shared::{Limit, Locus, PatternLayout, PatternRun, RadialDimension, Spacing, Span, ToolDisposition};
use cadmpeg_ir::design::ops::sketch::{PlanarCurve, SketchPlane};
use cadmpeg_ir::design::ops::swept::{Extrude, ExtrudeDirection, ExtrudeOrigin, Loft, Primitive, PrimitiveShape, Revolve, SectionForm, Sweep, SweepSection};
use cadmpeg_ir::design::options::{Targets, Boolean, BooleanOp, SolidOutput, SymmetricMeasure, Thickness, WallSide};
use cadmpeg_ir::design::refs::{EntityRef, Member};
use cadmpeg_ir::design::scope::DesignScope;
use cadmpeg_ir::design::selection::{MemberOrder, NativeOwner, PickTarget, Picked, Picks, Selection, SketchRegion};
use cadmpeg_ir::geometry::InlineSurface;
use cadmpeg_ir::ids::BodyId;
use kern_math::{Frame, Vec3};
use kern_occt::show::{Sits, lies, trace};
use kern_script::Kernel;
use rayon::prelude::*;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use crate::pace::{Pace, Tick};
use crate::race::Race;
use std::time::Duration;

mod again;
mod measured;
mod apart;
mod went;
mod partly;
mod piece;
mod places;
mod rib;
mod seek;
mod thin;
mod winds;

type Made = app_engine::Solid;

/// A drawing in its place.
#[derive(Clone)]
struct Sit { step: u32, drawn: Arc<Drawn>, frame: Frame, plane: FrameValue }

struct Maker<'a> {
    ir: &'a CadIr,
    sums: Sums,
    past: Past<'a>,
    engine: Arc<Engine>,
    pace: Pace,
    begun: Tick,
    most: Duration,
    /// Steps whose reach was measured on the solid.
    seen: Vec<String>,
    /// The ways to say the round or the chamfer at hand.
    edged: Vec<Way>,
    /// The edges that vanish for good with it.
    hurt: Vec<Pick>,
    /// So much time went into rows of edges that came to nothing. After a while that is no longer tried.
    vain: Duration,
    /// The time that went into pieces that came to nothing.
    lost: Duration,
    /// The time that went into ways to say a step of which none was right: first all others, then fillets and chamfers. Those of the
    /// file that cannot be built here take no time away from a pattern after them.
    futile: [Duration; 2],
    part: Part,
    built: Arc<Built>,
    sits: HashMap<SketchId, Sit>,
    planes: HashMap<FeatureId, (On, Vec3, Vec3)>,
    made: HashMap<FeatureId, Vec<u32>>,
    axes: HashMap<FeatureId, (Vec3, Vec3)>,
    /// Sketches that were only drawn as a help, and go away again if nothing uses them.
    extra: BTreeSet<(u32, String)>,
    /// Bodies that a step used up although the file goes on listing them.
    spent: Vec<(BodyId, Measure)>,
    /// The solids that the step at hand leads to, to look things up in that the file does not say.
    ahead: Option<Vec<Solid>>,
    /// The step at hand.
    at: Option<FeatureId>,
    /// How many surfaces without a volume there were after the last step.
    skins: usize,
    /// The solids the file had when they were last compared, and whether what is built is known to be the same.
    was: Vec<Solid>,
    sure: bool,
    /// How many bodies of the state at hand could not be read. What is built has them too, and nothing to hold them against.
    missing: usize,
    sizes: HashMap<app_engine::Key, Measure>,
    /// Whether something was led along a helix.
    winds: bool,
    report: Report,
    /// The steps of the part that belong to a line of the report.
    of: Vec<(usize, std::ops::RangeInclusive<u32>)>,
}

use thin::{Thin, Walls};
use cadmpeg_ir::design::options::BodyForm;
/// One way to say a step: what is added to the part.
type Way = Vec<Does>;
const WAYS: usize = 72;
const ONLY_POINTS: &str = word!("It only has points. The holes that use them know where they are.");
/// The time for one step. After that, and after the time for the whole part, the exact solids of the file have to do.
const EACH: Duration = Duration::from_secs(6);
/// So much time is given to steps of one part that come to nothing. Then every further one gets a quarter of its time: the kernel
/// takes long for what it cannot do, and where many steps are like that, the part would open after minutes.
const FUTILE: Duration = Duration::from_secs(9);
/// The time for all steps of a part by itself, and of one of many.
pub const ALONE: Duration = Duration::from_secs(90);
pub const OF_MANY: Duration = Duration::from_secs(20);
const TOO_LONG: &str = word!("It takes too long to build here.");
const NO_MATCH: &str = word!("Steps of this kind have no match here.");
/// For a solid without steps, as long as it is not there. When all solids are, it is what it was in the file.
const SOLID: &str = word!("The exact solid from the file. The steps before it are kept for looking at.");
const BROUGHT: &str = word!("A solid that was brought into the file there, too.");
const NO_PLANE: &str = word!("Its plane is not known.");
/// Stands for the step before in the same way.
const BEFORE: u32 = u32::MAX;

/// The part with one way to say a step added to it, the numbers of its new steps, and what comes of it.
type Try = (Part, Vec<u32>, Arc<Built>);
fn tried(engine: &Engine, part: &Part, w: &Way, name: &str, how: &Order) -> Option<Try> {
    let mut p = part.clone();
    let mut ids: Vec<u32> = vec![];
    for d in w {
        let mut d = d.clone();
        if let (Does::Combine(c), Some(last)) = (&mut d, ids.last()) { for b in &mut c.with { if b.step == BEFORE { b.step = *last; } } }
        // a sweep goes along the first step of the way, with the drawing in the one before
        if let (Does::Sweep(c), [first, .., last] | [first @ last]) = (&mut d, &ids[..]) { if c.along == BEFORE { c.along = *first; } if c.of == BEFORE { c.of = *last; } }
        ids.push(p.add(d));
    }
    for (i, id) in ids.iter().enumerate() { let label = p.free_name(&if i > 0 { format!("{name} {}", i + 1) } else { name.to_string() }); if let Some(s) = p.step_mut(*id) { s.name = label; } }
    let b = Arc::new(engine.build(&p, how)?);
    // The bodies keep their measures. Taken here, the comparison does not have to wait for them.
    for s in &b.bodies { let _ = Measure::of(&s.body); }
    Some((p, ids, b))
}

/// The steps of a design in their order, up to the marker.
fn order<'a>(ir: &'a CadIr, scope: &DesignScope) -> (Vec<&'a Feature>, usize) {
    fn walk(ir: &CadIr, c: &ContainerId, out: &mut Vec<FeatureId>, stop: &mut Option<usize>, deep: usize) {
        let Some(c) = ir.design.containers.iter().find(|k| match k { Container::Ordered { id, .. } | Container::Unordered { id, .. } | Container::Unstated { id, .. } => id == c }) else { return };
        if deep > 32 { return; }
        let go = |m: &Member, out: &mut Vec<FeatureId>, stop: &mut Option<usize>| match m { Member::Feature(f) => out.push(f.clone()), Member::Container(c) => walk(ir, c, out, stop, deep + 1) };
        match c {
            Container::Ordered { members, rollback, .. } => for m in members { if let Some(Rollback::Before(b)) = rollback && b == m { stop.get_or_insert(out.len()); } go(m, out, stop); },
            Container::Unordered { members, .. } | Container::Unstated { members, .. } => for m in members { go(m, out, stop); },
        }
    }
    let (mut ids, mut stop) = (vec![], None);
    for r in &scope.roots { walk(ir, r, &mut ids, &mut stop, 0); }
    let all: HashMap<&FeatureId, &Feature> = ir.design.features.iter().map(|f| (&f.id, f)).collect();
    let end = stop.unwrap_or(ids.len());
    (ids[..end].iter().filter_map(|i| all.get(i).copied()).collect(), ids.len() - end)
}

/// Makes a part out of a design.
pub fn part(ir: &CadIr, scope: &DesignScope, solids: &Solids, name: &str, most: Duration, tell: &dyn Fn(usize, usize, &str)) -> (Part, Report) {
    let mut m = maker(ir, scope, name, most, solids);
    m.run(scope, tell);
    m.finish(scope);
    m.behind();
    (m.part, m.report)
}
fn maker<'a>(ir: &'a CadIr, scope: &'a DesignScope, name: &str, most: Duration, solids: &'a Solids) -> Maker<'a> {
    let sums = Sums::new(ir);
    let mut part = Part::new(name);
    part.params = sums.params.clone();
    let engine = Arc::new(Engine::default());
    let built = Arc::new(engine.build(&part, &Order::default()).unwrap_or_else(|| empty(&engine)));
    let pace = Pace::start();
    let mut m = Maker { begun: pace.now(), pace, most, lost: Duration::ZERO, futile: [Duration::ZERO; 2], seen: vec![], edged: vec![], hurt: vec![], vain: Duration::ZERO, ir, sums, past: Past::new(ir, scope, solids), engine, part, built, sits: HashMap::new(), planes: HashMap::new(), made: HashMap::new(), axes: HashMap::new(), extra: BTreeSet::new(), spent: vec![], ahead: None, at: None, skins: 0, was: vec![], sure: true, missing: 0, sizes: HashMap::new(), winds: false, report: Report::default(), of: vec![] };
    for l in std::mem::take(&mut m.sums.lost) { m.report.notes.push(String::from(say!("The sum of {l} has no match here, so it is a plain number."))); }
    m
}
fn empty(e: &Engine) -> Built { e.build(&Part::default(), &Order::default()).expect("an empty part cannot be stopped") }

fn target<O: MemberOrder>(s: &Selection<O>) -> &[Picked] {
    match &s.picks { Picks::Named(m) => m.as_slice(), Picks::Rule { resolved: Some(m), .. } => m.as_slice(), _ => &[] }
}
fn solids_only(l: &[Solid]) -> Vec<&Solid> { l.iter().collect() }

impl Maker<'_> {
    /// All steps, one after the other.
    fn run(&mut self, scope: &DesignScope, tell: &dyn Fn(usize, usize, &str)) {
        let (all, behind) = match &self.past.objects {
            Some(o) => { let of: HashMap<&FeatureId, &Feature> = self.ir.design.features.iter().map(|f| (&f.id, f)).collect(); (o.order.iter().filter_map(|i| of.get(i).copied()).collect(), o.behind) }
            None => order(self.ir, scope),
        };
        if let Some(n) = self.past.objects.as_ref().map(|o| o.hidden).filter(|n| *n > 0) { self.report.notes.push(String::from(say!("{n} hidden shape was left out, because it was made with tools that are not known here.|{n} hidden shapes were left out, because they were made with tools that are not known here."))); }
        if behind > 0 { self.report.notes.push(String::from(say!("{behind} step behind the marker of the timeline was left out.|{behind} steps behind the marker of the timeline were left out."))); }
        for (i, f) in all.iter().enumerate() {
            tell(i + 1, all.len(), f.name.as_deref().unwrap_or(word!("Step")));
            let (line, step) = (self.report.steps.len(), self.part.last);
            let begun = std::time::Instant::now();
            self.step(f, &all[i + 1..]);
            if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("time {:.1} s for {}", begun.elapsed().as_secs_f64(), f.name.as_deref().unwrap_or("a step")); }
            for i in line..self.report.steps.len() { self.of.push((i, step + 1..=self.part.last)); }
        }
    }

    // ---- the part so far ----
    fn build(&self, p: &Part) -> Option<Arc<Built>> { self.engine.build(p, &Order::default()).map(Arc::new) }
    fn take(&mut self, p: Part, b: Arc<Built>) { self.part = p; self.built = b; }
    fn bodies(&self) -> &[Made] { &self.built.bodies }
    fn measure(&mut self, b: &Made) -> Option<Measure> {
        let m = if let Some(m) = self.sizes.get(&b.key) { *m } else { let m = Measure::of(&b.body).ok()?; self.sizes.insert(b.key, m); m };
        Some(Measure { wavy: self.winds, ..m })
    }
    /// Whether what is built is what the file has.
    fn same(&mut self, b: &Built, want: &[Solid]) -> bool {
        let want = solids_only(want);
        if b.bodies.len() != want.len() + self.missing { return false; }
        let Some(have) = b.bodies.iter().map(|b| self.measure(b)).collect::<Option<Vec<_>>>() else { return false };
        let mut left: Vec<Measure> = want.iter().filter_map(|w| Measure::of(&w.body).ok()).collect();
        let there = left.len() == want.len();
        for h in &have { if let Some(i) = left.iter().position(|w| w.same(h)) { left.swap_remove(i); } }
        there && left.is_empty()
    }

    /// Whether a round or a chamfer cuts away clearly more or less than in the file. Beside a large part one is so small that this does
    /// not show in the whole: a chamfer that runs on around a corner would count as the same. What was off before it is not its fault.
    fn astray(&mut self, p: &Part, b: &Built, ids: &[u32], want: &[Solid]) -> bool {
        if self.missing > 0 || !self.sure || !ids.iter().all(|i| p.step(*i).is_some_and(|s| matches!(s.does, Does::Round(_) | Does::Chamfer(_)))) { return false; }
        let of = |l: &[Solid]| solids_only(l).iter().map(|s| Measure::of(&s.body).ok()).collect::<Option<Vec<_>>>();
        let sum = |l: &[Measure]| l.iter().map(|m| m.volume).sum::<f64>();
        let before = self.built.clone();
        let here = |me: &mut Self, b: &Built| b.bodies.iter().map(|b| me.measure(b)).collect::<Option<Vec<_>>>();
        let (Some(was), Some(will), Some(had), Some(has)) = (of(&self.was), of(want), here(self, &before), here(self, b)) else { return false };
        let (told, made) = (sum(&will) - sum(&was), sum(&has) - sum(&had));
        let unsure = 1e-8 * will.iter().map(Measure::room).sum::<f64>();
        if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("takes {:.3e} mm³, in the file {:.3e}, unsure {unsure:.1e}", -made, -told); }
        (made - told).abs() > unsure.max(0.05 * told.abs())
    }
    /// The solids of the file without the ones that a step used up before.
    fn alive(&self, l: Vec<Solid>) -> Vec<Solid> { l.into_iter().filter(|s| !self.spent.iter().any(|(id, m)| *id == s.id && Measure::of(&s.body).is_ok_and(|n| n.same(m)))).collect() }
    /// Some files go on listing a body that was joined to another one. If all that is built is right and only such bodies are left
    /// over, these are the ones.
    fn eaten(&mut self, b: &Built, want: &[Solid]) -> Option<Vec<(BodyId, Measure)>> {
        if self.missing > 0 || b.bodies.is_empty() || b.bodies.len() >= want.len() || b.bodies.len() >= self.was.len() + 1 { return None; }
        let mut left: Vec<(BodyId, Measure)> = want.iter().filter_map(|w| Some((w.id.clone(), Measure::of(&w.body).ok()?))).collect();
        for h in &b.bodies { let m = self.measure(h)?; let i = left.iter().position(|l| l.1.same(&m))?; left.swap_remove(i); }
        let old = |id: &BodyId, m: &Measure| self.was.iter().any(|w| w.id == *id && Measure::of(&w.body).is_ok_and(|n| n.same(m)));
        left.iter().all(|(id, m)| old(id, m)).then_some(left)
    }
    /// A step of the file may work on some bodies only and leave others alone that it touches. Here that takes two steps: the
    /// shape by itself, and then what it does to the bodies.
    fn apart(&mut self, ways: Vec<Way>, o: &SolidOutput, want: Option<&[Solid]>) -> Vec<Way> {
        // With one more body after the step than before, it was most likely not joined to the others. The file does not say so.
        let ways = if want.is_some_and(|w| !self.bodies().is_empty() && w.len() > self.bodies().len()) {
            let own: Vec<Way> = ways.iter().filter_map(|w| { let mut w = w.clone(); let [d] = &mut w[..] else { return None }; let b = d.blend_mut().filter(|b| **b == Blend::Join)?; *b = Blend::New; Some(w) }).collect();
            own.into_iter().take(12).chain(ways).collect()
        } else { ways };
        let Some(Boolean::Apply { targets, .. }) = &o.boolean else { return ways };
        let all: Vec<Name> = self.bodies().iter().map(|b| b.id).collect();
        if all.len() < 2 { return ways; }
        let told = if let Some(Targets::Selected(s)) = targets { self.named(target(s)) } else { vec![] };
        let mut sets: Vec<Vec<Name>> = vec![];
        for t in told { match sets.first_mut() { Some(s) => if !s.contains(&t) { s.push(t) }, None => sets.push(vec![t]) } }
        if sets.is_empty() && all.len() <= 5 { sets = all.iter().map(|b| vec![*b]).collect(); }
        let mut more = vec![];
        for w in ways.iter().take(6) { for to in &sets {
            let mut w = w.clone();
            let [d] = &mut w[..] else { continue };
            let Some(b) = d.blend_mut() else { continue };
            let result = std::mem::replace(b, Blend::New);
            w.push(Does::Combine(st::Combine { to: to.clone(), with: vec![Name { step: BEFORE, piece: 0 }], result, keep: false }));
            more.push(w);
        } }
        let at = ways.len().min(12);
        let mut ways = ways;
        let rest = ways.split_off(at);
        ways.into_iter().chain(more).chain(rest).collect()
    }

    /// Notes a helper that goes away again if nothing uses it. (With its name: a later step can get the number of one that was given up.)
    fn spare(&mut self, step: u32) { if let Some(s) = self.part.step(step) { self.extra.insert((step, s.name.clone())); } }
    /// Puts a helper step in, such as a plane or a drawing, if it works.
    fn helper(&mut self, name: &str, does: Does) -> Option<u32> {
        let mut p = self.part.clone();
        let id = p.add(does);
        if !name.is_empty() { let n = p.free_name(name); p.step_mut(id)?.name = n; }
        let b = self.build(&p)?;
        if !matches!(b.step(id)?.is, Is::Fine) { return None; }
        self.take(p, b);
        Some(id)
    }

    // ---- places ----
    /// The flat place through `o` that looks along `n` or the other way, and how a sketch lies on it.
    fn on(&mut self, o: Vec3, n: Vec3) -> Option<(On, Frame)> {
        let n = n.normalized()?;
        let fits = |f: &Frame| f.z().cross(n).norm() < 1e-7 && f.to_local(o).z.abs() < 1e-6;
        for (on, z) in [(On::Top, Vec3::Z), (On::Front, -Vec3::Y), (On::Right, Vec3::X)] { let f = flat(Vec3::ZERO, z); if fits(&f) { return Some((on, f)); } }
        if let Some((s, f)) = self.built.planes.iter().find(|p| fits(p.1) && self.part.step(*p.0).is_some_and(|s| !s.off)) { return Some((On::Plane(*s), *f)); }
        // A face that is there already, best one that looks the same way.
        let mut found: Option<(f64, On, Frame)> = None;
        for b in &self.built.bodies {
            let Ok(all) = lies(&b.body) else { continue };
            for (i, l) in all.iter().enumerate() {
                let Sits::Plane { o: p, n: m } = l.sits else { continue };
                let f = flat(p, m);
                if !fits(&f) { continue; }
                let near = l.rim.iter().map(|q| q.dist(o)).fold(f64::INFINITY, f64::min) + if m.dot(n) < 0.0 { 1e6 } else { 0.0 };
                if found.as_ref().is_none_or(|b| near < b.0) && let Some(Pick::Face(q)) = pick_face(b, i) { found = Some((near, On::Face(q), f)); }
            }
        }
        if let Some((_, on, f)) = found { return Some((on, f)); }
        self.plane("", o, n)
    }
    /// A plane step of its own.
    fn plane(&mut self, name: &str, o: Vec3, n: Vec3) -> Option<(On, Frame)> {
        let fits = |f: &Frame| f.z().cross(n).norm() < 1e-7 && f.to_local(o).z.abs() < 1e-6;
        let label = |last: bool| if last { name } else { "" };
        for (on, z) in [(On::Top, Vec3::Z), (On::Front, -Vec3::Y), (On::Right, Vec3::X)] {
            if n.cross(z).norm() > 1e-7 { continue; }
            let s = self.helper(label(true), Does::Plane(st::Plane { from: on, d: Said::plain(o.dot(z)).num(), ..Default::default() }))?;
            let f = *self.built.planes.get(&s)?;
            return fits(&f).then_some((On::Plane(s), f));
        }
        // Leaning ones are turned out of the ground plane, and then moved out.
        let n = if n.z < 0.0 { -n } else { n };
        let (tilt, turn) = (n.z.clamp(-1.0, 1.0).acos().to_degrees(), n.x.atan2(-n.y).to_degrees());
        let mut s = self.helper("", Does::Plane(st::Plane { from: On::Top, d: Num::from(0.0), about: Axis::X, angle: Said::plain(tilt).num(), ..Default::default() }))?;
        if turn.abs() > 1e-9 { s = self.helper("", Does::Plane(st::Plane { from: On::Plane(s), d: Num::from(0.0), about: Axis::Z, angle: Said::plain(turn).num(), ..Default::default() }))?; }
        let f = *self.built.planes.get(&s)?;
        let d = (o - f.origin()).dot(f.z());
        if d.abs() > 1e-9 { s = self.helper("", Does::Plane(st::Plane { from: On::Plane(s), d: Said::plain(d).num(), ..Default::default() }))?; }
        if !name.is_empty() { let n = self.part.free_name(name); self.part.step_mut(s)?.name = n; }
        let f = *self.built.planes.get(&s)?;
        fits(&f).then_some((On::Plane(s), f))
    }

    /// The step with a drawing, made now if there is none yet or the one there was has been switched off.
    fn sit(&mut self, id: &SketchId) -> Option<Sit> {
        if let Some(s) = self.sits.get(id) && self.part.step(s.step).is_some_and(|q| !q.off) { return Some(s.clone()); }
        let k = self.ir.design.sketches.iter().find(|s| s.id == *id)?;
        let SketchPlane::Placed(c) = &k.plane else { return None };
        let shaky = self.shaky(k);
        let plane = if shaky { self.guess(id).or_else(|| c.resolved.clone())? } else { c.resolved.clone()? };
        let (o, n) = (point3(plane.origin), vec3(plane.z_axis.as_raw()));
        let (on, frame) = self.on(o, n)?;
        let drawn = draw(self.ir, id, Turn::new(&plane, &frame)?, &self.sums);
        let name = k.name.clone().or_else(|| self.ir.design.features.iter().find(|f| matches!(&f.definition.operation, Op::Sketch(s) if s == id)).and_then(|f| f.name.clone())).unwrap_or_default();
        let step = self.helper(&name, Does::Sketch(st::Sketch { on, draw: st::Drawing(drawn.sketch.clone()), ..Default::default() }))?;
        let s = Sit { step, drawn: Arc::new(drawn), frame, plane };
        // Its own step came before there was a solid to look at.
        if shaky && let Some(l) = self.report.steps.iter_mut().find(|l| l.name == name && l.how == How::Left(NO_PLANE.into())) { l.how = Self::drawn(&s); }
        self.sits.insert(id.clone(), s.clone());
        Some(s)
    }

    /// Bodies of triangles come in with the first step that is one. The file does not say which one belongs to which step.
    fn mesh(&mut self, name: &str) -> How {
        if !crate::mesh::any(self.ir) { return How::Left(word!("It is a mesh of triangles, not a solid, and is not in the file in a way that is known.").into()); }
        let l: Vec<Solid> = self.past.meshes().iter().flatten().flat_map(|m| &m.0).cloned().collect();
        if l.is_empty() { return How::Left(word!("It is a mesh of triangles with gaps, so it is shown as a surface and not as a solid.").into()); }
        if l.iter().all(|s| self.was.iter().any(|w| w.id == s.id)) { return How::Left(word!("It is a mesh of triangles, and came in with the one before.").into()); }
        let faces = l.iter().map(|s| s.body.parts.faces.len()).sum::<usize>();
        let gaps = self.past.meshes().iter().flatten().map(|m| m.1).sum::<usize>();
        if gaps > 0 { self.report.notes.push(String::from(say!("{gaps} small gap in the triangles of {name} was closed.|{gaps} small gaps in the triangles of {name} were closed."))); }
        let off = self.past.meshes().iter().flatten().filter_map(|m| m.2).fold(0.0, f64::max);
        if off > 0.0 { self.report.notes.push(String::from(say!("{name} has very many triangles. It was made coarser, by no more than about {off} mm."))); }
        let mut p = self.part.clone();
        let Ok(data) = text(&l) else { return How::Lost(word!("Its triangles could not be made into a solid.").into()) };
        let id = p.add(Does::File(st::File { name: format!("{name}.step"), data: Arc::new(data), seen: true }));
        let label = p.free_name(name);
        if let Some(s) = p.step_mut(id) { s.name = label; s.note = word!("Triangles from the file, made into a solid.").into(); }
        let Some(b) = self.build(&p).filter(|b| b.steps.iter().any(|s| s.id == id && matches!(s.is, Is::Fine))) else { return How::Lost(word!("Its triangles could not be made into a solid.").into()) };
        self.take(p, b);
        self.was.extend(l);
        How::Solid(match self.past.meshes().iter().flatten().map(|m| m.3).sum::<usize>() {
            0 => String::from(say!("It was a mesh of triangles. Now it is a solid with {faces} flat faces.")),
            round => String::from(say!("It was a mesh of triangles. Now it is a solid with {faces} faces, {round} of them round.")),
        })
    }

    // ---- one step after the other ----
    fn step(&mut self, f: &Feature, next: &[&Feature]) {
        let name = f.name.clone().unwrap_or_else(|| word!("Step").into());
        if f.suppressed.as_ref().is_some_and(|s| self.sums.is(s)) { self.report.add(&name, How::Left(word!("It is switched off in the file.").into())); return; }
        match &f.definition.operation {
            Op::Sketch(s) => {
                let made = self.sit(s);
                let only_points = |s: &SketchId| { let mut l = self.ir.design.sketch_entities.iter().filter(|e| e.sketch == *s).peekable(); l.peek().is_some() && l.all(|e| matches!(e.definition.solved_curve(), Some(PlanarCurve::Point(_)) | None)) };
                if made.is_none() && only_points(s) { return self.report.add(&name, How::Left(ONLY_POINTS.into())); }
                let how = match made {
                    None => How::Left(NO_PLANE.into()),
                    Some(s) => Self::drawn(&s),
                };
                return self.report.add(&name, how);
            }
            Op::SpatialSketch(s) if self.ir.design.spatial_sketch_entities.iter().filter(|e| e.sketch == *s).all(|e| matches!(e.definition.solved_curve(), Some(cadmpeg_ir::design::ops::sketch::SpatialCurve::Point(_)))) => return self.report.add(&name, How::Left(ONLY_POINTS.into())),
            // A plane of a SolidWorks file whose record says nothing more. It never changes the solid.
            Op::Native { kind, .. } if places::a_plane(kind.as_str()) => {
                if let Some((o, n)) = places::by_name(&name) && let Some((on, _)) = self.on(o, n) { self.planes.insert(f.id.clone(), (on, o, n)); return; }
                return self.report.add(&name, How::Left(word!("Its place is not known.").into()));
            }
            Op::Datum(d) => {
                let place = match &d.element {
                    DatumElement::Plane(c) => {
                        let p = self.flat_of(c);
                        // The three planes that every part has need no step.
                        if places::given(c) && let Some((o, n)) = p && let Some((on, _)) = self.on(o, n) { self.planes.insert(f.id.clone(), (on, o, n)); return; }
                        p
                    }
                    DatumElement::Frame(c) => c.resolved.as_ref().map(|p| (point3(p.origin), vec3(p.z_axis.as_raw()))),
                    DatumElement::Axis(c) => { if let Some(l) = self.axis_of(c) { self.axes.insert(f.id.clone(), l); } if places::given(c) { return; } return self.report.add(&name, How::Left(word!("Axes for construction are not needed here: what uses them has their place.").into())); }
                    DatumElement::Points(l) => { if l.iter().all(places::given) { return; } return self.report.add(&name, How::Left(word!("Points for construction are not needed here: what uses them has their place.").into())); }
                };
                let Some((o, n)) = place else { return self.report.add(&name, How::Left(word!("Its place is not known.").into())) };
                // It gets a step of its own even where a face is in the same place: others go by its name.
                let made = self.plane(&name, o, n);
                if let Some((on, _)) = &made { self.planes.insert(f.id.clone(), (on.clone(), o, n)); }
                return self.report.add(&name, if made.is_some() { How::Same } else { How::Left(word!("It could not be placed.").into()) });
            }
            // In SolidWorks a thread is a mark on a round face, and the hole is as wide as the drill for it. So it is in the solid here.
            Op::Thread(t) if !t.spec.modeled.as_ref().is_some_and(|m| self.sums.is(m)) => return self.report.add(&name, How::Left(word!("It marks a thread and does not change the solid.").into())),
            Op::Curve(c) if let Some(how) = self.bow(&name, &f.id, c) => return self.report.add(&name, how),
            Op::Mesh(_) => { let how = self.mesh(&name); return self.report.add(&name, how); }
            Op::Place(_) | Op::PlaceSet(_) | Op::Joint(_) | Op::RigidGroup(_) => return self.report.add(&name, How::Left(word!("It places components. They stand where the file has them.").into())),
            _ => {}
        }
        if self.pace.since(self.begun) > self.most {
            // The solid at the end is put in place of all that is left. Even to read the solids in between takes too long.
            self.sure = false;
            return self.report.add(&name, How::Lost(TOO_LONG.into()));
        }
        // A hole of SolidWorks has no solid of its own: that stands at the marks for its thread, right behind it.
        let want = self.past.after(&f.id).or_else(|| matches!(f.definition.operation, Op::Hole(_)).then(|| next.iter().take_while(|n| self.still(n)).find_map(|n| self.past.after(&n.id))).flatten());
        // Nothing after the last step changes the solids any more, so they are those of the file.
        let want = want.or_else(|| next.iter().all(|n| self.still(n)).then(|| self.past.now()));
        let lost = want.as_ref().map_or(0, |w| w.1.len());
        let skins = self.skins;
        if let Some(w) = &want { self.skins = w.2; }
        // With nothing at all to compare there is no state. A single body that cannot be read leaves the others to go by.
        self.missing = lost;
        let mut want = want.filter(|w| lost == 0 || !w.0.is_empty()).map(|w| self.alive(w.0));
        if want.is_none() { self.missing = 0; }
        // Fusion stores no solid after a body was removed, but then it is clear what is left.
        let mut gone = None;
        if want.is_none() && self.sure && let Op::DeleteBodies(d) = &f.definition.operation {
            let ids: Vec<BodyId> = target(&d.bodies).iter().flat_map(|p| p.resolved.iter().flatten()).filter_map(|r| if let EntityRef::Body(b) = r { Some(b.clone()) } else { None }).collect();
            if ids.iter().all(|i| self.was.iter().any(|w| w.id == *i)) && !ids.is_empty() { want = Some(self.was.iter().filter(|w| !ids.contains(&w.id)).cloned().collect()); gone = Some(ids); }
        }
        if let Some(w) = &want && self.sure && self.missing == 0 && self.same(&self.built.clone(), w) {
            // It changes nothing that can be seen in the solid.
            self.was = w.clone();
            let why = if self.skins != skins || self.skins > 0 && w.is_empty() { word!("It makes or changes a surface without a volume. Parts here have solids only.") } else if let Op::DeleteBodies(_) = &f.definition.operation { word!("What it takes away is not there any more.") } else { word!("It does not change the solid.") };
            return self.report.add(&name, How::Left(why.into()));
        }
        // A solid that was brought into the file has no steps there either. It is the same here: an exact solid.
        if let Op::Stored { .. } = &f.definition.operation && let Some(w) = &want && self.bring(&name, w) {
            self.sure = true;
            return self.report.add(&name, if self.missing > 0 { How::Unsure } else { How::Same });
        }
        // Without knowing that the ground is right, nothing can be told about what stands on it.
        // But if this one leads to the solid in the file, the ones before it were right as well.
        let done = self.say(f, gone, want.as_deref(), &name).map_err(|e| if self.sure || want.is_none() { e } else { word!("The step before it could not be checked.").into() });
        match (done, want) {
            (Ok(ids), Some(w)) => { self.made.insert(f.id.clone(), ids); self.was = self.alive(w); self.sure = true; self.report.add(&name, if self.missing > 0 { How::Unsure } else { How::Same }); }
            (Ok(ids), None) => { self.made.insert(f.id.clone(), ids); self.sure = false; self.report.add(&name, How::Unsure); }
            (Err(why), Some(w)) if let Some((n, of)) = self.some_edges(&name, &w) => { self.was = self.alive(w); self.sure = true; self.report.add(&name, How::Partly(String::from(say!("{n} of its {of} edges are built here, and the rest came as exact pieces of the file. {why}")))); }
            // Objects of FreeCAD stand beside each other. Where one only adds something, nothing before it has to go.
            (Err(why), Some(w)) if self.past.objects.is_some() && w.len() > self.bodies().len() && !self.bodies().is_empty() && self.bring(&name, &w) => { self.sure = true; self.report.add(&name, if let Op::Stored { .. } = &f.definition.operation { How::Same } else { How::Solid(why) }); }
            (Err(why), Some(w)) if self.piece(&name, &w) => { self.was = self.alive(w); self.sure = true; self.report.add(&name, How::Piece(why)); }
            (Err(why), Some(w)) => { let ok = self.fix(&name, &w); self.report.add(&name, match (ok, &f.definition.operation) { (true, Op::Stored { .. }) => How::Same, (true, _) => How::Solid(why), _ => How::Lost(why) }); }
            (Err(why), None) => { self.sure = false; self.report.add(&name, How::Lost(if let Op::Stored { .. } = &f.definition.operation { BROUGHT.into() } else { why })); }
        }
    }

    /// Whether a step leaves the solids as they are.
    fn still(&self, f: &Feature) -> bool {
        f.suppressed.as_ref().is_some_and(|s| self.sums.is(s)) || match &f.definition.operation { Op::Thread(t) => !t.spec.modeled.as_ref().is_some_and(|m| self.sums.is(m)), Op::Sketch(_) | Op::SpatialSketch(_) | Op::Datum(_) | Op::Mesh(_) => true, _ => false }
    }
    /// Tries all ways to say a step until one gives the right solid.
    fn say(&mut self, f: &Feature, gone: Option<Vec<BodyId>>, want: Option<&[Solid]>, name: &str) -> Result<Vec<u32>, String> {
        self.at = Some(f.id.clone());
        let kept = (self.part.clone(), self.built.clone());
        self.ahead = Some(want.map_or_else(|| self.past.now().0, |w| w.to_vec()));
        let mut ways: Vec<Way> = match &f.definition.operation {
            Op::Extrude(e) => {
                // A thin wall has the same setting here. Only what that cannot say is drawn as a wall.
                let l = self.extrude(e, want, name, &f.id, Walls::Own);
                let mut l = self.apart(l, &e.output, want);
                l.extend(self.two_walls(e));
                l.truncate(WAYS);
                if !l.is_empty() && let Ok(ids) = self.pass(&l, want, name) { return Ok(ids); }
                let l = self.extrude(e, want, name, &f.id, Walls::Told);
                self.apart(l, &e.output, want)
            }
            Op::Revolve(e) => { let l = self.revolve(e, want); self.apart(l, &e.output, want) }
            Op::Primitive(p) => { let l = self.primitive(p); self.apart(l, &p.output, want) }
            Op::Fillet(e) => self.fillet(e, want),
            Op::Chamfer(e) => self.chamfer(e, want),
            Op::Shell(e) => self.shell(e, want),
            Op::Hole(h) => self.hole(h, want),
            Op::Draft(d) => self.draft(d),
            Op::Combine(c) => self.combine(c),
            Op::Split(s) => self.split(s),
            Op::Pattern(p) => self.pattern(p, &f.id),
            Op::Rib(e) => self.rib(e, &f.id),
            Op::HelicalSweep(e) => { self.winds = true; let l = self.coil(e); self.apart(l, &e.output, want) }
            Op::Extract(x) => self.double(target(&x.source), want),
            Op::Sweep(s) => self.sweep(s, want),
            Op::Loft(l) => self.loft(l),
            Op::TransformBodies(t) if t.transformation.resolved.is_none() && matches!(t.transformation.steps[..], [TransformStep::Scale { .. }]) => self.grow(t),
            Op::TransformBodies(t) => self.shift(&t.bodies, t.transformation.resolved.as_ref(), matches!(t.mode, Some(TransformMode::Copy { .. })), want),
            Op::DeleteBodies(_) => self.without(&gone.unwrap_or_default(), want),
            // A mirror of SolidWorks that says nothing but its name can only be about whole bodies.
            Op::Native { .. } if want.is_some() && (name.contains("镜向") || name.contains("镜像") || name.to_lowercase().contains("mirror")) => self.mirrored(),
            _ => { self.take(kept.0, kept.1); return Err(NO_MATCH.into()); }
        };
        if ways.is_empty() && std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("{name}: no way to say {:?}", f.definition.operation); }
        let mut seen: Vec<Way> = vec![];
        ways.retain(|w| { let new = !seen.contains(w); if new { seen.push(w.clone()); } new });
        ways.truncate(WAYS);
        self.edged = if let Op::Fillet(_) | Op::Chamfer(_) = &f.definition.operation { ways.clone() } else { vec![] };
        let first = self.pass(&ways, want, name);
        let done = match (first, &f.definition.operation) {
            // What the words of the file did not lead to can still be seen in the solid.
            (Err(why), Op::Extrude(e)) if want.is_some() => {
                let more: Vec<Way> = self.measured(e, want.unwrap_or_default()).into_iter().filter(|w| !seen.contains(w)).collect();
                let more = self.apart(more, &e.output, want);
                let begun = self.pace.now();
                let r = if more.is_empty() { Err(why) } else { self.pass(&more, want, name).inspect(|_| self.seen.push(name.into())).map_err(|_| why) };
                // It may be a thin wall without a mark that says so.
                match r {
                    Err(why) if self.pace.since(begun) < EACH / 4 => {
                        let l = self.extrude(e, want, name, &f.id, Walls::Guessed);
                        let mut l = self.apart(l, &e.output, want);
                        l.truncate(WAYS);
                        if l.is_empty() { Err(why) } else { self.pass(&l, want, name).map_err(|_| why) }
                    }
                    r => r,
                }
            }
            (r, _) => r,
        };
        done.map_err(|why| { self.take(kept.0, kept.1); why })
    }
    /// Tries ways in their order. The first one that gives the solids of the file is taken.
    fn pass(&mut self, ways: &[Way], want: Option<&[Solid]>, name: &str) -> Result<Vec<u32>, String> {
        if ways.is_empty() { return Err(word!("What it refers to could not be found here, or it is a form of this step that has no match.").into()); }
        let (mut worst, mut best) = (None, None);
        let (pace, engine, part, own) = (self.pace.clone(), self.engine.clone(), self.part.clone(), name.to_string());
        let kind = usize::from(!self.edged.is_empty());
        let (begun, most) = (self.pace.now(), if self.futile[kind] > FUTILE { EACH / 4 } else { EACH });
        let mut race = Race::new(&pace, ways.len(), most, move |i, say, cancel| {
            let (engine, part, w, name, how) = (engine.clone(), part.clone(), ways[i].clone(), own.clone(), Order { cancel, brief: true, ..Order::default() });
            let sorry = say.clone();
            if std::thread::Builder::new().stack_size(16 << 20).spawn(move || { let _ = say.send((i, tried(&engine, &part, &w, &name, &how))); }).is_err() { let _ = sorry.send((i, None)); }
        });
        loop {
            let Some((p, ids, b)) = race.next() else { if race.slow { worst.get_or_insert(TOO_LONG.into()); } break };
            if let Some(why) = ids.iter().find_map(|i| match &b.step(*i)?.is { Is::Fails(f) => Some(f.why.clone()), Is::Fine => None, _ => Some(word!("It needs a step that is not there").into()) }) { if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("{name}: {why:?}"); } worst.get_or_insert(why); continue; }
            let fits = match want { None => Some(vec![]), Some(w) if self.same(&b, w) => (!self.astray(&p, &b, &ids, w)).then(Vec::new), Some(w) => self.eaten(&b, w) };
            if let Some(gone) = fits { self.spent.extend(gone); self.take(p, b); return Ok(ids); }
            if std::env::var_os("EXCHANGE_LOUD").is_some() { self.tell(name, &p, &ids, &b, want.unwrap_or_default()); }
            best.get_or_insert(());
        }
        drop(race);
        if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("{name}: {} ways came to nothing in {:.1} of {:.1} s", ways.len(), self.pace.since(begun).as_secs_f64(), most.as_secs_f64()); }
        self.futile[kind] += self.pace.since(begun);
        Err(match (best, worst) { (Some(()), _) => word!("The same step gives another solid here.").into(), (None, Some(w)) => w.into(), _ => word!("It could not be built.").into() })
    }

    /// For looking into a step that came out different.
    fn tell(&mut self, name: &str, p: &Part, ids: &[u32], b: &Built, want: &[Solid]) {
        let said: Vec<String> = ids.iter().filter_map(|i| p.step(*i)).map(|s| format!("{:?}", s.does).chars().take(420).collect()).collect();
        eprintln!("{name}: {said:?}");
        // Only what differs.
        let (mut here, mut file): (Vec<Measure>, Vec<Measure>) = (b.bodies.iter().filter_map(|b| self.measure(b)).collect(), want.iter().filter_map(|s| Measure::of(&s.body).ok()).collect());
        here.retain(|h| if let Some(i) = file.iter().position(|f| f.same(h)) { file.swap_remove(i); false } else { true });
        for m in here { eprintln!("   here {m:.6?}"); }
        for m in file { eprintln!("   file {m:.6?}"); }
        let faces = |l: Vec<&kern_occt::Body>| -> Vec<(String, f64, kern_math::Aabb3)> { l.iter().filter_map(|b| b.faces().ok()).flatten().map(|f| (match f.kind { kern_script::kernel::FaceKind::Flat { .. } => word!("Flat").into(), k => format!("{k:.4?}") }, f.area, f.bounds)).collect() };
        let (here, file) = (faces(b.bodies.iter().map(|b| &b.body).collect()), faces(want.iter().map(|w| &w.body).collect()));
        let before = faces(self.built.bodies.iter().map(|b| &b.body).collect());
        let same = |a: &(String, f64, kern_math::Aabb3), b: &(String, f64, kern_math::Aabb3)| (a.1 - b.1).abs() < 1e-3 * (1.0 + a.1) && a.2.min.dist(b.2.min) < 0.01 && a.2.max.dist(b.2.max) < 0.01;
        for (who, l, o) in [("before", &before, &file), (code("file, new"), &file, &before), ("here", &here, &file), ("file", &file, &here)] { for f in l.iter().filter(|f| !o.iter().any(|g| same(f, g))).take(24) { let (a, z) = (f.2.min, f.2.max); eprintln!("      {who} {} area {:.3}, from {:.3} {:.3} {:.3} to {:.3} {:.3} {:.3}", f.0, f.1, a.x, a.y, a.z, z.x, z.y, z.z); } }
    }

    /// Adds the solids that were not there before as they are, beside what the steps have made.
    fn bring(&mut self, name: &str, want: &[Solid]) -> bool {
        let mut left: Vec<Solid> = want.to_vec();
        for b in self.built.bodies.clone() {
            let Some(m) = self.measure(&b) else { return false };
            let Some(i) = left.iter().position(|s| Measure::of(&s.body).is_ok_and(|n| n.same(&m))) else { return false };
            left.remove(i);
        }
        let Ok(t) = text(&left) else { return false };
        let mut p = self.part.clone();
        let id = p.add(Does::File(st::File { name: format!("{name}.step"), data: Arc::new(t), seen: true }));
        let label = p.free_name(name);
        if let Some(s) = p.step_mut(id) { s.name = label; s.note = BROUGHT.into(); }
        let Some(b) = self.build(&p) else { return false };
        if !self.same(&b, want) { return false; }
        self.take(p, b);
        self.was = want.to_vec();
        true
    }

    /// The same for some bodies only, where the others are right and have nothing to do with these.
    fn fix_some(&mut self, name: &str, want: &[Solid]) -> bool {
        let mut left: Vec<Solid> = want.to_vec();
        let mut right: Vec<(u32, bool)> = vec![];
        for b in self.built.bodies.clone() {
            let Some(m) = self.measure(&b) else { return false };
            let i = left.iter().position(|s| Measure::of(&s.body).is_ok_and(|n| n.same(&m)));
            if let Some(i) = i { left.remove(i); }
            right.push((b.id.step, i.is_some()));
        }
        if right.iter().all(|r| !r.1) || left.is_empty() { return false; }
        // Steps that use each other hang together. Drawings and planes serve many and join nothing.
        let mut p = self.part.clone();
        let mut sets: HashMap<u32, u32> = p.steps.iter().filter(|s| !s.off && !matches!(s.does, Does::Sketch(_) | Does::Plane(_) | Does::Curve(_) | Does::Meet(_) | Does::Bridge(_))).map(|s| (s.id, s.id)).collect();
        for s in &p.steps { for u in s.uses() { if let (Some(a), Some(b)) = (sets.get(&s.id).copied(), sets.get(&u).copied()) && a != b { for v in sets.values_mut() { if *v == b { *v = a; } } } } }
        let of = |good: bool| -> BTreeSet<u32> { right.iter().filter(|r| r.1 == good).filter_map(|r| sets.get(&r.0).copied()).collect() };
        let (good, wrong) = (of(true), of(false));
        if !good.is_disjoint(&wrong) { return false; }
        for s in &mut p.steps { if sets.get(&s.id).is_some_and(|k| wrong.contains(k)) { Arc::make_mut(s).off = true; } }
        let Ok(t) = text(&left) else { return false };
        let id = p.add(Does::File(st::File { name: format!("{name}.step"), data: Arc::new(t), seen: true }));
        let label = p.free_name(&plain!("Solid after {name}"));
        if let Some(s) = p.step_mut(id) { s.name = label; s.note = SOLID.into(); }
        let Some(b) = self.build(&p) else { return false };
        if !self.same(&b, want) { return false; }
        self.take(p, b);
        (self.was, self.sure) = (want.to_vec(), true);
        true
    }
    /// Goes on with the exact solids of the file. What made the solids before stays in the list, switched off.
    fn fix(&mut self, name: &str, want: &[Solid]) -> bool {
        if self.past.objects.is_some() && self.fix_some(name, want) { return true; }
        let list = want.to_vec();
        let mut p = self.part.clone();
        let mut off: BTreeSet<u32> = BTreeSet::new();
        for s in &mut p.steps {
            let on_off = !s.uses().is_disjoint(&off);
            if on_off || !matches!(s.does, Does::Sketch(_) | Does::Plane(_) | Does::Curve(_) | Does::Meet(_) | Does::Bridge(_)) { off.insert(s.id); if !s.off { Arc::make_mut(s).off = true; } }
        }
        if !list.is_empty() {
            let Ok(t) = text(&list) else { return false };
            let id = p.add(Does::File(st::File { name: format!("{name}.step"), data: Arc::new(t), seen: true }));
            let label = p.free_name(&plain!("Solid after {name}"));
            if let Some(s) = p.step_mut(id) { s.name = label; s.note = SOLID.into(); }
        }
        let Some(b) = self.build(&p) else { return false };
        let missing = std::mem::take(&mut self.missing);
        let ok = self.same(&b, want);
        if !ok && std::env::var_os("EXCHANGE_LOUD").is_some() {
            for s in &b.steps { if let Is::Fails(f) = &s.is { eprintln!("the solid after {name}: {}", f.why.english()); } }
            for w in want { eprintln!("  wanted {:?}", Measure::of(&w.body).ok()); }
            for h in &b.bodies { eprintln!("  built  {:?}", Measure::of(&h.body).ok()); }
        }
        self.missing = missing;
        self.take(p, b);
        (self.was, self.sure) = (want.to_vec(), ok);
        ok
    }

    // ---- what a step works on ----
    /// The body that stands where one of the file was before this step.
    fn body(&mut self, id: &BodyId) -> Option<Name> {
        let m = Measure::of(&self.was.iter().find(|w| w.id == *id)?.body).ok()?;
        let all = self.built.bodies.clone();
        all.iter().find(|b| self.measure(b).is_some_and(|k| k.same(&m))).map(|b| b.id)
    }
    fn named(&mut self, l: &[Picked]) -> Vec<Name> {
        let ids: Vec<BodyId> = l.iter().flat_map(|p| p.resolved.iter().flatten()).filter_map(|r| if let EntityRef::Body(b) = r { Some(b.clone()) } else { None }).collect();
        let mut v: Vec<Name> = ids.iter().filter_map(|i| self.body(i)).collect();
        // FreeCAD names the object that made them.
        for f in l.iter().filter(|p| p.resolved.is_none()).filter_map(|p| match &p.target {
            PickTarget::FeatureResult(f) => Some(f.clone()),
            // of a body it is the last step that left a solid
            PickTarget::ContainerResult(c) => self.ir.design.containers.iter().find(|x| x.id() == c).and_then(|x| x.built()).and_then(|l| l.iter().rev().filter_map(|m| if let Member::Feature(f) = m { Some(f) } else { None }).find(|f| !self.past.of(f).is_empty()).cloned()),
            _ => None,
        }).collect::<Vec<_>>() {
            for w in self.past.of(&f) {
                let Ok(m) = Measure::of(&w.body) else { continue };
                let all = self.built.bodies.clone();
                if let Some(b) = all.iter().find(|b| !v.contains(&b.id) && self.measure(b).is_some_and(|k| k.same(&m))) { v.push(b.id); }
            }
        }
        v
    }
    /// Flat faces square to `n`, with how far along it they are from `o`.
    fn across(&self, o: Vec3, n: Vec3) -> Vec<(f64, Face)> {
        let mut v = vec![];
        for b in &self.built.bodies { for (i, l) in lies(&b.body).unwrap_or_default().iter().enumerate() { if let Sits::Plane { o: p, n: m } = l.sits && m.cross(n).norm() < 1e-7 && let Some(Pick::Face(f)) = pick_face(b, i) { v.push(((p - o).dot(n), f)); } } }
        v
    }
    /// The faces that lie on the surface a pick remembers.
    fn faces(&self, p: &Picked) -> Vec<Face> {
        let Some(w) = &p.witness else { return vec![] };
        let mut v: Vec<(f64, Face)> = vec![];
        for b in &self.built.bodies {
            for (i, l) in lies(&b.body).unwrap_or_default().iter().enumerate() {
                let (hit, far) = match (&w.surface, l.sits) {
                    (Some(InlineSurface::Plane(s)), Sits::Plane { o, n }) => { let (p, m) = (point3(s.origin()), vec3(s.frame().axis().as_raw())); (m.cross(n).norm() < 1e-6 && (o - p).dot(n).abs() < 1e-5, l.rim.iter().map(|q| q.dist(p)).fold(f64::INFINITY, f64::min)) }
                    (Some(InlineSurface::Cylinder(s)), Sits::Cylinder { o, axis, r }) => { let (p, m) = (point3(s.origin()), vec3(s.frame().axis().as_raw())); ((r - s.radius().get()).abs() < 1e-5 && m.cross(axis).norm() < 1e-6 && (o - p).cross(axis).norm() < 1e-5, l.rim.iter().map(|q| q.dist(p)).fold(f64::INFINITY, f64::min)) }
                    _ => (false, 0.0),
                };
                if hit && let Some(Pick::Face(f)) = pick_face(b, i) { v.push((far, f)); }
            }
        }
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v.into_iter().map(|f| f.1).collect()
    }
    /// Every edge with the way it runs.
    fn rims(&self) -> Vec<(usize, usize, Vec<Vec3>)> { self.built.bodies.iter().enumerate().flat_map(|(b, s)| (0..s.body.edges().map_or(0, |e| e.len())).map(move |i| (b, i, trace(&s.body, i)))).collect() }
    fn edge(&self, b: usize, i: usize) -> Option<Pick> { pick_edge(&self.built.bodies[b], i) }
    fn edges(&self, l: &[Picked]) -> Vec<Pick> {
        let rims = self.rims();
        let mut v = vec![];
        for w in l.iter().filter_map(|p| p.witness.as_ref()) {
            let Some(p) = w.point.map(point3) else { continue };
            let far = |t: &[Vec3]| t.windows(2).map(|w| { let d = w[1] - w[0]; let k = if d.norm2() > 0.0 { ((p - w[0]).dot(d) / d.norm2()).clamp(0.0, 1.0) } else { 0.0 }; (w[0] + d * k).dist(p) }).fold(f64::INFINITY, f64::min);
            let Some((d, b, i)) = rims.iter().map(|(b, i, t)| (far(t), *b, *i)).min_by(|a, b| a.0.total_cmp(&b.0)) else { continue };
            if std::env::var_os("EXCHANGE_LOUD").is_some() { let t = &rims[rims.iter().position(|r| (r.0, r.1) == (b, i)).unwrap_or(0)].2; eprintln!("  edge asked at {:.3?} {:?}, {d:.4} from the one {:.3?} to {:.3?}", [p.x, p.y, p.z], w.endpoints.as_ref().map(|e| e.map(|e| { let p = point3(e); [p.x, p.y, p.z].map(|v| (v * 1e3).round() / 1e3) })), { let q = t[0]; [q.x, q.y, q.z] }, { let q = t[t.len() - 1]; [q.x, q.y, q.z] }); }
            if d < 0.05 && let Some(e) = self.edge(b, i) && !v.contains(&e) { v.push(e); }
        }
        v
    }
    /// The edges that are not there any more once the step is done.
    fn worn(&self, want: Option<&[Solid]>) -> Vec<Pick> {
        let Some(want) = want else { return vec![] };
        let want: Vec<&Solid> = solids_only(want);
        const NEAR: f64 = 0.02;
        let left: Vec<(kern_math::Aabb3, Vec<Vec3>)> = want.iter().flat_map(|w| (0..w.body.edges().map_or(0, |e| e.len())).map(move |i| (&w.body, i))).collect::<Vec<_>>().into_par_iter().map(|(b, i)| { let t = trace(b, i); (kern_math::Aabb3::from_points(t.iter().copied()).inflate(NEAR), t) }).collect();
        self.rims().into_par_iter().filter(|(_, _, t)| { let m = t[t.len() / 2]; let m = if t.len() == 2 { (t[0] + t[1]) * 0.5 } else { m }; !left.iter().any(|(x, l)| x.contains(m) && l.windows(2).any(|w| { let d = w[1] - w[0]; let k = if d.norm2() > 0.0 { ((m - w[0]).dot(d) / d.norm2()).clamp(0.0, 1.0) } else { 0.0 }; (w[0] + d * k).dist(m) < NEAR })) }).filter_map(|(b, i, _)| self.edge(b, i)).collect()
    }
    /// Those of `l` that lie deep in the new solid or well outside it over their whole length. An edge that only got shorter, or
    /// that now lies in a face, still has material on one side of it.
    fn gone(&self, l: &[Pick], want: Option<&[Solid]>) -> Vec<Pick> {
        const OFF: f64 = 4e-3;
        let Some(want) = want else { return vec![] };
        let want: Vec<&Solid> = solids_only(want);
        let deep = |p: Vec3| {
            let around: Vec<Vec3> = (0..8_u8).map(|k| { let s = |b: u8| if k >> b & 1 == 1 { OFF } else { -OFF }; p + Vec3::new(s(0), 0.93 * s(1), 1.07 * s(2)) }).collect();
            let each: Vec<Vec<bool>> = want.iter().map(|w| kern_occt::inside(&w.body, &around).unwrap_or_else(|_| vec![false; 8])).collect();
            let in_it = |k: usize| each.iter().any(|e| e[k]);
            (1..8).all(|k| in_it(k) == in_it(0))
        };
        let at = |t: &[Vec3], k: f64| { let x = k * (t.len() - 1) as f64; let i = (x as usize).min(t.len() - 2); t[i] + (t[i + 1] - t[i]) * (x - i as f64) };
        self.rims().into_par_iter().filter_map(|(b, i, t)| { let e = self.edge(b, i)?; (t.len() > 1 && l.contains(&e) && [0.5, 0.12, 0.88].iter().all(|k| deep(at(&t, *k)))).then_some(e) }).collect()
    }
    /// The radius of the round that stands at each of these edges in the new solids, where one can be told, and whether that
    /// round touches both flat faces of the edge.
    fn radii(&self, l: &[Pick], want: Option<&[Solid]>) -> Vec<Option<(f64, bool)>> {
        let Some(want) = want else { return vec![None; l.len()] };
        let same = |a: &Sits, b: &Sits| match (a, b) {
            (Sits::Cylinder { o, axis, r }, Sits::Cylinder { o: p, axis: x, r: s }) => (r - s).abs() < 1e-5 && axis.cross(*x).norm() < 1e-6 && (*p - *o).cross(*axis).norm() < 1e-4,
            (Sits::Torus { o, axis, major, minor }, Sits::Torus { o: p, axis: x, major: a, minor: b }) => (minor - b).abs() < 1e-5 && (major - a).abs() < 1e-5 && o.dist(*p) < 1e-4 && axis.cross(*x).norm() < 1e-6,
            _ => false,
        };
        let old: Vec<Sits> = self.built.bodies.iter().flat_map(|b| lies(&b.body).unwrap_or_default()).map(|l| l.sits).collect();
        let new: Vec<(Sits, kern_math::Aabb3)> = solids_only(want).into_iter().flat_map(|w| lies(&w.body).unwrap_or_default().into_iter().map(|l| l.sits).zip(w.body.faces().unwrap_or_default().iter().map(|f| f.bounds).collect::<Vec<_>>()).collect::<Vec<_>>())
            .filter(|(s, _)| matches!(s, Sits::Cylinder { .. } | Sits::Torus { .. }) && !old.iter().any(|o| same(o, s))).collect();
        let rims = self.rims();
        l.iter().map(|e| {
            let (b, i, t) = rims.iter().find(|(b, i, _)| self.edge(*b, *i).as_ref() == Some(e))?;
            let body = &self.built.bodies[*b].body;
            let flat: Vec<Vec3> = body.edges().ok()?.get(*i)?.faces.iter().filter_map(|f| if let kern_script::kernel::FaceKind::Flat { normal } = &body.faces().ok()?[*f].kind { Some(*normal) } else { None }).collect();
            let k = (t.len() - 1) / 2;
            let (m, way) = ((t[k] + t[k + 1]) * 0.5, (t[k + 1] - t[k]).normalized()?);
            new.iter().filter_map(|(s, room)| {
                let (d, r) = match s {
                    Sits::Cylinder { o, axis, r } if axis.cross(way).norm() < 1e-4 => ((m - *o).cross(*axis).norm(), *r),
                    Sits::Torus { o, axis, major, minor } => { let q = m - *o; let h = q.dot(*axis); (((q - *axis * h).norm() - major).hypot(h), *minor) }
                    _ => return None,
                };
                let both = flat.len() == 2 && if let Sits::Cylinder { o, .. } = s { flat.iter().all(|n| ((m - *o).dot(*n).abs() - r).abs() < 1e-4) } else { false };
                (d > r && d < 3.0 * r && room.inflate(0.05 * r + 1e-3).contains(m)).then_some((d - r, r, both))
            }).min_by(|a, b| b.2.cmp(&a.2).then(a.0.total_cmp(&b.0))).map(|x| ((x.1 * 1e6).round() / 1e6, x.2))
        }).collect()
    }
    /// All edges that go on smoothly from the ones given.
    /// Those of `l` that hang together with `e`.
    fn touching(&self, e: &Pick, l: &[Pick]) -> Vec<Pick> {
        let rims = self.rims();
        let all: Vec<(Pick, Vec3, Vec3)> = rims.iter().filter_map(|(b, i, t)| { let p = self.edge(*b, *i)?; l.contains(&p).then(|| (p, t[0], t[t.len() - 1])) }).collect();
        let mut row = vec![e.clone()];
        loop {
            let more: Vec<Pick> = all.iter().filter(|a| !row.contains(&a.0) && all.iter().any(|b| row.contains(&b.0) && [b.1, b.2].iter().any(|p| p.dist(a.1) < 1e-6 || p.dist(a.2) < 1e-6))).map(|a| a.0.clone()).collect();
            if more.is_empty() { return row; }
            row.extend(more);
        }
    }
    fn chained(&self, l: &[Pick]) -> Vec<Pick> {
        let rims = self.rims();
        let end = |t: &[Vec3], k: bool| if k { (t[0], (t[0] - t[1]).normalized()) } else { (t[t.len() - 1], (t[t.len() - 1] - t[t.len() - 2]).normalized()) };
        let mut on: Vec<usize> = (0..rims.len()).filter(|i| self.edge(rims[*i].0, rims[*i].1).is_some_and(|e| l.contains(&e))).collect();
        let mut k = 0;
        while k < on.len() {
            let (b, _, t) = &rims[on[k]];
            for side in [true, false] {
                let (p, Some(d)) = end(t, side) else { continue };
                for (j, (c, _, u)) in rims.iter().enumerate() {
                    if c != b || on.contains(&j) { continue; }
                    // The chords of an arc lean a little against its true direction.
                    if [true, false].iter().any(|s| { let (q, e) = end(u, *s); q.dist(p) < 1e-5 && e.is_some_and(|e| e.dot(d) < -0.99) }) { on.push(j); }
                }
            }
            k += 1;
        }
        on.into_iter().filter_map(|i| self.edge(rims[i].0, rims[i].1)).collect()
    }

    // ---- shapes of drawings ----
    fn shape(&self, sit: &Sit, r: &SketchRegion, regions: &Regions) -> Vec<st::Region> {
        let lines = self.outline(sit, r);
        regions.list.iter().filter(|q| { let p = q.point_inside(); lines.iter().filter(|[a, b]| (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)).count() % 2 == 1 }).map(app_engine::shape::remember).collect()
    }
    /// The border of a region in short straight pieces, in no order.
    fn outline(&self, sit: &Sit, r: &SketchRegion) -> Vec<[Point2; 2]> {
        let mut out = vec![];
        for u in r.outer.iter().chain(r.holes.iter().flatten()) {
            let Some(e) = self.ir.design.sketch_entities.iter().find(|e| e.id == u.entity) else { continue };
            let Some(c) = e.definition.solved_curve() else { continue };
            let ends = u.fragment.as_ref().and_then(|f| f.ends).map(|[a, b]| (a.get(), b.get()));
            let at = |u: f64, v: f64| sit.drawn.turn.at(u, v);
            match c {
                PlanarCurve::Line { start, end } => { let (a, b) = ends.unwrap_or((start.get(), end.get())); out.push([at(a.u, a.v), at(b.u, b.v)]); }
                PlanarCurve::Circle { center, radius } | PlanarCurve::Arc { center, radius, .. } => {
                    let (m, r) = (center.get(), radius.get());
                    let (mut a, mut b) = if let PlanarCurve::Arc { start, end, .. } = c { (start.get(), end.get()) } else { (0.0, std::f64::consts::TAU) };
                    if let Some((p, q)) = ends { (a, b) = ((p.v - m.v).atan2(p.u - m.u), (q.v - m.v).atan2(q.u - m.u)); }
                    while b <= a + 1e-12 { b += std::f64::consts::TAU; }
                    let on = |w: f64| at(m.u + r * w.cos(), m.v + r * w.sin());
                    for i in 0..96 { let w = |i: i32| a + (b - a) * f64::from(i) / 96.0; out.push([on(w(i)), on(w(i + 1))]); }
                }
                _ => {}
            }
        }
        out
    }
    /// The shapes whose space is filled or emptied by the step, looked at `hs` above the drawing.
    fn seen(&self, sit: &Sit, regions: &Regions, hs: &[f64], want: Option<&[Solid]>) -> Vec<st::Region> {
        let Some(want) = want else { return vec![] };
        let new = solids_only(want);
        let inside = |p: Vec3| (self.built.bodies.iter().any(|b| kern_occt::Occt.contains(&b.body, p).unwrap_or(false)), new.iter().any(|b| kern_occt::Occt.contains(&b.body, p).unwrap_or(false)));
        regions.list.par_iter().filter(|q| { let p = q.point_inside(); hs.iter().any(|h| { let (a, b) = inside(sit.frame.to_world(Vec3::new(p.x, p.y, *h))); a != b }) }).map(app_engine::shape::remember).collect()
    }
    /// The drawing behind a profile, and the shapes picked in it. `None` for the shapes when the file does not say which.
    fn profile(&mut self, p: &[Picked]) -> Vec<(Sit, Option<Vec<st::Region>>)> {
        let of = |t: &PickTarget| match t { PickTarget::Sketch(s) | PickTarget::SketchRegion { sketch: s, .. } | PickTarget::SketchLoopRegion { sketch: s, .. } => Some(s.clone()), PickTarget::Native { within: Some(NativeOwner::Sketch(s)) } => Some(s.clone()), _ => None };
        // FreeCAD may name the object that was drawn, and where `cadmpeg` leaves that out its own record says it.
        let object = match p {
            [] => self.past.objects.as_ref().and_then(|o| [code("Base"), code("Source"), code("Profile")].iter().find_map(|n| o.called(self.at.as_ref()?, n).next().cloned())),
            [one] if self.past.objects.is_some() => if let PickTarget::FeatureResult(f) = &one.target { Some(f.clone()) } else { None },
            _ => None,
        };
        let sketch = object.as_ref().and_then(|f| self.ir.design.features.iter().find(|g| g.id == *f)).and_then(|g| if let Op::Sketch(s) = &g.definition.operation { Some(s.clone()) } else { None });
        if let (Some(f), None) = (&object, &sketch) { return self.object(f).map(|s| (s, None)).into_iter().collect(); }
        let Some(id) = sketch.or_else(|| p.iter().find_map(|p| of(&p.target))) else {
            // Straight from a face: its outline becomes a drawing.
            let faces: Vec<Face> = p.first().map(|p| self.faces(p)).unwrap_or_default();
            return faces.into_iter().take(4).filter_map(|f| self.traced(f)).map(|s| (s, None)).collect();
        };
        let Some(sit) = self.sit(&id) else { return vec![] };
        let regions = sit.drawn.sketch.regions();
        let mut all = Some(vec![]);
        for q in p {
            match &q.target {
                PickTarget::SketchRegion { sketch, region } if *sketch == id => { let l = self.shape(&sit, region, &regions); if l.is_empty() { all = None; } if let Some(a) = &mut all { for r in l { if !a.contains(&r) { a.push(r); } } } }
                _ => all = None,
            }
        }
        vec![(sit, all)]
    }
    /// A drawing of the outline of a flat face.
    fn traced(&mut self, f: Face) -> Option<Sit> {
        let (b, i) = self.built.bodies.iter().enumerate().find_map(|(b, s)| s.faces.iter().position(|q| *q == f).map(|i| (b, i)))?;
        let body = self.built.bodies[b].body.clone();
        let Sits::Plane { o, n } = lies(&body).ok()?.get(i)?.sits else { return None };
        self.drawn_from(&body, i, On::Face(f), flat(o, n), word!("Outline of a face"))
    }
    /// The same for a flat object of FreeCAD that is no sketch: a rectangle, a copy of a drawing, letters.
    fn object(&mut self, f: &FeatureId) -> Option<Sit> {
        let body = self.past.sheet(f)?;
        let l = lies(&body).ok()?;
        let [one] = &l[..] else { return None };
        let Sits::Plane { o, n } = one.sits else { return None };
        let (on, frame) = self.on(o, n)?;
        let name = self.ir.design.features.iter().find(|g| g.id == *f).and_then(|g| g.name.clone()).unwrap_or_default();
        self.drawn_from(&body, 0, on, frame, &name)
    }
    fn drawn_from(&mut self, body: &kern_occt::Body, i: usize, on: On, frame: Frame, name: &str) -> Option<Sit> {
        let mut s = Sketch::new();
        let down = |p: Vec3| { let q = frame.to_local(p); Point2::new(q.x, q.y) };
        let mut ends: Vec<(Point2, app_sketch::PointId)> = vec![];
        for (k, e) in body.edges().ok()?.iter().enumerate().filter(|(_, e)| e.faces.contains(&i)) {
            let t = trace(body, k);
            let (a, m, z) = (down(t[0]), down(t[t.len() / 2]), down(t[t.len() - 1]));
            let mut end = |s: &mut Sketch, p: Point2| -> Option<app_sketch::PointId> { if let Some(q) = ends.iter().find(|q| q.0.dist(p) < 1e-6) { return Some(q.1); } let n = s.add_point(p).ok()?; ends.push((p, n)); Some(n) };
            match e.kind {
                kern_script::kernel::EdgeKind::Line { .. } => { let (a, z) = (end(&mut s, a)?, end(&mut s, z)?); s.line(a, z).ok()?; }
                kern_script::kernel::EdgeKind::Circle { center, r, .. } => {
                    let c = down(center);
                    let c = s.add_point(c).ok()?;
                    if a.dist(z) < 1e-6 { s.circle(c, r).ok()?; } else {
                        let o = s.point(c)?;
                        let ccw = (m - a).cross(z - m) > 0.0;
                        let _ = o;
                        let (a, z) = (end(&mut s, a)?, end(&mut s, z)?);
                        if ccw { s.arc(c, a, z).ok()?; } else { s.arc(c, z, a).ok()?; }
                    }
                }
                kern_script::kernel::EdgeKind::Other => return None,
            }
        }
        for p in s.entities().iter().flat_map(|e| e.what.points()).collect::<Vec<_>>() { s.set_fixed(p, true); }
        let step = self.helper(name, Does::Sketch(st::Sketch { on, draw: st::Drawing(s.clone()), ..Default::default() }))?;
        let plane = FrameValue { origin: cadmpeg_ir::scalar::FinitePoint3::new(raw(frame.origin()))?, x_axis: unit(frame.x())?, y_axis: unit(frame.y())?, z_axis: unit(frame.z())? };
        let turn = Turn::new(&plane, &frame)?;
        Some(Sit { step, drawn: Arc::new(Drawn { sketch: s, turn, lines: HashMap::new(), missing: vec![], left: 0, kept: 0 }), frame, plane })
    }

    fn result(&self, o: &SolidOutput) -> Blend {
        match &o.boolean {
            Some(Boolean::NewBody) => Blend::New,
            Some(Boolean::Apply { op, .. }) => match op { BooleanOp::Cut => Blend::Cut, BooleanOp::Intersect => Blend::Common, _ => Blend::Join },
            None => Blend::Join,
        }
    }

    // ---- the steps ----
    fn extrude(&mut self, e: &Extrude, want: Option<&[Solid]>, name: &str, id: &FeatureId, thin: Walls) -> Vec<Way> {
        let mut result = self.result(&e.output);
        // The other side of a cut: what lies around the drawing goes.
        if result == Blend::Cut && e.outside.as_ref().is_some_and(|o| self.sums.is(o)) { result = Blend::Common; }
        let lean = |m: &Self, a: Option<&cadmpeg_ir::design::dimension::Dimension<cadmpeg_ir::scalar::Angle>>| a.and_then(|a| m.sums.angle(a)).filter(|t| t.v.abs() > 1e-9);
        let taper = lean(self, e.draft.as_ref().and_then(|d| d.end.as_ref()));
        let other = lean(self, e.draft.as_ref().and_then(|d| d.start.as_ref()));
        let guess = thin == Walls::Guessed;
        let mut looks_at: Vec<(Sit, Option<Vec<st::Region>>, Option<Thin>)> = if thin == Walls::Own { self.own_walls(e, name, id) } else {
            let plain = |l: Vec<Sit>| l.into_iter().map(|s| (s, None, None));
            let mut l: Vec<_> = match self.walls(e, name) { Some(l) => plain(l).collect(), None => self.profile(target(&e.profile)).into_iter().map(|(s, p)| (s, p, None)).collect() };
            if guess { l.clear(); }
            if (guess || e.output.body.is_none() && l.len() == 1) && want.is_some() { l.extend(plain(self.maybe_walls(e, name, id, guess))); }
            l
        };
        let mut ways = vec![];
        for (sit, picked, wall) in looks_at.drain(..) {
            let before = ways.len();
            let mut d = vec3(sit.plane.z_axis.as_raw());
            match &e.direction { Some(ExtrudeDirection::ProfileNormal { reversed: Some(r) }) if self.sums.is(r) => d = -d, Some(ExtrudeDirection::Along { direction, .. }) => { let Some(v) = direction.resolved.as_ref().map(|v| vec3(v.as_raw())) else { continue }; if v.cross(d).norm() > 1e-7 { continue; } d = v; } _ => {} }
            let up = d.dot(sit.frame.z()) > 0.0;
            let off = match &e.origin { None | Some(ExtrudeOrigin::ProfilePlane) => None, Some(ExtrudeOrigin::Offset(o)) => self.sums.len(o), Some(ExtrudeOrigin::Plane(p)) => p.resolved.as_ref().map(|p| Said::plain((point3(p.origin) - sit.frame.origin()).dot(d))), Some(ExtrudeOrigin::Faces { faces, offset }) => target(faces).iter().find_map(|p| self.faces(p).first().copied()).and_then(|f| self.across(sit.frame.origin(), d).into_iter().find(|a| a.1 == f)).map(|a| a.0).or_else(|| target(faces).iter().find_map(|p| self.flat_pick(p)).filter(|f| f.1.cross(d).norm() < 1e-7).map(|f| (f.0 - sit.frame.origin()).dot(d))).map(|a| { let o = Said::plain(a); match offset.as_ref().and_then(|o| self.sums.len(o)) { Some(x) => o.plus(&x), None => o } }), _ => None }.filter(|o| o.v.abs() > 1e-9);
            let zero = off.clone().unwrap_or_else(|| Said::plain(0.0));
            // Each reach is a number, what the other side does, and whether it goes along `d`.
            let mut spans: Vec<(Num, To, bool)> = vec![];
            let mut span = |lo: Said, hi: Said| {
                let (lo, hi) = if lo.v > hi.v { (hi, lo) } else { (lo, hi) };
                if hi.v > 1e-9 { spans.push((hi.num(), if lo.v.abs() < 1e-9 { To::Far } else { To::Two(lo.minus().num()) }, true)); } else { spans.push((lo.minus().num(), if hi.v.abs() < 1e-9 { To::Far } else { To::Two(hi.num()) }, false)); }
            };
            let far = |m: &Self, l: &Limit<cadmpeg_ir::scalar::Length>| match l { Limit::AtOrigin => Some(Said::plain(0.0)), Limit::Amount(a) => m.sums.len(a), _ => None };
            let (mut open, mut both, mut late) = (vec![], false, None);
            match &e.span {
                Some(Span::Between { start, end }) if matches!((&**start, &**end), (Limit::ThroughAll, Limit::ThroughAll)) => both = true,
                Some(Span::Between { start, end }) => match (far(self, start), far(self, end)) {
                    (Some(a), Some(b)) => { let at_start = matches!(**start, Limit::AtOrigin); span(zero.plus(&a.minus()), zero.plus(&b)); if !at_start { span(zero.plus(&a), zero.plus(&b)); } if off.is_some() { span(zero.minus(), zero.minus().plus(&b)); } }
                    (a, b) => {
                        // An end at a plane or a face counts from the sketch, a number from where the shape begins.
                        let at = |m: &Self, l: &Limit<cadmpeg_ir::scalar::Length>| { let f = match l { Limit::ToPlane(c) => m.flat_of(c), Limit::ToGeometry { target: t, .. } => target(t).iter().find_map(|p| m.flat_pick(p)), _ => None }?; let k = f.1.dot(d); (k.abs() > 1e-9).then(|| Said::plain((f.0 - sit.frame.origin()).dot(f.1) / k)) };
                        let (lo, hi) = (a.map(|a| zero.plus(&a.minus())).or_else(|| at(self, start)), b.map(|b| zero.plus(&b)).or_else(|| at(self, end)));
                        if let (Some(lo), Some(hi)) = (&lo, &hi) && (lo.v - hi.v).abs() > 1e-9 { if off.is_some() || !matches!(**start, Limit::AtOrigin) { span(lo.clone(), hi.clone()); } else { late = Some((lo.clone(), hi.clone())); } }
                        open.push(&**end);
                    }
                },
                Some(Span::Symmetric { amount: Some(a), measure, .. }) => if let Some(a) = self.sums.len(a) { let (each, whole) = (a.times(2.0), a.clone()); for s in if *measure == Some(SymmetricMeasure::Total) { [whole, each] } else { [each, whole] } { spans.push((s.num(), To::Both, true)); } },
                _ => {}
            }
            if both { for way in [true, false] { spans.push((Num::from(10.0), To::Through, way)); } }
            if !open.is_empty() || spans.is_empty() {
                for l in &open { if matches!(l, Limit::ThroughAll) { for way in [true, false] { spans.push((Num::from(10.0), To::Through, way)); } } }
                // Up to a face: the one that is meant first, then all that lie across the way.
                let meant: Vec<Face> = open.iter().filter_map(|l| if let Limit::ToGeometry { target: t, .. } = l { Some(target(t)) } else { None }).flatten().flat_map(|p| self.faces(p)).collect();
                let mut all: Vec<(f64, Face)> = self.across(sit.frame.origin(), d).into_iter().filter(|a| a.0.abs() > 1e-6).collect();
                all.sort_by(|a, b| (!meant.contains(&a.1), a.0 < 0.0, a.0.abs()).partial_cmp(&(!meant.contains(&b.1), b.0 < 0.0, b.0.abs())).unwrap_or(std::cmp::Ordering::Equal));
                let mut hs: Vec<f64> = vec![];
                for (h, f) in all { if hs.iter().any(|x| (x - h).abs() < 1e-6) { continue; } hs.push(h); spans.push((Said::plain(h.abs()).num(), To::Face(f), h > 0.0)); }
                // The end may also be seen in the solid that comes out.
                for w in want.map(solids_only).unwrap_or_default() { for l in lies(&w.body).unwrap_or_default() { if let Sits::Plane { o, n } = l.sits && n.cross(d).norm() < 1e-7 { let h = (o - sit.frame.origin()).dot(d); if h.abs() > 1e-6 && !hs.iter().any(|x| (x - h).abs() < 1e-6) { hs.push(h); spans.push((Said::plain(h.abs()).num(), To::Far, h > 0.0)); } } } }
            }
            if let Some((lo, hi)) = late { let (lo, hi) = if lo.v > hi.v { (hi, lo) } else { (lo, hi) }; if hi.v > 1e-9 { spans.push((hi.num(), if lo.v.abs() < 1e-9 { To::Far } else { To::Two(lo.minus().num()) }, true)); } else { spans.push((lo.minus().num(), if hi.v.abs() < 1e-9 { To::Far } else { To::Two(hi.num()) }, false)); } }
            let regions = sit.drawn.sketch.regions();
            // Where to look for a change: at a few heights along the way.
            let v = self.part.values();
            let mut looks: Vec<f64> = vec![];
            for (h, to, along) in spans.iter().take(4) { let h = v.num(h).unwrap_or(1.0); let s = if *along == up { 1.0 } else { -1.0 }; for k in [0.02, 0.3, 0.7, 0.98] { looks.push(s * h * k * if *to == To::Both { 0.5 } else { 1.0 }); if *to == To::Both { looks.push(-s * h * k * 0.5); } } }
            let guess = if wall.is_none() && (picked.is_none() || regions.list.len() > 1) { self.seen(&sit, &regions, &looks, want) } else { vec![] };
            let mut shapes: Vec<Vec<st::Region>> = picked.into_iter().filter(|p| !p.is_empty()).collect();
            if !guess.is_empty() && !shapes.contains(&guess) { shapes.push(guess); }
            shapes.push(vec![]);
            let tapers: Vec<Num> = match &taper { None => vec![Num::from(0.0)], Some(t) => vec![t.num(), t.minus().num()] };
            for s in &shapes { for (h, to, along) in &spans { for t in &tapers {
                let up = *along == up;
                // A cut goes down by itself, everything else up.
                let flip = if result == Blend::Cut { up } else { !up };
                ways.push(vec![Does::Extrude(st::Extrude { of: sit.step, shapes: s.clone(), h: h.clone(), to: to.clone(), flip, taper: t.clone(), result: result.clone(), ..Default::default() })]);
            } } }
            // Two sides with a draft or an end of their own are two shapes.
            if both || other.is_some() {
                let sides: Vec<(Num, To, bool)> = if both { spans.iter().take(2).cloned().collect() } else if let Some(Span::Between { start, end }) = &e.span && let (Some(a), Some(b)) = (far(self, start), far(self, end)) { vec![(b.num(), To::Far, b.v > 0.0), (a.num(), To::Far, a.v < 0.0)] } else { vec![] };
                if let [a, b] = &sides[..] {
                    let mut pairs = vec![];
                    for s in &shapes { for (k, m) in [(1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
                        let one = |(h, to, along): &(Num, To, bool), t: &Option<Said>, k: f64, result: Blend| { let up = *along == up; Does::Extrude(st::Extrude { of: sit.step, shapes: s.clone(), h: h.clone(), to: to.clone(), flip: if result == Blend::Cut { up } else { !up }, taper: t.as_ref().map_or(Num::from(0.0), |t| if k < 0.0 { t.minus() } else { t.clone() }.num()), result, ..Default::default() }) };
                        pairs.push(vec![one(a, &taper, k, result.clone()), one(b, &other, m, if result == Blend::New { Blend::Join } else { result.clone() })]);
                        if taper.is_none() && other.is_none() { break; }
                    } }
                    ways.splice(0..0, pairs);
                }
            }
            // a wall along the lines is a setting of the step itself
            if let Some(w) = &wall { for d in ways[before..].iter_mut().flatten() { if let Does::Extrude(e) = d { w.put(e); } } }
            let turned: Vec<Way> = ways.iter().filter(|w| w.len() == 1).filter(|w| !matches!(&w[0], Does::Extrude(e) if matches!(e.to, To::Both | To::Face(_)))).cloned().map(|mut w| { if let Does::Extrude(e) = &mut w[0] { e.flip = !e.flip; } w }).collect();
            ways.extend(turned);
        }
        ways
    }

    fn revolve(&mut self, e: &Revolve, want: Option<&[Solid]>) -> Vec<Way> {
        let result = self.result(&e.output);
        let mut ways = vec![];
        let said = e.axis.as_ref().and_then(|a| self.axis_of(a));
        let deg = |m: &Self, l: &Limit<cadmpeg_ir::scalar::Angle>| match l { Limit::Amount(a) => m.sums.angle(a), Limit::AtOrigin => Some(Said::plain(0.0)), _ => None };
        let angle = match &e.span { None => Some(Said::plain(360.0)), Some(Span::Between { start, end }) => deg(self, end).filter(|_| matches!(**start, Limit::AtOrigin)), Some(Span::Symmetric { amount: Some(a), measure, .. }) => self.sums.angle(a).map(|a| if *measure == Some(SymmetricMeasure::Total) { a } else { a.times(2.0) }).filter(|a| a.v.abs() >= 360.0 - 1e-9), _ => None };
        let Some(angle) = angle.filter(|a| a.v.abs() > 1e-9) else { return ways };
        // a wall along the lines
        let walls = if let Some(BodyForm::Thin(w)) = &e.output.body { self.turned_walls(target(&e.profile), &w.thickness) } else { vec![] };
        for (sit, wall) in walls {
            let axes: Vec<Axis> = match said { Some((o, d)) => self.line(&sit, o, d).into_iter().collect(), None => self.spindles(&sit, want) };
            let full = angle.v.abs() >= 360.0 - 1e-9;
            for axis in axes { for flip in if full { &[false][..] } else { &[false, true] } { let mut r = st::Revolve { of: sit.step, axis: axis.clone(), angle: angle.num(), flip: *flip, result: result.clone(), ..Default::default() }; wall.turn(&mut r); ways.push(vec![Does::Revolve(r)]); } }
        }
        for (sit, picked) in self.profile(target(&e.profile)) {
            let axes: Vec<Axis> = match said { Some((o, d)) => self.line(&sit, o, d).into_iter().collect(), None => self.spindles(&sit, want) };
            let regions = sit.drawn.sketch.regions();
            let mut shapes: Vec<Vec<st::Region>> = picked.into_iter().filter(|p| !p.is_empty()).collect();
            let guess = self.seen(&sit, &regions, &[0.0, 1e-3, -1e-3], want);
            if !guess.is_empty() && !shapes.contains(&guess) { shapes.push(guess); }
            shapes.push(vec![]);
            let full = angle.v.abs() >= 360.0 - 1e-9;
            for axis in &axes { for shapes in &shapes { for flip in if full { &[false][..] } else { &[false, true] } { ways.push(vec![Does::Revolve(st::Revolve { of: sit.step, shapes: shapes.clone(), axis: axis.clone(), angle: angle.num(), flip: *flip, result: result.clone(), ..Default::default() })]); } } }
        }
        ways
    }
    /// The lines a drawing could be turned about, when the file does not say which: round walls of the solid that comes out have it.
    fn spindles(&mut self, sit: &Sit, want: Option<&[Solid]>) -> Vec<Axis> {
        let mut l: Vec<(f64, Vec3, Vec3)> = vec![];
        for b in want.unwrap_or_default() { for s in lies(&b.body).unwrap_or_default() { if let Sits::Cylinder { o, axis, .. } = s.sits {
            let (a, u) = (sit.frame.to_local(o), sit.frame.dir_to_local(axis));
            if a.z.abs() > 1e-5 || u.z.abs() > 1e-7 { continue; }
            match l.iter_mut().find(|q| q.2.cross(axis).norm() < 1e-7 && (q.1 - o).cross(axis).norm() < 1e-5) { Some(q) => q.0 += 1.0, None => l.push((1.0, o, axis)) }
        } } }
        l.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut out: Vec<Axis> = l.into_iter().take(4).filter_map(|(_, o, d)| self.line(sit, o, d)).collect();
        // Without one it is a line of the drawing, most likely one that is only a help.
        let s = &sit.drawn.sketch;
        let mut lines: Vec<(bool, u32)> = s.entities().iter().filter(|e| e.what.is_line()).map(|e| (!e.help, e.id.number())).collect();
        lines.sort();
        for (_, n) in lines.into_iter().take(12) { let a = Axis::Line((sit.step, n)); if !out.contains(&a) { out.push(a); } }
        out
    }
    /// A line of a drawing that lies on an axis. If there is none, one is drawn.
    fn line(&mut self, sit: &Sit, o: Vec3, d: Vec3) -> Option<Axis> {
        let (a, u) = (sit.frame.to_local(o), sit.frame.dir_to_local(d));
        if a.z.abs() > 1e-5 || u.z.abs() > 1e-7 { return None; }
        let (a, u) = (Point2::new(a.x, a.y), Point2::new(u.x, u.y));
        let far = |p: Point2| (p - a).cross(u).abs();
        for (axis, v) in [(Axis::X, Vec3::X), (Axis::Y, Vec3::Y), (Axis::Z, Vec3::Z)] { if v.cross(d).norm() < 1e-9 && (o - sit.frame.origin()).cross(v).norm() < 1e-7 { return Some(axis); } }
        let s = &sit.drawn.sketch;
        for e in s.entities() { if e.what.is_line() && let Some([p, q]) = e.what.ends() && let (Some(p), Some(q)) = (s.point(p), s.point(q)) && far(p) < 1e-6 && far(q) < 1e-6 { return Some(Axis::Line((sit.step, e.id.number()))); } }
        let mut s = s.clone();
        let (p, q) = (s.add_point(a).ok()?, s.add_point(a + u * 10.0).ok()?);
        let l: EntityId = s.line(p, q).ok()?;
        s.set_help(l, true);
        for p in [p, q] { s.set_fixed(p, true); }
        let mut part = self.part.clone();
        if let Does::Sketch(k) = &mut part.step_mut(sit.step)?.does { k.draw.0 = s; }
        let b = self.build(&part)?;
        self.take(part, b);
        Some(Axis::Line((sit.step, l.number())))
    }

    fn primitive(&mut self, p: &Primitive) -> Vec<Way> {
        let mut ways = self.primitive_at(p);
        // What belongs to a group in FreeCAD keeps its shape in the middle, and only the group says where it is.
        if self.past.objects.is_some() && p.placement.is_some() { ways.extend(self.primitive_at(&Primitive { placement: None, ..p.clone() })); }
        ways
    }
    fn primitive_at(&mut self, p: &Primitive) -> Vec<Way> {
        let result = self.result(&p.output);
        let (o, x, y, z) = match p.placement.as_ref().map(|c| c.resolved.clone()) {
            // It says nothing when it stands in the middle.
            None => (Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z),
            Some(Some(f)) => (point3(f.origin), vec3(f.x_axis.as_raw()), vec3(f.y_axis.as_raw()), vec3(f.z_axis.as_raw())),
            Some(None) => return vec![],
        };
        let Some((on, frame)) = self.on(o, z) else { return vec![] };
        let c = frame.to_local(o);
        let up = frame.z().dot(z) > 0.0;
        let flips = |r: &Blend| { let a = if *r == Blend::Cut { up } else { !up }; [a, !a] };
        let radius = |m: &Self, r: &Option<RadialDimension<cadmpeg_ir::scalar::PositiveLength>>| match r { Some(RadialDimension::Radius(d)) => m.sums.len(d).map(|r| r.times(2.0)), Some(RadialDimension::Diameter(d)) => m.sums.len(d), None => None };
        match &p.shape {
            PrimitiveShape::Box { size } => {
                let [Some(a), Some(b), Some(h)] = size.each_ref().map(|d| d.as_ref().and_then(|d| self.sums.len(d))) else { return vec![] };
                let (u, v) = (frame.dir_to_local(x), frame.dir_to_local(y));
                // Which side of the block runs level in the plane.
                let (u, v, w, l) = if u.y.abs() < 1e-9 { (u.x, v.y, a, b) } else if u.x.abs() < 1e-9 { (v.x, u.y, b, a) } else { return vec![] };
                let mid = |c: f64, s: f64, d: &Said| Said::plain(c).plus(&d.times(0.5 * s.signum()));
                let mut ways = vec![];
                for (x, y) in [(mid(c.x, u, &w), mid(c.y, v, &l)), (Said::plain(c.x), Said::plain(c.y))] { for flip in flips(&result) { for to in [To::Far, To::Both] { ways.push(vec![Does::Simple(st::Simple { on: on.clone(), shape: Outline::Rect, x: x.num(), y: y.num(), w: w.num(), l: l.num(), h: h.num(), to, flip, result: result.clone(), ..Default::default() })]); } } }
                ways
            }
            PrimitiveShape::Cylinder { radius: r, height: Some(h), .. } => {
                let (Some(d), Some(h)) = (radius(self, r), self.sums.len(h)) else { return vec![] };
                let mut ways = vec![];
                for to in [To::Far, To::Both] { for flip in flips(&result) { ways.push(vec![Does::Simple(st::Simple { on: on.clone(), shape: Outline::Circle, x: Said::plain(c.x).num(), y: Said::plain(c.y).num(), d: d.num(), h: h.num(), to: to.clone(), flip, result: result.clone(), ..Default::default() })]); } }
                ways
            }
            PrimitiveShape::Sphere { radius: r, .. } => { let Some(d) = radius(self, r) else { return vec![] }; vec![vec![Does::Solid(st::Solid { on, shape: st::Round3::Ball, x: Said::plain(c.x).num(), y: Said::plain(c.y).num(), z: Num::from(0.0), d: d.num(), result, ..Default::default() })]] }
            PrimitiveShape::Cone { radii: [a, b], height: Some(h), .. } => {
                let wide = |m: &Self, r: &Option<RadialDimension<cadmpeg_ir::scalar::NonNegativeLength>>| match r { Some(RadialDimension::Radius(d)) => m.sums.len(d).map(|r| r.times(2.0)), Some(RadialDimension::Diameter(d)) => m.sums.len(d), None => None };
                let (Some(a), Some(b), Some(h)) = (wide(self, a), wide(self, b), self.sums.len(h)) else { return vec![] };
                // It stands on the plane here and grows along it. One that points down there begins at its other end.
                let (low, d, d2) = if up { (Said::plain(0.0), a, b) } else { (h.times(-1.0), b, a) };
                vec![vec![Does::Solid(st::Solid { on, shape: st::Round3::Cone, x: Said::plain(c.x).num(), y: Said::plain(c.y).num(), z: low.num(), d: d.num(), d2: d2.num(), h: h.num(), result, ..Default::default() })]]
            }
            PrimitiveShape::Torus { radii: [a, b], .. } => { let (Some(d), Some(t)) = (radius(self, a), radius(self, b)) else { return vec![] }; vec![vec![Does::Solid(st::Solid { on, shape: st::Round3::Ring, x: Said::plain(c.x).num(), y: Said::plain(c.y).num(), z: Num::from(0.0), d: d.num(), d2: t.num(), result, ..Default::default() })]] }
            _ => vec![],
        }
    }

    fn fillet(&mut self, e: &Fillet, want: Option<&[Solid]>) -> Vec<Way> {
        let mut sets = vec![];
        for s in &e.sets {
            let FilletSet::Edges { edges, section, .. } = s else { return vec![] };
            let Some(FilletSize::Radius(r)) = &section.size else { return vec![] };
            let Some(r) = self.sums.len(r) else { return vec![] };
            sets.push((self.edges(target(edges)), Does::Round(st::Round { r: r.num(), ..Default::default() }), None));
        }
        self.blends(sets, want)
    }
    fn chamfer(&mut self, e: &Chamfer, want: Option<&[Solid]>) -> Vec<Way> {
        let mut sets = vec![];
        for s in &e.sets {
            let make = |r: Num, other: Option<Num>, angle: Option<Num>, turn: bool| Does::Chamfer(st::Chamfer { r, other, angle, turn, ..Default::default() });
            // the file does not always tell which side is which
            let (one, two) = match &s.size {
                Some(ChamferSize::Distance(d)) => { let Some(d) = self.sums.len(d) else { return vec![] }; (make(d.num(), None, None, false), None) }
                Some(ChamferSize::Distances { first: Some(a), second: Some(b) }) => { let (Some(a), Some(b)) = (self.sums.len(a), self.sums.len(b)) else { return vec![] }; (make(a.num(), Some(b.num()), None, false), Some(make(b.num(), Some(a.num()), None, false))) }
                Some(ChamferSize::DistanceAngle { distance: Some(d), angle: Some(a) }) => {
                    let (Some(d), Some(a)) = (self.sums.len(d), self.sums.angle(a)) else { return vec![] };
                    let of = |turn: bool| make(d.num(), None, Some(a.num()), turn);
                    if (a.v - 45.0).abs() < 1e-9 && a.sum.is_none() { (make(d.num(), None, None, false), Some(of(false))) } else { (of(false), Some(of(true))) }
                }
                _ => return vec![],
            };
            sets.push((self.edges(target(&s.edges)), one, two));
        }
        self.blends(sets, want)
    }
    /// Rounds and chamfers: with the edges the file names, with those that go on from them, and with those that vanish.
    fn blends(&mut self, sets: Vec<(Vec<Pick>, Does, Option<Does>)>, want: Option<&[Solid]>) -> Vec<Way> {
        let make = |on: Vec<Pick>, d: &Does| { let mut d = d.clone(); if let Does::Round(st::Round { at, .. }) | Does::Chamfer(st::Chamfer { at, .. }) = &mut d { *at = on; } d };
        let mut ways = vec![];
        let worn = self.worn(want);
        self.hurt.clear();
        let mut lone = None;
        let mut kinds: Vec<Vec<Vec<Pick>>> = vec![sets.iter().map(|s| s.0.clone()).collect(), sets.iter().map(|s| self.chained(&s.0)).collect()];
        if !worn.is_empty() {
            kinds.push(sets.iter().map(|s| { let c = self.chained(&s.0); worn.iter().filter(|w| c.contains(w)).cloned().collect() }).collect());
            if let [_] = &sets[..] {
                let gone = self.gone(&worn, want);
                if !gone.is_empty() { lone = Some(gone.clone()); }
                self.hurt = gone.clone();
                if gone.len() < worn.len() { kinds.push(vec![gone]); }
                kinds.push(vec![worn]);
            }
        }
        // Edges that do not touch can also be done one row after the other, where all at once is too much.
        let apart: Option<Way> = if let [(at, d, _)] = &sets[..] {
            let mut left = self.chained(at);
            let mut rows = vec![];
            while let Some(e) = left.first().cloned() { let row = self.touching(&e, &left); left.retain(|e| !row.contains(e)); rows.push(make(row, d)); }
            (2..=40).contains(&rows.len()).then_some(rows)
        } else { None };
        for k in kinds {
            if k.iter().any(Vec::is_empty) { continue; }
            for swap in [false, true] {
                if swap && sets.iter().all(|s| s.2.is_none()) { continue; }
                ways.push(k.iter().zip(&sets).map(|(at, (_, d, o))| make(at.clone(), o.as_ref().filter(|_| swap).unwrap_or(d))).collect());
            }
        }
        // Rounds and chamfers can also stop where the chosen edge ends, although it goes on smoothly.
        let goes_on = sets.iter().any(|s| self.chained(&s.0).len() > s.0.len());
        if goes_on && let Some(first) = ways.first().filter(|_| sets.iter().all(|s| !s.0.is_empty())) {
            let stop = |w: &Way| -> Way { w.iter().map(|d| { let mut d = d.clone(); if let Does::Round(st::Round { ends, .. }) | Does::Chamfer(st::Chamfer { ends, .. }) = &mut d { *ends = true; } d }).collect() };
            let mut more = vec![stop(first)];
            if sets.iter().any(|s| s.2.is_some()) && let Some(w) = ways.get(1) { more.push(stop(w)); }
            if let (Some(l), [(at, d, _)]) = (lone, &sets[..]) && l.len() < at.len() { more.push(stop(&vec![make(l, d)])); }
            ways.splice(1..1, more);
        }
        // One round can have a size of its own on every edge, of which the file only tells the first. The new solid shows them.
        if let [(at, Does::Round(st::Round { r, .. }), _)] = &sets[..] && let Ok(told) = r.0.parse::<f64>() {
            let mut sizes: Vec<(f64, Vec<Pick>)> = vec![];
            let radii = self.radii(at, want);
            // the rest may only have worn away, where the round of another edge runs over them
            let both: Vec<Pick> = at.iter().zip(&radii).filter(|(_, r)| r.is_some_and(|r| r.1 && (r.0 - told).abs() < 1e-5)).map(|(e, _)| e.clone()).collect();
            if !both.is_empty() && both.len() < at.len() { ways.insert(1.min(ways.len()), vec![Does::Round(st::Round { at: both, r: r.clone(), ..Default::default() })]); }
            for (e, s) in at.iter().zip(radii) { let s = s.map_or(told, |s| s.0); match sizes.iter_mut().find(|x| (x.0 - s).abs() < 1e-5) { Some(x) => x.1.push(e.clone()), None => sizes.push((s, vec![e.clone()])) } }
            if sizes.iter().any(|x| (x.0 - told).abs() > 1e-5) && sizes.len() <= 12 {
                let each: Way = sizes.into_iter().map(|(s, at)| Does::Round(st::Round { at, r: if (s - told).abs() < 1e-5 { r.clone() } else { Num::from(s) }, ..Default::default() })).collect();
                ways.insert(1.min(ways.len()), each);
            }
        }
        ways.extend(apart);
        ways
    }

    fn shell(&mut self, e: &ShellFeature, want: Option<&[Solid]>) -> Vec<Way> {
        let Some(Thickness::OneSide { value: Some(t), side }) = &e.thickness else { return vec![] };
        if !matches!(side, None | Some(WallSide::Inside)) || !e.faces.is_empty() { return vec![]; }
        let Some(t) = self.sums.len(t) else { return vec![] };
        let picks = target(&e.removed);
        let mut sets: Vec<Vec<Face>> = vec![];
        let told: Vec<Face> = picks.iter().filter_map(|p| self.faces(p).first().copied()).collect();
        if told.len() == picks.len() { sets.push(told); }
        // Where there was material right behind a face and now there is none, the shell is open.
        if let Some(want) = want {
            let mut gone = vec![];
            for b in &self.built.bodies { for (i, l) in lies(&b.body).unwrap_or_default().iter().enumerate() {
                let Some(Pick::Face(f)) = pick_face(b, i) else { continue };
                let at = Vec3::new(f.near[0], f.near[1], f.near[2]);
                let out = match l.sits { Sits::Plane { n, .. } => n, Sits::Cylinder { o, axis, .. } => { let r = at - o; let Some(r) = (r - axis * r.dot(axis)).normalized() else { continue }; if l.hollow { -r } else { r } } _ => continue };
                let p = at - out * (t.v.abs() * 0.3);
                let has = |b: &kern_occt::Body| kern_occt::Occt.contains(b, p).unwrap_or(false);
                if has(&b.body) && !want.iter().any(|w| has(&w.body)) { gone.push(f); }
            } }
            if !sets.contains(&gone) { sets.push(gone); }
        }
        sets.into_iter().map(|open| vec![Does::Shell(st::Shell { open, t: t.num() })]).collect()
    }

    fn draft(&mut self, d: &Draft) -> Vec<Way> {
        let ([s], None) = (&d.sets[..], &d.parting) else { return vec![] };
        let Some(DraftAngle::One(a)) = &s.angle else { return vec![] };
        let (Some(a), Some((o, n))) = (self.sums.angle(a), d.neutral.as_ref().and_then(|c| self.flat_of(c))) else { return vec![] };
        let faces: Vec<Face> = s.faces.as_ref().map(|f| target(f)).unwrap_or_default().iter().filter_map(|p| self.faces(p).first().copied()).collect();
        let Some((from, _)) = self.on(o, n).filter(|_| !faces.is_empty()) else { return vec![] };
        [a.clone(), a.minus()].into_iter().map(|angle| vec![Does::Draft(st::Draft { faces: faces.clone(), from: from.clone(), angle: angle.num() })]).collect()
    }
    fn hole(&mut self, h: &Hole, want: Option<&[Solid]>) -> Vec<Way> {
        let HoleShape::Bore(b) = &h.shape else { return vec![] };
        let Some(dia) = b.diameter.as_ref().and_then(|d| self.sums.len(d)) else { return vec![] };
        let bored = self.bored(dia.v, want);
        // Which way: said, or square to the face where it begins, or as the walls stand.
        let start = h.start.as_ref().and_then(|s| target(s).iter().find_map(|p| self.flat_pick(p).or_else(|| self.numbered(p))));
        let mut ways_in: Vec<Vec3> = vec![];
        if let Some(d) = h.direction.as_ref().and_then(|d| self.way_of(d)) { ways_in.push(d); }
        else if let Some((_, n)) = start { ways_in.extend([-n, n]); }
        // The face may be another one than the holes go into, so their walls are asked in any case.
        for w in &bored { for d in [w.axis, -w.axis] { if !ways_in.iter().any(|v| v.dist(d) < 1e-6) && ways_in.len() < 6 { ways_in.push(d); } } }
        let mut at = self.spots(h);
        let mut k = 0;
        while k < at.len() { if at[..k].iter().any(|p| p.dist(at[k]) < 1e-6) { at.remove(k); } else { k += 1; } }
        if std::env::var_os("EXCHANGE_LOUD").is_some() { println!("hole of {}: {} points, {} walls, {} ways in, start {:?}", dia.v, at.len(), bored.len(), ways_in.len(), start); }
        let sunk = if let Some(HoleHead::Counterbore { depth: Some(t), .. }) = &b.head { self.sums.len(t).map_or(0.0, |t| t.v) } else { 0.0 };
        let mut ways = vec![];
        for d in ways_in {
            if !at.is_empty() { ways.extend(self.bore(h, b, &dia, d, &at, &bored)); }
            // The walls show where they begin. Holes that begin at different heights are steps of their own.
            let mut levels: Vec<(f64, Vec<Vec3>)> = vec![];
            for w in bored.iter().filter(|w| w.axis.cross(d).norm() < 1e-7) {
                let level = start.map_or(w.begin(d) - sunk, |s| s.0.dot(d));
                let p = w.o + d * (level - w.o.dot(d));
                match levels.iter_mut().find(|l| (l.0 - level).abs() < 1e-6) { Some(l) => l.1.push(p), None => levels.push((level, vec![p])) }
            }
            if levels.is_empty() || levels.len() > 12 { continue; }
            let each: Vec<Vec<Way>> = levels.iter().map(|l| self.bore(h, b, &dia, d, &l.1, &bored)).collect();
            for i in 0..2 { if let Some(l) = each.iter().map(|w| w.get(i).cloned()).collect::<Option<Vec<Way>>>() { ways.push(l.concat()); } }
        }
        ways
    }
    /// Where the holes are, as far as the file says.
    fn spots(&mut self, h: &Hole) -> Vec<Vec3> {
        let mut at: Vec<Vec3> = vec![];
        let (points, placed) = match &h.positions { HolePositions::Points { points, .. } => (Some(points), &[][..]), HolePositions::Placed(p) => (None, &p[..]), HolePositions::PointsAndPlaced { points, placed, .. } => (Some(points), &placed[..]) };
        at.extend(placed.iter().filter_map(|p| p.resolved.map(point3)));
        for p in points.map(|p| target(p)).unwrap_or_default() {
            if let PickTarget::SketchEntity(e) = &p.target && let Some(e) = self.ir.design.sketch_entities.iter().find(|q| q.id == *e) && let Some(PlanarCurve::Point(q)) = e.definition.solved_curve() && let Some(s) = self.sit(&e.sketch) {
                let (q, f) = (q.get(), &s.plane);
                at.push(point3(f.origin) + vec3(f.x_axis.as_raw()) * q.u + vec3(f.y_axis.as_raw()) * q.v);
            } else if let PickTarget::SpatialSketchEntity(e) = &p.target && let Some(e) = self.ir.design.spatial_sketch_entities.iter().find(|q| q.id == *e) && let Some(cadmpeg_ir::design::ops::sketch::SpatialCurve::Point(q)) = e.definition.solved_curve() {
                at.push(point3(*q));
            } else if let Some(q) = p.witness.as_ref().and_then(|w| w.point) { at.push(point3(q)); }
        }
        at
    }
    fn bore(&mut self, h: &Hole, b: &cadmpeg_ir::design::ops::dressup::Bore, dia: &Said, d: Vec3, at: &[Vec3], walls: &[seek::Wall]) -> Vec<Way> {
        let Some(first) = at.first().copied() else { return vec![] };
        let Some((on, frame)) = self.on(first, -d) else { return vec![] };
        if frame.z().dot(d) > 0.0 { return vec![]; }
        let spots = at.iter().map(|p| { let q = frame.to_local(*p); st::Spot { x: Said::plain(q.x).num(), y: Said::plain(q.y).num() } }).collect();
        let places: Vec<(Num, Num)> = at.iter().map(|p| { let q = frame.to_local(*p); (Said::plain(q.x).num(), Said::plain(q.y).num()) }).collect();
        let deep = match &h.extent { Some(Limit::Amount(a)) => self.sums.len(a).map(|a| Some(a.num())), Some(Limit::ThroughAll) | None => Some(None), _ => {
            // As far as the next face: the wall that is there afterwards says how far that is.
            let end = walls.iter().find(|w| w.axis.cross(d).norm() < 1e-7 && at.iter().any(|p| (*p - w.o).cross(w.axis).norm() < 1e-5)).map(|w| -w.begin(-d));
            Some(end.map(|e| e - first.dot(d)).filter(|h| *h > 1e-6).map(|h| Said::plain(h).num()))
        } };
        let Some(deep) = deep else { return vec![] };
        let flat = |d: &Num, h: &Num, to: To| -> Vec<Does> { places.iter().map(|(x, y)| Does::Simple(st::Simple { on: on.clone(), shape: Outline::Circle, x: x.clone(), y: y.clone(), d: d.clone(), h: h.clone(), to: to.clone(), result: Blend::Cut, ..Default::default() })).collect() };
        // Without the cone that a drill leaves at the end.
        let blunt = flat(&dia.num(), &deep.clone().unwrap_or_else(|| Num::from(10.0)), if deep.is_some() { To::Far } else { To::Through });
        let base = st::Hole { on: on.clone(), spots, fit: st::Fit::Plain, head: st::Head::None, d: dia.num(), h: deep, ..Default::default() };
        let made = match &b.head {
            None | Some(HoleHead::Plain) => base,
            Some(HoleHead::Counterbore { diameter: Some(w), depth: Some(t) }) => { let (Some(w), Some(t)) = (self.sums.len(w), self.sums.len(t)) else { return vec![] }; st::Hole { head: st::Head::Sunk, seat: w.num(), deep: t.num(), ..base } }
            _ => return vec![],
        };
        let mut ways = vec![vec![Does::Hole(made.clone())]];
        if matches!(made.head, st::Head::None) { ways.push(blunt); } else { ways.push(blunt.into_iter().chain(flat(&made.seat, &made.deep, To::Far)).collect()); }
        ways
    }

    fn combine(&mut self, c: &Combine) -> Vec<Way> {
        // SolidWorks files do not always say it, or say it wrong. The solid shows which one it was.
        let mut kinds = vec![match c.op { Some(BooleanOp::Cut) => Blend::Cut, Some(BooleanOp::Intersect) => Blend::Common, _ => Blend::Join }];
        for k in [Blend::Join, Blend::Cut, Blend::Common] { if !kinds.contains(&k) { kinds.push(k); } }
        let to = c.target.as_ref().map(|t| self.named(target(t))).unwrap_or_default();
        let with = self.named(target(&c.tools));
        let keep = matches!(c.tools_after, Some(ToolDisposition::Kept));
        // Several that become one, and none of them comes first.
        let (to, with) = if to.is_empty() && with.len() > 1 { (vec![with[0]], with[1..].to_vec()) } else { (to, with) };
        // In FreeCAD they are only hidden afterwards.
        let keep = keep && self.past.objects.is_none();
        crate::loud(|| plain!("combine {to:?} with {with:?}, {} bodies, tools {:?}", self.bodies().len(), target(&c.tools).iter().map(|p| { if let PickTarget::FeatureResult(f) = &p.target { (format!("{f:?}"), self.past.of(f).iter().map(|s| Measure::of(&s.body).map(|m| (m.volume, m.center)).ok()).collect::<Vec<_>>()) } else { (String::new(), vec![]) } }).collect::<Vec<_>>()));
        let mut ways = vec![];
        if !to.is_empty() && !with.is_empty() { for result in &kinds { ways.push(vec![Does::Combine(st::Combine { to: to.clone(), with: with.clone(), result: result.clone(), keep })]); } }
        let all: Vec<Name> = self.bodies().iter().map(|b| b.id).collect();
        if all.len() <= 5 { for result in &kinds { for a in &all { for b in &all { if a != b { ways.push(vec![Does::Combine(st::Combine { to: vec![*a], with: vec![*b], result: result.clone(), keep })]); } } } } }
        ways
    }

    /// Bodies are taken away by cutting them out of one they do not touch.
    fn without(&mut self, ids: &[BodyId], want: Option<&[Solid]>) -> Vec<Way> {
        let mut gone: Vec<Name> = ids.iter().filter_map(|i| self.body(i)).collect();
        if gone.len() != ids.len() { gone.clear(); }
        if gone.is_empty() && let Some(want) = want {
            // Whatever is not there afterwards was taken away.
            let left: Vec<Measure> = want.iter().filter_map(|w| Measure::of(&w.body).ok()).collect();
            gone = self.bodies().to_vec().iter().filter(|b| self.measure(b).is_some_and(|m| !left.iter().any(|l| l.same(&m)))).map(|b| b.id).collect();
        }
        if gone.is_empty() { return vec![]; }
        self.bodies().iter().map(|b| b.id).filter(|b| !gone.contains(b)).map(|b| vec![Does::Combine(st::Combine { to: vec![b], with: gone.clone(), result: Blend::Cut, keep: false })]).collect()
    }

    fn split(&mut self, s: &Split) -> Vec<Way> {
        let SplitMode::ByTools { targets, tools, kept, .. } = &s.mode else { return vec![] };
        if !matches!(kept, None | Some(Kept::All { .. })) { return vec![]; }
        let datum = |m: &Self, p: &Picked| m.flat_pick(p);
        let by = match tools {
            SplitTool::Plane(c) => self.flat_of(c),
            SplitTool::Geometry { tools, .. } => target(tools).iter().find_map(|p| datum(self, p)),
            SplitTool::Silhouette(_) => None,
        };
        let Some((on, _)) = by.and_then(|(o, n)| self.on(o, n)) else { return vec![] };
        let bodies = targets.as_ref().map(|t| self.named(target(t))).unwrap_or_default();
        let mut ways = vec![vec![Does::Split(st::Split { bodies, by: on.clone(), one: false, flip: false, with: None, ..Default::default() })]];
        for b in self.bodies().iter().map(|b| b.id) { ways.push(vec![Does::Split(st::Split { bodies: vec![b], by: on.clone(), one: false, flip: false, with: None, ..Default::default() })]); }
        ways
    }

    fn sweep(&mut self, s: &Sweep, want: Option<&[Solid]>) -> Vec<Way> {
        let SweepSection::Profile(p) = &s.section else { return vec![] };
        let result = self.result(&s.output);
        let mut way: Vec<(SketchId, cadmpeg_ir::design::ids::SketchEntityId)> = vec![];
        for q in target(&s.path) { if let PickTarget::SketchEntity(e) = &q.target && let Some(e) = self.ir.design.sketch_entities.iter().find(|x| x.id == *e) { way.push((e.sketch.clone(), e.id.clone())); } }
        let edges: Vec<app_doc::Edge> = if way.is_empty() { self.edges(target(&s.path)).into_iter().filter_map(|p| if let Pick::Edge(e) = p { Some(e) } else { None }).collect() } else { vec![] };
        let mut ways = vec![];
        let told = self.profile(target(p));
        // along a helix or another curve in space that is a step of its own
        let bow = target(&s.path).iter().find_map(|q| if let PickTarget::FeatureResult(f) = &q.target { self.made.get(f)?.iter().copied().find(|k| self.part.step(*k).is_some_and(|s| matches!(s.does, Does::Curve(_)))) } else { None });
        if let Some(along) = bow {
            self.winds = true;
            let of: Vec<u32> = if told.is_empty() { self.free().iter().filter(|s| !s.drawn.sketch.regions().list.is_empty()).map(|s| s.step).collect() } else { told.iter().map(|t| t.0.step).collect() };
            return of.into_iter().flat_map(|of| [(false, false), (false, true), (true, false), (true, true)].map(|(put, axial)| vec![Does::Sweep(st::Sweep { of, along, put, axial, result: result.clone(), ..Default::default() })])).collect();
        }
        if told.is_empty() || way.is_empty() && edges.is_empty() { return self.swept(told, &result); }
        for (sit, picked) in told {
            let (along, lines) = match way.first() {
                Some((k, _)) => { let Some(by) = self.sit(k) else { continue }; (by.step, way.iter().filter_map(|w| by.drawn.lines.get(&w.1).map(|e| e.number())).collect()) }
                None => (0, vec![]),
            };
            if along == 0 && edges.is_empty() { continue; }
            // The lines that go on from the ones picked belong to the way as well.
            let chain: Vec<u32> = match way.first() { Some((k, _)) => self.sit(k).map(|b| follow(&b.drawn.sketch, &lines)).unwrap_or_default(), None => vec![] };
            let regions = sit.drawn.sketch.regions();
            let mut shapes: Vec<Vec<st::Region>> = picked.into_iter().filter(|p| !p.is_empty()).collect();
            let guess = self.seen(&sit, &regions, &[0.05, -0.05, 0.5, -0.5], want);
            if !guess.is_empty() && !shapes.contains(&guess) { shapes.push(guess); }
            shapes.push(vec![]);
            for shapes in shapes { for lines in [&lines, &chain, &vec![]] { ways.push(vec![Does::Sweep(st::Sweep { of: sit.step, shapes: shapes.clone(), along, lines: lines.clone(), edges: edges.clone(), result: result.clone(), ..Default::default() })]); } }
        }
        ways
    }

    /// Drawings that nothing has used yet, the last one first.
    fn free(&self) -> Vec<Sit> {
        let used: BTreeSet<u32> = self.part.steps.iter().flat_map(|s| s.uses()).collect();
        let mut free: Vec<Sit> = self.sits.values().filter(|s| !used.contains(&s.step) && self.part.step(s.step).is_some_and(|q| !q.off)).cloned().collect();
        free.sort_by_key(|s| std::cmp::Reverse(s.step));
        free.truncate(4);
        free
    }
    /// Without a word about the drawings of a sweep they are ones that nothing has used yet, most likely the last two.
    fn swept(&mut self, told: Vec<(Sit, Option<Vec<st::Region>>)>, result: &Blend) -> Vec<Way> {
        let free = self.free();
        let of: Vec<Sit> = if told.is_empty() { free.iter().filter(|s| !s.drawn.sketch.regions().list.is_empty()).cloned().collect() } else { told.into_iter().map(|t| t.0).collect() };
        let mut ways = vec![];
        for s in &of { for by in free.iter().filter(|b| b.step != s.step) { ways.push(vec![Does::Sweep(st::Sweep { of: s.step, shapes: vec![], along: by.step, lines: vec![], edges: vec![], result: result.clone(), ..Default::default() })]); } }
        ways
    }

    fn loft(&mut self, l: &Loft) -> Vec<Way> {
        if l.start.is_some() || l.end.is_some() || !l.guides.is_empty() || l.spine.is_some() || !l.cross.is_empty() { return vec![]; }
        let result = self.result(&l.output);
        let mut through = vec![];
        for s in &l.sections { let Some((sit, _)) = self.profile(target(match &s.form { SectionForm::Profile(p) | SectionForm::Placed { profile: p, .. } => p })).into_iter().next() else { return vec![] }; through.push(sit.step); }
        if through.len() < 2 { return vec![]; }
        [false, true].into_iter().map(|ruled| vec![Does::Loft(st::Loft { through: through.clone(), ruled, result: result.clone(), ..Default::default() })]).collect()
    }

    fn shift<O: MemberOrder>(&mut self, bodies: &Selection<O>, t: Option<&cadmpeg_ir::transform::Transform>, copy: bool, want: Option<&[Solid]>) -> Vec<Way> {
        let named = self.named(target(bodies));
        let all: Vec<Name> = self.bodies().iter().map(|b| b.id).collect();
        // SolidWorks may only say which step made the body, or nothing at all.
        let sets = if !named.is_empty() { vec![named] } else {
            let by: Vec<u32> = target(bodies).iter().filter_map(|p| if let PickTarget::Entity(g) = &p.target { g.feature().and_then(|f| self.made.get(f)) } else { None }).flatten().copied().collect();
            let own: Vec<Name> = all.iter().filter(|b| by.contains(&b.step)).copied().collect();
            let mut v = if own.is_empty() { vec![] } else { vec![own] };
            for s in all.iter().take(8).map(|b| vec![*b]).chain([all.clone()]) { if !v.contains(&s) && !s.is_empty() { v.push(s); } }
            v
        };
        let mut ways: Vec<Way> = t.and_then(shifted).map(|m| sets.into_iter().map(|bodies| vec![Does::Move(st::Move { bodies, copy, ..m.clone() })]).collect()).unwrap_or_default();
        // Where they went can also be seen in what came out.
        if want.is_some() { for mut w in self.double(&[], want).into_iter().take(1) { for d in &mut w { if let Does::Move(m) = d { m.copy = copy; } } if !ways.contains(&w) { ways.push(w); } } }
        if !copy && let Some(w) = want.and_then(|w| self.went(w)) && !ways.contains(&w) { ways.insert(0, w); }
        ways
    }

    /// Bodies that are made larger or smaller around their middle.
    fn grow(&mut self, t: &cadmpeg_ir::design::ops::body::TransformBodies) -> Vec<Way> {
        let mut named = self.named(target(&t.bodies));
        // Without a name it is all of them.
        if named.is_empty() { named = self.bodies().iter().map(|b| b.id).collect(); }
        let [TransformStep::Scale { center: Some(Locus::Centroid), factors: Some(by) }] = &t.transformation.steps[..] else { return vec![] };
        let size = |k| self.sums.len(k).filter(|k| k.v > 0.0).map(|k| k.times(100.0).num());
        let sized = match by {
            ScaleFactors::Uniform(k) => size(k).map(|size| st::Move { size, ..Default::default() }),
            // along the axes of the part
            ScaleFactors::PerAxis { factors: [Some(x), Some(y), Some(z)], frame: None } => (|| Some(st::Move { each: true, sx: size(x)?, sy: size(y)?, sz: size(z)?, ..Default::default() }))(),
            ScaleFactors::PerAxis { .. } => None,
        };
        sized.map(|m| vec![Does::Move(st::Move { bodies: named, ..m })]).into_iter().collect()
    }

    // ---- the end ----
    fn finish(&mut self, scope: &DesignScope) {
        let (now, lost, sheets) = self.past.now();
        let mut now = self.alive(now);
        self.missing = lost.len();
        // Drawings that no step used, as far as the solid shows where they are.
        self.ahead = Some(now.clone());
        let ir = self.ir;
        for k in ir.design.sketches.iter().filter(|k| self.shaky(k)).map(|k| k.id.clone()).collect::<Vec<_>>() { self.sit(&k); }
        // The same about many is said once.
        let mut said: Vec<(&crate::solid::Lost, usize)> = vec![];
        for l in &lost { match said.iter_mut().find(|s| s.0 == l) { Some(s) => s.1 += 1, None => said.push((l, 1)) } }
        for ((n, why), times) in said { self.report.notes.push(String::from(if times == 1 { say!("{n} could not be read: {why}.") } else { say!("{name}, and {n} more like it, could not be read: {why}.", n = times - 1, name = n) })); }
        self.report.notes.extend(self.past.flaws(&now));
        let solids = now.clone();
        let left_out = |n: usize| String::from(say!("{n} surface without a volume was left out.|{n} surfaces without a volume were left out."));
        let whole = !self.same(&self.built.clone(), &now);
        // What the steps left out is one piece at the end, where that leads to the solid.
        let piece = whole && self.piece(word!("the last steps"), &now);
        if piece { self.report.notes.push(word!("What the steps do not say is at the end as an exact piece from the file.").into()); }
        if whole && !piece { let ok = self.fix(word!("the last step"), &now); if ok { self.report.notes.push(word!("The steps did not lead to the solid in the file, so it was taken over as it is.").into()); } }
        if !self.seen.is_empty() { self.report.notes.push(String::from(say!("How far {} goes was measured on the solid, because the file says it differently or in a way that is not known.", self.seen.join(", ")))); }
        self.missing = 0;
        // Components stand in their places, and each copy of one is a body.
        let spots: Vec<_> = places(self.ir, &scope.definition).into_iter().filter(|p| now.iter().any(|s| s.id == p.0)).collect();
        let moved = spots.iter().any(|p| p.1 != cadmpeg_ir::transform::Transform::identity()) || spots.len() > now.len();
        if moved { now = self.stand(&now, &spots); }
        self.name(&now);
        self.tidy();
        self.report.solids = self.built.bodies.len();
        // Triangles that could not be read are missing in the solids of the file too.
        let meshes = self.past.meshes().iter().all(Result::is_ok) && (crate::mesh::any(ir) || !ir.design.features.iter().any(|f| matches!(f.definition.operation, Op::Mesh(_))) || !now.is_empty());
        self.report.exact = lost.is_empty() && meshes && self.same(&self.built.clone(), &now);
        if sheets > 0 || !lost.is_empty() {
            let shown = self.skins_too(&solids);
            if sheets > 0 && !shown { self.report.notes.push(left_out(sheets)); }
            if !lost.is_empty() && shown { self.report.notes.push(word!("What could not be read as a solid is shown as a surface, with the faces that are known.").into()); }
        }
        // With the right solids at the end, nothing of the shape is missing: only the steps are.
        if self.report.exact { for l in &mut self.report.steps { if let How::Lost(w) = &l.how { l.how = if w == BROUGHT { How::Same } else if piece { How::Piece(w.clone()) } else { How::Solid(w.clone()) }; } } }
    }
    /// Surfaces, and what is left of solids that cannot be closed, are a body of their own at the end.
    fn skins_too(&mut self, solids: &[Solid]) -> bool {
        let texts = self.past.skins(solids);
        if texts.is_empty() { return false; }
        let mut p = self.part.clone();
        for text in texts {
            let id = p.add(Does::File(st::File { name: "Surfaces.step".into(), data: Arc::new(text), seen: true }));
            let label = p.free_name(word!("Surfaces"));
            if let Some(s) = p.step_mut(id) { s.name = label; }
        }
        let Some(b) = self.build(&p) else { return false };
        if b.bodies.len() <= self.built.bodies.len() { return false; }
        self.take(p, b);
        true
    }
    /// Tells apart what still shapes the part and what stands before an exact solid that took over.
    fn behind(&mut self) {
        let mut dead: BTreeSet<u32> = self.part.steps.iter().filter(|s| s.off).map(|s| s.id).collect();
        loop {
            let more: Vec<u32> = self.part.steps.iter().filter(|s| !dead.contains(&s.id) && matches!(s.does, Does::Sketch(_) | Does::Plane(_) | Does::Curve(_) | Does::Meet(_) | Does::Bridge(_))).filter(|s| { let u = self.part.users(s.id); !u.is_empty() && u.iter().all(|u| dead.contains(u)) }).map(|s| s.id).collect();
            if more.is_empty() { break; }
            dead.extend(more);
        }
        for (i, of) in std::mem::take(&mut self.of) {
            let l = &mut self.report.steps[i];
            if !matches!(l.how, How::Same | How::Unsure | How::Partly(_) | How::Piece(_)) { continue; }
            let mut own: Vec<u32> = self.part.steps.iter().filter(|s| of.contains(&s.id)).map(|s| s.id).collect();
            // a sketch was made earlier if an earlier step needed it
            if own.is_empty() { own = self.part.steps.iter().filter(|s| s.name == l.name).map(|s| s.id).collect(); }
            if !own.is_empty() && own.iter().all(|s| dead.contains(s)) { l.how = How::Behind; }
        }
    }
    /// Moves the bodies of components to where the components are.
    fn stand(&mut self, now: &[Solid], spots: &[(BodyId, cadmpeg_ir::transform::Transform, Vec<String>, bool)]) -> Vec<Solid> {
        let mut out: Vec<Solid> = vec![];
        for s in now {
            let own: Vec<_> = spots.iter().filter(|p| p.0 == s.id).collect();
            if own.is_empty() { out.push(s.clone()); }
            for p in own {
                let mut s = s.clone();
                if p.1 != cadmpeg_ir::transform::Transform::identity() {
                    let Some(b) = placed(&s.body, &p.1) else { self.report.notes.push(String::from(say!("{} could not be put in its place.", s.name.as_deref().unwrap_or(word!("A body"))))); continue };
                    s.lay = Some(std::mem::replace(&mut s.body, b));
                }
                if let Some(c) = p.2.last() { s.name = Some(match &s.name { Some(n) => format!("{c} {n}"), None => c.clone() }); }
                s.hidden |= p.3;
                out.push(s);
            }
        }
        // As steps where they only slide, else as solids.
        self.was = now.to_vec();
        let mut p = self.part.clone();
        let mut ok = true;
        for s in now {
            let own: Vec<_> = spots.iter().filter(|p| p.0 == s.id).collect();
            let Some(body) = self.body(&s.id) else { ok = false; break };
            for (i, spot) in own.iter().enumerate().rev() {
                let Some(m) = shifted(&spot.1) else { ok = false; break };
                if i == 0 && spot.1 == cadmpeg_ir::transform::Transform::identity() { continue; }
                let id = p.add(Does::Move(st::Move { bodies: vec![body], copy: i > 0, ..m }));
                let n = p.free_name(&plain!("Place {}", spot.2.last().map_or("component", |s| s)));
                if let Some(s) = p.step_mut(id) { s.name = n; }
            }
        }
        if ok && let Some(b) = self.build(&p) && self.same(&b, &out) { self.take(p, b); return out; }
        if self.fix(word!("placing the components"), &out) { self.report.notes.push(word!("The components were turned as well as moved, so their solids were taken over in place.").into()); }
        out
    }
    /// Names, colours, materials and what is hidden, from the bodies of the file that lie in the same place.
    fn name(&mut self, now: &[Solid]) {
        let have: Vec<(Name, Option<Measure>)> = self.built.bodies.clone().iter().map(|b| (b.id, self.measure(b))).collect();
        let mut left: Vec<(&Solid, Measure)> = now.iter().filter_map(|s| Some((s, Measure::of(&s.body).ok()?))).collect();
        let looks = Looks::new(self.ir);
        let mut list = vec![];
        for (id, m) in have {
            let Some(i) = m.and_then(|m| left.iter().position(|l| l.1.same(&m))) else { continue };
            let (s, _) = left.swap_remove(i);
            list.push((id, s, looks.body(s)));
        }
        dress(&mut self.part, &list, &self.built.bodies, &mut self.report.notes);
    }
    /// Helper steps that nothing uses in the end go away again.
    fn tidy(&mut self) {
        let named: BTreeSet<u32> = self.planes.values().filter_map(|p| if let On::Plane(s) = p.0 { Some(s) } else { None }).collect();
        loop {
            let idle: Vec<u32> = self.part.steps.iter().filter(|s| (matches!(s.does, Does::Plane(_)) && !named.contains(&s.id) || self.extra.contains(&(s.id, s.name.clone()))) && self.part.users(s.id).is_empty()).map(|s| s.id).collect();
            if idle.is_empty() { break; }
            self.part.remove(&idle);
        }
        self.part.now = self.part.steps.len();
        let mut p = self.part.clone();
        if let Some(b) = self.build(&p) { b.refresh(&mut p); self.take(p, b); }
    }
}

/// The lines of a drawing that hang together with the given ones, end to end.
fn follow(s: &Sketch, from: &[u32]) -> Vec<u32> {
    let all: Vec<(u32, [app_sketch::PointId; 2])> = s.entities().iter().filter(|e| !e.help).filter_map(|e| Some((e.id.number(), e.what.ends()?))).collect();
    let mut on: Vec<u32> = from.to_vec();
    let mut k = 0;
    while k < on.len() { if let Some((_, w)) = all.iter().find(|a| a.0 == on[k]) { for (i, v) in &all { if !on.contains(i) && v.iter().any(|p| w.contains(p)) { on.push(*i); } } } k += 1; }
    on
}
fn raw(p: Vec3) -> cadmpeg_ir::math::Point3 { cadmpeg_ir::math::Point3 { x: p.x, y: p.y, z: p.z } }
fn unit(v: Vec3) -> Option<cadmpeg_ir::scalar::UnitVector3> { cadmpeg_ir::scalar::UnitVector3::new(cadmpeg_ir::math::Vector3 { x: v.x, y: v.y, z: v.z }) }

/// A placement as a step that moves, if it turns around X, Y or Z.
fn shifted(t: &cadmpeg_ir::transform::Transform) -> Option<st::Move> {
    if !t.is_proper_rigid() { return None; }
    let (turn, s) = turned(t)?;
    let (axis, w) = match turn { None => (Axis::Z, 0.0), Some((d, w)) => { let (a, v) = [(Axis::X, Vec3::X), (Axis::Y, Vec3::Y), (Axis::Z, Vec3::Z)].into_iter().find(|a| a.1.cross(d).norm() < 1e-9)?; (a, w.to_degrees() * v.dot(d).signum()) } };
    let n = |v: f64| Said::plain(v).num();
    Some(st::Move { x: n(s.x), y: n(s.y), z: n(s.z), axis, turn: n(w), ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A step before an exact solid can be seen, but its numbers change nothing: it must not count as one to edit.
    #[test]
    fn what_stands_before_an_exact_solid_is_not_called_editable() {
        let bytes = std::fs::read(format!("{}/tests/data/f3d/extrude_from_inclined_face_plus2.f3d", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let (_, d) = crate::decode(&bytes).unwrap();
        let ir = d.ir();
        let (scope, solids) = (crate::main_scope(ir).unwrap(), Solids::default());
        let mut m = maker(ir, scope, "inclined", ALONE, &solids);
        m.run(scope, &|_, _, _| {});
        let now = m.past.now().0;
        assert!(m.report.steps.iter().any(|l| l.how == How::Same) && m.fix("the last step", &now));
        m.behind();
        // T is a drawing that nothing uses, so it is as good as before.
        for l in &m.report.steps { assert_eq!(l.how == How::Behind, l.name != "T", "{}", m.report); }
        assert!(m.report.short().contains("3 are only to look at"), "{}", m.report.short());
        assert!(m.part.steps.iter().any(|s| matches!(s.does, Does::File(_)) && !s.off));
    }

    /// Goes through a file up to the first step that `change` makes another one of, with the solid of what `made` makes of our own
    /// step in place of that in the file. Gives what the step has become.
    fn changed(file: &str, change: impl Fn(&Op) -> Option<Op>, made: impl Fn(&mut Does)) -> Does {
        let bytes = std::fs::read(format!("{}/tests/data/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let (_, d) = crate::decode(&bytes).unwrap();
        let ir = d.ir();
        let (scope, solids) = (crate::main_scope(ir).unwrap(), Solids::default());
        let mut m = maker(ir, scope, "changed", ALONE, &solids);
        for f in order(ir, scope).0 {
            let Some(op) = change(&f.definition.operation) else { m.step(f, &[]); continue };
            let kept = (m.part.clone(), m.built.clone());
            m.step(f, &[]);
            let mut p = m.part.clone();
            let last = p.last; made(&mut p.step_mut(last).unwrap().does);
            m.take(kept.0, kept.1);
            let id = BodyId::from(cadmpeg_ir::ids::Identity::new("test:body:made#1").unwrap());
            let want: Vec<Solid> = m.build(&p).unwrap().bodies.iter().map(|b| Solid { id: id.clone(), name: None, hidden: false, body: b.body.clone(), lay: None, piece: None }).collect();
            assert!(!want.is_empty(), "nothing was made");
            let ways = match &op { Op::Extrude(e) => m.extrude(e, Some(&want), "Wall", &f.id, Walls::Own), Op::Revolve(e) => m.revolve(e, Some(&want)), _ => panic!("no such step") };
            let ids = m.pass(&ways, Some(&want), "Wall").unwrap();
            return m.part.step(*ids.last().unwrap()).unwrap().does.clone();
        }
        panic!("{file} has no such step")
    }
    fn wall(t: Thickness) -> Option<BodyForm> { Some(BodyForm::Thin(cadmpeg_ir::design::options::ThinWall { thickness: t, start: None, corner_round: None, ends: None })) }
    fn long(v: f64) -> cadmpeg_ir::design::dimension::Dimension<cadmpeg_ir::scalar::PositiveLength> { cadmpeg_ir::design::dimension::Dimension::Literal(cadmpeg_ir::scalar::PositiveLength::new(v).unwrap()) }
    #[test]
    fn a_thin_wall_is_a_setting_of_the_step() {
        for (t, stands, v) in [(Thickness::OneSide { value: Some(long(2.0)), side: None }, st::Stands::In, 2.0), (Thickness::OneSide { value: Some(long(2.0)), side: None }, st::Stands::Out, 2.0), (Thickness::Symmetric(long(3.0)), st::Stands::Middle, 3.0)] {
            let does = changed("sldprt/plane_front_blind.SLDPRT", |o| if let Op::Extrude(e) = o { let mut e = e.clone(); e.output.body = wall(t.clone()); Some(Op::Extrude(e)) } else { None }, |d| if let Does::Extrude(e) = d { (e.thin, e.stands, e.shapes) = (Some(v.into()), stands.clone(), vec![]); });
            let Does::Extrude(e) = &does else { panic!("{does:?}") };
            assert!(e.thin == Some(v.into()) && e.stands == stands && !e.lines.is_empty(), "{e:?}");
        }
    }
    /// Ribs of both programs are in no file here: what is told of one has to reach the step.
    #[test]
    fn a_rib_becomes_a_rib() {
        use cadmpeg_ir::design::ops::swept::{Rib, RibGrowth};
        let bytes = std::fs::read(format!("{}/tests/data/sldprt/plane_front_blind.SLDPRT", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let (_, d) = crate::decode(&bytes).unwrap();
        let ir = d.ir();
        let (scope, solids) = (crate::main_scope(ir).unwrap(), Solids::default());
        let mut m = maker(ir, scope, "rib", ALONE, &solids);
        m.run(scope, &|_, _, _| {});
        let (f, e) = order(ir, scope).0.into_iter().find_map(|f| if let Op::Extrude(e) = &f.definition.operation { Some((f, e)) } else { None }).unwrap();
        let sketch = m.part.steps.iter().find(|s| s.sketch().is_some()).unwrap().id;
        for (growth, grows) in [(RibGrowth::InPlane, st::Grows::Along), (RibGrowth::Normal, st::Grows::Down)] {
            let told = Rib { profile: e.profile.clone(), thickness: Some(Thickness::Symmetric(long(2.5))), growth: Some(growth), flipped: Some(cadmpeg_ir::design::dimension::Dimension::Literal(true)), extent: None, draft: None, thickness_at: None, root_fillet: None, extend_profile: None, boolean: None, native_options: Default::default(), source_settings: Default::default() };
            let ways = m.rib(&told, &f.id);
            assert_eq!(ways.len(), 2, "one for each side: {ways:?}");
            let [Does::Rib(r)] = &ways[0][..] else { panic!("{ways:?}") };
            assert!(r.of == sketch && r.t == 2.5.into() && r.grows == grows && r.stands == st::Stands::Middle && r.flip && !r.lines.is_empty(), "{r:?}");
        }
    }
    #[test]
    fn a_thin_wall_can_be_turned() {
        let does = changed("sldprt/revolve_90_flipped.SLDPRT", |o| if let Op::Revolve(e) = o { let mut e = e.clone(); e.output.body = wall(Thickness::Symmetric(long(1.0))); Some(Op::Revolve(e)) } else { None }, |d| if let Does::Revolve(e) = d { (e.thin, e.shapes) = (Some(1.0.into()), vec![]); });
        let Does::Revolve(e) = &does else { panic!("{does:?}") };
        assert!(e.thin == Some(1.0.into()) && e.stands == st::Stands::Middle, "{e:?}");
    }
}
