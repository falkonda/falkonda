//! What is asked of a shaft, a bearing, a bolted joint or a spring, and the answer in words: what is proposed, how well it holds, and by which
//! formula. The sums are those of `app-bear`, here they only get their names. Nothing here knows of the window.
use ecad_say::{Said, say, word};
use crate::kit::{Mood, fmt, grams, wide};
use app_bear::{bearing, bolt, fit, notch::Notch, shaft, spring, stuff};
use app_doc::machine::{AskBearing, AskBolt, AskShaft, AskSpring, Asks, Bar, Coil, Groove, Rolls, Seat, Sits, Slot, Stage, Winds, Wound};
use app_doc::{Num, norms::Norm};

/// What stands in the assembly for it.
#[derive(Clone, Debug, PartialEq)]
pub enum Thing { Bar(Bar, f64), Coil(Coil, Wound), Norm(Norm, f64), None }
/// One line of the answer: what was looked at, what came out, and whether that is enough; why in words; formula and where it is from.
#[derive(Clone, Debug)]
pub struct Row { pub name: Said, pub value: Said, pub mood: Mood, pub why: Said, pub how: &'static str }
/// Something that would do as well.
#[derive(Clone, Debug)]
pub struct Pick { pub name: Said, pub why: Said, pub thing: Thing, pub on: bool }
/// A place on the shaft for its picture: how far along, how much bends there, how far it sags, both as shares of the most.
#[derive(Clone, Debug, Default)]
pub struct Drawn { pub long: f64, pub thick: f64, pub stages: Vec<(f64, f64)>, pub bends: Vec<(f64, f64)>, pub weak: Option<f64>, pub holds: Vec<f64>, pub loads: Vec<f64> }
#[derive(Clone, Debug, Default)]
pub struct Told {
    /// What it is now, in short, and all of its numbers that somebody would order it by.
    pub is: Said,
    pub thing: Option<Thing>,
    pub rows: Vec<Row>,
    pub picks: Vec<Pick>,
    /// Nothing holds: why, and what would help.
    pub none: Option<Said>,
    pub drawn: Option<Drawn>,
    /// What each bearing of a shaft has to take: where, how wide, across, along, and the width of the shaft there.
    pub carries: Vec<[f64; 5]>,
}
impl Told {
    /// Whether it does what was asked. None when nothing could be said.
    pub fn holds(&self) -> Option<bool> { if self.none.is_some() { Some(false) } else if self.rows.is_empty() { None } else { Some(!self.rows.iter().any(|r| r.mood == Mood::Bad)) } }
    /// The worst thing about it, in a few words.
    pub fn worst(&self) -> Option<Said> { self.none.clone().or_else(|| self.rows.iter().find(|r| r.mood == Mood::Bad).map(|r| say!("{}: {}", r.name.clone(), r.value.clone()))) }
    fn put(&mut self, name: impl Into<Said>, value: impl Into<Said>, mood: Mood, why: impl Into<Said>, how: &'static str) { self.rows.push(Row { name: name.into(), value: value.into(), mood, why: why.into(), how }); }
    /// A factor that has to reach something.
    fn safe(&mut self, name: impl Into<Said>, is: f64, least: f64, why: impl Into<Said>, how: &'static str) {
        let v = if is > 99.0 { say!("far enough") } else { say!("{}, needs {}", fmt(is, 2), fmt(least, 2)) };
        self.put(name, v, if is >= least - 1e-9 { Mood::Good } else { Mood::Bad }, why, how);
    }
}
/// Three digits that say something.
pub fn three(v: f64) -> String { let a = v.abs(); if a >= 1000.0 { wide((v / 10.0).round() * 10.0) } else { fmt(v, if a >= 100.0 { 0 } else if a >= 10.0 { 1 } else if a >= 1.0 { 2 } else { 3 }) } }
fn newton(v: f64) -> Said { Said::measure(if v.abs() >= 10_000.0 { format!("{} kN", three(v / 1000.0)) } else { format!("{} N", three(v)) }) }
fn hours(v: f64) -> Said { if !v.is_finite() || v > 1e7 { say!("no end") } else { Said::measure(format!("{} h", three(v))) } }
/// Hours as people think of them.
fn years(h: f64) -> Said { let d = h / 24.0; if !h.is_finite() { Said::default() } else if d < 60.0 { say!("{} days without a stop", fmt(d, 0)) } else if d < 730.0 { say!("{} months without a stop", fmt(d / 30.4, 0)) } else { say!("{} years without a stop", fmt(d / 365.25, 0)) } }

/// The answer to what was asked. With `None` something is proposed.
pub fn answer(a: &Asks, is: &Thing) -> Told { match a { Asks::Shaft(q) => of_shaft(q, is), Asks::Bearing(q) => of_bearing(q, is), Asks::Bolt(q) => of_bolt(q, is), Asks::Spring(q) => of_spring(q, is) } }

// ---- shafts ----
fn usage(q: &AskShaft) -> shaft::Use { shaft::Use { turns: q.turns, swings: q.swings, shock: q.shock, peak: q.peak * q.shock, rough: q.rough, shears: true } }
/// Where the shaft begins: at the left end of what sits there first.
pub fn begins(seats: &[Seat]) -> f64 { seats.iter().map(|s| s.at - s.wide / 2.0).fold(f64::INFINITY, f64::min) }
/// The seats from left to right. Twist that goes in has to come out again: where nobody said where, it leaves at the end, or at the last key.
/// Says at which seat that was done.
pub fn seats(q: &AskShaft) -> (Vec<Seat>, Option<(usize, f64)>) {
    let mut l = q.seats.clone();
    l.sort_by(|a, b| a.at.total_cmp(&b.at));
    let sum: f64 = l.iter().map(|s| s.twist).sum();
    if sum.abs() < 1e-6 { return (l, None); }
    let free = |s: &Seat| s.twist == 0.0 && s.sits != Sits::Bearing;
    let i = l.iter().rposition(|s| free(s) && s.sits == Sits::End).or_else(|| l.iter().rposition(free));
    if let Some(i) = i { l[i].twist = -sum; }
    (l, i.map(|i| (i, sum)))
}
fn acts(s: &Seat) -> shaft::Load {
    let (sin, cos) = s.toward.to_radians().sin_cos();
    shaft::Load { at: s.at, across: [s.across * cos, s.across * sin], along: s.along, twist: s.twist * 1000.0, bend: [0.0; 2], mass: s.mass }
}
fn to_bear(l: &[Seat]) -> Vec<shaft::Seat> { l.iter().map(|s| shaft::Seat { sits: s.sits.to(), at: s.at, wide: s.wide, load: acts(s), tilt: match s.sits { Sits::Bearing => 0.0012, Sits::Keyed | Sits::Pressed => 0.0005, Sits::End => 0.0 }, d: s.d, fixed: s.fixed }).collect() }
/// The key for a place, as long as what sits there lets it: how long, wide, high, how deep in the shaft.
fn key_at(d: f64, wide: f64) -> Option<[f64; 4]> { let k = fit::key_for(d)?; let l = fit::KEYS_LONG.iter().rfind(|l| **l <= wide - 2.0 && **l >= 2.0 * k[2]).copied().unwrap_or_else(|| (wide - 1.0).max(k[2] * 1.2)); Some([l, k[2], k[3], k[4]]) }
/// The ring that keeps a bearing from sliding off, for a shaft that thick: how wide and deep its groove is (DIN 471).
fn ring_at(d: f64) -> Option<(f64, f64)> { const R: &[(f64, f64, f64)] = &[(3.0, 0.5, 0.1), (4.0, 0.5, 0.1), (5.0, 0.7, 0.1), (6.0, 0.8, 0.15), (7.0, 0.9, 0.15), (8.0, 0.9, 0.2), (9.0, 1.1, 0.2), (10.0, 1.1, 0.2), (12.0, 1.1, 0.25), (15.0, 1.1, 0.35), (17.0, 1.1, 0.4), (20.0, 1.3, 0.5), (25.0, 1.3, 0.55), (30.0, 1.6, 0.7), (35.0, 1.6, 0.75), (40.0, 1.85, 1.0), (45.0, 1.85, 1.0), (50.0, 2.15, 1.5)]; R.iter().find(|r| (r.0 - d).abs() < 1e-6).map(|r| (r.1, r.2)) }
/// The shaft as a part: with grooves for its keys.
pub fn bar_of(s: &shaft::Shaft, seats: &[Seat], bore: f64) -> Bar {
    let start = begins(seats);
    let slots = seats.iter().filter(|q| matches!(q.sits, Sits::Keyed | Sits::End)).filter_map(|q| { let x = q.at - start; let p = s.piece(x, false); let [l, w, _, t] = key_at(p.d, q.wide)?; Some(Slot { at: x, long: l, wide: w, deep: t, turn: 0.0 }) }).collect();
    let thin = s.pieces.iter().map(|p| p.d).fold(f64::INFINITY, f64::min);
    Bar { stages: s.pieces.iter().map(|p| Stage { long: p.long, d: p.d, round: p.round }).collect(), slots, bore: Num::from(bore), bevel: (thin * 0.05).clamp(0.2, 2.0), ..Bar::default() }
}
/// A shaft as it is, with what acts on it.
fn shaft_of(b: &Bar, bore: f64, l: &[Seat]) -> shaft::Shaft {
    let start = begins(l);
    let x = |s: &Seat| s.at - start;
    let mut marks: Vec<shaft::Mark> = b.slots.iter().map(|s| shaft::Mark { at: s.at, notch: Notch::Key { two: b.slots.iter().filter(|q| (q.at - s.at).abs() < 1.0).count() > 1 } }).collect();
    marks.extend(b.grooves.iter().map(|g: &Groove| shaft::Mark { at: g.at + g.wide / 2.0, notch: Notch::Ring { deep: g.deep, wide: g.wide, r: 0.1 } }));
    marks.extend(l.iter().filter(|s| matches!(s.sits, Sits::Bearing | Sits::Pressed)).map(|s| shaft::Mark { at: x(s), notch: Notch::Press }));
    shaft::Shaft {
        pieces: b.stages.iter().map(|s| shaft::Piece { long: s.long, d: s.d, bore, round: s.round }).collect(), marks,
        loads: l.iter().map(|s| shaft::Load { at: x(s), ..acts(s) }).filter(|q| q.across != [0.0; 2] || q.along != 0.0 || q.twist != 0.0 || q.mass > 0.0).collect(),
        supports: l.iter().filter(|s| s.sits == Sits::Bearing).map(|s| shaft::Support { at: x(s), along: s.fixed }).collect(),
    }
}
const SHAFT: &str = "1/S = √((σ_b/σ_bWK)² + (τ_t/τ_tWK)²), DIN 743:2012";
const STILL: &str = "1/S = √((σ_b/σ_bFK)² + 3·(τ_t/σ_bFK)²), DIN 743:2012";
const BENT: &str = word!("E·I·w″ = M, with shearing (Timoshenko), by finite beams");
const WHIPS: &str = word!("K·x = ω²·M·x, lowest answer, held stiffly in its bearings");
const KEY: &str = word!("p = 2·T/(d·l·(h − t)), DIN 6892 method C");
/// What a place of a shaft is, in words.
fn notch_says(n: &Notch, x: f64, d: f64) -> Said { let what = match n { Notch::Shoulder { .. } => say!("the step"), Notch::Key { .. } => say!("the groove for the key"), Notch::Ring { .. } | Notch::Round { .. } => say!("the groove"), Notch::Press => say!("where something is pressed on"), Notch::Hole { .. } => say!("the hole"), _ => say!("the smooth piece") }; say!("{} ⌀{} at {} mm", what, fmt(d, 1), fmt(x, 1)) }
fn of_shaft(q: &AskShaft, is: &Thing) -> Told {
    let mut out = Told::default();
    let Some(steel) = stuff::find(&q.steel) else { out.none = Some(say!("This steel is not known")); return out };
    let (l, left) = seats(q);
    let u = usage(q);
    if l.iter().filter(|s| s.sits == Sits::Bearing).count() < 2 { out.none = Some(say!("A shaft needs two bearings. Add one below")); return out; }
    let goal = shaft::Goal { safe: q.safe, speed: q.speed, sag: if q.sag > 0.0 { 1.0 / q.sag } else { 0.0 } };
    let found = shaft::pick(&to_bear(&l), steel, &u, &goal).map(|s| bar_of(&s, &l, 0.0));
    let (bar, bore) = match is { Thing::Bar(b, bore) => (b.clone(), *bore), _ => match &found { Some(b) => (b.clone(), 0.0), None => { out.none = Some(say!("No shaft of this steel does that. Take a stronger steel, move the bearings closer together, or let less act on it")); return out } } };
    let s = shaft_of(&bar, bore, &l);
    let Some(f) = s.check(steel, &u) else { out.none = Some(match s.fault() { Some(shaft::Fault::Outside) => say!("Something sits beside the shaft. It has to be longer"), Some(shaft::Fault::Loose) => say!("Both bearings are in the same place"), _ => say!("The shaft has a piece without a size") }.into()); return out };
    out.is = say!("⌀{} × {} mm, {}", fmt(bar.thick(), 1), fmt(bar.long(), 1), grams(f.mass * 1000.0));
    // without what cannot break: the swings of a smooth piece are never the worst
    let first = |k: &dyn Fn(&shaft::Place) -> f64| f.places.iter().min_by(|a, b| k(a).total_cmp(&k(b))).copied();
    if let Some(p) = first(&|p| p.safe.endless) { out.safe(say!("Lasts for ever"), p.safe.endless, q.safe, say!("Weakest at {}", notch_says(&p.notch, p.at, p.d)), SHAFT); }
    if let Some(p) = first(&|p| p.safe.still) { out.safe(say!("Does not stay bent"), p.safe.still, q.safe, say!("At {} times the load, weakest at {}", fmt(q.peak, 2), notch_says(&p.notch, p.at, p.d)), STILL); }
    let held: Vec<f64> = s.supports.iter().map(|x| x.at).collect();
    let span = held.iter().copied().fold(f64::NEG_INFINITY, f64::max) - held.iter().copied().fold(f64::INFINITY, f64::min);
    if let Some(p) = f.line.iter().max_by(|a, b| a.sags().total_cmp(&b.sags())) {
        let may = if q.sag > 0.0 { span / q.sag } else { f64::INFINITY };
        // only where something sits that minds
        let at = s.loads.iter().filter_map(|x| s.at(&f.line, x.at)).map(shaft::Point::sags).fold(0.0, f64::max);
        out.put(say!("Sags"), say!("{} mm", three(at)), if at <= may + 1e-9 { Mood::Good } else { Mood::Bad }, if may.is_finite() { say!("Where something sits. Up to {} mm is asked, 1/{} of the way between its bearings. The most anywhere is {} mm", three(may), fmt(q.sag, 0), three(p.sags())) } else { Said::default() }, BENT);
    }
    let tilt = l.iter().filter(|x| x.sits == Sits::Bearing).filter_map(|x| s.at(&f.line, x.at - begins(&l))).map(shaft::Point::tilts).fold(0.0, f64::max).to_degrees() * 60.0;
    out.put(say!("Tilts in its bearings"), Said::measure(format!("{}′", three(tilt))), if tilt <= 5.0 { Mood::Good } else if tilt <= 10.0 { Mood::Warn } else { Mood::Bad }, say!("Minutes of an angle. Deep groove ball bearings take 2′ to 10′, rollers 1′ to 4′"), BENT);
    if let Some(w) = f.whips.first() { let far = w / q.speed.abs().max(1e-9); out.put(say!("Begins to whip at"), say!("{} rpm", three(*w)), if far >= 1.25 || q.speed == 0.0 { Mood::Good } else { Mood::Bad }, if far > 99.0 { say!("Far above its speed") } else { say!("{} times its speed, at least 1.25 is asked. Soft bearings lower it", fmt(far, 1)) }, WHIPS); }
    for k in l.iter().filter(|x| matches!(x.sits, Sits::Keyed | Sits::End) && x.twist != 0.0) {
        let x = k.at - begins(&l);
        let d = s.piece(x, false).d;
        let Some(slot) = bar.slots.iter().find(|z| (z.at - x).abs() < z.long / 2.0 + 1.0) else { continue };
        let high = fit::KEYS.iter().find(|r| (r[2] - slot.wide).abs() < 1e-6).map_or(slot.deep * 1.7, |r| r[3]);
        let count = bar.slots.iter().filter(|z| (z.at - x).abs() < z.long / 2.0 + 1.0).count() as u32;
        // the softest of shaft, key (C45+C, 450 N/mm² where it gives) and a hub of steel
        let weakest = steel.yields.min(355.0) * 0.9;
        let r = fit::Key { d, wide: slot.wide, high, deep: slot.deep, long: (slot.long - slot.wide).max(0.1) }.check(k.twist.abs() * 1000.0 * q.shock, count, weakest, 450.0);
        out.safe(say!("Key {} × {} × {} at {} mm", fmt(slot.wide, 1), fmt(high, 1), fmt(slot.long, 1), fmt(x, 0)), r.safe_press.min(r.safe_shear), 1.0, say!("Presses with {} of {} N/mm², in a hub of steel", fmt(r.press, 0), fmt(weakest, 0)), KEY);
    }
    if let Some((i, sum)) = left { let k = &l[i]; out.put(say!("Twist that is left over"), say!("{} Nm", three(sum.abs())), Mood::Plain, say!("Nobody said where it leaves the shaft, so it goes at {} mm", fmt(k.at - begins(&l), 0)), ""); }
    else if l.iter().map(|s| s.twist).sum::<f64>().abs() > 1e-6 { out.put(say!("Twist"), say!("goes in, but nowhere out"), Mood::Warn, say!("Add the coupling, pulley or gear that takes it"), ""); }
    out.put(say!("Twists by"), Said::measure(format!("{}°", three(f.twisted.abs()))), Mood::Plain, say!("From one end to the other"), "φ = Σ T·l/(G·I_t)");
    if !l.iter().any(|s| s.fixed) { out.put(say!("Along the axis"), say!("nothing holds it"), Mood::Warn, say!("Let one bearing hold it"), ""); }
    for (h, b) in f.holds.iter().zip(l.iter().filter(|x| x.sits == Sits::Bearing)) { let x = b.at - begins(&l); out.carries.push([x, b.wide, h[0].hypot(h[1]), h[2].abs(), s.piece(x, false).d]); }
    let most = f.line.iter().map(shaft::Point::bends).fold(1e-9, f64::max);
    let weak = first(&|p| p.safe.endless.min(p.safe.still)).map(|p| p.at);
    let mut z = 0.0;
    out.drawn = Some(Drawn { long: bar.long(), thick: bar.thick(), stages: bar.stages.iter().map(|s| { let a = z; z += s.long; (a, s.d) }).collect(), bends: f.line.iter().map(|p| (p.at, p.bends() / most)).collect(), weak, holds: held, loads: s.loads.iter().map(|x| x.at).collect() });
    if let (Thing::Bar(now, _), Some(new)) = (is, found) && (now.stages != new.stages || now.slots.len() != new.slots.len()) { let on = false; out.picks.push(Pick { name: say!("⌀{} × {} mm", fmt(new.thick(), 1), fmt(new.long(), 1)), why: say!("The thinnest that does it"), thing: Thing::Bar(new, 0.0), on }); }
    out.thing = Some(Thing::Bar(bar, bore));
    out
}
/// Grooves for the rings that keep the bearings of a shaft in place, at the outer side of each, if there is room.
pub fn with_rings(b: &Bar, l: &[Seat]) -> Bar {
    let mut b = b.clone();
    let start = begins(l);
    let mid = b.long() / 2.0;
    for s in l.iter().filter(|s| s.sits == Sits::Bearing) {
        let x = s.at - start;
        let at = if x < mid { x - s.wide / 2.0 } else { x + s.wide / 2.0 };
        let Some((w, t)) = b.at(x).and_then(|p| ring_at(p.d)) else { continue };
        let g = Groove { at: if x < mid { at - w } else { at }, wide: w, deep: t };
        if g.at > 3.0 * t && g.at + w < b.long() - 3.0 * t && b.at(g.at).map(|p| p.d) == b.at(x).map(|p| p.d) { b.grooves.push(g); }
    }
    b
}

// ---- bearings ----
const L10: &str = "L_10h = 10⁶/(60·n)·(C/P)^p, P = X·Fr + Y·Fa, ISO 281:2007";
const LNM: &str = "L_nmh = a₁·a_ISO·L_10h, ISO 281:2007";
const AISO: &str = word!("a_ISO = f(e_C·C_u/P, κ), e_C after annex A, κ = ν/ν₁, ISO 281:2007");
const STAND: &str = "S₀ = C₀/P₀, ISO 76:2006";
const CATALOG: &str = word!("C, C₀ and speeds: NSK catalogue E1103");
/// One of these pushes itself off its cup when something acts across: that much has to press along at least.
fn own_push(b: &bearing::Rolling, across: f64) -> f64 { if b.kind.in_pairs() && b.y > 0.0 { 0.5 * across / b.y } else { 0.0 } }
fn lasts(b: &bearing::Rolling, d: &bearing::Duty) -> Option<bearing::Life> {
    if !b.kind.in_pairs() { return bearing::life(b, d); }
    let mut d = d.clone();
    for s in &mut d.stretches { s.along = s.along.abs().max(own_push(b, s.across)); }
    bearing::life(b, &d)
}
/// All that hold, the smallest first.
fn fitting(q: &AskBearing, k: bearing::Kind, d: &bearing::Duty) -> Vec<(&'static bearing::Rolling, bearing::Life)> {
    let mut l: Vec<_> = app_bear::catalog::ALL.iter().filter(|b| b.kind == k && (q.bore <= 0.0 || (b.bore - q.bore).abs() < 1e-6) && (q.outer <= 0.0 || b.outer <= q.outer)).filter_map(|b| lasts(b, d).filter(|l| bearing::holds(l, d, k)).map(|l| (b, l))).collect();
    let size = |b: &bearing::Rolling| b.outer * b.outer * b.wide;
    l.sort_by(|a, b| size(a.0).total_cmp(&size(b.0)).then(a.0.name.cmp(b.0.name)));
    l
}
pub fn rolls_name(r: &Rolls) -> &'static str { match r { Rolls::Deep => word!("Deep groove ball bearing"), Rolls::Slanted => word!("Angular contact bearing"), Rolls::Roller => word!("Cylindrical roller bearing"), Rolls::Taper => word!("Tapered roller bearing"), Rolls::Thrust => word!("Thrust ball bearing") } }
fn rolling(b: &bearing::Rolling) -> Thing { let r = Rolls::ALL.iter().find(|r| r.to() == b.kind).cloned().unwrap_or_default(); Thing::Norm(Norm { of: r.family().into(), size: b.name.into(), ..Norm::default() }, 0.0) }
fn sized(b: &bearing::Rolling) -> Said { say!("{} × {} × {} mm", fmt(b.bore, 2), fmt(b.outer, 2), fmt(b.wide, 2)) }
fn of_bearing(q: &AskBearing, is: &Thing) -> Told {
    let mut out = Told::default();
    let d = q.duty();
    if q.stretches.iter().all(|s| s.share <= 0.0) { out.none = Some(say!("Say for how much of the time it turns")); return out; }
    let k = q.rolls.to();
    let l = fitting(q, k, &d);
    let now = match is { Thing::Norm(n, _) => bearing::find(&n.size), _ => l.first().map(|x| x.0) };
    for (b, x) in l.iter().take(5) { out.picks.push(Pick { name: Said::name(b.name), why: say!("{}, lasts {}", sized(b), hours(x.hours(&d))), thing: rolling(b), on: now.is_some_and(|n| n.name == b.name) }); }
    // the other kinds, each with its smallest
    for r in Rolls::ALL.iter().filter(|r| **r != q.rolls) { if let Some((b, x)) = fitting(q, r.to(), &d).first() && out.picks.len() < 9 { out.picks.push(Pick { name: say!("{} {}", Said::known(rolls_name(r)), Said::name(b.name)), why: say!("{}, lasts {}", sized(b), hours(x.hours(&d))), thing: rolling(b), on: false }); } }
    let Some(b) = now else {
        let a = d.stretches.iter().map(|s| s.along.abs()).fold(0.0, f64::max);
        let r = d.stretches.iter().map(|s| s.across.abs()).fold(0.0, f64::max);
        out.none = Some(match k {
            bearing::Kind::Roller if a > 0.0 => say!("Cylindrical rollers take nothing along the shaft. Another kind does"),
            bearing::Kind::Thrust if r > 0.0 => say!("A thrust bearing takes nothing across the shaft. Another kind does"),
            _ if q.bore > 0.0 => say!("None of this size holds. Take a thicker shaft there, or another kind"),
            _ => say!("None in the list holds. Another kind may, or two beside each other"),
        }.into());
        return out;
    };
    out.is = say!("{} {}, {}", Said::known(rolls_name(&Rolls::ALL.iter().find(|r| r.to() == b.kind).cloned().unwrap_or_default())), Said::name(b.name), sized(b));
    out.thing = Some(rolling(b));
    let Some(x) = lasts(b, &d) else { out.none = Some(say!("{} can't take that direction of load", b.name)); return out };
    let h = x.hours(&d);
    let sure = if (q.sure - 90.0).abs() < 1e-6 { say!("Nine of ten last longer") } else { say!("{} of a hundred last longer", fmt(q.sure, 1)) };
    out.put(say!("Lasts"), hours(h), if h >= q.hours { Mood::Good } else { Mood::Bad }, if h.is_finite() && h <= 1e7 { say!("{sure}. {} are asked. That is {}", hours(q.hours), years(h)) } else { say!("It carries next to nothing") }, if x.modern < x.basic * x.a1 || q.believes { LNM } else { L10 });
    if (h - x.basic).abs() > 0.01 * h { out.put(say!("By the simple sum"), hours(x.basic), Mood::Plain, say!("C {} and P {}, nine of ten", newton(b.c), newton(x.p)), L10); }
    out.put(say!("Oil and dirt count"), Said::measure(format!("× {}", fmt(x.a_iso, 2))), if x.a_iso >= 1.0 { Mood::Good } else { Mood::Warn }, say!("The oil is {} times as thick as needed: {} of {} mm²/s while warm. {}", fmt(x.kappa, 2), fmt(x.thick, 1), fmt(x.enough, 1), if x.kappa < 1.0 { say!("A thicker one helps") } else if x.a_iso < 1.0 { say!("Keeping dirt out helps") } else if q.believes { say!("Counted in full") } else { say!("What it promises above 1 is not counted") }), AISO);
    out.safe(say!("Standing still"), x.still, bearing::rest(b.kind), say!("No dents under {}", newton(x.p0)), STAND);
    out.put(say!("Speed"), say!("{} % of what it may", fmt(x.fast.max(0.0) * 100.0, 0)), if x.fast <= 1.0 { Mood::Good } else { Mood::Bad }, if q.grease { say!("Up to {} rpm with grease", three(b.grease)) } else { say!("Up to {} rpm with oil", three(b.oil)) }, CATALOG);
    if x.light < if b.kind.is_ball() { 0.01 } else { 0.02 } { out.put(say!("Load"), say!("very little"), Mood::Warn, say!("Balls and rollers may slide instead of roll. A smaller bearing or a spring that presses helps"), word!("P/C ≥ 0.01 for balls, 0.02 for rollers, catalogues of the makers")); }
    if b.kind.in_pairs() { let p = d.stretches.iter().map(|s| own_push(b, s.across)).fold(0.0, f64::max); out.put(say!("Needs a partner"), newton(p), Mood::Plain, say!("It works against a second one that stands the other way round. So much presses along the shaft by itself, and is counted"), word!("Fa = 0.5·Fr/Y, NSK catalogue E1103")); }
    if q.bore > 0.0 && (b.bore - q.bore).abs() > 1e-6 { out.put(say!("Sits on the shaft"), say!("⌀{} on ⌀{}", fmt(b.bore, 2), fmt(q.bore, 2)), Mood::Bad, say!("It does not fit on this shaft"), ""); }
    out
}

// ---- bolted joints ----
const TIGHT: &str = word!("F_Mmax = α_A·(F_Kerf + (1 − Φ)·F_A + F_Z + ΔF_th), VDI 2230 steps R5, R6");
const YIELD: &str = word!("S_F = R_p0.2/σ_red,B, σ_red,B = √(σ_z² + 3·(0.5·τ)²), VDI 2230 step R8");
const ENDLESS: &str = word!("S_D = 0.85·(150/d + 45)/σ_a, rolled before tempering, VDI 2230 step R9");
const PRESS: &str = word!("S_p = p_G/p_Bmax, VDI 2230 step R10");
const SLIDE: &str = word!("S_G = F_KRmin/F_KQerf, VDI 2230 step R12");
const SHEAR: &str = word!("S_A = τ_B·A_τ/F_Q, VDI 2230 step R12");
const DEEP: &str = word!("m_eff ≥ R_m·A_S/(C₁·C₃·τ_BM·A_SGM)·P, VDI 2230 step R11");
const TORQUE: &str = word!("M_A = F_M·(0.16·P + 0.58·d₂·μ_G + D_Km/2·μ_K), VDI 2230 step R13");
/// What comes on the bolt that has to bear the most: the most and the least that pulls along it, and what shoves across it.
pub fn worst_bolt(q: &AskBolt) -> (f64, f64, f64) {
    let n = q.count.max(1);
    let r = if n > 1 { q.circle / 2.0 } else { 0.0 };
    let at: Vec<[f64; 2]> = (0..n).map(|i| { let (s, c) = (std::f64::consts::TAU * f64::from(i) / f64::from(n)).sin_cos(); [r * c, r * s] }).collect();
    let l = bolt::share(&at, [q.shove, 0.0, q.pull[0]], [0.0; 3], [0.0, q.tilt * 1000.0, q.twist * 1000.0]);
    let (pull, shove) = l.iter().fold((f64::NEG_INFINITY, 0.0f64), |m, x| (m.0.max(x.0), m.1.max(x.1)));
    let low = if n > 1 || q.tilt == 0.0 { q.pull[1] / f64::from(n) } else { q.pull[1] };
    (pull.max(0.0), low.min(pull), shove)
}
fn clamps(q: &AskBolt) -> Option<(Vec<bolt::Layer>, bolt::End)> {
    let l = q.layers.iter().filter(|c| c.thick > 0.0).map(|c| bolt::part(&c.of).map(|m| bolt::Layer { thick: c.thick, outer: c.outer, stiff: m.stiff, bears: m.bears, grows: m.grows })).collect::<Option<Vec<_>>>()?;
    let m = bolt::part(&q.into)?;
    Some((l, if q.nut { bolt::End::Nut { wide: 0.0 } } else { bolt::End::Tapped { stiff: m.stiff, breaks: m.breaks, deep: q.deep, wide: 0.0 } }))
}
fn pulls(q: &AskBolt) -> bolt::Duty {
    let (pull, low, shove) = worst_bolt(q);
    bolt::Duty { pull: (pull, low), shove, faces: q.layers.len().saturating_sub(usize::from(q.nut)).max(1) as f64, keep: q.keep, enters: q.enters, scatter: q.scatter, thread_rubs: q.rubs, head_rubs: q.rubs, parts_rub: q.parts_rub, rough: q.rough, hotter: (q.hotter[0], q.hotter[1]), ..bolt::Duty::default() }
}
fn screw_of(q: &AskBolt, size: &str, long: f64) -> Thing { Thing::Norm(Norm { of: if q.hex { "iso4017" } else { "iso4762" }.into(), size: size.into(), len: Num::from(long), ..Norm::default() }, long) }
fn of_bolt(q: &AskBolt, is: &Thing) -> Told {
    let mut out = Told::default();
    let (Some((l, end)), Some(grade)) = (clamps(q), bolt::grade(&q.grade)) else { out.none = Some(say!("This material is not known")); return out };
    if l.is_empty() { out.none = Some(say!("Say what is clamped")); return out; }
    let head = if q.hex { bolt::Head::Hex } else { bolt::Head::Cap };
    let d = pulls(q);
    let moves = d.pull.0 != d.pull.1;
    let one = |s: &'static bolt::Size, g: &bolt::Grade, long: Option<f64>| -> Option<(bolt::Joint, f64, bolt::Found)> {
        let end = match end { bolt::End::Tapped { stiff, breaks, deep, wide } if deep <= 0.0 => bolt::End::Tapped { stiff, breaks, deep: 2.0 * s.d, wide }, e => e };
        let end = match (end, long) { (bolt::End::Tapped { stiff, breaks, wide, .. }, Some(x)) => bolt::End::Tapped { stiff, breaks, deep: x - l.iter().map(|y| y.thick).sum::<f64>(), wide }, (e, _) => e };
        let (j, x) = s.joint(head, g, &l, end)?;
        let f = j.check(&d);
        Some((j, x, f))
    };
    // the smallest of each strength
    for g in bolt::GRADES.iter().filter(|g| ["8.8", "10.9", "12.9", q.grade.as_str()].contains(&g.name)) {
        if let Some((s, x, f)) = bolt::SIZES.iter().find_map(|s| one(s, g, None).filter(|r| r.2.weak(moves).is_empty()).map(|r| (s, r.1, r.2))) {
            let on = match is { Thing::Norm(n, _) => n.size == s.name && g.name == q.grade, _ => g.name == q.grade && (q.size.is_empty() || q.size == s.name) };
            out.picks.push(Pick { name: Said::measure(format!("{} × {}, {}", s.name, fmt(x, 0), g.name)), why: say!("The smallest of {}, tighten with {} Nm", g.name, three(f.torque / 1000.0)), thing: screw_of(q, s.name, x), on });
        }
    }
    let (size, long) = match is { Thing::Norm(n, x) => (bolt::SIZES.iter().find(|s| s.name == n.size), Some(*x)), _ if !q.size.is_empty() => (bolt::SIZES.iter().find(|s| s.name == q.size), None), _ => (bolt::SIZES.iter().find(|s| one(s, grade, None).is_some_and(|r| r.2.weak(moves).is_empty())), None) };
    let Some(s) = size else { out.none = Some(if matches!(is, Thing::Norm(..)) || !q.size.is_empty() { say!("For this size there are no numbers here, only for M3 to M36") } else { say!("No bolt of {} from M3 to M36 holds that. Take more bolts, a stronger grade, or let less act on them", grade.name) }); return out };
    let Some((j, x, f)) = one(s, grade, long) else { out.none = Some(say!("No {} is long enough for {} mm of parts, or none short enough for the thread below", s.name, fmt(l.iter().map(|y| y.thick).sum(), 1))); return out };
    let x = long.unwrap_or(x);
    let n = q.count.max(1);
    out.is = Said::measure(format!("{}{} × {}, {}", if n > 1 { format!("{n} × ") } else { String::new() }, s.name, fmt(x, 0), grade.name));
    out.thing = Some(screw_of(q, s.name, x));
    let grip = j.grip();
    if long.is_some_and(|x| x < grip + if q.nut { 0.8 * s.d } else { 0.5 * s.d }) { out.put(say!("Length"), say!("{} mm", fmt(x, 0)), Mood::Bad, say!("Too short for {} mm of parts", fmt(grip, 1)), ""); }
    out.put(say!("Tighten with"), say!("{} Nm", three(f.torque / 1000.0)), Mood::Plain, say!("Presses with {}. Friction {} in the thread and under the head", newton(f.may), fmt(q.rubs, 2)), TORQUE);
    out.put(say!("On the worst bolt"), if d.shove > 0.0 { say!("{} along, {} across", newton(d.pull.0), newton(d.shove)) } else { newton(d.pull.0) }, Mood::Plain, if n > 1 { say!("Of {n} on a circle of {} mm, with their share of twist and tilt", fmt(q.circle, 1)) } else { say!("It is alone") }, word!("F = F_z/n + M·r/Σr², as for a stiff plate"));
    out.put(say!("Pressed together enough"), say!("{}, needs {}", newton(f.may), newton(f.most)), if f.may >= f.most { Mood::Good } else { Mood::Bad }, say!("{} are needed at least, tightening scatters by a factor of {}. {} go by settling", newton(f.least), fmt(q.scatter, 2), newton(f.lost)), TIGHT);
    out.safe(say!("Does not stretch for good"), f.safe_yield, 1.0, say!("{} N/mm² in the bolt, which takes {} % of the pull", fmt(f.stress, 0), fmt(f.takes * 100.0, 1)), YIELD);
    if moves { out.safe(say!("Lasts for ever"), f.safe_endless, 1.2, say!("The stress swings by ± {} of {} N/mm²", fmt(f.swings, 1), fmt(f.endless, 0)), ENDLESS); }
    out.safe(say!("Head does not dig in"), f.safe_press, 1.0, say!("{} N/mm² under the head or the nut. A washer helps", fmt(f.pressure, 0)), PRESS);
    if d.shove > 0.0 { out.safe(say!("Does not slide"), f.safe_slide, 1.2, say!("{} are left to press the parts together, friction {}", newton(f.left), fmt(q.parts_rub, 2)), SLIDE); out.safe(say!("Is not cut off"), f.safe_shear, 1.1, say!("If it slides nevertheless"), SHEAR); }
    else { out.put(say!("Stays closed"), newton(f.left), if f.left > 0.0 { Mood::Good } else { Mood::Bad }, say!("So much still presses the parts together at the worst moment"), SLIDE); }
    if !q.nut { out.put(say!("Thread in the part"), say!("{} mm, needs {}", fmt(f.thread_has, 1), fmt(f.thread_needs, 1)), if f.thread_has >= f.thread_needs { Mood::Good } else { Mood::Bad }, say!("So deep the bolt has to go in, so that it breaks before the thread does"), DEEP); }
    if q.layers.iter().map(|c| &c.of).chain((!q.nut).then_some(&q.into)).any(|m| bolt::part(m).is_some_and(|m| m.creeps)) { out.put(say!("Plastic"), say!("gives way in time"), Mood::Warn, say!("What presses the parts together gets lost over weeks. A metal sleeve around the bolt helps. No formula here knows how much"), ""); }
    if n == 1 && q.tilt != 0.0 { out.put(say!("Tilt"), say!("not counted"), Mood::Bad, say!("One bolt alone can't hold something that tilts. Take two or more"), ""); }
    out
}

// ---- springs ----
const PUSHED: &str = "τ = 8·F·D/(π·d³), R = G·d⁴/(8·D³·n), EN 13906-1";
const FLAT: &str = "τ_c = 8·F_c·D/(π·d³) ≤ 0.56·R_m, EN 13906-1";
const SWINGS: &str = word!("Zimmerli’s tests and Gerber’s line, Shigley 10-28, with the peak (c + 0.5)/(c − 0.75)");
const TOPPLE: &str = "s_K = L₀·0.5/(1 − G/E)·(1 − √(1 − …)), EN 13906-1";
const PULLED: &str = word!("τ = k·8·F·D/(π·d³), R = G·d⁴/(8·D³·n_a), Shigley 10-11");
const HOOK: &str = word!("σ = F·(K_A·16·D/(π·d³) + 4/(π·d²)), Shigley 10-34");
const TWISTED: &str = word!("σ = K·32·M/(π·d³), M = E·d⁴·α/(10.8·D·n), Shigley 10-12");
fn coil(q: &AskSpring, d: f64, middle: f64, turns: f64, free: f64) -> (Coil, Wound) {
    let c = Coil { winds: q.winds.clone(), d: Num::from(d), middle: Num::from(middle), turns: Num::from(turns), free: Num::from(free), ends: q.ends.clone(), legs: q.legs, ..Coil::default() };
    (c, Wound { d, middle, turns, free, moved: 0.0 })
}
fn size_says(w: &Wound) -> Said { say!("Wire ⌀{}, outside ⌀{}, {} turns", fmt(w.d, 2), fmt(w.middle + w.d, 1), fmt(w.turns, 2)) }
/// What a wire makes of it, without words.
fn wound(q: &AskSpring, w: &spring::Wire) -> Option<(Coil, Wound, f64)> {
    let want = q.want();
    match q.winds {
        Winds::Push => spring::pick_push(w, &want).map(|(p, f)| { let (c, z) = coil(q, p.d, p.middle, p.turns, p.free); (c, z, f.mass) }),
        Winds::Pull => spring::pick_pull(w, &want).map(|(p, f)| { let (mut c, z) = coil(q, p.d, p.middle, p.turns, 0.0); (c.start, c.hook) = (p.start, p.hook / p.middle); (c, z, f.mass) }),
        Winds::Twist => spring::pick_twist(w, &want, (q.legs[0], q.legs[1])).map(|(p, f)| { let (c, z) = coil(q, p.d, p.middle, p.turns, 0.0); (c, z, f.mass) }),
    }
}
fn of_spring(q: &AskSpring, is: &Thing) -> Told {
    let mut out = Told::default();
    let Some(w) = spring::wire(&q.wire) else { out.none = Some(say!("This wire is not known")); return out };
    if q.high <= q.low { out.none = Some(say!("The high force has to be more than the low one")); return out; }
    if q.travel <= 0.0 { out.none = Some(say!("Say how far it moves between both forces")); return out; }
    let new = wound(q, w);
    let (c, z) = match (is, &new) { (Thing::Coil(c, z), _) => (c.clone(), *z), (_, Some((c, z, _))) => (c.clone(), *z), _ => { out.none = Some(say!("No spring of this wire does it. Give it more room, a stronger wire, or ask for less force or way")); (Coil::default(), Wound { d: 0.0, middle: 0.0, turns: 0.0, free: 0.0, moved: 0.0 }) } };
    // the other wires, the lightest first
    let mut l: Vec<(&spring::Wire, Coil, Wound, f64)> = spring::WIRES.iter().filter_map(|w| wound(q, w).map(|(c, z, m)| (w, c, z, m))).collect();
    l.sort_by(|a, b| a.3.total_cmp(&b.3));
    for (o, c2, z2, m) in l { let on = o.key == q.wire && (z2.d, z2.middle, z2.turns) == (z.d, z.middle, z.turns); out.picks.push(Pick { name: Said::known(o.name), why: Said::join([size_says(&z2), grams(m * 1000.0)], ", "), thing: Thing::Coil(Coil { start: c2.start, ..c2 }, z2), on }); }
    if out.none.is_some() { return out; }
    let k = q.work();
    let want = (q.high - q.low) / q.travel;
    let (is_rate, unit, mass);
    out.is = size_says(&z);
    match c.winds {
        Winds::Push => {
            let f = c.push(&z).check(w, &k);
            (is_rate, unit, mass) = (f.rate, "N/mm", f.mass);
            out.safe(say!("Bears it"), f.may / f.stress.max(1e-9), 1.0, say!("{} of {} N/mm² under {}", fmt(f.stress, 0), fmt(f.may, 0), newton(q.high)), PUSHED);
            out.safe(say!("May be pressed flat"), f.safe_flat, 1.0, say!("{} press it flat, at {} mm", newton(f.flat_force), fmt(f.flat, 1)), FLAT);
            if q.often >= 1e4 { out.safe(say!("Lasts long enough"), f.safe_endless, 1.2, say!("{} times from {} to {}", three(q.often), newton(q.low), newton(q.high)), SWINGS); }
            out.put(say!("Length"), say!("{} to {} mm", fmt(f.at.0, 1), fmt(f.at.1, 1)), if f.at.1 >= f.least - 1e-6 { Mood::Good } else { Mood::Bad }, say!("{} mm when nothing pushes. It may get down to {} mm", fmt(z.free, 1), fmt(f.least, 1)), "s = F/R, L_n = L_c + S_a, EN 13906-1");
            match f.topples { Some(t) => out.put(say!("Topples to the side"), say!("below {} mm", fmt(t, 1)), if t < f.at.1 { Mood::Good } else { Mood::Bad }, say!("A tube around it or a rod inside leads it"), TOPPLE), None => out.put(say!("Topples to the side"), say!("never"), Mood::Good, say!("It is short enough"), TOPPLE) }
            out.put(say!("Rings by itself at"), Said::measure(format!("{} Hz", three(f.rings))), Mood::Plain, say!("What shakes it should be 13 times slower"), "f = 3560·d/(n·D²)·√(G/ρ), EN 13906-1");
            out.put(say!("Winding"), Said::measure(format!("{} : 1", fmt(f.index, 1))), if (4.0..=20.0).contains(&f.index) { Mood::Good } else { Mood::Bad }, say!("Middle width to wire, 4 to 20 can be wound"), "w = D/d, EN 13906-1");
        }
        Winds::Pull => {
            let f = c.pull(&z).check(w, &k);
            (is_rate, unit, mass) = (f.rate, "N/mm", f.mass);
            out.safe(say!("Bears it"), f.safe, 1.0, say!("{} of {} N/mm² under {}", fmt(f.stress, 0), fmt(f.may, 0), newton(q.high)), PULLED);
            out.safe(say!("Hooks hold"), f.safe_hook, 1.0, say!("{} of {} N/mm². Hooks break first", fmt(f.hook, 0), fmt(f.hook_may, 0)), HOOK);
            if q.often >= 1e4 { out.safe(say!("Lasts long enough"), f.safe_endless, 1.2, say!("{} times from {} to {}, hooks included", three(q.often), newton(q.low), newton(q.high)), SWINGS); }
            out.put(say!("Length inside the hooks"), say!("{} to {} mm", fmt(f.at.0, 1), fmt(f.at.1, 1)), Mood::Plain, say!("{} mm when nothing pulls. It opens from {} on", fmt(f.free, 1), newton(c.start)), word!("L₀ = 2·(D − d) + (n + 1)·d, Shigley 10-39"));
            out.put(say!("Winding"), Said::measure(format!("{} : 1", fmt(f.index, 1))), if (4.0..=16.0).contains(&f.index) { Mood::Good } else { Mood::Bad }, say!("Middle width to wire, 4 to 16 can be wound"), "w = D/d");
        }
        Winds::Twist => {
            let f = c.twist(&z).check(w, &k);
            (is_rate, unit, mass) = (f.rate, "Nmm/°", f.mass);
            out.safe(say!("Bears it"), f.safe, 1.0, say!("{} of {} N/mm² under {} Nmm", fmt(f.stress, 0), fmt(f.may, 0), three(q.high)), TWISTED);
            if q.often >= 1e4 { out.safe(say!("Lasts long enough"), f.safe_endless, 1.2, say!("{} times from {} to {} Nmm", three(q.often), three(q.low), three(q.high)), SWINGS); }
            out.put(say!("Turns by"), say!("{}° to {}°", fmt(f.at.0, 0), fmt(f.at.1, 0)), Mood::Plain, say!("From where nothing acts on it. Turn it the way it is wound"), "α = M/R");
            out.put(say!("Inside it gets"), say!("⌀{} mm", fmt(f.inside, 1)), if q.rod <= 0.0 || f.inside > q.rod * 1.1 { Mood::Good } else { Mood::Bad }, if q.rod > 0.0 { say!("The rod of {} mm needs a tenth of air", fmt(q.rod, 1)) } else { say!("It gets narrower while it is twisted. A rod has to be a tenth thinner") }, word!("D′ = D·n/(n + α/360°), Shigley 10-50"));
            out.put(say!("Winding"), Said::measure(format!("{} : 1", fmt(f.index, 1))), if (4.0..=20.0).contains(&f.index) { Mood::Good } else { Mood::Bad }, say!("Middle width to wire, 4 to 20 can be wound"), "w = D/d");
        }
    }
    let off = is_rate / want - 1.0;
    out.rows.insert(0, Row { name: say!("Rate"), value: Said::measure(format!("{} {unit}", three(is_rate))), mood: if off.abs() <= 0.05 { Mood::Good } else if off.abs() <= 0.1 { Mood::Warn } else { Mood::Bad }, why: if off.abs() < 5e-4 { say!("{} are asked", three(want)) } else if off >= 0.0 { say!("{} are asked, stiffer by {} %", three(want), fmt(off.abs() * 100.0, 1)) } else { say!("{} are asked, softer by {} %", three(want), fmt(off.abs() * 100.0, 1)) }, how: if c.winds == Winds::Twist { TWISTED } else { PUSHED } });
    if c.winds != Winds::Twist {
        if q.tube > 0.0 { let d = z.middle + z.d; out.put(say!("In the tube"), say!("⌀{} in ⌀{}", fmt(d, 1), fmt(q.tube, 1)), if d * 1.01 < q.tube { Mood::Good } else { Mood::Bad }, say!("It grows a little when it is pressed"), ""); }
        if q.rod > 0.0 { let d = z.middle - z.d; out.put(say!("Over the rod"), say!("⌀{} over ⌀{}", fmt(d, 1), fmt(q.rod, 1)), if d > q.rod { Mood::Good } else { Mood::Bad }, say!("It needs some air to slide"), ""); }
    }
    out.put(say!("Weighs"), grams(mass * 1000.0), Mood::Plain, "", "");
    out.thing = Some(Thing::Coil(c, z));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bad(t: &Told) -> Vec<String> { t.none.iter().map(|n| n.english().to_owned()).chain(t.rows.iter().filter(|r| r.mood == Mood::Bad).map(|r| format!("{} {} ({})", r.name.english(), r.value.english(), r.why.english()))).collect() }
    /// What is proposed for the questions a page begins with holds, and stays as it is when it is looked at again as a part.
    #[test]
    fn what_is_proposed_holds() {
        for a in [Asks::Shaft(AskShaft::default()), Asks::Bearing(AskBearing::default()), Asks::Bolt(AskBolt::default()), Asks::Bolt(AskBolt { nut: false, shove: 2000.0, twist: 50.0, tilt: 40.0, hex: true, ..AskBolt::default() }), Asks::Spring(AskSpring::default()), Asks::Spring(AskSpring { winds: Winds::Pull, ..AskSpring::default() }), Asks::Spring(AskSpring { winds: Winds::Twist, low: 200.0, high: 1000.0, travel: 60.0, ..AskSpring::default() })] {
            let t = answer(&a, &Thing::None);
            assert!(t.holds() == Some(true), "{a:?}: {:?}", bad(&t));
            let again = answer(&a, t.thing.as_ref().unwrap());
            assert!(again.holds() == Some(true), "{a:?} again: {:?}", bad(&again));
            assert_eq!(t.is, again.is);
            for p in &t.picks { let mut a = a.clone(); if let (Asks::Bolt(q), Some(g)) = (&mut a, p.name.english().rsplit(", ").next()) { q.grade = g.into(); } if let Asks::Spring(q) = &mut a { q.wire = spring::WIRES.iter().find(|w| w.name == p.name).unwrap().key.into(); } let r = answer(&a, &p.thing); assert!(r.holds() == Some(true), "{}: {:?}", p.name.english(), bad(&r)); }
        }
    }
    /// Every line that judges says by which formula and where that is from.
    #[test]
    fn every_result_says_where_it_is_from() {
        for a in [Asks::Shaft(AskShaft::default()), Asks::Bearing(AskBearing::default()), Asks::Bolt(AskBolt::default()), Asks::Spring(AskSpring::default())] {
            for r in answer(&a, &Thing::None).rows.iter().filter(|r| r.mood != Mood::Plain) { assert!(r.how.contains("DIN") || r.how.contains("ISO") || r.how.contains("VDI") || r.how.contains("EN ") || r.how.contains("Shigley") || r.how.contains("catalogue") || r.how.contains("beams") || r.how.contains("held stiffly"), "{}: {}", r.name.english(), r.how); }
        }
    }
    #[test]
    fn what_is_too_weak_is_said() {
        let thin = Bar { stages: vec![Stage { long: 100.0, d: 6.0, round: 0.0 }], ..Bar::default() };
        assert_eq!(answer(&Asks::Shaft(AskShaft::default()), &Thing::Bar(thin, 0.0)).holds(), Some(false));
        let small = Thing::Norm(Norm { of: "ball".into(), size: "608".into(), ..Norm::default() }, 0.0);
        assert_eq!(answer(&Asks::Bearing(AskBearing { bore: 0.0, ..AskBearing::default() }), &small).holds(), Some(false));
        let m4 = Thing::Norm(Norm { of: "iso4762".into(), size: "M4".into(), ..Norm::default() }, 30.0);
        assert_eq!(answer(&Asks::Bolt(AskBolt { pull: [20_000.0, 0.0], ..AskBolt::default() }), &m4).holds(), Some(false));
        let t = answer(&Asks::Bearing(AskBearing { rolls: Rolls::Roller, stretches: vec![app_doc::machine::Stretch { along: 100.0, ..Default::default() }], ..AskBearing::default() }), &Thing::None);
        assert!(t.none.unwrap().contains("nothing along"));
    }
}
