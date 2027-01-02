//! A line that is typed below the script: it changes a number, becomes steps of the part, or asks something.
//!
//! What a line makes is an ordinary step. Sums in it stay sums, and where the part has a flat face at the right place the
//! step stands on that face, so it follows the part as if it had been made with a tool.
use ecad_say::{Said as Told, say, word};
use super::pencil::{cage, shapes};
use super::pick::topo;
use super::write::{copies, marks, write_named};
use super::{Script, num, sentence, told};
use crate::run::middle;
use crate::{Built, Engine, Is, Order, Solid, fine_for, flat, pick_edge};
use app_doc::names::{Body as Name, Face};
use app_doc::steps::*;
use app_doc::{Param, Part, sums};
use app_sketch::{ConKind, Entity, Exact, PointId, Sketch as Paper, Span};
use app_stage::mesh::Ray;
use kern_math::{Aabb3, Frame, Point2, Transform, Vec3};
use kern_occt::{Body, Occt};
use kern_script::ast::{Arg, BinOp, Expr, Kind as Ex, StmtKind};
use kern_script::kernel::{Bend, FaceKind, KResult, Kernel, Mass, Nurbs, Profile, Seg2};
use kern_script::select::{Ids, Sel, Topo, What, Word, list, pick};
use kern_script::world::World;
use kern_script::{Options, Runner};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Why a line does not work, as a sentence.
type Say<T> = Result<T, Told>;

/// What a typed line comes to.
#[derive(Clone, Debug)]
pub enum Said {
    /// The part with the line in it, the steps that it made, the bodies they are meant for, and what happened in a few words.
    Part { part: Box<Part>, made: Vec<u32>, on: Vec<Name>, say: Told },
    Fact(Fact),
    /// Edges or faces that the words fit, to be picked, and what they are.
    Picks { on: Vec<Pick>, say: Told },
    /// Only the language itself can answer this; see [`ask`].
    Ask,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fact { Volume(f64), Area(f64), Center(Vec3), Size(Vec3), Box(Aabb3), Solids(usize), Valid(bool), Number(f64) }

/// Reads a line that stands below the script of a part.
pub fn read(eng: &Engine, part: &Part, built: &Built, script: &Script, line: &str) -> Say<Said> {
    let p = kern_script::parse(line);
    if let Some(e) = p.errors.first() { return Err(told(&e.msg, e.fix.as_deref())); }
    let [s] = &p.stmts[..] else { return Err(if p.stmts.is_empty() { say!("There is nothing in this line") } else { say!("Type one thing at a time") }) };
    let r = Reader { eng, part, built, script, src: line, copied: copies(eng, built), next: part.clone(), made: vec![], on: vec![], name: None };
    match &s.kind {
        StmtKind::Assign { vars, value } if vars.len() == 1 => r.assign(&vars[0], value),
        StmtKind::Assign { vars, value } if vars.len() == 2 && split_of(value).is_some() => r.halves(value, None),
        StmtKind::Aug { var, op, value } => r.change(var, *op, value),
        StmtKind::Expr(e) => r.call(e),
        StmtKind::For { .. } | StmtKind::While { .. } => Err(say!("A loop has no step of its own. ring(6,20) and grid(3,2,10,10) give many places at once, and Pattern repeats a step.")),
        StmtKind::If { .. } | StmtKind::Def(_) | StmtKind::Return(_) | StmtKind::Assert(_) => Err(say!("This works in a script of its own, but a part has no step for it")),
        _ => Err(say!("A part has no step for this")),
    }
}

/// Builds the part with the line in it. Gives the first thing that is wrong with one of the new steps as a sentence, and
/// otherwise the bodies that it changed although they were not meant. `None` when it was stopped.
pub fn checked(eng: &Engine, part: &Part, made: &[u32], on: &[Name], how: &Order) -> Option<Say<Vec<Name>>> {
    let b = eng.build(part, how)?;
    let mut others = vec![];
    for id in made {
        let Some(d) = b.step(*id) else { continue };
        match &d.is {
            Is::Fails(f) => return Some(Err(match f.fixes.first() { Some(x) => f.why.clone().sentence().then(x.say.clone().sentence(), " "), None => f.why.clone() })),
            Is::Waits(_) => return Some(Err(say!("It needs a step that does not work"))),
            _ => {}
        }
        for n in d.did.met.iter().flat_map(|m| &m.1) { if !on.is_empty() && !on.contains(n) && !made.contains(&n.step) && !others.contains(n) { others.push(*n); } }
    }
    Some(Ok(others))
}

/// What is wrong with a script that leaves the program: run by itself, it has to make the part again. Nothing where it does, or where it was stopped.
pub fn amiss(s: &Script, built: &Built, opt: &Options) -> Option<Told> {
    if !s.files.is_empty() { return Some(say!("The script loads shapes that only Falkonda has, so it does not run anywhere else. Send the part as a STEP file instead.")); }
    if !s.unsaid.is_empty() { return Some(say!("The script leaves out steps it has no words for, so it makes another part. Send the part as a STEP file instead.")); }
    let r = Runner::new(Occt).run(&s.text(), opt);
    if opt.cancel.is_cancelled() { return None; }
    if let Some(e) = r.errors.first() { return Some(say!("The script stops at line {}: {}. Send the part as a STEP file instead.", e.line, told(&e.msg, None))); }
    let sizes = |l: &mut dyn Iterator<Item = &Body>| l.map(|b| Occt.mass(b).ok()).collect::<Option<Vec<_>>>();
    let is = sizes(&mut built.bodies.iter().map(|b| &b.body))?;
    let made = sizes(&mut r.bodies.iter().filter(|(n, _)| s.out.contains(n)).flat_map(|(_, l)| l.iter()))?;
    let like = |a: &Mass, b: &Mass| (a.volume - b.volume).abs() <= 1e-4 * b.volume.abs().max(1.0) && (a.area - b.area).abs() <= 1e-4 * b.area.abs().max(1.0) && (a.center - b.center).norm() < 1e-2;
    // each body has a twin of its own
    let mut left = made.clone();
    let all = is.iter().all(|b| left.iter().position(|a| like(a, b)).map(|i| left.swap_remove(i)).is_some());
    (!all || !left.is_empty()).then(|| say!("The script makes a part that differs a little from this one. Send the part as a STEP file instead."))
}

/// Asks the language itself, behind the whole script of the part. Gives what it prints.
pub fn ask(run: &mut Runner<Occt>, eng: &Engine, part: &Part, built: &Built, line: &str, opt: &Options) -> Say<String> { ask_in(run, None, &write_named(eng, part, built), line, opt) }
/// The same in a world with words of its own, behind a script that was written before.
pub fn ask_in(run: &mut Runner<Occt>, world: Option<&mut dyn World>, s: &Script, line: &str, opt: &Options) -> Say<String> {
    let text = s.text();
    let n = text.lines().count() as u32;
    let inputs = s.files.iter().map(|(n, d)| (n.clone(), d.as_bytes().into())).collect();
    let (src, opt) = (format!("{text}{line}\n"), Options { inputs, limits: opt.limits.clone(), cancel: opt.cancel.clone(), export_dir: None, pool: opt.pool.clone() });
    let r = match world { Some(w) => run.run_in(w, &src, &opt), None => run.run(&src, &opt) };
    if let Some(e) = r.errors.iter().find(|e| e.line > n) { return Err(told(&e.msg, e.fix.as_deref())); }
    if !r.errors.is_empty() { return Err(say!("The script of this part does not run, so it cannot be asked")); }
    if !r.exports.is_empty() { return Err(say!("Files are written with Export, which shows what goes into them")); }
    let said: Vec<&str> = r.output.iter().filter(|o| o.0 > n).map(|o| o.1.as_str()).collect();
    // it repeats the question where that is one expression
    let (own, q) = (said.join(", "), line.trim());
    Ok(own.strip_prefix(q).and_then(|s| s.strip_prefix(" = ").or(s.strip_prefix(": "))).map_or(own.clone(), str::to_string))
}

struct Reader<'a> {
    eng: &'a Engine, part: &'a Part, built: &'a Built, script: &'a Script, src: &'a str,
    copied: std::collections::HashMap<(u32, u32), u32>,
    /// The part with what the line has made so far.
    next: Part, made: Vec<u32>, on: Vec<Name>,
    /// How the new step is called.
    name: Option<String>,
}

/// The arguments of a call: those with a name, and the others in their order.
const DRAWN: &str = word!("A line that is no edge is drawn first: make a sketch of it, and pick it in the window");

struct Args<'e> { by: BTreeMap<&'e str, &'e Expr>, rest: Vec<&'e Expr> }

/// The faces and edges of a few bodies, and what a selection can speak of on them.
struct Look<'b> { of: Vec<&'b Solid>, topo: Topo, marks: BTreeMap<u32, Vec<u32>>, passing: Arc<[u32]> }

/// A body that a line describes, before it has become a step.
#[derive(Clone, Debug)]
struct Lump { form: Form, /** How far it goes along `n`. */ h: Num, /** Half of it to each side. */ both: bool, /** Its own x and z in the space, and its middle. */ u: Vec3, n: Vec3, at: [Num; 3], more: Option<More> }
#[derive(Clone, Debug)]
enum Form { Rect { w: Num, l: Num, r: Num }, Circle { d: Num }, Slot { l: Num, d: Num }, /** Anything else that is flat, where it lies in the space. */ Drawn(Vec<Profile>), Ball { d: Num }, Cone { d: Num, d2: Num }, Ring { d: Num, d2: Num } }
/// Where more of the same stand.
#[derive(Clone, Debug)]
enum More { Around { axis: Axis, n: Num, turn: Num }, Grid { n: Num, gap: Num, m: Num, gap2: Num }, At(Vec<Vec3>) }
/// The places of a hole.
enum Spots { Ring { n: Num, r: Num, start: Num }, At(Vec<[Option<Num>; 3]>) }

fn odd(e: kern_script::KernelError) -> Told { told(&e.message, e.hint.as_deref()) }
fn axis_of(k: usize) -> Vec3 { [Vec3::X, Vec3::Y, Vec3::Z][k] }
fn part_of(v: Vec3, k: usize) -> f64 { [v.x, v.y, v.z][k] }
/// The axis that a direction runs along, and which way.
fn main(d: Vec3) -> Option<(usize, bool)> { (0..3).find(|k| part_of(d, *k).abs() > 1.0 - 1e-9).map(|k| (k, part_of(d, k) > 0.0)) }

// ---- numbers that stay sums ----
fn exact(v: f64) -> Num { Num(num(v)) }
/// Whether a form has no open border.
fn shut(c: &kern_form::Cage) -> bool { c.check().is_ok_and(|n| n.closed()) }
fn zero() -> Num { Num::from(0.0) }
fn plain(n: &Num) -> Option<f64> { if sums::plain(&n.0) { sums::evaluate(&n.0, &|_| None).ok() } else { None } }
fn nothing(n: &Num) -> bool { plain(n) == Some(0.0) }
fn one_word(t: &str) -> bool { t.chars().all(|c| c.is_alphanumeric() || c == '_') }
fn neg(n: &Num) -> Num { match plain(n) { Some(v) => exact(-v + 0.0), None if one_word(&n.0) => Num(format!("-{}", n.0)), None => match n.0.strip_prefix('-').filter(|r| one_word(r)) { Some(r) => Num(r.into()), None => Num(format!("-({})", n.0)) } } }
fn add(a: &Num, b: &Num) -> Num {
    match (plain(a), plain(b)) {
        (Some(x), Some(y)) => exact(x + y),
        (Some(0.0), _) => b.clone(),
        (_, Some(0.0)) => a.clone(),
        _ => Num(match b.0.trim().strip_prefix('-') { Some(r) => format!("{} - {r}", a.0), None => format!("{} + {}", a.0, b.0) }),
    }
}
fn times(n: &Num, k: f64) -> Num {
    match plain(n) {
        Some(v) => exact(v * k),
        None if k == 1.0 => n.clone(),
        None if k == -1.0 => neg(n),
        None => { let t = if one_word(&n.0) { n.0.clone() } else { format!("({})", n.0) }; Num(if k == 0.5 { format!("{t}/2") } else { format!("{t}*{}", num(k)) }) }
    }
}

impl<'e> Args<'e> {
    fn new(args: &'e [Arg]) -> Self {
        let other = |n: &'e str| match n { "radius" => "r", "diameter" | "dia" => "d", "height" => "h", n => n };
        Self { by: args.iter().filter_map(|a| Some((other(a.name.as_deref()?), &a.value))).collect(), rest: args.iter().filter(|a| a.name.is_none()).map(|a| &a.value).collect() }
    }
    fn take(&mut self, n: &str) -> Option<&'e Expr> { self.by.remove(n) }
    /// The one with this name, else the next of the others.
    fn next(&mut self, n: &str) -> Option<&'e Expr> { self.take(n).or_else(|| if self.rest.is_empty() { None } else { Some(self.rest.remove(0)) }) }
    /// Nothing may be left over.
    fn end(&self, of: &str) -> Say<()> {
        if let Some(n) = self.by.keys().next() { return Err(say!("{of} has no {n}= here")); }
        if self.rest.is_empty() { Ok(()) } else { Err(say!("{of} takes fewer numbers")) }
    }
}

impl<'a> Reader<'a> {
    fn text(&self, e: &Expr) -> &'a str { self.src.get(e.span.0..e.span.1).unwrap_or_default() }
    fn ready(self, say: impl Into<Told>) -> Said { Said::Part { part: Box::new(self.next), made: self.made, on: self.on, say: say.into() } }
    /// What a number comes to.
    fn v(&self, n: &Num) -> f64 { self.built.values.num(n).unwrap_or(0.0) }

    // ---- names ----
    /// What a number of the script is called in the part.
    fn own(&self, word: &str) -> String { self.script.names.iter().find(|n| n.1 == word).map_or_else(|| word.to_string(), |n| n.0.clone()) }
    /// The bodies of a variable. With a single one, `b` always means that.
    fn body(&self, word: &str) -> Option<Vec<Name>> {
        let l = &self.script.holds;
        l.iter().find(|v| v.0 == word).or(if word == "b" && l.len() == 1 { l.first() } else { None }).map(|v| v.1.clone())
    }
    fn bodies(&self, e: &Expr) -> Option<Vec<Name>> {
        match &e.kind { Ex::Name(n) => self.body(n), Ex::List(l) if !l.is_empty() => { let mut v = vec![]; for e in l { v.extend(self.bodies(e)?); } Some(v) } _ => None }
    }
    fn solids(&self, of: &[Name]) -> Vec<&'a Solid> { of.iter().filter_map(|n| self.built.body(*n)).collect() }
    /// A step by the name it has in the script or in the list of steps.
    fn step(&self, name: &str) -> Option<u32> {
        let quoted = format!("\"{name}\"");
        self.script.calls.iter().find(|c| *c.1 == quoted || *c.1 == name).map(|c| *c.0).or_else(|| self.part.steps.iter().find(|s| s.name.to_lowercase() == name.to_lowercase()).map(|s| s.id))
    }

    // ---- numbers ----
    fn value(&self, e: &Expr) -> Say<f64> {
        let odd = || say!("{} is not a number", self.text(e));
        Ok(match &e.kind {
            Ex::Num(v) => *v,
            Ex::Neg(a) => -self.value(a)?,
            Ex::Name(n) if &**n == "pi" => std::f64::consts::PI,
            Ex::Name(n) => self.built.values.get(&self.own(n)).ok_or_else(|| if self.body(n).is_some() { say!("{n} is a body, not a number") } else { say!("Nothing is called {n}") })?,
            Ex::Bin(op, a, b) => {
                let (x, y) = (self.value(a)?, self.value(b)?);
                if y == 0.0 && matches!(op, BinOp::Div | BinOp::FloorDiv | BinOp::Mod) { return Err(say!("Cannot divide by zero")); }
                match op { BinOp::Add => x + y, BinOp::Sub => x - y, BinOp::Mul => x * y, BinOp::Div => x / y, BinOp::FloorDiv => (x / y).floor(), BinOp::Mod => x - y * (x / y).floor(), BinOp::Pow => x.powf(y), BinOp::And => return Err(odd()) }
            }
            Ex::Call { name, args } => {
                let v = args.iter().map(|a| self.value(&a.value)).collect::<Say<Vec<_>>>()?;
                match (&**name, &v[..]) {
                    ("sqrt", [x]) if *x >= 0.0 => x.sqrt(), ("abs", [x]) => x.abs(), ("floor" | "int", [x]) => x.floor(), ("ceil", [x]) => x.ceil(), ("round", [x]) => x.round(), ("round", [x, n]) => { let k = 10f64.powf(*n); (x * k).round() / k }
                    ("sin", [x]) => x.to_radians().sin(), ("cos", [x]) => x.to_radians().cos(), ("tan", [x]) => x.to_radians().tan(), ("asin", [x]) => x.asin().to_degrees(), ("acos", [x]) => x.acos().to_degrees(), ("atan", [x]) => x.atan().to_degrees(), ("atan2", [y, x]) => y.atan2(*x).to_degrees(), ("hypot", [x, y]) => x.hypot(*y),
                    ("min", l) if !l.is_empty() => l.iter().copied().fold(f64::INFINITY, f64::min), ("max", l) if !l.is_empty() => l.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    _ => return Err(odd()),
                }
            }
            Ex::Index(l, i) => { let (l, i) = (self.row(l)?, self.value(i)?); let i = if i < 0.0 { i + l.len() as f64 } else { i }; *l.get(i as usize).ok_or_else(|| say!("{} has no such number", self.text(e)))? }
            Ex::Method { .. } => match self.fact(e) { Some(Fact::Volume(v) | Fact::Area(v)) => v, Some(Fact::Solids(n)) => n as f64, _ => return Err(odd()) },
            _ => return Err(odd()),
        })
    }
    /// A row of numbers, such as a point.
    fn row(&self, e: &Expr) -> Say<Vec<f64>> {
        match &e.kind {
            Ex::List(l) => l.iter().map(|e| self.value(e)).collect(),
            _ => match self.fact(e) { Some(Fact::Center(p) | Fact::Size(p)) => Ok(vec![p.x, p.y, p.z]), _ => Err(say!("{} is not a point", self.text(e))) },
        }
    }
    /// A number as the part keeps it: a sum stays one if the part can work it out as well.
    fn num(&self, e: &Expr) -> Say<Num> {
        let v = self.value(e)?;
        if !v.is_finite() { return Err(say!("{} is not a number", self.text(e))); }
        let mut t = sums::from_code(self.text(e));
        for (own, word) in self.script.names.iter().filter(|n| n.0 != n.1) { t = sums::rename(&t, word, own); }
        let same = self.built.values.of(&t).is_ok_and(|x| (x - v).abs() <= 1e-9 * v.abs().max(1.0));
        Ok(if sums::plain(&t) || !same { exact(v) } else { Num(t) })
    }
    fn is_number(&self, e: &Expr) -> bool { self.value(e).is_ok() }
    fn more(&self, e: Option<&Expr>, what: Told) -> Say<Num> { let n = self.num(e.ok_or(what)?)?; if self.v(&n) > 1e-9 { Ok(n) } else { Err(say!("{} has to be more than zero", self.text(e.unwrap_or_else(|| unreachable!())))) } }
    fn yes(&self, e: Option<&Expr>) -> Say<bool> { match e.map(|e| &e.kind) { None => Ok(false), Some(Ex::Bool(b)) => Ok(*b), _ => Err(say!("This is said with True or False")) } }
    fn dir(&self, e: &Expr) -> Say<Vec3> {
        let v = match &e.kind {
            Ex::Name(n) if &**n == "X" => Vec3::X, Ex::Name(n) if &**n == "Y" => Vec3::Y, Ex::Name(n) if &**n == "Z" => Vec3::Z,
            Ex::Neg(a) => -self.dir(a)?,
            Ex::List(_) => match self.row(e)?[..] { [x, y, z] => Vec3::new(x, y, z), _ => return Err(say!("A direction is X, Y, Z or three numbers")) },
            _ => return Err(say!("{} is not a direction. Use X, Y, Z or -X, -Y, -Z.", self.text(e))),
        };
        v.normalized().ok_or_else(|| say!("This direction is zero"))
    }
    /// Lines that give everything with a name its value, for the language itself.
    fn before(&self) -> String { self.script.names.iter().filter_map(|(own, word)| Some(format!("{word}={}\n", num(self.built.values.get(own)?)))).collect() }

    // ---- questions ----
    /// Something that is known about a body without asking the language.
    fn fact(&self, e: &Expr) -> Option<Fact> {
        let Ex::Method { recv, name, args } = &e.kind else { return None };
        let Ex::Name(b) = &recv.kind else { return None };
        if args.as_ref().is_some_and(|a| !a.is_empty()) { return None; }
        let of = self.solids(&self.body(b)?);
        let all = || of.iter().map(|s| Occt.bounds(&s.body)).collect::<KResult<Vec<_>>>().ok().map(|l| l.into_iter().fold(Aabb3::EMPTY, |a, b| a.union(b)));
        let mass = || of.iter().map(|s| s.body.mass()).collect::<KResult<Vec<_>>>().ok();
        Some(match &**name {
            "volume" => Fact::Volume(mass()?.iter().map(|m| m.volume).sum()),
            "area" => Fact::Area(mass()?.iter().map(|m| m.area).sum()),
            "center" => { let l = mass()?; let much = |m: &kern_script::kernel::Mass| if l.iter().all(|m| m.volume == 0.0) { m.area } else { m.volume }; let v: f64 = l.iter().map(much).sum(); Fact::Center(l.iter().fold(Vec3::ZERO, |p, m| p + m.center * (much(m) / v))) }
            "size" => Fact::Size(all()?.size()),
            "box" => Fact::Box(all()?),
            "solids" => Fact::Solids(of.len()),
            "valid" => Fact::Valid(of.iter().all(|s| Occt.check(&s.body).is_ok_and(|l| l.is_empty()))),
            _ => return None,
        })
    }

    // ---- lines ----
    fn assign(mut self, word: &str, e: &Expr) -> Say<Said> {
        let own = self.own(word);
        // `b=b.fillet(2,Z)` is the same as the call alone
        if self.body(word).is_some() {
            if let Ex::Index(l, i) = &e.kind && split_of(l).is_some_and(|b| matches!(&b.kind, Ex::Name(n) if &**n == word)) { let i = self.value(i)?; if i != 0.0 && i != 1.0 { return Err(say!("A split gives two parts, [0] and [1]")); } return self.halves(l, Some(i == 1.0)); }
            // `b=sew(b,...)` keeps its name too
            if let Ex::Call { name, args } = &e.kind && &**name == "sew" && args.iter().any(|a| matches!(&a.value.kind, Ex::Name(n) if &**n == word)) { return self.sewn(args); }
            let mut at = e;
            while let Ex::Method { recv, .. } = &at.kind { at = recv; }
            if !matches!(&at.kind, Ex::Name(n) if &**n == word) { return Err(say!("{word} is a body already. Give the new one another name.")); }
            return self.call(e);
        }
        if let Some(at) = self.part.named(&own) {
            let n = self.num(e)?;
            self.next.set_text(&at, &n.0)?;
            let v = num(self.next.values().get(&own).unwrap_or(0.0));
            return Ok(self.ready(say!("{own} is {v} now")));
        }
        if self.is_number(e) {
            sums::good_name(word)?;
            if self.script.calls.values().any(|c| c == word) || kern_script::vocabulary().iter().any(|w| w == word) { return Err(say!("{word} has a meaning already. Give the number another name.")); }
            let n = self.num(e)?;
            let v = num(self.v(&n));
            self.next.params.push(Param { id: word.into(), v: n, ..Param::default() });
            return Ok(self.ready(say!("New: {word} is {v}")));
        }
        self.name = (word != "b").then(|| word.replace('_', " "));
        // a copy of a body that is moved
        if let Ex::Method { recv, name, args } = &e.kind && let Some(of) = self.bodies(recv) && matches!(&**name, "at" | "rotate" | "scale") { return self.moved(of, name, args.as_deref().unwrap_or(&[]), Some(word)); }
        // a surface aside of another one
        if let Ex::Method { recv, name, args } = &e.kind && &**name == "offset" && (matches!(&recv.kind, Ex::Method { name, .. } if &**name == "surface") || self.bodies(recv).is_some_and(|l| self.solids(&l).iter().all(|b| b.body.sheet))) {
            let mut a = Args::new(args.as_deref().unwrap_or(&[]));
            let d = self.num(a.next("d").ok_or(say!("How far? For example s.offset(2)"))?)?;
            a.end("offset")?;
            let faces = match &recv.kind {
                Ex::Method { recv: r, name, args } if &**name == "surface" => {
                    if args.as_ref().is_some_and(|a| !a.is_empty()) { return Err(".surface() takes nothing".into()); }
                    match &r.kind { Ex::Method { recv, name, args } if &**name == "faces" => self.some_faces(recv, args.as_deref().unwrap_or(&[]))?, _ => return Err(say!("Only faces that are there already go aside here, such as b.faces(top).surface().offset(2)")) }
                }
                _ => self.some_faces(recv, &[])?,
            };
            self.make(Does::Sheet(Sheet { faces, d, ..Sheet::default() }));
            self.christen(word);
            return Ok(self.ready(say!("New surface, {word}")));
        }
        // surfaces out of faces or shapes, and surfaces sewn together
        match &e.kind {
            Ex::Method { recv, name, args } if &**name == "surface" && args.as_ref().is_none_or(|a| a.is_empty()) && let Ex::Method { recv, name, args } = &recv.kind && &**name == "faces" && self.bodies(recv).is_some() => {
                let faces = self.some_faces(recv, args.as_deref().unwrap_or(&[]))?;
                self.make(Does::Sheet(Sheet { faces, ..Sheet::default() }));
                self.christen(word);
                return Ok(self.ready(say!("New surface, {word}")));
            }
            Ex::Call { name, args } if &**name == "patch" => {
                let q = self.over(args, &[])?;
                self.make(Does::Patch(Patch { sew: false, ..q }));
                self.christen(word);
                return Ok(self.ready(say!("New surface, {word}")));
            }
            Ex::Call { name, args } if &**name == "blend" => {
                let does = self.between(args, false)?;
                self.make(does);
                self.christen(word);
                return Ok(self.ready(say!("New surface, {word}")));
            }
            Ex::Call { name, args } if &**name == "ruled" => {
                let q = self.strips(args, &[])?;
                self.make(Does::Ruled(Ruled { sew: false, ..q }));
                self.christen(word);
                return Ok(self.ready(say!("New surface, {word}")));
            }
            Ex::Call { name, args } if &**name == "sew" => return self.sewn(args),
            _ => {}
        }
        if self.bodies(e).is_some() { return Err(say!("{e} and {word} would be the same body. Move the copy: {word}={e}.at(50,0,0)", e = self.text(e))); }
        if let Some(f) = self.soft(e, Blend::New)? { let open = !shut(&f.cage.0); self.make(Does::Clay(f)); self.christen(word); return Ok(self.ready(say!("New {}, {word}", if open { "surface" } else { "body" }))); }
        let l = self.lump(e)?;
        self.set(l, Blend::New, &[])?;
        self.christen(word);
        Ok(self.ready(say!("New body, {word}")))
    }
    /// The new body gets the name of its variable as well, unless that is the usual one.
    fn christen(&mut self, word: &str) {
        if word == "b" { return; }
        let Some(id) = self.made.iter().copied().find(|id| self.next.step(*id).is_some_and(|s| !s.does.helps() && !matches!(s.does, Does::Sketch(_)))) else { return };
        let b = Name { step: id, piece: 0 };
        let look = app_doc::BodyLook { name: sentence(&word.replace('_', " "), None), ..self.next.look(b) };
        self.next.set_look(b, look);
    }

    fn change(mut self, word: &str, op: BinOp, e: &Expr) -> Say<Said> {
        let own = self.own(word);
        let Some(of) = self.body(word) else {
            let at = self.part.named(&own).ok_or_else(|| say!("Nothing is called {word}"))?;
            let (was, n) = (Num(self.part.text(&at).unwrap_or_default()), self.num(e)?);
            let k = |n: &Num| if plain(n).is_some_and(|v| v >= 0.0) || one_word(&n.0) { n.0.clone() } else { format!("({})", n.0) };
            let new = match (op, plain(&n)) {
                (BinOp::Add, Some(v)) => sums::shift(&was.0, v), (BinOp::Sub, Some(v)) => sums::shift(&was.0, -v),
                (BinOp::Add, _) => add(&was, &n).0, (BinOp::Sub, _) => add(&was, &neg(&n)).0,
                (BinOp::Mul, _) => match (plain(&was), plain(&n)) { (Some(a), Some(b)) => num(a * b), _ => format!("{}*{}", k(&was), k(&n)) },
                (BinOp::Div, _) => match (plain(&was), plain(&n)) { (Some(a), Some(b)) if b != 0.0 => num(a / b), _ => format!("{}/{}", k(&was), k(&n)) },
                _ => return Err(say!("{}= does not work on a number here", op.text())),
            };
            self.next.set_text(&at, &new)?;
            let v = num(self.next.values().get(&own).unwrap_or(0.0));
            return Ok(self.ready(say!("{own} is {v} now")));
        };
        let (how, done) = match op { BinOp::Add => (Blend::Join, say!("Added")), BinOp::Sub => (Blend::Cut, say!("Cut away")), BinOp::And => (Blend::Common, say!("Only the common part is left")), _ => return Err(say!("{}= does not work on a body. Use +=, -= or &=.", op.text())) };
        self.on = of.clone();
        if let Some(with) = self.bodies(e) {
            if with.iter().any(|b| of.contains(b)) { return Err(say!("These are the same body")); }
            self.on.extend(&with);
            self.make(Does::Combine(Combine { to: of, with, result: how, keep: false }));
            return Ok(self.ready(done));
        }
        // the part and its mirror image
        if let Ex::Method { recv, name, args } = &e.kind && &**name == "mirror" && let Some(b) = self.bodies(recv) {
            if b != of || how != Blend::Join { return Err(say!("This works as {word}+={word}.mirror(X)")); }
            let mut a = Args::new(args.as_deref().unwrap_or(&[]));
            let n = self.dir(a.next("normal").ok_or(say!("Which way? For example b.mirror(X)"))?)?;
            let at = a.next("at").map(|e| self.point(e)).transpose()?;
            a.end("mirror")?;
            let (k, _) = main(n).ok_or(say!("The mirror has to stand along X, Y or Z"))?;
            let about = self.plane(k, &at.map_or_else(zero, |p| p[k].clone())).0;
            self.make(Does::Mirror(Mirror { what: vec![], bodies: of, about, join: true }));
            return Ok(self.ready(say!("Mirrored and joined")));
        }
        if let Some(f) = self.soft(e, how.clone())? { self.make(Does::Clay(f)); return Ok(self.ready(done)); }
        let l = self.lump(e)?;
        self.set(l, how, &of)?;
        Ok(self.ready(done))
    }

    fn call(mut self, e: &Expr) -> Say<Said> {
        if let Some(f) = self.fact(e) { return Ok(Said::Fact(f)); }
        if let Ex::Method { recv, name, args } = &e.kind {
            let args = args.as_deref().unwrap_or(&[]);
            // `b.edges(top).fillet(2)`: what is chosen first, then what is done
            let (of, first): (Option<Vec<Name>>, Option<(&str, &[Arg])>) = match &recv.kind {
                Ex::Name(n) => (self.body(n), None),
                Ex::Method { recv, name, args } if matches!(&**name, "edges" | "faces") => (self.bodies(recv), Some((&**name, args.as_deref().unwrap_or(&[])))),
                _ => (None, None),
            };
            if let Some(of) = of {
                self.on = of.clone();
                let what = if first.map_or(&**name, |f| f.0) == "faces" { What::Faces } else { What::Edges };
                return match (&**name, first) {
                    ("edges" | "faces", None) => self.chosen(&of, what, args),
                    ("count", Some((_, l))) => match self.chosen(&of, what, l) { Ok(Said::Picks { on, .. }) => Ok(Said::Fact(Fact::Number(on.len() as f64))), Ok(s) => Ok(s), Err(_) => Ok(Said::Ask) },
                    ("fillet" | "chamfer", _) => self.blended(&of, &**name == "fillet", args, first.map(|f| f.1)),
                    ("shell" | "draft", _) => self.walls(&of, &**name == "shell", args, first.map(|f| f.1)),
                    ("remove" | "replace", _) => self.gone(&of, &**name == "replace", args, first.map(|f| f.1)),
                    ("score", _) => self.divided(&of, args, first.map(|f| f.1)),
                    ("offset", _) => self.moved_faces(&of, args, first.map(|f| f.1)),
                    ("hole", _) => self.hole(&of, args, first.map(|f| f.1)),
                    ("thicken", None) => self.thicker(of, args),
                    ("mesh" | "repair" | "reduce" | "smooth", None) => self.netted(of, name, args),
                    ("bend" | "twist" | "taper" | "stretch", None) => self.flexed(of, name, args),
                    ("match", None) => self.brought(of, args),
                    ("untrim", _) => self.whole(of, args, first.map(|f| f.1)),
                    ("extend", _) => self.further(of, args, first.map(|f| f.1)),
                    ("split", None) => Err(say!("Give both parts a name: low,high={}", self.text(e))),
                    ("surface", _) => Err(say!("Give it a name: s={}", self.text(e))),
                    ("at" | "rotate" | "scale", None) => self.moved(of, name, args, None),
                    ("mirror", None) => Err(say!("To keep both halves write {}+={}", self.text(recv), self.text(e))),
                    ("section" | "cut" | "union" | "intersect" | "around" | "on", _) => Err(match &**name { "cut" => say!("Write b-=… to cut something away"), "union" => say!("Write b+=… to add something"), "intersect" => say!("Write b&=… to keep the common part"), n => say!("A part has no step for .{n} yet") }),
                    _ => Ok(Said::Ask),
                };
            }
        }
        if let Ok(v) = self.value(e) { return Ok(Said::Fact(Fact::Number(v))); }
        if matches!(&e.kind, Ex::Call { name, .. } if &**name == "export") { return Err(say!("Files are written with Export, which shows what goes into them")); }
        if let Ex::Name(n) = &e.kind && self.body(n).is_none() { return Err(say!("Nothing is called {n}")); }
        // a shape that is neither added nor stored
        if self.lump(e).is_ok() { return Err(if self.script.holds.is_empty() { say!("Give it a name: b={}", self.text(e)) } else { say!("Add it or cut it away: b+={e} or b-={e}", e = self.text(e)) }); }
        Ok(Said::Ask)
    }

    /// Adds a step, with the name that was typed for it.
    fn make(&mut self, does: Does) -> u32 {
        let id = self.next.add(does);
        if let Some(n) = self.name.take().filter(|n| !n.trim().is_empty()) { let n = self.next.free_name(&sentence(n.trim(), None)); if let Some(s) = self.next.step_mut(id) { s.name = n; } }
        self.made.push(id);
        id
    }
    fn called(&mut self, a: &mut Args<'_>) -> Say<()> { if let Some(e) = a.take("name") { let Ex::Str(s) = &e.kind else { return Err(say!("name= takes a name in quotes")) }; self.name = Some(s.to_string()); } Ok(()) }
}

// ---- which edges, which faces ----
fn word(n: &str) -> Option<Sel<Ids>> {
    Some(match n {
        "top" => Sel::Side(2, true), "bottom" => Sel::Side(2, false), "right" => Sel::Side(0, true), "left" => Sel::Side(0, false), "back" => Sel::Side(1, true), "front" => Sel::Side(1, false),
        "all" | "edges" | "faces" => Sel::Word(Word::All), "line" => Sel::Word(Word::Line), "circle" => Sel::Word(Word::Circle), "curve" => Sel::Word(Word::Curve), "flat" => Sel::Word(Word::Flat), "round" => Sel::Word(Word::Round),
        "cone" => Sel::Word(Word::Cone), "sphere" => Sel::Word(Word::Sphere), "torus" => Sel::Word(Word::Torus), "convex" => Sel::Word(Word::Convex), "concave" => Sel::Word(Word::Concave), "smooth" => Sel::Word(Word::Smooth),
        "outer" => Sel::Word(Word::Outer), "inner" => Sel::Word(Word::Inner), "X" => Sel::Along(Vec3::X), "Y" => Sel::Along(Vec3::Y), "Z" => Sel::Along(Vec3::Z),
        _ => return None,
    })
}
/// Words of one kind stand for each other, and the kinds narrow, as in the language.
fn together(all: Vec<Sel<Ids>>) -> Sel<Ids> {
    let kind = |s: &Sel<Ids>| match s {
        Sel::Side(..) => 1, Sel::Along(_) | Sel::Facing(_) => 2, Sel::Word(Word::Convex | Word::Concave | Word::Smooth) => 3, Sel::Word(Word::Outer | Word::Inner) => 4,
        Sel::Word(Word::Line | Word::Circle | Word::Curve | Word::Flat | Word::Round | Word::Cone | Word::Sphere | Word::Torus) => 5, Sel::Feature(_) => 6, Sel::Near(_) => 7, _ => 0,
    };
    let mut groups: Vec<(u8, Vec<Sel<Ids>>)> = vec![];
    for s in all { let k = kind(&s); match groups.iter_mut().find(|g| k != 0 && g.0 == k) { Some(g) => g.1.push(s), None => groups.push((k, vec![s])) } }
    Sel::And(groups.into_iter().map(|(_, mut v)| if v.len() == 1 { v.swap_remove(0) } else { Sel::Or(v) }).collect())
}
/// A place that is named only by a step means the top of it.
fn upward(s: Sel<Ids>) -> Sel<Ids> { let bare = match &s { Sel::Feature(_) => true, Sel::And(v) => v.iter().all(|s| matches!(s, Sel::Feature(_))), _ => false }; if bare { Sel::And(vec![s, Sel::Side(2, true)]) } else { s } }

impl<'a> Reader<'a> {
    fn look(&self, of: &[Name]) -> Say<Look<'a>> {
        let of = self.solids(of);
        let (marks, passing) = marks(self.eng, self.part, &self.copied, &of);
        Ok(Look { topo: topo(&of).map_err(odd)?, of, marks, passing: passing.into() })
    }
    fn of_step(&self, l: &Look<'_>, id: u32, said: Told) -> Say<Sel<Ids>> { l.marks.get(&id).map(|m| Sel::Feature(Ids { of: m.clone().into(), passing: l.passing.clone() })).ok_or_else(|| say!("Nothing of {said} is left on this body")) }
    fn sel(&self, l: &Look<'_>, e: &Expr) -> Say<Sel<Ids>> {
        let all = |v: &[Expr]| v.iter().map(|e| self.sel(l, e)).collect::<Say<Vec<_>>>();
        Ok(match &e.kind {
            Ex::Str(s) => self.of_step(l, self.step(s).ok_or_else(|| self.no_name(s))?, Told::name(self.text(e).to_string()))?,
            Ex::Name(n) if &**n == "new" => { let id = self.part.steps.iter().zip(&self.built.steps).rev().find(|(_, d)| d.is == Is::Fine && l.marks.contains_key(&d.id)).ok_or(say!("There is no step yet"))?.1.id; self.of_step(l, id, say!("the last step"))? }
            Ex::Name(n) => match (word(n), self.script.calls.iter().find(|c| c.1.as_str() == &**n), self.body(n)) {
                (Some(s), ..) => s,
                (_, Some((id, _)), _) => self.of_step(l, *id, Told::name(n.to_string()))?,
                (_, _, Some(b)) => { let (m, _) = marks(self.eng, self.part, &self.copied, &self.solids(&b)); let mut m: Vec<u32> = m.into_values().flatten().collect(); m.sort_unstable(); m.dedup(); Sel::Feature(Ids { of: m.into(), passing: l.passing.clone() }) }
                _ => return Err(say!("{n} chooses nothing. Use top, bottom, left, right, front, back, X, Y, Z, circle, convex, or the name of a step in quotes.")),
            },
            Ex::And(v) => Sel::And(all(v)?),
            Ex::Or(v) => Sel::Or(all(v)?),
            Ex::Bin(BinOp::And, a, b) => Sel::And(vec![self.sel(l, a)?, self.sel(l, b)?]),
            Ex::Not(a) => Sel::Not(Box::new(self.sel(l, a)?)),
            Ex::Filter(n, v) => self.filter(n, v)?,
            Ex::Neg(_) => Sel::Along(self.dir(e)?),
            Ex::List(v) if v.len() == 3 && v.iter().all(|e| self.is_number(e)) => Sel::Along(self.dir(e)?),
            Ex::List(v) => Sel::Or(all(v)?),
            Ex::Call { name, args } => match (&**name, args.first()) {
                ("facing", Some(a)) => Sel::Facing(self.dir(&a.value)?),
                ("along", Some(a)) => Sel::Along(self.dir(&a.value)?),
                ("near", Some(a)) => {
                    let mut p = if self.is_number(&a.value) { args.iter().map(|a| self.value(&a.value)).collect::<Say<Vec<_>>>()? } else { self.row(&a.value)? };
                    if p.len() < 2 || p.len() > 3 { return Err(say!("near takes a place, such as near(10,0,5)")); }
                    p.resize(3, 0.0);
                    Sel::Near(Vec3::new(p[0], p[1], p[2]))
                }
                _ => return Err(say!("{} chooses nothing", self.text(e))),
            },
            _ => return Err(say!("{} chooses nothing", self.text(e))),
        })
    }
    fn no_name(&self, s: &str) -> Told {
        let l: Vec<String> = self.script.calls.values().map(|c| if c.starts_with('"') { c.clone() } else { format!("\"{c}\"") }).take(6).collect();
        if l.is_empty() { say!("No step is called {s}") } else { say!("No step is called {s}. There are {}.", l.join(", ")) }
    }
    fn filter(&self, n: &str, e: &Expr) -> Say<Sel<Ids>> {
        if n == "n" { let v = self.value(e)?; return if v >= 1.0 && v.fract() == 0.0 { Ok(Sel::Count(v as usize)) } else { Err(say!("n= is how many there should be")) }; }
        let (lo, hi) = match self.value(e) { Ok(v) => (v, v), Err(_) => match self.row(e)?[..] { [a, b] if a <= b => (a, b), _ => return Err(say!("{n}= takes a number, or two for a range such as {n}=[2,8]")) } };
        Ok(match n { "r" => Sel::R(lo, hi), "d" => Sel::R(lo / 2.0, hi / 2.0), "len" => Sel::Len(lo, hi), "area" => Sel::Area(lo, hi), "x" => Sel::Within(0, lo, hi), "y" => Sel::Within(1, lo, hi), "z" => Sel::Within(2, lo, hi), _ => return Err(say!("There is no {n}= here")) })
    }
    /// All that is said about what is meant, as one selection. `None` if nothing is.
    fn said(&self, l: &Look<'_>, a: &Args<'_>) -> Say<Option<Sel<Ids>>> {
        let mut all = a.rest.iter().map(|e| self.sel(l, e)).collect::<Say<Vec<_>>>()?;
        for (n, e) in &a.by { all.push(self.filter(n, e)?); }
        Ok((!all.is_empty()).then(|| together(all)))
    }
    fn fits(&self, l: &Look<'_>, s: &Sel<Ids>, what: What) -> Say<Vec<usize>> {
        if let Some((_, f)) = s.misuse(what) { return Err(if what == What::Faces { say!("That does not choose faces.") } else { say!("That does not choose edges.") }.then(told(f, None).sentence(), " ")); }
        pick(s, &l.topo, what).map_err(|e| told(&e.message.replace("{sel}", "this"), Some(&e.fix)))
    }
    /// Which body it is on, and its number there.
    fn there(l: &Look<'_>, what: What, i: usize) -> (usize, usize) { let at = |p: &(usize, usize)| if what == What::Faces { p.0 } else { p.1 }; let b = l.topo.parts.iter().rposition(|p| at(p) <= i).unwrap_or(0); (b, i - at(&l.topo.parts[b])) }
    fn face_of(l: &Look<'_>, i: usize) -> Option<Face> { let (b, k) = Self::there(l, What::Faces, i); l.of[b].faces.get(k).copied() }

    /// `b.edges(top)` alone in a line: what it is, and it is picked.
    fn chosen(&self, of: &[Name], what: What, args: &[Arg]) -> Say<Said> {
        let l = self.look(of)?;
        let s = self.said(&l, &Args::new(args))?.unwrap_or(Sel::Word(Word::All));
        let hit = self.fits(&l, &s, what)?;
        let on = hit.iter().filter_map(|i| if what == What::Faces { Self::face_of(&l, *i).map(Pick::Face) } else { let (b, k) = Self::there(&l, what, *i); pick_edge(l.of[b], k) }).collect();
        Ok(Said::Picks { on, say: if what == What::Faces { say!("{} face: {}|{} faces: {}", hit.len(), list(&l.topo, what, &hit)) } else { say!("{} edge: {}|{} edges: {}", hit.len(), list(&l.topo, what, &hit)) } })
    }

    /// The edges with a corner that are meant, as picks: a face stands for all around it.
    fn corners(l: &Look<'_>, hit: &[usize]) -> Vec<Pick> {
        let real: Vec<usize> = hit.iter().copied().filter(|i| l.topo.edges[*i].bend != Bend::Smooth && l.topo.edges[*i].faces[0] != l.topo.edges[*i].faces[1]).collect();
        let mut around: Vec<Vec<usize>> = vec![vec![]; l.topo.faces.len()];
        for (i, e) in l.topo.edges.iter().enumerate() { if e.bend != Bend::Smooth && e.faces[0] != e.faces[1] { for f in e.faces { around[f].push(i); } } }
        let mut faces: Vec<usize> = (0..around.len()).filter(|f| around[*f].len() > 1 && around[*f].iter().all(|e| real.contains(e))).collect();
        faces.sort_by_key(|f| std::cmp::Reverse(around[*f].len()));
        let (mut left, mut out) = (real, vec![]);
        for f in faces {
            if around[f].iter().filter(|e| left.contains(e)).count() < 2 { continue; }
            let Some(p) = Self::face_of(l, f) else { continue };
            left.retain(|e| !around[f].contains(e));
            out.push(Pick::Face(p));
        }
        out.extend(left.into_iter().filter_map(|i| { let (b, k) = Self::there(l, What::Edges, i); pick_edge(l.of[b], k) }));
        out
    }

    /// `to=4`, `to=[3,2]` at equal distances, or `to=[[0.3,3],[1,2]]` with places.
    fn vary(&self, e: &Expr, r: &Num, ease: Option<&Expr>) -> Say<Vary> {
        let how = say!("Write to=4, to=[2,3,4] for equal distances, or to=[[0.3,2],[1,4]] with places from 0 to 1");
        let soft = self.yes(ease)?;
        let Ex::List(l) = &e.kind else { return Ok(Vary { to: self.more(Some(e), how.clone())?, by: vec![], soft }) };
        let mut by: Vec<Width> = vec![];
        for (i, e) in l.iter().enumerate() {
            let (at, r) = match &e.kind {
                Ex::List(p) => { let [at, r] = &p[..] else { return Err(how) }; (self.percent(at)?, r) }
                _ => (exact((i + 1) as f64 * 100.0 / l.len() as f64), e),
            };
            by.push(Width { at, r: self.more(Some(r), how.clone())? });
        }
        let at: Vec<f64> = by.iter().map(|w| self.v(&w.at)).collect();
        if at.is_empty() || at[0] <= 0.0 || at.windows(2).any(|w| w[1] <= w[0]) || at[at.len() - 1] > 100.0 + 1e-9 { return Err(say!("The places in to go up from 0 to 1")); }
        // without a place at the end the last radius stays
        let to = by.last().map_or_else(|| r.clone(), |w| w.r.clone());
        if at[at.len() - 1] > 100.0 - 1e-9 { by.pop(); }
        Ok(Vary { to, by, soft })
    }
    /// A place from 0 to 1 as the part keeps it.
    fn percent(&self, e: &Expr) -> Say<Num> {
        let (v, n) = (self.value(e)? * 100.0, self.num(e)?);
        if sums::plain(&n.0) { return Ok(exact((v * 1e9).round() / 1e9)); }
        let fits = |t: &str| self.built.values.of(t).is_ok_and(|x| (x - v).abs() <= 1e-9 * v.abs().max(1.0));
        let short = n.0.trim_end().strip_suffix("100").and_then(|t| t.trim_end().strip_suffix('/')).map(str::trim).filter(|t| fits(t));
        Ok(Num(short.map_or_else(|| format!("({})*100", n.0), str::to_string)))
    }

    fn blended(mut self, of: &[Name], round: bool, args: &[Arg], first: Option<&[Arg]>) -> Say<Said> {
        let what = if round { "fillet" } else { "chamfer" };
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let size = if round { "r" } else { "d" };
        let own = a.rest.iter().position(|e| self.is_number(e)).map(|i| a.rest.remove(i));
        let r = match (own, a.take(size)) { (Some(_), Some(_)) => return Err(say!("The size is there twice. For edges of one size write: all and {size}=…")), (a, b) => self.more(a.or(b), say!("How big? For example b.{what}(1,top)"))? };
        let smooth = round && self.yes(a.take("smooth"))?;
        let (to, ease) = if round { (a.take("to"), a.take("ease")) } else { (None, None) };
        let vary = match to { Some(e) => Some(self.vary(e, &r, ease)?), None if ease.is_some() => return Err(say!("ease belongs to a radius that changes, such as b.fillet(1,Z,to=4,ease=True)")), None => None };
        if smooth && vary.is_some() { return Err(say!("A smooth fillet cannot change its size: leave out smooth or to")); }
        let ends = match a.take("chain") { Some(e) => !self.yes(Some(e))?, None => false };
        if ends && (smooth || vary.is_some()) { return Err(say!("chain=False works only for plain fillets of one size: leave out smooth and to")); }
        let (d2, on) = (a.take("d2").filter(|_| !round), a.take("on").filter(|_| !round));
        let l = self.look(of)?;
        let first = first.map(|f| self.said(&l, &Args::new(f))).transpose()?.flatten();
        let s = match (self.said(&l, &a)?, first) { (Some(a), Some(b)) => Sel::And(vec![b, a]), (a, b) => a.or(b).unwrap_or(Sel::Word(Word::All)) };
        let hit = self.fits(&l, &s, What::Edges)?;
        let at = Self::corners(&l, &hit);
        if at.is_empty() { return Err(say!("There is no corner here: the faces already meet smoothly")); }
        let n = hit.iter().filter(|i| l.topo.edges[**i].bend != Bend::Smooth).count();
        let say = if vary.is_some() { say!("{n} edge rounded with a changing radius|{n} edges rounded with a changing radius") } else if smooth { say!("{n} edge smoothly rounded|{n} edges smoothly rounded") } else if round { say!("{n} edge rounded|{n} edges rounded") } else { say!("{n} edge chamfered|{n} edges chamfered") };
        if round { self.make(Does::Round(Round { at, r, smooth, vary, ends })); return Ok(self.ready(say)); }
        let Some(d2) = d2 else { self.make(Does::Chamfer(Chamfer { at, r, ends, ..Default::default() })); return Ok(self.ready(say)) };
        // two sizes: it counts which side is which
        let other = self.more(Some(d2), Told::default())?;
        if (self.v(&other) - self.v(&r)).abs() < 1e-12 { self.make(Does::Chamfer(Chamfer { at, r, ends, ..Default::default() })); return Ok(self.ready(say)); }
        let on = on.ok_or(say!("With two sizes it has to be said where the first one is measured, such as on=top"))?;
        let s = self.sel(&l, on)?;
        let sides = self.fits(&l, &s, What::Faces)?;
        let (mut mine, mut turned) = (vec![], vec![]);
        for i in hit.iter().filter(|i| l.topo.edges[**i].bend != Bend::Smooth) {
            let f = l.topo.edges[*i].faces;
            let side = match (sides.contains(&f[0]), sides.contains(&f[1])) { (true, false) => f[0], (false, true) => f[1], _ => return Err(say!("Not every one of these edges has just one side on that face")) };
            let (b, k) = Self::there(&l, What::Edges, *i);
            let Some(p) = pick_edge(l.of[b], k) else { continue };
            // without a picked face the app measures the first size on the side whose name comes first
            let lead = if Self::face_of(&l, f[1]) < Self::face_of(&l, f[0]) { f[1] } else { f[0] };
            if side == lead { mine.push(p); } else { turned.push(p); }
        }
        if !mine.is_empty() { self.make(Does::Chamfer(Chamfer { at: mine, r: r.clone(), other: Some(other.clone()), ends, ..Default::default() })); }
        if !turned.is_empty() { self.make(Does::Chamfer(Chamfer { at: turned, r: other, other: Some(r), ends, ..Default::default() })); }
        Ok(self.ready(say))
    }

    fn walls(mut self, of: &[Name], shell: bool, args: &[Arg], first: Option<&[Arg]>) -> Say<Said> {
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let own = a.rest.iter().position(|e| self.is_number(e)).map(|i| a.rest.remove(i)).or(a.take(if shell { "t" } else { "deg" }));
        let (pull, at) = (a.take("pull").filter(|_| !shell), a.take("at").filter(|_| !shell));
        let l = self.look(of)?;
        let first = first.map(|f| self.said(&l, &Args::new(f))).transpose()?.flatten();
        let s = match (self.said(&l, &a)?, first) { (Some(a), Some(b)) => Some(Sel::And(vec![b, a])), (a, b) => a.or(b) };
        let faces = |hit: &[usize]| hit.iter().filter_map(|i| Self::face_of(&l, *i)).collect::<Vec<_>>();
        if shell {
            let t = self.more(own, say!("How thick? For example b.shell(2,top)"))?;
            let open = match &s { Some(s) => self.fits(&l, s, What::Faces)?, None => vec![] };
            if open.is_empty() && self.built.bodies.len() > 1 { return Err(say!("With several bodies one of its faces has to be open, such as b.shell(2,top)")); }
            self.make(Does::Shell(Shell { open: faces(&open), t }));
            return Ok(self.ready(match open.len() { 0 => say!("Hollow and closed"), n => say!("Hollow, open at {n} face|Hollow, open at {n} faces") }));
        }
        let deg = self.num(own.ok_or(say!("How many degrees? For example b.draft(3,left,right)"))?)?;
        let pull = pull.map_or(Ok(Vec3::Z), |e| self.dir(e))?;
        let (k, up) = main(pull).ok_or(say!("The walls can only be drawn along X, Y or Z"))?;
        let hit = match &s {
            Some(s) => self.fits(&l, s, What::Faces)?,
            None => (0..l.topo.faces.len()).filter(|i| match l.topo.faces[*i].kind { FaceKind::Flat { normal } => normal.dot(pull).abs() < 1e-9, FaceKind::Cylinder { axis, .. } => axis.cross(pull).norm() < 1e-9, _ => false }).collect(),
        };
        if hit.is_empty() { return Err(say!("No wall stands along this direction")); }
        let level = at.map(|e| self.point(e)).transpose()?.map_or_else(zero, |p| p[k].clone());
        let (from, way) = self.plane(k, &level);
        self.make(Does::Draft(Draft { faces: faces(&hit), from, angle: if way == up { deg } else { neg(&deg) } }));
        Ok(self.ready(say!("{} face tilted|{} faces tilted", hit.len())))
    }

    /// Moves faces along their normals. Without any named, all of them.
    fn moved_faces(mut self, of: &[Name], args: &[Arg], first: Option<&[Arg]>) -> Say<Said> {
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let own = a.rest.iter().position(|e| self.is_number(e)).map(|i| a.rest.remove(i)).or(a.take("d"));
        let d = self.num(own.ok_or(say!("How far? For example b.offset(2,top)"))?)?;
        let l = self.look(of)?;
        let first = first.map(|f| self.said(&l, &Args::new(f))).transpose()?.flatten();
        let s = match (self.said(&l, &a)?, first) { (Some(a), Some(b)) => Sel::And(vec![b, a]), (a, b) => a.or(b).unwrap_or(Sel::Word(Word::All)) };
        let hit = self.fits(&l, &s, What::Faces)?;
        let n = say!("{} face moved|{} faces moved", hit.len());
        self.make(Does::Push(Push { faces: hit.iter().filter_map(|i| Self::face_of(&l, *i)).collect(), d }));
        Ok(self.ready(n))
    }

    /// Divides faces: by a plane, a face, a surface, or a flat shape that becomes a sketch.
    fn divided(mut self, of: &[Name], args: &[Arg], first: Option<&[Arg]>) -> Say<Said> {
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let by = a.next("by").ok_or(say!("What divides them? For example b.score(circle(5),top) or b.score(Z,front,pos=5)"))?;
        let pos = a.take("pos").map(|e| self.num(e)).transpose()?;
        let l = self.look(of)?;
        let first = first.map(|f| self.said(&l, &Args::new(f))).transpose()?.flatten();
        let s = match (self.said(&l, &a)?, first) { (Some(a), Some(b)) => Sel::And(vec![b, a]), (a, b) => a.or(b).ok_or(say!("Which faces? For example b.score(circle(5),top)"))? };
        let hit = self.fits(&l, &s, What::Faces)?;
        let faces: Vec<Face> = hit.iter().filter_map(|i| Self::face_of(&l, *i)).collect();
        let n = say!("{} face divided|{} faces divided", hit.len());
        let mut q = Score { faces, ..Score::default() };
        if let Some(with) = self.bodies(by) {
            let [one] = with[..] else { return Err(say!("One surface can divide them, and these are several")) };
            q.with = Some(one);
        } else if let Ex::Method { recv, name, args } = &by.kind && &**name == "faces" {
            let [one] = self.some_faces(recv, args.as_deref().unwrap_or(&[]))?[..] else { return Err(say!("One face can divide them. For more make a surface of its own: s=….surface()")) };
            q.by = Some(On::Face(one));
        } else if let Ok(d) = self.dir(by) {
            let (k, up) = main(d).ok_or(say!("Draw this plane with Plane first, it leans"))?;
            let at = pos.unwrap_or_else(|| exact(0.0));
            q.by = Some(self.plane(k, &if up { at } else { neg(&at) }).0);
        } else {
            let (form, at, u, n) = self.flat(by)?;
            let l = Lump { form, h: zero(), both: false, u, n, at, more: None };
            let (k, _) = main(l.n).ok_or(say!("Draw this shape in a sketch first, it leans"))?;
            let list = self.outline(&l)?;
            let drawn = matches!(l.form, Form::Drawn(_));
            let c = if drawn { Vec3::new(self.v(&l.at[0]), self.v(&l.at[1]), self.v(&l.at[2])) } else { Vec3::ZERO };
            let base = if drawn { add(&exact(part_of(list[0].frame.origin(), k)), &l.at[k]) } else { l.at[k].clone() };
            let (on, up) = self.plane(k, &base);
            let paper = draw(&list, &flat(Vec3::ZERO, axis_of(k) * if up { 1.0 } else { -1.0 }), c)?;
            let name = self.name.take();
            self.name = name.as_ref().map(|n| ecad_say::plain!("{n} outline"));
            q.of = self.make(Does::Sketch(app_doc::steps::Sketch { on, draw: Drawing(paper), ..Default::default() }));
            self.name = name;
        }
        self.make(Does::Score(q));
        Ok(self.ready(n))
    }

    /// Takes faces away, or lets the surface of another face or a plane take their place.
    fn gone(mut self, of: &[Name], swap: bool, args: &[Arg], first: Option<&[Arg]>) -> Say<Said> {
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let what = if swap { Some(a.next("by").ok_or(say!("What takes their place? For example b.replace(c.faces(bottom),top)"))?) } else { None };
        let l = self.look(of)?;
        let first = first.map(|f| self.said(&l, &Args::new(f))).transpose()?.flatten();
        let s = match (self.said(&l, &a)?, first) { (Some(a), Some(b)) => Sel::And(vec![b, a]), (a, b) => a.or(b).ok_or(say!("Which faces? For example b.remove(round)"))? };
        let hit = self.fits(&l, &s, What::Faces)?;
        let faces: Vec<Face> = hit.iter().filter_map(|i| Self::face_of(&l, *i)).collect();
        let n = hit.len();
        let Some(what) = what else { self.make(Does::Erase(Erase { faces })); return Ok(self.ready(say!("{n} face deleted|{n} faces deleted"))) };
        let by = match &what.kind {
            Ex::Method { recv, name, args } if &**name == "faces" => {
                let other = self.bodies(recv).ok_or_else(|| say!("Nothing is called {}", self.text(recv)))?;
                let l = self.look(&other)?;
                let s = self.said(&l, &Args::new(args.as_deref().unwrap_or(&[])))?.unwrap_or(Sel::Word(Word::All));
                let hit = self.fits(&l, &s, What::Faces)?;
                let [one] = hit[..] else { return Err(say!("One face takes their place, and these are {}", hit.len())) };
                On::Face(Self::face_of(&l, one).ok_or(say!("That face is gone"))?)
            }
            _ => {
                let (form, at, _, n) = self.flat(what)?;
                let (k, _) = main(n).ok_or(say!("Draw this plane with Plane first, it leans"))?;
                let base = if let Form::Drawn(l) = &form { l.first().map_or(0.0, |p| part_of(p.frame.origin(), k)) } else { 0.0 };
                self.plane(k, &if base == 0.0 { at[k].clone() } else { add(&at[k], &exact(base)) }).0
            }
        };
        self.make(Does::Swap(Swap { faces, by: Some(by) }));
        Ok(self.ready(say!("{n} face replaced|{n} faces replaced")))
    }

    /// The faces of a body that these words choose.
    fn some_faces(&self, of: &Expr, args: &[Arg]) -> Say<Vec<Face>> {
        let of = self.bodies(of).ok_or_else(|| say!("Nothing is called {}", self.text(of)))?;
        let l = self.look(&of)?;
        let s = self.said(&l, &Args::new(args))?.unwrap_or(Sel::Word(Word::All));
        Ok(self.fits(&l, &s, What::Faces)?.iter().filter_map(|i| Self::face_of(&l, *i)).collect())
    }

    /// `b=sew(a,b)`, or `b=sew(b,patch(...))` in one step.
    fn sewn(mut self, args: &[Arg]) -> Say<Said> {
        self.name = None;
        let mut a = Args::new(args);
        if let Some(i) = a.rest.iter().position(|e| matches!(&e.kind, Ex::Call { name, .. } if matches!(&**name, "patch" | "ruled" | "blend"))) {
            let Ex::Call { name, args } = &a.rest.remove(i).kind else { return Err(say!("What should be sewn?")) };
            let mut others = vec![];
            for e in std::mem::take(&mut a.rest) { others.extend(self.bodies(e).ok_or_else(|| say!("Nothing is called {}", self.text(e)))?); }
            a.end("sew")?;
            let (does, said) = match &**name {
                "patch" => (Does::Patch(self.over(args, &others)?), say!("Patched")),
                "blend" => (self.between(args, true)?, say!("A surface joins them")),
                _ => (Does::Ruled(self.strips(args, &others)?), say!("A strip stands on it")),
            };
            self.on = others;
            self.make(does);
            return Ok(self.ready(said));
        }
        let gap = a.take("gap").map(|e| self.more(Some(e), Told::default())).transpose()?;
        let mut bodies = vec![];
        for e in &a.rest { for b in self.bodies(e).ok_or_else(|| say!("Nothing is called {}", self.text(e)))? { if !bodies.contains(&b) { bodies.push(b); } } }
        a.rest.clear();
        a.end("sew")?;
        self.on = bodies.clone();
        self.make(Does::Sew(Sew { bodies, gap: gap.unwrap_or(Sew::default().gap) }));
        Ok(self.ready(say!("Sewn together")))
    }

    /// Edges, or a whole surface for all of its open ones. `around` are the bodies they are on.
    fn rims(&self, e: &Expr, say: Told, edges: &mut Vec<app_doc::Edge>, bodies: &mut Vec<Name>, around: &mut Vec<Name>) -> Say<()> {
        if let Ex::Method { recv, name, args } = &e.kind && &**name == "edges" {
            let of = self.bodies(recv).ok_or_else(|| say!("Nothing is called {}", self.text(recv)))?;
            let l = self.look(&of)?;
            let s = self.said(&l, &Args::new(args.as_deref().unwrap_or(&[])))?.unwrap_or(Sel::Word(Word::All));
            for i in self.fits(&l, &s, What::Edges)? {
                let (b, k) = Self::there(&l, What::Edges, i);
                if let Some(Pick::Edge(e)) = pick_edge(l.of[b], k) { edges.push(e); if !around.contains(&l.of[b].id) { around.push(l.of[b].id); } }
            }
        } else {
            for b in self.bodies(e).ok_or(say)? { if !bodies.contains(&b) { bodies.push(b); } if !around.contains(&b) { around.push(b); } }
        }
        Ok(())
    }

    /// What `ruled(...)` makes. `others` are the surfaces it is sewn to: those that it stands on, and no more.
    fn strips(&mut self, args: &[Arg], others: &[Name]) -> Say<Ruled> {
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let mut q = Ruled::default();
        let mut around = vec![];
        let of = a.next("edges").ok_or(say!("On which edges? For example ruled(b.edges(top),10)"))?;
        self.rims(of, say!("It takes edges or a whole surface, such as ruled(b.edges(top),10)"), &mut q.edges, &mut q.bodies, &mut around)?;
        q.d = self.num(a.next("d").ok_or(say!("How long? For example ruled(b.edges(top),10)"))?)?;
        if let Some(e) = a.next("angle") { q.angle = self.num(e)?; }
        if let Some(e) = a.next("along") {
            let (k, up) = main(self.dir(e)?).ok_or(say!("It goes along X, Y or Z here. Any other direction is picked in the window, from an edge or a face"))?;
            (q.dir, q.flip) = (Some([Axis::X, Axis::Y, Axis::Z][k].clone()), !up);
        }
        q.other = self.yes(a.next("other"))?;
        a.end("ruled")?;
        if !others.is_empty() && (around.iter().any(|b| !others.contains(b)) || others.iter().any(|b| !around.contains(b))) { return Err(say!("It is sewn to the surface it stands on. Make it first, p=ruled(...), and sew the rest afterwards")); }
        Ok(q)
    }

    /// What `patch(...)` fills. `others` are the surfaces it is sewn to: those around it, and no more.
    fn over(&mut self, args: &[Arg], others: &[Name]) -> Say<Patch> {
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let mut q = Patch { smooth: self.yes(a.take("smooth"))?, ..Patch::default() };
        if a.take("through").is_some() { return Err(DRAWN.into()); }
        let (joins, each) = a.take("join").map(|e| self.joints(e)).transpose()?.unwrap_or_default();
        if each && joins.len() != a.rest.len() { return Err(say!("join takes one word for all, or one for each of the {} lines", a.rest.len())); }
        if let Some(e) = a.take("bulge") { let n = self.num(e)?; q.bulge = times(&n, 100.0); }
        let mut around: Vec<Name> = vec![];
        let mut runs = vec![];
        for e in std::mem::take(&mut a.rest) {
            let from = q.edges.len();
            self.rims(e, say!("A patch takes open edges or a whole surface here, such as patch(b.edges(top))"), &mut q.edges, &mut q.bodies, &mut around)?;
            if each && from == q.edges.len() { return Err(say!("With a join for each line, name the edges, such as b.edges(top)")); }
            runs.push(from..q.edges.len());
        }
        if let Some(usual) = joins.first() {
            // what most of the edges do is said once
            let many = |j: &Joint| runs.iter().zip(&joins).filter(|r| r.1 == j).map(|r| r.0.len()).sum::<usize>();
            let usual = if each { joins.iter().rev().max_by_key(|j| many(j)).unwrap_or(usual).clone() } else { usual.clone() };
            (q.smooth, q.bend) = (usual != Joint::Touch, usual == Joint::Bend);
            if each { for (r, j) in runs.into_iter().zip(joins) { if j != usual { q.odd.extend(q.edges[r].iter().map(|e| (*e, j.clone()))); } } }
        }
        a.end("patch")?;
        if q.edges.is_empty() && q.bodies.is_empty() { return Err(say!("What should it fill? For example patch(b.edges(top))")); }
        if !others.is_empty() && (around.iter().any(|b| !others.contains(b)) || others.iter().any(|b| !around.contains(b))) { return Err(say!("A patch is sewn to the surfaces around it. Make the patch first, p=patch(...), and sew the rest afterwards")); }
        Ok(q)
    }

    /// `"touch"`, `"tangent"` or `"curvature"`, once or in a list. Also whether it was a list.
    fn joints(&self, e: &Expr) -> Say<(Vec<Joint>, bool)> {
        let one = |e: &Expr| match &e.kind {
            Ex::Str(s) if &**s == "touch" => Ok(Joint::Touch),
            Ex::Str(s) if &**s == "tangent" => Ok(Joint::Flow),
            Ex::Str(s) if &**s == "curvature" => Ok(Joint::Bend),
            _ => Err(say!("join is \"touch\", \"tangent\" or \"curvature\"")),
        };
        Ok(match &e.kind { Ex::List(l) => (l.iter().map(one).collect::<Say<_>>()?, true), _ => (vec![one(e)?], false) })
    }

    /// One line of a surface: edges of a body.
    fn rail(&self, e: &Expr, how: Joint) -> Say<Rail> {
        if matches!(&e.kind, Ex::Call { name, .. } if matches!(&**name, "path" | "spline" | "helix")) { return Err(DRAWN.into()); }
        let (mut edges, mut bodies) = (vec![], vec![]);
        self.rims(e, say!("Each line is edges here, such as a.edges(top)"), &mut edges, &mut bodies, &mut vec![])?;
        if !bodies.is_empty() || edges.is_empty() { return Err(say!("Which edges of it? For example {}.edges(top)", self.text(e))); }
        Ok(Rail { edges, how, ..Rail::default() })
    }

    /// What `blend(...)` makes: a surface between two lines, or through more of them.
    fn between(&mut self, args: &[Arg], sew: bool) -> Say<Does> {
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let along = a.take("along").map(|e| match &e.kind { Ex::List(l) => l.iter().map(|e| self.rail(e, Joint::Touch)).collect::<Say<Vec<_>>>(), _ => Ok(vec![self.rail(e, Joint::Touch)?]) }).transpose()?.unwrap_or_default();
        let (join, strength) = (a.take("join"), a.take("strength"));
        let across = std::mem::take(&mut a.rest).into_iter().map(|e| self.rail(e, Joint::Bend)).collect::<Say<Vec<_>>>()?;
        a.end("blend")?;
        if across.len() < 2 { return Err(say!("From where to where? For example blend(a.edges(top),b.edges(bottom))")); }
        let (mut across, mut along) = (across, along);
        // the first and the last of both, as many as are said
        fn put(across: &mut [Rail], along: &mut [Rail], k: usize, f: impl FnOnce(&mut Rail)) { let l = if k < 2 { across } else { along }; if let Some(r) = if k % 2 == 0 { l.first_mut() } else { l.last_mut() } { f(r); } }
        if let Some(e) = join {
            let (l, each) = self.joints(e)?;
            if each && !(l.len() == 2 || l.len() == 4 && !along.is_empty()) { return Err(say!("join takes one word, or two for the first and the last line, or four with along")); }
            for k in 0..if each { l.len() } else { 2 } { let j = l[if each { k } else { 0 }].clone(); put(&mut across, &mut along, k, |r| r.how = j); }
        }
        if let Some(e) = strength {
            let l: Vec<Num> = match &e.kind { Ex::List(l) => l.iter().map(|e| self.num(e)).collect::<Say<_>>()?, _ => { let n = self.num(e)?; vec![n.clone(), n] } };
            if !(l.len() == 2 || l.len() == 4 && !along.is_empty()) { return Err(say!("strength takes one number, or two for the first and the last line, or four with along")); }
            for (k, n) in l.iter().enumerate() { let n = times(n, 100.0); put(&mut across, &mut along, k, |r| r.pull = n); }
        }
        if across.len() > 2 { return Ok(Does::Net(Net { a: across, b: along, sew })); }
        let b = across.pop().unwrap_or_default();
        Ok(Does::Span(app_doc::steps::Span { a: across.pop().unwrap_or_default(), b, along, sew }))
    }

    /// Open edges of one surface, all of them if nothing is said.
    fn open_ones(&self, of: &[Name], a: &Args<'_>, first: Option<&[Arg]>) -> Say<Vec<app_doc::Edge>> {
        let l = self.look(of)?;
        let first = first.map(|f| self.said(&l, &Args::new(f))).transpose()?.flatten();
        let s = match (self.said(&l, a)?, first) { (Some(a), Some(b)) => Some(Sel::And(vec![b, a])), (a, b) => a.or(b) };
        let Some(s) = s else { return Ok(vec![]) };
        Ok(self.fits(&l, &s, What::Edges)?.iter().filter_map(|i| { let (b, k) = Self::there(&l, What::Edges, *i); pick_edge(l.of[b], k) }).filter_map(|p| if let Pick::Edge(e) = p { Some(e) } else { None }).collect())
    }

    /// `s.match(a.edges(top),bottom)`: an edge moves onto another one.
    fn brought(mut self, of: Vec<Name>, args: &[Arg]) -> Say<Said> {
        const HOW: &str = word!("Onto which edge? For example s.match(a.edges(top),bottom)");
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let how = match a.take("join") { Some(e) => match self.joints(e)? { (l, false) => l[0].clone(), _ => return Err(say!("One edge takes one join")) }, None => Joint::Bend };
        let (reach, pull) = (a.take("reach").map(|e| self.num(e)).transpose()?, a.take("strength").map(|e| self.num(e)).transpose()?);
        if a.rest.is_empty() { return Err(HOW.into()); }
        let to = a.rest.remove(0);
        let mut q = Match { to: self.rail(to, how)?, ..Match::default() };
        if let Some(n) = reach { q.reach = times(&n, 100.0); }
        if let Some(n) = pull { q.to.pull = times(&n, 100.0); }
        q.edges = self.open_ones(&of, &a, None)?;
        if q.edges.is_empty() { return Err(say!("Which edge moves? For example s.match(a.edges(top),bottom)")); }
        self.make(Does::Match(q));
        Ok(self.ready(say!("The edge lies on the other one")))
    }

    /// `s.untrim()`, or only at the edges that are said.
    fn whole(mut self, of: Vec<Name>, args: &[Arg], first: Option<&[Arg]>) -> Say<Said> {
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let edges = self.open_ones(&of, &a, first)?;
        let bodies = if edges.is_empty() { of } else { vec![] };
        self.make(Does::Untrim(Untrim { edges, bodies }));
        Ok(self.ready(say!("It is whole again")))
    }

    /// Lets surfaces go on beyond open edges.
    fn further(mut self, of: Vec<Name>, args: &[Arg], first: Option<&[Arg]>) -> Say<Said> {
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let d = match a.take("d") { Some(e) => e, None => { let i = a.rest.iter().position(|e| self.is_number(e)).ok_or(say!("How far? For example s.extend(5)"))?; a.rest.remove(i) } };
        let d = self.num(d)?;
        let l = self.look(&of)?;
        let first = first.map(|f| self.said(&l, &Args::new(f))).transpose()?.flatten();
        let s = match (self.said(&l, &a)?, first) { (Some(a), Some(b)) => Some(Sel::And(vec![b, a])), (a, b) => a.or(b) };
        let Some(s) = s else { self.make(Does::Extend(Extend { bodies: of, d, ..Extend::default() })); return Ok(self.ready(say!("It goes on beyond all its open edges"))) };
        let hit = self.fits(&l, &s, What::Edges)?;
        let edges: Vec<app_doc::Edge> = hit.iter().filter_map(|i| { let (b, k) = Self::there(&l, What::Edges, *i); pick_edge(l.of[b], k) }).filter_map(|p| if let Pick::Edge(e) = p { Some(e) } else { None }).collect();
        let n = edges.len();
        self.make(Does::Extend(Extend { edges, d, ..Extend::default() }));
        Ok(self.ready(say!("It goes on beyond {n} edge|It goes on beyond {n} edges")))
    }

    /// `low,high=b.split(Z,5)` or `b.split(s)` with a surface, or only one of both parts.
    fn halves(mut self, e: &Expr, front: Option<bool>) -> Say<Said> {
        let Ex::Method { recv, args, .. } = &e.kind else { return Ok(Said::Ask) };
        let bodies = self.bodies(recv).ok_or_else(|| say!("Nothing is called {}", self.text(recv)))?;
        let mut a = Args::new(args.as_deref().unwrap_or(&[]));
        self.called(&mut a)?;
        let by = a.next("normal").ok_or(say!("With what? For example low,high=b.split(Z,5) or b.split(s) with a surface s"))?;
        let mut q = Split { bodies: bodies.clone(), one: front.is_some(), flip: front == Some(false), ..Split::default() };
        if let Some(with) = self.bodies(by) {
            let [one] = with[..] else { return Err(say!("One surface can split, and these are several")) };
            q.with = Some(one);
        } else if let Ex::Method { recv, name, args } = &by.kind && &**name == "faces" {
            let [one] = self.some_faces(recv, args.as_deref().unwrap_or(&[]))?[..] else { return Err(say!("One face can split. For more of them make a surface of its own: s=….surface()")) };
            q.by = On::Face(one);
        } else {
            let n = self.dir(by)?;
            let at = a.next("pos").map(|e| self.num(e)).transpose()?.unwrap_or_else(|| exact(0.0));
            let (k, up) = main(n).ok_or(say!("Draw this plane with Plane first, it leans"))?;
            let (on, looks) = self.plane(k, &if up { at } else { neg(&at) });
            q.by = on;
            q.flip ^= q.one && looks != up;
        }
        a.end("split")?;
        self.on = bodies;
        self.make(Does::Split(q));
        Ok(self.ready(if front.is_some() { say!("One part is left") } else { say!("Split in two") }))
    }

    /// Bends, twists, tapers or stretches bodies.
    fn flexed(mut self, of: Vec<Name>, what: &str, args: &[Arg]) -> Say<Said> {
        use app_doc::steps::{Flex, Flexing, Keeps, Stays};
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let mut q = Flex { bodies: of.clone(), ..Flex::default() };
        // the numbers that come first
        let mut by = None;
        match what {
            "bend" | "twist" => { q.how = if what == "bend" { Flexing::Bend } else { Flexing::Twist }; q.turn = self.num(a.next("deg").ok_or(say!("How far? For example b.bend(90)"))?)?; }
            "taper" => {
                q.how = Flexing::Taper;
                let k = a.next("k").ok_or(say!("How wide is its end? For example b.taper(0.5)"))?;
                if self.is_number(k) { q.size = times(&self.more(Some(k), Told::default())?, 100.0); } else {
                    let Ex::List(l) = &k.kind else { return Err(say!("One size or two, for example b.taper(0.5) or b.taper([0.5,1])")) };
                    let [x, y] = &l[..] else { return Err(say!("One size or two, for example b.taper(0.5) or b.taper([0.5,1])")) };
                    (q.size, q.one) = (times(&self.more(Some(x), Told::default())?, 100.0), true);
                    if (self.value(y)? - 1.0).abs() > 1e-9 { return Err(say!("Here a taper is the same all around, or in one direction only, as b.taper([0.5,1]) is")); }
                }
            }
            _ => { q.how = Flexing::Stretch; by = Some(self.more(Some(a.next("k").ok_or(say!("How many times as long? For example b.stretch(1.5)"))?), Told::default())?); }
        }
        let d = a.next("axis").map_or(Ok(Vec3::Z), |e| self.dir(e))?;
        let (k, up) = main(d).ok_or(say!("It goes along X, Y or Z"))?;
        if !up && what == "taper" { return Err(say!("Write axis={} and the size at the other end", ["X", "Y", "Z"][k])); }
        q.axis = [Axis::X, Axis::Y, Axis::Z][k].clone();
        // the frame that the step works in
        let z = axis_of(k);
        let f = Frame::new(Vec3::ZERO, z, if k == 0 { Vec3::Z } else { Vec3::X }).ok_or(say!("There is no direction to go along"))?;
        if let Some(e) = a.next("to") {
            let t = f.dir_to_local(self.dir(e)?);
            if t.x.hypot(t.y) < 1e-6 { return Err(say!("to= has to lead away from the axis, for example b.bend(90,to=X)")); }
            q.side = exact((t.y.atan2(t.x).to_degrees() * 1e9).round() / 1e9 + 0.0);
        }
        let side = self.v(&q.side).to_radians();
        let f = Frame::new(Vec3::ZERO, z, f.x() * side.cos() + f.y() * side.sin()).ok_or(say!("There is no direction to go along"))?;
        let all: Vec<kern_occt::Body> = self.solids(&of).iter().map(|s| s.body.clone()).collect();
        let b = kern_script::kernel::reach(&Occt, &kern_script::kernel::Ctx::new(0, Default::default()), &all, &f).map_err(odd)?;
        let (mut lo, mut hi) = (b.min.z, b.max.z);
        if let Some(e) = a.next("span") {
            let Ex::List(l) = &e.kind else { return Err(say!("Where are the two planes? For example span=[20,60]")) };
            let [x, y] = &l[..] else { return Err(say!("Where are the two planes? For example span=[20,60]")) };
            let (x, y) = (self.num(x)?, self.num(y)?);
            let (x, y) = if up { (x, y) } else { (neg(&y), neg(&x)) };
            (lo, hi) = (self.v(&x), self.v(&y));
            if hi - lo < 1e-3 { return Err(say!("The lower plane comes first, for example span=[20,60]")); }
            let tidy = |n: Num| if plain(&n).is_some_and(|v| v.abs() < 1e-9) { zero() } else { n };
            q.from = tidy(add(&x, &exact(-b.min.z)));
            q.upto = tidy(add(&exact(b.max.z), &neg(&y)));
        }
        if let Some(by) = by { q.more = match plain(&by) { Some(v) => exact((v - 1.0) * (hi - lo)), None => times(&add(&by, &exact(-1.0)), hi - lo) }; }
        if let Some(e) = a.next("at") {
            let p = self.point(e)?;
            let p = f.to_local(Vec3::new(self.v(&p[0]), self.v(&p[1]), self.v(&p[2])));
            let c = b.center();
            let near = |x: f64| (p.x - x).abs() < 1e-6;
            let (inner, outer) = if self.v(&q.turn) < 0.0 { (b.min.x, b.max.x) } else { (b.max.x, b.min.x) };
            // across the bend it does not matter where the line is
            let beside = what != "bend" && (p.y - c.y).abs() > 1e-6;
            q.keeps = if beside { return Err(say!("Here it goes around the middle of the body, without at=")) } else if near(c.x) { Keeps::Middle } else if what == "bend" && near(inner) { Keeps::Inner } else if what == "bend" && near(outer) { Keeps::Outer } else {
                return Err(if what == "bend" { say!("Here the middle, the inside or the outside of the body keeps its length, not a line between them") } else { say!("Here it goes around the middle of the body, without at=") });
            };
        }
        if let Some(e) = a.next("hold") {
            let Ex::Str(h) = &e.kind else { return Err(say!("hold is \"start\", \"middle\" or \"end\"")) };
            q.stays = match (&**h, up) { ("middle", _) => Stays::Middle, ("start", true) | ("end", false) => Stays::Start, ("end", true) | ("start", false) => Stays::End, _ => return Err(say!("hold is \"start\", \"middle\" or \"end\"")) };
        } else if !up { q.stays = Stays::End; }
        a.end(what)?;
        self.make(Does::Flex(q));
        Ok(self.ready(match what { "bend" => say!("It is bent"), "twist" => say!("It is twisted"), "taper" => say!("It is tapered"), _ => say!("It has another length") }))
    }

    /// Work on triangles.
    fn netted(mut self, of: Vec<Name>, what: &str, args: &[Arg]) -> Say<Said> {
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let mut q = Meshed { bodies: of, ..Meshed::default() };
        let mut some = |s: &mut Self, k: &str, first: bool| if first { a.next(k) } else { a.take(k) }.map(|e| s.num(e)).transpose();
        match what {
            "mesh" => { q.act = Netting::Make; if let Some(d) = some(&mut self, "off", true)? { q.off = d; } }
            "repair" => { q.act = Netting::Mend; q.holes = some(&mut self, "holes", true)?; q.crumbs = self.yes(a.take("loose"))?; }
            "reduce" => {
                q.act = Netting::Fewer;
                let (n, d) = (some(&mut self, "n", true)?, some(&mut self, "off", false)?);
                match (n, d) { (Some(n), None) => q.n = n, (None, Some(d)) => (q.count, q.off) = (false, d), _ => return Err(say!("How many triangles, or how far off? For example b.reduce(5000) or b.reduce(off=0.1)")) }
            }
            _ => { q.act = Netting::Calm; if let Some(d) = some(&mut self, "much", true)? { q.much = times(&d, 100.0); } if let Some(d) = some(&mut self, "keep", false)? { q.keep = d; } q.most = some(&mut self, "most", false)?; }
        }
        a.end(what)?;
        let say = match q.act { Netting::Make => say!("It is a mesh now"), Netting::Mend => say!("The mesh is repaired"), Netting::Fewer => say!("The mesh has fewer triangles"), _ => say!("The mesh is smoother") };
        self.make(Does::Meshed(q));
        Ok(self.ready(say))
    }

    /// Gives surfaces a thickness.
    fn thicker(mut self, of: Vec<Name>, args: &[Arg]) -> Say<Said> {
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let both = self.yes(a.take("center"))?;
        let t = self.num(a.next("t").ok_or(say!("How thick? For example s.thicken(2)"))?)?;
        a.end("thicken")?;
        let back = self.v(&t) < 0.0;
        let stands = if both { Stands::Middle } else if back { Stands::In } else { Stands::Out };
        self.make(Does::Thicken(Thicken { bodies: of, t: if back { neg(&t) } else { t }, stands, ..Thicken::default() }));
        Ok(self.ready(say!("It is solid now")))
    }

    /// Moves bodies, or with a name for it a copy of them.
    fn moved(mut self, of: Vec<Name>, what: &str, args: &[Arg], word: Option<&str>) -> Say<Said> {
        let copy = word.is_some();
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let mut m = Move { bodies: of.clone(), copy, ..Move::default() };
        if what == "at" {
            let p = self.offset(&mut a)?;
            [m.x, m.y, m.z] = p;
        } else if what == "scale" {
            let k = a.next("k").ok_or(say!("How large? For example b.scale(2) or b.scale([1,1,2])"))?;
            let k = if self.is_number(k) { let k = self.more(Some(k), Told::default())?; m.size = times(&k, 100.0); [k.clone(), k.clone(), k] } else {
                let k = self.point(k)?;
                if k.iter().any(|k| self.v(k) <= 1e-9) { return Err(say!("Every factor has to be more than zero")); }
                m.each = true;
                [m.sx, m.sy, m.sz] = [&k[0], &k[1], &k[2]].map(|k| times(k, 100.0));
                k
            };
            let at = a.next("at").map(|e| self.point(e)).transpose()?.map_or([0.0; 3], |p| [0, 1, 2].map(|i| self.v(&p[i])));
            a.end("scale")?;
            // a body grows away from its middle, so it is moved to where that is meant to be
            let c = middle(self.solids(&of).iter().map(|s| &s.body)).map_err(odd)?;
            let by = [c.x, c.y, c.z].iter().zip(at).zip(&k).map(|((c, at), k)| (at - c) * (1.0 - self.v(k))).map(|v| exact(if v.abs() < 1e-10 { 0.0 } else { v })).collect::<Vec<_>>();
            [m.x, m.y, m.z] = [by[0].clone(), by[1].clone(), by[2].clone()];
        } else {
            let d = self.dir(a.next("axis").ok_or(say!("Around what? For example b.rotate(Z,90)"))?)?;
            let (k, up) = main(d).ok_or(say!("It turns around X, Y or Z"))?;
            let turn = self.num(a.next("deg").ok_or(say!("How far? For example b.rotate(Z,90)"))?)?;
            let turn = if up { turn } else { neg(&turn) };
            let at = a.next("at").map(|e| self.point(e)).transpose()?.map_or(Vec3::ZERO, |p| Vec3::new(self.v(&p[0]), self.v(&p[1]), self.v(&p[2])));
            a.end("rotate")?;
            // a body turns around its middle, so it is moved back to where the turn is meant to be
            let l = self.solids(&of);
            let all = l.iter().map(|s| Occt.bounds(&s.body)).collect::<KResult<Vec<_>>>().map_err(odd)?.into_iter().fold(Aabb3::EMPTY, |a, b| a.union(b));
            let c = all.center();
            let t = Transform::rotation(at, axis_of(k), self.v(&turn).to_radians()).ok_or(say!("There is no axis to turn around"))?;
            let by = t.point(c) - c;
            m.axis = [Axis::X, Axis::Y, Axis::Z][k].clone();
            m.turn = turn;
            let tidy = |v: f64| exact(if v.abs() < 1e-10 { 0.0 } else { v });
            [m.x, m.y, m.z] = [tidy(by.x), tidy(by.y), tidy(by.z)];
        }
        self.make(Does::Move(m));
        if let Some(w) = word { self.christen(w); }
        Ok(self.ready(word.map_or(say!("Moved"), |w| say!("New body, {w}"))))
    }
}

// ---- shapes that are added or cut away ----
impl Reader<'_> {
    /// A point with sums in it; what is missing is zero.
    fn point(&self, e: &Expr) -> Say<[Num; 3]> {
        let l: Vec<Num> = match &e.kind { Ex::List(l) => l.iter().map(|e| self.num(e)).collect::<Say<_>>()?, _ => self.row(e)?.into_iter().map(exact).collect() };
        if l.len() < 2 || l.len() > 3 { return Err(say!("{} is not a point. A point is [x,y] or [x,y,z].", self.text(e))); }
        let mut l = l.into_iter();
        Ok(std::array::from_fn(|_| l.next().unwrap_or_else(zero)))
    }
    /// How far `.at(..)` moves something.
    fn offset(&self, a: &mut Args<'_>) -> Say<[Num; 3]> {
        let mut p = [zero(), zero(), zero()];
        if a.rest.first().is_some_and(|e| !self.is_number(e)) { let e = a.rest.remove(0); p = self.point(e)?; } else { for (i, e) in std::mem::take(&mut a.rest).into_iter().enumerate() { *p.get_mut(i).ok_or(say!("at takes three numbers at most"))? = self.num(e)?; } }
        for (i, n) in ["x", "y", "z"].into_iter().enumerate() { if let Some(e) = a.take(n) { p[i] = add(&p[i], &self.num(e)?); } }
        a.end("at")?;
        Ok(p)
    }
    /// Any list of points, worked out by the language itself.
    fn points(&self, e: &Expr) -> Say<Vec<Vec3>> {
        let l = shapes(&self.before(), &ecad_say::plain!("[circle(1).at(p_) for p_ in ({})]", self.text(e)))?;
        Ok(l.iter().filter_map(|p| match p.outer[..] { [Seg2::Circle { center, .. }] => Some(p.frame.to_world(Vec3::new(center.x, center.y, 0.0))), _ => None }).collect())
    }

    fn lump(&mut self, e: &Expr) -> Say<Lump> {
        let new = |form: Form, h: Num| Lump { form, h, both: false, u: Vec3::X, n: Vec3::Z, at: [zero(), zero(), zero()], more: None };
        match &e.kind {
            Ex::Call { name, args } => {
                let mut a = Args::new(args);
                self.called(&mut a)?;
                let need = |s: &Self, a: &mut Args<'_>, n: &str| { let e = a.next(n); s.more(e, say!("{name} needs {n}")) };
                // a radius, or a diameter
                let wide = |s: &Self, a: &mut Args<'_>| -> Say<Num> { if let Some(e) = a.take("d") { return s.more(Some(e), Told::default()); } let e = a.next("r"); s.more(e, say!("How big is the {name}? For example {name}(d=10)")).map(|r| times(&r, 2.0)) };
                let mut l = match &**name {
                    "box" if a.rest.first().is_some_and(|e| !self.is_number(e)) => {
                        let (p, q) = (self.point(a.rest.remove(0))?, self.point(a.next("d").ok_or(say!("A box needs two corners, or a width, a depth and a height"))?)?);
                        let s: Vec<(Num, Num)> = (0..3).map(|k| { let (lo, hi) = if self.v(&p[k]) <= self.v(&q[k]) { (&p[k], &q[k]) } else { (&q[k], &p[k]) }; (lo.clone(), add(hi, &neg(lo))) }).collect();
                        if s.iter().any(|s| self.v(&s.1) < 1e-9) { return Err(say!("The two corners of a box have to differ in all three directions")); }
                        let mid = |k: usize| times(&add(&p[k], &q[k]), 0.5);
                        Lump { at: [mid(0), mid(1), s[2].0.clone()], ..new(Form::Rect { w: s[0].1.clone(), l: s[1].1.clone(), r: zero() }, s[2].1.clone()) }
                    }
                    "box" => { let (w, l, h) = (need(self, &mut a, "w")?, need(self, &mut a, "d")?, need(self, &mut a, "h")?); new(Form::Rect { w, l, r: zero() }, h) }
                    "cylinder" => { let d = wide(self, &mut a)?; let h = need(self, &mut a, "h")?; new(Form::Circle { d }, h) }
                    "cone" => {
                        let mut r = |n: &str| -> Say<Num> { let v = self.num(a.next(n).ok_or(say!("A cone needs two radii and a height, such as cone(10,5,20)"))?)?; if self.v(&v) < 0.0 { return Err(say!("A radius cannot be less than zero")); } Ok(times(&v, 2.0)) };
                        let (d, d2) = (r("r1")?, r("r2")?);
                        let h = need(self, &mut a, "h")?;
                        new(Form::Cone { d, d2 }, h)
                    }
                    "sphere" => new(Form::Ball { d: wide(self, &mut a)? }, zero()),
                    "torus" => { let (r1, r2) = (need(self, &mut a, "r1")?, need(self, &mut a, "r2")?); new(Form::Ring { d: times(&r1, 2.0), d2: times(&r2, 2.0) }, zero()) }
                    "loft" | "union" | "load" => return Err(match &**name { "loft" => say!("{name} has no line here yet. Use the Loft tool."), "union" => say!("{name} has no line here yet. Add the shapes one after the other."), _ => say!("{name} has no line here yet. Open the file instead.") }),
                    n if kern_script::vocabulary().iter().any(|w| w == n) => return Err(say!("{} is flat. Pull it up with .extrude(h).", self.text(e))),
                    n => return Err(say!("There is no function {n}")),
                };
                if matches!(&**name, "box" | "cylinder" | "cone") { l.both = self.yes(a.take("center"))?; }
                if let Some(d) = a.take("axis") { let d = self.dir(d)?; let f = Frame::new(Vec3::ZERO, d, if d.z.abs() > 1.0 - 1e-9 { Vec3::X } else { Vec3::Z.cross(d) }).ok_or(say!("This axis is zero"))?; (l.u, l.n) = (f.x(), f.z()); }
                a.end(name)?;
                Ok(l)
            }
            Ex::Method { recv, name, args } => {
                let args = args.as_deref().unwrap_or(&[]);
                let mut a = Args::new(args);
                self.called(&mut a)?;
                if &**name == "extrude" {
                    let h = a.next("h").ok_or(say!("How high? For example rect(20,10).extrude(5)"))?;
                    if !self.is_number(h) { return Err(say!("A slanted pull has no step yet")); }
                    let (h, both) = (self.num(h)?, self.yes(a.take("center"))?);
                    a.end("extrude")?;
                    if self.v(&h).abs() < 1e-9 { return Err(say!("It has no height")); }
                    let (form, at, u, n) = self.flat(recv)?;
                    return Ok(Lump { form, h, both, u, n, at, more: None });
                }
                if matches!(&**name, "revolve" | "sweep") { return Err(if &**name == "revolve" { say!("Draw it in a sketch and use the Revolve tool") } else { say!("Draw it in a sketch and use the Sweep tool") }); }
                let mut l = self.lump(recv)?;
                match &**name {
                    "at" => {
                        if a.rest.first().is_some_and(|e| self.many(e)) { return self.spread(l, a); }
                        let p = self.offset(&mut a)?;
                        l.shift(&p);
                    }
                    "rotate" => {
                        let d = self.dir(a.next("axis").ok_or(say!("Around what? For example .rotate(X,90)"))?)?;
                        let deg = self.value(a.next("deg").ok_or(say!("How far? For example .rotate(X,90)"))?)?;
                        let at = a.next("at").map(|e| self.point(e)).transpose()?;
                        a.end("rotate")?;
                        if let Some(p) = &at { l.shift(&p.clone().map(|n| neg(&n))); }
                        self.turn(&mut l, d, deg)?;
                        if let Some(p) = &at { l.shift(p); }
                    }
                    "on" => {
                        let place = a.next("place").ok_or(say!("On what? For example .on(b,right)"))?;
                        let f = match &place.kind {
                            Ex::Name(n) if matches!(&**n, "XY" | "XZ" | "YZ") => flat(Vec3::ZERO, match &**n { "XY" => Vec3::Z, "XZ" => -Vec3::Y, _ => Vec3::X }),
                            _ => { let of = self.bodies(place).ok_or_else(|| say!("{} is neither a body nor a plane", self.text(place)))?; self.middle(&of, &a)? }
                        };
                        l.stand(&f)?;
                    }
                    "around" => {
                        let n = self.more(a.next("n"), say!("How many? For example .around(6)"))?;
                        let d = a.next("axis").map_or(Ok(Vec3::Z), |e| self.dir(e))?;
                        let turn = a.next("deg").map_or(Ok(Num::from(360.0)), |e| self.num(e))?;
                        if a.take("at").is_some() { return Err(say!("Copies stand around the middle of the space here. Pattern can take any axis.")); }
                        a.end("around")?;
                        let (k, up) = main(d).ok_or(say!("Copies stand around X, Y or Z"))?;
                        l.more = Some(More::Around { axis: [Axis::X, Axis::Y, Axis::Z][k].clone(), n, turn: if up { turn } else { neg(&turn) } });
                    }
                    n => return Err(say!("Write this in two lines: first the shape, then .{n} on the body")),
                }
                Ok(l)
            }
            Ex::Bin(..) | Ex::List(_) | Ex::Comp { .. } => Err(say!("Type one shape at a time. at=ring(..) and grid(..) give many places.")),
            Ex::Name(n) => Err(if self.built.values.get(&self.own(n)).is_some() { say!("{n} is a number, not a body") } else { say!("Nothing is called {n}") }),
            _ => Err(say!("{} is not a body", self.text(e))),
        }
    }
    /// Whether something is a list of places, and not one place.
    fn many(&self, e: &Expr) -> bool { match &e.kind { Ex::List(l) => l.first().is_some_and(|e| matches!(e.kind, Ex::List(_))), Ex::Call { name, .. } => matches!(&**name, "ring" | "grid"), Ex::Comp { .. } | Ex::Bin(..) => !self.is_number(e), _ => false } }

    /// A flat shape: what it is, where it lies, and its own x and z.
    fn flat(&self, e: &Expr) -> Say<(Form, [Num; 3], Vec3, Vec3)> {
        let still = |f: Form| Ok((f, [zero(), zero(), zero()], Vec3::X, Vec3::Z));
        match &e.kind {
            Ex::Call { name, args } if !args.iter().any(|a| matches!(a.value.kind, Ex::List(_))) => {
                let mut a = Args::new(args);
                match &**name {
                    "rect" => { let (w, l) = (self.more(a.next("w"), say!("rect needs a width and a height"))?, self.more(a.next("h"), say!("rect needs a width and a height"))?); let r = a.next("r").map_or(Ok(zero()), |e| self.num(e))?; a.end(name)?; return still(Form::Rect { w, l, r }); }
                    "circle" => { let d = match a.take("d") { Some(d) => self.more(Some(d), Told::default())?, None => times(&self.more(a.next("r"), say!("How big is the circle? For example circle(d=10)"))?, 2.0) }; a.end(name)?; return still(Form::Circle { d }); }
                    "slot" => { let (w, h) = (self.more(a.next("w"), say!("slot needs a length and a width"))?, self.more(a.next("h"), say!("slot needs a length and a width"))?); a.end(name)?; if self.v(&w) > self.v(&h) + 1e-9 { return still(Form::Slot { l: add(&w, &neg(&h)), d: h }); } }
                    _ => {}
                }
            }
            Ex::Method { recv, name, args } if &**name == "at" && !args.as_deref().unwrap_or(&[]).first().is_some_and(|a| self.many(&a.value)) => {
                let (f, at, u, n) = self.flat(recv)?;
                if !matches!(f, Form::Drawn(_)) { let p = self.offset(&mut Args::new(args.as_deref().unwrap_or(&[])))?; return Ok((f, std::array::from_fn(|k| add(&at[k], &p[k])), u, n)); }
            }
            _ => {}
        }
        let l = shapes(&self.before(), self.text(e))?;
        let f = l.first().ok_or_else(|| say!("{} is empty", self.text(e)))?.frame;
        if l.iter().any(|p| p.frame.z().cross(f.z()).norm() > 1e-9 || (p.frame.origin() - f.origin()).dot(f.z()).abs() > 1e-7) { return Err(say!("These shapes lie in different planes")); }
        Ok((Form::Drawn(l), [zero(), zero(), zero()], f.x(), f.z()))
    }

    /// `.at(list)`: more of the same at several places.
    fn spread(&self, mut l: Lump, mut a: Args<'_>) -> Say<Lump> {
        let list = a.rest.remove(0);
        let up = self.offset(&mut a)?;
        l.shift(&up);
        let still = nothing(&l.at[0]) && nothing(&l.at[1]) && l.more.is_none() && !matches!(l.form, Form::Drawn(_));
        if let Ex::Call { name, args } = &list.kind && still {
            let mut b = Args::new(args);
            if &**name == "ring" {
                let (n, r) = (self.more(b.next("n"), say!("ring needs a number and a radius"))?, self.more(b.next("r"), say!("ring needs a number and a radius"))?);
                let start = b.next("start").map_or(Ok(zero()), |e| self.num(e))?;
                b.end("ring")?;
                let (s, c) = self.v(&start).to_radians().sin_cos();
                let p = if nothing(&start) { [r, zero(), zero()] } else { [exact(self.v(&r) * c), exact(self.v(&r) * s), zero()] };
                l.shift(&p);
                l.more = Some(More::Around { axis: Axis::Z, n, turn: Num::from(360.0) });
                return Ok(l);
            }
            if &**name == "grid" {
                let need = say!("grid needs two numbers and a distance, such as grid(3,2,20)");
                let (n, m, gap) = (self.more(b.next("nx"), need.clone())?, self.more(b.next("ny"), need.clone())?, self.num(b.next("dx").ok_or(need)?)?);
                let gap2 = b.next("dy").map_or(Ok(gap.clone()), |e| self.num(e))?;
                b.end("grid")?;
                l.shift(&[times(&gap, -(self.v(&n) - 1.0) / 2.0), times(&gap2, -(self.v(&m) - 1.0) / 2.0), zero()]);
                if self.v(&n) * self.v(&m) > 1.5 { l.more = Some(More::Grid { n, gap, m, gap2 }); }
                return Ok(l);
            }
        }
        if l.more.is_some() { return Err(say!("Copies of copies: make the first ones, then use Pattern")); }
        l.more = Some(More::At(self.points(list)?));
        Ok(l)
    }

    /// Turns a shape about a line through the middle of the space.
    fn turn(&self, l: &mut Lump, d: Vec3, deg: f64) -> Say<()> {
        let quarter = deg / 90.0;
        let t = Transform::rotation(Vec3::ZERO, d, deg.to_radians()).ok_or(say!("There is no axis to turn around"))?;
        if main(d).is_some() && quarter == quarter.round() {
            // whole quarters only swap the numbers, so they stay sums
            let r = |v: Vec3| { let v = t.direction(v); Vec3::new(v.x.round(), v.y.round(), v.z.round()) };
            let from: Vec<Vec3> = (0..3).map(|k| r(axis_of(k))).collect();
            let at = l.at.clone();
            l.at = std::array::from_fn(|k| (0..3).find(|j| part_of(from[*j], k).abs() > 0.5).map_or_else(zero, |j| if part_of(from[j], k) > 0.0 { at[j].clone() } else { neg(&at[j]) }));
            let ends = |v: Vec3| if main(v).is_some() { r(v) } else { t.direction(v) };
            (l.u, l.n) = (ends(l.u), ends(l.n));
        } else {
            let p = t.point(Vec3::new(self.v(&l.at[0]), self.v(&l.at[1]), self.v(&l.at[2])));
            l.at = [exact(p.x), exact(p.y), exact(p.z)];
            (l.u, l.n) = (t.direction(l.u), t.direction(l.n));
        }
        l.redraw(&t)
    }

    /// The middle of a face, with the way out of it as z.
    fn middle(&self, of: &[Name], a: &Args<'_>) -> Say<Frame> {
        let l = self.look(of)?;
        let s = upward(self.said(&l, a)?.unwrap_or(Sel::Side(2, true)));
        let (p, n) = self.one_plane(&l, &s, true)?;
        Frame::new(p, n, flat(p, n).x()).ok_or_else(|| say!("This face has no direction"))
    }
    /// The middle and the outward direction of the plane that these faces share. `single` wants only one middle.
    fn one_plane(&self, l: &Look<'_>, s: &Sel<Ids>, single: bool) -> Say<(Vec3, Vec3)> {
        let hit = self.fits(l, s, What::Faces)?;
        let mut plane: Option<(Vec3, Vec3)> = None;
        for i in &hit {
            let f = &l.topo.faces[*i];
            let FaceKind::Flat { normal } = f.kind else { return Err(say!("This needs a flat face. Add flat, or choose another one.")) };
            match plane {
                Some((p, n)) if n.cross(normal).norm() > 1e-9 || n.dot(normal) < 0.0 || (f.mid - p).dot(n).abs() > 1e-6 => return Err(say!("This fits {} faces that do not lie in one plane. Say more about the one you mean.", hit.len())),
                Some(_) => {}
                None => plane = Some((f.mid, normal)),
            }
        }
        let (p, n) = plane.ok_or(say!("There is no such face"))?;
        if single && hit.iter().any(|i| (l.topo.faces[*i].mid - p).norm() > 1e-6) { return Err(say!("This fits {} faces. Say which one with near(x,y,z), or give the place with at=.", hit.len())); }
        Ok((p, n))
    }

    /// A plane square to an axis at this level: one that is there already, or a new one. Also whether it looks along the axis.
    fn plane(&mut self, k: usize, level: &Num) -> (On, bool) {
        let (base, up) = [(On::Right, true), (On::Front, false), (On::Top, true)][k].clone();
        let v = self.v(level);
        if v.abs() < 1e-9 { return (base, up); }
        let out = axis_of(k) * if up { 1.0 } else { -1.0 };
        if let Some((id, _)) = self.built.planes.iter().find(|(_, f)| (f.z() - out).norm() < 1e-9 && (part_of(f.origin(), k) - v).abs() < 1e-9) { return (On::Plane(*id), up); }
        let name = self.name.take();
        let id = self.make(Does::Plane(Plane { from: base, d: if up { level.clone() } else { neg(level) }, ..Plane::default() }));
        self.name = name;
        (On::Plane(id), up)
    }

    /// A flat face at this level that looks along the axis, or against it, and has material right behind one of the points.
    fn face(&self, of: &[Name], k: usize, up: bool, level: f64, at: &[Vec3]) -> Say<Option<Face>> {
        let n = axis_of(k) * if up { 1.0 } else { -1.0 };
        for p in at {
            let p = *p + axis_of(k) * (level - part_of(*p, k));
            for s in self.solids(of) {
                for (i, f) in s.body.faces().map_err(odd)?.iter().enumerate() {
                    if !matches!(f.kind, FaceKind::Flat { normal } if normal.dot(n) > 1.0 - 1e-9) || (part_of(f.mid, k) - level).abs() > 1e-6 || !f.bounds.inflate(1e-6).contains(p) { continue; }
                    if Occt.contains(&s.body, p - n * 1e-4).map_err(odd)? && !Occt.contains(&s.body, p + n * 1e-4).map_err(odd)? { return Ok(s.faces.get(i).copied()); }
                }
            }
        }
        Ok(None)
    }

    /// How far bodies reach along an axis at these places, from the lowest to the highest.
    fn reaches(&self, of: &[Name], k: usize, at: &[Vec3]) -> Say<(f64, f64)> {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for s in self.solids(of) {
            let b = Occt.bounds(&s.body).map_err(odd)?;
            let (from, to, d) = (part_of(b.min, k) - 1.0, part_of(b.max, k) + 1.0, axis_of(k));
            let mesh = &self.eng.seen(s, fine_for(b.size().norm())).map_err(odd)?.mesh;
            // the triangles are a little off, the flat faces are not
            let level = |z: f64| s.body.faces().ok().and_then(|l| l.iter().filter(|f| matches!(f.kind, FaceKind::Flat { normal } if normal.dot(d).abs() > 1.0 - 1e-9)).map(|f| part_of(f.mid, k)).find(|m| (m - z).abs() < 1e-2)).unwrap_or(z);
            for p in at {
                let base = *p - d * part_of(*p, k);
                if let Some(h) = mesh.ray(Ray { o: base + d * to, d: -d }, None) { hi = hi.max(level(part_of(h.p, k))); }
                if let Some(h) = mesh.ray(Ray { o: base + d * from, d }, None) { lo = lo.min(level(part_of(h.p, k))); }
            }
        }
        Ok((lo, hi))
    }

    /// Makes the steps for a shape.
    fn set(&mut self, mut l: Lump, how: Blend, of: &[Name]) -> Say<()> {
        let (k, along) = main(l.n).ok_or(say!("This shape is tilted. Make a plane with the Plane tool and draw on that."))?;
        if let Some(More::At(p)) = l.more.take_if(|m| matches!(m, More::At(_))) {
            // several places: all of them in one sketch, or one step for each
            if p.is_empty() { return Err(say!("There is no place in this list")); }
            if matches!(l.form, Form::Ball { .. } | Form::Cone { .. } | Form::Ring { .. }) || p.iter().any(|q| (part_of(*q - p[0], k)).abs() > 1e-9) {
                if p.len() > 24 { return Err(say!("These are more than 24 steps. Pattern does it with one.")); }
                let name = self.name.clone();
                for q in p { let mut one = l.clone(); one.shift(&[exact(q.x), exact(q.y), exact(q.z)]); self.name.clone_from(&name); self.set(one, how.clone(), of)?; }
                return Ok(());
            }
            let base = self.outline(&l)?;
            let all = p.iter().flat_map(|q| base.iter().map(|f| Profile { frame: f.frame.with_origin(f.frame.origin() + *q), ..f.clone() })).collect();
            l = Lump { form: Form::Drawn(all), at: [zero(), zero(), zero()], ..l };
        }
        let c = Vec3::new(self.v(&l.at[0]), self.v(&l.at[1]), self.v(&l.at[2]));
        let more = l.more.take();
        let id = match &l.form {
            Form::Ball { .. } | Form::Cone { .. } | Form::Ring { .. } => {
                let mut at = l.at.clone();
                let (shape, mut d, mut d2, h) = match &l.form { Form::Ball { d } => (Round3::Ball, d.clone(), zero(), Num::from(20.0)), Form::Cone { d, d2 } => (Round3::Cone, d.clone(), d2.clone(), l.h.clone()), Form::Ring { d, d2 } => (Round3::Ring, d.clone(), d2.clone(), Num::from(20.0)), _ => unreachable!() };
                if l.both { at[k] = add(&at[k], &times(&h, if along { -0.5 } else { 0.5 })); }
                // on a face that is there, else at its height above one of the three planes
                let level = self.v(&at[k]);
                let face = self.face(of, k, along, level, &[c])?.filter(|_| how != Blend::New);
                let (on, up, z) = match face { Some(f) => (On::Face(f), along, zero()), None => { let (on, up) = [(On::Right, true), (On::Front, false), (On::Top, true)][k].clone(); (on, up, if up { at[k].clone() } else { neg(&at[k]) }) } };
                // a cone that hangs down stands on its other end
                let z = if shape == Round3::Cone && up != along { std::mem::swap(&mut d, &mut d2); add(&z, &neg(&h)) } else { z };
                let f = flat(Vec3::ZERO, axis_of(k) * if up { 1.0 } else { -1.0 });
                let (x, y) = l.local(&f);
                self.make(Does::Solid(app_doc::steps::Solid { on, shape, x, y, z, d, d2, h, result: how }))
            }
            _ => self.pull(&l, how, of, k, along, c)?,
        };
        match more {
            Some(More::Around { axis, n, turn }) => { self.make(Does::Pattern(Pattern { what: vec![id], bodies: vec![], how: Array::Ring(app_doc::steps::Ring { axis, n, turn }), ..Default::default() })); }
            Some(More::Grid { n, gap, m, gap2 }) => { self.make(Does::Pattern(Pattern { what: vec![id], bodies: vec![], how: Array::Grid(Grid { a: Axis::X, n, gap, b: Axis::Y, m, gap2 }), ..Default::default() })); }
            _ => {}
        }
        Ok(())
    }

    /// A soft form, as `form(box(60,40,30)).pull(10,top).solid()`: its cage becomes a step that is shaped on by hand.
    fn soft(&self, e: &Expr, how: Blend) -> Say<Option<Clay>> {
        let mut root = e;
        while let Ex::Method { recv, .. } = &root.kind { root = recv; }
        if !matches!(&root.kind, Ex::Call { name, .. } if &**name == "form") { return Ok(None); }
        let end = match &e.kind { Ex::Method { recv, name, .. } if matches!(&**name, "solid" | "surface") => Some((&**recv, &**name)), _ => None };
        let Some((of, what)) = end else { return Err(say!("A form is soft until it ends with .solid(): {}.solid(). Holes and fillets come after that.", self.text(e))) };
        let cage = cage(&self.before(), self.text(of))?;
        if what == "solid" && !shut(&cage) { return Err(say!("This form is open, so it holds no solid. Close it with .fill(), or end it with .surface()")); }
        if what == "surface" && how != Blend::New { return Err(say!("A surface can't be added or cut away. Give it a name of its own.")); }
        Ok(Some(Clay { cage: app_doc::steps::Caged(cage), result: how, ..Clay::default() }))
    }

    /// The outline of a shape where it lies in the space.
    fn outline(&self, l: &Lump) -> Say<Vec<Profile>> {
        let v = |n: &Num| num(self.v(n));
        let words = match &l.form { Form::Drawn(p) => return Ok(p.clone()), Form::Rect { w, l, r } => format!("rect({},{},r={})", v(w), v(l), v(r)), Form::Circle { d } => format!("circle(d={})", v(d)), Form::Slot { l, d } => format!("slot({},{})", num(self.v(l) + self.v(d)), v(d)), _ => return Err(say!("This shape is not flat")) };
        let words = words.replace(",r=0)", ")");
        let f = Frame::new(Vec3::new(self.v(&l.at[0]), self.v(&l.at[1]), self.v(&l.at[2])), l.n, l.u).ok_or(say!("This shape has no direction"))?;
        Ok(shapes("", &words)?.into_iter().map(|p| Profile { frame: f, ..p }).collect())
    }

    /// A straight pull: on a face of the part where there is one, else on a plane.
    fn pull(&mut self, l: &Lump, how: Blend, of: &[Name], k: usize, along: bool, c: Vec3) -> Say<u32> {
        let cut = how == Blend::Cut;
        let s = if along { 1.0 } else { -1.0 };
        // where it lies, and a few points of it
        let drawn = if let Form::Drawn(p) = &l.form { Some(p) } else { None };
        let mut at: Vec<Vec3> = vec![c];
        let v = l.n.cross(l.u);
        match &l.form {
            Form::Rect { w, l: q, .. } => { let (a, b) = (self.v(w) * 0.49, self.v(q) * 0.49); at.extend([(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (0.97, 0.97), (-0.97, 0.97), (0.97, -0.97), (-0.97, -0.97)].map(|(x, y)| c + l.u * (x * a) + v * (y * b))); }
            Form::Circle { d } => { let r = self.v(d) * 0.49; at.extend((0..8).map(|i| { let (y, x) = (i as f64 * std::f64::consts::FRAC_PI_4).sin_cos(); c + l.u * (x * r) + v * (y * r) })); }
            Form::Slot { l: q, d } => { let (a, r) = (self.v(q) / 2.0, self.v(d) * 0.49); at.extend([(a, 0.0), (-a, 0.0), (a + r, 0.0), (-a - r, 0.0), (0.0, r), (0.0, -r)].map(|(x, y)| c + l.u * x + v * y)); }
            _ => {
                at.clear();
                for p in drawn.into_iter().flatten() {
                    let pts: Vec<Vec3> = p.outer.iter().flat_map(|s| match s { Seg2::Line { a, b } => vec![*a, (*a + *b) * 0.5], Seg2::Arc { a, .. } => vec![*a], Seg2::Circle { center, r, .. } => vec![*center, *center + kern_math::Vec2::new(*r, 0.0), *center - kern_math::Vec2::new(*r, 0.0)], Seg2::Ellipse { center, .. } => vec![*center], Seg2::EllipseArc { a, b, .. } => vec![*a, (*a + *b) * 0.5], Seg2::Spline(p) => p.clone(), Seg2::Nurbs(c) => { let mut l = c.points(4); l.pop(); l } }).map(|q| p.frame.to_world(Vec3::new(q.x, q.y, 0.0)) + c).collect();
                    let m = pts.iter().fold(Vec3::ZERO, |a, b| a + *b) * (1.0 / pts.len().max(1) as f64);
                    at.push(m);
                    at.extend(pts.iter().map(|q| q.lerp(m, 0.01)));
                }
                at.truncate(80);
            }
        }
        // from where to where along the axis
        let base = match drawn { Some(p) => add(&exact(part_of(p[0].frame.origin(), k)), &l.at[k]), None => l.at[k].clone() };
        let base = if l.both { add(&base, &times(&l.h, -s / 2.0)) } else { base };
        let tip = add(&base, &times(&l.h, s));
        let tall = if self.v(&l.h) < 0.0 { neg(&l.h) } else { l.h.clone() };
        let (lo, hi) = if self.v(&base) < self.v(&tip) { (base.clone(), tip.clone()) } else { (tip.clone(), base.clone()) };
        let (p, q) = (self.v(&lo), self.v(&hi));
        // how far the material reaches right where it goes in
        let (bottom, top) = if cut { self.reaches(of, k, &at)? } else { (f64::INFINITY, f64::NEG_INFINITY) };
        // `up`: which way the place looks; `go`: which way the pull goes
        let (on, up, go, h, to) = if cut {
            let through = p <= bottom + 1e-6 && q >= top - 1e-6;
            let above = if q >= top - 1e-6 { self.face(of, k, true, top, &at)? } else { self.face(of, k, true, q, &at)? };
            let below = if above.is_some() { None } else if p <= bottom + 1e-6 { self.face(of, k, false, bottom, &at)? } else { self.face(of, k, false, p, &at)? };
            match (above, below) {
                (Some(f), _) => (On::Face(f), true, false, if q >= top + 1e-9 { exact(top - p) } else { tall }, if through { To::Through } else { To::Far }),
                (_, Some(f)) => (On::Face(f), false, true, if p <= bottom - 1e-9 { exact(q - bottom) } else { tall }, if through { To::Through } else { To::Far }),
                // nothing flat to start from: from above where it goes in, from a plane at its own end
                _ => { let (on, up) = self.plane(k, &hi); (on, up, false, tall, To::Far) }
            }
        } else {
            let foot = if how == Blend::Join { self.face(of, k, true, p, &at)? } else { None };
            let hang = if how == Blend::Join && foot.is_none() { self.face(of, k, false, q, &at)? } else { None };
            match (foot, hang) {
                (Some(f), _) => (On::Face(f), true, true, tall, To::Far),
                (_, Some(f)) => (On::Face(f), false, false, tall, To::Far),
                // from the end that it was drawn on
                _ => { let own = if l.both { &lo } else { &base }; let (on, up) = self.plane(k, own); let go = l.both || self.v(&tip) > self.v(&base); if l.both && nothing(&add(&lo, &times(&tall, 0.5))) { let (on, up) = [(On::Right, true), (On::Front, false), (On::Top, true)][k].clone(); (on, up, true, tall, To::Both) } else { (on, up, go, tall, To::Far) } }
            }
        };
        // a cut goes into the material by itself, everything else rises
        let flip = if cut { go == up } else { go != up } && to != To::Both;
        let f = flat(Vec3::ZERO, axis_of(k) * if up { 1.0 } else { -1.0 });
        let turned = main(l.u).is_none();
        let across = !turned && l.u.dot(f.x()).abs() < 0.5;
        let (x, y) = l.local(&f);
        let simple = match &l.form {
            Form::Rect { w, l: q, r } if !turned => { let (w, q) = if across { (q, w) } else { (w, q) }; Some(Simple { shape: Outline::Rect, w: w.clone(), l: q.clone(), r: r.clone(), ..Simple::default() }) }
            Form::Circle { d } => Some(Simple { shape: Outline::Circle, d: d.clone(), ..Simple::default() }),
            Form::Slot { l: q, d } if !turned && !across => Some(Simple { shape: Outline::Slot, l: q.clone(), d: d.clone(), ..Simple::default() }),
            _ => None,
        };
        if let Some(b) = simple { return Ok(self.make(Does::Simple(Simple { on, x, y, h, to, flip, result: how, ..b }))); }
        let list = self.outline(l)?;
        let shift = if drawn.is_some() { c } else { Vec3::ZERO };
        let paper = draw(&list, &f, shift)?;
        let name = self.name.take();
        self.name = name.as_ref().map(|n| ecad_say::plain!("{n} outline"));
        let of = self.make(Does::Sketch(app_doc::steps::Sketch { on, draw: Drawing(paper), ..Default::default() }));
        self.name = name;
        Ok(self.make(Does::Extrude(Extrude { of, h, to, flip, result: how, ..Extrude::default() })))
    }
}

impl Lump {
    fn shift(&mut self, by: &[Num; 3]) { self.at = std::array::from_fn(|k| add(&self.at[k], &by[k])); }
    /// A drawn shape carries its place with it.
    fn redraw(&mut self, t: &Transform) -> Say<()> { if let Form::Drawn(l) = &mut self.form { for p in l { p.frame = Frame::new(t.point(p.frame.origin()), t.direction(p.frame.z()), t.direction(p.frame.x())).ok_or(say!("This shape has no direction"))?; } } Ok(()) }
    /// Puts its z = 0 into a flat place.
    fn stand(&mut self, f: &Frame) -> Say<()> {
        let row = [f.x(), f.y(), f.z()];
        if row.iter().any(|d| main(*d).is_none()) { return Err(say!("This face is tilted. Pick it and use a tool there.")); }
        let at = self.at.clone();
        let o = f.origin();
        self.at = std::array::from_fn(|k| { let j = (0..3).find(|j| part_of(row[*j], k).abs() > 0.5).unwrap_or(k); add(&exact(part_of(o, k)), &if part_of(row[j], k) > 0.0 { at[j].clone() } else { neg(&at[j]) }) });
        (self.u, self.n) = (f.dir_to_world(self.u), f.dir_to_world(self.n));
        self.redraw(&Transform::from_frame(f))
    }
    /// Its middle in the two numbers of a flat place that is square to an axis.
    fn local(&self, f: &Frame) -> (Num, Num) { let of = |d: Vec3| main(d).map_or_else(zero, |(k, up)| if up { self.at[k].clone() } else { neg(&self.at[k]) }); (of(f.x()), of(f.y())) }
}

/// Draws shapes on a flat place. Straight lines along the axes are held that way, and what goes on smoothly stays smooth.
fn draw(list: &[Profile], f: &Frame, shift: Vec3) -> Say<Paper> {
    let mut s = Paper::new();
    let no = |e: app_sketch::Refusal| e.why;
    let tidy = |v: f64| { let r = (v * 1e9).round() / 1e9; r + 0.0 };
    for p in list {
        let at = |q: Point2| { let q = f.to_local(p.frame.to_world(Vec3::new(q.x, q.y, 0.0)) + shift); Point2::new(tidy(q.x), tidy(q.y)) };
        let same = p.frame.z().dot(f.z()) > 0.0;
        for ring in std::iter::once(&p.outer).chain(&p.holes) {
            if let [Seg2::Circle { center, r, .. }] = ring[..] { s.circle(at(center), r).map_err(no)?; continue; }
            if let [Seg2::Ellipse { center, a, b }] = ring[..] { s.ellipse(at(center), at(center + a), b.norm()).map_err(no)?; continue; }
            let (mut first, mut last): (Option<PointId>, Option<PointId>) = (None, None);
            let mut made = vec![];
            for (i, g) in ring.iter().enumerate() {
                let closes = i + 1 == ring.len();
                let (a, b) = match g {
                    Seg2::Line { a, b } | Seg2::Arc { a, b, .. } | Seg2::EllipseArc { a, b, .. } => (*a, *b),
                    Seg2::Nurbs(c) => c.ends(),
                    Seg2::Spline(p) => (p[0], p[p.len() - 1]),
                    Seg2::Circle { .. } | Seg2::Ellipse { .. } => return Err(say!("A circle or an ellipse stands in a row of other lines")),
                };
                let from = match last { Some(p) => p, None => s.add_point(at(a)).map_err(no)? };
                first.get_or_insert(from);
                let to = match first.filter(|_| closes) { Some(p) => p, None => s.add_point(at(b)).map_err(no)? };
                last = Some(to);
                let free = |s: &mut Paper, c: &Nurbs<Point2>| { let c = c.map(at); let e = Exact::Spline { degree: c.degree, knots: c.knots, poles: c.poles, weights: c.weights }; s.free_piece(&e, from, to).map(|m| m.ents[0]) };
                let e = match g {
                    Seg2::Arc { center, ccw, .. } => if *ccw == same { s.arc(at(*center), from, to) } else { s.arc(at(*center), to, from) },
                    Seg2::EllipseArc { center, u, v, .. } => { let (p, q) = if (u.cross(*v) > 0.0) == same { (from, to) } else { (to, from) }; s.ellipse_arc(at(*center), at(*center + *u), v.norm(), p, q).map(|m| m.ents[0]) }
                    Seg2::Nurbs(c) => free(&mut s, c),
                    Seg2::Spline(p) => free(&mut s, &kern_occt::through(&p.iter().map(|p| Vec3::new(p.x, p.y, 0.0)).collect::<Vec<_>>()).map_err(|e| e.message)?.map(|p| Point2::new(p.x, p.y))),
                    _ => s.line(from, to),
                }.map_err(no)?;
                made.push(e);
                if let Some(Entity::Line { a, b }) = s.entity(e) && let (Some(a), Some(b)) = (s.point(a), s.point(b)) {
                    let rule = if (a.y - b.y).abs() < 1e-9 { Some(ConKind::Level(Span::Line(e))) } else if (a.x - b.x).abs() < 1e-9 { Some(ConKind::Upright(Span::Line(e))) } else { None };
                    if let Some(r) = rule { s.tie(r).map_err(no)?; }
                }
            }
            for i in 0..made.len() {
                let j = (i + 1) % made.len();
                if i != j && smooth(&ring[i], &ring[j]) {
                    let tied = s.tie(ConKind::Tangent(made[i], made[j]));
                    // free curves lie as they are given, with or without that rule
                    if !free_side(&ring[i]) && !free_side(&ring[j]) { tied.map_err(no)?; }
                }
            }
        }
    }
    Ok(s)
}
fn free_side(s: &Seg2) -> bool { matches!(s, Seg2::Spline(_) | Seg2::Nurbs(_) | Seg2::EllipseArc { .. }) }
/// Whether one piece goes on into the next without a corner, and one of them is round.
fn smooth(a: &Seg2, b: &Seg2) -> bool {
    let way = |s: &Seg2, end: bool| match s { Seg2::Line { a, b } => Some(*b - *a), Seg2::Arc { a, b, center, ccw } => { let r = if end { *b } else { *a } - *center; Some(if *ccw { r.perp() } else { -r.perp() }) }
        Seg2::EllipseArc { a, b, center, u, v } => { let r = if end { *b } else { *a } - *center; Some(*v * (r.dot(*u) / u.norm2()) - *u * (r.dot(*v) / v.norm2())) }
        Seg2::Nurbs(c) => Some(if end { let r = c.reversed(); r.poles[0] - r.ahead() } else { c.ahead() - c.poles[0] }),
        _ => None };
    if matches!((a, b), (Seg2::Line { .. }, Seg2::Line { .. })) { return false; }
    matches!((way(a, true).and_then(|v| v.normalized()), way(b, false).and_then(|v| v.normalized())), (Some(p), Some(q)) if p.dist(q) < 1e-6)
}

// ---- holes ----
impl Reader<'_> {
    /// Where the holes are: `k` is the axis that is drilled along.
    fn spots(&self, e: &Expr, k: usize) -> Say<Spots> {
        let two = |l: [Num; 2]| { let [a, b] = l; let mut p = [None, None, None]; let (i, j) = [(1, 2), (0, 2), (0, 1)][k]; (p[i], p[j]) = (Some(a), Some(b)); p };
        let one = |e: &Expr| -> Say<[Option<Num>; 3]> {
            let l: Vec<Num> = match &e.kind { Ex::List(l) => l.iter().map(|e| self.num(e)).collect::<Say<_>>()?, _ => self.row(e)?.into_iter().map(exact).collect() };
            match <[Num; 2]>::try_from(l) { Ok(l) => Ok(two(l)), Err(l) if l.len() == 3 => { let mut l = l.into_iter(); Ok(std::array::from_fn(|_| l.next())) } Err(_) => Err(say!("A point is [x,y] or [x,y,z]")) }
        };
        if let Ex::Call { name, args } = &e.kind && &**name == "ring" {
            let mut b = Args::new(args);
            let (n, r) = (self.more(b.next("n"), say!("ring needs a number and a radius"))?, self.more(b.next("r"), say!("ring needs a number and a radius"))?);
            let start = b.next("start").map_or(Ok(zero()), |e| self.num(e))?;
            b.end("ring")?;
            return Ok(Spots::Ring { n, r, start });
        }
        if let Ex::List(l) = &e.kind && l.iter().all(|e| matches!(e.kind, Ex::List(_))) { return Ok(Spots::At(l.iter().map(one).collect::<Say<_>>()?)); }
        if !self.many(e) { return Ok(Spots::At(vec![one(e)?])); }
        // points in the plane of the drawing: their two numbers are those that vary over the face
        Ok(Spots::At(self.points(e)?.into_iter().map(|p| two([exact(p.x), exact(p.y)])).collect()))
    }

    fn hole(mut self, of: &[Name], args: &[Arg], first: Option<&[Arg]>) -> Say<Said> {
        let mut a = Args::new(args);
        self.called(&mut a)?;
        let d = self.more(a.next("d"), say!("How wide? For example b.hole(5,at=[10,0])"))?;
        let deep = a.take("depth").map(|e| self.more(Some(e), Told::default())).transpose()?;
        let pair = |s: &Self, e: Option<&Expr>, what: &str| -> Say<Option<(Num, Num)>> {
            let Some(e) = e else { return Ok(None) };
            let Ex::List(l) = &e.kind else { return Err(say!("{what} takes two numbers")) };
            let [w, x] = &l[..] else { return Err(say!("{what} takes two numbers")) };
            let (w, x) = (s.more(Some(w), Told::default())?, s.more(Some(x), Told::default())?);
            if s.v(&w) <= s.v(&d) { return Err(say!("{what} begins with the wide diameter, which has to be more than the {} of the hole", num(s.v(&d)))); }
            Ok(Some((w, x)))
        };
        let (cbore, csink) = (pair(&self, a.take("cbore"), "cbore")?, pair(&self, a.take("csink"), "csink")?);
        let (at, on) = (a.take("at"), a.take("on"));
        a.end("hole")?;
        if cbore.is_some() && csink.is_some() { return Err(say!("A hole has either a pocket for the head or a cone")); }
        if csink.as_ref().is_some_and(|c| (self.v(&c.1) - 90.0).abs() > 1e-9) { return Err(say!("Cones have 90° here")); }
        let l = self.look(of)?;
        let from = match (first, on) {
            (Some(f), _) => self.said(&l, &Args::new(f))?.unwrap_or(Sel::Side(2, true)),
            (_, Some(e)) => match upward(self.sel(&l, e)?) { Sel::Along(d) => main(d).map_or(Sel::Facing(d), |(k, up)| Sel::Side(k, up)), s => s },
            _ => Sel::Side(2, true),
        };
        let mut all = Aabb3::EMPTY;
        for b in &l.of { all = all.union(Occt.bounds(&b.body).map_err(odd)?); }
        // the way out of the material, and the level of a face if one is meant
        let (n, own) = match (&from, at) { (Sel::Side(k, up), Some(_)) => (axis_of(*k) * if *up { 1.0 } else { -1.0 }, None), (s, at) => { let (p, n) = self.one_plane(&l, s, at.is_none())?; (n, Some(p)) } };
        let (k, up) = main(n).ok_or(say!("This face is tilted. Pick it and use the Hole tool there."))?;
        let spots = match at { Some(e) => self.spots(e, k)?, None => { let p = own.unwrap_or(Vec3::ZERO); Spots::At(vec![[Some(exact(p.x)), Some(exact(p.y)), Some(exact(p.z))]]) } };
        let outside = part_of(if up { all.max } else { all.min }, k);
        // where a drill at this place meets the first flat face
        let start = |p: Vec3| -> Say<(f64, Option<Face>)> {
            if let Some(q) = own { return Ok((part_of(q, k), self.face(of, k, up, part_of(q, k), &[p])?)); }
            let near = (0..3).all(|i| i == k || part_of(p, i) >= part_of(all.min, i) - 1e-6 && part_of(p, i) <= part_of(all.max, i) + 1e-6);
            if !near { let c: Vec<String> = (0..3).filter(|i| *i != k).map(|i| num(part_of(p, i))).collect(); return Err(say!("The hole at [{}] is beside the part", c.join(","))); }
            let mut levels: Vec<f64> = l.topo.faces.iter().filter(|f| matches!(f.kind, FaceKind::Flat { normal } if normal.dot(n) > 1.0 - 1e-9)).map(|f| part_of(f.mid, k)).collect();
            levels.sort_by(|a, b| if up { b.total_cmp(a) } else { a.total_cmp(b) });
            levels.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
            for z in &levels { if let Some(f) = self.face(of, k, up, *z, &[p])? { return Ok((*z, Some(f))); } }
            Ok((outside, None))
        };
        let space = |p: &[Option<Num>; 3]| Vec3::new(p[0].as_ref().map_or(0.0, |n| self.v(n)), p[1].as_ref().map_or(0.0, |n| self.v(n)), p[2].as_ref().map_or(0.0, |n| self.v(n)));
        let f = flat(Vec3::ZERO, n);
        let local = |p: &[Option<Num>; 3]| { let of = |d: Vec3| main(d).map_or_else(zero, |(k, up)| { let n = p[k].clone().unwrap_or_else(zero); if up { n } else { neg(&n) } }); Spot { x: of(f.x()), y: of(f.y()) } };
        // holes that start on different faces are different steps
        let mut groups: Vec<(f64, Option<Face>, Vec<Spot>, Option<Circle>)> = vec![];
        let mut many = 0;
        match spots {
            Spots::Ring { n: count, r, start: turn } => {
                let m = self.v(&count).round().max(1.0) as usize;
                many = m;
                let (i, j) = [(1, 2), (0, 2), (0, 1)][k];
                let at: Vec<Vec3> = (0..m).map(|q| { let a = (self.v(&turn) + 360.0 * q as f64 / m as f64).to_radians(); axis_of(i) * (self.v(&r) * a.cos()) + axis_of(j) * (self.v(&r) * a.sin()) }).collect();
                let l = at.iter().map(|p| start(*p)).collect::<Say<Vec<_>>>()?;
                // on a face that is drawn the other way round the first hole and the turn go the other way too
                let straight = main(f.x()).is_some_and(|x| x == (i, true)) && main(f.y()).is_some_and(|y| y == (j, true));
                if l.iter().all(|q| (q.0 - l[0].0).abs() < 1e-7) && straight {
                    groups.push((l[0].0, l.iter().find_map(|q| q.1), vec![Spot { x: zero(), y: zero() }], Some(Circle { d: times(&r, 2.0), n: count, turn })));
                } else {
                    for (p, (z, face)) in at.iter().zip(l) { let p = [Some(exact(p.x)), Some(exact(p.y)), Some(exact(p.z))]; add_spot(&mut groups, z, face, local(&p)); }
                }
            }
            Spots::At(v) => for p in &v { many += 1; let (z, face) = start(space(p))?; add_spot(&mut groups, z, face, local(p)); },
        }
        let name = self.name.take();
        for (z, face, spots, circle) in groups {
            let on = match face {
                Some(f) => On::Face(f),
                // a round face, as across a shaft: right through from outside
                None if deep.is_none() && cbore.is_none() && csink.is_none() => self.straight(k, up, z)?,
                None => return Err(say!("The hole begins on a face that is not flat, so its depth has no start. Leave out depth, cbore and csink.")),
            };
            let (head, seat, dip) = match (&cbore, &csink) { (Some((w, x)), _) => (Head::Sunk, w.clone(), x.clone()), (_, Some((w, _))) => (Head::Cone, w.clone(), Num::from(5.0)), _ => (Head::None, Num::from(14.0), Num::from(5.0)) };
            self.name.clone_from(&name);
            self.make(Does::Hole(Hole { on, spots, circle, fit: Fit::Plain, head, d: d.clone(), seat, deep: dip, h: deep.clone(), ..Hole::default() }));
        }
        Ok(self.ready(if deep.is_some() { say!("{many} hole, with the tip of a drill|{many} holes, with the tip of a drill") } else { say!("{many} hole|{many} holes") }))
    }
    /// A plane outside of the part that looks the same way as the drill comes from.
    fn straight(&mut self, k: usize, up: bool, z: f64) -> Say<On> {
        let (on, way) = self.plane(k, &exact(z));
        if way == up { Ok(on) } else { Err(say!("From this side a hole can only begin on a flat face. Drill it from the other side.")) }
    }
}
fn add_spot(groups: &mut Vec<(f64, Option<Face>, Vec<Spot>, Option<Circle>)>, z: f64, face: Option<Face>, s: Spot) { match groups.iter_mut().find(|g| (g.0 - z).abs() < 1e-7 && g.1.is_some() == face.is_some()) { Some(g) => g.2.push(s), None => groups.push((z, face, vec![s], None)) } }

/// What `….split(…)` cuts in two.
fn split_of(e: &Expr) -> Option<&Expr> { match &e.kind { Ex::Method { recv, name, .. } if &**name == "split" => Some(recv), _ => None } }
