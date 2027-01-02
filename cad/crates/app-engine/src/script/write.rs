//! Turns the steps of a part that has been built into lines of the script language.
use super::flat::{self, Sizes};
use super::pick::{Called, Look, Words};
use super::{Bit, Line, Of, Script, Text, Val, num};
use crate::shape::{Shape, extent};
use crate::{Built, Did, Done, Engine, Is, Solid};
use app_doc::names::{Body as Name, Side};
use app_doc::steps::*;
use app_doc::tables::screw;
use app_doc::{At, Part, braces, sums};
use app_sketch::{ConKind, Constraint, Piece};
use kern_math::{Aabb3, Frame, Vec3};
use kern_occt::Occt;
use kern_occt::show::{features, trace};
use kern_script::kernel::{Bend, BoolOp, Cancel, Ctx, Format, KResult, Kernel, KernelError, Part as Named, Path, Seg2, Seg3};
use kern_script::select::What;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// Why something has no words.
type Say<T> = Result<T, String>;
fn odd(e: KernelError) -> String { e.message.to_string() }

/// Reserved in every script, or used in loops here.
const TAKEN: [&str; 25] = ["and", "or", "not", "if", "elif", "else", "for", "while", "in", "is", "def", "return", "break", "continue", "pass", "assert", "True", "False", "None", "import", "from", "i", "j", "u", "v"];

/// Names of bodies in the app, and the variable that holds them.
#[derive(Clone)]
struct Var { name: String, holds: Vec<Name> }

/// Where a flat thing lies: its frame, and how far that is from the middle of the space along its normal.
struct Place { f: Frame, l: Val }

/// The step in work.
#[derive(Clone, Copy)]
struct Now<'a> { s: &'a Step, did: &'a Did, before: &'a [Solid], after: &'a [Solid] }

struct Writer<'a> {
    eng: &'a Engine,
    part: &'a Part,
    built: &'a Built,
    /// What numbers with a name are called in the script.
    names: BTreeMap<String, String>,
    words: BTreeMap<u32, String>,
    taken: BTreeSet<String>,
    /// Steps whose shapes others repeat.
    again: BTreeSet<u32>,
    /// Steps that a selection speaks of. They get a name.
    called: BTreeSet<u32>,
    /// What copies were made of.
    copied: HashMap<(u32, u32), u32>,
    said: HashMap<(u32, String, u8), Option<Words>>,
    // the rest is made anew each time it is written
    out: Script,
    free: BTreeSet<String>,
    vars: Vec<Var>,
    flats: HashMap<u32, Vec<(Vec<Shape>, String)>>,
    /// How a selection speaks of a step.
    call: BTreeMap<u32, String>,
}

/// The part as a script. It is written twice where a line speaks of an earlier step, which then needs a name.
pub fn write(eng: &Engine, part: &Part, built: &Built) -> Script { written(Writer::new(eng, part, built)) }
/// The same with a name for every step, so that whatever is asked behind it can speak of all of them.
pub fn write_named(eng: &Engine, part: &Part, built: &Built) -> Script { let mut w = Writer::new(eng, part, built); w.called = part.steps.iter().map(|s| s.id).collect(); written(w) }
fn written(mut w: Writer<'_>) -> Script {
    for _ in 0..4 {
        let n = w.called.len();
        w.all();
        if w.called.len() == n { break; }
    }
    w.out
}

/// A name for a variable, made of any words.
fn ident(words: &str) -> String {
    let mut s = String::new();
    for c in words.chars().flat_map(char::to_lowercase) { if c.is_ascii_alphanumeric() { s.push(c); } else if !s.is_empty() && !s.ends_with('_') { s.push('_'); } }
    s.truncate(28);
    let s = s.trim_matches('_').to_string();
    if s.is_empty() { "step".into() } else if s.starts_with(|c: char| c.is_ascii_digit()) { format!("s{s}") } else { s }
}
fn is(a: Vec3, b: Vec3) -> bool { (a - b).norm() < 1e-9 }
fn axes(v: Vec3) -> [f64; 3] { [v.x, v.y, v.z] }
/// Every number on its own, with as many digits as it takes.
fn point(p: Vec3) -> String { format!("[{},{},{}]", num(p.x), num(p.y), num(p.z)) }
/// A direction in one word where there is one.
fn dir(d: Vec3) -> String {
    for (n, v) in [("X", Vec3::X), ("Y", Vec3::Y), ("Z", Vec3::Z)] { if is(d, v) { return n.into(); } if is(d, -v) { return format!("-{n}"); } }
    point(d)
}
/// The point of a line that is nearest to the middle of the space.
fn foot(o: Vec3, d: Vec3) -> Vec3 { let p = o - d * o.dot(d); let c = |v: f64| if v.abs() < 1e-9 { 0.0 } else { v }; Vec3::new(c(p.x), c(p.y), c(p.z)) }
fn plain(v: f64) -> Val { Val::plain(v) }


impl<'a> Writer<'a> {
    fn new(eng: &'a Engine, part: &'a Part, built: &'a Built) -> Self {
        let mut taken: BTreeSet<String> = kern_script::vocabulary().into_iter().filter(|w| !w.starts_with('.')).chain(TAKEN.map(String::from)).collect();
        let mut again = BTreeSet::new();
        for s in &part.steps { if let Does::Pattern(Pattern { what, .. }) | Does::Mirror(Mirror { what, .. }) = &s.does { again.extend(what.iter().copied()); } }
        let copied = copies(eng, built);
        let mut names = BTreeMap::new();
        for n in part.params.iter().map(|p| p.id.clone()).chain(used_names(part)) {
            if names.contains_key(&n) { continue; }
            let good = n.is_ascii() && !taken.contains(&n);
            let word = if good { n.clone() } else { spare(&taken, &if n.is_ascii() { format!("{n}_") } else { ident(&n) }) };
            taken.insert(word.clone());
            names.insert(n, word);
        }
        let first = spare(&taken, "b");
        taken.insert(first);
        let mut words = BTreeMap::new();
        for s in &part.steps { let w = spare(&taken, &ident(&s.name)); taken.insert(w.clone()); words.insert(s.id, w); }
        Self { eng, part, built, names, words, taken, again, called: BTreeSet::new(), copied, said: HashMap::new(), out: Script::default(), free: BTreeSet::new(), vars: vec![], flats: HashMap::new(), call: BTreeMap::new() }
    }

    // ---- numbers ----
    fn live(&self, at: At, text: &str) -> Val {
        let v = self.built.values.of(text).unwrap_or(0.0);
        match sums::code(text, &|n| self.names.get(n).cloned().unwrap_or_else(|| n.into())) { Some((c, k)) => Val::live(at, c, k, v), None => plain(v) }
    }
    fn n(&self, s: &Step, key: &'static str) -> Val { self.nth(s, key, 0) }
    fn nth(&self, s: &Step, key: &'static str, i: usize) -> Val {
        let k = Key(key, i as u32);
        s.numbers().into_iter().find(|n| n.0 == k).map_or_else(Val::zero, |(_, n)| self.live(At::Step(s.id, k), &n.0))
    }
    /// A size of a sketch: by its name where that stands at the top.
    fn size(&self, sketch: u32, c: &Constraint) -> Val {
        let at = At::Step(sketch, Key("size", c.id.number()));
        if let Some(w) = c.name.as_ref().and_then(|n| self.names.get(n)) { return Val::live(at, w.clone(), 3, c.value); }
        match &c.text { Some(t) => self.live(at, t), None => Val::live(at, num(c.value), if c.value < 0.0 { 2 } else { 3 }, c.value) }
    }

    // ---- lines ----
    fn line(&mut self, of: Of, t: Text, notes: &[String]) {
        let mut bits = t.0;
        let notes: Vec<&str> = notes.iter().map(String::as_str).filter(|n| !n.is_empty()).collect();
        if !notes.is_empty() { bits.push(Bit::Say(format!("  # {}", notes.join(", ")))); }
        self.out.lines.push(Line { of, bits });
    }
    fn put(&mut self, s: &Step, t: Text, notes: &[String]) { self.line(Of::Step(s.id), t, notes); }
    fn note(&mut self, s: &Step, why: &str) { self.out.lines.push(Line { of: Of::Step(s.id), bits: vec![Bit::Say(format!("# {}{why}", s.name))] }); }
    /// The name of a step where it says something that its line does not.
    fn title(&self, s: &Step, code: &str) -> String {
        let usual = s.usual_name();
        let own = s.name != usual && s.name.strip_prefix(usual).and_then(|r| r.strip_prefix(' ')).is_none_or(|n| n.parse::<u32>().is_err());
        if own && !code.contains(&self.words[&s.id]) && !code.contains(&self.quoted(s)) { s.name.replace('\n', " ") } else { String::new() }
    }
    /// How a step is called that has no variable.
    fn quoted(&self, s: &Step) -> String {
        let clean: String = s.name.to_lowercase().chars().filter(|c| !c.is_control() && !matches!(c, '"' | '\\' | '{' | '}')).collect();
        let twice = self.part.steps.iter().take_while(|o| o.id != s.id).any(|o| o.name.to_lowercase() == s.name.to_lowercase());
        if clean.trim().is_empty() || twice { format!("\"{}\"", self.words[&s.id]) } else { format!("\"{}\"", clean.trim()) }
    }

    fn all(&mut self) {
        (self.out, self.free) = (Script::default(), self.taken.clone());
        (self.vars, self.flats, self.call) = (vec![], HashMap::new(), BTreeMap::new());
        self.head();
        let (part, built) = (self.part, self.built);
        let mut before: &[Solid] = &[];
        for (s, d) in part.steps.iter().zip(&built.steps) {
            let (from, was, call) = (self.out.lines.len(), self.vars.clone(), self.call.clone());
            let now = Now { s, did: &d.did, before, after: &d.bodies };
            match &d.is {
                Is::Fine => if let Err(why) = self.step(now, d) {
                    self.out.lines.truncate(from);
                    (self.vars, self.call) = (was, call);
                    self.note(s, &format!(" is not in here: {why}"));
                    self.out.unsaid.push(s.id);
                    self.settle(now, &[]);
                },
                Is::Off => self.note(s, " is switched off"),
                Is::Later => self.note(s, " comes later"),
                Is::Waits(n) => { let n = part.step(*n).map_or("another step", |s| &s.name); self.note(s, &format!(" waits for {n}")); }
                Is::Fails(f) => self.note(s, &format!(" does not work: {}", f.why.english())),
                Is::Skipped => { self.note(s, " was left out for speed"); self.out.unsaid.push(s.id); }
            }
            before = &d.bodies;
        }
        self.out.out = self.vars.iter().map(|v| v.name.clone()).collect();
        self.out.holds = self.vars.iter().map(|v| (v.name.clone(), v.holds.clone())).collect();
        (self.out.calls, self.out.names) = (self.call.clone(), self.names.clone());
    }

    /// The name of the part, and its numbers with a name: those first that others are made of.
    fn head(&mut self) {
        let title = if self.part.name.trim().is_empty() { "Part" } else { self.part.name.trim() };
        self.out.lines.push(Line { of: Of::Head, bits: vec![Bit::Say(format!("# {}", title.replace('\n', " ")))] });
        let mut rows: Vec<(String, At, Text, String)> = vec![];
        for p in &self.part.params { let mut t = Text::default(); t.val(&self.live(At::Param(p.id.clone()), &p.v.0), 0); rows.push((p.id.clone(), At::Param(p.id.clone()), t, p.note.replace('\n', " "))); }
        for n in self.names.keys().filter(|n| !self.part.params.iter().any(|p| p.id == **n)) {
            let Some(at @ At::Step(id, Key(_, c))) = self.part.named(n) else { continue };
            let Some(con) = self.built.flats.get(&id).and_then(|f| f.plan.sketch.constraint(app_sketch::ConId::new(c))) else { continue };
            let mut t = Text::default();
            let v = match &con.text { Some(x) => self.live(at.clone(), x), None => Val::live(at.clone(), num(con.value), 3, con.value) };
            rows.push((n.clone(), at, t.val(&v, 0).clone(), String::new()));
        }
        // each only after all that it is made of
        let mut done: BTreeSet<String> = BTreeSet::new();
        let had = !rows.is_empty();
        while !rows.is_empty() {
            let i = rows.iter().position(|r| self.part.text(&r.1).is_none_or(|t| sums::names_in(&t).iter().all(|n| done.contains(n) || !self.names.contains_key(n) || *n == r.0))).unwrap_or(0);
            let (n, at, v, note) = rows.remove(i);
            let mut t = Text::of(format!("{}=", self.names[&n]));
            t.add(v);
            let of = match at { At::Step(id, _) => Of::Step(id), _ => Of::Param(n.clone()) };
            self.line(of, t, &[note.trim().to_string()]);
            done.insert(n);
        }
        if had || !self.part.steps.is_empty() { self.out.lines.push(Line { of: Of::Head, bits: vec![] }); }
    }

    // ---- places ----
    /// How far a flat place is from the middle of the space along `n`, said with the numbers it comes from.
    fn level(&self, on: &On, n: Vec3) -> Option<Val> {
        match on {
            On::Top | On::Front | On::Right => Some(Val::zero()),
            On::Plane(id) => {
                let s = self.part.step(*id)?;
                let Does::Plane(p) = &s.does else { return None };
                if p.how != Lies::Off || !self.n(s, "angle").none() { return None; }
                Some(self.level(&p.from, n)?.plus(&self.n(s, "d")))
            }
            On::Face(f) if f.copy == 0 => {
                let s = self.part.step(f.step)?;
                let did = &self.built.step(f.step)?.did;
                let (on, to) = match &s.does { Does::Extrude(e) => match &self.part.step(e.of)?.does { Does::Sketch(k) => (&k.on, &e.to), _ => return None }, Does::Simple(e) => (&e.on, &e.to), _ => return None };
                let base = did.frame?.z();
                let (lo, hi) = self.span(s, to, did);
                let z = match f.side { Side::Start(_) => lo, Side::End(_) => hi, _ => return None };
                Some(self.level(on, base)?.plus(&z).sign(base.dot(n) > 0.0))
            }
            On::Face(_) => None,
        }
    }
    fn place(&self, on: &On, f: Frame) -> Place {
        let l = f.origin().dot(f.z());
        Place { f, l: self.level(on, f.z()).filter(|v| (v.v - l).abs() < 1e-9 * (1.0 + l.abs())).unwrap_or_else(|| plain(l)) }
    }
    /// From where to where a pull goes along the normal of its place.
    fn span(&self, s: &Step, to: &To, did: &Did) -> (Val, Val) {
        let (lo, hi) = did.span.unwrap_or_default();
        let (h, up) = (self.n(s, "h"), !s.does.down());
        let start = self.n(s, "start").sign(up);
        let (lo, hi) = match to {
            To::Far => (Val::zero(), h.sign(up)),
            To::Both => { let h = if h.v < 0.0 { h.neg() } else { h }.half(); (h.clone().sign(!up), h.sign(up)) }
            To::Two(_) => (self.n(s, "h2").sign(!up), h.sign(up)),
            _ => return (if start.none() { plain(lo) } else { start }, plain(hi)),
        };
        if start.none() { (lo, hi) } else { (lo.plus(&start), hi.plus(&start)) }
    }
    /// Moves something that is drawn flat around the middle to where it belongs: `u`, `v` in the drawing, `w` above it.
    fn lay(&self, t: &mut Text, p: &Place, u: &Val, v: &Val, w: &Val) {
        let (n, zero) = (p.f.z(), Val::zero());
        if is(n, Vec3::Z) { return flat::at(t, u, v, &p.l.clone().plus(w)); }
        flat::at(t, u, v, w);
        if is(n, -Vec3::Z) { t.code(".rotate(X,180)"); flat::at(t, &zero, &zero, &p.l.clone().neg()); }
        else if is(n, -Vec3::Y) { t.code(".on(XZ)"); flat::at(t, &zero, &p.l.clone().neg(), &zero); }
        else if is(n, Vec3::Y) { t.code(".on(XZ).rotate(Z,180)"); flat::at(t, &zero, &p.l, &zero); }
        else if is(n, Vec3::X) { t.code(".on(YZ)"); flat::at(t, &p.l, &zero, &zero); }
        else if is(n, -Vec3::X) { t.code(".on(YZ).rotate(Z,180)"); flat::at(t, &p.l.clone().neg(), &zero, &zero); }
        else {
            let turn = n.y.atan2(n.x).to_degrees();
            t.code(format!(".rotate(Z,90).rotate(Y,{})", num(n.z.clamp(-1.0, 1.0).acos().to_degrees())));
            if turn.abs() > 1e-12 { t.code(format!(".rotate(Z,{})", num(turn))); }
            let o = p.f.origin();
            flat::at(t, &plain(o.x), &plain(o.y), &plain(o.z));
        }
    }
    /// Moves something by a length along a direction.
    fn along(&self, t: &mut Text, d: Vec3, by: &Val) {
        let c = axes(d).map(|k| if k.abs() < 1e-12 { Val::zero() } else if (k.abs() - 1.0).abs() < 1e-12 { by.clone().sign(k > 0.0) } else { plain(by.v * k) });
        flat::at(t, &c[0], &c[1], &c[2]);
    }
    /// `,at=[..]` for a flat place, unless it goes through the middle of the space.
    fn through(&self, t: &mut Text, p: &Place) {
        if p.l.none() { return; }
        let n = axes(p.f.z());
        let Some(k) = (0..3).find(|k| (n[*k].abs() - 1.0).abs() < 1e-12) else { t.code(format!(",at={}", point(p.f.origin()))); return };
        t.code(",at=[");
        for i in 0..3 { if i > 0 { t.code(","); } if i == k { t.val(&p.l.clone().sign(n[k] > 0.0), 0); } else { t.code("0"); } }
        t.code("]");
    }
    /// `,axis=..,at=..` for a line, as far as it takes that.
    fn about(&self, t: &mut Text, o: Vec3, d: Vec3) {
        if !is(d, Vec3::Z) { t.code(format!(",axis={}", dir(d))); }
        let p = foot(o, d);
        if p.norm() > 1e-9 { t.code(format!(",at={}", point(p))); }
    }

    // ---- bodies ----
    fn holder(&self, n: &Name) -> Option<&Var> { self.vars.iter().find(|v| v.holds.contains(n)) }
    fn solids<'b>(&self, v: &Var, all: &'b [Solid]) -> Vec<&'b Solid> { v.holds.iter().filter_map(|n| all.iter().find(|b| b.id == *n)).collect() }
    /// The variables with those of the bodies that have really changed.
    fn met(&self, now: Now<'_>, names: &[Name]) -> Say<Vec<String>> {
        let mut out: Vec<String> = vec![];
        let volume = |all: &[Solid], n: &Name| all.iter().find(|b| b.id == *n).map(|b| crate::run::amount(&b.body)).transpose();
        for only in [true, false] {
            for n in names {
                let Some(v) = self.holder(n) else { continue };
                let (a, b) = (volume(now.before, n).map_err(odd)?, volume(now.after, n).map_err(odd)?);
                let same = matches!((a, b), (Some(a), Some(b)) if (a - b).abs() <= 1e-9 * a.abs());
                if !(only && same) && !out.contains(&v.name) { out.push(v.name.clone()); }
            }
            if !out.is_empty() { break; }
        }
        Ok(out)
    }
    /// A name for a new body: its own, else the next free one.
    fn body_name(&mut self, like: Option<&str>) -> String {
        let first = !self.vars.iter().any(|v| v.name.starts_with('b')) && self.vars.is_empty();
        let base = like.map(ident);
        // the word that was put aside for a step is free where that step has no variable of its own
        let idle = |n: &String| !self.vars.iter().any(|v| v.name == *n) && self.words.iter().any(|(id, w)| w == n && !self.called.contains(id) && !self.again.contains(id) && !self.flats.contains_key(id));
        let n = match base { Some(n) if idle(&n) => n, Some(n) => spare(&self.free, &n), None if first && !self.out.lines.iter().any(|l| l.text().starts_with("b=")) => "b".into(), None => (2..).map(|i| format!("b{i}")).find(|n| !self.free.contains(n)).unwrap_or_default() };
        self.free.insert(n.clone());
        n
    }
    /// The name that a body made by this step has been given by hand.
    fn look(&self, now: Now<'_>) -> Option<&'a str> {
        let known: BTreeSet<Name> = self.vars.iter().flat_map(|v| v.holds.iter().copied()).collect();
        let mut own = now.after.iter().filter(|b| !known.contains(&b.id)).map(|b| b.id);
        let (one, more) = (own.next()?, own.next());
        if more.is_some() { return None; }
        self.part.bodies.get(&one).map(|l| l.name.as_str()).filter(|n| !n.trim().is_empty())
    }

    /// Bodies that are new belong to one of the variables the step has worked on, and what is gone is held by none.
    fn settle(&mut self, now: Now<'_>, by: &[String]) {
        let known: BTreeSet<Name> = self.vars.iter().flat_map(|v| v.holds.iter().copied()).collect();
        for b in now.after.iter().filter(|b| !known.contains(&b.id)) {
            let which = if by.len() < 2 { by.first().cloned() } else { by.iter().find(|n| self.vars.iter().find(|v| v.name == **n).is_some_and(|v| self.solids(v, now.before).iter().any(|o| within(b, o)))).or(by.last()).cloned() };
            let name = which.unwrap_or_else(|| self.body_name(None));
            match self.vars.iter_mut().find(|v| v.name == name) { Some(v) => v.holds.push(b.id), None => self.vars.push(Var { name, holds: vec![b.id] }) }
        }
        for v in &mut self.vars { v.holds.retain(|n| now.after.iter().any(|b| b.id == *n)); }
        self.vars.retain(|v| !v.holds.is_empty());
    }

    /// Whether new bodies can be said together. The language makes one body of those that reach into each other, where the part has them side by side.
    fn stay(&self, now: Now<'_>) -> Say<()> {
        let known: BTreeSet<Name> = self.vars.iter().flat_map(|v| v.holds.iter().copied()).collect();
        let own: Vec<&kern_occt::Body> = now.after.iter().filter(|b| !known.contains(&b.id) && !b.body.sheet).map(|b| &b.body).collect();
        let boxes = own.iter().map(|b| Occt.bounds(b).map(|b| b.inflate(1e-6))).collect::<KResult<Vec<_>>>().map_err(odd)?;
        if !(1..boxes.len()).any(|i| boxes[..i].iter().any(|b| b.intersects(&boxes[i]))) { return Ok(()); }
        let one = Occt.boolean(&Ctx::new(0, Cancel::default()), BoolOp::Union, &own[..1], &own[1..]).map_err(odd)?;
        if one.len() == own.len() { Ok(()) } else { Err("its bodies reach into each other, and the language would make one of them".into()) }
    }

    /// Writes what becomes of a new shape, and gives the variables it has changed. `many` says that the words stand for a list.
    fn blend(&mut self, now: Now<'_>, mut tool: Text, many: bool, how: &Blend, met: &[Name], notes: &mut Vec<String>) -> Say<Vec<String>> {
        let s = now.s;
        let mut vars = if matches!(how, Blend::New | Blend::Skin) { vec![] } else { self.met(now, met)? };
        // what is cut away to the last bit needs no line
        if matches!(how, Blend::Cut | Blend::Common) { let left: Vec<String> = vars.iter().filter(|n| self.vars.iter().any(|v| v.name == **n && v.holds.iter().any(|h| now.after.iter().any(|b| b.id == *h)))).cloned().collect(); vars = left; }
        let word = self.words[&s.id].clone();
        let own = self.called.contains(&s.id) || self.again.contains(&s.id) || vars.len() > 1 && *how != Blend::Join;
        // a second shape of the same step has no name
        if own && !self.call.contains_key(&s.id) {
            let mut t = Text::of(format!("{word}="));
            t.add(std::mem::replace(&mut tool, Text::of(word.clone())));
            let title = self.title(s, &word);
            self.put(s, t, &[std::mem::take(notes), vec![title]].concat());
        }
        self.call.entry(s.id).or_insert(word);
        let mut note = |w: &Self, t: &Text| { let code = Line { of: Of::Head, bits: t.0.clone() }.text(); let mut n = std::mem::take(notes); n.insert(0, w.title(s, &code)); n };
        if vars.is_empty() {
            if !matches!(how, Blend::New | Blend::Join | Blend::Skin) { return Err("it takes a whole body away".into()); }
            let name = self.body_name(self.look(now));
            let mut t = Text::of(format!("{name}="));
            if many && *how == Blend::New { self.stay(now)?; }
            if many && *how != Blend::Skin { t.code("union(").add(tool).code(")"); } else { t.add(tool); }
            let n = note(self, &t);
            self.put(s, t, &n);
            self.vars.push(Var { name: name.clone(), holds: vec![] });
            return Ok(vec![name]);
        }
        if *how == Blend::Join {
            // several bodies grow together
            let all: Vec<Name> = self.vars.iter().filter(|v| vars[1..].contains(&v.name)).flat_map(|v| v.holds.clone()).collect();
            let mut t = Text::of(format!("{}+=", vars[0]));
            if vars.len() > 1 { t.code(format!("[{},", vars[1..].join(","))).add(tool).code("]"); } else { t.add(tool); }
            let n = note(self, &t);
            self.put(s, t, &n);
            let gone = vars.split_off(1);
            self.vars.retain(|v| !gone.contains(&v.name));
            if let Some(v) = self.vars.iter_mut().find(|v| v.name == vars[0]) { v.holds.extend(all); }
            return Ok(vars);
        }
        for name in &vars {
            if *how == Blend::Common && self.vars.iter().find(|v| v.name == *name).is_some_and(|v| v.holds.iter().any(|h| !met.contains(h))) { return Err("it overlaps with only one of the bodies that are together here".into()); }
            let mut t = Text::of(format!("{name}{}", if *how == Blend::Cut { "-=" } else { "&=" }));
            t.add(tool.clone());
            let n = note(self, &t);
            self.put(s, t, &n);
        }
        Ok(vars)
    }

    // ---- selections ----
    /// Everything that a selection can speak of on these bodies.
    fn callable(&self, of: &[&Solid]) -> (Vec<Called>, Vec<u32>) {
        let (marks, passing) = marks(self.eng, self.part, &self.copied, of);
        (self.call.iter().filter_map(|(id, w)| Some(Called { step: *id, word: w.clone(), marks: marks.get(id)?.clone() })).collect(), passing)
    }
    /// Looks for words, once for each question.
    fn words(&mut self, now: Now<'_>, var: &Var, kind: u8, what: What, ask: impl FnOnce(&Look) -> Option<Words>) -> Say<Words> {
        let key = (now.s.id, var.name.clone(), kind);
        if !self.said.contains_key(&key) {
            let of = self.solids(var, now.before);
            let (called, passing) = self.callable(&of);
            let look = Look::new(&of, what, &called, &passing).map_err(odd)?;
            self.said.insert(key.clone(), ask(&look));
        }
        let w = self.said[&key].clone().ok_or_else(|| format!("there are no words for its {}", if what == What::Edges { "edges" } else { "faces" }))?;
        self.called.extend(w.of.iter().copied());
        Ok(w)
    }
    /// The numbers that edges or faces have where all bodies of a variable are counted through.
    fn counted(&self, var: &Var, all: &[Solid], what: What, on: &[(Name, Vec<usize>)]) -> Say<Vec<usize>> {
        let (mut at, mut out) = (0, vec![]);
        for b in self.solids(var, all) {
            for (n, l) in on { if *n == b.id { out.extend(l.iter().map(|i| i + at)); } }
            at += if what == What::Edges { b.body.edges().map_err(odd)?.len() } else { b.body.faces().map_err(odd)?.len() };
        }
        Ok(out)
    }
    /// The variables with the bodies in this list, in the order they were made.
    fn vars_of(&self, on: &[(Name, Vec<usize>)]) -> Vec<Var> { self.vars.iter().filter(|v| on.iter().any(|(n, _)| v.holds.contains(n))).cloned().collect() }
    /// A name for the step at the end of its call, where one is needed.
    fn called(&mut self, t: &mut Text, s: &Step) {
        let q = self.quoted(s);
        if self.called.contains(&s.id) { t.code(format!(",name={q}")); }
        self.call.insert(s.id, q);
    }

    // ---- the steps ----
    fn step(&mut self, now: Now<'_>, done: &Done) -> Say<()> {
        let s = now.s;
        let did = now.did;
        let zero = Val::zero();
        let mut notes = vec![];
        let by = match &s.does {
            Does::Sketch(k) => return self.sketch(s, k),
            // each part has its own file, so there the lines stand where they are now
            Does::Beside(_) => { self.note(s, ": lines of this part follow it in the app, here they are written as they are now"); return Ok(()); }
            Does::Image(q) => { self.note(s, &format!(" lies on {} to draw over", self.called_place(&q.on))); return Ok(()); }
            Does::Plane(p) if p.how != Lies::Off => { self.note(s, &format!(" is a flat place {}", match p.how { Lies::Three => "through three points", Lies::Touch => "that touches a round face", Lies::Midway => "halfway between two others", _ => "square to a line" })); return Ok(()); }
            Does::Axle(_) => { let (o, d) = *did.axes.first().ok_or("its place is gone")?; self.note(s, &format!(" is an axis through {} along {}", point(foot(o, d)), dir(d))); return Ok(()); }
            Does::Point(_) => { let p = *self.built.dots.get(&s.id).ok_or("its place is gone")?; self.note(s, &format!(" is a point at {}", point(p))); return Ok(()); }
            Does::Plane(p) => {
                let mut t = Text::default();
                t.say(format!("# {}: ", s.name)).val(&self.n(s, "d"), 0).say(format!(" mm from {}", self.called_place(&p.from)));
                let w = self.n(s, "angle");
                if !w.none() { t.say(", turned by ").val(&w, 0).say("°"); }
                self.out.lines.push(Line { of: Of::Step(s.id), bits: t.0.into_iter().map(|b| if let Bit::Code(c) = b { Bit::Say(c) } else { b }).collect() });
                return Ok(());
            }
            // what is led along it says how it runs
            Does::Bridge(q) => {
                let say = |t: &app_doc::steps::Tip| if t.edge.is_some() { "an edge".into() } else { self.part.step(t.of).map_or(String::new(), |s| s.name.clone()) };
                self.out.lines.push(Line { of: Of::Step(s.id), bits: vec![Bit::Say(format!("# {}: from the end of {} to that of {}", s.name, say(&q.a), say(&q.b)))] });
                return Ok(());
            }
            Does::Meet(q) => {
                let say = |p: &app_doc::steps::Party| match p { p if p.of != 0 => self.part.step(p.of).map_or(String::new(), |s| s.name.clone()), app_doc::steps::Party { by: Some(on), .. } => self.called_place(on), app_doc::steps::Party { with: Some(_), .. } => "a surface".into(), p if p.faces.len() == 1 => self.called_place(&On::Face(p.faces[0])), p => format!("{} faces", p.faces.len()) };
                self.out.lines.push(Line { of: Of::Step(s.id), bits: vec![Bit::Say(format!("# {}: where {} meets {}", s.name, say(&q.a), say(&q.b)))] });
                return Ok(());
            }
            Does::Curve(c) => {
                let mut t = Text::default();
                t.say(format!("# {}", s.name));
                if c.how == Bow::Formula { for (n, k) in s.laws() { t.say(format!("{} {} = {}", if n == "X" { ":" } else { "," }, n.to_lowercase(), k.0)); } t.say(", t from ").val(&self.n(s, "low"), 0).say(" to ").val(&self.n(s, "high"), 0); } else if !c.has_stops() { t.say(": ⌀").val(&self.n(s, "d"), 0); if c.d2.is_some() { t.say(" to ⌀").val(&self.n(s, "d2"), 0); } } else { t.say(format!(" through {} points", c.stops.len())); }
                self.out.lines.push(Line { of: Of::Step(s.id), bits: t.0.into_iter().map(|b| if let Bit::Code(c) = b { Bit::Say(c) } else { b }).collect() });
                return Ok(());
            }
            // edges of what is there already are its first or its last line
            Does::Loft(e) if !e.a.is_empty() || !e.b.is_empty() => {
                let mid: Vec<Rail> = e.through.iter().map(|k| Rail { of: *k, ..Default::default() }).collect();
                let all: Vec<(&Rail, Key)> = [(&e.a, Key("pull", 0))].into_iter().chain(mid.iter().map(|r| (r, Key("", 0)))).chain([(&e.b, Key("pull2", 0))]).filter(|r| !r.0.is_empty()).collect();
                let t = self.netted(now, &all, &[])?;
                if s.skin() { self.blended(now, t, false, &Blend::Skin, &mut notes)? } else {
                    let word = self.words[&s.id].clone();
                    let mut line = Text::of(format!("{word}="));
                    line.add(t);
                    self.put(s, line, &["its walls".into()]);
                    self.blended(now, Text::of(format!("sew({word},patch({word}))")), false, &e.result, &mut notes)?
                }
            }
            _ if s.skin() => { let t = self.skin(s, did)?; self.blended(now, t, did.shapes.len() > 1, &Blend::Skin, &mut notes)? }
            Does::Sheet(q) => return self.sheet(now, q),
            Does::Thicken(q) => self.thickened(now, q)?,
            Does::Meshed(q) => self.mesh_words(now, q)?,
            Does::Sew(q) => self.sewn(now, q)?,
            Does::Extend(_) => self.extended(now)?,
            Does::Patch(q) => self.patched(now, q)?,
            Does::Ruled(q) => self.stripped(now, q)?,
            Does::Span(q) => { let t = self.netted(now, &[(&q.a, Key("pull", 0)), (&q.b, Key("pull2", 0))], &q.along.iter().map(|r| (r, Key("", 0))).collect::<Vec<_>>())?; self.attached(now, t, q.sew)? }
            Does::Net(q) => {
                // as the engine takes them: two lines at least go the first way
                fn row<'a>(l: &'a [Rail], o: &[usize], k: &'static str) -> Vec<(&'a Rail, Key)> { o.iter().filter_map(|i| Some((l.get(*i)?, Key(k, *i as u32)))).collect() }
                let (mut a, mut b) = (row(&q.a, &did.order[0], "pull"), row(&q.b, &did.order[1], "pull2"));
                if a.len() < 2 { std::mem::swap(&mut a, &mut b); }
                let t = self.netted(now, &a, &b)?;
                self.attached(now, t, q.sew)?
            }
            Does::Match(q) => self.matched(now, q)?,
            Does::Untrim(_) => self.untrimmed(now)?,
            Does::Extrude(e) => {
                let frame = did.frame.ok_or("its sketch is gone")?;

                let p = self.place(self.sketch_on(e.of)?, frame);
                let many = did.shapes.len() > 1;
                let mut t = Text::of(self.flat(e.of, &did.shapes)?);
                let (lo, hi) = self.span(s, &e.to, did);
                let start = self.n(s, "start");
                match &e.to {
                    // the start stays readable: it is moved first, and then pulled as far as ever
                    To::Far if !start.none() => { self.along(&mut t, frame.z(), &lo); t.code(".extrude(").val(&self.n(s, "h").sign(!s.does.down()), 0).code(")"); }
                    To::Both | To::Through | To::Face(_) if !start.none() => { self.along(&mut t, frame.z(), &lo); t.code(".extrude(").val(&hi.minus(&lo), 0).code(")"); }
                    To::Both => { let h = self.n(s, "h"); t.code(".extrude(").val(&if h.v < 0.0 { h.neg() } else { h }, 0).code(",center=True)"); }
                    To::Two(_) => { self.along(&mut t, frame.z(), &lo); t.code(".extrude(").val(&hi.minus(&lo), 0).code(")"); }
                    _ => { t.code(".extrude(").val(&hi, 0).code(")"); }
                }
                match &e.to { To::Through => notes.push("all the way".into()), To::Face(f) => notes.push(format!("up to {}", self.called_place(&On::Face(*f)))), _ => {} }
                let taper = self.n(s, "taper");
                let many = many && taper.none();
                if !taper.none() {
                    if did.shapes.len() > 1 { let mut u = Text::of("union("); u.add(t).code(")"); t = u; }
                    let start = start.sign(!s.does.down());
                    let up = did.span.is_none_or(|x| x.1 > start.v);
                    t.code(".draft(").val(&taper, 0);
                    let pull = if up { frame.z() } else { -frame.z() };
                    if !is(pull, Vec3::Z) { t.code(format!(",pull={}", dir(pull))); }
                    self.through(&mut t, &if start.none() { p } else { Place { f: p.f.with_origin(p.f.origin() + p.f.z() * start.v), l: p.l.clone().plus(&start) } });
                    t.code(")");
                }
                self.blended(now, t, many, &e.result, &mut notes)?
            }
            Does::Simple(e) => { let p = self.place(&e.on, did.frame.ok_or("its place is gone")?); let t = self.prism(s, e, did, &p, &mut notes)?; self.blended(now, t, false, &e.result, &mut notes)? }
            Does::Solid(e) => {
                let p = self.place(&e.on, did.frame.ok_or("its place is gone")?);
                let (d, d2, h) = (self.n(s, "d"), self.n(s, "d2"), self.n(s, "h"));
                let mut t = Text::default();
                match e.shape {
                    Round3::Ball => { t.code("sphere(d=").val(&d, 0); }
                    Round3::Cone if (d.v - d2.v).abs() < 1e-6 => { t.code("cylinder(d=").val(&d, 0).code(",h=").val(&h, 0); }
                    Round3::Cone => { t.code("cone(").val(&d.half(), 0).code(",").val(&if d2.v < 0.0 { zero.clone() } else { d2.half() }, 0).code(",").val(&h, 0); }
                    Round3::Ring => { t.code("torus(").val(&d.half(), 0).code(",").val(&d2.half(), 0); }
                }
                t.code(")");
                self.lay(&mut t, &p, &self.n(s, "x"), &self.n(s, "y"), &self.n(s, "z"));
                self.blended(now, t, false, &e.result, &mut notes)?
            }
            Does::Clay(e) => {
                let c = did.forms.as_ref().ok_or("its cage is gone")?;
                let n = |v: f64| { let r = (v * 1e7).round() / 1e7 + 0.0; format!("{r}") };
                let list = |l: Vec<String>| format!("[{}]", l.join(","));
                let mut say = format!("form({},{}", list(c.points.iter().map(|p| list([p.x, p.y, p.z].map(n).to_vec())).collect()), list(c.faces.iter().map(|f| list(f.iter().map(u32::to_string).collect())).collect()));
                if !c.sharp.is_empty() { say += &format!(",sharp={}", list(c.sharp.iter().map(|((a, b), k)| if *k >= 0.999 { format!("[{a},{b}]") } else { format!("[{a},{b},{}]", n(*k)) }).collect())); }
                say.push(')');
                if let Some(m) = c.mirror { say += &format!(".symmetric({},at={})", list([m.normal.x, m.normal.y, m.normal.z].map(n).to_vec()), list([m.at.x, m.at.y, m.at.z].map(n).to_vec())); }
                let open = did.met.first().is_some_and(|m| m.0 == Blend::Skin);
                say += if open { ".surface()" } else { ".solid()" };
                self.blended(now, Text::of(say), false, if open { &Blend::Skin } else { &e.result }, &mut notes)?
            }
            Does::Letters(e) => {
                let t = self.written(s, e, did, &mut notes)?;
                self.blended(now, t, did.shapes.len() + did.letters.iter().map(|l| l.shapes.len()).sum::<usize>() > 1, &e.result, &mut notes)?
            }
            Does::Revolve(e) => {
                let (o, d) = *did.axes.first().ok_or("its axis is gone")?;
                let mut t = Text::of(self.flat(e.of, &did.shapes)?);
                let w = self.n(s, "angle");
                t.code(".revolve(").val(&if e.flip { w.neg() } else { w }, 0).code(format!(",axis={}", dir(d)));
                let p = foot(o, d);
                if p.norm() > 1e-9 { t.code(format!(",at={}", point(p))); }
                t.code(")");
                self.blended(now, t, did.shapes.len() > 1, &e.result, &mut notes)?
            }
            Does::Sweep(e) if self.is_put(s) => { let t = self.wound_up(s, e, did)?; self.blended(now, t, did.shapes.len() > 1, &e.result, &mut notes)? }
            Does::Sweep(e) => {
                let mut t = Text::of(self.flat(e.of, &did.shapes)?);
                let (path, f) = (did.way.as_ref().ok_or("its way is gone")?, did.frame.ok_or("its sketch is gone")?);
                led(&mut t, &f, &did.shapes, path)?;
                t.code(".sweep(path(");
                let long = way(path)?;
                if long.len() > 60 { t.0.push(Bit::Long(long)); } else { t.code(long); }
                t.code("))");
                self.blended(now, t, did.shapes.len() > 1, &e.result, &mut notes)?
            }
            Does::Loft(e) => {
                let mut t = Text::of("loft(");
                for (i, (id, q)) in e.through.iter().zip(&did.shapes).enumerate() { if i > 0 { t.code(","); } t.code(self.flat(*id, std::slice::from_ref(q))?); }
                t.code(if e.ruled { ",ruled=True)" } else { ")" });
                self.blended(now, t, false, &e.result, &mut notes)?
            }
            Does::File(q) => {
                let base = q.name.rsplit(['/', '\\']).next().unwrap_or_default().replace(['"', '\n'], "");
                let stem = base.rsplit_once('.').map_or(base.as_str(), |x| x.0).to_string();
                let (end, data) = if q.is_mesh() { ("obj", Arc::new(crate::run::mesh_text(&q.data).ok_or("its triangles are damaged")?)) } else { ("step", q.data.clone()) };
                let mut name = format!("{stem}.{end}");
                let mut k = 1;
                while self.out.files.get(&name).is_some_and(|d| *d != data) { k += 1; name = format!("{stem}-{k}.{end}"); }
                self.out.files.insert(name.clone(), data);
                self.blend(now, Text::of(format!("load(\"{name}\")")), false, &Blend::New, &[], &mut notes)?
            }
            // nor for what follows a face: that is what was cut away or added, as a finished shape
            Does::Project(e) if matches!(e.how, app_doc::steps::Print::Lines) => { self.note(s, " draws lines on the part, for which the language has no word"); self.settle(now, &[]); return Ok(()); }
            Does::Project(_) | Does::Rib(_) => {
                let made: Vec<kern_occt::Body> = self.built.tools.get(&s.id).ok_or("its shape is gone")?.iter().map(|t| t.body.clone()).collect();
                let data = Occt.write(&Ctx::new(0, Cancel::default()), Format::Step, &[Named { name: &s.name, bodies: &made }]).map_err(odd)?;
                let name = format!("{}.step", self.words[&s.id]);
                self.out.files.insert(name.clone(), Arc::new(String::from_utf8(data).map_err(|_| "its shape cannot be written")?));
                notes.push("a finished shape, its numbers are in its card".into());
                self.blended(now, Text::of(format!("load(\"{name}\")")), made.len() > 1, if s.cuts() { &Blend::Cut } else { &Blend::Join }, &mut notes)?
            }
            // the language has no word for a case, a board, a standard part or such gears, so their pieces come along as finished shapes
            Does::Case(_) | Does::Circuit(_) | Does::Norm(_) | Does::Morph(_) | Does::Gear(_) | Does::Shaft(_) | Does::Spring(_) | Does::Frame(_) | Does::Cabinet(_) | Does::Chest(_) | Does::Mould(_) => {
                let made: Vec<kern_occt::Body> = now.after.iter().filter(|b| b.id.step == s.id).map(|b| b.body.clone()).collect();
                let data = Occt.write(&Ctx::new(0, Cancel::default()), Format::Step, &[Named { name: &s.name, bodies: &made }]).map_err(odd)?;
                let name = format!("{}.step", self.words[&s.id]);
                self.out.files.insert(name.clone(), Arc::new(String::from_utf8(data).map_err(|_| "its shape cannot be written")?));
                notes.push("a finished shape, its numbers are in its card".into());
                self.blend(now, Text::of(format!("load(\"{name}\")")), false, &Blend::New, &[], &mut notes)?
            }
            Does::Plate(q) => {
                notes.push(format!("sheet of {} mm", num(self.n(s, "t").v)));
                let t = if matches!(q.form, app_doc::metal::Form::Rect) {
                    let p = self.place(&q.on, did.frame.ok_or("its place is gone")?);
                    let h = self.n(s, "t");
                    let mut t = Text::of("box(");
                    t.val(&self.n(s, "w"), 0).code(",").val(&self.n(s, "l"), 0).code(",").val(&h, 0).code(")");
                    self.lay(&mut t, &p, &self.n(s, "x"), &self.n(s, "y"), &if q.flip { h.neg() } else { Val::zero() });
                    t
                } else { let all: Vec<_> = did.prisms.iter().map(|p| &p.1).collect(); prisms(&all) };
                self.blend(now, t, did.prisms.len() > 1, &Blend::New, &[], &mut notes)?
            }
            // sides are said by the pieces they are made of: what they cut from the sheet, then the bends and what stands behind them
            Does::Flange(_) | Does::Hem(_) => {
                let mut by = vec![];
                for l in did.prisms.chunk_by(|a, b| a.0 == b.0 && a.1.how == b.1.how) {
                    let all: Vec<_> = l.iter().map(|p| &p.1).collect();
                    let mut notes = vec![if l[0].1.how == Blend::Cut { "cut free for the bends".to_string() } else { String::new() }];
                    by = self.blend(now, prisms(&all), l.len() > 1, &l[0].1.how, &[l[0].0], &mut notes)?;
                }
                by
            }
            // what a cap takes from its bar, then the caps themselves
            Does::Cap(_) => {
                for l in did.prisms.chunk_by(|a, b| a.0 == b.0) {
                    let all: Vec<_> = l.iter().map(|p| &p.1).collect();
                    self.blend(now, prisms(&all), l.len() > 1, &Blend::Cut, &[l[0].0], &mut vec!["made shorter for the caps".into()])?;
                }
                let made: Vec<kern_occt::Body> = now.after.iter().filter(|b| b.id.step == s.id).map(|b| b.body.clone()).collect();
                let data = Occt.write(&Ctx::new(0, Cancel::default()), Format::Step, &[Named { name: &s.name, bodies: &made }]).map_err(odd)?;
                let name = format!("{}.step", self.words[&s.id]);
                self.out.files.insert(name.clone(), Arc::new(String::from_utf8(data).map_err(|_| "its shape cannot be written")?));
                notes.push("a finished shape, its numbers are in its card".into());
                self.blend(now, Text::of(format!("load(\"{name}\")")), false, &Blend::New, &[], &mut notes)?
            }
            // the joints change many bodies at once, so these come along as they are afterwards
            Does::Joinery(q) => {
                let mut by: Vec<String> = vec![];
                for (i, id) in q.bodies.iter().enumerate() {
                    let Some(body) = now.after.iter().find(|b| b.id == *id) else { return Err("one of its boards is gone".into()) };
                    let Some(var) = self.vars.iter().find(|v| v.holds.contains(id)).filter(|v| v.holds.len() == 1).cloned() else { return Err("it joins one of several bodies that are together here".into()) };
                    if by.contains(&var.name) { continue; }
                    let data = Occt.write(&Ctx::new(0, Cancel::default()), Format::Step, &[Named { name: &s.name, bodies: std::slice::from_ref(&body.body) }]).map_err(odd)?;
                    let name = format!("{}-{}.step", self.words[&s.id], i + 1);
                    self.out.files.insert(name.clone(), Arc::new(String::from_utf8(data).map_err(|_| "its shape cannot be written")?));
                    self.put(s, Text::of(format!("{}=load(\"{name}\")", var.name)), &[self.title(s, ""), "with its joints, as a finished shape".into()]);
                    by.push(var.name);
                }
                by
            }
            Does::Banding(_) => { self.note(s, " is a band on edges of boards, which changes no shape"); self.settle(now, &[]); return Ok(()); }
            Does::Gusset(_) => { let all: Vec<_> = did.prisms.iter().map(|p| &p.1).collect(); self.blend(now, prisms(&all), all.len() > 1, &Blend::New, &[], &mut notes)? }
            // the language cannot bend something that is there, so the body comes along as it is afterwards
            Does::Fold(_) | Does::Convert(_) | Does::Stamp(_) => {
                let Some(body) = did.met.first().and_then(|m| m.1.first()).and_then(|n| now.after.iter().find(|b| b.id == *n)) else { return Err("its body is gone".into()) };
                let Some(var) = self.vars.iter().find(|v| v.holds.contains(&body.id)).filter(|v| v.holds.len() == 1).cloned() else { return Err("it works on one of several bodies that are together here".into()) };
                let data = Occt.write(&Ctx::new(0, Cancel::default()), Format::Step, &[Named { name: &s.name, bodies: std::slice::from_ref(&body.body) }]).map_err(odd)?;
                let name = format!("{}.step", self.words[&s.id]);
                self.out.files.insert(name.clone(), Arc::new(String::from_utf8(data).map_err(|_| "its shape cannot be written")?));
                self.put(s, Text::of(format!("{}=load(\"{name}\")", var.name)), &[self.title(s, ""), "as a finished shape".into()]);
                vec![var.name]
            }
            // measured on the bodies as they are, which the language cannot do, so they come along as they are afterwards
            Does::Plastic(_) => {
                let of: Vec<_> = did.worked.iter().flat_map(|w| &w.bodies).filter_map(|n| now.after.iter().find(|b| b.id == *n)).collect();
                let mut names = vec![];
                for (i, body) in of.iter().enumerate() {
                    let Some(var) = self.vars.iter().find(|v| v.holds.contains(&body.id)).filter(|v| v.holds.len() == 1).cloned() else { return Err("it works on one of several bodies that are together here".into()) };
                    let data = Occt.write(&Ctx::new(0, Cancel::default()), Format::Step, &[Named { name: &s.name, bodies: std::slice::from_ref(&body.body) }]).map_err(odd)?;
                    let name = format!("{}{}.step", self.words[&s.id], if i == 0 { String::new() } else { format!("_{}", i + 1) });
                    self.out.files.insert(name.clone(), Arc::new(String::from_utf8(data).map_err(|_| "its shape cannot be written")?));
                    self.put(s, Text::of(format!("{}=load(\"{name}\")", var.name)), &[self.title(s, ""), "as a finished shape".into()]);
                    names.push(var.name);
                }
                names
            }
            Does::Hole(h) => self.hole(now, h)?,
            Does::Round(q) => { let r = self.n(s, "r"); self.edged(now, "fillet", &r, None, q.smooth, q.vary.as_ref(), q.ends && !q.smooth && q.vary.is_none())? }
            Does::Chamfer(c) => { let r = self.n(s, "r"); let o = if c.angle.is_some() {
                    // the language knows two sizes only
                    let Some(v) = now.did.backs.first().copied().filter(|v| now.did.backs.iter().all(|o| (o - v).abs() < 1e-9)) else { return Err("its angle comes to a different size on each edge".into()) };
                    self.note(s, " has an angle, written as a second size");
                    Some(Val::plain(v))
                } else { c.other.as_ref().map(|_| self.n(s, "r2")) }; self.edged(now, "chamfer", &r, o, false, None, c.ends)? }
            Does::Shell(_) | Does::Draft(_) | Does::Erase(_) | Does::Swap(_) | Does::Push(_) | Does::Score(_) => self.faced(now)?,
            Does::Thread(q) => { if !q.real { self.note(s, " is only drawn, so nothing is cut"); return Ok(()); } self.wound(now)? }
            Does::Pattern(p) => {
                if p.other.iter().any(|o| !o.own.is_empty() && !p.skip.contains(&o.at)) { return Err("one of its copies has sizes of its own".into()); }
                // copies that are left out or lie elsewhere are said one by one
                let single = !p.skip.is_empty() || !p.other.is_empty();
                let there: Vec<(u32, u32)> = did.places.iter().skip(1).filter(|q| q.2).map(|q| q.0).collect();
                let many = |w: &Self, t: &mut Text| match &p.how {
                    how if single => {
                        let one = std::mem::take(t);
                        t.code("[");
                        for (k, (i, j)) in there.iter().enumerate() {
                            if k > 0 { t.code(","); }
                            t.add(one.clone());
                            let mut v = match how {
                                Array::Ring(_) => {
                                    if let Some((o, d)) = did.axes.first() { t.code(format!(".rotate({},{}", dir(*d), num(did.gap * *i as f64))); let p = foot(*o, *d); if p.norm() > 1e-9 { t.code(format!(",at={}", point(p))); } t.code(")"); }
                                    Vec3::ZERO
                                }
                                Array::Grid(_) => did.axes.first().map_or(Vec3::ZERO, |a| a.1 * (w.n(s, "gap").v * *i as f64)) + did.axes.get(1).map_or(Vec3::ZERO, |a| a.1 * (w.n(s, "gap2").v * *j as f64)),
                            };
                            if let Some(n) = p.other.iter().position(|o| o.at == (*i, *j)) { v = v + Vec3::new(w.nth(s, "x", n).v, w.nth(s, "y", n).v, w.nth(s, "z", n).v); }
                            if v.norm() > 0.0 { t.code(format!(".at({},{},{})", num(v.x), num(v.y), num(v.z))); }
                        }
                        t.code("]");
                    }
                    Array::Ring(r) => {
                        t.code(".around(").val(&w.n(s, "n"), 0);
                        if let Some((o, d)) = did.axes.first() { w.about(t, *o, *d); }
                        if r.turn.0.trim() != "360" { t.code(",deg=").val(&w.n(s, "turn"), 0); }
                        t.code(")[1:]");
                    }
                    Array::Grid(_) => {
                        let (n, m) = (w.n(s, "n"), w.n(s, "m"));
                        let (one, two) = (n.v > 1.5, m.v > 1.5);
                        let (a, b) = (did.axes.first().map_or(Vec3::X, |a| a.1), did.axes.get(1).map_or(Vec3::Y, |a| a.1));
                        let deep = one && a.z.abs() > 1e-12 || two && b.z.abs() > 1e-12;
                        t.code(".at([[");
                        for k in 0..if deep { 3 } else { 2 } {
                            if k > 0 { t.code(","); }
                            let mut v = zero.clone();
                            for (use_it, d, gap, i) in [(one, axes(a)[k], w.n(s, "gap"), "i"), (two, axes(b)[k], w.n(s, "gap2"), "j")] {
                                if !use_it || d.abs() < 1e-12 { continue; }
                                let mut x = Text::default();
                                if (d.abs() - 1.0).abs() > 1e-12 { x.code(format!("{}*", num(d.abs()))); }
                                x.val(&gap, 1).code(format!("*{i}"));
                                v = v.plus(&Val::words(x, 1, 1.0).sign(d > 0.0));
                            }
                            t.val(&v, 0);
                        }
                        t.code("]");
                        match (one, two) {
                            (true, true) => { t.code(" for j in range(").val(&m, 0).code(") for i in range(").val(&n, 0).code(")][1:]"); }
                            (_, false) => { t.code(" for i in range(1,").val(&n, 0).code(")]"); }
                            _ => { t.code(" for j in range(1,").val(&m, 0).code(")]"); }
                        }
                        t.code(")");
                    }
                };
                self.repeated(now, &p.what, &p.bodies, &many, true, false)?
            }
            Does::Mirror(m) => {
                let p = self.place(&m.about, did.frame.ok_or("its plane is gone")?);
                let one = |w: &Self, t: &mut Text| { let d = p.f.z(); t.code(format!(".mirror({}", dir(if axes(d).iter().sum::<f64>() < 0.0 { -d } else { d }))); w.through(t, &p); t.code(")"); };
                self.repeated(now, &m.what, &m.bodies, &one, false, m.join)?
            }
            Does::Combine(c) => self.combined(now, c)?,
            Does::Split(q) => return self.split(now, q),
            Does::Move(m) => self.moved(now, m)?,
            Does::Flex(q) => self.flexed(now, q)?,
        };
        let _ = done;
        self.settle(now, &by);
        Ok(())
    }
    fn blended(&mut self, now: Now<'_>, t: Text, many: bool, how: &Blend, notes: &mut Vec<String>) -> Say<Vec<String>> {
        let met = now.did.met.first().map(|m| m.1.clone()).unwrap_or_default();
        self.blend(now, t, many, how, &met, notes)
    }
    fn sketch_on(&self, id: u32) -> Say<&'a On> { match self.part.step(id).map(|s| &s.does) { Some(Does::Sketch(k)) => Ok(&k.on), _ => Err("its sketch is gone".into()) } }
    /// What a place is called in a remark.
    fn called_place(&self, on: &On) -> String {
        let step = |id: u32| self.part.step(id).map_or("another step", |s| &s.name).to_string();
        match on { On::Top => "Top".into(), On::Front => "Front".into(), On::Right => "Right".into(), On::Plane(id) => step(*id), On::Face(f) => format!("a face of {}", step(f.step)) }
    }
    /// The variable with these shapes of a sketch.
    fn flat(&self, id: u32, shapes: &[Shape]) -> Say<String> { self.flats.get(&id).and_then(|l| l.iter().find(|s| s.0 == shapes)).map(|s| s.1.clone()).ok_or_else(|| "its shapes are gone".into()) }

    /// A sketch: its sizes in a remark, and a variable for every choice of its shapes that a step has made.
    fn sketch(&mut self, s: &Step, k: &Sketch) -> Say<()> {
        let flat = self.built.flats.get(&s.id).ok_or("it is empty")?.clone();
        let mut sets: Vec<Vec<Shape>> = vec![];
        for (u, d) in self.part.steps.iter().zip(&self.built.steps).filter(|d| d.1.is == Is::Fine) {
            let mut add = |l: Vec<Shape>| if !l.is_empty() && !sets.contains(&l) { sets.push(l); };
            match &u.does {
                // it goes along the lines, not over a shape
                _ if u.skin() => {}
                Does::Sheet(q) if q.of == s.id => add(d.did.shapes.clone()),
                Does::Extrude(Extrude { of, .. }) | Does::Revolve(Revolve { of, .. }) | Does::Sweep(Sweep { of, .. }) if *of == s.id && !self.is_put(u) => add(d.did.shapes.clone()),
                Does::Loft(l) => for (id, q) in l.through.iter().zip(&d.did.shapes) { if *id == s.id { add(vec![q.clone()]); } },
                _ => {}
            }
        }
        let sk = &flat.plan.sketch;
        let say = |c: &Constraint| self.size(s.id, c);
        let z = Sizes { sketch: Some(sk), say: &say, used: Default::default() };
        let p = self.place(&k.on, flat.frame);
        let texts: Vec<Text> = sets.iter().map(|l| { let mut t = flat::shapes(&z, l); self.lay(&mut t, &p, &Val::zero(), &Val::zero(), &Val::zero()); t }).collect();
        // the sizes that no shape has said
        let used = z.used.borrow().clone();
        let mut t = Text::default();
        let rest: Vec<&Constraint> = sk.constraints().iter().filter(|c| c.kind.is_size() && !c.driven && !c.quiet && c.leader.is_none() && !used.contains(&c.id) && !sk.constraints().iter().any(|f| f.leader == Some(c.id) && used.contains(&f.id))).collect();
        // those with a name say most
        let (mut rest, own): (Vec<&Constraint>, Vec<&Constraint>) = rest.into_iter().partition(|c| c.name.is_some());
        rest.extend(own);
        for (i, c) in rest.iter().take(8).enumerate() {
            t.say(if i == 0 { ": " } else { ", " });
            // one that stands at the top has said its number there
            if let Some(n) = &c.name { t.say(if self.names.contains_key(n) { String::new() } else { format!("{n} ") }); }
            t.say(match c.kind { ConKind::Dia(_) => "⌀", ConKind::Rad(_) => "R", _ => "" });
            // a long sum says less than what it comes to
            let long = c.text.as_ref().is_some_and(|x| x.chars().count() > 14) && !c.name.as_ref().is_some_and(|n| self.names.contains_key(n));
            t.val(&if long { Val::live(At::Step(s.id, Key("size", c.id.number())), num((c.value * 100.0).round() / 100.0), 3, c.value) } else { self.size(s.id, c) }, 3);
            if matches!(c.kind, ConKind::Angle(..)) { t.say("°"); }
        }
        if rest.len() > 8 { t.say(", …"); }
        if !rest.is_empty() || texts.is_empty() {
            let mut bits = vec![Bit::Say(format!("# {}", s.name))];
            bits.extend(t.0.into_iter().filter(|b| !matches!(b, Bit::Say(t) if t.is_empty())).map(|b| if let Bit::Code(c) = b { Bit::Say(c) } else { b }));
            self.out.lines.push(Line { of: Of::Step(s.id), bits });
        }
        let mut names = vec![];
        for (i, (l, x)) in sets.into_iter().zip(texts).enumerate() {
            let name = if i == 0 { self.words[&s.id].clone() } else { let n = spare(&self.free, &format!("{}_{}", self.words[&s.id], i + 1)); self.free.insert(n.clone()); n };
            let mut t = Text::of(format!("{name}="));
            t.add(x);
            self.put(s, t, &[]);
            names.push((l, name));
        }
        self.flats.insert(s.id, names);
        Ok(())
    }

    /// A sweep whose shape the language puts at the beginning of the way: one that lies anywhere, a wire, or one that goes around an axis.
    fn is_put(&self, s: &Step) -> bool {
        let Does::Sweep(e) = &s.does else { return false };
        e.put || e.wire.is_some() || matches!(self.built.step(s.id).and_then(|d| d.did.way.as_ref()).map(|w| &w.segs[..]), Some([Seg3::Helix { .. }]))
    }
    fn wound_up(&self, s: &Step, e: &Sweep, did: &Did) -> Say<Text> {
        let (path, f) = (did.way.as_ref().ok_or("its way is gone")?, did.frame.ok_or("its shape is gone")?);
        let mut t = if e.wire.is_some() {
            let d = self.n(s, "d");
            let mut t = Text::default();
            let ring = |t: &mut Text, d: &Val| { t.code("circle(d=").val(d, 0).code(")"); };
            if e.wall.is_some() { t.code("("); ring(&mut t, &d); t.code("-"); ring(&mut t, &d.clone().minus(&self.n(s, "t").twice())); t.code(")"); } else { ring(&mut t, &d); }
            t
        } else {
            let flat = self.built.flats.get(&e.of).ok_or("its sketch is gone")?;
            let say = |c: &Constraint| self.size(e.of, c);
            flat::shapes(&Sizes { sketch: Some(&flat.plan.sketch), say: &say, used: Default::default() }, &did.shapes)
        };
        // Everything is said as the helix sees it, and the whole is put in its place afterwards. The language winds only to the right, so
        // a left one is the other half of it.
        let (home, left, round) = if let [Seg3::Helix { frame, pitch, .. }] = path.segs[..] { (frame, pitch < 0.0, true) } else { (Frame::WORLD, false, false) };
        let seen = |v: Vec3| { let v = home.dir_to_local(v); if left { Vec3::new(v.x, v.y, -v.z) } else { v } };
        let (start, ahead) = crate::run::path_end(path, false);
        let at = { let p = home.to_local(start); if left { Vec3::new(p.x, p.y, -p.z) } else { p } };
        // stood up in the plane through the axis, or as the language puts it: square to the way
        let through = e.axial && crate::run::curve::upright(path).is_some();
        let lay = if through { Frame::new(at, -Vec3::Y, Vec3::X) } else { faced(at, seen(ahead)) }.ok_or("its way has no direction")?;
        if e.wire.is_none() {
            let (x, y) = (lay.dir_to_local(seen(f.x())), lay.dir_to_local(seen(f.y())));
            if x.x * y.y - x.y * y.x < 0.0 { t.code(".rotate(X,180)"); }
            let turn = x.y.atan2(x.x).to_degrees();
            if turn.abs() > 1e-9 { t.code(format!(".rotate(Z,{})", num(turn))); }
            let o = lay.dir_to_local(seen(f.origin() - start));
            if o.x.hypot(o.y) > 1e-9 { flat::at(&mut t, &plain(o.x), &plain(o.y), &Val::zero()); }
        }
        if through { t.code(".rotate(X,90).at(").val(&self.n(self.part.step(e.along).ok_or("its way is gone")?, "d").half(), 0).code(",0,0)"); }
        if !round {
            t.code(".sweep(path(");
            let long = way(path)?;
            if long.len() > 60 { t.0.push(Bit::Long(long)); } else { t.code(long); }
            t.code("))");
            return Ok(t);
        }
        t.code(".sweep(helix(");
        self.helix(&mut t, e.along, path)?;
        t.code("))");
        if left { t.code(".mirror(Z)"); }
        stands(&mut t, &home);
        Ok(t)
    }
    /// The numbers of a helix, said with those of its step.
    fn helix(&self, t: &mut Text, id: u32, path: &Path) -> Say<()> {
        let Some(s) = self.part.step(id) else { return Err("its way is gone".into()) };
        let (Does::Curve(c), [Seg3::Helix { grow, .. }]) = (&s.does, &path.segs[..]) else { return Err("its way is gone".into()) };
        let n = |k| self.n(s, k);
        t.val(&n("d").half(), 0).code(",");
        if c.how == Bow::Spiral { t.code("0,").val(&n("n"), 0).code(",grow=").val(&n("pitch"), 0); return Ok(()); }
        if c.counted { t.val(&n("h"), 1).code("/").val(&n("n"), 3).code(",").val(&n("n"), 0); } else { t.val(&n("pitch"), 0).code(",").val(&n("h"), 1).code("/").val(&n("pitch"), 3); }
        if *grow == 0.0 { return Ok(()); }
        t.code(",grow=").val(&n("d2").minus(&n("d")), 1).code("/2/");
        if c.counted { t.val(&n("n"), 3); } else { t.val(&n("h"), 3).code("*").val(&n("pitch"), 3); }
        Ok(())
    }

    /// A shape that is drawn straight on a face.
    fn prism(&self, s: &Step, e: &Simple, did: &Did, p: &Place, notes: &mut Vec<String>) -> Say<Text> {
        let (lo, hi) = self.span(s, &e.to, did);
        let (low, tall) = if hi.v > lo.v { (lo.clone(), hi.minus(&lo)) } else { (hi.clone(), lo.minus(&hi)) };
        let both = matches!(e.to, To::Both);
        let (low, tall) = if both { (Val::zero(), { let h = self.n(s, "h"); if h.v < 0.0 { h.neg() } else { h } }) } else { (low, tall) };
        let mid = if both { ",center=True)" } else { ")" };
        let (d, l) = (self.n(s, "d"), self.n(s, "l"));
        let mut t = Text::default();
        match e.shape {
            Outline::Rect => {
                let r = did.shapes.first().and_then(|q| q.outer.iter().find_map(|p| if let app_sketch::Piece::Arc { r, .. } = p.1 { Some(r) } else { None }));
                let w = self.n(s, "w");
                match r {
                    None => { t.code("box(").val(&w, 0).code(",").val(&l, 0).code(",").val(&tall, 0).code(mid); }
                    Some(r) => { let own = self.n(s, "r"); let own = if (own.v - r).abs() < 1e-9 { own } else { plain(r) }; t.code("rect(").val(&w, 0).code(",").val(&l, 0).code(",r=").val(&own, 0).code(").extrude(").val(&tall, 0).code(mid); }
                }
            }
            Outline::Slot if l.v >= 1e-9 => { t.code("slot(").val(&l.plus(&d), 0).code(",").val(&d, 0).code(").extrude(").val(&tall, 0).code(mid); }
            _ => { t.code("cylinder(d=").val(&d, 0).code(",h=").val(&tall, 0).code(mid); }
        }
        match &e.to { To::Through => notes.push("all the way".into()), To::Face(f) => notes.push(format!("up to {}", self.called_place(&On::Face(*f)))), _ => {} }
        self.lay(&mut t, p, &self.n(s, "x"), &self.n(s, "y"), &low);
        Ok(t)
    }

    /// Letters: their outlines, which nobody wants to read, and what they say behind it.
    fn written(&self, s: &Step, e: &Letters, did: &Did, notes: &mut Vec<String>) -> Say<Text> {
        let none = |_: &Constraint| Val::zero();
        let z = Sizes { sketch: None, say: &none, used: Default::default() };
        let zero = Val::zero();
        let words = |t: Text| Line { of: Of::Head, bits: t.0 }.text();
        notes.push(format!("\"{}\"", self.part.say(&self.built.values, &e.words)?.trim().replace('\n', " / ")));
        let row = |mut all: Vec<Text>| {
            if all.len() == 1 { return all.remove(0); }
            let mut t = Text::of("[");
            t.0.push(Bit::Long(all.into_iter().map(words).collect::<Vec<_>>().join(",")));
            t.code("]");
            t
        };
        if did.letters.is_empty() {
            let mut t = if let [one] = &did.shapes[..] { flat::shapes(&z, std::slice::from_ref(one)) } else { row(did.shapes.iter().map(|q| flat::shapes(&z, std::slice::from_ref(q))).collect()) };
            let p = self.place(&e.on, did.frame.ok_or("its place is gone")?);
            self.lay(&mut t, &p, &zero, &zero, &zero);
            let h = self.n(s, "h");
            let up = h.v < 0.0 || !matches!(e.result, Blend::Cut | Blend::Common);
            t.code(".extrude(").val(&h.sign(up), 0).code(")");
            return Ok(t);
        }
        // on a round face each one is a straight prism, cut off by a piece of a turned shape on both sides
        let mut all = vec![];
        for l in &did.letters {
            let u = &l.under;
            let ring = Shape { outer: u.profile.outer.iter().zip(1..).filter_map(|(g, n)| Some((n, match g { Seg2::Line { a, b } => Piece::Line { a: *a, b: *b }, Seg2::Arc { a, b, center, ccw } => Piece::Arc { a: *a, b: *b, c: *center, r: a.dist(*center), left: *ccw, full: false }, _ => return None }))).collect(), holes: vec![] };
            for q in &l.shapes {
                let mut t = flat::shapes(&z, std::slice::from_ref(q));
                flat::at(&mut t, &zero, &zero, &plain(u.span.0));
                t.code(format!(".extrude({})", num(u.span.1 - u.span.0)));
                stands(&mut t, &l.frame);
                t.code("&").add(flat::shapes(&z, std::slice::from_ref(&ring))).code(format!(".revolve({})", num(u.angle.to_degrees())));
                stands(&mut t, &Frame::new(u.o, u.axis, u.profile.frame.x()).ok_or("its axis is gone")?);
                all.push(t);
            }
        }
        let one = all.len() == 1;
        let t = row(all);
        Ok(if one { t.in_brackets() } else { t })
    }

    fn hole(&mut self, now: Now<'_>, h: &Hole) -> Say<Vec<String>> {
        let s = now.s;
        let frame = now.did.frame.ok_or("its place is gone")?;
        let p = self.place(if h.of == 0 { &h.on } else { self.sketch_on(h.of)? }, frame);
        let q = screw(&h.screw);
        let missing = || "its screw is not in the table".to_string();
        let mut notes: Vec<String> = vec![];
        let d = match h.fit { Fit::Plain => self.n(s, "d"), Fit::Clear => plain(q.ok_or_else(missing)?.clear), Fit::Thread => plain(q.ok_or_else(missing)?.tap), Fit::Pipe => plain(now.did.drill.ok_or("it was not drilled")?.0), Fit::Insert => plain(q.and_then(|q| q.insert).ok_or_else(missing)?.0) };
        // it runs together: how wide it is where that ends, and how far down
        let runs = now.did.drill.filter(|(a, b, _)| (a - b).abs() > 1e-9);
        let d = match runs { Some((a, ..)) if h.small || h.fit == Fit::Pipe => plain(a), _ => d };
        if h.fit == Fit::Pipe { notes.push(format!("{} pipe thread", h.screw)); }
        if let (Some(q), true) = (q, !matches!(h.fit, Fit::Plain | Fit::Pipe)) { notes.push(match h.fit { Fit::Thread => format!("{} thread", q.name), Fit::Insert => format!("insert for {}", q.name), _ => q.name.into() }); }
        // how wide the seat is, and how deep: a pocket for the head or a cone
        let seat = match (&h.head, &h.fit) {
            (Head::None, _) | (_, Fit::Thread | Fit::Insert | Fit::Pipe) => None,
            (Head::Sunk, Fit::Plain) => Some((self.n(s, "seat"), self.n(s, "deep"))),
            (Head::Cone, Fit::Plain) => { let w = self.n(s, "seat"); let t = w.clone().minus(&d).half(); Some((w, t)) }
            (Head::Sunk, _) => q.map(|q| (plain(q.sunk.0), plain(q.sunk.1))),
            (Head::Cone, _) => q.map(|q| (plain(q.cone), plain(q.cone_deep(q.cone, d.v)))),
        };
        let lean = if h.fit == Fit::Plain { 90.0 } else { q.map_or(90.0, |q| q.lean()) };
        let deep = h.h.as_ref().map(|_| self.n(s, "h"));
        let met = now.did.met.first().map(|m| m.1.clone()).unwrap_or_default();
        let vars = self.met(now, &met)?;
        let spots: Vec<(Val, Val)> = if h.of == 0 { (0..h.spots.len()).map(|i| (self.nth(s, "x", i), self.nth(s, "y", i))).collect() } else { now.did.spots.iter().map(|p| (plain(p.x), plain(p.y))).collect() };
        let ring = h.circle.as_ref().map(|_| (self.n(s, "n"), self.n(s, "circle").half(), self.n(s, "turn")));
        let n = frame.z();
        if let ([one], false) = (&vars[..], self.again.contains(&s.id) || h.flip || runs.is_some()) && let Some(var) = self.vars.iter().find(|v| v.name == *one).cloned() && let Some(side) = self.side(now, &var, &p, h, &spots, ring.as_ref())? {
            let mut t = Text::of(format!("{one}.hole("));
            t.val(&d, 0).code(",at=");
            // which way the two numbers of a point go in the drawing
            let (a, b) = if is(n, -Vec3::Z) { (true, false) } else if is(n, Vec3::Y) || is(n, -Vec3::X) { (false, true) } else { (true, true) };
            let drawn = spots;
            let spots: Vec<(Val, Val)> = drawn.iter().map(|(u, v)| (u.clone().sign(a), v.clone().sign(b))).collect();
            let level = matches!(side, Drill::Face(_)).then(|| p.l.clone().sign(axes(n).iter().sum::<f64>() > 0.0));
            // a point has a third number where the face is not the outermost one
            let spot = |t: &mut Text, u: &Val, v: &Val| {
                t.code("[");
                match &level { Some(l) if n.x.abs() > 0.5 => { t.val(l, 0).code(",").val(u, 0).code(",").val(v, 0); } Some(l) if n.y.abs() > 0.5 => { t.val(u, 0).code(",").val(l, 0).code(",").val(v, 0); } Some(l) => { t.val(u, 0).code(",").val(v, 0).code(",").val(l, 0); } None => { t.val(u, 0).code(",").val(v, 0); } }
                t.code("]");
            };
            match &ring {
                None => { let many = spots.len() > 1; if many { t.code("["); } for (i, (u, v)) in spots.iter().enumerate() { if i > 0 { t.code(","); } spot(&mut t, u, v); } if many { t.code("]"); } }
                Some((k, r, turn)) => {
                    let start = if a && b { turn.clone() } else if a { turn.clone().neg() } else { plain(180.0).minus(turn) };
                    let points = |t: &mut Text| { t.code("ring(").val(k, 0).code(",").val(r, 0); if !start.none() { t.code(",start=").val(&start, 0); } t.code(")"); };
                    for (i, (u, v)) in spots.iter().enumerate() {
                        if i > 0 { t.code("+"); }
                        if level.is_none() && u.none() && v.none() { points(&mut t); continue; }
                        t.code("[");
                        let name = |c: &str| Val::words(Text::of(c), 3, 1.0);
                        let add = |x: &Val, c: &str| if x.none() { name(c) } else { x.clone().plus(&name(c)) };
                        spot(&mut t, &add(u, "u"), &add(v, "v"));
                        t.code(" for u,v in ");
                        points(&mut t);
                        t.code("]");
                    }
                }
            }
            if let Some(h) = &deep { t.code(",depth=").val(h, 0); }
            match (&seat, &h.head) { (Some((w, _)), Head::Cone) => { t.code(",csink=[").val(w, 0).code(format!(",{}]", num(lean))); } (Some((w, x)), _) => { t.code(",cbore=[").val(w, 0).code(",").val(x, 0).code("]"); } _ => {} }
            match side { Drill::Side(w) => if w != "top" { t.code(format!(",on={w}")); }, Drill::Face(w) => { t.code(format!(",on={}", w.expr)); } }
            self.called(&mut t, s);
            t.code(")");
            let code = Line { of: Of::Head, bits: t.0.clone() }.text();
            notes.insert(0, self.title(s, &code));
            self.put(s, t, &notes);
            // a drill has a tip of 118 degrees
            if let Some(h) = &deep { let mut t = Text::of(format!("{one}-=")); t.add(self.tip(&d)); self.spread(&mut t, &p, &drawn, ring.as_ref(), &h.clone().plus(&self.high(&d)).neg()); self.put(s, t, &["the tip of the drill".into()]); }
            return Ok(vec![one.clone()]);
        }
        // as a body of its own, which others can repeat
        let (mut t, mut parts) = (Text::default(), 1);
        let far = match &deep { Some(h) => h.clone(), None => plain(self.far(now, &p, h.flip)?) };
        let mut last = d.clone();
        match runs {
            None => { t.code("cylinder(d=").val(&d, 0).code(",h=").val(&far, 0).code(")"); flat::at(&mut t, &Val::zero(), &Val::zero(), &far.clone().neg()); }
            Some((a, b, down)) => {
                // `a` is how wide it is behind the seat
                let from = seat.as_ref().map_or(0.0, |s| s.1.v);
                t.code(format!("cone({},{},{})", num(b / 2.0), num(a / 2.0), num(down - from)));
                flat::at(&mut t, &Val::zero(), &Val::zero(), &plain(-down));
                last = plain(b);
                if from > 0.0 { t.code(format!("+cylinder(d={},h={})", num(a), num(from))); flat::at(&mut t, &Val::zero(), &Val::zero(), &plain(-from)); parts += 1; }
                // the drill goes on behind a pipe thread
                if h.fit == Fit::Pipe && far.v > down + 1e-6 { t.code(format!("+cylinder(d={},h={})", num(b), num(far.v - down))); flat::at(&mut t, &Val::zero(), &Val::zero(), &far.clone().neg()); parts += 1; }
            }
        }
        match (&seat, &h.head) {
            (Some((w, x)), Head::Cone) => { t.code("+cone(").val(&d.clone().half(), 0).code(",").val(&w.clone().half(), 0).code(",").val(x, 0).code(")"); flat::at(&mut t, &Val::zero(), &Val::zero(), &x.clone().neg()); parts += 1; }
            (Some((w, x)), _) => { t.code("+cylinder(d=").val(w, 0).code(",h=").val(x, 0).code(")"); flat::at(&mut t, &Val::zero(), &Val::zero(), &x.clone().neg()); parts += 1; }
            _ => {}
        }
        if deep.is_some() { t.code("+").add(self.tip(&last)); flat::at(&mut t, &Val::zero(), &Val::zero(), &far.clone().plus(&self.high(&last)).neg()); parts += 1; }
        let mut t = if parts > 1 { t.in_brackets() } else { t };
        if h.flip { t.code(".rotate(X,180)"); }
        self.spread(&mut t, &p, &spots, ring.as_ref(), &Val::zero());
        let many = spots.len() > 1 || ring.is_some();
        self.blend(now, t, many, &Blend::Cut, &met, &mut notes)
    }
    /// How high the tip of a drill is.
    fn high(&self, d: &Val) -> Val { let mut t = Text::default(); t.val(&d.clone().half(), 1).code("/tan(59)"); Val::words(t, 1, d.v / 2.0 / 59f64.to_radians().tan()) }
    fn tip(&self, d: &Val) -> Text { let mut t = Text::of("cone(0,"); t.val(&d.clone().half(), 0).code(",").val(&self.high(d), 0).code(")"); t }
    /// Puts copies of something to all places of a hole; `w` is its height above the drawing.
    fn spread(&self, t: &mut Text, p: &Place, spots: &[(Val, Val)], ring: Option<&(Val, Val, Val)>, w: &Val) {
        let zero = Val::zero();
        if let (None, [(u, v)]) = (ring, spots) { return self.lay(t, p, u, v, w); }
        t.code(".at(");
        match ring {
            None => { t.code("["); for (i, (u, v)) in spots.iter().enumerate() { if i > 0 { t.code(","); } t.code("[").val(u, 0).code(",").val(v, 0).code("]"); } t.code("]"); }
            Some((k, r, turn)) => for (i, (u, v)) in spots.iter().enumerate() {
                if i > 0 { t.code("+"); }
                let still = u.none() && v.none();
                if !still { t.code("["); let name = |c: &str| Val::words(Text::of(c), 3, 1.0); t.code("[").val(&if u.none() { name("u") } else { u.clone().plus(&name("u")) }, 0).code(",").val(&if v.none() { name("v") } else { v.clone().plus(&name("v")) }, 0).code("] for u,v in "); }
                t.code("ring(").val(k, 0).code(",").val(r, 0);
                if !turn.none() { t.code(",start=").val(turn, 0); }
                t.code(")");
                if !still { t.code("]"); }
            },
        }
        t.code(")");
        self.lay(t, p, &zero, &zero, w);
    }
    /// How far it is through everything, in round numbers.
    fn far(&self, now: Now<'_>, p: &Place, up: bool) -> Say<f64> {
        let mut far = 0.0f64;
        for b in now.before { let q = Occt.bounds(&b.body).map_err(odd)?; far = far.max(corners(&q).map(|c| (p.f.origin() - c).dot(p.f.z()) * if up { -1.0 } else { 1.0 }).fold(0.0, f64::max)); }
        Ok(((far + 1.0) / 10.0).ceil() * 10.0)
    }
    /// From where the language can drill it: from a side of the part, or from a face that has words.
    fn side(&mut self, now: Now<'_>, var: &Var, p: &Place, h: &Hole, spots: &[(Val, Val)], ring: Option<&(Val, Val, Val)>) -> Say<Option<Drill>> {
        let n = p.f.z();
        let Some(k) = [("top", Vec3::Z), ("bottom", -Vec3::Z), ("front", -Vec3::Y), ("back", Vec3::Y), ("right", Vec3::X), ("left", -Vec3::X)].iter().position(|s| is(s.1, n)) else { return Ok(None) };
        let of = self.solids(var, now.before);
        let mut all = Aabb3::EMPTY;
        for b in &of { all = all.union(Occt.bounds(&b.body).map_err(odd)?); }
        let l = p.f.origin().dot(n);
        // every hole has to begin in the material right below the place
        let mut at = vec![];
        for (u, v) in spots { match ring { None => at.push((u.v, v.v)), Some((k, r, w)) => for i in 0..k.v.round() as usize { let a = (w.v + 360.0 * i as f64 / k.v.round()).to_radians(); at.push((u.v + r.v * a.cos(), v.v + r.v * a.sin())); } } }
        let points: Vec<Vec3> = at.iter().map(|(x, y)| p.f.to_world(Vec3::new(*x, *y, 0.0))).collect();
        let step = n * 1e-4;
        for q in &points { let mut inside = false; for b in &of { inside |= Occt.contains(&b.body, *q - step).map_err(odd)? && !Occt.contains(&b.body, *q + step).map_err(odd)?; } if !inside { return Ok(None); } }
        let outside = corners(&all).map(|c| c.dot(n)).fold(f64::NEG_INFINITY, f64::max);
        if (outside - l).abs() < 1e-5 { return Ok(Some(Drill::Side(["top", "bottom", "front", "back", "right", "left"][k]))); }
        let On::Face(_) = &h.on else { return Ok(None) };
        // all faces in this plane that look the same way, if one of them has all the holes
        let (mut want, mut i) = (vec![], 0);
        for b in &of { for f in b.body.faces().map_err(odd)?.iter() { if let kern_script::kernel::FaceKind::Flat { normal } = f.kind && is(normal, n) && (f.mid.dot(n) - l).abs() < 1e-6 && points.iter().all(|q| f.bounds.inflate(1e-6).contains(*q)) { want.push(i); } i += 1; } }
        if want.is_empty() { return Ok(None); }
        want.truncate(1);
        Ok(self.words(now, var, 2, What::Faces, |look| look.exactly(want)).ok().map(Drill::Face))
    }

    /// Rounds and chamfers.
    fn edged(&mut self, now: Now<'_>, what: &str, r: &Val, other: Option<Val>, smooth: bool, vary: Option<&app_doc::steps::Vary>, ends: bool) -> Say<Vec<String>> {
        let mut by = vec![];
        for var in self.vars_of(&now.did.on) {
            let of = self.solids(&var, now.before);
            let want = self.counted(&var, now.before, What::Edges, &now.did.on)?;
            let more = goes_on(&of, &want, &self.solids(&var, now.after)).map_err(odd)?;
            let w = self.words(now, &var, 0, What::Edges, |look| { let on = look.set(want.iter().copied()); let never = look.all().less(&look.set(want.iter().chain(&more).copied())); look.say(&on, &never) })?;
            let mut t = Text::of(format!("{}.{what}(", var.name));
            t.val(r, 0);
            chosen(&mut t, &w, what == "fillet");
            if let Some(o) = &other {
                t.code(",d2=").val(o, 0);
                if (o.v - r.v).abs() > 1e-12 {
                    let on = self.counted(&var, now.before, What::Faces, &now.did.sides)?;
                    // it may not be the other side of any of these edges
                    let mut never: BTreeSet<usize> = BTreeSet::new();
                    let mut at = (0, 0);
                    for b in &of { let (e, f) = (b.body.edges().map_err(odd)?, b.body.faces().map_err(odd)?.len()); for i in &want { if let Some(e) = i.checked_sub(at.0).and_then(|i| e.get(i)) { let two = e.faces.map(|f| f + at.1); if two.iter().all(|f| on.contains(f)) { return Err("a face has the first size on one edge and the second on another, which the language says in two steps".into()); } never.extend(two); } } at = (at.0 + e.len(), at.1 + f); }
                    for f in &on { never.remove(f); }
                    let q = self.words(now, &var, 1, What::Faces, |look| look.say(&look.set(on.iter().copied()), &look.set(never)))?;
                    t.code(format!(",on={}", q.expr));
                }
            }
            if ends { t.code(",chain=False"); }
            if let Some(q) = vary {
                let (mut rims, mut open, mut from) = (false, false, 0);
                for b in &of {
                    let n = b.body.edges().map_err(odd)?.len();
                    let mine: Vec<usize> = want.iter().filter(|i| **i >= from && **i < from + n).map(|i| i - from).collect();
                    for c in kern_occt::courses(&b.body, &mine).map_err(odd)? { if c.closed { rims = true; } else { open = true; } }
                    from += n;
                }
                let to = self.n(now.s, "r2");
                if rims && open && (to.v - r.v).abs() > 1e-12 { return Err("its radius changes on rims and on edges with ends in one go, which the language says in two steps".into()); }
                let end = if open { &to } else { r };
                let mut by: Vec<(f64, usize)> = (0..q.by.len()).map(|i| (self.nth(now.s, "at", i).v, i)).collect();
                by.sort_by(|a, b| a.0.total_cmp(&b.0));
                t.code(",to=");
                if by.is_empty() { t.val(end, 0); } else {
                    t.code("[");
                    for (_, i) in by { t.code("[").val(&self.nth(now.s, "at", i), 2).code("/100,").val(&self.nth(now.s, "wide", i), 0).code("],"); }
                    t.code("[1,").val(end, 0).code("]]");
                }
                if q.soft { t.code(",ease=True"); }
            }
            if smooth { t.code(",smooth=True"); }
            self.called(&mut t, now.s);
            t.code(")");
            let title = self.title(now.s, &Line { of: Of::Head, bits: t.0.clone() }.text());
            self.put(now.s, t, &[title]);
            by.push(var.name);
        }
        Ok(by)
    }
    /// Hollow bodies, tilted walls, and faces that go.
    fn faced(&mut self, now: Now<'_>) -> Say<Vec<String>> {
        let (s, mut by) = (now.s, vec![]);
        for var in self.vars_of(&now.did.on) {
            let mut t = Text::of(format!("{}.", var.name));
            let on = self.counted(&var, now.before, What::Faces, &now.did.on)?;
            let mut pos = None;
            match &s.does {
                Does::Score(q) if q.of != 0 => {
                    let (f, (lo, hi)) = now.did.frame.zip(now.did.span).ok_or("its sketch is gone")?;
                    // one wall for each way that the lines form, or for each line where they branch
                    let all: Vec<(u32, Piece)> = now.did.shapes.iter().flat_map(|q| q.outer.iter().cloned()).collect();
                    let mut ways: Vec<Shape> = vec![];
                    for p in crate::shape::rows(&all).unwrap_or(all) {
                        match ways.last_mut() { Some(w) if !p.1.is_full() && w.outer.last().is_some_and(|l| l.1.end().dist(p.1.start()) < 1e-6) && (w.outer.len() < 2 || w.outer[0].1.start().dist(p.1.start()) > 1e-6) => w.outer.push(p), _ => ways.push(Shape { outer: vec![p], holes: vec![] }) }
                    }
                    let by = format!(").extrude({})", point(f.z() * (hi - lo)));
                    t.code(if ways.len() > 1 { "score([" } else { "score(" });
                    for (i, l) in self.lines(&f.with_origin(f.origin() + f.z() * lo), &ways)?.iter().enumerate() { if i > 0 { t.code(","); } t.add(l.clone()).code(&by[1..]); }
                    if ways.len() > 1 { t.code("]"); }
                }
                Does::Score(q) => {
                    t.code("score(");
                    if let Some(f) = now.did.frame { t.code(dir(f.z())); pos = Some(self.place(q.by.as_ref().ok_or("its plane is gone")?, f).l); }
                    else {
                        let other = self.vars_of(&now.did.sides).into_iter().next().ok_or("the surface that divides them is gone")?;
                        if q.with.is_some() && other.holds.len() == 1 { t.code(&other.name); }
                        else { let at = self.counted(&other, now.before, What::Faces, &now.did.sides)?; let w = self.words(now, &other, 1, What::Faces, |look| look.exactly(at))?; t.code(format!("{}.faces({})", other.name, w.text)); }
                    }
                }
                Does::Shell(_) => {
                    if var.holds.iter().any(|n| !now.did.on.iter().any(|o| o.0 == *n)) { return Err("it hollows only one of the bodies that are together here".into()); }
                    t.code("shell(").val(&self.n(s, "t"), 0);
                }
                Does::Erase(_) => { t.code("remove("); }
                Does::Push(_) => { t.code("offset(").val(&self.n(s, "d"), 0); }
                Does::Swap(q) => {
                    t.code("replace(");
                    if let (Some(by), Some(f)) = (&q.by, now.did.frame) { t.code("rect(1,1)"); let zero = Val::zero(); self.lay(&mut t, &self.place(by, f), &zero, &zero, &zero); }
                    else {
                        let other = self.vars_of(&now.did.sides).into_iter().next().ok_or("the face that takes their place is gone")?;
                        let at = self.counted(&other, now.before, What::Faces, &now.did.sides)?;
                        let w = self.words(now, &other, 1, What::Faces, |look| look.exactly(at))?;
                        t.code(format!("{}.faces({})", other.name, w.text));
                    }
                }
                _ => { t.code("draft(").val(&self.n(s, "angle"), 0); }
            }
            if !on.is_empty() { let w = self.words(now, &var, 0, What::Faces, |look| look.exactly(on))?; if matches!(s.does, Does::Erase(_)) { t.code(&w.text); } else { chosen(&mut t, &w, false); } }
            if let Some(l) = &pos { t.code(",pos=").val(l, 0); }
            if let (Does::Draft(q), Some(f)) = (&s.does, now.did.frame) { let p = self.place(&q.from, f); if !is(f.z(), Vec3::Z) { t.code(format!(",pull={}", dir(f.z()))); } self.through(&mut t, &p); }
            self.called(&mut t, s);
            t.code(")");
            let title = self.title(s, &Line { of: Of::Head, bits: t.0.clone() }.text());
            self.put(s, t, &[title]);
            by.push(var.name);
        }
        Ok(by)
    }

    /// Threads that are cut: a groove led along a helix, one for every face.
    fn wound(&mut self, now: Now<'_>) -> Say<Vec<String>> {
        let (s, mut by) = (now.s, vec![]);
        let of: Vec<Name> = now.did.on.iter().flat_map(|(n, l)| l.iter().map(move |_| *n)).collect();
        for (n, w) in of.iter().zip(&now.did.threads) {
            let name = self.holder(n).ok_or("its body is gone")?.name.clone();
            // the language winds only to the right, so a left one is the other half of it
            let helix = |w: &crate::thread::Winding| w.groove().and_then(|(p, path)| if let [Seg3::Helix { frame, r, pitch, turns, grow }] = path.segs[..] { Some((p, frame, r, pitch, turns, grow)) } else { None }).ok_or("it is too short");
            let (frame, (p, _, r, pitch, turns, grow)) = (helix(w)?.1, helix(&crate::thread::Winding { left: false, ..*w })?);
            // the language draws with x leading to the axis
            let l: Vec<String> = p.outer.iter().filter_map(|g| if let kern_script::kernel::Seg2::Line { a, .. } = g { Some(format!("[{},{}]", num(-a.x), num(-a.y))) } else { None }).collect();
            let mut t = Text::of(format!("{name}-=poly({}).sweep(helix({},{},{}{}))", l.join(","), num(r), num(pitch), num(turns), if grow == 0.0 { String::new() } else { format!(",grow={}", num(grow)) }));
            if w.left { t.code(".mirror(Y)"); }
            let f = crate::flat(frame.origin(), w.d);
            let o = f.to_local(frame.origin());
            let turn = frame.x().dot(f.y()).atan2(frame.x().dot(f.x())).to_degrees();
            if turn.abs() > 1e-9 { t.code(format!(".rotate(Z,{})", num(turn))); }
            self.lay(&mut t, &Place { f, l: plain(f.origin().dot(f.z())) }, &plain(o.x), &plain(o.y), &Val::zero());
            self.put(s, t, &[self.title(s, "")]);
            if !by.contains(&name) { by.push(name); }
        }
        Ok(by)
    }

    /// Copies of shapes and of whole bodies. `copy` writes where they go.
    fn repeated(&mut self, now: Now<'_>, what: &[u32], bodies: &[Name], copy: &dyn Fn(&Self, &mut Text), many: bool, join: bool) -> Say<Vec<String>> {
        let (mut by, mut k, mut notes): (Vec<String>, usize, Vec<String>) = (vec![], 0, vec![]);
        for id in what {
            let tools = self.built.tools.get(id).ok_or("what it repeats is gone")?;
            let groups: Vec<Blend> = tools.chunk_by(|a, b| a.how == b.how).map(|g| g[0].how.clone()).collect();
            let word = self.call.get(id).filter(|w| !w.starts_with('"') && groups.len() == 1).cloned().ok_or("what it repeats has no name of its own")?;
            if self.again.contains(&now.s.id) && what.len() > 1 { return Err("several shapes at once are repeated once more".into()); }
            let mut t = Text::of(word);
            copy(self, &mut t);
            let met = now.did.met.get(k).map(|m| m.1.clone()).unwrap_or_default();
            k += 1;
            let made = self.blend(now, t, many, &groups[0], &met, &mut notes)?;
            for n in made { if !by.contains(&n) { by.push(n); } }
        }
        let on: Vec<(Name, Vec<usize>)> = bodies.iter().map(|b| (*b, vec![])).collect();
        for var in self.vars_of(&on) {
            if var.holds.iter().any(|n| !bodies.contains(n)) { return Err("it repeats only one of the bodies that are together here".into()); }
            let mut t = Text::of(var.name.clone());
            copy(self, &mut t);
            let sheet = now.before.iter().any(|b| b.body.sheet && var.holds.contains(&b.id));
            if join && !sheet { let mut u = Text::of(format!("{}+=", var.name)); u.add(t); self.put(now.s, u, &[self.title(now.s, "")]); if !by.contains(&var.name) { by.push(var.name); } continue; }
            if many && !sheet { self.stay(now)?; }
            let name = self.body_name(self.look(now));
            let mut u = Text::of(format!("{name}="));
            if many && !sheet { u.code("union(").add(t).code(")"); } else { u.add(t); }
            self.put(now.s, u, &[self.title(now.s, "")]);
            self.vars.push(Var { name: name.clone(), holds: vec![] });
            by.push(name);
        }
        Ok(by)
    }

    /// Lines as words, one for each way they form.
    fn lines(&self, f: &Frame, shapes: &[Shape]) -> Say<Vec<Text>> {
        shapes.iter().map(|q| { let w = format!("path({})", way(&q.line(f))?); let mut t = Text::default(); if w.len() > 60 { t.0.push(Bit::Long(w)); } else { t.code(w); } Ok(t) }).collect()
    }
    /// A surface that lines leave behind them.
    fn skin(&self, s: &Step, did: &Did) -> Say<Text> {
        if let Does::Loft(e) = &s.does {
            let mut t = Text::of("loft(");
            for (i, (id, q)) in e.through.iter().zip(&did.shapes).enumerate() { if i > 0 { t.code(","); } for l in self.lines(&self.built.flats.get(id).ok_or("its sketch is gone")?.frame, std::slice::from_ref(q))? { t.add(l); } }
            t.code(if e.ruled { ",ruled=True)" } else { ")" });
            return Ok(t);
        }
        let mut f = did.frame.ok_or("its sketch is gone")?;
        let mut end = Text::default();
        match &s.does {
            Does::Extrude(e) => {
                let (lo, hi) = self.span(s, &e.to, did);
                f = f.with_origin(f.origin() + f.z() * lo.v);
                // how long it is, as it was said, and not as the difference of two places
                let (h, up) = (self.n(s, "h"), !s.does.down());
                let by = match &e.to {
                    To::Far => h.sign(up),
                    To::Both => if h.v < 0.0 { h.neg() } else { h }.sign(up),
                    To::Two(_) => h.plus(&self.n(s, "h2")).sign(up),
                    _ => hi.minus(&lo),
                };
                end.code(".extrude([");
                for (i, k) in axes(f.z()).into_iter().enumerate() { if i > 0 { end.code(","); } end.val(&if k.abs() < 1e-12 { Val::zero() } else if (k.abs() - 1.0).abs() < 1e-12 { by.clone().sign(k > 0.0) } else { plain(by.v * k) }, 0); }
                end.code("])");
            }
            Does::Revolve(e) => {
                let (o, d) = *did.axes.first().ok_or("its axis is gone")?;
                let w = self.n(s, "angle");
                end.code(".revolve(").val(&if e.flip { w.neg() } else { w }, 0).code(format!(",axis={}", dir(d)));
                let p = foot(o, d);
                if p.norm() > 1e-9 { end.code(format!(",at={}", point(p))); }
                end.code(")");
            }
            _ => {
                let path = did.way.as_ref().ok_or("its way is gone")?;
                end.code(".sweep(path(");
                let long = way(path)?;
                if long.len() > 60 { end.0.push(Bit::Long(long)); } else { end.code(long); }
                end.code("))");
            }
        }
        let all = self.lines(&f, &did.shapes)?;
        let one = all.len() == 1;
        let mut t = Text::default();
        for (i, l) in all.into_iter().enumerate() { t.code(if i > 0 { "," } else if one { "" } else { "[" }).add(l).add(end.clone()); }
        if !one { t.code("]"); }
        Ok(t)
    }
    /// Copies of faces, and flat shapes.
    fn sheet(&mut self, now: Now<'_>, q: &app_doc::steps::Sheet) -> Say<()> {
        let mut all = vec![];
        for var in self.vars_of(&now.did.on) {
            let on = self.counted(&var, now.before, What::Faces, &now.did.on)?;
            let w = self.words(now, &var, 0, What::Faces, |look| look.exactly(on))?;
            all.push(format!("{}.faces({}).surface()", var.name, w.text));
        }
        if q.of != 0 { all.push(format!("{}.surface()", self.flat(q.of, &now.did.shapes)?)); }
        let (d, one) = (self.n(now.s, "d"), all.len() == 1);
        let mut t = Text::default();
        for (i, w) in all.into_iter().enumerate() { t.code(if i > 0 { "," } else if one { "" } else { "[" }).code(w); if !d.none() { t.code(".offset(").val(&d, 0).code(")"); } }
        if !one { t.code("]"); }
        let by = self.blend(now, t, false, &Blend::Skin, &[], &mut vec![])?;
        self.settle(now, &by);
        Ok(())
    }
    fn thickened(&mut self, now: Now<'_>, q: &app_doc::steps::Thicken) -> Say<Vec<String>> {
        let (s, mut by, mut all) = (now.s, vec![], vec![]);
        for var in self.vars_of(&now.did.on) {
            if var.holds.iter().any(|n| !now.did.on.iter().any(|o| o.0 == *n)) { return Err("it takes only some of the surfaces that are together here".into()); }
            let t = self.n(s, "t");
            let mut w = Text::of(format!("{}.thicken(", var.name));
            w.val(&if q.stands == app_doc::steps::Stands::In { t.neg() } else { t }, 0).code(if q.stands == app_doc::steps::Stands::Middle { ",center=True)" } else { ")" });
            if matches!(q.result, Blend::New | Blend::Skin) {
                let mut t = Text::of(format!("{}=", var.name));
                t.add(w);
                self.put(s, t, &[self.title(s, "")]);
                by.push(var.name);
            } else { all.push(w); self.vars.retain(|v| v.name != var.name); }
        }
        if all.is_empty() { return Ok(by); }
        let many = all.len() > 1;
        let mut t = Text::default();
        for (i, w) in all.into_iter().enumerate() { t.code(if i > 0 { "," } else if many { "[" } else { "" }).add(w); }
        if many { t.code("]"); }
        self.blended(now, t, many, &q.result, &mut vec![])
    }
    /// Bent, twisted, tapered and stretched bodies.
    fn flexed(&mut self, now: Now<'_>, q: &app_doc::steps::Flex) -> Say<Vec<String>> {
        use app_doc::steps::{Axis, Flexing, Keeps, Stays};
        let (s, mut by) = (now.s, vec![]);
        let c = now.did.curled.clone().ok_or("its shape is gone")?;
        let (f, len) = (&c.flex.at, c.flex.len);
        let vars = self.vars_of(&now.did.on);
        // where the planes are along the axis, and where its line is
        let (o, z) = (f.origin(), f.z());
        let (from, upto) = (self.n(s, "from"), self.n(s, "upto"));
        let low = o.dot(z) + c.reach.min.z;
        let high = o.dot(z) + c.reach.max.z;
        let first = if z.cross(Vec3::X).norm() < 0.5 { Vec3::Z } else { Vec3::X };
        let usual = Frame::new(Vec3::ZERO, z, first).ok_or("its axis is gone")?.x();
        for var in &vars {
            if var.holds.iter().any(|n| !q.bodies.contains(n)) { return Err("it bends only some of the bodies that are together here".into()); }
            let mut t = Text::of(format!("{0}={0}.{1}(", var.name, match q.how { Flexing::Bend => "bend", Flexing::Twist => "twist", Flexing::Taper => "taper", Flexing::Stretch => "stretch" }));
            match q.how {
                Flexing::Bend | Flexing::Twist => { t.val(&self.n(s, "turn"), 0); }
                Flexing::Taper if q.one => { t.code("[").val(&self.n(s, "wide").percent(), 0).code(",1]"); }
                Flexing::Taper => { t.val(&self.n(s, "wide").percent(), 0); }
                Flexing::Stretch => {
                    let more = self.n(s, "more");
                    if more.is_plain() { t.code(num(1.0 + more.v / len)); } else { t.code("1+").val(&more, 2).code(format!("/{}", num(len))); }
                }
            }
            if !is(z, Vec3::Z) { t.code(format!(",axis={}", dir(z))); }
            if (q.how == Flexing::Bend || q.how == Flexing::Taper && q.one) && !is(f.x(), usual) { t.code(format!(",to={}", dir(f.x()))); }
            if !(from.none() && upto.none() && vars.len() == 1) { t.code(",span=[").val(&plain(low).plus(&from), 0).code(",").val(&plain(high).minus(&upto), 0).code("]"); }
            let middle = matches!(q.axis, Axis::X | Axis::Y | Axis::Z) && (q.how != Flexing::Bend || q.keeps == Keeps::Middle) && vars.len() == 1;
            if !middle && q.how != Flexing::Stretch { t.code(format!(",at={}", point(foot(o, z)))); }
            match q.stays { Stays::Start => {} Stays::Middle => { t.code(",hold=\"middle\""); } Stays::End => { t.code(",hold=\"end\""); } }
            t.code(")");
            let note = self.title(s, "");
            self.put(s, t, &[note]);
            by.push(var.name.clone());
        }
        Ok(by)
    }
    /// Work on triangles.
    fn mesh_words(&mut self, now: Now<'_>, q: &app_doc::steps::Meshed) -> Say<Vec<String>> {
        use app_doc::steps::Netting;
        let (s, mut by) = (now.s, vec![]);
        let vars = self.vars_of(&now.did.on);
        for var in &vars {
            if var.holds.iter().any(|n| !now.did.on.iter().any(|o| o.0 == *n)) { return Err("it takes only some of the bodies that are together here".into()); }
            let mut t = Text::of(format!("{}=", var.name));
            let mut notes = vec![self.title(s, "")];
            if q.act == Netting::Solid {
                if vars.len() > 1 { return Err("it makes solids of several meshes at once".into()); }
                let made: Vec<kern_occt::Body> = self.built.tools.get(&s.id).ok_or("its shape is gone")?.iter().map(|t| t.body.clone()).collect();
                let data = Occt.write(&Ctx::new(0, Cancel::default()), Format::Step, &[Named { name: &s.name, bodies: &made }]).map_err(odd)?;
                let name = format!("{}.step", self.words[&s.id]);
                self.out.files.insert(name.clone(), Arc::new(String::from_utf8(data).map_err(|_| "its shape cannot be written")?));
                notes.push("a finished shape, made of the triangles".into());
                t.code(format!("load(\"{name}\")"));
            } else {
                t.code(format!("{}.{}(", var.name, match q.act { Netting::Make => "mesh", Netting::Mend => "repair", Netting::Fewer => "reduce", _ => "smooth" }));
                let mut first = true;
                for (k, name) in [("off", "off="), ("n", ""), ("holes", "holes="), ("much", ""), ("keep", "keep="), ("most", "most=")] {
                    if !s.numbers().iter().any(|n| n.0.0 == k) { continue; }
                    let v = self.n(s, k);
                    t.code(if first { "" } else { "," }).code(name).val(&if k == "much" { v.percent() } else { v }, 0);
                    first = false;
                }
                if q.act == Netting::Mend && q.crumbs { t.code(if first { "loose=True" } else { ",loose=True" }); }
                t.code(")");
            }
            self.put(s, t, &notes);
            by.push(var.name.clone());
        }
        Ok(by)
    }
    /// Surfaces that go on.
    fn extended(&mut self, now: Now<'_>) -> Say<Vec<String>> {
        let (s, mut by) = (now.s, vec![]);
        for var in self.vars_of(&now.did.on) {
            let on: Vec<_> = now.did.on.iter().filter(|o| var.holds.contains(&o.0)).collect();
            let all = on.iter().all(|o| o.1.is_empty());
            if if all { on.len() < var.holds.len() } else { on.iter().any(|o| o.1.is_empty()) } { return Err("it takes only some of the surfaces that are together here".into()); }
            let mut t = Text::of(format!("{0}={0}.extend(", var.name));
            t.val(&self.n(s, "d"), 0);
            if !all {
                let want = self.counted(&var, now.before, What::Edges, &now.did.on)?;
                let w = self.words(now, &var, 0, What::Edges, |look| look.exactly(want))?;
                chosen(&mut t, &w, false);
            }
            t.code(")");
            self.put(s, t, &[self.title(s, "")]);
            by.push(var.name);
        }
        Ok(by)
    }
    /// `t=sew(t,ruled(t.edges(top),10))` for every surface with a strip, or the strip alone.
    fn stripped(&mut self, now: Now<'_>, q: &app_doc::steps::Ruled) -> Say<Vec<String>> {
        let s = now.s;
        let of = self.vars_of(&now.did.on);
        let mut ends = Text::default();
        ends.code(",").val(&self.n(s, "d"), 0);
        let angle = self.n(s, "angle");
        if !angle.none() { ends.code(",angle=").val(&angle, 0); }
        if q.dir.is_some() { ends.code(format!(",along={}", dir(now.did.axes.first().ok_or("its direction is gone")?.1))); }
        ends.code(if q.other { ",other=True)" } else { ")" });
        let mut all = vec![];
        for var in &of {
            let on: Vec<_> = now.did.on.iter().filter(|o| var.holds.contains(&o.0)).collect();
            let whole = on.iter().all(|o| o.1.is_empty());
            let solids = self.solids(var, now.before);
            // each surface takes only strips on its open edges
            let open = |b: &Solid, e: &[usize]| b.body.sheet && b.body.edges().is_ok_and(|l| e.iter().all(|i| l.get(*i).is_some_and(|e| e.faces[0] == e.faces[1])));
            let sewn: Vec<bool> = on.iter().map(|o| q.sew && solids.iter().any(|b| b.id == o.0 && open(b, &o.1))).collect();
            let sew = sewn.contains(&true);
            if sew && (on.len() < var.holds.len() || sewn.contains(&false)) || if whole { on.len() < var.holds.len() } else { on.iter().any(|o| o.1.is_empty()) } { return Err("it takes only some of the surfaces that are together here".into()); }
            let rim = if whole { var.name.clone() } else {
                let want = self.counted(var, now.before, What::Edges, &now.did.on)?;
                let w = self.words(now, var, 0, What::Edges, |look| look.exactly(want))?;
                format!("{}.edges({})", var.name, if w.text == "all" { "" } else { &w.text })
            };
            all.push((var.name.clone(), sew, rim));
        }
        if let [(_, false, rim)] = &all[..] {
            let mut t = Text::of(format!("ruled({rim}"));
            t.add(ends);
            return self.blended(now, t, false, &Blend::Skin, &mut vec![]);
        }
        if all.is_empty() || all.iter().any(|a| !a.1) { return Err("it stands on several bodies at once".into()); }
        for (name, _, rim) in &all {
            let mut t = Text::of(format!("{name}=sew({name},ruled({rim}"));
            t.add(ends.clone()).code(")");
            self.put(s, t, &[self.title(s, "")]);
        }
        Ok(all.into_iter().map(|a| a.0).collect())
    }
    /// `t=sew(t,patch(t.edges(top)))`, or the patch alone.
    fn patched(&mut self, now: Now<'_>, q: &app_doc::steps::Patch) -> Say<Vec<String>> {
        let s = now.s;
        let of = self.vars_of(&now.did.on);
        let (mut rims, mut joins): (Vec<String>, Vec<Joint>) = (vec![], vec![]);
        for var in &of {
            let on: Vec<_> = now.did.on.iter().filter(|o| var.holds.contains(&o.0)).collect();
            let all = on.iter().all(|o| o.1.is_empty());
            if q.sew && on.len() < var.holds.len() || if all { on.len() < var.holds.len() } else { on.iter().any(|o| o.1.is_empty()) } { return Err("it takes only some of the surfaces that are together here".into()); }
            let mine: Vec<_> = now.did.joins.iter().filter(|o| var.holds.contains(&o.0)).collect();
            let kinds: Vec<Joint> = [Joint::Touch, Joint::Flow, Joint::Bend].into_iter().filter(|j| mine.iter().any(|o| o.2 == *j)).collect();
            if all && kinds.len() < 2 { rims.push(var.name.clone()); joins.push(kinds.into_iter().next().unwrap_or(Joint::Touch)); continue; }
            for j in kinds {
                let own: Vec<(Name, Vec<usize>)> = mine.iter().filter(|o| o.2 == j).map(|o| (o.0, o.1.clone())).collect();
                let want = self.counted(var, now.before, What::Edges, &own)?;
                let w = self.words(now, var, joins.len() as u8, What::Edges, |look| look.exactly(want))?;
                rims.push(format!("{}.edges({})", var.name, if w.text == "all" { "" } else { &w.text }));
                joins.push(j);
            }
        }
        let first = of.first().ok_or("its surfaces are gone")?.name.clone();
        let sewn = q.sew && of.iter().any(|v| self.solids(v, now.before).iter().any(|b| b.body.sheet));
        let mut t = Text::default();
        if sewn { t.code(format!("{first}=")).code(format!("sew({},", of.iter().map(|v| v.name.as_str()).collect::<Vec<_>>().join(","))); }
        t.code(format!("patch({}", rims.join(",")));
        let one = joins.windows(2).all(|w| w[0] == w[1]);
        match joins.first() {
            Some(Joint::Touch) | None if one => {}
            Some(Joint::Flow) if one => { t.code(",smooth=True"); }
            Some(j) if one => { t.code(format!(",join=\"{}\"", joint(j))); }
            _ => { t.code(format!(",join=[{}]", joins.iter().map(|j| format!("\"{}\"", joint(j))).collect::<Vec<_>>().join(","))); }
        }
        if !now.did.leads.is_empty() {
            let many = now.did.leads.len() > 1;
            t.code(if many { ",through=[" } else { ",through=" });
            for (i, p) in now.did.leads.iter().enumerate() {
                if i > 0 { t.code(","); }
                let w = format!("path({})", way(p)?);
                if w.len() > 60 { t.0.push(Bit::Long(w)); } else { t.code(w); }
            }
            if many { t.code("]"); }
        }
        if q.follows() && q.bulge.0 != "100" { t.code(",bulge=").val(&self.n(s, "bulge"), 2).code("/100"); }
        t.code(if sewn { "))" } else { ")" });
        if !sewn { return self.blended(now, t, false, &Blend::Skin, &mut vec![]); }
        self.put(s, t, &[self.title(s, "")]);
        self.vars.retain(|v| v.name == first || !of.iter().any(|o| o.name == v.name));
        Ok(vec![first])
    }
    /// The lines of a surface, in the order in which the step took them: edges of bodies, or paths. `on` and `leads` say how many of each
    /// kind were there before.
    fn rails(&mut self, now: Now<'_>, l: &[(&Rail, Key)], (on, leads): (&mut usize, &mut usize)) -> Say<Vec<Text>> {
        let mut out = vec![];
        for (r, _) in l {
            if r.edges.is_empty() {
                let p = now.did.leads.get(*leads).ok_or("its line is gone")?;
                *leads += 1;
                let w = format!("path({})", way(p)?);
                let mut t = Text::default();
                if w.len() > 60 { t.0.push(Bit::Long(w)); } else { t.code(w); }
                out.push(t);
                continue;
            }
            let one = now.did.on.get(*on..=*on).ok_or("its edges are gone")?;
            *on += 1;
            let var = self.vars_of(one).into_iter().next().ok_or("its body is gone")?;
            let want = self.counted(&var, now.before, What::Edges, one)?;
            let w = self.words(now, &var, *on as u8, What::Edges, |look| look.exactly(want))?;
            out.push(Text::of(format!("{}.edges({})", var.name, if w.text == "all" { "" } else { &w.text })));
        }
        Ok(out)
    }
    /// `blend(a.edges(top),b.edges(bottom),along=…)`. Each line comes with the place of its pull.
    fn netted(&mut self, now: Now<'_>, a: &[(&Rail, Key)], b: &[(&Rail, Key)]) -> Say<Text> {
        let (mut on, mut leads) = (0, 0);
        let (across, along) = (self.rails(now, a, (&mut on, &mut leads))?, self.rails(now, b, (&mut on, &mut leads))?);
        let mut t = Text::of("blend(");
        for (i, l) in across.into_iter().enumerate() { if i > 0 { t.code(","); } t.add(l); }
        if !along.is_empty() {
            let many = along.len() > 1;
            t.code(if many { ",along=[" } else { ",along=" });
            for (i, l) in along.into_iter().enumerate() { if i > 0 { t.code(","); } t.add(l); }
            if many { t.code("]"); }
        }
        // the first and the last of each family say how they go over
        let s = now.s;
        let ends: Vec<(&Rail, Key, bool)> = [(a, true), (b, false)].into_iter().flat_map(|(l, across)| l.first().into_iter().chain(l.last()).map(move |r| (r.0, r.1, across))).collect();
        let how = |r: &Rail| if r.edges.is_empty() { Joint::Touch } else { r.how.clone() };
        let usual = |r: &Rail, across: bool| if across && !r.edges.is_empty() { Joint::Bend } else { Joint::Touch };
        let count = |odd: &dyn Fn(&(&Rail, Key, bool)) -> bool| if !ends.iter().any(odd) { 0 } else if ends.iter().any(|e| !e.2 && odd(e)) { 4 } else { 2 };
        let n = count(&|e| how(e.0) != usual(e.0, e.2));
        if n > 0 { t.code(format!(",join=[{}]", ends[..n].iter().map(|e| format!("\"{}\"", joint(&how(e.0)))).collect::<Vec<_>>().join(","))); }
        let n = count(&|e| how(e.0) != Joint::Touch && e.0.pull.0 != "100");
        if n > 0 {
            t.code(",strength=[");
            for (i, e) in ends[..n].iter().enumerate() { if i > 0 { t.code(","); } if how(e.0) == Joint::Touch { t.code("1"); } else { t.val(&self.nth(s, e.1.0, e.1.1 as usize), 2).code("/100"); } }
            t.code("]");
        }
        t.code(")");
        Ok(t)
    }
    /// A new surface alone, or sewn to those whose open edges it stands on.
    fn attached(&mut self, now: Now<'_>, what: Text, sew: bool) -> Say<Vec<String>> {
        let s = now.s;
        let open: Vec<(Name, Vec<usize>)> = now.did.on.iter().filter(|(n, e)| now.before.iter().any(|b| b.id == *n && b.body.sheet && b.body.edges().is_ok_and(|l| e.iter().all(|i| l.get(*i).is_some_and(|e| e.faces[0] == e.faces[1]))))).cloned().collect();
        let of = self.vars_of(&open);
        if !sew || of.is_empty() { return self.blended(now, what, false, &Blend::Skin, &mut vec![]); }
        if of.iter().any(|v| v.holds.iter().any(|h| !open.iter().any(|o| o.0 == *h))) { return Err("it takes only some of the surfaces that are together here".into()); }
        let first = of[0].name.clone();
        let mut t = Text::of(format!("{first}=sew({},", of.iter().map(|v| v.name.as_str()).collect::<Vec<_>>().join(",")));
        t.add(what).code(")");
        self.put(s, t, &[self.title(s, "")]);
        self.vars.retain(|v| v.name == first || !of.iter().any(|o| o.name == v.name));
        Ok(vec![first])
    }
    /// `a=a.match(b.edges(top),bottom)`
    fn matched(&mut self, now: Now<'_>, q: &app_doc::steps::Match) -> Say<Vec<String>> {
        let s = now.s;
        let own = now.did.on.get(..1).ok_or("its edge is gone")?;
        let var = self.vars_of(own).into_iter().next().ok_or("its surface is gone")?;
        if var.holds.len() > 1 { return Err("it takes only some of the surfaces that are together here".into()); }
        let (mut on, mut leads) = (1, 0);
        let to = self.rails(now, &[(&q.to, Key("pull", 0))], (&mut on, &mut leads))?.remove(0);
        let mut t = Text::of(format!("{0}={0}.match(", var.name));
        t.add(to);
        let want = self.counted(&var, now.before, What::Edges, own)?;
        let w = self.words(now, &var, 0, What::Edges, |look| look.exactly(want))?;
        chosen(&mut t, &w, true);
        if !q.to.edges.is_empty() && q.to.how != Joint::Bend { t.code(format!(",join=\"{}\"", joint(&q.to.how))); }
        if q.reach.0 != "100" { t.code(",reach=").val(&self.n(s, "reach"), 2).code("/100"); }
        if !q.to.edges.is_empty() && q.to.how != Joint::Touch && q.to.pull.0 != "100" { t.code(",strength=").val(&self.n(s, "pull"), 2).code("/100"); }
        t.code(")");
        self.put(s, t, &[self.title(s, "")]);
        // sewn to the surface it was moved to
        let other = now.did.on.get(1..2).filter(|_| q.sew).and_then(|o| self.vars_of(o).into_iter().next()).filter(|o| o.name != var.name && self.solids(o, now.before).iter().all(|b| b.body.sheet));
        if let Some(o) = other { self.put(s, Text::of(format!("{0}=sew({0},{1})", var.name, o.name)), &[]); self.vars.retain(|v| v.name != o.name); }
        Ok(vec![var.name])
    }
    fn untrimmed(&mut self, now: Now<'_>) -> Say<Vec<String>> {
        let (s, mut by) = (now.s, vec![]);
        for var in self.vars_of(&now.did.on) {
            let on: Vec<_> = now.did.on.iter().filter(|o| var.holds.contains(&o.0)).collect();
            let all = on.iter().all(|o| o.1.is_empty());
            if if all { on.len() < var.holds.len() } else { on.iter().any(|o| o.1.is_empty()) } { return Err("it takes only some of the surfaces that are together here".into()); }
            let mut t = Text::of(format!("{0}={0}.untrim(", var.name));
            if !all {
                let want = self.counted(&var, now.before, What::Edges, &now.did.on)?;
                let w = self.words(now, &var, 0, What::Edges, |look| look.exactly(want))?;
                t.code(if w.text.contains("r=") { &w.expr } else { &w.text });
            }
            t.code(")");
            self.put(s, t, &[self.title(s, "")]);
            by.push(var.name);
        }
        Ok(by)
    }
    fn sewn(&mut self, now: Now<'_>, q: &app_doc::steps::Sew) -> Say<Vec<String>> {
        let s = now.s;
        let mut of = self.vars_of(&now.did.on);
        if of.iter().any(|v| v.holds.iter().any(|h| !q.bodies.contains(h))) { return Err("it takes only some of the surfaces that are together here".into()); }
        // the first one says where the front is
        of.sort_by_key(|v| q.bodies.iter().position(|b| v.holds.contains(b)));
        let first = of.first().ok_or("its surfaces are gone")?.name.clone();
        let mut t = Text::of(format!("{first}=sew({}", of.iter().map(|v| v.name.as_str()).collect::<Vec<_>>().join(",")));
        if q.gap.0 != "0.01" { t.code(",gap=").val(&self.n(s, "gap"), 0); }
        t.code(")");
        self.put(s, t, &[self.title(s, "")]);
        self.vars.retain(|v| v.name == first || !of.iter().any(|o| o.name == v.name));
        Ok(vec![first])
    }

    fn combined(&mut self, now: Now<'_>, c: &Combine) -> Say<Vec<String>> {
        let of = |l: &[Name]| l.iter().map(|b| (*b, vec![])).collect::<Vec<_>>();
        let (to, with) = (self.vars_of(&of(&c.to)), self.vars_of(&of(&c.with)));
        let whole = |l: &[Var], n: &[Name]| l.iter().all(|v| v.holds.iter().all(|h| n.contains(h)));
        if to.iter().any(|v| with.iter().any(|w| w.name == v.name)) || !whole(&to, &c.to) || !whole(&with, &c.with) { return Err("it takes only some of the bodies that are together here".into()); }
        let (Some(first), false) = (to.first(), with.is_empty()) else { return Err("its bodies are gone".into()) };
        let others: Vec<&str> = with.iter().map(|v| v.name.as_str()).collect();
        let list = if others.len() == 1 { others[0].to_string() } else { format!("[{}]", others.join(",")) };
        if to.len() > 1 { let mut t = Text::of(format!("{}+=", first.name)); t.code(if to.len() == 2 { to[1].name.clone() } else { format!("[{}]", to[1..].iter().map(|v| v.name.as_str()).collect::<Vec<_>>().join(",")) }); self.put(now.s, t, &[]); }
        let op = match c.result { Blend::Cut => "-=", Blend::Common => "&=", _ => "+=" };
        self.put(now.s, Text::of(format!("{}{op}{list}", first.name)), &[self.title(now.s, "")]);
        let gone: BTreeSet<&str> = to[1..].iter().chain(if c.keep { &[][..] } else { &with[..] }).map(|v| v.name.as_str()).collect();
        self.vars.retain(|v| !gone.contains(v.name.as_str()));
        Ok(vec![first.name.clone()])
    }

    /// A body cut with a surface: the part behind it comes first.
    fn cleft(&mut self, now: Now<'_>, q: &Split, which: &[Name]) -> Say<()> {
        let tool = self.vars_of(&now.did.sides).into_iter().next().ok_or("the surface that splits it is gone")?;
        let at = self.counted(&tool, now.before, What::Faces, &now.did.sides)?;
        let w = self.words(now, &tool, 1, What::Faces, |look| look.exactly(at))?;
        let by = if q.with.is_some() && w.text == "all" { tool.name.clone() } else { format!("{}.faces({})", tool.name, w.text) };
        self.cleft_by(now, q, which, &by)
    }
    fn cleft_by(&mut self, now: Now<'_>, q: &Split, which: &[Name], by: &str) -> Say<()> {
        let s = now.s;
        let on: Vec<(Name, Vec<usize>)> = which.iter().map(|b| (*b, vec![])).collect();
        let was = self.vars.clone();
        let all = self.vars_of(&on);
        for var in &all {
            if var.holds.iter().any(|h| !which.contains(h)) { return Err("it takes only some of the bodies that are together here".into()); }
            let of = self.solids(var, now.before);
            let (up, down): (Vec<Name>, Vec<Name>) = now.after.iter().filter(|b| var.holds.contains(&b.id) || !was.iter().any(|v| v.holds.contains(&b.id)) && (all.len() == 1 || of.iter().any(|o| part_of_it(b, o)))).map(|b| b.id).partition(|n| now.did.before.contains(n));
            let Some(v) = self.vars.iter().position(|v| v.name == var.name) else { continue };
            if q.one {
                let left = if q.flip { down } else { up };
                if !left.is_empty() { self.put(s, Text::of(format!("{0}={0}.split({by})[{1}]", var.name, u8::from(!q.flip))), &[self.title(s, "")]); }
                self.vars[v].holds = left;
                continue;
            }
            if up.is_empty() || down.is_empty() { continue; }
            // the piece that is new gets a new name
            let own = up.iter().chain(&down).find(|b| !var.holds.contains(b)).and_then(|b| self.part.bodies.get(b)).map(|l| l.name.clone()).filter(|n| !n.trim().is_empty());
            let name = self.body_name(own.as_deref());
            let high = up.iter().any(|b| !var.holds.contains(b));
            let (first, second) = if high { (&var.name, &name) } else { (&name, &var.name) };
            self.put(s, Text::of(format!("{first},{second}={}.split({by})", var.name)), &[self.title(s, "")]);
            self.vars[v].holds = if high { down.clone() } else { up.clone() };
            self.vars.push(Var { name, holds: if high { up } else { down } });
        }
        self.vars.retain(|v| !v.holds.is_empty());
        self.settle(now, &[]);
        Ok(())
    }

    fn split(&mut self, now: Now<'_>, q: &Split) -> Say<()> {
        let s = now.s;
        let which: Vec<Name> = if q.bodies.is_empty() { now.before.iter().map(|b| b.id).collect() } else { q.bodies.clone() };
        if let ([way], Some((lo, hi)), Some(f)) = (&now.did.shapes[..], now.did.span, now.did.frame) {
            // a wall that stands on the lines
            let word = self.words[&s.id].clone();
            let mut t = Text::of(format!("{word}="));
            for l in self.lines(&f.with_origin(f.origin() + f.z() * lo), std::slice::from_ref(way))? { t.add(l); }
            t.code(format!(".extrude({})", point(f.z() * (hi - lo))));
            self.put(s, t, &["what cuts".into()]);
            self.call.insert(s.id, word.clone());
            return self.cleft_by(now, q, &which, &word);
        }
        if !now.did.sides.is_empty() { let not = &now.did.sides[0].0; let which: Vec<Name> = which.into_iter().filter(|b| b != not).collect(); return self.cleft(now, q, &which); }
        let p = self.place(&q.by, now.did.frame.ok_or("its plane is gone")?);
        let n = p.f.z();
        let above = |b: &Solid| -> Say<(bool, bool)> { let q = Occt.bounds(&b.body).map_err(odd)?; let d = |c: Vec3| (c - p.f.origin()).dot(n); Ok((corners(&q).any(|c| d(c) > 1e-6), corners(&q).any(|c| d(c) < -1e-6))) };
        let mut l = 0.0f64;
        for b in now.before { let q = Occt.bounds(&b.body).map_err(odd)?; l = l.max(((q.size().norm() + q.center().dist(p.f.origin())) * 1.2 / 10.0).ceil() * 10.0 + 10.0); }
        let word = self.words[&s.id].clone();
        let (l, k) = (num(l), num(2.0 * l));
        let mut t = Text::of(format!("{word}=box([-{l},-{l},0],[{l},{l},{k}])"));
        self.lay(&mut t, &p, &Val::zero(), &Val::zero(), &Val::zero());
        self.put(s, t, &["everything on one side".into(), self.title(s, &word)]);
        self.call.insert(s.id, word.clone());
        let on: Vec<(Name, Vec<usize>)> = which.iter().map(|b| (*b, vec![])).collect();
        let all = self.vars_of(&on);
        let was = self.vars.clone();
        for var in &all {
            // the others that are together with it have to lie on one side
            for b in self.solids(var, now.before) { let (up, down) = above(b)?; if !which.contains(&b.id) && if q.one { if q.flip { up } else { down } } else { up && down } { return Err("it takes only some of the bodies that are together here".into()); } }
            let mine: Vec<&Solid> = now.after.iter().filter(|b| var.holds.contains(&b.id) || !was.iter().any(|v| v.holds.contains(&b.id)) && (all.len() == 1 || self.solids(var, now.before).iter().any(|o| within(b, o)))).collect();
            let Some(v) = self.vars.iter().position(|v| v.name == var.name) else { continue };
            if q.one {
                self.vars[v].holds = mine.iter().map(|b| b.id).collect();
                if !mine.is_empty() { self.put(s, Text::of(format!("{}{}{word}", var.name, if q.flip { "-=" } else { "&=" })), &[]); }
                continue;
            }
            let (mut up, mut down) = (vec![], vec![]);
            for b in mine { let m = b.body.mass().map_err(odd)?.center; if (m - p.f.origin()).dot(n) > 0.0 { up.push(b.id); } else { down.push(b.id); } }
            if up.is_empty() || down.is_empty() { continue; }
            // the piece that is new gets a new name
            let own = up.iter().chain(&down).find(|b| !var.holds.contains(b)).and_then(|b| self.part.bodies.get(b)).map(|l| l.name.clone()).filter(|n| !n.trim().is_empty());
            let name = self.body_name(own.as_deref());
            let high = up.iter().any(|b| !var.holds.contains(b));
            let (first, second) = if high { ("&", "-=") } else { ("-", "&=") };
            self.put(s, Text::of(format!("{name}={}{first}{word}", var.name)), &[]);
            self.put(s, Text::of(format!("{}{second}{word}", var.name)), &[]);
            self.vars[v].holds = if high { down.clone() } else { up.clone() };
            self.vars.push(Var { name, holds: if high { up } else { down } });
        }
        self.vars.retain(|v| !v.holds.is_empty());
        self.settle(now, &[]);
        Ok(())
    }

    fn moved(&mut self, now: Now<'_>, m: &Move) -> Say<Vec<String>> {
        let (s, mut by) = (now.s, vec![]);
        let on: Vec<(Name, Vec<usize>)> = m.bodies.iter().map(|b| (*b, vec![])).collect();
        for var in self.vars_of(&on) {
            if var.holds.iter().any(|n| !m.bodies.contains(n)) { return Err("it moves only one of the bodies that are together here".into()); }
            let mut t = Text::default();
            if let Some(c) = now.did.middle {
                let k = |w: &Self, key| w.n(s, key).percent();
                t.code(".scale(");
                if m.each { t.code("[").val(&k(self, "sx"), 0).code(",").val(&k(self, "sy"), 0).code(",").val(&k(self, "sz"), 0).code("]"); } else { t.val(&k(self, "scale"), 0); }
                if c.norm() > 1e-9 { t.code(format!(",at={}", point(c))); }
                t.code(")");
            }
            let w = self.n(s, "turn");
            if !w.none() { let (o, d) = *now.did.axes.first().ok_or("its axis is gone")?; t.code(format!(".rotate({},", dir(d))).val(&w, 0); let p = foot(o, d); if p.norm() > 1e-9 { t.code(format!(",at={}", point(p))); } t.code(")"); }
            flat::at(&mut t, &self.n(s, "x"), &self.n(s, "y"), &self.n(s, "z"));
            if t.0.is_empty() && !m.copy { return Ok(vec![]); }
            let name = if m.copy { self.body_name(self.look(now)) } else { var.name.clone() };
            let mut u = Text::of(format!("{name}={}", var.name));
            u.add(t);
            self.put(s, u, &[self.title(s, "")]);
            if m.copy { self.vars.push(Var { name: name.clone(), holds: vec![] }); }
            by.push(name);
        }
        Ok(by)
    }
}

/// What copies were made of: step and number of the copy, and the mark of the other one.
pub(super) fn copies(eng: &Engine, built: &Built) -> HashMap<(u32, u32), u32> { built.steps.iter().flat_map(|d| d.did.copies.iter().map(|(b, a)| (eng.name(*b), *a))).collect() }
/// The marks on these bodies by the steps that they come from, also by way of copies, and the marks of steps that only
/// change faces of others. Both sorted.
pub(super) fn marks(eng: &Engine, part: &Part, copied: &HashMap<(u32, u32), u32>, of: &[&Solid]) -> (BTreeMap<u32, Vec<u32>>, Vec<u32>) {
    let mut marks: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    let mut passing = BTreeSet::new();
    for m in of.iter().flat_map(|b| features(&b.body)) {
        let mut at = m;
        for _ in 0..64 {
            let name = eng.name(at);
            // the parts of a divided face have names of their own here, in a script they still belong to what made the face
            let part_of = name.1 != 0 && part.step(name.0).is_some_and(|s| matches!(s.does, Does::Score(_)));
            if part_of { if at == m { passing.insert(m); } } else { marks.entry(name.0).or_default().insert(m); }
            match copied.get(&name) { Some(a) => at = *a, None => break }
        }
        if part.step(eng.name(m).0).is_some_and(|s| matches!(s.does, Does::Draft(_))) { passing.insert(m); }
    }
    (marks.into_iter().map(|(k, v)| (k, v.into_iter().collect())).collect(), passing.into_iter().collect())
}

/// From where a hole is drilled.
enum Drill { Side(&'static str), Face(Words) }

/// A name that is not taken yet.
fn spare(taken: &BTreeSet<String>, n: &str) -> String { if !taken.contains(n) { return n.into(); } (2..).map(|i| format!("{}_{i}", n.trim_end_matches('_'))).find(|n| !taken.contains(n)).unwrap_or_default() }
/// All names in sums that are sizes of sketches.
fn used_names(part: &Part) -> BTreeSet<String> {
    let mut v = BTreeSet::new();
    for p in &part.params { v.extend(sums::names_in(&p.v.0)); }
    for s in &part.steps {
        v.extend(s.sum_names());
        for t in s.texts() { v.extend(braces::names(t)); }
        for c in s.sketch().into_iter().flat_map(|k| k.constraints()) { if let Some(t) = &c.text { v.extend(sums::names_in(t)); } }
    }
    v.retain(|n| matches!(part.named(n), Some(At::Step(..))));
    v
}
/// The word for how a surface goes over into the one beside it.
fn joint(j: &Joint) -> &'static str { match j { Joint::Touch => "touch", Joint::Flow => "tangent", Joint::Bend => "curvature" } }
/// What is chosen, after the first number of a call. A round has a radius of its own, so another one has to stand in an expression.
fn chosen(t: &mut Text, w: &Words, round: bool) { if w.text == "all" { return; } t.code(","); if round && w.text.contains("r=") { t.code(&w.expr); } else { t.code(&w.text); } }
fn corners(b: &Aabb3) -> impl Iterator<Item = Vec3> + use<> { let b = *b; (0..8).map(move |i| Vec3::new(if i & 1 == 0 { b.min.x } else { b.max.x }, if i & 2 == 0 { b.min.y } else { b.max.y }, if i & 4 == 0 { b.min.z } else { b.max.z })) }
/// The same also for surfaces, which have no volume: a piece of one lies on it.
fn part_of_it(piece: &Solid, of: &Solid) -> bool {
    if !of.body.sheet || !piece.body.sheet { return piece.body.sheet == of.body.sheet && within(piece, of); }
    let (Ok(a), Ok(b)) = (Occt.bounds(&piece.body), Occt.bounds(&of.body)) else { return false };
    corners(&a).all(|c| b.inflate(1e-5).contains(c)) && piece.faces.iter().any(|f| of.faces.contains(f))
}
/// Whether a body is a piece of another one.
fn within(piece: &Solid, of: &Solid) -> bool {
    let (Ok(a), Ok(b)) = (Occt.bounds(&piece.body), Occt.bounds(&of.body)) else { return false };
    if !corners(&a).all(|c| b.inflate(1e-5).contains(c)) { return false; }
    let cx = Ctx::new(0, Cancel::default());
    let Ok(both) = Occt.boolean(&cx, BoolOp::Intersection, &[&of.body], &[&piece.body]) else { return false };
    let v = |b: &kern_occt::Body| b.mass().map_or(0.0, |m| m.volume);
    both.iter().map(v).sum::<f64>() > 0.99 * v(&piece.body)
}

/// The edges that go on smoothly from chosen ones and are gone afterwards: the kernel takes them along.
fn goes_on(of: &[&Solid], want: &[usize], after: &[&Solid]) -> KResult<Vec<usize>> {
    let mut left: Vec<(Vec3, f64)> = vec![];
    for b in after { left.extend(b.body.edges()?.iter().map(|e| (e.mid, e.len))); }
    let gone = |m: Vec3, len: f64| !left.iter().any(|l| l.0.dist(m) < 1e-6 && (l.1 - len).abs() < 1e-6);
    // both ends of every edge, with the direction into it
    let mut ends: Vec<(usize, Vec3, Vec3)> = vec![];
    let mut at = 0;
    for b in of {
        for (i, e) in b.body.edges()?.iter().enumerate() {
            if e.bend == Bend::Smooth || !want.contains(&(at + i)) && !gone(e.mid, e.len) { continue; }
            let p = trace(&b.body, i);
            let into = |p: [Vec3; 3]| (p[1] * 4.0 - p[2] - p[0] * 3.0).normalized();
            let l = p.len();
            let (a, z) = if l < 3 { let Some(d) = (p[l - 1] - p[0]).normalized() else { continue }; (d, -d) } else { match (into([p[0], p[1], p[2]]), into([p[l - 1], p[l - 2], p[l - 3]])) { (Some(a), Some(z)) => (a, z), _ => continue } };
            ends.push((at + i, p[0], a));
            ends.push((at + i, p[l - 1], z));
        }
        at += b.body.edges()?.len();
    }
    let mut have: BTreeSet<usize> = want.iter().copied().collect();
    loop {
        let more: Vec<usize> = ends.iter().filter(|(i, ..)| !have.contains(i)).filter(|(_, p, d)| ends.iter().any(|(k, q, e)| have.contains(k) && p.dist(*q) < 1e-5 && d.dot(*e) < -0.999)).map(|e| e.0).collect();
        if more.is_empty() { break; }
        have.extend(more);
    }
    Ok(have.into_iter().filter(|i| !want.contains(i)).collect())
}

/// Moves something that was drawn around the middle of the space into another place, turned as it may be.
/// Flat shapes pulled straight, each in its place.
fn prisms(all: &[&crate::run::metal::Prism]) -> Text {
    let none = |_: &Constraint| Val::zero();
    let z = Sizes { sketch: None, say: &none, used: Default::default() };
    let one = |q: &crate::run::metal::Prism| {
        let mut t = flat::shapes(&z, std::slice::from_ref(&q.shape));
        flat::at(&mut t, &Val::zero(), &Val::zero(), &plain(q.lo));
        t.code(format!(".extrude({})", num(q.hi - q.lo)));
        stands(&mut t, &q.frame);
        t
    };
    if let [q] = all { return one(q); }
    let mut t = Text::of("[");
    for (i, q) in all.iter().enumerate() { if i > 0 { t.code(","); } t.0.push(Bit::Long(Line { of: Of::Head, bits: one(q).0 }.text())); }
    t.code("]");
    t
}
fn stands(t: &mut Text, f: &Frame) {
    let n = f.z();
    let flat = n.x.hypot(n.y);
    let (tilt, turn) = (flat.atan2(n.z), if flat < 1e-12 { 0.0 } else { n.y.atan2(n.x) });
    // where X and Y lead after the last two turns
    let (u, v) = (Vec3::new(tilt.cos() * turn.cos(), tilt.cos() * turn.sin(), -tilt.sin()), Vec3::new(-turn.sin(), turn.cos(), 0.0));
    for (axis, w) in [("Z", f.x().dot(v).atan2(f.x().dot(u))), ("Y", tilt), ("Z", turn)] { if w.abs() > 1e-12 { t.code(format!(".rotate({axis},{})", num(w.to_degrees()))); } }
    let o = f.origin();
    flat::at(t, &plain(o.x), &plain(o.y), &plain(o.z));
}

/// How the language lays a shape square to a way.
fn faced(o: Vec3, n: Vec3) -> Option<Frame> {
    let n = n.normalized()?;
    Frame::new(o, n, if n.z.abs() > 1.0 - 1e-9 { Vec3::X } else { Vec3::Z.cross(n) })
}

/// A way in the words of the language.
fn way(p: &Path) -> Say<String> {
    let mut v = vec![];
    for (i, s) in p.segs.iter().enumerate() {
        match s {
            Seg3::Line { a, b } => { if i == 0 { v.push(point(*a)); } v.push(point(*b)); }
            Seg3::Arc { a, mid, b } => { if i == 0 { v.push(point(*a)); } v.push(format!("arc({},{})", point(*mid), point(*b))); }
            // alone it is the same curve; beside others the word `spline` would bend it towards them
            Seg3::Through(_) if p.segs.len() > 1 => return Err("its way has a curve that the language bends another way".into()),
            Seg3::Spline(q) | Seg3::Through(q) => { if i == 0 { v.push(point(q[0])); } v.push(format!("spline({})", q[1..].iter().map(|p| point(*p)).collect::<Vec<_>>().join(","))); }
            Seg3::Nurbs(c) => { if i == 0 { v.push(point(c.poles[0])); } v.push(super::nurbs(c, point)); }
            Seg3::Helix { .. } => return Err("its way is a helix".into()),
        }
    }
    Ok(v.join(","))
}
/// The language puts a level shape at the start of the way and square to it. Here it lies there already, so it is moved back first.
fn led(t: &mut Text, f: &Frame, shapes: &[Shape], path: &Path) -> Say<()> {
    if !is(f.z(), Vec3::Z) && !is(f.z(), -Vec3::Z) || f.origin().z.abs() > 1e-7 { return Ok(()); }
    let at = match path.segs.first() { Some(Seg3::Line { a, .. } | Seg3::Arc { a, .. }) => *a, Some(Seg3::Spline(p) | Seg3::Through(p)) => p[0], Some(Seg3::Nurbs(c)) => c.poles[0], _ => return Err("its way is gone".into()) };
    let next = match path.segs.first() { Some(Seg3::Line { b, .. }) => *b, Some(Seg3::Arc { mid, .. }) => *mid, Some(Seg3::Spline(p) | Seg3::Through(p)) => p[1], Some(Seg3::Nurbs(c)) => c.ahead(), _ => at };
    let (lo, hi) = extent(shapes);
    let up = f.z().z;
    // the box around it in the space
    let (y0, y1) = if up > 0.0 { (lo.y, hi.y) } else { (-hi.y, -lo.y) };
    let covers = |x: f64, y: f64| x > lo.x - 1e-6 && x < hi.x + 1e-6 && y > y0 - 1e-6 && y < y1 + 1e-6;
    let down = next.z < at.z;
    if !down && (at.x.hypot(at.y) < 1e-9 || covers(at.x, at.y) && !covers(0.0, 0.0)) { return Ok(()); }
    if !covers(at.x, at.y) { return Err("its way begins beside the shape".into()); }
    flat::at(t, &plain(-at.x), &plain(-at.y), &Val::zero());
    if down { t.code(".rotate(X,180)"); }
    Ok(())
}

