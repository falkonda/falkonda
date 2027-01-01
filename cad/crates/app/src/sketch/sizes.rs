//! Sizes of a sketch: every one is a caliper on its own size line. Where they stand is counted in pixels away from what
//! they measure, so that zooming does not move them.
use ecad_say::{Said, say};
use super::flat::{Flat, ahead, bounds, curve, is_line, mid, near_on, polar};
use crate::kit::fmt;
use crate::letter;
use app_doc::app_sketch::{Axis, ConId, ConKind, Constraint, EntityId, Point2, Regions, Sketch};
use app_doc::steps::Put;
use app_ui::geom::{Pt, Rect, pt, rect};
use kern_math::Vec2;
use std::collections::HashMap;

pub fn is_size(c: &Constraint) -> bool { c.kind.is_size() && !c.quiet && c.leader.is_none() }
pub fn sizes(sk: &Sketch) -> impl Iterator<Item = &Constraint> { sk.constraints().iter().filter(|c| is_size(c)) }
pub fn sign(k: &ConKind) -> &'static str { match k { ConKind::Dia(_) => "⌀", ConKind::Rad(_) => "R", _ => "" } }
pub fn is_angle(k: &ConKind) -> bool { matches!(k, ConKind::Angle(..)) }
pub fn kind_name(k: &ConKind) -> Said {
    match k { ConKind::Len(_) => say!("Length"), ConKind::Dist { along: Some(Axis::X), .. } => say!("Width"), ConKind::Dist { along: Some(Axis::Y), .. } => say!("Height"), ConKind::Dia(_) => say!("Diameter"), ConKind::Rad(_) => say!("Radius"), ConKind::Angle(..) => say!("Angle"), _ => say!("Distance") }
}
/// How it is written, for example ⌀72 or 45°.
pub fn words(k: &ConKind, v: f64) -> String { format!("{}{}{}", sign(k), fmt(v, 3), if is_angle(k) { "°" } else { "" }) }
/// What a size says: its own number, or what it measures if it only follows.
pub fn value(sk: &Sketch, c: &Constraint, measured: bool) -> f64 { if c.driven || measured { sk.measure(&c.kind).filter(|v| v.is_finite()).unwrap_or(c.value) } else { c.value } }

/// A size line on the stage: its strokes, its arrows, and where its number stands.
#[derive(Clone, Debug, Default)]
pub struct Item {
    /// None is the size that a sentence would add.
    pub id: Option<ConId>, pub text: String, pub lines: Vec<Vec<Pt>>, pub tips: Vec<(Pt, Pt)>,
    /// The middle of the number, and how wide it is.
    pub at: Pt, pub w: f32,
    /// Where the hand can take the line.
    pub reach: Vec<Pt>,
}
impl Item {
    pub fn tag(&self) -> Rect { rect(self.at.x - self.w / 2.0, self.at.y - 11.0, self.w, 22.0) }
    pub fn gap(&self, p: Pt) -> f32 { self.reach.windows(2).map(|s| gap(p, s[0], s[1])).fold(f32::MAX, f32::min) }
}
/// How far a point is from a line between two others.
pub fn gap(p: Pt, a: Pt, b: Pt) -> f32 { let d = b - a; let t = ((p - a).dot(d) / d.dot(d).max(1e-9)).clamp(0.0, 1.0); (p - a - d * t).len() }

/// The two ends of what is measured, the ends of the size line, the way out, and where the lines to it begin.
#[derive(Clone, Copy, Debug)]
pub struct Span { pub a: Vec2, pub b: Vec2, pub a2: Vec2, pub b2: Vec2, pub n: Vec2, pub ea: Vec2, pub eb: Vec2 }

/// A free curve and its copy at a distance, that one last.
fn twins(sk: &Sketch, a: EntityId, b: EntityId) -> Option<(EntityId, EntityId)> { sk.beside_each_other(a, b)?; Some(if sk.entity(b)?.beside().is_some() { (a, b) } else { (b, a) }) }

fn span_of(k: &ConKind, q: &Sketch, at: &Put, u: f64, more: f64) -> Option<Span> {
    let o = at.off.unwrap_or(26.0) * u;
    let ends = |e: EntityId| { let g = curve(q, e)?; Some((g.start(), g.end())) };
    let side = |a: Vec2, b: Vec2, o: f64| { let n = ahead(a, b).perp(); (n, a + n * o, b + n * o) };
    // a line to the size begins at the line itself, not somewhere in the air
    let from = |e: EntityId, p: Vec2, m: Vec2| if !is_line(q, e) && e.axis().is_none() { m } else if e.axis().is_some() { p } else { curve(q, e).map_or(m, |g| near_on(&g, p)) };
    let plain = |a: Vec2, b: Vec2| { let (n, a2, b2) = side(a, b, o + more); Span { a, b, a2, b2, n, ea: a, eb: b } };
    Some(match *k {
        ConKind::Len(e) => { let (a, b) = ends(e)?; plain(a, b) }
        ConKind::Dist { p, q: r, along: None } => plain(q.point(p)?, q.point(r)?),
        ConKind::Dist { p, q: r, along: Some(x) } => {
            let (a, b) = (q.point(p)?, q.point(r)?);
            if x == Axis::X { let m = if o > 0.0 { a.y.max(b.y) } else { a.y.min(b.y) } + o + more; Span { a, b, a2: Vec2::new(a.x, m), b2: Vec2::new(b.x, m), n: Vec2::new(0.0, 1.0), ea: a, eb: b } }
            else { let m = if o > 0.0 { a.x.max(b.x) } else { a.x.min(b.x) } + o + more; Span { a, b, a2: Vec2::new(m, a.y), b2: Vec2::new(m, b.y), n: Vec2::new(1.0, 0.0), ea: a, eb: b } }
        }
        ConKind::Gap(p, e) => { let a = q.point(p)?; let b = curve(q, e)?.foot(a); let s = plain(a, b); Span { eb: from(e, s.b2, b), ..s } }
        ConKind::Apart(e, f) => {
            let (e, f) = if e.axis().is_some() { (f, e) } else { (e, f) };
            if let (Some(r1), Some(r2)) = (q.radius(e), q.radius(f)) {
                let d = polar(at.ang.unwrap_or(45.0));
                let mid = |e| q.entity(e).and_then(|x| x.centre()).and_then(|c| q.point(c));
                let (a, b) = (mid(e)? + d * r1, mid(f)? + d * r2);
                let (n, ..) = side(a, b, 0.0);
                Span { a, b, a2: a, b2: b, n, ea: a, eb: b }
            } else if let Some((e, f)) = twins(q, e, f) {
                // from a place of the copy straight to the other one
                let b = curve(q, f)?.at((at.ang.unwrap_or(45.0) / 360.0).clamp(0.0, 1.0)).0;
                let a = curve(q, e)?.foot(b);
                let (n, ..) = side(a, b, 0.0);
                Span { a, b, a2: a, b2: b, n, ea: a, eb: b }
            } else {
                let (x, y) = ends(e)?;
                let a = mid(x, y);
                let b = curve(q, f)?.foot(a);
                let s = plain(a, b);
                Span { ea: from(e, s.a2, a), eb: from(f, s.b2, b), ..s }
            }
        }
        _ => return None,
    })
}
/// While the drawing is moved to show something, a size line stays where it was and only its ends go along.
fn span(k: &ConKind, sk: &Sketch, posed: Option<&Sketch>, at: &Put, u: f64) -> Option<Span> {
    let Some(q) = posed else { return span_of(k, sk, at, u, 0.0) };
    let (w, r) = (span_of(k, q, at, u, 0.0)?, span_of(k, sk, at, u, 0.0)?);
    if w.n.dot(r.n) > 0.999 { span_of(k, q, at, u, (r.a2 - w.a2).dot(w.n)) } else { Some(w) }
}

pub fn straight(s: &Span, flip: bool, tw: f32, f: &Flat) -> Option<Item> {
    let (p, z, p2, z2) = (f.px(s.ea), f.px(s.eb), f.px(s.a2), f.px(s.b2));
    let l = (z2 - p2).len();
    if l < 3.0 { return None; }
    let d = (z2 - p2).unit();
    let half = (tw * d.x.abs() + 22.0 * d.y.abs()) / 2.0 + 2.0;
    let mut o = Item { w: tw, ..Default::default() };
    for (u, v) in [(p, p2), (z, z2)] { if (v - u).len() > 5.0 { let k = (v - u).unit(); o.lines.push(vec![u + k * 3.0, v + k * 5.0]); } }
    let m = (p2 + z2) * 0.5;
    if l > half * 2.0 + 26.0 {
        o.lines.push(vec![p2, m - d * half]);
        o.lines.push(vec![m + d * half, z2]);
        o.tips = vec![(z2, d), (p2, -d)];
        (o.at, o.reach) = (m, vec![p2, z2]);
    } else if l > 24.0 && d.y.abs() < 0.7 {
        o.lines.push(vec![p2, z2]);
        o.tips = vec![(z2, d), (p2, -d)];
        (o.at, o.reach) = (pt(m.x, m.y + if p.y < p2.y - 3.0 { 14.0 } else { -14.0 }), vec![p2, z2]);
    } else {
        let k = half + 20.0;
        let line = vec![p2 - d * 17.0, z2 + d * 17.0];
        o.lines.push(line.clone());
        o.tips = vec![(z2, -d), (p2, d)];
        (o.at, o.reach) = (if flip { p2 - d * k } else { z2 + d * k }, line);
    }
    Some(o)
}

/// A diameter or a radius: a line that leads from the rim to the number.
pub fn rim(c: Vec2, r: f64, at: &Put, half: bool, tw: f32, f: &Flat) -> Item {
    let (k, out) = (polar(at.ang.unwrap_or(45.0)), at.out.unwrap_or(24.0) as f32);
    let (m, x, z) = (f.px(c), f.px(c + k * r), f.px(c - k * r));
    let l = (x - m).len();
    let d = (x - m).unit();
    let way = if out < 0.0 { -1.0 } else { 1.0 };
    let e = x + d * out;
    let side = if d.x * way >= -0.02 { 1.0 } else { -1.0 };
    let whole = !half && l > 9.0 && l < 260.0;
    let from = if whole { z } else { x };
    let hx = e.x + side * 9.0;
    Item { id: None, text: String::new(), lines: vec![vec![from, e, pt(hx, e.y)]], tips: if whole && l > 20.0 { vec![(x, d), (z, -d)] } else { vec![(x, d * -way)] }, at: pt(hx + side * (1.0 + tw / 2.0), e.y), w: tw, reach: vec![from, e] }
}

/// The corner between two lines that an angle speaks of: where they meet, where it begins, and how far it goes.
#[derive(Clone, Copy, Debug)]
pub struct Corner { pub c: Vec2, pub from: f64, pub sweep: f64 }
pub fn corner(sk: &Sketch, a: EntityId, b: EntityId, value: f64) -> Option<Corner> {
    let (g, f) = (curve(sk, a)?, curve(sk, b)?);
    let (u, v) = (ahead(g.start(), g.end()), ahead(f.start(), f.end()));
    let d = u.perp().dot(v);
    if d.abs() < 1e-6 { return None; }
    let w = f.start() - g.start();
    let c = g.start() + u * ((w.x * v.y - w.y * v.x) / d);
    let toward = |g: &app_doc::app_sketch::Piece, d: Vec2, axis: bool| if axis { d.x + d.y > 0.0 } else { (mid(g.start(), g.end()) - c).dot(d) > 0.0 } as u8 as f64;
    let mut best: Option<(f64, Corner)> = None;
    for i in [1.0, -1.0] {
        for j in [1.0, -1.0] {
            let (p, q) = (u * i, v * j);
            let w = p.perp().dot(q).atan2(p.dot(q));
            let off = (w.abs().to_degrees() - value).abs() * 10.0 - toward(&g, p, a.axis().is_some()) - toward(&f, q, b.axis().is_some());
            if best.is_none_or(|b| off < b.0) { best = Some((off, Corner { c, from: p.y.atan2(p.x), sweep: w })); }
        }
    }
    best.map(|b| b.1)
}
pub fn bow(b: &Corner, at: &Put, tw: f32, f: &Flat) -> Item {
    let far = at.off.unwrap_or(38.0).abs();
    let r = far * f.u;
    let on = |t: f64, r: f64| { let w = b.from + b.sweep * t; f.px(b.c + Vec2::new(w.cos(), w.sin()) * r) };
    let arc = |t0: f64, t1: f64| -> Vec<Pt> { let n = ((b.sweep * (t1 - t0)).abs() / 0.06).ceil().max(3.0) as usize; (0..=n).map(|i| on(t0 + (t1 - t0) * i as f64 / n as f64, r)).collect() };
    let len = b.sweep.abs() * far;
    let room = len > tw as f64 + 30.0;
    let (m, c) = (on(0.5, r), f.px(b.c));
    let out = if room { 0.0 } else { 17.0 + tw / 2.0 * (m.x - c.x).abs() / far as f32 };
    let mut o = Item { w: tw, at: m + (m - c).unit() * out, reach: arc(0.0, 1.0), ..Default::default() };
    if room {
        let w = b.from + b.sweep / 2.0;
        let cut = 0.5 - (tw as f64 * w.sin().abs() + 20.0 * w.cos().abs() + 6.0) / 2.0 / len;
        o.lines = vec![arc(0.0, cut), arc(1.0 - cut, 1.0)];
    } else { o.lines = vec![o.reach.clone()]; }
    for t in [0.0, 1.0] { o.lines.push(vec![on(t, r - 6.0 * f.u), on(t, r + 6.0 * f.u)]); }
    let n = o.reach.len();
    if len > 26.0 && n > 2 { o.tips = vec![(o.reach[n - 1], (o.reach[n - 1] - o.reach[n - 2]).unit()), (o.reach[0], (o.reach[0] - o.reach[1]).unit())]; }
    o
}

/// A size as it stands in the window right now. None while it is too small to be read.
pub fn item(c: &Constraint, sk: &Sketch, posed: Option<&Sketch>, at: &Put, text: String, f: &Flat) -> Option<Item> {
    let (q, tw) = (posed.unwrap_or(sk), letter::wide(Said::measure(text.clone())));
    let mut o = match c.kind {
        ConKind::Dia(e) | ConKind::Rad(e) => { let m = q.point(q.entity(e)?.centre()?)?; rim(m, q.radius(e)?, at, matches!(c.kind, ConKind::Rad(_)), tw, f) }
        ConKind::Angle(a, b) => bow(&corner(q, a, b, value(q, c, posed.is_some()))?, at, tw, f),
        _ => straight(&span(&c.kind, sk, posed, at, f.u)?, at.flip, tw, f)?,
    };
    o.text = text;
    Some(o)
}

/// The place a size line gets when the hand takes it to `p`.
pub fn placed(c: &Constraint, sk: &Sketch, at: &Put, p: Point2, f: &Flat) -> Option<Put> {
    let u = f.u;
    let new = Put { size: c.id.number(), ..Default::default() };
    Some(match c.kind {
        ConKind::Dia(e) | ConKind::Rad(e) => {
            let m = sk.point(sk.entity(e)?.centre()?)?;
            let o = (p.dist(m) - sk.radius(e)?) / u;
            Put { ang: Some((p.y - m.y).atan2(p.x - m.x).to_degrees().round()), out: Some(if matches!(c.kind, ConKind::Rad(_)) && o < 0.0 { o.clamp(-300.0, -12.0) } else { o.clamp(12.0, 400.0) }.round()), ..new }
        }
        ConKind::Angle(a, b) => { let b = corner(sk, a, b, value(sk, c, false))?; Put { off: Some((p.dist(b.c) / u).clamp(18.0, 600.0).round()), ..new } }
        ConKind::Apart(e, g) if sk.radius(e).is_some() && sk.radius(g).is_some() => { let m = sk.point(sk.entity(e)?.centre()?)?; Put { off: Some(0.0), ang: Some((p.y - m.y).atan2(p.x - m.x).to_degrees().round()), ..new } }
        ConKind::Apart(e, g) if let Some((_, g)) = twins(sk, e, g) => {
            // it goes along the curve with the hand, and its number to the side where that is
            let ang = Some((curve(sk, g)?.nearest(p) * 360.0).round());
            let w = span(&c.kind, sk, None, &Put { ang, ..new.clone() }, u)?;
            Put { off: Some(0.0), ang, flip: (p - mid(w.a, w.b)).dot(w.b - w.a) < 0.0, ..new }
        }
        ConKind::Dist { along: Some(x), .. } => {
            let w = span(&c.kind, sk, None, at, u)?;
            let (get, run): (fn(Vec2) -> f64, fn(Vec2) -> f64) = if x == Axis::X { (|v| v.y, |v| v.x) } else { (|v| v.x, |v| v.y) };
            let (lo, hi) = (get(w.a).min(get(w.b)), get(w.a).max(get(w.b)));
            let off = if get(p) > (lo + hi) / 2.0 { (get(p) - hi).max(6.0 * u) } else { (get(p) - lo).min(-6.0 * u) };
            Put { off: Some((off / u).round()), flip: (run(p) < (run(w.a) + run(w.b)) / 2.0) == (run(w.a) < run(w.b)), ..new }
        }
        _ => { let w = span(&c.kind, sk, None, at, u)?; let m = mid(w.a, w.b); Put { off: Some(((p - w.a).dot(w.n) / u).round()), flip: (p - m).dot(w.b - w.a) < 0.0, ..new } }
    })
}

// ---- where they stand by themselves ----
/// What is already on the sheet while the sizes are put down, in pixels from the origin of the drawing; up is positive.
#[derive(Default)]
struct Sheet { ink: HashMap<(i32, i32), u8>, labels: Vec<[f64; 4]>, lines: Vec<[Vec2; 2]>, thin: Vec<[Vec2; 2]> }
fn cell(x: f64, y: f64) -> (i32, i32) { ((x / 7.0).floor() as i32, (y / 7.0).floor() as i32) }
/// Goes along a line in steps of a cell and counts where `f` holds.
fn walk(p: Vec2, q: Vec2, mut f: impl FnMut(Vec2, f64) -> bool) -> f64 {
    let n = (p.dist(q) / 7.0).ceil().clamp(1.0, 120.0) as usize;
    (0..=n).filter(|i| { let t = *i as f64 / n as f64; f(p.lerp(q, t), t) }).count() as f64
}
fn over(b: &[f64; 4], p: Vec2) -> bool { (p.x - b[0]).abs() < b[2] + 6.0 && (p.y - b[1]).abs() < b[3] + 3.0 }
/// How close beside a line a point is; its ends and what lies beyond them do not count.
fn beside(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let (d, w) = (b - a, p - a);
    let l = d.dot(d).max(1e-9);
    let t = w.dot(d) / l;
    if t * t * l < 25.0 || (1.0 - t) * (1.0 - t) * l < 25.0 || !(0.0..=1.0).contains(&t) { 99.0 } else { (w.x * d.y - w.y * d.x).abs() / l.sqrt() }
}
impl Sheet {
    fn at(&self, x: f64, y: f64) -> u8 { [(-3.0, -3.0), (3.0, -3.0), (-3.0, 3.0), (3.0, 3.0)].iter().map(|d| self.ink.get(&cell(x + d.0, y + d.1)).copied().unwrap_or(0)).max().unwrap_or(0) }
    fn cost(&self, b: &[f64; 4], line: Option<[Vec2; 2]>, ext: &[[Vec2; 2]], rim: bool, inside: &dyn Fn(Vec2) -> bool) -> f64 {
        let mut k = 0.0;
        for o in &self.labels { if (b[0] - o[0]).abs() < b[2] + o[2] && (b[1] - o[1]).abs() < b[3] + o[3] { k += 60.0; } }
        for [p, q] in &self.lines { if walk(*p, *q, |x, _| over(b, x)) > 0.0 { k += 16.0; } }
        for [p, q] in &self.thin { if walk(*p, *q, |x, _| over(b, x)) > 0.0 { k += 9.0; } }
        let (mut x, mut under) = (b[0] - b[2] + 3.0, 0u8);
        while x < b[0] + b[2] + 6.0 { for y in [b[1] - 7.0, b[1], b[1] + 7.0] { under = under.max(self.ink.get(&cell(x.min(b[0] + b[2]), y)).copied().unwrap_or(0)); } x += 7.0; }
        k += [0.0, 8.0, 24.0][under as usize];
        if inside(Vec2::new(b[0], b[1])) { k += 26.0; }
        if let Some([p, q]) = line {
            if rim { if walk(p, q, |x, t| t > 0.3 && self.at(x.x, x.y) > 0) > 0.0 { k += 14.0; } }
            else {
                k += (walk(p, q, |x, t| t > 0.04 && t < 0.96 && self.at(x.x, x.y) > 0) * 1.6).min(30.0);
                if inside(mid(p, q)) { k += 8.0; }
                let s = ahead(p, q).perp() * 11.0;
                k += (walk(p, q, |x, t| t > 0.1 && t < 0.9 && (self.at(x.x + s.x, x.y + s.y) > 0 || self.at(x.x - s.x, x.y - s.y) > 0)) * 1.3).min(16.0);
            }
            for o in &self.labels { if walk(p, q, |x, _| over(o, x)) > 0.0 { k += 16.0; } }
            let n: f64 = self.lines.iter().map(|[c, d]| walk(p, q, |x, _| beside(x, *c, *d) < 14.0)).sum();
            k += (n * if rim { 1.0 } else { 2.4 }).min(28.0);
        }
        for [p, q] in ext { for o in &self.labels { if walk(*p, *q, |x, _| over(o, x)) > 0.0 { k += 12.0; } } }
        k
    }
}

/// The best place found so far.
struct Best { k: f64, at: Put, b: [f64; 4], line: Option<[Vec2; 2]>, ext: Vec<[Vec2; 2]> }
/// What the layout has to know.
pub struct Ask<'a> {
    pub sk: &'a Sketch, pub regions: &'a Regions, /** Sizes the hand has placed. They stay. */ pub own: &'a [Put],
    /// Where the others stood before, and whether they have to stay there.
    pub old: Option<&'a HashMap<ConId, Put>>, pub keep: bool,
    /// A size that is only thought of. It comes last and has to be seen.
    pub would: Option<&'a Constraint>, pub flat: &'a Flat, pub free: Rect,
}

/// Puts the sizes where a draughtsman would: outside, the short ones nearest, clear of lines and of each other.
pub fn layout(q: &Ask<'_>) -> (HashMap<ConId, Put>, Option<Put>) {
    let (sk, u) = (q.sk, q.flat.u);
    let (mut put, mut thought) = (HashMap::new(), None);
    let bb = bounds(sk);
    let px = |p: Vec2| p / u;
    let mut sheet = Sheet::default();
    for e in sk.entities() {
        let Some(g) = sk.piece(e.id) else { continue };
        let n = (g.length() / u / 5.0).ceil().clamp(1.0, 800.0) as usize;
        for i in 0..=n { let p = px(g.at(i as f64 / n as f64).0); let k = sheet.ink.entry(cell(p.x, p.y)).or_insert(0); if *k != 2 { *k = if e.help { 1 } else { 2 }; } }
    }
    let inside = |p: Vec2| q.regions.at(p * u).is_some();
    let cut_off = |b: &[f64; 4]| { let p = q.flat.px(Vec2::new(b[0], b[1]) * u); let r = rect(p.x - b[2] as f32, p.y - b[3] as f32, 2.0 * b[2] as f32, 2.0 * b[3] as f32); let f = q.free.grow(-4.0); r.x < f.x || r.y < f.y || r.right() > f.right() || r.bottom() > f.bottom() };
    let own = |id: ConId| q.own.iter().find(|p| p.size == id.number());
    let usual = Put::default();
    let mut list: Vec<(&Constraint, bool, bool, f64, f64)> = sizes(sk).map(|c| (c, false)).chain(q.would.map(|c| (c, true))).map(|(c, w)| {
        let half = letter::wide(Said::measure(words(&c.kind, value(sk, c, false)))) as f64 / 2.0;
        let l = match c.kind { ConKind::Dia(_) | ConKind::Rad(_) => 1e8, ConKind::Angle(..) => 1.0, _ => span(&c.kind, sk, None, &usual, u).map_or(1.0, |s| s.a.dist(s.b)) };
        (c, w, w || own(c.id).is_none(), half, l)
    }).collect();
    // first what the hand has placed, then from short to long, and what is only thought of at the end
    list.sort_by(|a, b| (a.1, a.2).cmp(&(b.1, b.2)).then(a.4.total_cmp(&b.4)));
    for (c, is_would, _, w, _) in list {
        let mine = if is_would { None } else { own(c.id) };
        let was = mine.or_else(|| q.old.filter(|_| !is_would).and_then(|o| o.get(&c.id)));
        let fix = mine.or(was.filter(|_| q.keep && !is_would));
        let mut best: Option<Best> = None;
        let mut offer = |at: Put, b: [f64; 4], line: Option<[Vec2; 2]>, more: f64, ext: Vec<[Vec2; 2]>, rim: bool| {
            let same = was.is_some_and(|w| { let d = |a: Option<f64>, b: Option<f64>| (a.unwrap_or(0.0) - b.unwrap_or(0.0)).abs() < 0.5; (at.off.is_none() || d(at.off, w.off)) && (at.ang.is_none() || d(at.ang, w.ang)) && (at.out.is_none() || d(at.out, w.out)) && at.flip == w.flip });
            let k = more + if is_would && cut_off(&b) { 60.0 } else { 0.0 } + if fix.is_some() { 0.0 } else { sheet.cost(&b, line, &ext, rim, &inside) - if same { 12.0 } else { 0.0 } };
            if best.as_ref().is_none_or(|q| k < q.k) { best = Some(Best { k, at, b, line, ext }); }
        };
        let new = Put { size: c.id.number(), ..Default::default() };
        match c.kind {
            ConKind::Dia(e) | ConKind::Rad(e) => {
                let Some(g) = sk.piece(e) else { continue };
                let (Some(m), Some(r)) = (sk.entity(e).and_then(|x| x.centre()).and_then(|c| sk.point(c)), sk.radius(e)) else { continue };
                let (m, r, full) = (px(m), r / u, g.is_full());
                let a0 = { let s = px(g.start()) - m; s.y.atan2(s.x).to_degrees() };
                let sweep = g.sweep().to_degrees();
                let turns: Vec<f64> = if full { (0..24).map(|i| 45.0 + i as f64 * 15.0).collect() } else { [0.5, 0.36, 0.64, 0.2, 0.8].iter().map(|t| a0 + sweep * t).collect() };
                let outs: &[f64] = if full { &[20.0, 36.0, 58.0] } else { &[20.0, 36.0, 58.0, -26.0, -44.0] };
                let mut tries: Vec<(f64, f64)> = vec![];
                if let Some(f) = fix { tries.push((f.ang.unwrap_or(45.0), f.out.unwrap_or(24.0))); }
                else { if let Some(w) = was { tries.push((w.ang.unwrap_or(45.0), w.out.unwrap_or(24.0))); } for a in &turns { for o in outs { tries.push((*a, *o)); } } }
                for (ang, out) in tries {
                    let d = polar(ang);
                    let z = m + d * (r + out);
                    let side = if d.x * if out < 0.0 { -1.0 } else { 1.0 } >= -0.02 { 1.0 } else { -1.0 };
                    // a line along an axis is hard to tell from the axis
                    let axis = (ang.rem_euclid(90.0) + 45.0).rem_euclid(90.0) - 45.0;
                    let more = out.abs() * 0.12 + if full { (((ang + 495.0) % 360.0) - 180.0).abs() * 0.03 } else { 0.0 } + if axis.abs() < 4.0 { 14.0 } else { 0.0 } + if side < 0.0 { 1.5 } else { 0.0 };
                    offer(Put { ang: Some(ang.rem_euclid(360.0)), out: Some(out), ..new.clone() }, [z.x + side * (w + 8.0), z.y, w, 11.0], Some([m + d * r, z]), more, vec![], true);
                }
            }
            ConKind::Angle(a, b) => {
                let Some(b) = corner(sk, a, b, value(sk, c, false)) else { continue };
                let (d, m) = (b.from + b.sweep / 2.0, px(b.c));
                let one = [fix.and_then(|f| f.off).unwrap_or(38.0)];
                for off in if fix.is_some() { &one[..] } else { &[36.0, 50.0, 68.0, 90.0][..] } { offer(Put { off: Some(*off), ..new.clone() }, [m.x + d.cos() * off, m.y + d.sin() * off, w, 11.0], None, off * 0.1, vec![], false); }
            }
            _ => {
                let two = matches!(c.kind, ConKind::Apart(a, b) if sk.radius(a).is_some() && sk.radius(b).is_some() || twins(sk, a, b).is_some());
                let Some(s0) = span(&c.kind, sk, None, was.unwrap_or(&usual), u) else { continue };
                let on = |p: Vec2| p.dot(s0.n) / u;
                let (hi, lo) = (on(s0.a).max(on(s0.b)), on(s0.a).min(on(s0.b)));
                let cs: Vec<f64> = bb.map_or(vec![hi, lo], |b| [(0, 1), (2, 1), (0, 3), (2, 3)].iter().map(|(i, j)| on(Vec2::new(b[*i], b[*j]))).collect());
                let (most, least) = (cs.iter().copied().fold(f64::MIN, f64::max), cs.iter().copied().fold(f64::MAX, f64::min));
                let (top, bot, middle) = ((most - hi).max(0.0), (lo - least).max(0.0), (most + least) / 2.0);
                let rows = [24.0, 46.0, 68.0, 90.0, 112.0, 136.0, 160.0];
                let tries: Vec<(f64, f64)> = if let Some(f) = fix { vec![(f.off.unwrap_or(26.0), f.ang.unwrap_or(45.0))] }
                    else if two { [45.0, 20.0, 70.0, 135.0, 160.0, 110.0, 225.0, 315.0].iter().map(|a| (0.0, *a)).collect() }
                    else { was.and_then(|w| w.off).into_iter().chain(rows[..3].iter().copied()).chain(rows.iter().map(|r| top + r)).chain(rows[..3].iter().map(|r| -r)).chain(rows.iter().map(|r| -bot - r)).map(|o| (o.round(), 45.0)).collect() };
                for (off, ang) in tries {
                    let flips: &[bool] = match fix { Some(f) => if f.flip { &[true] } else { &[false] }, None => &[false, true] };
                    for &flip in flips {
                        let at = Put { off: Some(off), ang: Some(ang), flip, ..new.clone() };
                        let Some(s) = span(&c.kind, sk, None, &at, u) else { continue };
                        let (a, b) = (px(s.a2), px(s.b2));
                        let (l, d) = (a.dist(b), ahead(a, b));
                        let half = w * d.x.abs() + 11.0 * d.y.abs();
                        let short = l < 2.0 * half + 26.0;
                        let above = short && l > 24.0 && d.y.abs() < 0.7;
                        if flip && (!short || above) { continue; }
                        let m = if !short { mid(a, b) } else if above { let m = mid(a, b); Vec2::new(m.x, m.y + if px(s.ea).y > a.y + 3.0 { -14.0 } else { 14.0 }) } else if flip { a - d * (half + 20.0) } else { b + d * (half + 20.0) };
                        let line = if short && !above { [a - d * 17.0, b + d * 17.0] } else { [a, b] };
                        let wrong = !two && (middle - (hi + lo) / 2.0) * off > 1.0;
                        let side = off * if s.n.y.abs() > 1e-12 { s.n.y } else { -s.n.x } > 0.0;
                        let more = off.abs() * 0.11 + if wrong { 5.0 } else { 0.0 } + if side { 0.4 } else { 0.0 } + if flip { 0.6 } else { 0.0 };
                        offer(at, [m.x, m.y, w, 11.0], Some(line), more, vec![[px(s.ea), a], [px(s.eb), b]], false);
                    }
                }
            }
        }
        let Some(b) = best else { continue };
        if is_would { thought = Some(b.at); } else if mine.is_none() { put.insert(c.id, b.at); }
        sheet.labels.push(b.b);
        sheet.lines.extend(b.line);
        sheet.thin.extend(b.ext.into_iter().filter(|[p, q]| p.dist(*q) > 8.0));
    }
    (put, thought)
}
/// Between two places, for the short way a size goes when a shape closes around it.
pub fn between(a: &Put, b: &Put, t: f64) -> Put {
    let mix = |a: Option<f64>, b: Option<f64>| b.map(|b| { let a = a.unwrap_or(b); a + (b - a) * t });
    let turn = |a: Option<f64>, b: Option<f64>| b.map(|b| { let a = a.unwrap_or(b); a + ((b - a + 540.0).rem_euclid(360.0) - 180.0) * t });
    Put { size: b.size, off: mix(a.off, b.off), ang: turn(a.ang, b.ang), out: mix(a.out, b.out), flip: b.flip }
}
