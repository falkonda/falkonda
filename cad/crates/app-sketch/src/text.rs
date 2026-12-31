//! A sketch as plain text and back: one thing on each line, and every number exact to its last bit.

use crate::beside::Beside;
use crate::curve::Recipe;
use crate::model::{Axis, ConId, ConKind as K, Constraint, Drawn, Entity, EntityId, PointId, Sketch, Span, Spline};
use crate::words::{Refusal, say};
use kern_math::Point2;
use std::fmt::Write;
use std::str::FromStr;
use std::sync::Arc;

/// Counts up when a text of today could no longer be read the way it is meant.
const VERSION: u32 = 4;
/// No sketch gives out so many numbers. Above it there is room to count on, up to the numbers that stand for the axes.
const LAST: u32 = 1 << 31;
/// Nothing in a sketch gets this large, and beyond it squares of squares would overflow.
const HUGE: f64 = 1e12;

impl Sketch {
    /// The whole sketch as text, for a file. [`Sketch::from_text`] gives exactly the same one back.
    ///
    /// Points come first, then what is drawn with them, then the constraints. Numbers of things never change:
    /// `last` is the last one that was given, also when it is not in use any more.
    ///
    /// ```text
    /// sketch 1 last 8
    /// p1 0 5
    /// p2 40.25 5
    /// p3 20 30 fixed
    /// e1 line p1 p2
    /// e2 circle p3 12.5 help
    /// k3 level e1
    /// k5 len e1 = 40.25 sum "reach/2 + 3" name "width"
    /// k6 gap p3 e1 = 25 side 1
    /// k8 dist p1 p3 = 32.01562118716424 follows
    /// end
    /// ```
    ///
    /// Free curves are `ellipse centre end end`, with `from p q` for a part of it, `through 3 p1 to p4 p2 p3` for a spline through points, where
    /// `to` names the end of a handle and `bend` the point that says how much an end bends, and `pulled 3 degree 2 p1 p2 p3 knots 0 0 0 1 1 1` for one that is pulled by them, with `by 0.7` for a weight.
    ///
    /// `p0` is the origin and `X` and `Y` are the axes; they are always there and have no line of their own.
    pub fn to_text(&self) -> String {
        let mut out = String::with_capacity(64 + 32 * (self.pts.len() + self.ents.len() + self.cons.len()));
        // writing to a string cannot fail
        let _ = self.write(&mut out);
        out
    }

    fn write(&self, out: &mut String) -> std::fmt::Result {
        // one without free curves can still be read by those who do not know them
        let version = if self.bends() { VERSION } else if self.ents.iter().any(|e| e.what.beside().is_some()) { 3 } else if self.ents.iter().any(|e| e.what.is_curve()) { 2 } else { 1 };
        writeln!(out, "sketch {version} last {}", self.n)?;
        for (i, p) in self.pts.iter().enumerate().skip(1) {
            let id = PointId(i as u32);
            writeln!(out, "{id} {} {}{}", exact(p.x), exact(p.y), if self.is_fixed(id) { " fixed" } else { "" })?;
        }
        for Drawn { id, what, help } in &self.ents {
            write!(out, "{id} ")?;
            match *what {
                Entity::Ellipse { c, a, b, ends } => { write!(out, "ellipse {c} {a} {b}")?; if let Some([p, q]) = ends { write!(out, " from {p} {q}")?; } }
                Entity::Spline(ref s) => write_spline(out, s)?,
                Entity::Beside(ref b) => {
                    write!(out, "beside {}", exact(b.r))?;
                    if let Some(e) = b.of.filter(|&e| self.index(e).is_some()) { write!(out, " of {e}")?; }
                    if let Some(ends) = b.ends { for (word, p, l) in [("from", ends[0], b.level[0]), ("to", ends[1], b.level[1])] { write!(out, " {word} {p}")?; if let Some(l) = l { write!(out, " level {l}")?; } } }
                    out.push(' ');
                    if b.base.recipe == Recipe::Ellipse { out.push_str("ellipse"); for p in &b.base.pts { write!(out, " {p}")?; } } else { write_spline(out, &b.base)?; }
                }
                Entity::Line { a, b } => write!(out, "line {a} {b}")?,
                Entity::Circle { c, r } => write!(out, "circle {c} {}", exact(r))?,
                Entity::Arc { c, a, b } => write!(out, "arc {c} {a} {b}")?,
                Entity::Dot { p } => write!(out, "dot {p}")?,
                Entity::Axis(_) => {}
            }
            out.push_str(if *help { " help\n" } else { "\n" });
        }
        for c in &self.cons {
            write!(out, "{} {}", c.id, word(&c.kind))?;
            for p in c.kind.points() { write!(out, " {p}")?; }
            for e in c.kind.entities() { write!(out, " {e}")?; }
            if c.kind.is_size() { write!(out, " = {}", exact(c.value))?; }
            if let Some(t) = &c.text { write!(out, " sum {}", quote(t))?; }
            if let Some(t) = &c.name { write!(out, " name {}", quote(t))?; }
            if let Some(s) = c.side { write!(out, " side {s}")?; }
            if let Some(l) = c.leader { write!(out, " as {l}")?; }
            for (on, flag) in [(c.driven, " follows"), (c.quiet, " quiet"), (c.flip, " turned")] { if on { out.push_str(flag); } }
            out.push('\n');
        }
        out.push_str("end\n");
        Ok(())
    }

    /// Reads what [`Sketch::to_text`] wrote. A damaged text is refused, with the line and what is wrong with it.
    pub fn from_text(text: &str) -> Result<Self, Refusal> {
        let mut lines = text.lines().zip(1..).map(|(l, i)| (Line { rest: l.trim_end() }, i)).filter(|(l, _)| !l.rest.is_empty());
        let bad = |i: u32, why: String| say(format!("Line {i} of this sketch is damaged: {why}."));
        let mut s = Self::new();

        let Some((mut head, i)) = lines.next() else { return Err(say("This sketch is empty: not even its first line is there.")) };
        if head.next() != Some("sketch") { return Err(say("This is not the text of a sketch.")); }
        if head.count().map_err(|e| bad(i, e))? > VERSION { return Err(say("This sketch was saved by a newer version, which writes things this one does not know.")); }
        s.n = (|| { head.expect("last")?; let n = head.count()?; if n > LAST { return Err(format!("the number {n} was never given")); } head.done().map(|()| n) })().map_err(|e| bad(i, e))?;

        let mut end = false;
        for (line, i) in lines {
            if end { return Err(bad(i, "nothing may follow after the end".into())); }
            end = s.read(line).map_err(|e| bad(i, e))?;
        }
        if !end { return Err(say("The end of this sketch is missing.")); }
        for c in &s.cons {
            let Some(l) = c.leader else { continue };
            if s.constraint(l).is_none_or(|l| !l.kind.is_size() || l.leader.is_some() || l.driven != c.driven) { return Err(say(format!("This sketch is damaged: {} takes its number from {l}, which gives none.", c.id))); }
        }
        Ok(s)
    }

    /// Reads one line. `true` for the last one.
    fn read(&mut self, mut l: Line) -> Result<bool, String> {
        let first = l.word()?;
        if first == "end" { l.done()?; return Ok(true); }
        if let Ok(p) = first.parse::<PointId>() {
            if p.0 as usize != self.pts.len() { return Err(format!("p{} should come here, not {p}", self.pts.len())); }
            let at = Point2::new(l.number()?, l.number()?);
            self.pts.push(at);
            if l.flag("fixed") { self.fixed.push(p); }
        } else if let Ok(id) = first.parse::<EntityId>() {
            if id.axis().is_some() { return Err("the axes are always there".into()); }
            self.number(id.0, self.ents.last().map_or(0, |e| e.id.0))?;
            let what = match l.word()? {
                "line" => Entity::Line { a: l.point(self)?, b: l.point(self)? },
                "circle" => Entity::Circle { c: l.point(self)?, r: l.number()? },
                "arc" => Entity::Arc { c: l.point(self)?, a: l.point(self)?, b: l.point(self)? },
                "ellipse" => {
                    let (c, a, b) = (l.point(self)?, l.point(self)?, l.point(self)?);
                    if c == a || c == b || a == b { return Err("the three points of this ellipse are not different".into()); }
                    Entity::Ellipse { c, a, b, ends: if l.flag("from") { Some([l.point(self)?, l.point(self)?]) } else { None } }
                }
                "beside" => {
                    let r = l.number()?;
                    // it may have been drawn before this one or after it
                    let of = if l.flag("of") { Some(l.id::<EntityId>("curve")?) } else { None };
                    let (mut ends, mut level) = (None, [None; 2]);
                    if l.flag("from") {
                        let p = l.point(self)?;
                        if l.flag("level") { level[0] = Some(l.point(self)?); }
                        l.expect("to")?;
                        ends = Some([p, l.point(self)?]);
                        if l.flag("level") { level[1] = Some(l.point(self)?); }
                    }
                    let base = match match l.word()? {
                        "ellipse" => Entity::Spline(Arc::new(Spline { pts: vec![l.point(self)?, l.point(self)?, l.point(self)?], recipe: Recipe::Ellipse })),
                        "through" => l.through(self)?,
                        "pulled" => l.pulled(self)?,
                        w => return Err(strange(w)),
                    } { Entity::Spline(s) => s, _ => return Err("this copy has no base".into()) };
                    if base.recipe.doubles(&base.pts) { return Err("a point of this curve comes twice".into()); }
                    let round = base.recipe == Recipe::Ellipse || base.is_closed() || base.pts.first() == base.pts.last();
                    if ends.is_none() && !round { return Err("this copy needs two ends".into()); }
                    Entity::Beside(Arc::new(Beside { base, of, r, ends, level }))
                }
                "through" => l.through(self)?,
                "pulled" => l.pulled(self)?,
                "dot" => Entity::Dot { p: l.point(self)? },
                w => return Err(strange(w)),
            };
            match what {
                Entity::Line { a, b } if a == b => return Err("both ends of this line are the same point".into()),
                Entity::Arc { c, a, b } if c == a || c == b => return Err("the centre of this arc is also one of its ends".into()),
                Entity::Circle { r, .. } if !(r > 0.0) => return Err("a radius has to be more than zero".into()),
                _ => {}
            }
            let help = l.flag("help");
            self.ents.push(Drawn { id, what, help });
        } else if let Ok(id) = first.parse::<ConId>() {
            self.number(id.0, self.cons.last().map_or(0, |c| c.id.0))?;
            if self.index(EntityId(id.0)).is_some() { return Err(format!("the number {} is used twice", id.0)); }
            let c = self.read_constraint(id, &mut l)?;
            self.cons.push(c);
        } else {
            return Err(strange(first));
        }
        l.done().map(|()| false)
    }

    /// Numbers only go up, and never past the last one given.
    fn number(&self, n: u32, before: u32) -> Result<(), String> {
        if n <= before { return Err(format!("the number {n} comes after {before}")); }
        if n > self.n { return Err(format!("the number {n} was never given, the last one is {}", self.n)); }
        Ok(())
    }

    fn read_constraint(&self, id: ConId, l: &mut Line) -> Result<Constraint, String> {
        let kind = match l.word()? {
            "level" => K::Level(l.span(self)?),
            "upright" => K::Upright(l.span(self)?),
            "together" => K::Together(l.point(self)?, l.point(self)?),
            "fix" => K::Fix(l.point(self)?),
            "on" => K::On(l.point(self)?, l.thing(self)?),
            "middle" => K::Middle(l.point(self)?, l.thing(self)?),
            "parallel" => K::Parallel(l.thing(self)?, l.thing(self)?),
            "square" => K::Square(l.thing(self)?, l.thing(self)?),
            "inline" => K::Inline(l.thing(self)?, l.thing(self)?),
            "tangent" => K::Tangent(l.thing(self)?, l.thing(self)?),
            "curvature" => K::Curvature(l.thing(self)?, l.thing(self)?),
            "equal" => K::Equal(l.thing(self)?, l.thing(self)?),
            "concentric" => K::Concentric(l.thing(self)?, l.thing(self)?),
            "alike" => K::Alike(l.point(self)?, l.point(self)?, l.thing(self)?),
            "len" => K::Len(l.thing(self)?),
            "dist" => K::Dist { p: l.point(self)?, q: l.point(self)?, along: None },
            "width" => K::Dist { p: l.point(self)?, q: l.point(self)?, along: Some(Axis::X) },
            "height" => K::Dist { p: l.point(self)?, q: l.point(self)?, along: Some(Axis::Y) },
            "gap" => K::Gap(l.point(self)?, l.thing(self)?),
            "apart" => K::Apart(l.thing(self)?, l.thing(self)?),
            "dia" => K::Dia(l.thing(self)?),
            "rad" => K::Rad(l.thing(self)?),
            "angle" => K::Angle(l.thing(self)?, l.thing(self)?),
            w => return Err(strange(w)),
        };
        if self.refuse(&kind, None).is_some() { return Err(format!("{} cannot be asked of these", self.describe(&kind, None))); }
        let size = kind.is_size();
        let mut c = Constraint { id, kind, value: 0.0, text: None, name: None, side: None, driven: false, quiet: false, leader: None, flip: false };
        if size {
            l.expect("=")?;
            c.value = l.number()?;
            if c.value < 0.0 { return Err("a size is never below zero".into()); }
            if l.flag("sum") { c.text = Some(l.quoted()?); }
            if l.flag("name") { c.name = Some(l.quoted()?); }
        }
        if l.flag("side") {
            let w = l.word()?;
            c.side = Some(w.parse().ok().filter(|&s| kind.has_side(s)).ok_or_else(|| format!("{} is no side of it", cite(w)))?);
        }
        if size {
            if l.flag("as") { c.leader = Some(l.id("constraint")?); }
            c.driven = l.flag("follows");
        }
        c.quiet = l.flag("quiet");
        c.flip = l.flag("turned");
        Ok(c)
    }
}

fn write_spline(out: &mut String, s: &Spline) -> std::fmt::Result {
    match &s.recipe {
        Recipe::Through { n, handle, bend, closed } => {
            write!(out, "through {n}{}", if *closed { " closed" } else { "" })?;
            for (i, (p, h)) in s.pts.iter().zip(handle).enumerate() {
                write!(out, " {p}")?;
                if let Some(h) = h { write!(out, " to {}", s.pts[*h])?; }
                for (k, at) in [(0, 0), (1, n - 1)] { if let Some(b) = bend[k].filter(|_| i == at) { write!(out, " bend {}", s.pts[b])?; } }
            }
        }
        Recipe::Pulled { degree, knots, weights, closed } => {
            write!(out, "pulled {} degree {degree}{}", s.pts.len(), if *closed { " closed" } else { "" })?;
            for (i, p) in s.pts.iter().enumerate() { write!(out, " {p}")?; if let Some(w) = weights.get(i) { write!(out, " by {}", exact(*w))?; } }
            out.push_str(" knots");
            for k in knots { write!(out, " {}", exact(*k))?; }
        }
        Recipe::Ellipse => {}
    }
    Ok(())
}

/// How a constraint is called in the text.
fn word(k: &K) -> &'static str {
    match k {
        K::Level(_) => "level",
        K::Upright(_) => "upright",
        K::Together(..) => "together",
        K::Fix(_) => "fix",
        K::On(..) => "on",
        K::Middle(..) => "middle",
        K::Parallel(..) => "parallel",
        K::Square(..) => "square",
        K::Inline(..) => "inline",
        K::Tangent(..) => "tangent",
        K::Curvature(..) => "curvature",
        K::Equal(..) => "equal",
        K::Concentric(..) => "concentric",
        K::Alike(..) => "alike",
        K::Len(_) => "len",
        K::Dist { along: None, .. } => "dist",
        K::Dist { along: Some(Axis::X), .. } => "width",
        K::Dist { along: Some(Axis::Y), .. } => "height",
        K::Gap(..) => "gap",
        K::Apart(..) => "apart",
        K::Dia(_) => "dia",
        K::Rad(_) => "rad",
        K::Angle(..) => "angle",
    }
}

/// The shortest form that reads back as the same number.
fn exact(v: f64) -> String { if v.fract() == 0.0 && v.abs() < 1e15 { v.to_string() } else { format!("{v:?}") } }

/// Any text in quotes and on one line.
fn quote(t: &str) -> String {
    let mut out = String::with_capacity(t.len() + 2);
    out.push('"');
    for c in t.chars() {
        match c { '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"), '"' | '\\' => out.extend(['\\', c]), c => out.push(c) }
    }
    out.push('"');
    out
}

/// A word of the text in a sentence, cut short if it is long.
fn cite(w: &str) -> String {
    let mut c = w.chars();
    let short: String = c.by_ref().take(24).collect();
    format!("“{short}{}”", if c.next().is_some() { "…" } else { "" })
}
fn strange(w: &str) -> String { format!("{} means nothing here", cite(w)) }

/// What is left of a line.
struct Line<'a> { rest: &'a str }

impl<'a> Line<'a> {
    fn next(&mut self) -> Option<&'a str> {
        let rest = self.rest.trim_start_matches(' ');
        let (word, rest) = rest.split_once(' ').unwrap_or((rest, ""));
        self.rest = rest;
        (!word.is_empty()).then_some(word)
    }
    fn word(&mut self) -> Result<&'a str, String> { self.next().ok_or_else(|| "it stops too early".into()) }
    fn number(&mut self) -> Result<f64, String> {
        let w = self.word()?;
        let v = w.parse().ok().filter(|v: &f64| v.is_finite()).ok_or_else(|| format!("{} is not a number", cite(w)))?;
        if v.abs() < HUGE { Ok(v) } else { Err(format!("{} is far too large", cite(w))) }
    }
    fn count(&mut self) -> Result<u32, String> {
        let w = self.word()?;
        w.parse().map_err(|_| format!("{} is not a whole number", cite(w)))
    }
    fn expect(&mut self, what: &str) -> Result<(), String> {
        let w = self.word()?;
        if w == what { Ok(()) } else { Err(format!("“{what}” should come here, not {}", cite(w))) }
    }
    /// Takes the next word if it is this one.
    fn flag(&mut self, what: &str) -> bool {
        let mut ahead = Line { rest: self.rest };
        let is = ahead.next() == Some(what);
        if is { *self = ahead; }
        is
    }
    fn done(&mut self) -> Result<(), String> { self.next().map_or(Ok(()), |w| Err(strange(w))) }

    fn id<T: FromStr>(&mut self, what: &str) -> Result<T, String> {
        let w = self.word()?;
        w.parse().map_err(|_| format!("{} is no {what}", cite(w)))
    }
    fn point(&mut self, s: &Sketch) -> Result<PointId, String> {
        let p: PointId = self.id("point")?;
        s.point(p).map(|_| p).ok_or_else(|| format!("there is no {p}"))
    }
    /// `through 3 p1 to p4 bend p5 p2 p3`: points, some with a handle, and at the ends also with a bend.
    fn through(&mut self, s: &Sketch) -> Result<Entity, String> {
        let n = self.count()? as usize;
        let closed = self.flag("closed");
        let (mut pts, mut ends, mut handle, mut bend) = (vec![], vec![], vec![], [None; 2]);
        for i in 0..n {
            pts.push(self.point(s)?);
            let mut more = |l: &mut Self, word: &str| -> Result<Option<usize>, String> { Ok(if l.flag(word) { ends.push(l.point(s)?); Some(n + ends.len() - 1) } else { None }) };
            handle.push(more(self, "to")?);
            // a curve of two points can have one at both
            if i == 0 || i + 1 == n { bend[usize::from(i > 0)] = more(self, "bend")?; }
        }
        pts.extend(ends);
        Self::spline(pts, Recipe::Through { n, handle, bend, closed })
    }
    /// `pulled 3 degree 2 p1 by 1 p2 by 0.7 p3 by 1 knots 0 0 0 1 1 1`
    fn pulled(&mut self, s: &Sketch) -> Result<Entity, String> {
        let n = self.count()? as usize;
        self.expect("degree")?;
        let degree = self.count()? as usize;
        let closed = self.flag("closed");
        let (mut pts, mut weights, mut knots) = (vec![], vec![], vec![]);
        for _ in 0..n { pts.push(self.point(s)?); if self.flag("by") { weights.push(self.number()?); } }
        self.expect("knots")?;
        for _ in 0..n.saturating_add(degree) + 1 + if closed { degree } else { 0 } { knots.push(self.number()?); }
        Self::spline(pts, Recipe::Pulled { degree, knots, weights, closed })
    }
    fn spline(pts: Vec<PointId>, recipe: Recipe) -> Result<Entity, String> {
        if recipe.doubles(&pts) { return Err("a point of this curve comes twice".into()); }
        match recipe.wrong(pts.len()) { Some(why) => Err(why.trim_end_matches('.').to_lowercase()), None => Ok(Entity::Spline(Arc::new(Spline { pts, recipe }))) }
    }
    fn thing(&mut self, s: &Sketch) -> Result<EntityId, String> {
        let e: EntityId = self.id("line or circle")?;
        s.entity(e).map(|_| e).ok_or_else(|| format!("there is no {e}"))
    }
    fn span(&mut self, s: &Sketch) -> Result<Span, String> {
        if self.rest.trim_start().starts_with('p') { Ok(Span::Points(self.point(s)?, self.point(s)?)) } else { self.thing(s).map(Span::Line) }
    }
    fn quoted(&mut self) -> Result<String, String> {
        let open = || String::from("a text in quotes is missing or has no end");
        let mut c = self.rest.trim_start_matches(' ').strip_prefix('"').ok_or_else(open)?.chars();
        let mut out = String::new();
        loop {
            match c.next().ok_or_else(open)? {
                '"' => { self.rest = c.as_str(); return Ok(out); }
                '\\' => out.push(match c.next().ok_or_else(open)? { 'n' => '\n', 'r' => '\r', c @ ('"' | '\\') => c, _ => return Err("there is a “\\” too many".into()) }),
                c => out.push(c),
            }
        }
    }
}
