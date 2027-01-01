//! An assembly as text, unchanged after a round trip.

use ecad_say::{Said, say};
use crate::assembly::{Assembly, check_place};
use crate::law::Law;
use crate::model::*;
use crate::pose::Place;
use crate::words::{Refusal, say};
use kern_math::Vec3;
use std::fmt::Write;

/// The newest version of the text. 2 knows gears by their teeth, cams, and links of more than two numbers; without them 1 is written.
const VERSION: u32 = 2;

/// A number so that reading it gives exactly the same one.
fn exact(v: f64) -> String { if v == v.trunc() && v.abs() < 1e15 && !(v == 0.0 && v.is_sign_negative()) { format!("{v}") } else { format!("{v:?}") } }
fn quote(t: &str) -> String {
    let mut o = String::from("\"");
    for c in t.chars() { match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), '\n' => o.push_str("\\n"), '\r' => o.push_str("\\r"), c => o.push(c) } }
    o.push('"');
    o
}
fn three(v: Vec3) -> String { format!("{} {} {}", exact(v.x), exact(v.y), exact(v.z)) }

const KINDS: [&str; 8] = ["rigid", "turning", "sliding", "cylinder", "flat", "ball", "screw", "slot"];
fn kind_name(k: &Kind) -> &'static str { KINDS[match k { Kind::Rigid => 0, Kind::Turning => 1, Kind::Sliding => 2, Kind::Cylinder => 3, Kind::Flat => 4, Kind::Ball => 5, Kind::Screw { .. } => 6, Kind::Slot => 7 }] }

impl Assembly {
    /// Writes everything down, one thing in each line. Reading it back gives the same assembly to the last digit.
    pub fn to_text(&self) -> String {
        let mut o = ecad_say::plain!("assembly {} last {}\n", if self.links.iter().all(|l| !l.is_new()) { 1 } else { VERSION }, self.n);
        for c in &self.comps {
            let _ = write!(o, "{} {}", c.id, quote(&c.name));
            if let Some(h) = c.holder { let _ = write!(o, " in {h}"); }
            if c.place.at != Vec3::ZERO { let _ = write!(o, " at {}", three(c.place.at)); }
            if c.place.turn != Place::HOME.turn { let _ = write!(o, " turn {}", c.place.turn.map(exact).join(" ")); }
            for (on, word) in [(c.ground, " ground"), (c.flexible, " flexible"), (c.hollow, " hollow")] { if on { o.push_str(word); } }
            o.push('\n');
        }
        for j in &self.joints {
            let _ = write!(o, "{} {} {}", j.id, kind_name(&j.kind), quote(&j.name));
            if let Kind::Screw { pitch } = j.kind { let _ = write!(o, " pitch {}", exact(pitch)); }
            for c in j.sides() { let _ = write!(o, " on {} {} z {} x {}{}", c.on, three(c.at), three(c.z), three(c.x), taken(&c.from)); }
            if j.flip { o.push_str(" flip"); }
            for (v, word) in [(j.offset, "offset"), (j.start, "start")] { if v != 0.0 { let _ = write!(o, " {word} {}", exact(v)); } }
            for v in j.values() {
                let _ = write!(o, " now {}", exact(v.now));
                for (v, word) in [(v.lo, "from"), (v.hi, "to"), (v.rest, "rest"), (v.drive, "held")] { if let Some(v) = v { let _ = write!(o, " {word} {}", exact(v)); } }
            }
            if !j.on { o.push_str(" off"); }
            o.push('\n');
        }
        for l in &self.links {
            let _ = write!(o, "{} {} from {} {} to {} {} ratio {}", l.id, quote(&l.name), l.from.joint, l.from.k, l.to.joint, l.to.k, exact(l.ratio));
            if l.offset != 0.0 { let _ = write!(o, " offset {}", exact(l.offset)); }
            for (v, r) in &l.with { let _ = write!(o, " with {} {} {}", v.joint, v.k, exact(*r)); }
            let size = |teeth: bool| if teeth { "teeth" } else { "wide" };
            match &l.how {
                How::Plain => {}
                How::Gears { a, b, teeth, inside } => { let _ = write!(o, " {} {} {} {}", if *inside { "ring" } else { "gears" }, size(*teeth), exact(*a), exact(*b)); }
                How::Belt { a, b, teeth, crossed } => { let _ = write!(o, " {} {} {} {}", if *crossed { "crossed" } else { "belt" }, size(*teeth), exact(*a), exact(*b)); }
                How::Rack { turn } => { let _ = write!(o, " rack {}", exact(*turn)); }
                How::Cam(law) => { let _ = write!(o, " cam {}", law.values().len()); for v in law.values() { let _ = write!(o, " {}", exact(*v)); } }
            }
            if !l.on { o.push_str(" off"); }
            o.push('\n');
        }
        if let Some(i) = self.inside { let _ = writeln!(o, "open {i}"); }
        o.push_str("end\n");
        o
    }

    /// Reads what [`Assembly::to_text`] wrote.
    pub fn from_text(text: &str) -> Result<Self, Refusal> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut lines = text.lines().enumerate().map(|(i, l)| (i + 1, l.trim())).filter(|(_, l)| !l.is_empty());
        let Some((n, head)) = lines.next() else { return Err(say(say!("This assembly is empty: not even its first line is there."))) };
        let mut w = Line::new(n, head);
        if w.word() != Some("assembly") { return Err(say(say!("This is not the text of an assembly."))); }
        if w.count()? > VERSION { return Err(say(say!("This assembly was saved by a newer version, which writes things this one does not know."))); }
        w.expect("last")?;
        let mut a = Self::new();
        a.n = w.count()?;
        w.done()?;
        let (mut last, mut done) = (0, false);
        for (n, line) in lines {
            if done { return Err(bad(n, say!("something comes after its end"))); }
            let mut w = Line::new(n, line);
            let first = w.word().unwrap_or("");
            if first == "end" { w.done()?; done = true; continue; }
            if first == "open" { let id: CompId = w.id()?; if a.component(id).is_none() { return Err(bad(n, say!("it opens a component that is not there"))); } a.inside = Some(id); w.done()?; continue; }
            let number = first.get(1..).and_then(|d| d.parse::<u32>().ok()).unwrap_or(0);
            if number == 0 { return Err(bad(n, say!("nobody knows what it is"))); }
            if number > a.n { return Err(bad(n, say!("its number is above the last one"))); }
            if number <= last && first.starts_with('c') && a.joints.is_empty() || a.has(number) { return Err(bad(n, say!("its number is not in order"))); }
            match first.as_bytes()[0] {
                b'c' => { if !a.joints.is_empty() || !a.links.is_empty() { return Err(bad(n, say!("components come first"))); } let c = w.component(CompId(number))?; a.comps.push(c); last = number; }
                b'j' => { if a.joints.last().is_some_and(|j| j.id.0 >= number) || !a.links.is_empty() { return Err(bad(n, say!("its number is not in order"))); } let j = w.joint(JointId(number), &a)?; a.joints.push(j); }
                b'l' => { if a.links.last().is_some_and(|l| l.id.0 >= number) { return Err(bad(n, say!("its number is not in order"))); } let l = w.link(LinkId(number), &a)?; a.links.push(l); }
                _ => return Err(bad(n, say!("nobody knows what it is"))),
            }
        }
        if !done { return Err(say(say!("The end of this assembly is missing."))); }
        // holders may come later than what they hold, but nothing may hold itself
        for c in &a.comps {
            let (mut up, mut steps) = (c.holder, 0);
            while let Some(h) = up {
                let Some(h) = a.component(h) else { return Err(say(say!("In this assembly “{}” is held by a component that is not there.", c.name))) };
                steps += 1;
                if steps > a.comps.len() { return Err(say(say!("In this assembly “{}” is held by itself.", c.name))); }
                up = h.holder;
            }
        }
        Ok(a)
    }
    fn has(&self, number: u32) -> bool { self.component(CompId(number)).is_some() || self.joint(JointId(number)).is_some() || self.link_of(LinkId(number)).is_some() }
}

fn taken(t: &Taken) -> String {
    match t {
        Taken::Unknown => String::new(),
        Taken::Hole { d } => ecad_say::plain!(" hole {}", exact(*d)),
        Taken::Shaft { d } => ecad_say::plain!(" shaft {}", exact(*d)),
        Taken::Flat => " face".into(),
        Taken::Edge => " edge".into(),
        Taken::Point => " point".into(),
        Taken::Ball { d } => ecad_say::plain!(" round {}", exact(*d)),
        Taken::Socket { d } => ecad_say::plain!(" socket {}", exact(*d)),
        Taken::Slot { width, length } => ecad_say::plain!(" slot {} {}", exact(*width), exact(*length)),
        Taken::Thread { d, pitch, inner } => format!(" {} {} {}", if *inner { "nut" } else { "thread" }, exact(*d), exact(*pitch)),
        Taken::Bolts { circle, n } => ecad_say::plain!(" bolts {} {n}", exact(*circle)),
    }
}

fn bad(line: usize, why: Said) -> Refusal { say(say!("Line {line} of this assembly is damaged: {why}").sentence()) }

/// One line, read word by word.
struct Line<'a> { n: usize, rest: &'a str }

impl<'a> Line<'a> {
    fn new(n: usize, rest: &'a str) -> Self { Self { n, rest } }
    fn bad<T>(&self, why: Said) -> Result<T, Refusal> { Err(bad(self.n, why)) }
    fn word(&mut self) -> Option<&'a str> {
        let r = self.rest.trim_start();
        if r.is_empty() { return None; }
        let (w, rest) = r.split_at(r.find(char::is_whitespace).unwrap_or(r.len()));
        self.rest = rest;
        Some(w)
    }
    /// Takes this word if it comes next.
    fn flag(&mut self, w: &str) -> bool { let was = self.rest; if self.word() == Some(w) { true } else { self.rest = was; false } }
    fn expect(&mut self, w: &str) -> Result<(), Refusal> { if self.flag(w) { Ok(()) } else { self.bad(say!("“{w}” is missing")) } }
    fn number(&mut self) -> Result<f64, Refusal> {
        let Some(w) = self.word() else { return self.bad(say!("a number is missing")) };
        match w.parse::<f64>() { Ok(v) if v.is_finite() && v.abs() <= 1e18 => Ok(v), Ok(_) => self.bad(say!("a number is much too large")), Err(_) => self.bad(say!("“{}” is no number", w.chars().take(20).collect::<String>())) }
    }
    fn count(&mut self) -> Result<u32, Refusal> { match self.word().map(str::parse) { Some(Ok(v)) => Ok(v), _ => self.bad(say!("a count is missing")) } }
    fn three(&mut self) -> Result<Vec3, Refusal> { Ok(Vec3::new(self.number()?, self.number()?, self.number()?)) }
    fn id<T: std::str::FromStr>(&mut self) -> Result<T, Refusal> { match self.word().map(str::parse) { Some(Ok(v)) => Ok(v), _ => self.bad(say!("the name of something else in it is missing")) } }
    fn quoted(&mut self) -> Result<String, Refusal> {
        let Some(r) = self.rest.trim_start().strip_prefix('"') else { return self.bad(say!("a name is missing")) };
        let (mut o, mut c) = (String::new(), r.char_indices());
        while let Some((i, ch)) = c.next() {
            match ch {
                '"' => { self.rest = &r[i + 1..]; return Ok(o); }
                '\\' => match c.next() { Some((_, 'n')) => o.push('\n'), Some((_, 'r')) => o.push('\r'), Some((_, q @ ('"' | '\\'))) => o.push(q), _ => return self.bad(say!("a name in it is written wrongly")) },
                ch => o.push(ch),
            }
        }
        self.bad(say!("a name in it does not end"))
    }
    fn done(&mut self) -> Result<(), Refusal> { match self.word() { None => Ok(()), Some(w) => self.bad(say!("“{}” does not belong there", w.chars().take(20).collect::<String>())) } }
    /// What the program itself refuses, with the line.
    fn sane(&self, r: Result<(), Refusal>) -> Result<(), Refusal> { r.map_err(|r| bad(self.n, r.why)) }

    fn component(&mut self, id: CompId) -> Result<Component, Refusal> {
        let name = self.quoted()?;
        let holder = if self.flag("in") { Some(self.id()?) } else { None };
        let mut place = Place::HOME;
        if self.flag("at") { place.at = self.three()?; }
        if self.flag("turn") { place.turn = [self.number()?, self.number()?, self.number()?, self.number()?]; }
        // joints can carry something further than it can be put
        self.sane(check_place(&Place { at: Vec3::ZERO, ..place }))?;
        let c = Component { id, name, holder, place, ground: self.flag("ground"), flexible: self.flag("flexible"), hollow: self.flag("hollow") };
        self.done()?;
        Ok(c)
    }
    fn connector(&mut self, a: &Assembly) -> Result<Connector, Refusal> {
        self.expect("on")?;
        let on: CompId = self.id()?;
        if on != CompId::GROUND && a.component(on).is_none() { return self.bad(say!("it is on a component that is not there")); }
        let at = self.three()?;
        self.expect("z")?;
        let z = self.three()?;
        self.expect("x")?;
        let x = self.three()?;
        let from = if self.flag("hole") { Taken::Hole { d: self.number()? } }
            else if self.flag("shaft") { Taken::Shaft { d: self.number()? } }
            else if self.flag("face") { Taken::Flat }
            else if self.flag("edge") { Taken::Edge }
            else if self.flag("point") { Taken::Point }
            else if self.flag("round") { Taken::Ball { d: self.number()? } }
            else if self.flag("socket") { Taken::Socket { d: self.number()? } }
            else if self.flag("slot") { Taken::Slot { width: self.number()?, length: self.number()? } }
            else if self.flag("thread") { Taken::Thread { d: self.number()?, pitch: self.number()?, inner: false } }
            else if self.flag("nut") { Taken::Thread { d: self.number()?, pitch: self.number()?, inner: true } }
            else if self.flag("bolts") { Taken::Bolts { circle: self.number()?, n: self.count()? } }
            else { Taken::Unknown };
        Ok(Connector { on, at, z, x, from })
    }
    fn joint(&mut self, id: JointId, a: &Assembly) -> Result<Joint, Refusal> {
        let word = self.word().unwrap_or("");
        let Some(k) = KINDS.iter().position(|k| *k == word) else { return self.bad(say!("this kind of joint is unknown")) };
        let name = self.quoted()?;
        let kind = match k { 0 => Kind::Rigid, 1 => Kind::Turning, 2 => Kind::Sliding, 3 => Kind::Cylinder, 4 => Kind::Flat, 5 => Kind::Ball, 6 => { self.expect("pitch")?; Kind::Screw { pitch: self.number()? } } _ => Kind::Slot };
        let (p, q) = (self.connector(a)?, self.connector(a)?);
        if p.on == q.on { return self.bad(say!("both its sides are on the same component")); }
        let flip = self.flag("flip");
        let offset = if self.flag("offset") { self.number()? } else { 0.0 };
        let start = if self.flag("start") { self.number()? } else { 0.0 };
        let mut values = [Value::default(); 3];
        for v in &mut values[..kind.free()] {
            self.expect("now")?;
            v.now = self.number()?;
            for (o, word) in [(&mut v.lo, "from"), (&mut v.hi, "to"), (&mut v.rest, "rest"), (&mut v.drive, "held")] { if self.flag(word) { *o = Some(self.number()?); } }
        }
        let j = Joint { id, name, kind, a: p, b: q, flip, offset, start, values, went: Default::default(), on: !self.flag("off") };
        self.done()?;
        self.sane(j.check())?;
        Ok(j)
    }
    fn link(&mut self, id: LinkId, a: &Assembly) -> Result<Link, Refusal> {
        let name = self.quoted()?;
        let mut end = |word: &str| -> Result<Val, Refusal> {
            self.expect(word)?;
            let joint: JointId = self.id()?;
            let k = self.count()?;
            let v = Val { joint, k: k.min(9) as u8 };
            if a.value(v).is_none() { return self.bad(say!("it links a number that is not there")); }
            Ok(v)
        };
        let (from, to) = (end("from")?, end("to")?);
        self.expect("ratio")?;
        let ratio = self.number()?;
        let offset = if self.flag("offset") { self.number()? } else { 0.0 };
        let mut with = vec![];
        while self.flag("with") { with.push((Val { joint: self.id()?, k: self.count()?.min(9) as u8 }, self.number()?)); }
        let mut how = How::Plain;
        for (word, belt, other) in [("gears", false, false), ("ring", false, true), ("belt", true, false), ("crossed", true, true)] {
            if !self.flag(word) { continue; }
            let teeth = self.flag("teeth");
            if !teeth { self.expect("wide")?; }
            let (a, b) = (self.number()?, self.number()?);
            how = if belt { How::Belt { a, b, teeth, crossed: other } } else { How::Gears { a, b, teeth, inside: other } };
        }
        if self.flag("rack") { how = How::Rack { turn: self.number()? }; }
        if self.flag("cam") {
            let n = self.count()?;
            if n > 100_000 { return self.bad(say!("its cam has too many values")); }
            let at = (0..n).map(|_| self.number()).collect::<Result<Vec<_>, _>>()?;
            let Some(law) = Law::new(at) else { return self.bad(say!("its cam makes no sense")) };
            how = How::Cam(law);
        }
        let on = !self.flag("off");
        self.done()?;
        let l = a.linked(id, Couple { from, to, ratio, offset: Some(offset), how, with, name }).or_else(|_| self.bad(say!("this link makes no sense")))?;
        Ok(Link { on, ..l })
    }
}
