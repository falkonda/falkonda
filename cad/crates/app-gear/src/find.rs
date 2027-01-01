//! What two parts are to each other, and the link that ties them like that.
use ecad_say::{Said, say, word};
use crate::cam::{Way, lift};
use crate::teeth::{self, Teeth};
use crate::view::{Body, Round, View};
use app_joint::{Assembly, CompId, Couple, How, Law, Moves, Pair, Unit};
use kern_math::{Vec2, Vec3};

/// What somebody would call it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Sort { Gears, Belt, Rack, Cam, Ratio }

/// The two wheels of a belt or of gears, by the diameters they work with, and the ways of the axes from each other. For drawing them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wheels { pub a: f64, pub b: f64 }

/// One way to tie them.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub sort: Sort,
    pub couple: Couple,
    /// How far the second part goes to fit the first one: its teeth into the gaps, in mm or degrees of its joint.
    pub fit: f64,
    pub wheels: Wheels,
    /// Why, in one sentence.
    pub why: Said,
    /** Something that will not work as it is. */
    pub warn: Option<Said>,
    /// The shapes say so. Without it the numbers are only a beginning.
    pub sure: bool,
}

/// How many values a cam has for one turn.
pub const LIFTS: usize = 720;
/// At how many heights two parts are looked at.
const CUTS: usize = 21;

fn num(v: f64) -> String { let s = format!("{v:.2}"); s.trim_end_matches('0').trim_end_matches('.').to_string() }

/// What a part looks like from its axis, at one height.
struct Look { h: f64, round: Round, teeth: Option<Teeth>, ring: Option<Teeth>, tip: f64, low: f64, bore: f64, bore_hi: f64 }
impl Look {
    fn new(v: &View, part: &[Body], h: f64) -> Option<Self> {
        let round = View::round(&v.cut(part, h))?;
        let teeth = teeth::around(&round.out, false, 5);
        let ring = if round.hollow { teeth::around(&round.inn, true, 5) } else { None };
        let ends = |v: &[f64]| v.iter().filter(|v| v.is_finite()).fold((f64::INFINITY, 0.0f64), |s, v| (s.0.min(*v), s.1.max(*v)));
        let ((low, tip), (bore, bore_hi)) = (ends(&round.out), ends(&round.inn));
        Some(Self { h, round, teeth, ring, tip, low, bore, bore_hi })
    }
    /// It is a circle about its axis, as far as triangles are one.
    fn is_round(&self) -> bool { self.tip - self.low < 0.012 * self.tip }
    /// Where it touches the other one: in the middle of its teeth, or all the way out.
    fn works(&self) -> f64 { self.teeth.map_or(self.tip, |t| (t.root + t.tip) / 2.0) }
    fn works_in(&self) -> f64 { self.ring.map_or(self.bore, |t| (t.root + t.tip) / 2.0) }
}
fn looks(v: &View, part: &[Body], (lo, hi): (f64, f64)) -> Vec<Look> { (0..CUTS).filter_map(|i| Look::new(v, part, lo + (hi - lo) * (i as f64 + 0.47) / CUTS as f64)).collect() }

/// How two wheels stand to each other.
struct Two { a: f64, b: f64, teeth: Option<(f64, f64)>, /** 1: the second is a ring around the first, -1: the other way round. */ ring: i8, /** How far they are apart, less than nothing if they reach into each other. */ gap: f64, /** Where the teeth stand, for the same height. */ at: Option<(f64, f64)>, tips: (f64, f64), round: bool }

/// Everything two parts can be to each other, the most likely first. An error says what is missing.
pub fn offers(asm: &Assembly, a: CompId, b: CompId, sa: &[Body], sb: &[Body]) -> Result<Vec<Offer>, Said> {
    let name = |c: CompId| asm.component(c).map_or_else(|| say!("The ground"), |c| say!("“{}”", c.name));
    if a == b { return Err(say!("That is the same part. Point at the one it drives.")); }
    if asm.is_one(a, b) { return Err(say!("{} and {} move as one piece, so neither can drive the other.", name(a), name(b))); }
    // a roller goes round on its own pin: what it leans on moves what carries it
    let carried = |c: CompId| asm.axles(c).into_iter().map(|x| x.0).filter(|k| *k != CompId::GROUND && !asm.is_one(*k, a) && !asm.is_one(*k, b)).collect::<Vec<_>>();
    let mut all = vec![];
    for p in asm.pairs(a, b) { all.push((p, false)); }
    if all.is_empty() { for p in asm.pairs(b, a) { all.push((Pair { a: p.b, b: p.a }, false)); } all.retain(|p| p.0.b.terms.len() == 1); }
    for k in carried(b) { for p in asm.pairs(a, k) { all.push((p, true)); } }
    if all.is_empty() {
        let still = |c: CompId| asm.joints_of(c).next().is_none();
        return Err(match (still(a), still(b)) {
            (true, true) => say!("{} and {} are not held by any joint yet. Give each of them its axle first: press J, then click its hole and the axle.", name(a), name(b)),
            (true, _) => say!("{} is not held by any joint yet. Give it its axle first: press J, then click its hole and the axle.", name(a)),
            (_, true) => say!("{} is not held by any joint yet. Give it its axle first: press J, then click its hole and the axle.", name(b)),
            _ => say!("{} and {} do not turn or slide on something that carries both. Each needs a Revolute or a Slider joint, and those have to meet at one part.", name(a), name(b)),
        });
    }
    let mut out: Vec<Offer> = vec![];
    for (p, roller) in &all {
        let turns = |m: &Moves| m.unit == Unit::Degrees;
        let mut add = |o: Offer| if !out.iter().any(|q| q.sort == o.sort && (q.sure || !o.sure)) { out.retain(|q| q.sort != o.sort); out.push(o); };
        if !roller {
            match (turns(&p.a), turns(&p.b)) {
                (true, true) => for o in wheels(p, sa, sb) { add(o); },
                (true, false) => if let Some(o) = rack(p, sa, sb) { add(o); },
                (false, true) if p.a.terms.len() == 1 => if let Some(o) = rack(&Pair { a: p.b.clone(), b: p.a.clone() }, sb, sa) { add(o); },
                _ => {}
            }
            add(plain(p));
        }
        // the cam is the one that was pointed at first, unless only the other one can be one
        if let Some(o) = cam(asm, p, sa, sb) { add(o); }
        if !roller && p.a.terms.len() == 1 && let Some(o) = cam(asm, &Pair { a: p.b.clone(), b: p.a.clone() }, sb, sa) { add(o); }
    }
    if out.is_empty() { return Err(say!("{} and {} pass each other without touching.", name(a), name(b))); }
    out.sort_by_key(|o| (!o.sure, o.sort));
    Ok(out)
}

/// The number of the second one for one of the first, as each is seen from what carries them. `sense`: both go the same way about, or along, their axes.
fn tie(p: &Pair, ratio: f64) -> Couple {
    let to = p.b.terms[0];
    let mut c = Couple::new(p.a.terms[0].0, to.0, ratio * p.a.terms[0].1 * to.1);
    for (v, s) in &p.a.terms[1..] { c = c.with(*v, ratio * s * to.1); }
    c
}
fn plain(p: &Pair) -> Offer {
    let same = p.a.axis.dot(p.b.axis) >= 0.0 || p.a.unit != p.b.unit;
    Offer { sort: Sort::Ratio, couple: tie(p, if same { 1.0 } else { -1.0 }), fit: 0.0, wheels: Wheels::default(), why: say!("Any two numbers can be tied by a ratio."), sure: false, warn: None }
}

/// Two that turn: gears, or wheels on a belt.
fn wheels(p: &Pair, sa: &[Body], sb: &[Body]) -> Vec<Offer> {
    let (za, zb) = (p.a.axis, p.b.axis);
    if za.cross(zb).norm() > 1e-4 { return crossed(p, sa, sb).into_iter().collect(); }
    let same = za.dot(zb).signum();
    let between = p.b.at - p.a.at;
    let between = between - za * between.dot(za);
    let far = between.norm();
    let Some(va) = View::new(p.a.at, za, between) else { return vec![] };
    // both are seen along the first axis, so that heights and angles mean the same
    let Some(vb) = View::new(p.b.at - za * (p.b.at - p.a.at).dot(za), za, -between) else { return vec![] };
    let (Some(ra), Some(rb)) = (va.span(sa), vb.span(sb)) else { return vec![] };
    let both = (ra.0.max(rb.0), ra.1.min(rb.1));
    let level = both.1 - both.0 > 1e-6;
    let (la, lb) = if level { (looks(&va, sa, both), looks(&vb, sb, both)) } else { (looks(&va, sa, ra), looks(&vb, sb, rb)) };
    let two = |x: &Look, y: &Look| {
        // outside, or one inside of the other
        let ways = [(0i8, x.works() + y.works() - far, x.tip + y.tip - far, x.teeth.zip(y.teeth)), (1, x.works() + far - y.works_in(), x.tip + far - y.bore, x.teeth.zip(y.ring)), (-1, y.works() + far - x.works_in(), y.tip + far - x.bore, x.ring.zip(y.teeth))];
        let k = ways.into_iter().filter(|w| w.1.is_finite() && match w.0 { 1 => y.round.hollow && y.bore > far, -1 => x.round.hollow && x.bore > far, _ => true }).min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
        let (ring, _, over, t) = k.unwrap_or(ways[0]);
        let (a, b) = match ring { 1 => (x.works(), y.works_in()), -1 => (x.works_in(), y.works()), _ => (x.works(), y.works()) };
        Two { a, b, teeth: t.map(|t| (t.0.n, t.1.n)), ring, gap: -over, at: t.map(|t| (t.0.at, t.1.at)), tips: match ring { 1 => (x.tip, y.bore_hi), -1 => (x.bore_hi, y.tip), _ => (x.tip, y.tip) }, round: (x.teeth.is_some() || x.is_round()) && (y.teeth.is_some() || y.is_round()) }
    };
    // at every height they share, or the best of each if they share none
    let mut list: Vec<Two> = if level { la.iter().filter_map(|x| Some(two(x, lb.iter().find(|y| (y.h - x.h).abs() < 1e-9)?))).collect() } else { vec![] };
    let best = |l: &[Look]| l.iter().enumerate().min_by_key(|(i, x)| (x.teeth.is_none(), (x.tip * 1e3) as i64, *i)).map(|x| x.0);
    if list.is_empty() && let (Some(i), Some(j)) = (best(&la), best(&lb)) { list.push(two(&la[i], &lb[j])); }
    // the one that fits best: teeth in teeth, as near as can be to just touching
    let off = |t: &Two| if t.ring == 0 { (t.a + t.b - far).abs() } else { ((t.a - t.b).abs() - far).abs() } + if t.teeth.is_some() { 0.0 } else { 0.05 * (t.a + t.b) };
    let Some(t) = list.iter().min_by(|a, b| off(a).total_cmp(&off(b))) else { return vec![] };
    let touch = level && t.gap < 0.02 * t.a.min(t.b);
    let inside = t.ring != 0;
    // wheels far apart may have teeth on one side only, then the diameters are what both have
    let (na, nb, by) = match t.teeth { Some((a, b)) => (a, b, true), None => (even_mm(2.0 * t.tips.0), even_mm(2.0 * t.tips.1), false) };
    if !(na > 0.0 && nb > 0.0 && na.is_finite() && nb.is_finite()) { return vec![]; }
    let mut out = vec![];
    // gears
    let sense = if inside { same } else { -same };
    let mut c = tie(p, sense * na / nb).how(How::Gears { a: na, b: nb, teeth: by, inside });
    if by { c.name = word!("Gears").into(); }
    // the middle of a tooth of one has to stand in a gap of the other, where they touch
    let mut fit = 0.0;
    if touch && let Some((ta, tb)) = t.at {
        // along the way both go there, in teeth. A ring touches on the same side from both axes
        let (da, db) = if t.ring == 1 { (180.0, 0.0) } else if t.ring == -1 { (0.0, 180.0) } else { (0.0, 0.0) };
        let (pa, mut pb) = ((ta - da) * na / 360.0, (tb - db) * nb / 360.0);
        if !inside { pb = -pb; }
        let miss = pa - pb - 0.5;
        let go = (miss - miss.round()) * 360.0 / nb * if inside { 1.0 } else { -1.0 };
        fit = go * same * p.b.terms[0].1;
    }
    let ratio = nb / na;
    let slow = if (ratio - 1.0).abs() < 1e-9 { say!("both turn equally fast") } else if ratio > 1.0 { say!("the second turns {} times slower", num(ratio)) } else { say!("the second turns {} times faster", num(1.0 / ratio)) };
    let mut warn = None;
    let why = match (by, inside) { (true, false) => say!("{} and {} teeth: {slow}, the other way round.", num(na), num(nb)), (true, true) => say!("{} and {} teeth, one inside of the other: {slow}, the same way round.", num(na), num(nb)), _ => say!("Two wheels of {} and {} mm that touch: {slow}.", num(na), num(nb)) };
    if by && touch {
        // the pitch of both, from the middle of their teeth
        let (ma, mb) = (t.a / na, t.b / nb);
        if (ma / mb - 1.0).abs() > 0.2 { warn = Some(say!("Their teeth are not of one size, so they cannot run in each other.")); }
    }
    out.push(Offer { sort: Sort::Gears, couple: c, fit, wheels: Wheels { a: 2.0 * t.a, b: 2.0 * t.b }, why, sure: touch && (by || t.round && t.gap > -0.3 * t.a.min(t.b)), warn });
    // a belt
    if !inside {
        let mut c = tie(p, same * na / nb).how(How::Belt { a: na, b: nb, teeth: by, crossed: false });
        c.name = if by { word!("Belt or chain").into() } else { word!("Belt").into() };
        let apart = far > t.tips.0 + t.tips.1;
        out.push(Offer { sort: Sort::Belt, couple: c, fit: 0.0, wheels: Wheels { a: 2.0 * t.tips.0, b: 2.0 * t.tips.1 }, why: if by { say!("Wheels of {} and {} teeth that stand apart: {slow}, the same way round.", num(na), num(nb)) } else { say!("Wheels of {} and {} mm that stand apart: {slow}, the same way round.", num(na), num(nb)) }, sure: apart && t.round, warn: (level && apart && t.gap < 0.15 * t.a.min(t.b)).then(|| say!("They stand only {} mm apart. If they are gears, move them together and choose Gears.", num(t.gap))) });
    }
    out
}

/// Teeth of a wheel at whatever height most cuts agree on.
fn count(v: &View, part: &[Body]) -> Option<Look> {
    let all = looks(v, part, v.span(part)?);
    let n = |l: &Look| l.teeth.map(|t| t.n as i64);
    let most = all.iter().filter_map(n).max_by_key(|k| (all.iter().filter(|l| n(l) == Some(*k)).count(), *k))?;
    all.into_iter().filter(|l| n(l) == Some(most)).max_by(|a, b| a.tip.total_cmp(&b.tip))
}
/// How a thread or an askew tooth winds: how many run side by side, and how many degrees they turn with each mm along the axis.
fn winding(v: &View, part: &[Body]) -> Option<(f64, f64, f64)> {
    let (lo, hi) = v.span(part)?;
    let mut found: Vec<(f64, f64, f64, f64, f64)> = vec![];
    for i in 0..CUTS {
        let h = lo + (hi - lo) * (i as f64 + 0.47) / CUTS as f64;
        let see = |h: f64| { let r = View::round(&v.cut(part, h))?; let t = teeth::around(&r.out, false, 1)?; (t.tip - t.root > 0.03 * t.tip).then_some(t) };
        let Some(a) = see(h) else { continue };
        let d = 0.02 * a.tip;
        let Some(b) = see(h + d).filter(|b| b.n == a.n) else { continue };
        let step = 360.0 / a.n;
        let turn = (b.at - a.at) - step * ((b.at - a.at) / step).round();
        found.push((a.n, turn / d, a.tip, h, a.at));
    }
    // most of them say the same
    let n = found.iter().map(|f| f.0 as i64).max_by_key(|n| found.iter().filter(|f| f.0 as i64 == *n).count())?;
    found.retain(|f| f.0 as i64 == n);
    if found.len() * 3 < CUTS { return None; }
    found.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (_, mut k, r, ..) = found[found.len() / 2];
    // measured over more and more turns, each time known well enough to count those in between
    found.sort_by(|a, b| a.3.total_cmp(&b.3));
    let (first, step) = (found[0], 360.0 / n as f64);
    for f in &found[1..] { let (d, turn) = (f.3 - first.3, f.4 - first.4); let off = turn - k * d; let off = off - step * (off / step).round(); if off.abs() < 0.2 * step { k += off / d; } }
    Some((n as f64, k, r))
}

/// Axes that are not parallel: a worm and its wheel, askew teeth, or cones.
fn crossed(p: &Pair, sa: &[Body], sb: &[Body]) -> Option<Offer> {
    let (za, zb) = (p.a.axis, p.b.axis);
    let n = za.cross(zb);
    let q = p.b.at - p.a.at;
    // the nearest places of the two axes
    let k = n.norm2();
    let (ca, cb) = (p.a.at + za * (q.cross(zb).dot(n) / k), p.b.at + zb * (q.cross(za).dot(n) / k));
    let (va, vb) = (View::new(ca, za, n)?, View::new(cb, zb, n)?);
    let (sizes, axes) = ((va.span(sa)?, vb.span(sb)?), ca.dist(cb));
    let mid = |s: (f64, f64)| (s.0 + s.1) / 2.0;
    let made = |na: f64, nb: f64, sense: f64, why: Said, sure: bool, w: Wheels| { let mut c = tie(p, sense * na / nb).how(How::Gears { a: na, b: nb, teeth: true, inside: false }); c.name = word!("Gears").into(); Offer { sort: Sort::Gears, couple: c, fit: 0.0, wheels: w, why, sure, warn: None } };
    let (ta, tb) = (count(&va, sa), count(&vb, sb));
    let big = |l: &Option<Look>| l.as_ref().map_or(0.0, |l| 2.0 * l.tip);
    let wheels = Wheels { a: big(&ta), b: big(&tb) };
    if axes < 0.02 * (wheels.a.max(wheels.b)).max(1.0) {
        // cones: they touch between the two axes, on the sides on which the wheels sit
        let (Some(x), Some(y)) = (ta?.teeth, tb?.teeth) else { return None };
        let at = za * mid(sizes.0) + zb * mid(sizes.1);
        let sense = za.cross(at).dot(zb.cross(at)).signum();
        return Some(made(x.n, y.n, sense, say!("{} and {} teeth on axes that meet: bevel gears.", num(x.n), num(y.n)), true, wheels));
    }
    // the one that winds pushes the other along its own axis
    let (wa, wb) = (winding(&va, sa), winding(&vb, sb));
    let steep = |w: &Option<(f64, f64, f64)>| w.map_or(0.0, |w| (w.1.abs() * w.2).max(1e-9) / w.0.powi(2));
    let first = steep(&wa) >= steep(&wb);
    let (w, wheel, away) = if first { (wa?, tb?.teeth?, ca - cb) } else { (wb?, ta?.teeth?, cb - ca) };
    if w.1.abs() < 1e-6 { return None; }
    let (zw, zo) = if first { (za, zb) } else { (zb, za) };
    // turned ahead by one degree its thread stands where it stood 1/k further down
    let push = -w.1.signum() * zw.dot(zo.cross(away));
    let (na, nb) = if first { (w.0, wheel.n) } else { (wheel.n, w.0) };
    let why = if w.0 == 1.0 { say!("A worm with one thread and a wheel of {} teeth: {} turns for one.", num(wheel.n), num(wheel.n)) } else if w.0 < 6.0 { say!("A worm with {} threads and a wheel of {} teeth: {} turns for one.", num(w.0), num(wheel.n), num(wheel.n / w.0)) } else { say!("{} and {} teeth on crossed axes.", num(na), num(nb)) };
    Some(made(na, nb, push.signum(), why, push.abs() > 1e-9, wheels))
}

/// One that turns and one that slides.
fn rack(p: &Pair, sa: &[Body], sb: &[Body]) -> Option<Offer> {
    let (z, go) = (p.a.axis, p.b.axis);
    let made = |turn: f64, sense: f64, why: Said, sure: bool, name: &str, fit: f64, w: Wheels| { let mut c = tie(p, sense * turn / 360.0).how(How::Rack { turn }); c.name = name.into(); Offer { sort: Sort::Rack, couple: c, fit, wheels: w, why, sure, warn: None } };
    if z.cross(go).norm() < 1e-3 {
        // a spindle and a nut that is kept from turning
        let v = View::new(p.a.at, z, Vec3::X)?;
        let w = winding(&v, sa).or_else(|| winding(&v, sb));
        return Some(match w.filter(|w| w.1.abs() > 1e-6) {
            // the thread turns by k degrees for each mm, so the nut goes 360/k for a turn, against it
            Some((_, k, _)) => made(360.0 / k.abs(), -k.signum() * z.dot(go).signum(), say!("A thread that goes {} mm with each turn.", num(360.0 / k.abs())), true, word!("Lead screw"), 0.0, Wheels::default()),
            None => made(1.0, z.dot(go).signum(), say!("It slides along the axis of the other one, like a nut on a thread. Say how far it goes with each turn."), false, word!("Lead screw"), 0.0, Wheels::default()),
        });
    }
    // across the axis, in the plane of the wheel
    let along = (go - z * go.dot(z)).normalized()?;
    let side = z.cross(along);
    let v = View::new(p.a.at, z, along)?;
    let (ra, rb) = (v.span(sa)?, v.span(sb)?);
    let both = (ra.0.max(rb.0), ra.1.min(rb.1));
    if both.1 - both.0 < 1e-6 { return None; }
    let mut best: Option<(f64, Offer)> = None;
    for i in 0..CUTS {
        let h = both.0 + (both.1 - both.0) * (i as f64 + 0.47) / CUTS as f64;
        let Some(w) = Look::new(&v, sa, h) else { continue };
        let lines = v.cut(sb, h);
        let pts = || lines.iter().flat_map(|l| l.pts.iter());
        let mid = pts().map(|p| p.y).fold((f64::INFINITY, f64::NEG_INFINITY), |s, y| (s.0.min(y), s.1.max(y)));
        if !(mid.0 < mid.1) { continue; }
        // on which side of the wheel it lies
        let s = if mid.0 + mid.1 >= 0.0 { 1.0 } else { -1.0 };
        let (lo, hi) = pts().fold((f64::INFINITY, f64::NEG_INFINITY), |s, p| (s.0.min(p.x), s.1.max(p.x)));
        const N: usize = 16384;
        let step = (hi - lo) / N as f64;
        // how near it comes to the wheel, all along: larger is nearer
        let mut near = vec![f64::NEG_INFINITY; N];
        for l in &lines { for i in 0..l.pts.len() {
            let (a, b) = (l.pts[i], l.pts[(i + 1) % l.pts.len()]);
            let (a, b) = if a.x <= b.x { (a, b) } else { (b, a) };
            let mut k = ((a.x - lo) / step - 0.5).ceil().max(0.0) as usize;
            while k < N { let x = lo + (k as f64 + 0.5) * step; if x > b.x { break; } let y = if b.x - a.x < 1e-12 { a.y } else { a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x) }; near[k] = near[k].max(-s * y); k += 1; }
        } }
        let row = teeth::along(&near, step);
        // the wheel goes by at this side with its rim
        let sense = z.cross(side * s).dot(go).signum();
        let level = row.map_or_else(|| -near.iter().copied().fold(f64::NEG_INFINITY, f64::max), |r| -(r.root + r.tip) / 2.0);
        let off = (level - w.works()).abs();
        let sure_near = off < 0.35 * w.tip;
        let (o, bad) = match (w.teeth, row) {
            (Some(t), Some(r)) => {
                let turn = t.n * r.pitch;
                // seen where they touch, in teeth: the wheel by its angle, the rack by its way
                let rim = 90.0 * s;
                let dir = z.cross(side * s).dot(along).signum();
                let (pa, pb) = ((t.at - rim) * t.n / 360.0 * dir, (lo + r.at + 0.5 * step) / r.pitch);
                let miss = pa - pb - 0.5;
                let fit = (miss - miss.round()) * r.pitch / go.dot(along) * p.b.terms[0].1;
                let fits = (std::f64::consts::TAU * w.works() / t.n / r.pitch - 1.0).abs() < 0.2;
                (Offer { warn: (!fits).then(|| say!("Their teeth are not of one size, so they cannot run in each other.")), ..made(turn, sense, say!("{} teeth on a rack with {} mm from tooth to tooth: {} mm for each turn.", num(t.n), num(r.pitch), num(turn)), sure_near, word!("Rack and pinion"), if sure_near { fit } else { 0.0 }, Wheels { a: 2.0 * w.works(), b: 0.0 }) }, 0.0)
            }
            _ => {
                let turn = std::f64::consts::TAU * w.works();
                (made(turn, sense, say!("A wheel of {} mm that rolls along: {} mm for each turn.", num(2.0 * w.works()), num(turn)), sure_near && (w.teeth.is_some() || row.is_some() || w.is_round() && off < 0.02 * w.tip), word!("Rack and pinion"), 0.0, Wheels { a: 2.0 * w.works(), b: 0.0 }), 1.0)
            }
        };
        let bad = bad * w.tip + off;
        if best.as_ref().is_none_or(|b| bad < b.0) { best = Some((bad, o)); }
    }
    best.map(|b| b.1)
}

/// A line that is a circle about the axis, or that does not go around it.
fn even(l: &crate::view::Line) -> bool { let (lo, hi) = l.pts.iter().fold((f64::INFINITY, 0.0f64), |s, p| (s.0.min(p.norm()), s.1.max(p.norm()))); hi - lo < 0.002 * hi || !crate::cam::around(l, Vec2::ZERO) }

/// A diameter as it was meant: a curve that is drawn as short lines is a hair smaller.
fn even_mm(d: f64) -> f64 { let r = (d * 1e3).round() / 1e3; if (d - r).abs() < 1e-5 * d { r } else { d } }

/// A cam, and what it lifts or swings.
fn cam(asm: &Assembly, p: &Pair, sa: &[Body], sb: &[Body]) -> Option<Offer> {
    if p.a.unit != Unit::Degrees || p.a.terms.len() != 1 { return None; }
    let swing = p.b.unit == Unit::Degrees;
    let z = p.a.axis;
    if swing && z.cross(p.b.axis).norm() > 1e-4 || !swing && z.dot(p.b.axis).abs() > 1e-3 { return None; }
    let v = View::new(p.a.at, z, Vec3::X)?;
    let (ra, rb) = (v.span(sa)?, v.span(sb)?);
    let both = (ra.0.max(rb.0), ra.1.min(rb.1));
    if both.1 - both.0 < 1e-6 { return None; }
    let way = if swing { Way::Around(v.flat(p.b.at)) } else { Way::Along(Vec2::new(p.b.axis.dot(v.x), p.b.axis.dot(v.y))) };
    let mut most: Option<Vec<Option<f64>>> = None;
    let (mut up, mut reach) = (None, 0.0f64);
    for i in 0..5 {
        let h = both.0 + (both.1 - both.0) * (i as f64 + 0.47) / 5.0;
        let (c, f) = (v.cut(sa, h), v.cut(sb, h));
        if c.is_empty() || f.is_empty() { continue; }
        // what is round about the axis or has teeth is no cam, whatever it touches
        let Some(l) = Look::new(&v, sa, h) else { continue };
        if l.teeth.is_some() || c.iter().all(even) { continue; }
        reach = reach.max(l.tip);
        // on which side of the cam the follower is
        let side = *up.get_or_insert_with(|| {
            let l = f.iter().max_by(|a, b| a.area.total_cmp(&b.area))?;
            let m = l.pts.iter().fold(Vec2::ZERO, |m, p| m + *p) * (1.0 / l.pts.len() as f64);
            Some(match way { Way::Along(d) => d.dot(m) >= 0.0, Way::Around(o) => (-o).cross(m - o) >= 0.0 })
        });
        let Some(l) = lift(&c, &f, way, side?, LIFTS) else { continue };
        let s = if side? { 1.0 } else { -1.0 };
        most = Some(match most { None => l, Some(m) => m.into_iter().zip(l).map(|(a, b)| match (a, b) { (Some(a), Some(b)) => Some(if s * b > s * a { b } else { a }), (a, b) => a.or(b) }).collect() });
    }
    let l: Vec<f64> = most?.into_iter().collect::<Option<_>>()?;
    // from how both stand now to the numbers of their joints
    let (from, to) = (p.a.terms[0], p.b.terms[0]);
    let now = |v: app_joint::Val| asm.joint(v.joint).and_then(|j| j.values().get(v.k as usize)).map(|v| v.now);
    let (at, stands) = (now(from.0)?, now(to.0)?);
    let sense = to.1 * if swing { z.dot(p.b.axis).signum() } else { 1.0 };
    // the law begins at 0 of the joint, and goes backwards where the joint does
    let go = Law::new(l)?;
    let values: Vec<f64> = (0..LIFTS).map(|i| stands + sense * go.look(from.1 * (360.0 * i as f64 / LIFTS as f64 - at)).0).collect();
    let (lo, hi) = values.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |s, v| (s.0.min(*v), s.1.max(*v)));
    let mut c = Couple::cam(from.0, to.0, Law::new(values)?);
    c.name = word!("Cam").into();
    let way = num(hi - lo);
    // a wheel in the middle of its axle lifts nothing
    let real = hi - lo > if swing { 0.05 } else { 0.002 * reach.max(0.5) };
    Some(Offer { sort: Sort::Cam, couple: c, fit: 0.0, wheels: Wheels::default(), why: if swing { say!("A cam that swings the other one by {way}° with each turn.") } else { say!("A cam that lifts the other one by {way} mm with each turn.") }, sure: real, warn: None })
}
