//! The way of the cutter over a sheet: what is engraved first, then the holes of each part, then the line around it. The way lies beside the
//! line by half of what the cut is wide, begins in the waste, and leaves bridges where a part would fall or tip.
use crate::nest::{Ask, Nest};
use crate::ring::{Box2, Piece, Ring, Way, between};
use kern_math::Vec2;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Process { #[default] Laser, Plasma, Water }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Stuff { #[default] Steel, Stainless, Aluminium, Brass, Wood, Plastic }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Bridges { None, /** Only parts small enough to fall between the slats or to tip up. */ #[default] Small, All }

/// How a machine cuts one sort of sheet. All in mm, seconds and mm per second.
#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub process: Process, /** How wide the cut is. */ pub kerf: f64, pub speed: f64, /** Until it is through, at every start. */ pub pierce: f64,
    pub engrave: f64, pub rapid: f64, /** How far beside the line it begins. */ pub lead: f64, pub bridges: Bridges, /** How wide a bridge is. */ pub bridge: f64,
    /** The smallest hole that comes out well. */ pub least: f64, /** Holes too narrow to be cut get a cross in their middle, to be drilled. */ pub centre: bool, /** What is left of the last sheet is cut off straight. */ pub trim: bool, /** What an hour costs. */ pub hour: f64,
}
/// Between the values of a table: (thickness, value), on a line in logarithms as speeds go by powers of the thickness.
fn table(l: &[(f64, f64)], t: f64) -> f64 {
    let i = l.partition_point(|p| p.0 < t).clamp(1, l.len() - 1);
    let (a, b) = (l[i - 1], l[i]);
    (a.1.ln() + (b.1 / a.1).ln() * (t / a.0).ln() / (b.0 / a.0).ln()).exp()
}
impl Machine {
    /// Usual numbers, to begin with. Laser: the middle of the tables for a fibre laser of 3 kW, for wood and plastic a CO2 laser of 100 W.
    /// Plasma: a torch of 80 A with air. Water: 3400 bar with sand, by the formula of Zeng and Kim for a middling edge.
    pub fn usual(process: Process, stuff: Stuff, thick: f64) -> Self {
        let t = thick.max(0.3);
        let soft = matches!(stuff, Stuff::Wood | Stuff::Plastic);
        // metres in a minute
        let speed = match process {
            Process::Laser => match stuff {
                Stuff::Steel => table(&[(1.0, 13.0), (2.0, 6.5), (3.0, 4.25), (5.0, 3.25), (6.0, 2.0), (10.0, 1.2), (12.0, 0.9), (16.0, 0.65), (20.0, 0.5)], t),
                Stuff::Stainless => table(&[(1.0, 40.0), (2.0, 15.0), (3.0, 8.5), (4.0, 4.5), (5.0, 2.9), (6.0, 1.85), (8.0, 1.05), (10.0, 0.7)], t),
                Stuff::Aluminium => table(&[(1.0, 32.0), (2.0, 13.0), (3.0, 7.2), (4.0, 5.7), (5.0, 3.2), (6.0, 1.9), (8.0, 0.95)], t),
                Stuff::Brass => table(&[(1.0, 25.0), (2.0, 12.0), (3.0, 6.6), (4.0, 3.7), (5.0, 2.4), (6.0, 1.35)], t),
                _ => table(&[(2.0, 2.0), (3.0, 1.2), (6.0, 0.45), (10.0, 0.18)], t),
            }.min(40.0),
            Process::Plasma => table(&[(1.5, 7.1), (3.0, 4.8), (4.8, 3.4), (6.4, 2.5), (9.5, 1.0), (12.7, 0.9), (15.9, 0.46), (25.4, 0.2)], t),
            Process::Water => {
                let n = match stuff { Stuff::Steel => 87.6, Stuff::Stainless => 83.4, Stuff::Aluminium => 213.0, Stuff::Brass => 120.0, _ => 600.0 };
                // ksi, inches and pounds
                (n * 50f64.powf(1.594) * 0.014f64.powf(1.374) * 0.8f64.powf(0.343) / (163.0 * 3.0 * (t / 25.4) * 0.04f64.powf(0.618))).powf(1.15) * 0.0254
            }.min(8.0),
        };
        let (kerf, pierce, lead, bridge, least, hour) = match process {
            Process::Laser if soft => (0.2, 0.3, 1.0, 0.6, 0.5, 40.0),
            Process::Laser => ((0.12 + 0.02 * t).min(0.5), 0.1 + 0.02 * t * t, (1.0 + 0.4 * t).min(6.0), 0.3 + 0.03 * t, 0.5 * t, 100.0),
            Process::Plasma => (table(&[(1.5, 1.5), (3.0, 1.5), (6.4, 2.3), (12.7, 2.5), (25.4, 3.3)], t), table(&[(1.5, 0.05), (3.0, 0.1), (6.4, 0.4), (12.7, 0.6), (25.4, 2.0)], t), 3.0 + 0.5 * t, 2.0 + 0.1 * t, (1.5 * t).max(5.0), 60.0),
            Process::Water => (1.0, 2.0 + 0.8 * t, 2.0 + 0.2 * t, 1.0 + 0.05 * t, 1.5, 110.0),
        };
        Self { process, kerf, speed: speed * 1000.0 / 60.0, pierce, engrave: if soft { 100.0 } else { 150.0 }, rapid: if process == Process::Laser { 1000.0 } else { 300.0 }, lead, bridges: Bridges::Small, bridge, least, centre: true, trim: false, hour }
    }
    /// Room between two parts: the cut of each, and a web that keeps its shape between them.
    pub fn gap(&self, thick: f64) -> f64 {
        let web = match self.process { Process::Laser => thick.max(1.5), Process::Plasma => thick.max(4.0) * 1.2, Process::Water => (0.6 * thick).max(2.0) };
        ((web + self.kerf) * 2.0).ceil() / 2.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind { Mark, Inner, Outer, /** Cuts off what is left of the sheet. */ Trim }
/// From one start to the next stop.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run { pub lead: Way, pub cut: Way, pub out: Way }
impl Run {
    /// All of it in one.
    pub fn whole(&self) -> Way { let mut l = vec![]; for w in [&self.lead, &self.cut, &self.out] { if !w.0.is_empty() { l.pop(); l.extend(w.0.iter().copied()); } } Way(l) }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Cut { pub kind: Kind, /** Which part of the sheet. */ pub spot: Option<usize>, pub runs: Vec<Run>, pub bridges: usize }
#[derive(Clone, Debug, PartialEq)]
pub enum Note { /** A hole that is narrower than the cut; it was marked or left out. */ Shut { spot: usize, hole: usize, wide: f64 }, /** A hole smaller than this machine cuts well. */ Tiny { spot: usize, hole: usize, wide: f64 }, /** A gap in the outline where the cutter can't get in. */ Narrow { spot: usize }, /** No room for a way in beside the line: it begins on the line itself. */ OnLine { spot: usize } }
/// All that is done on one sheet, in this order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Job { pub cuts: Vec<Cut>, pub notes: Vec<Note>, pub cut: f64, pub mark: f64, pub travel: f64, pub starts: usize, pub secs: f64 }

const SAMPLE: usize = 12;
/// What a way in must not come near to.
struct Around { parts: Vec<(Box2, Ring)>, w: f64, h: f64 }
impl Around {
    /// Whether everything on a way keeps `d` from all lines but the one it leads to, and `own` from that.
    fn clear(&self, way: &Way, me: usize, own: &Ring, outside: bool, d: f64) -> bool {
        let b = way.bounds();
        if b.lo.x < d || b.lo.y < d || b.hi.x > self.w - d || b.hi.y > self.h - d { return false; }
        let Some(s) = way.start() else { return false };
        if own.holds(s) == outside { return false; }
        let far = |r: &Ring, d: f64| way.pieces().all(|p| r.pieces().all(|q| between(&p, &q) >= d));
        far(own, d - 1e-6) && self.parts.iter().enumerate().all(|(i, (c, r))| i == me || !c.grown(1.5 * d).meets(&b) || far(r, 1.5 * d))
    }
}
/// Ways in at a place, the longest first. The waste is always on the left.
fn ways_in(at: Vec2, along: Vec2, corner: bool, long: f64) -> impl Iterator<Item = (f64, Way)> {
    [1.0, 0.75, 0.5, 0.35, 0.2, 0.1].into_iter().flat_map(move |k| {
        let n = along.perp();
        let straight = (k * long, Way(vec![(at - along * (k * long), 0.0), (at, 0.0)]));
        let r = k * long / (PI / 2.0);
        let round = (k * long, Way(vec![(at + n * r - along * r, (PI / 8.0).tan()), (at, 0.0)]));
        if corner { vec![straight, round] } else { vec![round] }
    })
}
/// A place on a line where a cut can begin.
struct Start { i: usize, t: f64, at: Vec2, lead: Way, long: f64 }

struct Cutter<'a> { m: &'a Machine, around: Around, head: Vec2, job: Job }
impl Cutter<'_> {
    fn go(&mut self, to: Vec2) { let d = self.head.dist(to); self.job.travel += d; self.job.secs += d / self.m.rapid + if d > 0.0 { 0.15 } else { 0.0 }; self.head = to; }
    fn add(&mut self, c: Cut) {
        for r in &c.runs {
            let w = r.whole();
            let (Some(a), Some(b)) = (w.start(), w.end()) else { continue };
            self.go(a);
            if c.kind == Kind::Mark { self.job.mark += w.long(); self.job.secs += w.long() / self.m.engrave; } else { self.job.cut += w.long(); self.job.starts += 1; self.job.secs += w.long() / self.m.speed + self.m.pierce; }
            self.head = b;
        }
        if !c.runs.is_empty() { self.job.cuts.push(c); }
    }
    /// The best place to begin: with the longest way in, a corner before the middle of a side, near to where the cutter stands.
    fn begin(&self, path: &Ring, me: usize, own: &Ring, outside: bool) -> Option<Start> {
        let half = 0.5 * self.m.kerf;
        let l: Vec<Piece> = path.pieces().collect();
        let mut all: Vec<(bool, usize, f64, Vec2, Vec2)> = vec![];
        for (i, p) in l.iter().enumerate() {
            let before = &l[(i + l.len() - 1) % l.len()];
            let turn = |a: Vec2, b: Vec2| a.cross(b).atan2(a.dot(b));
            // outside of a corner, which the offset has made round
            let sharp = turn(before.along(1.0), p.along(0.0)) < -0.3 || before.round().is_some_and(|r| r.1 < half * 1.01) && before.sweep() < -0.3;
            if sharp && p.long() > half { all.push((true, i, 0.0, p.a, p.along(0.0))); }
            if p.long() > 2.0 * half || l.len() < 3 { for t in [0.5, 0.25, 0.75] { all.push((false, i, t, p.at(t), p.along(t))); } }
        }
        all.sort_by(|a, b| b.0.cmp(&a.0).then(a.3.dist(self.head).total_cmp(&b.3.dist(self.head))));
        if all.len() > 160 { let n = all.len().div_ceil(160); all = all.into_iter().step_by(n).collect(); }
        let long = if outside { self.m.lead } else { let b = path.bounds().size(); self.m.lead.min(0.6 * b.x.min(b.y)) };
        let mut best: Option<Start> = None;
        for (corner, i, t, at, along) in all {
            for (k, lead) in ways_in(at, along, corner, long) {
                if best.as_ref().is_some_and(|b| b.long >= k - 1e-9) { break; }
                if self.around.clear(&lead, me, own, outside, half) { best = Some(Start { i, t, at, lead, long: k }); break; }
            }
            if best.as_ref().is_some_and(|b| b.long >= long * (1.0 - 1e-9)) { break; }
        }
        best
    }
    /// One closed line, all around, with its bridges.
    fn line(&mut self, kind: Kind, me: usize, path: &Ring, own: &Ring, bridges: usize) {
        let (m, outside) = (self.m, kind == Kind::Outer);
        let half = 0.5 * m.kerf;
        let start = self.begin(path, me, own, outside);
        if start.is_none() && !self.job.notes.contains(&Note::OnLine { spot: me }) { self.job.notes.push(Note::OnLine { spot: me }); }
        let (i, t, lead) = start.map_or((0, 0.0, Way::default()), |s| { debug_assert!(s.at.dist(s.lead.end().unwrap_or(s.at)) < 1e-6); (s.i, s.t, s.lead) });
        let way = path.from(i, t);
        let (long, gap) = (way.long(), m.bridge + m.kerf);
        let bridges = if long > 4.0 * bridges as f64 * gap { bridges } else { 0 };
        // in the middle of a straight side if there is one near
        let mut sides = vec![];
        let mut s = 0.0;
        for p in way.pieces() { let l = p.long(); if p.k == 0.0 && l > 2.0 * gap { sides.push((s + 0.5 * l, l)); } s += l; }
        let at: Vec<f64> = (0..bridges).map(|k| {
            let want = long * (k as f64 + 0.5) / bridges as f64;
            sides.iter().filter_map(|(q, l)| { let x = want.clamp(q - 0.5 * l + gap, (q + 0.5 * l - gap).max(q - 0.5 * l + gap)); let d = (x - want).abs(); (d < 0.2 * long / bridges as f64).then_some((x, d)) }).min_by(|a, b| a.1.total_cmp(&b.1)).map_or(want, |x| x.0)
        }).collect();
        let mut runs = vec![];
        let mut from = 0.0;
        for (k, to) in at.iter().map(|x| x - 0.5 * gap).chain([long]).enumerate() {
            let cut = if bridges == 0 { way.clone() } else { way.part(from, to) };
            let along = |p: Option<Piece>, t: f64| p.map(|p| (p.at(t), p.along(t)));
            let lead = if k == 0 { lead.clone() } else { along(cut.pieces().next(), 0.0).and_then(|(p, d)| ways_in(p, d, false, m.lead).map(|w| w.1).find(|w| self.around.clear(w, me, own, outside, half))).unwrap_or_default() };
            // away from the line again before it stops, where thick sheets would get a notch
            let out = if m.process == Process::Laser { Way::default() } else { along(cut.pieces().next_back(), 1.0).and_then(|(p, d)| [0.5, 0.25, 0.1].iter().map(|k| { let r = k * m.lead / (PI / 2.0); Way(vec![(p, (PI / 8.0).tan()), (p + d.perp() * r + d * r, 0.0)]) }).find(|w| self.around.clear(&w.back(), me, own, outside, half))).unwrap_or_default() };
            runs.push(Run { lead, cut, out });
            if let Some(x) = at.get(k) { from = x + 0.5 * gap; }
        }
        self.add(Cut { kind, spot: Some(me), runs, bridges });
    }
}

/// The order in which places are visited with little way between them, from `from`.
fn order(from: Vec2, l: &[Vec2]) -> Vec<usize> {
    let mut left: Vec<usize> = (0..l.len()).collect();
    let (mut out, mut at) = (vec![], from);
    while let Some(k) = (0..left.len()).min_by(|a, b| l[left[*a]].dist(at).total_cmp(&l[left[*b]].dist(at))) { let i = left.swap_remove(k); at = l[i]; out.push(i); }
    // parts of the tour turned round, and single places moved, as long as it gets shorter
    let n = out.len();
    let p = |o: &[usize], i: usize| if i == 0 { from } else { l[o[i - 1]] };
    for _ in 0..30 {
        let mut better = false;
        for i in 0..n { for j in i + 1..n {
            let (a, b, c) = (p(&out, i), l[out[i]], l[out[j]]);
            let after = out.get(j + 1).map(|k| l[*k]);
            if a.dist(c) + after.map_or(0.0, |d| b.dist(d)) < a.dist(b) + after.map_or(0.0, |d| c.dist(d)) - 1e-9 { out[i..=j].reverse(); better = true; }
        } }
        for i in 0..n {
            let k = out[i];
            let mut o = out.clone();
            o.remove(i);
            let gain = p(&out, i).dist(l[k]) + out.get(i + 1).map_or(0.0, |d| l[k].dist(l[*d]) - p(&out, i).dist(l[*d]));
            let cost = |j: usize| p(&o, j).dist(l[k]) + o.get(j).map_or(0.0, |d| l[k].dist(l[*d]) - p(&o, j).dist(l[*d]));
            if let Some(j) = (0..=o.len()).min_by(|a, b| cost(*a).total_cmp(&cost(*b))) && cost(j) < gain - 1e-9 { o.insert(j, k); out = o; better = true; }
        }
        if !better { break; }
    }
    out
}

/// The way over one sheet.
pub fn job(n: &Nest, a: &Ask, sheet: usize, m: &Machine) -> Job {
    let (s, half) = (&n.sheets[sheet], 0.5 * m.kerf);
    let k = &a.stock[s.stock];
    let outer: Vec<Ring> = s.spots.iter().map(|q| a.parts[q.part].outer.put(&q.at).runs(false)).collect();
    let around = Around { parts: outer.iter().map(|r| (r.bounds(), r.clone())).collect(), w: k.w, h: k.h };
    let mut c = Cutter { m, around, head: Vec2::ZERO, job: Job::default() };
    // what is drawn comes first of all, as long as nothing has moved
    let (mut marks, mut starts) = (vec![], vec![]);
    let mut holes: Vec<Vec<Ring>> = vec![];
    for (i, q) in s.spots.iter().enumerate() {
        let p = &a.parts[q.part];
        for w in &p.marks { let w = w.put(&q.at); if let Some(s) = w.start() { starts.push(s); marks.push((i, w)); } }
        holes.push(p.holes.iter().map(|h| h.put(&q.at).runs(true)).collect());
        for (j, h) in holes[i].iter().enumerate() {
            let b = h.bounds();
            let wide = b.size().x.min(b.size().y);
            if h.grown(-half).is_empty() {
                c.job.notes.push(Note::Shut { spot: i, hole: j, wide });
                if m.centre { let (o, d) = (b.mid(), (0.5 * wide).max(1.0)); for v in [Vec2::new(d, 0.0), Vec2::new(0.0, d)] { starts.push(o - v); marks.push((i, Way(vec![(o - v, 0.0), (o + v, 0.0)]))); } }
            } else if wide < m.least { c.job.notes.push(Note::Tiny { spot: i, hole: j, wide }); }
        }
    }
    for i in order(Vec2::ZERO, &starts) {
        let (spot, w) = marks[i].clone();
        let w = if w.end().is_some_and(|e| e.dist(c.head) < c.head.dist(starts[i])) { w.back() } else { w };
        c.add(Cut { kind: Kind::Mark, spot: Some(spot), runs: vec![Run { cut: w, ..Default::default() }], bridges: 0 });
    }
    let top: Vec<usize> = (0..s.spots.len()).filter(|i| s.spots[*i].inside.is_none()).collect();
    let mids: Vec<Vec2> = top.iter().map(|i| c.around.parts[*i].0.mid()).collect();
    for i in order(c.head, &mids) { part(&mut c, n, sheet, top[i], &outer, &holes); }
    if m.trim && s.used + half < k.w - 1.0 {
        let x = s.used + half;
        let (a, b) = (Vec2::new(x, 0.0), Vec2::new(x, k.h));
        let (a, b) = if c.head.dist(a) < c.head.dist(b) { (a, b) } else { (b, a) };
        c.add(Cut { kind: Kind::Trim, spot: None, runs: vec![Run { cut: Way(vec![(a, 0.0), (b, 0.0)]), ..Default::default() }], bridges: 0 });
    }
    c.job
}
/// A part: what lies in its holes, its holes, then the line around it.
fn part(c: &mut Cutter<'_>, n: &Nest, sheet: usize, me: usize, outer: &[Ring], holes: &[Vec<Ring>]) {
    let (s, m) = (&n.sheets[sheet], c.m);
    let half = 0.5 * m.kerf;
    let mids: Vec<Vec2> = holes[me].iter().map(|h| h.bounds().mid()).collect();
    for j in order(c.head, &mids) {
        let guests: Vec<usize> = (0..s.spots.len()).filter(|i| s.spots[*i].inside == Some((me, j))).collect();
        let at: Vec<Vec2> = guests.iter().map(|i| outer[*i].bounds().mid()).collect();
        for g in order(c.head, &at) { part(c, n, sheet, guests[g], outer, holes); }
        let h = &holes[me][j];
        let l = h.grown(-half);
        if !l.is_empty() && missed(h, &l, m.kerf) { c.job.notes.push(Note::Narrow { spot: me }); }
        for p in l { c.line(Kind::Inner, me, &p, h, 0); }
    }
    let ring = &outer[me];
    let size = ring.bounds().size();
    let small = size.x.min(size.y) < 60.0;
    let bridges = match m.bridges { Bridges::None => 0, Bridges::Small if !small => 0, _ => if size.x.max(size.y) < 15.0 { 1 } else { 2 + (ring.long() / 1500.0) as usize } };
    let l = ring.grown(half);
    if missed(ring, &l, m.kerf) && !c.job.notes.contains(&Note::Narrow { spot: me }) { c.job.notes.push(Note::Narrow { spot: me }); }
    if let Some(p) = l.into_iter().max_by(|a, b| a.area().abs().total_cmp(&b.area().abs())) {
        // for a part in a hole not the part around it is in the way, but that hole
        let kept = s.spots[me].inside.map(|(q, h)| (q, std::mem::replace(&mut c.around.parts[q].1, holes[q][h].clone())));
        c.line(Kind::Outer, me, &p, ring, bridges);
        if let Some((q, r)) = kept { c.around.parts[q].1 = r; }
    }
}
/// Whether a stretch of a line stays uncut, as the way of the cutter lies far from it.
fn missed(line: &Ring, ways: &[Ring], kerf: f64) -> bool {
    line.pieces().any(|p| p.long() > 2.0 * kerf && (1..SAMPLE).any(|i| { let q = p.at(i as f64 / SAMPLE as f64); q.dist(p.a).min(q.dist(p.b)) > 0.5 * p.long().min(3.0 * kerf) && ways.iter().map(|w| w.far(q)).fold(f64::INFINITY, f64::min) > 0.75 * kerf }))
}

/// Time and money for all sheets.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bill { pub secs: f64, pub machine: f64, pub sheets: f64, /** What is left of the last sheet, as money: it is part of `sheets`. */ pub rest: f64 }
pub fn bill(n: &Nest, a: &Ask, jobs: &[Job], m: &Machine) -> Bill {
    let secs: f64 = jobs.iter().map(|j| j.secs).sum();
    Bill { secs, machine: secs / 3600.0 * m.hour, sheets: n.price(a), rest: n.rest(a).map_or(0.0, |(i, w, _)| { let k = &a.stock[i]; k.price * w / k.w }) }
}
