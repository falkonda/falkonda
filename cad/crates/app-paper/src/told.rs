//! What a size says: its value as the part has it, its words, and what on the paper it holds on to.

use ecad_say::{Said, plain, say};
use crate::block::{Bit, Block};
use crate::features::{Features, Hole, SAME, Step};
use crate::figure::{End, Ready, Rim, Shape, Tie};
use crate::marks::{Mark, reach};
use crate::once::Kind;
use crate::refs::{Found, GONE, Part, Ref, Spot};
use crate::sheet::Sheet;
use crate::size::{Along, Measure, Size, Tolerance};
use crate::solid::Sits;
use crate::solids::{Lay, Solids};
use crate::stand::{Stand, Trouble};
use crate::trace::{Trace, polar};
use crate::units::Style;
use crate::words::num;
use kern_math::{Vec2, Vec3};
use std::f64::consts::{PI, TAU};

/// The words of a size in one row, for tables and lists.
pub(crate) fn say(rows: &[Vec<Bit>]) -> String {
    let one = |b: &Bit| match b { Bit::Text(t) | Bit::Finish { text: t, .. } => t.clone(), Bit::Exact(t) => format!("[{t}]"), Bit::Stack(a, b) => format!("{a} / {b}"), Bit::Range(a, b) => plain!("{b} to {a}"), Bit::Cells(l) => l.join(" "), Bit::Change(_) => String::new() };
    rows.iter().flatten().map(one).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ").replace(" , ", ", ")
}

/// The number of a size with everything around it.
fn number(q: &Size, count: usize, sign: &str, v: f64, unit: &str, sty: &Style) -> Vec<Bit> {
    let many = if count > 1 { format!("{count}× ") } else { String::new() };
    // degrees are the same everywhere
    let turn = Style::default();
    let (sty, long) = if unit.is_empty() { (sty, true) } else { (&turn, false) };
    let n = if long { sty.digits(&q.tolerance, v) } else { 0 };
    let show = |v: f64| format!("{sign}{}{unit}", if long { sty.put(v, n) } else { num(v, 2) });
    let signed = |v: f64| sty.signed(v, n);
    let (pre, plain) = (format!("{many}{}", q.before), show(v));
    // the same in the other unit, in brackets behind it; what is no number stands only once
    if long && let Some(o) = sty.other() {
        let bare = |t: Tolerance, before: &str| Size { tolerance: t, before: before.into(), after: String::new(), ..q.clone() };
        let mut out = number(&bare(q.tolerance.clone(), &q.before), count, sign, v, unit, &Style { both: false, ..*sty });
        let t = match &q.tolerance { Tolerance::Fit { limits: true, .. } => q.tolerance.limits(v).ok().flatten().map_or(Tolerance::None, |(up, lo)| Tolerance::Limits { up, lo }), Tolerance::Fit { .. } | Tolerance::Info | Tolerance::Exact => Tolerance::None, t => t.clone() };
        let more = number(&bare(t, ""), 1, if sign == "−" { sign } else { "" }, v, unit, &o);
        match (&mut out[..], &more[..]) {
            ([.., Bit::Text(a)], [Bit::Text(b)]) => a.push_str(&format!(" [{b}]")),
            (_, [Bit::Text(b)]) => out.push(Bit::Text(format!("[{b}]"))),
            _ => { out.push(Bit::Text("[".into())); out.extend(more); out.push(Bit::Text("]".into())); }
        }
        if !q.after.is_empty() { match out.last_mut() { Some(Bit::Text(t)) => t.push_str(&q.after), _ => out.push(Bit::Text(q.after.clone())) } }
        return out;
    }
    let mut out = match &q.tolerance {
        Tolerance::None => vec![Bit::Text(format!("{pre}{plain}{}", q.after))],
        Tolerance::Info => vec![Bit::Text(format!("{pre}({plain}){}", q.after))],
        Tolerance::Both(t) => vec![Bit::Text(format!("{pre}{plain} ±{}{unit}{}", sty.off(*t, n), q.after))],
        Tolerance::Fit { code, limits } => {
            let mut l = vec![Bit::Text(format!("{pre}{plain} {code}{}", q.after))];
            if *limits && let Ok(Some((up, lo))) = q.tolerance.limits(v) { l.push(Bit::Stack(signed(up), signed(lo))); }
            l
        }
        Tolerance::Limits { up, lo } => {
            let (up, lo) = (up.max(*lo), up.min(*lo));
            if (up + lo).abs() < 1e-9 { vec![Bit::Text(format!("{pre}{plain} ±{}{unit}{}", sty.off(up, n), q.after))] } else { vec![Bit::Text(format!("{pre}{plain}{}", q.after)), Bit::Stack(signed(up), signed(lo))] }
        }
        Tolerance::Range { up, lo } => { let r = Bit::Range(show(v + up.max(*lo)), show(v + up.min(*lo))); if pre.is_empty() { vec![r] } else { vec![Bit::Text(pre.trim_end().into()), r] } }
        Tolerance::Exact => { let b = Bit::Exact(plain); if pre.is_empty() { vec![b] } else { vec![Bit::Text(pre.trim_end().into()), b] } }
    };
    if matches!(q.tolerance, Tolerance::Range { .. } | Tolerance::Exact) && !q.after.is_empty() { out.push(Bit::Text(q.after.clone())); }
    out
}

/// What is told of a hole: `6× ⌀5 ↧ 10`, and a row for every wider part.
pub(crate) fn hole_rows(f: &Features, h: &Hole, count: usize, q: &Size, sty: &Style) -> Vec<Vec<Bit>> {
    let Some(core) = f.core(h) else { return vec![] };
    let cylinder = |s: &Step| matches!(f.walls[s.wall].sits, Sits::Cylinder { .. });
    // the drill's tip does not count, a rounded floor does
    let depth = h.steps.iter().filter(|s| s.e > SAME).map(|s| s.to).fold(core.to, f64::max);
    let deep = |d: f64| format!(" ↧ {}", sty.told(d));
    let end = if h.through { ", through".to_string() } else { deep(depth) };
    let mut rows = vec![];
    match &h.thread {
        Some(t) => {
            let many = if count > 1 { format!("{count}× ") } else { String::new() };
            let own = t.depth.filter(|d| !h.through || *d < depth - SAME);
            rows.push(vec![Bit::Text(format!("{many}{}{}{}{}", q.before, t.name, own.map_or(end.clone(), deep), q.after))]);
            // where the thread is shorter than its hole, the hole is told as well
            if own.is_some_and(|d| d < depth - SAME) && (core.d - t.d).abs() > SAME { rows.push(vec![Bit::Text(format!("⌀{}{end}", sty.told(core.d)))]); }
        }
        None => {
            let mut row = number(q, count, "⌀", core.d, "", sty);
            match row.last_mut() { Some(Bit::Text(t)) => t.push_str(&end), _ => row.push(Bit::Text(end.trim_start_matches(", ").trim_start().into())) }
            rows.push(row);
        }
    }
    let at = h.steps.iter().position(|s| s.wall == core.wall).unwrap_or(0);
    for (i, s) in h.steps.iter().enumerate() {
        if i == at || s.d.max(s.e) <= core.d + SAME { continue; }
        let behind = if i > at { ", from behind" } else { "" };
        if cylinder(s) { let own = if i < at { s.to } else { h.steps[h.steps.len() - 1].to - s.from }; rows.push(vec![Bit::Text(format!("⌴ ⌀{}{}{behind}", sty.told(s.d), deep(own)))]); }
        else if let Sits::Cone { half, .. } = f.walls[s.wall].sits && s.e > SAME { rows.push(vec![Bit::Text(format!("⌵ ⌀{} × {}°{behind}", sty.told(s.d.max(s.e)), num(2.0 * half.to_degrees(), 2)))]); }
        else if let Sits::Torus { minor, .. } = f.walls[s.wall].sits && !f.walls[s.wall].hollow { rows.push(vec![Bit::Text(plain!("R{} at the edge{behind}", sty.told(minor)))]); }
    }
    rows
}

/// The hole something belongs to.
pub(crate) fn hole_of(all: &Solids, r: Found) -> Option<(usize, usize)> {
    match r {
        Found::Face(b, f) => all.features(b).hole(f as u32).map(|h| (b, h)),
        Found::Edge(b, e) => all.all[b].edges[e].faces.iter().find_map(|f| all.features(b).hole(*f)).map(|h| (b, h)),
        Found::Point(_) => None,
    }
}
/// The round wall something belongs to.
fn wall_of(all: &Solids, r: Found) -> Option<(usize, usize)> {
    let of = |b: usize, f: u32| all.features(b).of.get(f as usize).copied().filter(|w| *w != crate::known::NONE).map(|w| (b, w as usize));
    match r { Found::Face(b, f) => of(b, f as u32), Found::Edge(b, e) => all.all[b].edges[e].faces.iter().find_map(|f| of(b, *f)), Found::Point(_) => None }
}

fn off() -> Said { say!("It is cut off in this view.") }
fn apart() -> Said { say!("They lie in two planes of the cut, which are turned into one here. Only heights are true across them.") }

impl Stand {
    /// The part of something straight that is shown. What is cut off has no end one could measure to.
    fn seen(&self, a: Vec2, b: Vec2) -> Result<(Vec2, Vec2), Said> {
        // what borders on the face that stands alone ends where that does
        if let Some(r) = &self.face && let Some(n) = (b - a).normalized().map(|d| d.perp() * (1e-5 * r.on.w().max(r.on.h()))) {
            let l = [n, -n].into_iter().map(|n| r.clip(&Trace::line(a + n, b + n)).into_iter().map(|t| t.ends().map(|p| p - n)).collect::<Vec<_>>()).find(|l| !l.is_empty());
            if let Some(l) = l { return Ok((l[0][0], l[l.len() - 1][1])); }
        }
        if !self.clipped() { return Ok((a, b)); }
        if a.dist(b) < 1e-9 { return if self.shows(a) { Ok((a, b)) } else { Err(off()) }; }
        let mut l = match self.strip { None => vec![Trace::line(a, b)], Some((d, lo, hi)) => crate::unfold::strip(&Trace::line(a, b), d, lo, hi) };
        if let Some(c) = &self.crop { l = l.iter().flat_map(|t| c.clip(t)).collect(); }
        let (Some(f), Some(z)) = (l.first(), l.last()) else { return Err(off()) };
        Ok((f.ends()[0], z.ends()[1]))
    }
    /// A circle none of whose arcs is drawn may be pointed at from everywhere, but not where it is cut off.
    fn full(&self, s: Shape) -> Result<Shape, Said> {
        if !self.clipped() { return Ok(full(s)); }
        let mid = |r: &Rim| self.shows(self.fold.back(r.c));
        match s {
            Shape::Round(mut l) => { l.retain(|r| !r.arcs.is_empty() || mid(r)); if l.is_empty() { Err(off()) } else { Ok(full(Shape::Round(l))) } }
            s => Ok(s),
        }
    }
    fn shown(&self, s: Shape) -> Result<Shape, Said> {
        if !self.clipped() { return Ok(s); }
        match s { Shape::Spots { mut at, dot } => { at.retain(|p| self.shows(self.fold.back(p.0))); if at.is_empty() { Err(off()) } else { Ok(Shape::Spots { at, dot }) } } s => Ok(s) }
    }
    fn paper(&self, d: Vec2) -> Vec2 { self.fold.dir(d) }
    fn see(&self, p: Vec3) -> Vec2 { self.fold.on(self.look.at(p)) }
    /// A circle of the view on the paper, with those of its arcs that are drawn.
    fn rim(&self, c: Vec2, r: f64) -> Rim {
        let close = 1e-5 * (1.0 + r) + 1e-4 * r;
        let mut best: Vec<(f64, f64)> = vec![];
        for kind in [Kind::Visible, Kind::Hidden] {
            for i in self.flat.lines.iter().filter(|i| i.kind == kind) {
                let Trace::Arc { c: o, r: q, .. } = i.trace else { continue };
                if o.dist(c) > close || (q - r).abs() > close { continue; }
                for t in self.lay(&i.trace) { if let Trace::Arc { from, sweep, .. } = t { best.push(if sweep < 0.0 { (from + sweep, -sweep) } else { (from, sweep) }); } }
            }
            if !best.is_empty() { break; }
        }
        Rim { c: self.fold.on(c), r: r * self.scale(), arcs: best }
    }
}

pub(crate) type Told = (Shape, Vec<Vec<Bit>>, f64, Tie);

impl Sheet {
    /// A size with its words and what it holds on to, or why it cannot be drawn.
    pub(crate) fn ready(&self, all: &Solids, s: &Stand, marks: &[Mark], q: &Size) -> Result<Ready, Said> {
        let k = self.k();
        let all = all.at(s.lay);
        if s.lay == Lay::Apart && let [a, b] = q.what.refs()[..] && a.body != b.body { return Err(say!("These are two parts that are pulled apart here. Measure them in a view where they are together.")); }
        let (shape, mut rows, value, tie) = if s.parts.is_empty() { self.told(all, s, marks, q)? } else { self.told_in(all, s, marks, q)? };
        let shape = s.shown(shape)?;
        if let Some(c) = &q.changed && self.changes.last().is_some_and(|l| l.letter == *c) && let Some(r) = rows.first_mut() { r.insert(0, Bit::Change(c.clone())); }
        let words = Block::new(&rows, self.letters());
        Ok(Ready { id: q.id, view: q.view, shape, words, under: Block::default(), datum: Block::default(), tie, value, k })
    }

    /// The same in a section that is unfolded: in the plane that shows all of it.
    fn told_in(&self, all: &Solids, s: &Stand, marks: &[Mark], q: &Size) -> Result<Told, Said> {
        let mut why: Option<Said> = None;
        for p in &s.parts {
            match self.told(all, p, marks, q).and_then(|t| Ok((p.shown(t.0)?, t.1, t.2, t.3))) { Ok(t) => return Ok(t), Err(e) => if why.as_ref().is_none_or(|w| *w == off()) { why = Some(e); } }
        }
        // heights are the same in all planes
        if let Measure::Distance { a, b, along } = &q.what && let Some((side, ..)) = s.parts.first().and_then(|p| p.strip) {
            let d = side.perp();
            let level = |p: &Stand, r: &Ref| -> Option<(End, f64)> { let x = all.spot(&p.look, r).ok()?; if let Spot::Line { a, b } | Spot::Axis { a, b, .. } = x && (b - a).dot(d).abs() > 1e-6 * a.dist(b) { return None; } self.end(p, marks, &x, d, None, None).ok() };
            let held = |r: &Ref| s.parts.iter().find_map(|p| level(p, r));
            let fits = match along { Along::Straight => true, Along::Across => d.x.abs() > 1.0 - 1e-9, Along::Up => d.y.abs() > 1.0 - 1e-9 };
            if let (true, Some((ea, va)), Some((eb, vb))) = (fits, held(a), held(b)) && (vb - va).abs() * s.scale() > 1e-6 {
                let v = (vb - va).abs();
                return Ok((straight(s.paper(d), ea, eb), vec![number(q, 1, "", v, "", &self.style_of(q))], v, Tie::Shelf));
            }
            if why.as_ref().is_none_or(|w| *w == off()) && [a, b].iter().all(|r| s.parts.iter().any(|p| all.spot(&p.look, r).is_ok())) { why = Some(apart()); }
        }
        Err(why.unwrap_or_else(off))
    }

    pub(crate) fn told(&self, all: &Solids, s: &Stand, marks: &[Mark], q: &Size) -> Result<Told, Said> {
        let (l, sty) = (&s.look, &self.style_of(q));
        let number = |q: &Size, count: usize, sign: &str, v: f64, unit: &str| number(q, count, sign, v, unit, sty);
        let find = |r: &Ref| all.find(r).ok_or(GONE);
        let along = |d: Vec3| d.cross(l.to).norm() < 1e-6;
        let across = |d: Vec3| d.dot(l.to).abs() < 1e-6;
        let text = |t: &str| t.split('\n').map(|r| vec![Bit::Text(r.to_string())]).collect::<Vec<_>>();
        Ok(match &q.what {
            Measure::Distance { a, b, along } => { let (shape, v) = self.distance(all, s, marks, a, b, *along)?; (shape, vec![number(q, 1, "", v, "")], v, Tie::Shelf) }
            Measure::Coordinate { of, zero, along } => {
                let along = if *along == Along::Straight { Along::Across } else { *along };
                let d = if along == Along::Up { Vec2::new(0.0, 1.0) } else { Vec2::new(1.0, 0.0) };
                let (e, x) = self.end(s, marks, &all.spot(l, of)?, d, None, None)?;
                let (_, x0) = self.end(s, marks, &all.spot(l, zero)?, d, None, None)?;
                (Shape::Row { d: s.paper(d), end: e }, vec![number(q, 1, if x < x0 - 1e-9 { "−" } else { "" }, (x - x0).abs(), "")], x - x0, Tie::Shelf)
            }
            Measure::Diameter { of } => {
                let f = find(of)?;
                let Some((o, axis, r)) = all.round(f) else { return Err(say!("It has no diameter of its own. Take it from a round edge.")) };
                let ball = axis == Vec3::ZERO;
                let count = if q.all { self.twins(all, f, false).len().max(1) } else { 1 };
                let rows = vec![number(q, count, if ball { "S⌀" } else { "⌀" }, 2.0 * r, "")];
                let shape = if let Found::Face(b, i) = f && matches!(all.all[b].faces[i].sits, Sits::Torus { .. }) { Shape::Round(self.profiles(s, o, axis, all.all[b].faces[i].sits)?) }
                    else if ball || along(axis) { Shape::Round(vec![s.rim(l.at(o), r)]) }
                    else if across(axis) {
                        let d = l.at(axis).perp().normalized().unwrap_or(Vec2::new(1.0, 0.0));
                        let spot = all.spot_of(l, f)?;
                        let (p, z) = match spot { Spot::Axis { a, b, .. } => (a, b), _ => { let c = l.at(o); (c, c) } };
                        let side = |x: f64| self.end(s, marks, &Spot::Line { a: p + d * x, b: z + d * x }, d, None, None).map(|e| e.0);
                        straight(s.paper(d), side(-r)?, side(r)?)
                    } else { return Err(say!("It is seen at an angle here, so that it has no true size in this view.")) };
                (s.full(shape)?, rows, 2.0 * r, Tie::Shelf)
            }
            Measure::Radius { of } => {
                let f = find(of)?;
                let Some((o, axis, r)) = all.round(f) else { return Err(say!("It has no radius of its own.")) };
                if axis == Vec3::ZERO { return Ok((s.full(Shape::Round(vec![s.rim(l.at(o), r)]))?, vec![number(q, 1, "SR", r, "")], r, Tie::Shelf)); }
                let twins = if q.all { self.twins(all, f, true) } else { vec![] };
                let mut rims = vec![];
                let mut take = |f: Found| if let Some((o, axis, r)) = all.round(f) {
                    if let Found::Face(b, i) = f && let sits @ Sits::Torus { .. } = all.all[b].faces[i].sits { if let Ok(l) = self.profiles(s, o, axis, sits) { rims.extend(l); } } else if along(axis) { rims.push(s.rim(l.at(o), r)); }
                };
                take(f);
                for t in &twins { if *t != f { take(*t); } }
                // the one that was meant goes first, so that the place of the text does not jump
                let first = rims.first().map(|r| r.c);
                rims.retain(|r| !r.arcs.is_empty());
                if rims.is_empty() { return Err(say!("It is not seen as an arc in this view.")); }
                if let Some(c) = first && let Some(i) = rims.iter().position(|r| r.c == c) { rims.swap(0, i); }
                (Shape::Round(rims), vec![number(q, twins.len().max(1), "R", r, "")], r, Tie::Shelf)
            }
            Measure::Angle { a, b } => {
                let (fa, fb) = (find(a)?, find(b)?);
                let (shape, v) = self.angle(all, s, fa, fb)?;
                (shape, vec![number(q, 1, "", v, "°")], v, Tie::Shelf)
            }
            Measure::Arc { of } => {
                let Found::Edge(b, e) = find(of)? else { return Err(say!("Only an edge has a length along its arc.")) };
                let e = &all.all[b].edges[e];
                let Some(Trace::Arc { r, sweep, .. }) = e.space.seen(l, 0.0, 1.0, 1e-9) else { return Err(say!("It is not seen as an arc in this view.")) };
                let t = e.space.seen(l, 0.0, 1.0, 1e-9).map(|t| s.lay(&t)).unwrap_or_default();
                let Some(Trace::Arc { c, r: r0, from, sweep: w }) = t.first().cloned() else { return Err(say!("It is not seen as an arc in this view.")) };
                let (from, w) = if w < 0.0 { (from + w, -w) } else { (from, w) };
                (Shape::Angle { c, from, sweep: w, reach: [(r0, r0); 2] }, vec![number(q, 1, "⌒", r * sweep.abs(), "")], r * sweep.abs(), Tie::Shelf)
            }
            Measure::Chamfer { of } => {
                let f = find(of)?;
                let faces: Vec<(usize, u32)> = match f { Found::Face(b, i) => vec![(b, i as u32)], Found::Edge(b, e) => all.all[b].edges[e].faces.iter().map(|f| (b, *f)).collect(), Found::Point(_) => vec![] };
                let Some((b, i)) = faces.iter().find_map(|(b, f)| all.features(*b).bevels.iter().position(|x| x.face == *f || (all.features(*b).of[x.face as usize] != crate::known::NONE && all.features(*b).of.get(*f as usize) == Some(&all.features(*b).of[x.face as usize]))).map(|i| (*b, i))) else { return Err(say!("This is not an edge that was cut off.")) };
                let (k, body) = (all.features(b), &all.all[b]);
                let me = &k.bevels[i];
                let same: Vec<usize> = (0..k.bevels.len()).filter(|j| *j == i || (q.all && (k.bevels[*j].size - me.size).abs() < SAME && (k.bevels[*j].angle - me.angle).abs() < 1e-3)).collect();
                let mut at = vec![];
                for j in std::iter::once(&i).chain(same.iter().filter(|j| **j != i)) {
                    let face = k.bevels[*j].face as usize;
                    match body.faces[face].sits {
                        Sits::Plane { n, .. } if across(n) => if let Ok(Spot::Line { a, b }) = all.spot_of(l, Found::Face(b, face)) { at.push((s.fold.on((a + b) * 0.5), s.paper(Vec2::new(n.dot(l.right), n.dot(l.up))))); },
                        Sits::Cone { axis, .. } if across(axis) => if let Some(w) = all.wall(b, face) {
                            let (m, d) = (0.5 * (w.lo + w.hi), axis.cross(l.to));
                            for d in [d, -d] { let p = w.at(m) + d * w.r(m); let n = body.faces[face].normal(p); at.push((s.see(p), s.paper(l.at(n)))); }
                        },
                        _ => {}
                    }
                }
                if at.is_empty() { return Err(say!("It is not seen from the side in this view.")); }
                let count = if q.all { same.len() } else { 1 };
                let mut row = number(q, count, "", me.size, "");
                match row.last_mut() { Some(Bit::Text(t)) => t.push_str(&format!("×{}°", num(me.angle, 2))), _ => row.push(Bit::Text(format!("×{}°", num(me.angle, 2)))) }
                (Shape::Spots { at, dot: false }, vec![row], me.size, Tie::Shelf)
            }
            Measure::Hole { of } => {
                let Some((b, i)) = hole_of(all, find(of)?) else { return Err(say!("There is no hole here.")) };
                let f = all.features(b);
                let h = &f.holes[i];
                let same: Vec<usize> = (0..f.holes.len()).filter(|j| *j == i || (q.all && f.alike(i, *j))).collect();
                let rows = hole_rows(f, h, same.len(), q, sty);
                let value = f.core(h).map_or(0.0, |c| c.d);
                let order = std::iter::once(i).chain(same.iter().copied().filter(|j| *j != i));
                let shape = if along(h.axis) {
                    let far = h.steps.iter().map(|s| 0.5 * s.d.max(s.e)).fold(0.0, f64::max);
                    // from behind the widest part may be out of sight, so the largest circle that is drawn counts
                    let mut radii: Vec<f64> = h.steps.iter().flat_map(|s| [0.5 * s.d, 0.5 * s.e]).filter(|r| *r > SAME).collect();
                    radii.sort_by(|a, b| b.total_cmp(a));
                    Shape::Round(order.map(|j| { let c = l.at(f.holes[j].o); radii.iter().map(|r| s.rim(c, *r)).find(|r| !r.arcs.is_empty()).unwrap_or_else(|| s.rim(c, far)) }).collect())
                } else if across(h.axis) {
                    Shape::Spots { at: order.map(|j| (s.see(f.holes[j].o), s.paper(l.at(h.axis)))).collect(), dot: false }
                } else { return Err(say!("The hole is seen at an angle here.")) };
                (s.full(shape)?, rows, value, Tie::Shelf)
            }
            Measure::Circle { of } | Measure::Turn { of } => {
                let ring = hole_of(all, find(of)?).and_then(|(b, h)| all.features(b).rings.iter().find(|r| r.holes.contains(&h)).map(|r| (b, r)));
                let Some((b, ring)) = ring else { return Err(say!("This hole does not lie on a circle with others.")) };
                if !along(ring.axis) { return Err(say!("The circle is not seen from the front in this view.")); }
                let f = all.features(b);
                let c = l.at(ring.o);
                let turn = |h: usize| { let p = l.at(f.holes[h].o) - c; p.y.atan2(p.x).rem_euclid(TAU) };
                if matches!(q.what, Measure::Circle { .. }) {
                    // between the holes, where the line of the circle is free
                    let n = ring.holes.len() as f64;
                    let free = ring.holes.iter().map(|h| (-turn(*h) + TAU / n * 0.32, TAU / n * 0.36));
                    // and where it is not cut off
                    let arcs: Vec<(f64, f64)> = if s.clipped() { free.flat_map(|(from, sweep)| s.lay(&Trace::Arc { c, r: ring.r, from: -from - sweep, sweep })).filter_map(|t| if let Trace::Arc { from, sweep, .. } = t { Some(if sweep < 0.0 { (from + sweep, -sweep) } else { (from, sweep) }) } else { None }).collect() } else { free.collect() };
                    if arcs.is_empty() { return Err(off()); }
                    let rim = Rim { c: s.fold.on(c), r: ring.r * s.scale(), arcs };
                    (Shape::Round(vec![rim]), vec![number(q, 1, "⌀", 2.0 * ring.r, "")], 2.0 * ring.r, Tie::Shelf)
                } else {
                    // from the nearest level or upright line to the hole that is closest after it
                    let best = ring.holes.iter().flat_map(|h| (0..4).map(move |i| (i as f64 * 0.5 * PI, *h))).filter_map(|(z, h)| { let d = (turn(h) - z).rem_euclid(TAU); (d > 1e-6 && d < TAU - 1e-6).then_some((z, d, h)) }).min_by(|a, b| (a.1 + 1e-6 * (a.0 - 0.7).abs()).total_cmp(&(b.1 + 1e-6 * (b.0 - 0.7).abs())));
                    let Some((z, d, h)) = best.filter(|b| b.1 < TAU / ring.holes.len() as f64 - 1e-6 || ring.holes.len() < 4) else { return Err(say!("A hole lies on the middle line, so that there is no angle to tell.")) };
                    let far = f.holes[h].steps.iter().map(|s| 0.5 * s.d.max(s.e)).fold(0.0, f64::max) * s.scale();
                    let r = ring.r * s.scale();
                    (Shape::Angle { c: s.fold.on(c), from: -(z + d), sweep: d, reach: [(0.0, r + far + 2.0), (0.0, 0.0)] }, vec![number(q, 1, "", d.to_degrees(), "°")], d.to_degrees(), Tie::Shelf)
                }
            }
            Measure::Frame { of, form, value, round, most, to } => {
                let (at, dot) = self.spots(all, s, find(of)?);
                let mut cells = vec![form.sign().to_string(), format!("{}{}{}", if *round { "⌀" } else { "" }, sty.zone(*value), if *most { " Ⓜ" } else { "" })];
                cells.extend(to.iter().map(|c| c.to_string()));
                (Shape::Spots { at, dot }, vec![vec![Bit::Cells(cells)]], *value, Tie::Frame)
            }
            Measure::Datum { of, letter } => { let (at, dot) = self.spots(all, s, find(of)?); (Shape::Spots { at, dot }, vec![vec![Bit::Cells(vec![letter.to_string()])]], 0.0, Tie::Datum) }
            Measure::Finish { of, ra, machined } => { let (at, dot) = self.spots(all, s, find(of)?); (Shape::Spots { at, dot }, vec![vec![Bit::Finish { text: if self.unit == crate::units::Unit::Inch { sty.rough(*ra) } else { plain!("Ra {}", sty.rough(*ra)) }, machined: *machined }]], *ra, Tie::Sign) }
            Measure::Note { of: Some(r), text: t } => { let (at, dot) = self.spots(all, s, find(r)?); (Shape::Spots { at, dot }, text(t), 0.0, Tie::Shelf) }
            Measure::Note { of: None, text: t } => { let h = self.size().y; (Shape::Free(Vec2::new(26.0, h - 16.0)), text(t), 0.0, Tie::Shelf) }
        })
    }

    /// Faces with the same radius in the same body; with `hollow` only those that are as hollow or as full as this one.
    fn twins(&self, all: &Solids, f: Found, rounds: bool) -> Vec<Found> {
        let Some((b, w)) = wall_of(all, f) else { return vec![f] };
        let k = all.features(b);
        let r = |w: usize| match k.walls[w].sits { Sits::Cylinder { r, .. } | Sits::Sphere { r, .. } => r, Sits::Torus { minor, .. } => minor, _ => f64::NAN };
        let own = r(w);
        let list: Vec<usize> = if rounds { k.rounds.iter().map(|r| r.wall).collect() } else { (0..k.walls.len()).filter(|i| k.walls[*i].full() == k.walls[w].full()).collect() };
        if !list.contains(&w) { return vec![f]; }
        list.into_iter().filter(|i| (r(*i) - own).abs() < SAME && k.walls[*i].hollow == k.walls[w].hollow).map(|i| Found::Face(b, k.walls[i].faces[0] as usize)).collect()
    }

    /// The circles a ring shows when it is seen from the side.
    fn profiles(&self, s: &Stand, o: Vec3, axis: Vec3, sits: Sits) -> Result<Vec<Rim>, Said> {
        let Sits::Torus { major, minor, .. } = sits else { return Ok(vec![]) };
        if axis.dot(s.look.to).abs() > 1e-6 { return Err(say!("Its fillet is only seen from the side.")); }
        let d = axis.cross(s.look.to);
        Ok([d, -d].map(|d| s.rim(s.look.at(o + d * major), minor)).to_vec())
    }

    /// One end of a straight size along `d`, on the paper and in the view. `other` is where the other end is.
    fn end(&self, s: &Stand, marks: &[Mark], spot: &Spot, d: Vec2, other: Option<f64>, rim: Option<f64>) -> Result<(End, f64), Said> {
        let k = self.k();
        let (pts, middle) = match *spot {
            Spot::Point(p) => (vec![p], false),
            Spot::Round { c, r } => match rim { Some(way) => (vec![c + d * (r * way)], false), None => (vec![c], true) },
            Spot::Line { a, b } => (vec![a, b], false),
            Spot::Axis { a, b, r } => match rim { Some(way) => (vec![a + d * (r * way), b + d * (r * way)], false), None => (vec![a, b], true) },
        };
        // of a line that does not run across, the end that is nearer to the other side counts
        let x: Vec<f64> = pts.iter().map(|p| p.dot(d)).collect();
        let pts = if pts.len() == 2 && (x[0] - x[1]).abs() > 1e-6 * (1.0 + x[0].abs()) { let far = |i: usize| other.map_or(x[i], |o| (x[i] - o).abs()); vec![if far(0) <= far(1) { pts[0] } else { pts[1] }] } else { pts };
        let value = pts[0].dot(d);
        // what is left of it after everything that is cut off
        let pts = match pts[..] { [a, b] => { let (a, b) = s.seen(a, b)?; vec![a, b] } [a] => vec![s.seen(a, a)?.0], _ => pts };
        let (dp, on): (Vec2, Vec<Vec2>) = (s.paper(d), pts.iter().map(|p| s.fold.on(*p)).collect());
        let n = dp.perp();
        let (lo, hi) = on.iter().map(|p| p.dot(n)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, x| (a.0.min(x), a.1.max(x)));
        let at = on[0].dot(dp);
        let gap = if middle { [(-1.0, lo), (1.0, hi)].map(|(w, y)| { let r = reach(marks, dp * at + n * y, n * w); if r > 0.0 { r + k } else { 2.0 * k } }) } else { [k; 2] };
        Ok((End { x: at, lo, hi, gap }, value))
    }

    fn distance(&self, all: &Solids, s: &Stand, marks: &[Mark], a: &Ref, b: &Ref, along: Along) -> Result<(Shape, f64), Said> {
        let l = &s.look;
        let (sa, sb) = (all.spot(l, a)?, all.spot(l, b)?);
        let run = |s: &Spot| match *s { Spot::Line { a, b } | Spot::Axis { a, b, .. } => (b - a).normalized(), _ => None };
        let mid = |s: &Spot| match *s { Spot::Line { a, b } | Spot::Axis { a, b, .. } => (a + b) * 0.5, Spot::Point(p) => p, Spot::Round { c, .. } => c };
        let one = a.part == b.part && a.body == b.body && a.id == b.id && a.part == Part::Edge && all.find(a) == all.find(b);
        // the length of one edge is the way between its ends
        let (sa, sb) = if one { match sa { Spot::Line { a, b } => (Spot::Point(a), Spot::Point(b)), _ => return Err(say!("This edge is not straight. It has a length along its arc.")) } } else { (sa, sb) };
        let d = match along {
            Along::Across => Vec2::new(1.0, 0.0),
            Along::Up => Vec2::new(0.0, 1.0),
            Along::Straight => match (run(&sa), run(&sb)) {
                (Some(p), Some(q)) if p.cross(q).abs() > 1e-6 => return Err(say!("They are not parallel, so there is no one distance between them.")),
                (Some(p), _) | (None, Some(p)) => p.perp(),
                (None, None) => (mid(&sb) - mid(&sa)).normalized().ok_or(say!("Both lie on top of each other here."))?,
            },
        };
        let (xa, xb) = (mid(&sa).dot(d), mid(&sb).dot(d));
        let away = if xb >= xa { 1.0 } else { -1.0 };
        let rim = |r: &Ref, way: f64| (r.part == Part::Rim).then_some(way);
        let ((ea, va), (eb, vb)) = (self.end(s, marks, &sa, d, Some(xb), rim(a, -away))?, self.end(s, marks, &sb, d, Some(xa), rim(b, away))?);
        let v = (vb - va).abs();
        if v * s.scale() < 1e-6 { return Err(say!("Both lie in one line here, so that there is nothing to measure.")); }
        Ok((straight(s.paper(d), ea, eb), v))
    }

    fn angle(&self, all: &Solids, s: &Stand, a: Found, b: Found) -> Result<(Shape, f64), Said> {
        let l = &s.look;
        if a == b {
            // a cone by itself has one between its sides
            let Some((b, w)) = wall_of(all, a) else { return Err(say!("An angle is between two things.")) };
            let w = &all.features(b).walls[w];
            let Sits::Cone { tip, axis, half } = w.sits else { return Err(say!("An angle is between two things.")) };
            if axis.dot(l.to).abs() > 1e-6 { return Err(say!("The cone has to be seen from the side for its angle.")); }
            let d = s.paper(l.at(axis));
            let h = [w.lo, w.hi].map(|h| ((h - tip.dot(w.axis)).abs() / half.cos()) * s.scale());
            let reach = (h[0].min(h[1]), h[0].max(h[1]));
            return Ok((Shape::Angle { c: s.see(tip), from: d.y.atan2(d.x) - half, sweep: 2.0 * half, reach: [reach; 2] }, 2.0 * half.to_degrees()));
        }
        let line = |f: Found| match all.spot_of(l, f)? { Spot::Line { a, b } | Spot::Axis { a, b, .. } => s.seen(a, b), _ => Err(say!("An angle needs two straight things.")) };
        let ((p, q), (u, v)) = (line(a)?, line(b)?);
        let (e, f) = ((q - p).normalized().unwrap_or_default(), (v - u).normalized().unwrap_or_default());
        let k = e.cross(f);
        if k.abs() < 1e-6 { return Err(say!("They are parallel, so there is no angle between them.")); }
        let c = p + e * ((u - p).cross(f) / k);
        // away from the corner, towards the longer part of each line
        let ray = |a: Vec2, b: Vec2, d: Vec2| { let (x, y) = ((a - c).dot(d), (b - c).dot(d)); if x.max(y) >= -x.min(y) { (d, x.min(y).max(0.0), x.max(y)) } else { (-d, (-x.max(y)).max(0.0), -x.min(y)) } };
        let ((d0, n0, f0), (d1, n1, f1)) = (ray(p, q, e), ray(u, v, f));
        let turn = d0.dot(d1).clamp(-1.0, 1.0).acos();
        let (p0, p1) = (s.paper(d0), s.paper(d1));
        let z = s.scale();
        let (first, reach) = if p0.cross(p1) > 0.0 { (p0, [(n0 * z, f0 * z), (n1 * z, f1 * z)]) } else { (p1, [(n1 * z, f1 * z), (n0 * z, f0 * z)]) };
        Ok((Shape::Angle { c: s.fold.on(c), from: first.y.atan2(first.x), sweep: turn, reach }, turn.to_degrees()))
    }

    /// Places on something a line can lead to, with what leads away from the part there. The second is true where a face is seen from the front.
    fn spots(&self, all: &Solids, s: &Stand, f: Found) -> (Vec<(Vec2, Vec2)>, bool) {
        let l = &s.look;
        let out_of = |p: Vec2| (p - s.on.mid()).normalized().unwrap_or(Vec2::new(0.7, -0.7));
        let on = |a: Vec2, b: Vec2, n: Vec2| [0.5, 0.25, 0.75, 0.1, 0.9].map(|t| (s.fold.on(a.lerp(b, t)), n)).to_vec();
        match all.spot_of(l, f) {
            Ok(Spot::Point(p)) => { let p = s.fold.on(p); (vec![(p, out_of(p))], false) }
            Ok(Spot::Round { c, r }) => {
                let Shape::Round(rims) = full(Shape::Round(vec![s.rim(c, r)])) else { return (vec![], false) };
                let rim = &rims[0];
                let mut at = vec![];
                for (from, sweep) in &rim.arcs { let n = (sweep / 0.5).ceil().max(1.0); for i in 0..n as usize { let d = polar(1.0, from + sweep * (i as f64 + 0.5) / n); at.push((rim.c + d * rim.r, d)); } }
                (at, false)
            }
            Ok(Spot::Line { a, b }) => {
                let n = match f { Found::Face(b, i) => match all.all[b].faces[i].sits { Sits::Plane { n, .. } => Some(s.paper(Vec2::new(n.dot(l.right), n.dot(l.up)))), _ => None }, _ => None };
                let n = n.unwrap_or_else(|| { let n = s.paper((b - a).normalized().unwrap_or(Vec2::new(1.0, 0.0)).perp()); if n.dot(out_of(s.fold.on((a + b) * 0.5))) < 0.0 { -n } else { n } });
                (on(a, b, n), false)
            }
            Ok(Spot::Axis { a, b, r }) => {
                let hollow = wall_of(all, f).is_some_and(|(b, w)| all.features(b).walls[w].hollow);
                let d = (b - a).normalized().unwrap_or(Vec2::new(1.0, 0.0)).perp();
                ([d, -d].into_iter().flat_map(|d| on(a + d * r, b + d * r, if hollow { -s.paper(d) } else { s.paper(d) })).collect(), false)
            }
            Err(_) => {
                // seen from the front: the middle of its largest piece
                let p = match f { Found::Face(b, i) => { let k = &all.all[b]; k.tri[k.faces[i].tris.clone()].iter().map(|t| t.p.map(|i| k.at[i as usize])).max_by(|x, y| { let a = |t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).norm(); a(x).total_cmp(&a(y)) }).map_or(k.faces[i].mid, |t| (t[0] + t[1] + t[2]) / 3.0) } f => all.middle(f) };
                let p = s.see(p);
                ([(0.7, -0.7), (-0.7, -0.7), (0.7, 0.7), (-0.7, 0.7)].map(|(x, y)| (p, Vec2::new(x, y).normalized().unwrap_or_default())).to_vec(), true)
            }
        }
    }

    /// All sizes ready to be placed, and what is wrong with the others. Frames and datums that belong to something with a size hang below it.
    pub(crate) fn readies(&self, all: &Solids, stands: &[Stand], marks: &[Vec<Mark>]) -> (Vec<Ready>, Vec<Trouble>) {
        let (mut out, mut lost): (Vec<Ready>, Vec<Trouble>) = (vec![], vec![]);
        // what two sizes have in common: the hole, else the round wall, else the face
        let key = |q: &Size, r: &Ref| { let all = all.at(self.lay(q.view)); let f = all.find(r)?; Some(match (hole_of(all, f), wall_of(all, f), f) { (Some((b, h)), _, _) => (0, b, h), (_, Some((b, w)), _) => (1, b, w), (_, _, Found::Face(b, f)) => (2, b, f), (_, _, Found::Edge(b, e)) => (3, b, e), _ => return None }) };
        let mut hosts: Vec<(crate::sheet::ViewId, (i32, usize, usize), usize)> = vec![];
        for q in self.sizes.iter().filter(|q| !matches!(q.what, Measure::Frame { .. } | Measure::Datum { .. })) {
            let Some(i) = stands.iter().position(|s| s.id == q.view) else { continue };
            match self.ready(all, &stands[i], &marks[i], q) {
                Ok(r) => { if let Measure::Hole { of } | Measure::Diameter { of } = &q.what && let Some(x) = key(q, of) { hosts.push((q.view, x, out.len())); } out.push(r); }
                Err(why) => lost.push(Trouble { view: Some(q.view), size: Some(q.id), table: None, why }),
            }
        }
        for q in self.sizes.iter().filter(|q| matches!(q.what, Measure::Frame { .. } | Measure::Datum { .. })) {
            let Some(i) = stands.iter().position(|s| s.id == q.view) else { continue };
            let of = match &q.what { Measure::Frame { of, .. } | Measure::Datum { of, .. } => key(q, of), _ => None };
            match self.ready(all, &stands[i], &marks[i], q) {
                Ok(r) => match of.filter(|_| !q.held).and_then(|x| hosts.iter().find(|h| h.0 == q.view && h.1 == x)) {
                    Some(h) if r.tie == Tie::Datum => out[h.2].datum = r.words,
                    Some(h) => { let host = &mut out[h.2]; host.under = if host.under.is_empty() { r.words } else { stack(&host.under, &r.words) }; }
                    None => out.push(r),
                },
                Err(why) => lost.push(Trouble { view: Some(q.view), size: Some(q.id), table: None, why }),
            }
        }
        (out, lost)
    }
}

/// One block of frames below another.
fn stack(a: &Block, b: &Block) -> Block {
    let lift = b.up + b.low;
    let up = |p: Vec2| Vec2::new(p.x, p.y + lift);
    let mut out = b.clone();
    out.words.extend(a.words.iter().map(|(p, t, h)| (up(*p), t.clone(), *h)));
    out.lines.extend(a.lines.iter().map(|l| l.iter().map(|p| up(*p)).collect()));
    out.w = a.w.max(b.w);
    out.up = a.up + lift;
    out
}

fn straight(d: Vec2, a: End, b: End) -> Shape { if a.x <= b.x { Shape::Straight { d, a, b } } else { Shape::Straight { d, a: b, b: a } } }
/// A circle none of whose arcs is drawn may be pointed at from everywhere.
fn full(s: Shape) -> Shape { match s { Shape::Round(l) => Shape::Round(l.into_iter().map(|r| if r.arcs.is_empty() { Rim { arcs: vec![(0.0, TAU)], ..r } } else { r }).collect()), s => s } }
