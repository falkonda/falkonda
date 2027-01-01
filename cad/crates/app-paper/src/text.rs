//! A sheet as plain text and back: one thing on each line, and every number exact to its last bit.

use crate::fits::General;
use crate::refs::{Part, Ref};
use crate::sheet::{Break, Cutting, Half, Paper, Pass, Sheet, SizeId, TableId, Title, View, ViewId, What};
use crate::size::{Along, Form, Machined, Measure, Size, Tolerance};
use crate::space::Look;
use crate::tables::{Change, Lists, Table};
use crate::template::{Logo, Page, Template, Word};
use crate::trace::{Rect, Trace};
use crate::units::Unit;
use kern_math::{Vec2, Vec3};
use std::fmt::Write;

/// Counts up when a text of today could no longer be read the way it is meant.
const VERSION: u32 = 2;
/// No sheet gives out so many numbers.
const LAST: u32 = 1 << 31;
/// Nothing on a sheet or in a part gets this large.
const HUGE: f64 = 1e12;

const LOOKS: [(&str, Look); 6] = [("front", Look::FRONT), ("above", Look::ABOVE), ("right", Look::RIGHT), ("left", Look::LEFT), ("below", Look::BELOW), ("back", Look::BACK)];
const FORMS: [&str; 14] = ["straight", "flat", "round", "cylinder", "line", "surface", "angle", "square", "parallel", "position", "coaxial", "symmetric", "runout", "fullrunout"];
const PARTS: [(&str, Part); 6] = [("face", Part::Face), ("edge", Part::Edge), ("end", Part::End), ("middle", Part::Middle), ("rim", Part::Rim), ("place", Part::Place)];

impl Sheet {
    /// The whole sheet as text, for a file. [`Sheet::from_text`] gives exactly the same one back.
    ///
    /// ```text
    /// paper 1 last 5
    /// sheet A3 scale 0.5 pen 0.5 general m third fits
    /// title title "Motor plate"
    /// v1 from above at 120 180.5 hidden smooth marks
    /// v2 section v1 0 -1 name "A" at 120 60 smooth marks through face 1 106 30 30 5
    /// v3 detail v1 middle 1 1012 20 5 0 r 6 name "B" at 300 90 smooth marks
    /// s4 v1 distance face 1 101 0 30 5 face 1 103 120 30 5 across at 0 12.5 held
    /// s5 v1 hole face 1 106 30 30 5 fit "H7" limits all
    /// end
    /// ```
    ///
    /// Numbers of views and sizes never change: `last` is the last one that was given, also when it is not in use any more.
    pub fn to_text(&self) -> String {
        let mut out = String::with_capacity(256 + 96 * (self.views.len() + self.sizes.len()));
        // writing to a string cannot fail
        let _ = self.write(&mut out);
        out
    }

    fn write(&self, out: &mut String) -> std::fmt::Result {
        writeln!(out, "paper {} last {}", self.version(), self.last)?;
        write!(out, "sheet {} scale {} pen {} general {}", self.paper.name(), exact(self.scale), exact(self.pen), self.general.letter())?;
        for (on, w) in [(self.upright, " upright"), (self.third, " third"), (self.parts, " parts"), (self.fits, " fits")] { if on { out.push_str(w); } }
        if self.list > 0 { write!(out, " list {}", self.list)?; }
        for (on, w) in [(self.unit == Unit::Inch, " inch"), (self.both, " both")] { if on { out.push_str(w); } }
        if let Some(n) = self.places { write!(out, " places {n}")?; }
        out.push('\n');
        let (t, plain) = (&self.title, Title::default());
        for ((name, v), (_, was)) in fields(t).into_iter().zip(fields(&plain)) { if v != was { writeln!(out, "title {name} {}", quote(v))?; } }
        if (t.page, t.pages) != (1, 1) { writeln!(out, "title page {} {}", t.page, t.pages)?; }
        for (n, v) in &t.more { writeln!(out, "title field {} {}", quote(n), quote(v))?; }
        if let Some(t) = &self.template { t.write(out, "look ")?; }
        for v in &self.views {
            write!(out, "{} ", v.id)?;
            match &v.what {
                What::From(l) => match LOOKS.iter().find(|x| x.1 == *l) { Some((n, _)) => write!(out, "from {n}")?, None => { write!(out, "from look")?; for d in [l.right, l.up, l.to] { point(out, d)?; } } },
                What::Beside { of, from } => write!(out, "beside {of} {} {}", exact(from.x), exact(from.y))?,
                What::Section { of, from, .. } => write!(out, "section {of} {} {}", exact(from.x), exact(from.y))?,
                What::Detail { of, at, r } => { write!(out, "detail {of}")?; thing(out, at)?; write!(out, " r {}", exact(*r))?; }
            }
            if !v.name.is_empty() { write!(out, " name {}", quote(&v.name))?; }
            write!(out, " at {} {}", exact(v.at.x), exact(v.at.y))?;
            if let Some(s) = v.scale { write!(out, " scale {}", exact(s))?; }
            for (on, w) in [(v.hidden, " hidden"), (v.smooth, " smooth"), (v.marks, " marks"), (v.shade, " shade"), (v.numbers, " numbers"), (v.apart, " apart"), (v.flat, " flat"), (v.loose, " loose")] { if on { out.push_str(w); } }
            for b in &v.breaks { write!(out, " break {}{} {}", if b.up { "up " } else { "" }, exact(b.from), exact(b.to))?; }
            for b in &v.turned { write!(out, " turned {b}")?; }
            if let What::Section { cut, .. } = &v.what {
                if let Some(h) = cut.half { out.push_str(if h == Half::Low { " half low" } else { " half high" }); }
                for p in &cut.through { out.push_str(" through"); thing(out, &p.at)?; if let Some(u) = &p.until { out.push_str(" until"); thing(out, u)?; } }
            }
            out.push('\n');
        }
        for s in &self.sizes {
            write!(out, "{} {} ", s.id, s.view)?;
            let along = |a: Along| match a { Along::Straight => "", Along::Across => " across", Along::Up => " up" };
            match &s.what {
                Measure::Distance { a, b, along: w } => { out.push_str("distance"); thing(out, a)?; thing(out, b)?; out.push_str(along(*w)); }
                Measure::Coordinate { of, zero, along: w } => { out.push_str("coordinate"); thing(out, of)?; thing(out, zero)?; out.push_str(along(*w)); }
                Measure::Angle { a, b } => { out.push_str("angle"); thing(out, a)?; thing(out, b)?; }
                Measure::Diameter { of } => { out.push_str("diameter"); thing(out, of)?; }
                Measure::Radius { of } => { out.push_str("radius"); thing(out, of)?; }
                Measure::Arc { of } => { out.push_str("arc"); thing(out, of)?; }
                Measure::Chamfer { of } => { out.push_str("chamfer"); thing(out, of)?; }
                Measure::Hole { of } => { out.push_str("hole"); thing(out, of)?; }
                Measure::Circle { of } => { out.push_str("circle"); thing(out, of)?; }
                Measure::Turn { of } => { out.push_str("turn"); thing(out, of)?; }
                Measure::Frame { of, form, value, round, most, to } => {
                    out.push_str("frame");
                    thing(out, of)?;
                    write!(out, " {} {}", FORMS[*form as usize], exact(*value))?;
                    for (on, w) in [(*round, " zone"), (*most, " most")] { if on { out.push_str(w); } }
                    if !to.is_empty() { write!(out, " to {}", quote(&to.iter().collect::<String>()))?; }
                }
                Measure::Datum { of, letter } => { out.push_str("datum"); thing(out, of)?; write!(out, " {}", quote(&letter.to_string()))?; }
                Measure::Finish { of, ra, machined } => { out.push_str("finish"); thing(out, of)?; write!(out, " {} {}", exact(*ra), match machined { Machined::Yes => "machined", Machined::Any => "any", Machined::No => "raw" })?; }
                Measure::Note { of, text } => { out.push_str("note"); match of { Some(r) => thing(out, r)?, None => out.push_str(" free") } write!(out, " {}", quote(text))?; }
            }
            match &s.tolerance {
                Tolerance::None => {}
                Tolerance::Fit { code, limits } => { write!(out, " fit {}", quote(code))?; if *limits { out.push_str(" limits"); } }
                Tolerance::Both(t) => write!(out, " both {}", exact(*t))?,
                Tolerance::Limits { up, lo } => write!(out, " off {} {}", exact(*up), exact(*lo))?,
                Tolerance::Range { up, lo } => write!(out, " range {} {}", exact(*up), exact(*lo))?,
                Tolerance::Exact => out.push_str(" exact"),
                Tolerance::Info => out.push_str(" info"),
            }
            if !s.before.is_empty() { write!(out, " before {}", quote(&s.before))?; }
            if !s.after.is_empty() { write!(out, " after {}", quote(&s.after))?; }
            if s.all { out.push_str(" all"); }
            if let Some(p) = s.at { write!(out, " at {} {}", exact(p.x), exact(p.y))?; }
            if s.held { out.push_str(" held"); }
            if let Some(c) = &s.changed { write!(out, " changed {}", quote(c))?; }
            if let Some(n) = s.places { write!(out, " places {n}")?; }
            out.push('\n');
        }
        for t in &self.tables {
            write!(out, "{} ", t.id)?;
            match &t.what {
                Lists::Holes { view, zero, each } => { write!(out, "holes {view}")?; if *each { out.push_str(" each"); } for r in zero { out.push_str(" zero"); thing(out, r)?; } }
                Lists::Bends { view } => write!(out, "bends {view}")?,
                Lists::Changes => out.push_str("changes"),
                Lists::Own(n) => write!(out, "own {}", quote(n))?,
            }
            if let Some(p) = t.at { write!(out, " at {} {}", exact(p.x), exact(p.y))?; }
            if t.across > 0 { write!(out, " across {}", t.across)?; }
            if t.held { out.push_str(" held"); }
            out.push('\n');
        }
        for c in &self.changes { writeln!(out, "change {} {} {} {}", quote(&c.letter), quote(&c.what), quote(&c.date), quote(&c.by))?; }
        for (id, t) in &self.known { writeln!(out, "known {id} {}", quote(t))?; }
        out.push_str("end\n");
        Ok(())
    }

    /// The oldest version that can read this sheet.
    pub fn version(&self) -> u32 {
        let lists = self.tables.is_empty() && self.changes.is_empty() && self.known.is_empty();
        let units = self.unit == Unit::Mm && !self.both && self.places.is_none() && self.title.tolerances.is_empty() && self.title.more.is_empty() && self.template.is_none() && !self.paper.american();
        if lists && units && !self.views.iter().any(|v| v.flat) && self.sizes.iter().all(|s| s.changed.is_none() && s.places.is_none()) { 1 } else { VERSION }
    }

    /// Reads what [`Sheet::to_text`] wrote. A damaged text is refused, with the line and what is wrong with it.
    pub fn from_text(text: &str) -> Result<Self, String> {
        let mut lines = text.lines().zip(1..).map(|(l, i)| (Line { rest: l.trim_end() }, i)).filter(|(l, _)| !l.rest.is_empty());
        let bad = |i: u32, why: String| format!("Line {i} of this sheet is damaged: {why}.");
        let mut s = Self { fits: false, ..Self::default() };

        let Some((mut head, i)) = lines.next() else { return Err("This sheet is empty: not even its first line is there.".into()) };
        if head.next() != Some("paper") { return Err("This is not the text of a sheet.".into()); }
        if head.count().map_err(|e| bad(i, e))? > VERSION { return Err("This sheet was saved by a newer version, which writes things this one does not know.".into()); }
        s.last = (|| { head.expect("last")?; let n = head.count()?; if n > LAST { return Err(format!("the number {n} was never given")); } head.done().map(|()| n) })().map_err(|e| bad(i, e))?;

        let mut end = false;
        for (line, i) in lines {
            if end { return Err(bad(i, "nothing may follow after the end".into())); }
            end = s.read(line).map_err(|e| bad(i, e))?;
        }
        if !end { return Err("The end of this sheet is missing.".into()); }
        for v in &s.views {
            let Some(of) = v.what.of() else { continue };
            // every view has to lead back to one that stands by itself
            let (mut now, mut n) = (Some(of), 0);
            while let Some(id) = now { let Some(p) = s.view(id) else { return Err(format!("This sheet is damaged: {} is made from {id}, which is not there.", v.id)) }; n += 1; if n > s.views.len() { return Err(format!("This sheet is damaged: {} is made from itself.", v.id)); } now = p.what.of(); }
        }
        for t in &s.tables { if let Some(view) = t.what.view() && s.view(view).is_none() { return Err(format!("This sheet is damaged: the table {} is about {view}, which is not there.", t.id)); } }
        for q in &s.sizes { if s.view(q.view).is_none() { return Err(format!("This sheet is damaged: {} stands in {}, which is not there.", q.id, q.view)); } }
        Ok(s)
    }

    /// Reads one line. `true` for the last one.
    fn read(&mut self, mut l: Line) -> Result<bool, String> {
        let first = l.word()?;
        match first {
            "end" => { l.done()?; return Ok(true); }
            "sheet" => {
                let w = l.word()?;
                self.paper = Paper::ISO.into_iter().chain(Paper::ANSI).find(|p| p.name() == w).ok_or_else(|| format!("{} is no paper", cite(w)))?;
                l.expect("scale")?;
                self.scale = l.size()?;
                l.expect("pen")?;
                self.pen = l.size()?;
                l.expect("general")?;
                let w = l.word()?;
                self.general = w.chars().next().filter(|_| w.len() == 1).and_then(General::from_letter).ok_or_else(|| strange(w))?;
                (self.upright, self.third, self.parts, self.fits) = (l.flag("upright"), l.flag("third"), l.flag("parts"), l.flag("fits"));
                if l.flag("list") { self.list = l.count()?; }
                self.unit = if l.flag("inch") { Unit::Inch } else { Unit::Mm };
                self.both = l.flag("both");
                self.places = l.places()?;
            }
            "title" => {
                let w = l.word()?;
                if w == "page" { (self.title.page, self.title.pages) = (l.count()?, l.count()?); } else if w == "field" { let n = l.quoted()?; self.title.more.push((n, l.quoted()?)); } else {
                    let t = l.quoted()?;
                    *field(&mut self.title, w).ok_or_else(|| strange(w))? = t;
                }
            }
            "look" => std::sync::Arc::make_mut(self.template.get_or_insert_default()).read(&mut l)?,
            "change" => { let mut q = || l.quoted(); let c = Change { letter: q()?, what: q()?, date: q()?, by: q()? }; self.changes.push(c); }
            "known" => { let id = l.count()?; self.number(id, 0)?; self.known.push((id, l.quoted()?)); }
            w if id(w, 't').is_some() => {
                let n = id(w, 't').unwrap_or(0);
                self.number(n, self.tables.last().map_or(0, |t| t.id.0))?;
                if self.view(ViewId(n)).is_some() || self.get(SizeId(n)).is_some() { return Err(format!("the number {n} is used twice")); }
                let what = match l.word()? {
                    "holes" => { let view = l.view()?; let each = l.flag("each"); let mut zero = vec![]; while l.flag("zero") { zero.push(l.thing()?); } Lists::Holes { view, zero, each } }
                    "bends" => Lists::Bends { view: l.view()? },
                    "changes" => Lists::Changes,
                    "own" => Lists::Own(l.quoted()?),
                    w => return Err(strange(w)),
                };
                let at = if l.flag("at") { Some(Vec2::new(l.number()?, l.number()?)) } else { None };
                let across = if l.flag("across") { l.count()? } else { 0 };
                let held = l.flag("held");
                if held && at.is_none() { return Err("a table that is held needs a place".into()); }
                self.tables.push(Table { id: TableId(n), what, at, across, held });
            }
            w => match (id(w, 'v'), id(w, 's')) {
                (Some(n), _) => { self.number(n, self.views.last().map_or(0, |v| v.id.0))?; let v = self.read_view(ViewId(n), &mut l)?; self.views.push(v); }
                (_, Some(n)) => {
                    self.number(n, self.sizes.last().map_or(0, |v| v.id.0))?;
                    if self.view(ViewId(n)).is_some() { return Err(format!("the number {n} is used twice")); }
                    let v = read_size(SizeId(n), &mut l)?;
                    self.sizes.push(v);
                }
                _ => return Err(strange(w)),
            },
        }
        l.done().map(|()| false)
    }

    /// Numbers only go up, and never past the last one given.
    fn number(&self, n: u32, before: u32) -> Result<(), String> {
        if n <= before { return Err(format!("the number {n} comes after {before}")); }
        if n > self.last { return Err(format!("the number {n} was never given, the last one is {}", self.last)); }
        Ok(())
    }

    fn read_view(&self, id: ViewId, l: &mut Line) -> Result<View, String> {
        let side = |l: &mut Line| -> Result<(ViewId, Vec2), String> { let of = l.view()?; let d = Vec2::new(l.number()?, l.number()?); if d.norm() < 1e-9 { return Err("a view needs a side to look from".into()); } Ok((of, d)) };
        let mut what = match l.word()? {
            "from" => match l.word()? {
                "look" => { let look = Look { right: l.point()?, up: l.point()?, to: l.point()? }; if !look.sound() { return Err("nobody can look like this".into()); } What::From(look) }
                w => What::From(LOOKS.iter().find(|x| x.0 == w).ok_or_else(|| strange(w))?.1),
            },
            "beside" => { let (of, from) = side(l)?; What::Beside { of, from } }
            "section" => { let (of, from) = side(l)?; What::Section { of, from, cut: Cutting::default() } }
            "detail" => { let (of, at) = (l.view()?, l.thing()?); l.expect("r")?; What::Detail { of, at, r: l.size()? } }
            w => return Err(strange(w)),
        };
        let name = if l.flag("name") { l.quoted()? } else { String::new() };
        l.expect("at")?;
        let at = Vec2::new(l.number()?, l.number()?);
        let scale = if l.flag("scale") { Some(l.size()?) } else { None };
        let [hidden, smooth, marks, shade, numbers, apart, flat, loose] = ["hidden", "smooth", "marks", "shade", "numbers", "apart", "flat", "loose"].map(|w| l.flag(w));
        let mut breaks = vec![];
        while l.flag("break") { let up = l.flag("up"); breaks.push(Break { up, from: l.number()?, to: l.number()? }); }
        let mut turned = vec![];
        while l.flag("turned") { turned.push(l.whole()?); }
        if let What::Section { cut, .. } = &mut what {
            if l.flag("half") { cut.half = Some(match l.word()? { "low" => Half::Low, "high" => Half::High, w => return Err(strange(w)) }); }
            while l.flag("through") { let at = l.thing()?; cut.through.push(Pass { at, until: if l.flag("until") { Some(l.thing()?) } else { None } }); }
        }
        Ok(View { id, what, at, scale, name, hidden, smooth, marks, shade, numbers, apart, flat, loose, breaks, turned })
    }
}

fn read_size(id: SizeId, l: &mut Line) -> Result<Size, String> {
    let view = l.view()?;
    let along = |l: &mut Line| if l.flag("across") { Along::Across } else if l.flag("up") { Along::Up } else { Along::Straight };
    let what = match l.word()? {
        "distance" => Measure::Distance { a: l.thing()?, b: l.thing()?, along: along(l) },
        "coordinate" => Measure::Coordinate { of: l.thing()?, zero: l.thing()?, along: along(l) },
        "angle" => Measure::Angle { a: l.thing()?, b: l.thing()? },
        "diameter" => Measure::Diameter { of: l.thing()? },
        "radius" => Measure::Radius { of: l.thing()? },
        "arc" => Measure::Arc { of: l.thing()? },
        "chamfer" => Measure::Chamfer { of: l.thing()? },
        "hole" => Measure::Hole { of: l.thing()? },
        "circle" => Measure::Circle { of: l.thing()? },
        "turn" => Measure::Turn { of: l.thing()? },
        "frame" => {
            let of = l.thing()?;
            let w = l.word()?;
            let form = FORMS.iter().position(|f| *f == w).map(|i| Form::ALL[i]).ok_or_else(|| strange(w))?;
            let value = l.number()?;
            Measure::Frame { of, form, value, round: l.flag("zone"), most: l.flag("most"), to: if l.flag("to") { l.quoted()?.chars().collect() } else { vec![] } }
        }
        "datum" => { let of = l.thing()?; let t = l.quoted()?; let mut c = t.chars(); match (c.next(), c.next()) { (Some(letter), None) => Measure::Datum { of, letter }, _ => return Err("a datum has one letter".into()) } }
        "finish" => Measure::Finish { of: l.thing()?, ra: l.number()?, machined: match l.word()? { "machined" => Machined::Yes, "any" => Machined::Any, "raw" => Machined::No, w => return Err(strange(w)) } },
        "note" => Measure::Note { of: if l.flag("free") { None } else { Some(l.thing()?) }, text: l.quoted()? },
        w => return Err(strange(w)),
    };
    let tolerance = if l.flag("fit") { Tolerance::Fit { code: l.quoted()?, limits: l.flag("limits") } }
        else if l.flag("both") { Tolerance::Both(l.number()?) }
        else if l.flag("off") { Tolerance::Limits { up: l.number()?, lo: l.number()? } }
        else if l.flag("range") { Tolerance::Range { up: l.number()?, lo: l.number()? } }
        else if l.flag("exact") { Tolerance::Exact } else if l.flag("info") { Tolerance::Info } else { Tolerance::None };
    let before = if l.flag("before") { l.quoted()? } else { String::new() };
    let after = if l.flag("after") { l.quoted()? } else { String::new() };
    let all = l.flag("all");
    let at = if l.flag("at") { Some(Vec2::new(l.number()?, l.number()?)) } else { None };
    let held = l.flag("held");
    if held && at.is_none() { return Err("a size that is held needs a place".into()); }
    let changed = if l.flag("changed") { Some(l.quoted()?) } else { None };
    let places = l.places()?;
    Ok(Size { id, view, what, tolerance, before, after, all, at, held, changed, places })
}

fn fields(t: &Title) -> [(&'static str, &str); 10] {
    [("title", &t.title), ("number", &t.number), ("revision", &t.revision), ("material", &t.material), ("mass", &t.mass), ("by", &t.by), ("date", &t.date), ("surfaces", &t.surfaces), ("edges", &t.edges), ("tolerances", &t.tolerances)]
}
fn field<'a>(t: &'a mut Title, name: &str) -> Option<&'a mut String> {
    Some(match name { "title" => &mut t.title, "number" => &mut t.number, "revision" => &mut t.revision, "material" => &mut t.material, "mass" => &mut t.mass, "by" => &mut t.by, "date" => &mut t.date, "surfaces" => &mut t.surfaces, "edges" => &mut t.edges, "tolerances" => &mut t.tolerances, _ => return None })
}

fn point(out: &mut String, p: Vec3) -> std::fmt::Result { write!(out, " {} {} {}", exact(p.x), exact(p.y), exact(p.z)) }
fn thing(out: &mut String, r: &Ref) -> std::fmt::Result {
    write!(out, " {}", PARTS.iter().find(|p| p.1 == r.part).map_or("place", |p| p.0))?;
    if r.part != Part::Place { write!(out, " {} {}", r.body, r.id)?; }
    point(out, r.near)
}

fn id(w: &str, c: char) -> Option<u32> { w.strip_prefix(c)?.parse().ok().filter(|n| *n > 0) }

/// The shortest form that reads back as the same number.
fn exact(v: f64) -> String { if v == 0.0 && v.is_sign_negative() { "-0".into() } else if v.fract() == 0.0 && v.abs() < 1e15 { v.to_string() } else { format!("{v:?}") } }

/// Any text in quotes and on one line.
fn quote(t: &str) -> String {
    let mut out = String::with_capacity(t.len() + 2);
    out.push('"');
    for c in t.chars() { match c { '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"), '"' | '\\' => out.extend(['\\', c]), c => out.push(c) } }
    out.push('"');
    out
}

impl Template {
    /// For a file of its own. [`Template::from_text`] gives the same one back.
    pub fn to_text(&self) -> String { let mut out = String::from("template 1\n"); let _ = self.write(&mut out, ""); out.push_str("end\n"); out }
    pub fn from_text(text: &str) -> Result<Self, String> {
        let mut lines = text.lines().zip(1..).filter(|l| !l.0.trim().is_empty());
        let mut t = Self::default();
        let Some((head, _)) = lines.next() else { return Err("This template is empty.".into()) };
        match head.trim_end().strip_prefix("template ").map(str::parse::<u32>) { Some(Ok(1)) => {} Some(Ok(_)) => return Err("This template was saved by a newer version.".into()), _ => return Err("This is no template for drawings.".into()) }
        let mut end = false;
        for (l, i) in lines {
            if end { return Err(format!("Line {i} of this template is damaged: nothing may follow after the end.")); }
            if l.trim_end() == "end" { end = true; continue; }
            t.read(&mut Line { rest: l.trim_end() }).map_err(|e| format!("Line {i} of this template is damaged: {e}."))?;
        }
        if end { Ok(t) } else { Err("The end of this template is missing.".into()) }
    }

    fn write(&self, out: &mut String, pre: &str) -> std::fmt::Result {
        let row = |out: &mut String, l: &[f64]| -> std::fmt::Result { for v in l { write!(out, " {}", exact(*v))?; } out.push('\n'); Ok(()) };
        let points = |l: &[Vec2]| l.iter().flat_map(|p| [p.x, p.y]).collect::<Vec<_>>();
        writeln!(out, "{pre}name {}", quote(&self.name))?;
        if !self.company.is_empty() { writeln!(out, "{pre}company {}", quote(&self.company))?; }
        if let Some(g) = &self.logo { writeln!(out, "{pre}logo {}", exact(g.wide))?; for e in &g.edges { write!(out, "{pre}edge")?; row(out, &points(e))?; } }
        for (n, v) in &self.more { writeln!(out, "{pre}field {} {}", quote(n), quote(v))?; }
        for p in &self.pages {
            write!(out, "{pre}page")?;
            row(out, &[p.size.x, p.size.y, p.inner.min.x, p.inner.min.y, p.inner.max.x, p.inner.max.y])?;
            for k in &p.keep { write!(out, "{pre}keep")?; row(out, &[k.min.x, k.min.y, k.max.x, k.max.y])?; }
            for (t, pen) in &p.lines {
                let (n, l) = match t { Trace::Line { a, b } => ("line", vec![a.x, a.y, b.x, b.y]), Trace::Arc { c, r, from, sweep } => ("arc", vec![c.x, c.y, *r, *from, *sweep]), Trace::Ellipse { c, p, q, from, sweep } => ("oval", vec![c.x, c.y, p.x, p.y, q.x, q.y, *from, *sweep]), Trace::Run(l) => ("run", points(l)) };
                write!(out, "{pre}{n} {}", exact(*pen))?;
                row(out, &l)?;
            }
            for w in &p.words { writeln!(out, "{pre}word {} {} {} {} {} {} {}", exact(w.at.x), exact(w.at.y), exact(w.h), exact(w.turn), exact(w.side), exact(w.room), quote(&w.text))?; }
        }
        Ok(())
    }
    /// Reads one line.
    fn read(&mut self, l: &mut Line) -> Result<(), String> {
        fn numbers<const N: usize>(l: &mut Line) -> Result<[f64; N], String> { let mut v = [0.0; N]; for v in &mut v { *v = l.number()?; } Ok(v) }
        fn points(l: &mut Line) -> Result<Vec<Vec2>, String> { let mut v = vec![]; while !l.rest.trim().is_empty() { v.push(Vec2::new(l.number()?, l.number()?)); } if v.len() < 2 { return Err("a line needs two ends".into()); } Ok(v) }
        let rect = |[a, b, c, d]: [f64; 4]| if a <= c && b <= d { Ok(Rect { min: Vec2::new(a, b), max: Vec2::new(c, d) }) } else { Err(String::from("a box is turned inside out")) };
        let w = l.word()?;
        match w {
            "name" => self.name = l.quoted()?,
            "company" => self.company = l.quoted()?,
            "logo" => self.logo = Some(Logo { wide: l.size()?, edges: vec![] }),
            "edge" => { let p = points(l)?; self.logo.as_mut().ok_or("there is no logo yet")?.edges.push(p); }
            "field" => { let n = l.quoted()?; self.more.push((n, l.quoted()?)); }
            "page" => { let size = Vec2::new(l.size()?, l.size()?); self.pages.push(Page { size, lines: vec![], words: vec![], inner: rect(numbers(l)?)?, keep: vec![] }); }
            w => {
                let p = self.pages.last_mut().ok_or_else(|| strange(w))?;
                match w {
                    "keep" => p.keep.push(rect(numbers(l)?)?),
                    "word" => { let [x, y, h, turn, side, room] = numbers(l)?; if h <= 0.0 { return Err("letters need a height".into()); } p.words.push(Word { at: Vec2::new(x, y), text: l.quoted()?, h, turn, side, room }); }
                    "line" | "arc" | "oval" | "run" => {
                        let pen = l.number()?;
                        let v = Vec2::new;
                        p.lines.push((match w {
                            "line" => { let [a, b, c, d] = numbers(l)?; Trace::line(v(a, b), v(c, d)) }
                            "arc" => { let [x, y, r, from, sweep] = numbers(l)?; if r <= 0.0 { return Err("a circle needs a radius".into()); } Trace::Arc { c: v(x, y), r, from, sweep } }
                            "oval" => { let [x, y, a, b, c, d, from, sweep] = numbers(l)?; Trace::Ellipse { c: v(x, y), p: v(a, b), q: v(c, d), from, sweep } }
                            _ => Trace::Run(points(l)?),
                        }, pen));
                    }
                    w => return Err(strange(w)),
                }
            }
        }
        l.done()
    }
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
    /// A number above zero.
    fn size(&mut self) -> Result<f64, String> { let v = self.number()?; if v > 0.0 { Ok(v) } else { Err(format!("{} has to be more than zero", cite(&exact(v)))) } }
    fn count(&mut self) -> Result<u32, String> { let w = self.word()?; w.parse().map_err(|_| format!("{} is not a whole number", cite(w))) }
    fn whole(&mut self) -> Result<u64, String> { let w = self.word()?; w.parse().map_err(|_| format!("{} is not a whole number", cite(w))) }
    fn expect(&mut self, what: &str) -> Result<(), String> { let w = self.word()?; if w == what { Ok(()) } else { Err(format!("“{what}” should come here, not {}", cite(w))) } }
    /// Takes the next word if it is this one.
    fn flag(&mut self, what: &str) -> bool {
        let mut ahead = Line { rest: self.rest };
        let is = ahead.next() == Some(what);
        if is { *self = ahead; }
        is
    }
    fn done(&mut self) -> Result<(), String> { self.next().map_or(Ok(()), |w| Err(strange(w))) }
    /// `places 3`, if it is there.
    fn places(&mut self) -> Result<Option<u8>, String> { if !self.flag("places") { return Ok(None); } let n = self.count()?; u8::try_from(n).ok().filter(|n| *n <= 6).map(Some).ok_or_else(|| format!("nobody writes {n} decimals")) }
    fn view(&mut self) -> Result<ViewId, String> { let w = self.word()?; id(w, 'v').map(ViewId).ok_or_else(|| format!("{} is no view", cite(w))) }
    fn point(&mut self) -> Result<Vec3, String> { Ok(Vec3::new(self.number()?, self.number()?, self.number()?)) }
    fn thing(&mut self) -> Result<Ref, String> {
        let w = self.word()?;
        let part = PARTS.iter().find(|p| p.0 == w).ok_or_else(|| format!("{} is nothing a size could be taken from", cite(w)))?.1;
        let (body, id) = if part == Part::Place { (0, 0) } else { (self.whole()?, self.whole()?) };
        Ok(Ref { part, body, id, near: self.point()? })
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
