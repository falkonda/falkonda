//! What a frame is cut from: the list of its bars with their lengths and angles, and how they are best cut from the bars that are sold.
use ecad_say::{Said, say};
use crate::Built;
use crate::bars::{Bar, Cut, Even};
use app_doc::Part;
use app_doc::materials::material;
use app_doc::names::Body as Name;
use app_doc::sums::number;
use kern_math::{Point2, Vec2};
use kern_occt::Occt;
use kern_script::Kernel;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// Lengths closer than this are the same, in millimetres.
const SAME: f64 = 0.05;

/// Bars that are cut alike.
#[derive(Clone, Debug)]
pub struct Row {
    /// `Square tube 40 × 40 × 3`.
    pub name: String,
    /// The id of the material.
    pub material: String,
    pub cut: Cut,
    pub bodies: Vec<Name>,
    /// Of one, in grams. `None` if the material is not known.
    pub grams: Option<f64>,
    /// Something else was done to it after it was cut: holes, a notch.
    pub worked: bool,
    /// One of its corners could not be solved: its length has to be measured there.
    pub doubt: bool,
}
/// Plates that are alike.
#[derive(Clone, Debug)]
pub struct Plate { pub name: String, pub material: String, pub bodies: Vec<Name>, pub grams: Option<f64> }
#[derive(Clone, Debug, Default)]
pub struct List { pub rows: Vec<Row>, pub plates: Vec<Plate> }

pub fn round(v: f64, k: f64) -> f64 { (v * k).round() / k + 0.0 }
/// A length as it stands in the list: to a tenth.
pub fn mm(v: f64) -> String { number(round(v, 10.0)) }
/// An angle: to a tenth of a degree.
pub fn deg(v: f64) -> String { format!("{}°", number(round(v, 10.0))) }

impl Row {
    /// Its two ends in words: `45° and 45°`, `square`.
    pub fn ends(&self) -> Said {
        let one = |i: usize| { let s = &self.cut.ends[i]; if s.coped { say!("round", as "the end of a bar") } else if s.twice { say!("{} twice", deg(s.angle)) } else if s.angle == 0.0 { say!("square", as "the end of a bar") } else { Said::measure(deg(s.angle)) } };
        let (a, b) = (one(0), one(1));
        if a == b && a == *"square" { a } else { say!("{a} and {b}") }
    }
    /// The same with how the second slant lies to the first, for a table that has no room for a note.
    pub fn ends_told(&self) -> Said {
        let c = &self.cut;
        let e = self.ends();
        if self.doubt { return say!("{e}, length not certain"); }
        match c.twist.filter(|_| c.ends.iter().all(|s| !s.coped && !s.twice)) { Some(t) if t > 179.95 => say!("{e}, parallel"), Some(t) if t >= 0.05 => say!("{e}, turned {}", deg(t)), _ if c.bent => say!("{e}, bent"), _ => e }
    }
    /// What has to be known beside the length and the two angles.
    pub fn note(&self) -> Said {
        let mut out = vec![];
        let c = &self.cut;
        if self.doubt { out.push(say!("length not certain, measure it at its corner")); }
        let plain = c.ends.iter().all(|s| !s.coped && !s.twice);
        if plain && let Some(t) = c.twist { if t < 0.05 { out.push(say!("both slants to the same side")); } else if t > 179.95 { out.push(say!("both slants parallel")); } else { out.push(say!("second slant turned by {}", deg(t))); } }
        if c.ends.iter().any(|s| s.coped) { out.push(say!("cut to the shape of the round bar")); }
        if c.bent { out.push(say!("bent, the length is that of its middle line")); }
        if self.worked { out.push(say!("worked on after it is cut")); }
        Said::join(out, ", ")
    }
    pub fn count(&self) -> usize { self.bodies.len() }
}

/// The ways a profile can be turned, and turned over, so that it looks the same: the angle, and whether its ends change places.
fn ways(e: Even) -> Vec<(f64, bool)> {
    let turns = |l: &[f64]| l.iter().map(|a| (*a, false)).collect::<Vec<_>>();
    let mut v = match e { Even::All => vec![], Even::Square => turns(&[0.0, FRAC_PI_2, PI, 1.5 * PI]), Even::Both => turns(&[0.0, PI]), _ => turns(&[0.0]) };
    v.extend(match e { Even::All => vec![], Even::Square => vec![0.0, FRAC_PI_2, PI, 1.5 * PI], Even::Both => vec![0.0, PI], Even::Slant => vec![FRAC_PI_2], Even::No => vec![] }.into_iter().map(|a| (a, true)));
    v
}
/// Whether two bars of one profile are cut alike, however they lie.
fn alike(e: Even, a: &Cut, b: &Cut) -> bool {
    let near = |x: f64, y: f64| (x - y).abs() < SAME;
    if a.bent != b.bent || !near(a.len, b.len) || !near(a.least, b.least) || !near(a.whole, b.whole) { return false; }
    let turned = |x: f64, y: f64| { let d = (x - y).rem_euclid(TAU); d.min(TAU - d) < 2e-3 };
    let end = |p: &crate::bars::Slant, q: &crate::bars::Slant, to: &dyn Fn(f64) -> f64| p.coped == q.coped && p.twice == q.twice && near(p.angle, q.angle) && (p.angle == 0.0 || q.angle == 0.0 || turned(p.toward, to(q.toward)));
    let test = |by: f64, over: bool| if over { let f = |w: f64| by - w; end(&a.ends[0], &b.ends[1], &f) && end(&a.ends[1], &b.ends[0], &f) } else { let f = |w: f64| w + by; end(&a.ends[0], &b.ends[0], &f) && end(&a.ends[1], &b.ends[1], &f) };
    if e == Even::All {
        // turned until the first slants lie on each other
        let first = |q: &Cut, over: bool| if over { [q.ends[1], q.ends[0]] } else { q.ends };
        return [false, true].into_iter().any(|over| { let q = first(b, over); let k = usize::from(a.ends[0].angle == 0.0); let by = if over { a.ends[k].toward + q[k].toward } else { a.ends[k].toward - q[k].toward }; test(by, over) });
    }
    ways(e).into_iter().any(|(by, over)| test(by, over))
}

/// The bars and plates of all frames of a part, those that are cut alike together.
pub fn list(part: &Part, built: &Built) -> List {
    let mut rows: Vec<(Row, Even, f64)> = vec![];
    let mut plates: Vec<(Plate, Option<f64>)> = vec![];
    let kinds: std::collections::BTreeSet<u32> = part.steps.iter().filter(|s| matches!(s.does, app_doc::steps::Does::Frame(_) | app_doc::steps::Does::Cap(_) | app_doc::steps::Does::Gusset(_) | app_doc::steps::Does::Move(_) | app_doc::steps::Does::Pattern(_) | app_doc::steps::Does::Mirror(_))).map(|s| s.id).collect();
    let size: BTreeMap<Name, f64> = built.bodies.iter().filter(|b| built.bars.contains_key(&b.id) || built.plates.contains_key(&b.id)).map(|b| (b.id, Occt.mass(&b.body).map_or(0.0, |m| m.volume))).collect();
    // what became one with others is told by its cuts alone, and so are those it is one with
    let one: BTreeSet<Name> = built.bars.keys().chain(built.plates.keys()).filter(|n| !size.contains_key(n)).copied().collect();
    let joined = |b: &Name| one.contains(b) || !one.is_empty() && built.bodies.iter().find(|s| s.id == *b).is_some_and(|s| s.faces.iter().any(|f| one.iter().any(|o| o.step == f.step && o.piece == f.copy)));
    let same = |a: f64, b: f64| (a - b).abs() < 2e-4 * b.abs() + 1.0;
    let grams = |id: &str, v: f64| { let m = material(id); m.known().then(|| m.grams(v)) };
    for (n, bar) in &built.bars {
        let (id, cut) = (part.material_of(*n).to_string(), bar.cut());
        let volume = if joined(n) { bar.volume() } else { size[n] };
        let worked = !joined(n) && built.bodies.iter().any(|b| b.id == *n && b.faces.iter().any(|f| !kinds.contains(&f.step)));
        match rows.iter_mut().find(|(r, e, v)| r.name == bar.section.name && r.material == id && r.doubt == bar.doubt && alike(*e, &r.cut, &cut) && same(volume, *v)) {
            Some((r, ..)) => { r.bodies.push(*n); r.worked |= worked; }
            None => rows.push((Row { name: bar.section.name.clone(), grams: grams(&id, volume), material: id, cut, bodies: vec![*n], worked, doubt: bar.doubt }, bar.section.even, volume)),
        }
    }
    for (n, p) in &built.plates {
        let id = part.material_of(*n).to_string();
        // without a size of its own it goes with those of its name
        let volume = size.get(n).copied().filter(|_| !joined(n));
        match plates.iter_mut().find(|(q, v)| q.name == p.name && q.material == id && volume.zip(*v).is_none_or(|(a, b)| same(a, b))) {
            Some((q, v)) => { q.bodies.push(*n); if v.is_none() { *v = volume; q.grams = volume.and_then(|v| grams(&id, v)); } }
            None => plates.push((Plate { name: p.name.clone(), grams: volume.and_then(|v| grams(&id, v)), material: id, bodies: vec![*n] }, volume)),
        }
    }
    let mut rows: Vec<Row> = rows.into_iter().map(|r| r.0).collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name).then(a.material.cmp(&b.material)).then(b.cut.len.total_cmp(&a.cut.len)));
    let mut plates: Vec<Plate> = plates.into_iter().map(|p| p.0).collect();
    plates.sort_by(|a, b| a.name.cmp(&b.name));
    List { rows, plates }
}

impl List {
    pub fn is_empty(&self) -> bool { self.rows.is_empty() && self.plates.is_empty() }
    pub fn bars(&self) -> usize { self.rows.iter().map(Row::count).sum() }
    pub fn grams(&self) -> f64 { self.rows.iter().map(|r| r.grams.unwrap_or(0.0) * r.count() as f64).chain(self.plates.iter().map(|p| p.grams.unwrap_or(0.0) * p.bodies.len() as f64)).sum() }
    /// What to buy for it, for every profile.
    pub fn buy(&self, stock: f64, saw: f64) -> Vec<Buy> {
        let mut kinds: BTreeMap<(String, String), Vec<(usize, f64)>> = BTreeMap::new();
        for (i, r) in self.rows.iter().enumerate() { let l = kinds.entry((r.name.clone(), r.material.clone())).or_default(); for _ in 0..r.count() { l.push((i, r.cut.whole)); } }
        kinds.into_iter().map(|((name, material), l)| {
            let (long, fits): (Vec<_>, Vec<_>) = l.into_iter().partition(|p| p.1 > stock + 1e-6);
            let bars = pack(&fits.iter().map(|p| p.1).collect::<Vec<_>>(), stock, saw).into_iter().map(|b| { let cuts: Vec<(usize, f64)> = b.into_iter().map(|i| fits[i]).collect(); let used: f64 = cuts.iter().map(|c| c.1 + saw).sum(); Stock { cuts, rest: (stock - used).max(0.0) } }).collect();
            let mut long: Vec<usize> = long.into_iter().map(|p| p.0).collect();
            long.dedup();
            Buy { name, material, bars, long }
        }).collect()
    }
    /// As a table for a spreadsheet, with what to buy below it.
    pub fn csv(&self, stock: f64, saw: f64) -> String {
        let q = |s: &str| if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
        let kg = |g: Option<f64>, n: usize| g.map_or(String::new(), |g| format!("{:.3}", g * n as f64 / 1000.0));
        let named = |id: &str| q(material(id).name);
        let mut out = String::from("No,Count,Part,Material,Length (mm),Short side (mm),Tip to tip (mm),First end (° from square),Second end (° from square),Second turned by (°),Note,One (kg),All (kg)\n");
        for (i, r) in self.rows.iter().enumerate() {
            let c = &r.cut;
            out += &format!("{},{},{},{},{},{},{},{},{},{},{},{},{}\n", i + 1, r.count(), q(&r.name), named(&r.material), mm(c.len), mm(c.least), mm(c.whole), number(round(c.ends[0].angle, 100.0)), number(round(c.ends[1].angle, 100.0)), c.twist.map_or(String::new(), |t| number(round(t, 100.0))), q(r.note().english()), kg(r.grams, 1), kg(r.grams, r.count()));
        }
        for (i, p) in self.plates.iter().enumerate() { out += &format!("{},{},{},{},,,,,,,,{},{}\n", self.rows.len() + i + 1, p.bodies.len(), q(&p.name), named(&p.material), kg(p.grams, 1), kg(p.grams, p.bodies.len())); }
        out += &format!("\nTo buy,Material,Bars of {} mm,Cut from each\n", number(stock));
        for b in self.buy(stock, saw) {
            for (n, s) in b.alike() { out += &format!("{},{},{n},{}\n", q(&b.name), named(&b.material), q(&format!("{} (rest {})", s.cuts.iter().map(|c| mm(c.1)).collect::<Vec<_>>().join(" + "), mm(s.rest)))); }
            for i in &b.long { out += &format!("{},{},,{}\n", q(&b.name), named(&b.material), q(&format!("No {} is longer than a bar", i + 1))); }
        }
        out
    }
}

/// What to buy of one profile.
#[derive(Clone, Debug)]
pub struct Buy { pub name: String, pub material: String, pub bars: Vec<Stock>, /** The rows of the list that are longer than a bar. */ pub long: Vec<usize> }
/// One bar as it is sold: the pieces cut from it, each by its row and how much it takes, and what is left.
#[derive(Clone, Debug, PartialEq)]
pub struct Stock { pub cuts: Vec<(usize, f64)>, pub rest: f64 }
impl Buy {
    /// Bars that are cut the same way, and how many of them.
    pub fn alike(&self) -> Vec<(usize, &Stock)> {
        let mut out: Vec<(usize, &Stock)> = vec![];
        for b in &self.bars { match out.iter_mut().find(|o| o.1.cuts.iter().map(|c| c.0).eq(b.cuts.iter().map(|c| c.0))) { Some(o) => o.0 += 1, None => out.push((1, b)) } }
        out
    }
}

/// Shares pieces out over as few bars as it can find. Each cut takes the width of the saw, but none is needed where the bar ends.
pub fn pack(l: &[f64], stock: f64, saw: f64) -> Vec<Vec<usize>> {
    let room = stock + saw;
    let need: Vec<f64> = l.iter().map(|v| v + saw).collect();
    let mut order: Vec<usize> = (0..l.len()).collect();
    order.sort_by(|a, b| need[*b].total_cmp(&need[*a]).then(a.cmp(b)));
    // the largest first, each where it leaves the least
    let mut best: Vec<(f64, Vec<usize>)> = vec![];
    for i in &order {
        match best.iter_mut().filter(|b| b.0 + need[*i] <= room + 1e-6).max_by(|a, b| a.0.total_cmp(&b.0)) { Some(b) => { b.0 += need[*i]; b.1.push(*i); } None => best.push((need[*i], vec![*i])) }
    }
    let least = (need.iter().sum::<f64>() / room - 1e-9).ceil() as usize;
    if best.len() > least {
        // bar by bar: the longest that is left, and what fills the rest best
        let mut left = order.clone();
        let mut full: Vec<(f64, Vec<usize>)> = vec![];
        while !left.is_empty() && full.len() < best.len() {
            let first = left.remove(0);
            let (mut most, mut pick) = (need[first], vec![]);
            let mut tries = 40_000;
            fill(&left, &need, 0, need[first], room, &mut vec![], &mut most, &mut pick, &mut tries);
            left.retain(|i| !pick.contains(i));
            full.push((most, std::iter::once(first).chain(pick).collect()));
        }
        if left.is_empty() && full.len() < best.len() { best = full; }
    }
    best.into_iter().map(|b| b.1).collect()
}
#[allow(clippy::too_many_arguments)]
fn fill(left: &[usize], need: &[f64], from: usize, used: f64, room: f64, now: &mut Vec<usize>, most: &mut f64, pick: &mut Vec<usize>, tries: &mut u32) {
    if used > *most + 1e-6 { *most = used; pick.clone_from(now); }
    if room - *most < 1e-6 { return; }
    let mut last = f64::NAN;
    for k in from..left.len() {
        if *tries == 0 { return; }
        let n = need[left[k]];
        if n == last || used + n > room + 1e-6 { continue; }
        last = n;
        *tries -= 1;
        now.push(left[k]);
        fill(left, need, k + 1, used + n, room, now, most, pick, tries);
        now.pop();
    }
}

impl Bar {
    /// The same bar somewhere else.
    pub(crate) fn moved(&self, t: &kern_math::Transform) -> Option<Self> {
        if (t.scale() - 1.0).abs() > 1e-12 { return None; }
        use crate::bars::Trim;
        use kern_script::kernel::Seg3;
        let mut b = self.clone();

        for s in &mut b.path.segs {
            match s { Seg3::Line { a, b } => { *a = t.point(*a); *b = t.point(*b); } Seg3::Arc { a, mid, b } => { *a = t.point(*a); *mid = t.point(*mid); *b = t.point(*b); } Seg3::Nurbs(c) => for p in &mut c.poles { *p = t.point(*p); }, _ => return None }
        }
        for e in b.ends.iter_mut().flatten() {
            e.at = t.point(e.at);
            for v in [&mut e.into, &mut e.x, &mut e.y] { *v = t.direction(*v); }
            for q in &mut e.trims { match q { Trim::Flat { o, k } => { *o = t.point(*o); *k = t.direction(*k); } Trim::Round { o, axis, .. } => { *o = t.point(*o); *axis = t.direction(*axis); } } }
        }
        if t.is_mirrored() {
            // the same profile, seen from its other end
            let Some(e) = &mut b.ends else { return None };
            e.swap(0, 1);
            b.path.segs.reverse();
            for s in &mut b.path.segs { match s { Seg3::Line { a, b } | Seg3::Arc { a, b, .. } => std::mem::swap(a, b), _ => return None } }
            b.frame = kern_math::Frame::new(e[0].at, e[0].into, e[0].x)?;
        } else { b.frame = kern_math::Frame::new(t.point(b.frame.origin()), t.direction(b.frame.z()), t.direction(b.frame.x()))?; }
        Some(b)
    }
    /// How much of it there is after it is cut, in cubic millimetres. Only close where it is cut round or twice.
    pub fn volume(&self) -> f64 {
        let ring = |l: &[(u32, app_sketch::Piece)]| {
            let p: Vec<Point2> = l.iter().flat_map(|p| { let n = if p.1.is_line() { 1 } else { 360 }; (0..n).map(move |i| p.1.at(i as f64 / n as f64).0) }).collect();
            (0..p.len()).fold((0.0, Vec2::ZERO), |(a, m), i| { let (p, q) = (p[i], p[(i + 1) % p.len()]); let c = p.cross(q) / 2.0; (a + c, m + (p + q) * (c / 3.0)) })
        };
        let s = &self.section.shape;
        let (mut area, mut m) = ring(&s.outer);
        if area < 0.0 { area = -area; m = m * -1.0; }
        for h in &s.holes { let (a, n) = ring(h); let k = a.signum(); area -= a * k; m = m - n * k; }
        if area < 1e-9 { return 0.0; }
        let c = m * (1.0 / area);
        area * (self.len - self.ends.as_ref().map_or(0.0, |e| e[0].begins(c) + e[1].begins(c)))
    }
}

impl Bar {
    /// The volume between its cuts as they really are, round ones as well, added up in thin strips over its profile.
    pub fn filled(&self) -> f64 {
        let (s, Some(ends)) = (&self.section, &self.ends) else { return self.volume() };
        let ring = |l: &[(u32, app_sketch::Piece)]| -> Vec<Point2> { l.iter().flat_map(|(_, p)| { let n = if p.is_line() { 1 } else if l.len() == 1 { 180 } else { 24 }; (0..n).map(move |i| p.at(i as f64 / n as f64).0) }).collect() };
        let rings: Vec<Vec<Point2>> = std::iter::once(&s.shape.outer).chain(&s.shape.holes).map(|l| ring(l)).collect();
        let (w, most) = ((s.hi.x - s.lo.x) / 60.0, (s.hi.y - s.lo.y) / 200.0);
        // no strip goes over a corner, so a flat side is where it is
        let mut at: Vec<f64> = rings.iter().flatten().map(|p| p.y).collect();
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
        at.windows(2).flat_map(|q| { let n = ((q[1] - q[0]) / most).ceil().max(1.0) as usize; let (a, h) = (q[0], (q[1] - q[0]) / n as f64); (0..n).map(move |i| (a + (i as f64 + 0.5) * h, h)) }).map(|(y, h)| {
            let mut x: Vec<f64> = rings.iter().flat_map(|r| (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()]))).filter(|(a, b)| (a.y > y) != (b.y > y)).map(|(a, b)| a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x)).collect();
            x.sort_by(f64::total_cmp);
            x.chunks_exact(2).map(|c| {
                let n = ((c[1] - c[0]) / w).ceil().max(1.0) as usize;
                let d = (c[1] - c[0]) / n as f64;
                (0..n).map(|i| { let p = Point2::new(c[0] + (i as f64 + 0.5) * d, y); (self.len - ends[0].begins(p) - ends[1].begins(p)).max(0.0) * d * h }).sum::<f64>()
            }).sum::<f64>()
        }).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether every piece is there once and every bar is long enough.
    #[track_caller]
    fn packed(l: &[f64], stock: f64, saw: f64, want: usize) {
        let p = pack(l, stock, saw);
        let mut all: Vec<usize> = p.iter().flatten().copied().collect();
        all.sort_unstable();
        assert_eq!(all, (0..l.len()).collect::<Vec<_>>());
        for b in &p { let used: f64 = b.iter().map(|i| l[*i]).sum::<f64>() + saw * (b.len() - 1) as f64; assert!(used <= stock + 1e-6, "{used}"); }
        assert_eq!(p.len(), want, "{p:?}");
    }
    #[test]
    fn pieces_are_shared_out_over_few_bars() {
        packed(&[], 6000.0, 3.0, 0);
        packed(&[6000.0], 6000.0, 3.0, 1);
        // without the saw three would fit
        packed(&[2000.0; 3], 6000.0, 0.0, 1);
        packed(&[2000.0; 3], 6000.0, 3.0, 2);
        // the largest first needs four, but it can be done with three
        packed(&[60.0, 24.0, 16.0, 60.0, 21.0, 19.0, 44.0, 22.0, 17.0, 9.0, 8.0], 100.0, 0.0, 3);
        packed(&[1240.0, 1240.0, 840.0, 840.0, 730.0, 730.0, 730.0, 730.0], 6000.0, 3.0, 2);
    }
    #[test]
    fn many_pieces_take_no_time() {
        let mut s = 7u64;
        let l: Vec<f64> = (0..600).map(|_| { s ^= s << 13; s ^= s >> 7; s ^= s << 17; 200.0 + (s % 2800) as f64 }).collect();
        let t = std::time::Instant::now();
        let n = pack(&l, 6000.0, 3.0).len();
        let least = (l.iter().map(|v| v + 3.0).sum::<f64>() / 6003.0).ceil() as usize;
        eprintln!("{n} bars, {least} at least, {:?}", t.elapsed());
        assert!(n <= least + 1 && t.elapsed().as_secs() < 5);
    }
}
