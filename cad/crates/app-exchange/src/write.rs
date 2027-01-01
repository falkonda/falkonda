//! Writing. There are two ways. A file that came from another program keeps every byte that was not changed: only the numbers of
//! parameters are put in place. A part that was made here becomes a new file: parameters, sketches with their rules, new
//! bodies that are pulled or turned out of a sketch as steps of their own, and everything else as one exact solid.
//!
//! New files are read back and compared before they are handed out. None has been opened in Fusion or SolidWorks itself so far.
use ecad_say::{say, word};
use crate::solid::{Measure, step as as_step, text};
use crate::sums::{exact, near};
use crate::{Bad, Kind, Res, bad, decode, solid};
use app_doc::steps::{Blend, Num, To};
use app_doc::{Does, Part};
use app_engine::{Built, Engine, Is, Order};
use app_sketch::{Axis as Way, ConKind as K, Entity, EntityId, PointId, Span as Flat};
use cadmpeg_ir::codec::write::{EncodeInput, Encoder, MissingStateForm};
use cadmpeg_ir::design::construction::{Construction, ConstructionInput, FrameValue, InputReference, InputRole, Relation, Subject};
use cadmpeg_ir::design::container::{Container, OrderedKind, Rollback};
use cadmpeg_ir::design::dimension::{Dimension, ParameterRef, RefTarget};
use cadmpeg_ir::design::evaluation::{CurrentState, Evaluation, EvaluationStatus, StateBase, StateContent, StateDelta};
use cadmpeg_ir::design::expr::{Expression, ExpressionDialect, ExpressionToken, Neutral, Node, UnaryOp};
use cadmpeg_ir::design::feature::{Feature, FeatureDefinition, FeatureOperation as Op};
use cadmpeg_ir::design::ids::*;
use cadmpeg_ir::design::ops::shared::{Limit, Span};
use cadmpeg_ir::design::ops::sketch::*;
use cadmpeg_ir::design::ops::swept::{Extrude, ExtrudeDirection, ExtrudeOrigin};
use cadmpeg_ir::design::options::{BodyForm, Boolean, NativeOptions, SolidOutput};
use cadmpeg_ir::design::parameter::{DesignParameter, ParameterDefinition, ParameterOwner, ParameterValue};
use cadmpeg_ir::design::refs::{Evaluated, Member, Position};
use cadmpeg_ir::design::scope::DesignScope;
use cadmpeg_ir::design::selection::{Anchor, Members, Ordered, PickTarget, Picked, Picks, PrincipalEntity, Selection};
use cadmpeg_ir::design::units::{Quantity, Unit, UnitFactor, UnitSymbol, ValueKind};
use cadmpeg_ir::ids::{BodyId, ProductDefinitionId};
use cadmpeg_ir::{CadIr, Codec, DecodeOptions};
use kern_math::{Frame, Vec3};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What was written, and what a new file could not hold.
pub struct Saved { pub bytes: Vec<u8>, pub notes: Vec<String>, /// Whether all steps are steps in the file too, and not one exact solid.
    pub whole: bool }

// ---- a file from another program ----

/// Changes numbers of parameters in a file and leaves all else as it is, byte for byte. The other program works out the
/// solids anew when it opens the file and something has changed.
pub fn change(bytes: &[u8], sums: &BTreeMap<String, String>) -> Res<Vec<u8>> {
    let (kind, d) = decode(bytes)?;
    let source = d.source_fidelity();
    let mut ir = d.ir().clone();
    for (name, text) in sums {
        let i = find(&ir, name)?;
        let p = &ir.design.parameters[i];
        let angle = matches!(&p.kind, Some(ValueKind::Quantity(q)) if *q == Quantity::ANGLE);
        let names: HashMap<String, f64> = ir.design.parameters.iter().filter_map(|p| if let Some(ParameterValue::Number(v)) = &p.value { Some((p.name.as_ref()?.as_str().to_string(), if matches!(&p.kind, Some(ValueKind::Quantity(q)) if *q == Quantity::ANGLE) { v.get().to_degrees() } else { v.get() })) } else { None }).collect();
        let v = app_doc::sums::evaluate(text, &|n| names.get(n).copied()).map_err(bad)?;
        let ids: HashMap<String, ParameterId> = ir.design.parameters.iter().filter_map(|p| Some((p.name.as_ref()?.as_str().to_string(), p.id.clone()))).collect();
        let e = said(kind, text, v, angle, &ids);
        let p = &mut ir.design.parameters[i];
        p.definition = ParameterDefinition::Expression(e);
        p.value = Some(ParameterValue::Number(real(if angle { v.to_radians() } else { v })?));
    }
    let out = put(kind, EncodeInput::new(&ir, Some(source)))?;
    let (_, back) = decode(&out)?;
    for (name, _) in sums {
        let of = |ir: &CadIr| if let Some(ParameterValue::Number(v)) = &ir.design.parameters[find(ir, name).ok()?].value { Some(v.get()) } else { None };
        let (is, should) = (of(back.ir()), of(&ir));
        if !is.zip(should).is_some_and(|(a, b)| near(a, b)) { return Err(bad(String::from(say!("{name} could not be changed: the file would still say {}.", is.map_or(word!("nothing").into(), exact))))); }
    }
    Ok(out)
}

/// The names of all parameters as [`change`] knows them. SolidWorks counts them anew in every step, so where a name is there more
/// than once the step follows it: `D1@Sketch1`.
pub fn names(bytes: &[u8]) -> Res<Vec<String>> { Ok(titles(decode(bytes)?.1.ir()).into_iter().map(|t| if t.1 { t.3 } else { t.2 }).collect()) }

/// Place, whether the short name is taken more than once, short name, and the name with its step.
fn titles(ir: &CadIr) -> Vec<(usize, bool, String, String)> {
    let steps: HashMap<_, _> = ir.design.features.iter().filter_map(|f| Some((&f.id, f.name.as_ref()?.as_str()))).collect();
    let mut all: Vec<(usize, bool, String, String)> = ir.design.parameters.iter().enumerate().filter_map(|(i, p)| {
        let n = p.name.as_ref()?.as_str().to_string();
        let long = if let Some(ParameterOwner::Feature(f)) = &p.owner && let Some(s) = steps.get(f) { format!("{n}@{s}") } else { n.clone() };
        Some((i, false, n, long))
    }).collect();
    let mut count: HashMap<String, usize> = HashMap::new();
    for t in &all { *count.entry(t.2.clone()).or_default() += 1; }
    for t in &mut all { t.1 = count[&t.2] > 1; }
    all
}
fn find(ir: &CadIr, name: &str) -> Res<usize> {
    let all = titles(ir);
    if let Some(t) = all.iter().find(|t| t.3 == name || !t.1 && t.2 == name) { return Ok(t.0); }
    let near: Vec<&str> = all.iter().filter(|t| t.2 == name).map(|t| t.3.as_str()).collect();
    Err(bad(if near.is_empty() { String::from(say!("There is no parameter {name} in this file.")) } else { String::from(say!("There is more than one {name}. Say which one: {}.", near.join(", "))) }))
}

fn real(v: f64) -> Res<cadmpeg_ir::scalar::FiniteReal> { cadmpeg_ir::scalar::FiniteReal::new(v).ok_or_else(|| bad(word!("A number is out of range."))) }

/// Puts a file together.
fn put(kind: Kind, input: EncodeInput<'_>) -> Res<Vec<u8>> {
    let mut out = vec![];
    let r = match kind {
        Kind::Fusion => cadmpeg_codec_f3d::F3dCodec.plan(input).and_then(|p| p.write_to(&mut out)).map_err(|e| e.to_string()),
        Kind::SolidWorks => cadmpeg_codec_sldprt::SldprtCodec.plan(input).and_then(|p| p.write_to(&mut out)).map_err(|e| e.to_string()),
        k => return Err(Bad(String::from(say!("{} files can be opened here, but not written.", k.name())))),
    }.map_err(|e| Bad(String::from(say!("The {} file could not be written: {e}", kind.name()))))?;
    if std::env::var_os("EXCHANGE_LOUD").is_some() { for l in &r.losses { eprintln!("{} {}", l.code, l.message); } }
    Ok(out)
}

/// A sum in the words of the other program. Where that says something differently, the number.
fn said(kind: Kind, text: &str, v: f64, angle: bool, ids: &HashMap<String, ParameterId>) -> Expression {
    let dialect = || if kind == Kind::SolidWorks { ExpressionDialect::SolidWorks } else { ExpressionDialect::Fusion };
    let unit = if angle { "deg" } else { "mm" };
    let plain = |v: f64| {
        // SolidWorks files keep a number and its unit apart from each other.
        if kind == Kind::SolidWorks && let Some(value) = cadmpeg_ir::scalar::NonNegativeReal::new(v.abs()) {
            let n = Node::Number { value, unit: Unit(vec![UnitFactor { symbol: if angle { UnitSymbol::Deg } else { UnitSymbol::Mm }, power: std::num::NonZeroI8::new(1).expect("one is not zero") }]) };
            return Expression::Neutral(Neutral(if v < 0.0 { Node::Unary { op: UnaryOp::Negate, operand: Box::new(n) } } else { n }));
        }
        Expression::Source { dialect: dialect(), tokens: vec![ExpressionToken::Text(format!("{} {unit}", exact(v)))], unplaced: vec![] }
    };
    // A bare number in a sum is a length here only by what it is added to; the others want a unit there. Only sums of names,
    // factors and numbers with units are the same in both.
    let mut tokens = vec![];
    let mut run = String::new();
    let mut c = text.chars().peekable();
    let mut last_op = '+';
    while let Some(&k) = c.peek() {
        if k.is_alphabetic() || k == '_' {
            let mut w = String::new();
            while let Some(&k) = c.peek() { if k.is_alphanumeric() || k == '_' { w.push(k); c.next(); } else { break; } }
            let Some(id) = ids.get(&w) else { return plain(v) };
            if !run.is_empty() { tokens.push(ExpressionToken::Text(std::mem::take(&mut run))); }
            tokens.push(ExpressionToken::Reference(ParameterRef { target: RefTarget::Parameter(id.clone()), through: None }));
            last_op = 'n';
        } else if k.is_ascii_digit() || k == '.' {
            let mut w = String::new();
            while let Some(&k) = c.peek() { if k.is_ascii_digit() || k == '.' { w.push(k); c.next(); } else { break; } }
            let ahead = c.clone().find(|k| !k.is_whitespace());
            run.push_str(&w);
            let factor = matches!(last_op, '*' | '/') || matches!(ahead, Some('*' | '/'));
            if !factor { run.push(' '); run.push_str(unit); }
            last_op = 'n';
        } else if matches!(k, '+' | '-' | '*' | '/' | '(' | ')' | ' ') { if k != ' ' { last_op = k; } run.push(k); c.next(); } else { return plain(v); }
    }
    if !run.is_empty() { tokens.push(ExpressionToken::Text(run)); }
    if tokens.iter().all(|t| matches!(t, ExpressionToken::Text(_))) { return plain(v); }
    Expression::Source { dialect: dialect(), tokens, unplaced: vec![] }
}

// ---- a new file ----

/// Makes a file for another program out of a part.
pub fn save(part: &Part, kind: Kind) -> Res<Saved> {
    let engine = Engine::default();
    let mut built = engine.build(part, &Order::default()).ok_or_else(|| bad(word!("The part could not be built.")))?;
    if let Some(d) = built.steps.iter().find(|s| matches!(s.is, Is::Fails(_) | Is::Waits(_))) { return Err(bad(String::from(say!("{} does not work yet, so the part cannot be written.", part.step(d.id).map_or(word!("A step"), |s| &s.name))))); }
    // These files hold solids here, so what has no thickness stays behind.
    let all = built.bodies.len();
    built.bodies.retain(|b| b.body.mesh().is_none());
    let nets = all - built.bodies.len();
    if nets > 0 && built.bodies.is_empty() { return Err(bad(say!("A mesh has no faces and edges, and such a file needs them. Use Mesh to solid first, or save it as 3MF or STL."))); }
    built.bodies.retain(|b| !b.body.sheet);
    let left = all - nets - built.bodies.len();
    if built.bodies.is_empty() { return Err(bad(if left > 0 { word!("There are only surfaces. Give them a thickness first.") } else { word!("There is no solid to write yet.") })); }
    // With steps if they all can be, else with the sketches in front of one exact solid.
    let mut why = None;
    for steps in [true, false] {
        let mut s = match Sheet::new(kind, part, &built, steps) { Ok(s) => s, Err(e) => { why.get_or_insert(e); continue; } };
        match s.write(&built) { Ok(mut w) => { if nets > 0 { w.notes.push(if nets == 1 { word!("One mesh was left out: it has no faces and edges.").into() } else { String::from(say!("{nets} meshes were left out: they have no faces and edges.")) }); } if left > 0 { w.notes.push(if left == 1 { word!("One surface without a thickness was left out.").into() } else { String::from(say!("{left} surfaces without a thickness were left out.")) }); } return Ok(w); } Err(e) => { why.get_or_insert(e); } }
    }
    Err(why.unwrap_or_else(|| bad(word!("The part could not be written."))))
}

struct Sheet<'a> { kind: Kind, part: &'a Part, ir: CadIr, notes: Vec<String>, params: HashMap<String, ParameterId>, count: u32, whole: bool }

const KIND: &str = "app:design";
fn id<T>(made: Option<T>) -> Res<T> { made.ok_or_else(|| bad(word!("A name for the file could not be made."))) }
fn root() -> Res<ProductDefinitionId> { id(ProductDefinitionId::mint(format!("{KIND}:product#root")).ok()) }
fn feature_id(n: u32) -> Res<FeatureId> { id(FeatureId::mint(format!("{KIND}:feature#{n}")).ok()) }
fn sketch_id(n: u32) -> Res<SketchId> { id(SketchId::mint(format!("{KIND}:sketch#{n}")).ok()) }
fn entity_id(n: u32, k: &str) -> Res<SketchEntityId> { id(SketchEntityId::mint(format!("{KIND}:entity#{n}-{k}")).ok()) }

impl<'a> Sheet<'a> {
    fn new(kind: Kind, part: &'a Part, built: &Built, steps: bool) -> Res<Self> {
        let live: Vec<_> = part.steps.iter().take(part.now).filter(|s| !s.off).collect();
        let fresh = |s: &app_doc::Step, first: bool| match &s.does { Does::Extrude(e) => (e.result == Blend::New || first && e.result != Blend::Skin) && matches!(e.to, To::Far) && e.thin.is_none() && [&e.taper, &e.start].into_iter().all(|n| built.values.num(n).is_ok_and(|t| t.abs() < 1e-9)), _ => false };
        let solid: Vec<_> = live.iter().filter(|s| !s.does.helps() && !matches!(s.does, Does::Sketch(_) | Does::Image(_) | Does::Curve(_) | Does::Meet(_) | Does::Bridge(_))).collect();
        if steps && !solid.iter().enumerate().all(|(i, s)| fresh(s, i == 0)) { return Err(bad(word!("Not all steps have a match in a new file."))); }
        // SolidWorks files made here hold one pulled body at most.
        if steps && kind == Kind::SolidWorks && solid.len() != 1 { return Err(bad(word!("Only a single extrude can be a step in a new SolidWorks file."))); }
        // The solids, exact, from this kernel by way of STEP.
        let list: Vec<solid::Solid> = built.bodies.iter().map(|b| {
            let look = part.bodies.get(&b.id);
            solid::Solid { id: BodyId::mint(format!("{KIND}:body#{}", b.id.step)).expect("a plain name"), name: look.map(|l| l.name.clone()).filter(|n| !n.is_empty()), hidden: look.is_some_and(|l| l.hide), body: b.body.clone(), lay: None, piece: None }
        }).collect();
        let d = cadmpeg_codec_step::StepCodec::default().decode(&mut std::io::Cursor::new(text(&list)?.into_bytes()), &DecodeOptions::default()).map_err(|e| Bad(String::from(say!("The solids could not be handed over: {e}"))))?;
        let mut ir = CadIr::empty();
        ir.geometry = d.ir().geometry.clone();
        crate::mend::ends(&mut ir.geometry);
        ir.tolerances = d.ir().tolerances;
        if ir.geometry.bodies.len() != list.len() { return Err(bad(word!("Not every solid could be handed over."))); }
        for (b, s) in ir.geometry.bodies.iter_mut().zip(&built.bodies) { b.color = part.bodies.get(&s.id).and_then(app_doc::BodyLook::rgb).and_then(crate::look::said); }
        // SolidWorks paints faces, not bodies.
        let (mut notes, mut left) = (vec![], 0);
        if kind == Kind::SolidWorks { crate::look::paint(&mut ir.geometry); }
        let ids: Vec<BodyId> = ir.geometry.bodies.iter().map(|b| b.id.clone()).collect();
        for (id, s) in ids.iter().zip(&built.bodies) {
            let own: Vec<(usize, [u8; 3])> = s.faces.iter().enumerate().filter_map(|(k, f)| Some((k, part.faces.get(f)?.rgb()))).collect();
            if !own.is_empty() { left += if kind == Kind::SolidWorks { crate::look::spots(&mut ir.geometry, id, &s.body, &own) } else { own.len() }; }
        }
        if left > 0 { notes.push(String::from(say!("The colours of single faces were left out ({left})."))); }
        let mut s = Self { kind, part, ir, notes, params: HashMap::new(), count: 0, whole: steps };
        s.parameters(built)?;
        // In the order they were made, each with the state after it.
        let mut members = vec![];
        let mut states: Vec<(FeatureId, usize)> = vec![];
        for q in &live {
            match &q.does {
                Does::Sketch(_) => match s.sketch(q, built) { Ok(f) => members.push(Member::Feature(f)), Err(e) => s.notes.push(String::from(say!("{} was left out: {e}", q.name))) },
                Does::Extrude(e) if steps => {
                    let f = s.extrude(q, e, built)?;
                    members.push(Member::Feature(f.clone()));
                    states.push((f, built.step(q.id).map_or(0, |d| d.bodies.len())));
                }
                _ => {}
            }
        }
        if !steps {
            let f = feature_id(s.part.last + 1)?;
            s.ir.design.features.push(plain(f.clone(), word!("Solid"), Op::Stored { bodies: Some(s.ir.geometry.bodies.iter().map(|b| b.id.clone()).collect()), tessellations: vec![], origin: cadmpeg_ir::design::feature::StoredOrigin::Base {}, native_options: NativeOptions::new(), source_settings: NativeOptions::new() }));
            members.push(Member::Feature(f));
            let n = solid.len();
            if n > 0 { s.notes.push(String::from(say!("{n} step became one exact solid; the sketches and parameters are there on their own.|{n} steps became one exact solid; the sketches and parameters are there on their own."))); }
        }

        s.scope(members, &states)?;
        Ok(s)
    }

    fn parameters(&mut self, built: &Built) -> Res<()> {
        for (i, p) in self.part.params.iter().enumerate() { self.params.insert(p.id.clone(), id(ParameterId::mint(format!("{KIND}:parameter#u{i}")).ok())?); }
        for (i, p) in self.part.params.iter().enumerate() {
            let v = built.values.get(&p.id).ok_or_else(|| bad(String::from(say!("{} cannot be worked out.", p.id))))?;
            let k = self.params[&p.id].clone();
            let mut d = parameter(k, &p.id, said(self.kind, &p.v.0, v, false, &self.params), v, false, Some(i as u32))?;
            d.comment = (!p.note.is_empty()).then(|| p.note.clone());
            self.ir.design.parameters.push(d);
        }
        Ok(())
    }
    /// A number of a step as a parameter that belongs to it.
    fn owned(&mut self, of: &FeatureId, text: &str, v: f64, angle: bool) -> Res<ParameterId> {
        self.count += 1;
        let names: BTreeSet<&String> = self.params.keys().collect();
        let mut n = self.count;
        while names.contains(&format!("d{n}")) { n += 1000; }
        let k = id(ParameterId::mint(format!("{KIND}:parameter#d{n}")).ok())?;
        let mut p = parameter(k.clone(), &format!("d{n}"), said(self.kind, text, v, angle, &self.params), v, angle, None)?;
        p.owner = Some(ParameterOwner::Feature(of.clone()));
        self.ir.design.parameters.push(p);
        Ok(k)
    }

    fn sketch(&mut self, q: &app_doc::Step, built: &Built) -> Res<FeatureId> {
        let flat = built.flats.get(&q.id).ok_or_else(|| bad(word!("it was not worked out.")))?;
        let s = &flat.plan.sketch;
        // the library drops a sketch without a single curve, and says nothing
        if s.entities().iter().all(|e| matches!(e.what, Entity::Dot { .. })) { return Err(bad(word!("it has no lines, only points."))); }
        if s.entities().iter().any(|e| e.what.is_curve() && !e.help) { return Err(bad(word!("it has a free curve, which a new file cannot have yet."))); }
        if !flat.plan.texts.is_empty() { return Err(bad(word!("it has a text, which a new file cannot have yet."))); }
        let (sid, fid) = (sketch_id(q.id)?, feature_id(q.id)?);
        let (plane, frame, turn) = seat(&flat.frame).ok_or_else(|| bad(word!("it lies on a leaning plane, which a new file cannot have yet.")))?;
        let at = |p: PointId| -> Res<_> { let p = s.point(p).ok_or_else(|| bad(word!("a point is gone.")))?; point2(turn.0[0] * p.x + turn.1[0] * p.y, turn.0[1] * p.x + turn.1[1] * p.y) };
        let mirrored = turn.0[0] * turn.1[1] - turn.0[1] * turn.1[0] < 0.0;
        let length = |v: f64| cadmpeg_ir::scalar::PositiveLength::new(v).ok_or_else(|| bad(word!("a circle has no size.")));
        let mut points: BTreeMap<PointId, Vec<(SketchEntityId, DefiningRole)>> = BTreeMap::new();
        let mut entities = vec![];
        for e in s.entities() {
            let n = entity_id(q.id, &format!("c{}", e.id.number()))?;
            let mut role = |p: PointId, r: DefiningRole| points.entry(p).or_default().push((n.clone(), r));
            let c = match e.what {
                Entity::Line { a, b } => { role(a, DefiningRole::Start); role(b, DefiningRole::End); PlanarCurve::Line { start: at(a)?, end: at(b)? } }
                Entity::Circle { c, .. } => { role(c, DefiningRole::Center); PlanarCurve::Circle { center: at(c)?, radius: length(s.radius(e.id).unwrap_or(0.0))? } }
                Entity::Arc { c, a, b } => {
                    let (a, b) = if mirrored { (b, a) } else { (a, b) };
                    role(c, DefiningRole::Center); role(a, DefiningRole::Start); role(b, DefiningRole::End);
                    let (m, p, z) = (at(c)?.get(), at(a)?.get(), at(b)?.get());
                    let way = |p: cadmpeg_ir::math::Point2| (p.v - m.v).atan2(p.u - m.u);
                    let (w0, mut w1) = (way(p), way(z));
                    while w1 <= w0 { w1 += std::f64::consts::TAU; }
                    let angle = |v: f64| cadmpeg_ir::scalar::Angle::new(v).ok_or_else(|| bad(word!("an arc has no angle.")));
                    PlanarCurve::Arc { center: at(c)?, radius: length(s.radius(e.id).unwrap_or(0.0))?, start: angle(w0)?, end: angle(w1)? }
                }
                Entity::Dot { p } => { points.entry(p).or_default(); continue; }
                _ => continue,
            };
            entities.push(entity(n, &sid, c, vec![], e.help));
        }
        for (p, of) in &points { entities.push(entity(entity_id(q.id, &format!("p{}", number(*p)))?, &sid, PlanarCurve::Point(at(*p)?), of.iter().map(|(of, role)| EntityRole { of: of.clone(), role: role.clone() }).collect(), false)); }
        let known: BTreeSet<SketchEntityId> = entities.iter().map(|e| e.id.clone()).collect();
        self.ir.design.sketch_entities.extend(entities);
        // The rules, as far as the other program has the same.
        let level_x = turn.0[1].abs() < 1e-9;
        let mut left = 0;
        for c in s.constraints() {
            let pt = |p: PointId| if p == PointId::ORIGIN { Some(Operand::Frame(PrincipalEntity::Origin)) } else { entity_id(q.id, &format!("p{}", number(p))).ok().filter(|i| known.contains(i)).map(Operand::Entity) };
            let en = |e: EntityId| entity_id(q.id, &format!("c{}", e.number())).ok().filter(|i| known.contains(i));
            let eo = |e: EntityId| en(e).map(Operand::Entity);
            let flat = |level: bool, s: Flat| { let (a, b) = match s { Flat::Line(l) => (eo(l)?, None), Flat::Points(a, b) => (pt(a)?, Some(pt(b)?)) }; Some(if level == level_x { SketchRelation::Horizontal { a, b } } else { SketchRelation::Vertical { a, b } }) };
            let size = |me: &mut Self, angle: bool| -> Option<ParameterId> { if c.driven { return None; } let t = c.text.clone().or_else(|| c.name.is_none().then(|| exact(c.value))).unwrap_or_else(|| exact(c.value)); me.owned(&fid, &t, c.value.abs(), angle).ok() };
            let two = |a: EntityId, b: EntityId| Some((eo(a)?, eo(b)?));
            let r = match c.kind {
                K::Level(x) => flat(true, x),
                K::Upright(x) => flat(false, x),
                K::Together(a, b) => pt(a).zip(pt(b)).map(|(a, b)| SketchRelation::Coincident { a, b }),
                K::On(p, e) => pt(p).zip(eo(e)).map(|(a, b)| SketchRelation::Coincident { a, b }),
                K::Middle(p, e) => match pt(p) { Some(Operand::Entity(point)) => eo(e).map(|of| SketchRelation::Midpoint { point, of }), _ => None },
                K::Parallel(a, b) => two(a, b).map(|(a, b)| SketchRelation::Parallel { a, b }),
                K::Square(a, b) => two(a, b).map(|(a, b)| SketchRelation::Perpendicular { a, b }),
                K::Inline(a, b) => two(a, b).map(|(a, b)| SketchRelation::Collinear { a, b }),
                K::Tangent(a, b) => two(a, b).map(|(a, b)| SketchRelation::Tangent { a, b, contact: None }),
                K::Curvature(a, b) => two(a, b).map(|(a, b)| SketchRelation::Curvature { a, b, contact: None }),
                K::Concentric(a, b) => two(a, b).map(|(a, b)| SketchRelation::Concentric { a, b }),
                K::Equal(a, b) => en(a).zip(en(b)).map(|(a, b)| SketchRelation::Equal { members: vec![Operand::Entity(a), Operand::Entity(b)] }),
                K::Alike(a, b, l) => match (pt(a), pt(b), eo(l)) { (Some(a), Some(b), Some(about)) => Some(SketchRelation::Symmetric { a, b, about }), _ => None },
                K::Len(l) => match s.entity(l).and_then(|e| e.ends()) { Some([a, b]) => match (pt(a), pt(b)) { (Some(a), Some(b)) => size(self, false).map(|v| distance(a, b, DistanceAxis::Aligned, v)), _ => None }, None => None },
                K::Dist { p, q: r, along } => match (pt(p), pt(r)) { (Some(a), Some(b)) => { let w = match along { None => DistanceAxis::Aligned, Some(w) => if (w == Way::X) == level_x { DistanceAxis::Horizontal } else { DistanceAxis::Vertical } }; size(self, false).map(|v| distance(a, b, w, v)) } _ => None },
                K::Gap(p, l) => match (pt(p), eo(l)) { (Some(a), Some(b)) => size(self, false).map(|v| distance(a, b, DistanceAxis::Aligned, v)), _ => None },
                K::Apart(a, b) if s.radius(a).is_none() => match two(a, b) { Some((a, b)) => size(self, false).map(|v| distance(a, b, DistanceAxis::Aligned, v)), None => None },
                K::Dia(e) => match en(e) { Some(of) => size(self, false).map(|v| SketchRelation::Radial { of, measure: RadialMeasure::Diameter, value: Dimension::Parameter(v) }), None => None },
                K::Rad(e) => match en(e) { Some(of) => size(self, false).map(|v| SketchRelation::Radial { of, measure: RadialMeasure::Radius, value: Dimension::Parameter(v) }), None => None },
                K::Angle(a, b) if c.value > 0.0 && c.value < 180.0 => match two(a, b) { Some((a, b)) => size(self, true).map(|v| SketchRelation::Angle { between: AngleOperands::Between([a, b]), sector: Some(AngleSector::Minor), value: Dimension::Parameter(v) }), None => None },
                _ => None,
            };
            let Some(relation) = r else { left += 1; continue };
            self.ir.design.sketch_constraints.push(SketchConstraint { id: id(SketchConstraintId::mint(format!("{KIND}:constraint#{}-{}", q.id, c.id.number())).ok())?, sketch: sid.clone(), relation, name: None, active: None, native_options: NativeOptions::new(), source_settings: NativeOptions::new(), native_ref: None });
        }
        if left > 0 { self.notes.push(String::from(say!("{name}: {left} rule or size has no match in a new file.|{name}: {left} rules or sizes have no match in a new file.", name = q.name))); }
        self.ir.design.sketches.push(Sketch {
            id: sid.clone(), owner: fid.clone(), name: Some(q.name.clone()),
            plane: SketchPlane::Placed(Box::new(Construction { inputs: vec![ConstructionInput { role: Some(InputRole { subject: Subject::Whole, relation: Relation::Coincident }), reference: Some(InputReference::Picks(pick(PickTarget::Principal { entity: plane, container: None })?)), value: None, reversed: None }], after: vec![], solution: None, mode: None, resolved: Some(frame), resolved_in: BTreeMap::new() })),
            origin: None, solve: SketchSolve { state: None, status: EvaluationStatus::Current }, loops: vec![], native_options: NativeOptions::new(), source_settings: NativeOptions::new(), native_ref: None,
        });
        self.ir.design.features.push(plain(fid.clone(), &q.name, Op::Sketch(sid)));
        Ok(fid)
    }

    fn extrude(&mut self, q: &app_doc::Step, e: &app_doc::steps::Extrude, built: &Built) -> Res<FeatureId> {
        let fid = feature_id(q.id)?;
        let sid = sketch_id(e.of)?;
        if !e.shapes.is_empty() { return Err(bad(word!("only some of the shapes of its sketch are used."))); }
        let flat = built.flats.get(&e.of).ok_or_else(|| bad(word!("its sketch is gone.")))?;
        let frame = self.ir.design.sketches.iter().find(|s| s.id == sid).and_then(|s| if let SketchPlane::Placed(c) = &s.plane { c.resolved.clone() } else { None }).ok_or_else(|| bad(word!("its sketch could not be written.")))?;
        let h = built.values.num(&e.h).map_err(bad)?;
        let up = flat.frame.z() * if e.flip { -1.0 } else { 1.0 } * h.signum();
        let along = up.dot(crate::sketch::vec3(frame.z_axis.as_raw())) > 0.0;
        let text = if h < 0.0 { Num(format!("-({})", e.h.0)) } else { e.h.clone() };
        let depth = self.owned(&fid, &text.0, h.abs(), false)?;
        self.ir.design.features.push(plain(fid.clone(), &q.name, Op::Extrude(Box::new(Extrude {
            profile: pick(PickTarget::Sketch(sid))?, loops: None,
            direction: Some(ExtrudeDirection::ProfileNormal { reversed: Some(Dimension::Literal(!along)) }), origin: Some(ExtrudeOrigin::ProfilePlane),
            span: Some(Span::Between { start: Box::new(Limit::AtOrigin), end: Box::new(Limit::Amount(Dimension::Parameter(depth))) }),
            draft: None, fit: None, outside: None, sheet_cut: None, output: SolidOutput { body: Some(BodyForm::Solid), boolean: Some(Boolean::NewBody) }, native_options: NativeOptions::new(), source_settings: NativeOptions::new(),
        }))));
        Ok(fid)
    }

    fn scope(&mut self, members: Vec<Member>, states: &[(FeatureId, usize)]) -> Res<()> {
        let line = id(ContainerId::mint(format!("{KIND}:container#timeline")).ok())?;
        let bodies: Vec<BodyId> = self.ir.geometry.bodies.iter().map(|b| b.id.clone()).collect();
        let last = members.last().cloned().ok_or_else(|| bad(word!("There is nothing to write.")))?;
        self.ir.design.containers.push(Container::Ordered { id: line.clone(), name: None, kind: OrderedKind::Timeline, members, folders: vec![], rollback: Some(Rollback::End), placement: None });
        let mut top = cadmpeg_ir::products::ProductDefinition::new(root()?, cadmpeg_ir::products::Storage::Embedded);
        top.label = cadmpeg_label(&self.part.name);
        top.bodies = bodies.clone();
        self.ir.model.product_definitions.push(top);
        let at = Position::After(last);
        // Every step before the last one has fewer bodies.
        for (f, n) in states.iter().rev().skip(1) {
            let keep = cadmpeg_ir::queries::ExtentIndex::new(&self.ir.geometry).and_then(|i| i.records(&bodies[..*n])).map_err(|e| Bad(e.to_string()))?;
            self.ir.design.evaluations.push(Evaluation { id: id(EvaluationId::mint(format!("{KIND}:evaluation#{}", self.ir.design.evaluations.len())).ok())?, scope: root()?, configuration: None, of: Evaluated::State(Position::After(Member::Feature(f.clone()))), status: EvaluationStatus::Current, content: Some(StateContent { base: StateBase::Empty, delta: StateDelta { records: keep, ..Default::default() } }), native_ref: None });
        }
        self.ir.design.scopes.push(DesignScope { definition: root()?, roots: vec![line], active_configuration: None, active_arrangements: BTreeSet::new(), occurrences: BTreeMap::new(), current: vec![CurrentState { at, bodies, poses: BTreeMap::new(), status: EvaluationStatus::Current, native_ref: None }], unproduced: BTreeSet::new(), unstated: None });
        Ok(())
    }

    /// Writes the file, reads it again and holds the solids against those of the part.
    fn write(&mut self, built: &Built) -> Res<Saved> {
        let bytes = put(self.kind, EncodeInput::new(&self.ir, None).with_missing_states(MissingStateForm::GeometryTrue))?;
        let (_, back) = decode(&bytes)?;
        let ir = back.ir();
        let ids: Vec<BodyId> = ir.geometry.bodies.iter().map(|b| b.id.clone()).collect();
        let (got, lost, _) = solid::Solids::default().read(&ir.geometry, &ids);
        if let Some((n, e)) = lost.first() { return Err(bad(String::from(say!("{n} did not come back out of the file: {e}")))); }
        let of = |l: Vec<Res<Measure>>| l.into_iter().collect::<Res<Vec<_>>>();
        let (have, mut want) = (of(got.iter().map(|s| Measure::of(&s.body)).collect())?, of(built.bodies.iter().map(|b| Measure::of(&b.body)).collect())?);
        if have.len() != want.len() || !have.iter().all(|h| want.iter().position(|w| w.same(h)).map(|i| want.swap_remove(i)).is_some()) { return Err(bad(word!("The solids in the file are not those of the part."))); }
        Ok(Saved { bytes, notes: std::mem::take(&mut self.notes), whole: self.whole })
    }
}

fn cadmpeg_label(n: &str) -> Option<String> { (!n.trim().is_empty()).then(|| n.to_string()) }
fn point2(u: f64, v: f64) -> Res<cadmpeg_ir::scalar::FinitePoint2> { cadmpeg_ir::scalar::FinitePoint2::new(cadmpeg_ir::math::Point2 { u: u + 0.0, v: v + 0.0 }).ok_or_else(|| bad(word!("a point is out of range."))) }
fn distance(a: Operand<Planar>, b: Operand<Planar>, along: DistanceAxis<Planar>, v: ParameterId) -> SketchRelation<Planar> { SketchRelation::Distance { a, b, along: Some(along), doubled: None, value: Dimension::Parameter(v) } }
fn entity(id: SketchEntityId, sketch: &SketchId, c: PlanarCurve, roles: Vec<EntityRole<Planar>>, help: bool) -> SketchEntity<Planar> { SketchEntity { id, sketch: sketch.clone(), definition: EntityDefinition::Free(c), roles, construction: help.then_some(true), centerline: None, native: None, native_options: NativeOptions::new(), source_settings: NativeOptions::new(), native_ref: None } }
fn plain(id: FeatureId, name: &str, operation: Op) -> Feature { Feature { id, name: Some(name.to_string()), suppressed: None, definition: FeatureDefinition { operation, assembly: None, refine: None, fuzzy_tolerance: None }, placement: None, component: None, driven_by: None, unstated: None, native_ref: None } }
fn pick(target: PickTarget) -> Res<Selection<Ordered>> { Ok(Selection { at: Anchor::Input, picks: Picks::Named(Members::new(vec![Picked { target, context: None, native: None, domain: None, witness: None, resolved: None, resolution: None }]).map_err(bad)?), native: None }) }
fn parameter(id: ParameterId, name: &str, e: Expression, v: f64, angle: bool, position: Option<u32>) -> Res<DesignParameter> {
    let one = std::num::NonZeroI8::new(1).ok_or_else(|| bad(word!("The number 1 cannot be written")))?;
    Ok(DesignParameter { id, scope: root()?, owner: None, position, name: cadmpeg_core::text::NonBlankString::new(name), kind: Some(ValueKind::Quantity(if angle { Quantity::ANGLE } else { Quantity::LENGTH })), unit: Some(Unit(vec![UnitFactor { symbol: if angle { UnitSymbol::Deg } else { UnitSymbol::Mm }, power: one }])), definition: ParameterDefinition::Expression(e), value: Some(ParameterValue::Number(real(if angle { v.to_radians() } else { v })?)), display: None, tolerance: None, decimals: None, comment: None, native_options: NativeOptions::new(), source_settings: NativeOptions::new(), native_ref: None })
}

/// The turn from a plane of the part into the frame that Fusion gives a sketch on one of its three planes.
type Bend = ([f64; 2], [f64; 2]);
fn seat(f: &Frame) -> Option<(PrincipalEntity, FrameValue, Bend)> {
    // Fusion draws on XZ with X to the right and -Z up, and on YZ with Y to the right and Z up.
    let all = [(PrincipalEntity::XyPlane, Vec3::X, Vec3::Y), (PrincipalEntity::XzPlane, Vec3::X, -Vec3::Z), (PrincipalEntity::YzPlane, Vec3::Y, Vec3::Z)];
    for (p, x, y) in all {
        let z = x.cross(y);
        if z.cross(f.z()).norm() > 1e-9 { continue; }
        let o = z * f.origin().dot(z);
        let u = |v: Vec3| cadmpeg_ir::scalar::UnitVector3::new(cadmpeg_ir::math::Vector3 { x: v.x + 0.0, y: v.y + 0.0, z: v.z + 0.0 });
        let frame = FrameValue { origin: cadmpeg_ir::scalar::FinitePoint3::new(cadmpeg_ir::math::Point3 { x: o.x + 0.0, y: o.y + 0.0, z: o.z + 0.0 })?, x_axis: u(x)?, y_axis: u(y)?, z_axis: u(z)? };
        return Some((p, frame, ([f.x().dot(x), f.x().dot(y)], [f.y().dot(x), f.y().dot(y)])));
    }
    None
}

/// The exact solids of a file as STEP, without making a part of it.
pub fn as_step_file(bytes: &[u8]) -> Res<Vec<u8>> { as_step(&decode(bytes)?.1.ir().geometry).map_err(Bad) }

/// The number of a point, which only its own crate can read directly.
fn number(p: PointId) -> String { format!("{p:?}").chars().filter(char::is_ascii_digit).collect() }
