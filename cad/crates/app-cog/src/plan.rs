//! What to build: a pair, a planetary set or a worm from torque, speed, ratio and life. A proposal is the smallest one that holds, and it says
//! why each number is what it is. `Set` is what stays: every number in it can be changed, and the distance of the axes follows.

use ecad_say::{Said, say, word};
use crate::hold::{self, Duty, Found};
use crate::stuff::{Kind as Of, Stuff};
use crate::tooth::*;
use crate::worm::{self, Worm};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind { /** Two wheels side by side. */ #[default] Pair, /** A sun, planets around it, and a ring that stands still. */ Planets, Worm }

/// What is wanted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ask {
    pub kind: Kind,
    /// On the wheel that drives: torque in Nm and speed in 1/min.
    pub torque: f64,
    pub speed: f64,
    /// How many turns of the one that drives make one turn of the one that is driven. Below 1: it gets faster.
    pub ratio: f64,
    pub hours: f64,
    /// How rough motor and machine are (KA).
    pub rough: f64,
    /// Of what the one that drives is made, and the other. In a planetary set: sun and planets, and the ring.
    pub of: [&'static Stuff; 2],
    /// How far the teeth lean, in degrees.
    pub lean: f64,
    /// Planets. 0: as many as fit, up to four.
    pub planets: u32,
    /// The distance of the axes, if it is given.
    pub apart: Option<f64>,
    /// How often root and flank have to hold at least.
    pub root: f64,
    pub flank: f64,
}
impl Ask {
    pub fn new(kind: Kind, torque: f64, speed: f64, ratio: f64, hours: f64, of: [&'static Stuff; 2]) -> Ask {
        let soft = of.iter().any(|s| s.kind.is_plastic());
        Ask { kind, torque, speed, ratio, hours, rough: 1.25, of, lean: 0.0, planets: 0, apart: None, root: match (soft, kind) { (true, Kind::Worm) => 1.5, (true, _) => 2.0, (_, Kind::Worm) => 1.1, _ => 1.4 }, flank: if soft { 1.3 } else { 1.1 } }
    }
}

/// The modules a cutter can be bought for (ISO 54, both rows, and the small ones).
pub const MODULES: &[f64] = &[0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 1.0, 1.125, 1.25, 1.375, 1.5, 1.75, 2.0, 2.25, 2.5, 2.75, 3.0, 3.5, 4.0, 4.5, 5.0, 5.5, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 25.0];
const WORMS: &[f64] = &[0.5, 0.6, 0.7, 0.8, 1.0, 1.25, 1.6, 2.0, 2.5, 3.15, 4.0, 5.0, 6.3, 8.0, 10.0, 12.5, 16.0, 20.0];

/// A set of gears by its numbers. Of a pair: the one that drives, then the other. Of a planetary set: sun, planet, ring. Of a worm: worm, wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Set {
    pub kind: Kind,
    pub m: f64,
    pub z: [u32; 3],
    /// How far the first one's teeth lean, in degrees.
    pub lean: f64,
    /// Profile shifts in modules. Above zero a tooth gets thicker, in a ring too. The ring's own follows from the other two.
    pub shift: [f64; 2],
    pub wide: [f64; 3],
    /// Play around the pitch circle, in mm.
    pub play: f64,
    /// Thickness of a worm, in modules.
    pub q: f64,
    pub planets: u32,
}

/// What a set does and how well it holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Touch { pub names: [&'static str; 2], pub contact: f64, pub overlap: f64, pub play: f64, pub quick: f64, /** How often root and flank of each hold. */ pub root: [f64; 2], pub flank: [f64; 2], pub warm: f64, pub warmest: f64, pub more: Option<Found> }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Judged {
    pub ratio: f64,
    /// Torque on the one that is driven, in Nm, and its speed.
    pub torque: f64,
    pub speed: f64,
    pub apart: f64,
    /// Share of the power that arrives.
    pub gets: f64,
    /// Each place where two touch.
    pub meets: Vec<Touch>,
    pub worm: Option<worm::Found>,
    /// What does not work, and what is close.
    pub wrong: Vec<Said>,
    pub beware: Vec<Said>,
}
impl Judged {
    /// The least there is: how often the weakest root and the weakest flank hold.
    pub fn least(&self) -> (f64, f64) { self.meets.iter().fold((f64::INFINITY, f64::INFINITY), |l, m| (l.0.min(m.root[0]).min(m.root[1]), l.1.min(m.flank[0]).min(m.flank[1]))) }
}
/// Pushes on one wheel, in N: around, away from the other one, and along its axis. They act at this radius, in the middle of this width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pull { pub name: &'static str, pub around: f64, pub away: f64, pub along: f64, pub radius: f64, pub middle: f64 }

pub fn two(v: f64) -> f64 { (v * 100.0).round() / 100.0 }
fn num(v: f64) -> String { let v = two(v); format!("{v}") }

/// The least play that wheels of usual quality need, in mm (ISO/TR 10064-2); printed ones more.
pub fn least_play(m: f64, apart: f64, of: &[&Stuff]) -> f64 {
    let p = 2.0 / 3.0 * (0.06 + 0.0005 * apart + 0.03 * m);
    let p = if of.iter().any(|s| s.kind == Of::Printed) { p.max(0.2) } else if of.iter().any(|s| s.kind.is_plastic()) { p.max(0.08) + 0.0015 * apart } else { p };
    (p * 100.0).ceil() / 100.0
}

impl Set {
    fn wheel(&self, z: f64, lean: f64, x: f64, wide: f64) -> Wheel { Wheel { thin: self.play / 2.0 * lean.to_radians().cos(), ..Wheel::new(z, self.m, 20.0, lean, x, wide) } }
    /// Every two wheels that touch, with the tips as low as they have to be. The first: how far apart all the axes are.
    pub fn meshes(&self) -> Result<Vec<Mesh>, Said> {
        let bad = || say!("The teeth don't reach into each other. Change the shift or the number of teeth");
        let room = 0.2 * self.m;
        match self.kind {
            Kind::Pair => {
                let a = self.wheel(self.z[0].into(), self.lean, self.shift[0], self.wide[0]);
                let b = self.wheel(self.z[1].into(), -self.lean, self.shift[1], self.wide[1]);
                let mut g = Mesh::new(a, b).ok_or_else(bad)?;
                g.shorten(room);
                Ok(vec![g])
            }
            Kind::Planets => {
                let s = self.wheel(self.z[0].into(), self.lean, self.shift[0], self.wide[0]);
                let p = self.wheel(self.z[1].into(), -self.lean, self.shift[1], self.wide[1]);
                let mut one = Mesh::new(s, p).ok_or_else(bad)?;
                one.shorten(room);
                let r = self.wheel(-f64::from(self.z[2]), -self.lean, 0.0, self.wide[2]);
                let x = shifts(&Wheel { short: 0.0, ..one.b }, &r, one.apart).ok_or(say!("The ring does not fit around the planets. It needs about as many teeth as the sun and two planets together"))?;
                let r = Wheel { x: x - one.b.x, ..r };
                if r.x.abs() > 1.2 { return Err(say!("The ring would need {} teeth to fit around the planets", self.z[0] + 2 * self.z[1])); }
                let mut two = Mesh { a: one.b, b: r, apart: one.apart };
                two.shorten(room);
                one.b = two.a;
                // teeth of a ring end where the planet's involute does, or they would run into its root
                let low = (two.apart * two.awt().sin()).hypot(-two.b.db() / 2.0);
                two.b.short += (low + two.b.da() / 2.0).max(0.0);
                Ok(vec![one, two])
            }
            Kind::Worm => Err(say!("A worm is no pair of wheels")),
        }
    }
    pub fn worm(&self) -> Worm { let w = Worm::new(self.m, self.z[0].into(), self.z[1].into(), self.q); Worm { x: self.shift[1], width: self.wide[1], long: self.wide[0], thin: [self.play / 2.0; 2], ..w } }
    /// Between the axes, in mm.
    pub fn apart(&self) -> Result<f64, Said> { if self.kind == Kind::Worm { Ok(self.worm().apart()) } else { Ok(self.meshes()?[0].apart) } }
    /// Moves the axes to this distance, by the shift of the second wheel.
    pub fn bring(&mut self, apart: f64) -> Result<(), Said> {
        if self.kind == Kind::Worm {
            let x = apart / self.m - (self.q + f64::from(self.z[1])) / 2.0;
            if x.abs() > 1.0 { return Err(say!("With these teeth the axes can be {} to {} mm apart", num((x.signum().min(0.0) + (self.q + f64::from(self.z[1])) / 2.0 - 1.0) * self.m), num(((self.q + f64::from(self.z[1])) / 2.0 + 1.0) * self.m))); }
            self.shift[1] = x;
            return Ok(());
        }
        let a = self.wheel(self.z[0].into(), self.lean, 0.0, 1.0);
        let b = self.wheel(self.z[1].into(), -self.lean, 0.0, 1.0);
        let all = shifts(&a, &b, apart).filter(|x| (-0.8..=2.0).contains(x));
        let Some(all) = all else {
            let d = |x: f64| apart_of(&a, &b, x).map(num).unwrap_or_default();
            return Err(say!("With these teeth the axes can be {} to {} mm apart. Change the teeth or the module for more", d(-0.5), d(1.5)));
        };
        self.shift = share(all, self.z[0].into(), self.z[1].into(), self.lean);
        Ok(())
    }
    pub fn ratio(&self) -> f64 { let z = self.z.map(f64::from); match self.kind { Kind::Planets => 1.0 + z[2] / z[0], _ => z[1] / z[0] } }
    /// Whether planets can be put in at equal angles, and whether they have room beside each other.
    fn fits(&self, tip: f64, apart: f64) -> Result<(), Said> {
        let n = self.planets.max(1);
        if (self.z[0] + self.z[2]) % n != 0 { return Err(say!("{n} planets can't stand at equal angles: {} + {} teeth can't be divided by {n}", self.z[0], self.z[2])); }
        if n > 1 && 2.0 * apart * (PI / f64::from(n)).sin() < tip + self.m.max(0.5) { return Err(say!("{n} planets have no room beside each other")); }
        Ok(())
    }
    fn duty(&self, q: &Ask) -> Duty { let hard = q.of.iter().all(|s| s.kind.is_hard() || s.kind == Of::Nitrided); let printed = q.of.iter().any(|s| s.kind == Of::Printed); Duty { torque: q.torque, speed: q.speed, hours: q.hours, rough: q.rough, grade: if printed { 11.0 } else if hard { 6.0 } else { 7.0 }, oil: if q.of.iter().any(|s| s.kind.is_plastic()) { -1.0 } else { 220.0 }, crowned: true, ..Duty::default() } }
    /// What it does, and how well it holds what is asked.
    pub fn judge(&self, q: &Ask) -> Result<Judged, Said> { self.weigh(q, None) }
    /// `quick`: without what takes long, for looking through thousands; a worm then needs its number for the pressure.
    fn weigh(&self, q: &Ask, quick: Option<f64>) -> Result<Judged, Said> {
        if !(self.m > 0.0 && q.torque >= 0.0 && q.speed >= 0.0 && q.hours > 0.0) { return Err(say!("Torque, speed and life have to be above zero")); }
        let ratio = self.ratio();
        let mut j = Judged { ratio, speed: q.speed / ratio, gets: 1.0, ..Judged::default() };
        if self.kind == Kind::Worm {
            let w = self.worm();
            j.apart = w.apart();
            let p = quick.unwrap_or_else(|| w.touch(61).p);
            let ask = |t| worm::check_by(&w, q.of[0], q.of[1], &worm::Duty { torque: t, speed: q.speed, hours: q.hours, rough: q.rough, ..worm::Duty::default() }, p);
            // the torque is that on the worm, and how much arrives goes by the friction
            let f = ask(1.0).and_then(|f| ask(q.torque * ratio * f.gets)).ok_or(say!("Nobody knows limits for a worm wheel of this material. Take bronze, cast iron or a plastic"))?;
            (j.gets, j.torque) = (f.gets, q.torque * ratio * f.gets);
            j.meets.push(Touch { names: [word!("Worm"), word!("Worm wheel")], contact: 0.0, overlap: 0.0, play: self.play, quick: f.slide, root: [f.shaft, f.root], flank: [f.flank; 2], ..Touch::default() });
            if f.back <= 0.0 { j.beware.push(say!("It locks itself: the wheel can't turn the worm. Shaking can still loosen it, so it is no brake")); }
            if f.shaft < 1.0 { j.wrong.push(say!("The worm bends too far between its bearings. A thicker worm helps")); }
            if f.gets < 0.5 { j.beware.push(say!("Only {} % of the power arrives, the rest becomes heat", (f.gets * 100.0).round())); }
            j.worm = Some(f);
        } else {
            let g = self.meshes()?;
            j.apart = g[0].apart;
            let d = self.duty(q);
            let mut jobs = vec![];
            if self.kind == Kind::Pair { jobs.push((g[0], q.of, d, [word!("Gear 1"), word!("Gear 2")])); }
            else {
                self.fits(g[0].b.da(), g[0].apart)?;
                let n = f64::from(self.planets.max(1));
                let (zs, zp) = (f64::from(self.z[0]), f64::from(self.z[1]));
                // how unevenly planets share: three find their middle by themselves, more don't
                let share = match self.planets { 0..=3 => 1.1, 4 => 1.25, 5 => 1.35, _ => 1.45 };
                let quick = q.speed * (1.0 - 1.0 / ratio);
                jobs.push((g[0], [q.of[0]; 2], Duty { torque: q.torque / n, speed: quick, share, meets: [n, 1.0], both_ways: [false, true], ..d }, [word!("Sun"), word!("Planet")]));
                jobs.push((g[1], q.of, Duty { torque: q.torque / n * zp / zs, speed: quick * zs / zp, share, meets: [1.0, n], both_ways: [true, false], ..d }, [word!("Planet"), word!("Ring")]));
            }
            for (g, of, d, names) in jobs {
                let f = hold::check(&g, of, &d).ok_or(say!("The teeth don't reach each other"))?;
                let warmest = of.iter().filter(|s| s.warm > 0.0).map(|s| s.warm).fold(f64::INFINITY, f64::min);
                let pair = self.kind == Kind::Pair;
                let at = |s: Said| if pair { s } else { say!("{} and {}: {s}", Said::known(names[0]), Said::known(names[1]), s = s) };
                if f.contact + f.overlap.min(1.0) < 1.0 { j.wrong.push(at(say!("There are moments in which no tooth carries, as only {} teeth touch on average", num(f.contact)))); }
                else if f.contact + f.overlap.min(1.0) < 1.1 { j.beware.push(at(say!("Only {} teeth carry at once on average", num(f.contact)))); }
                for (w, n) in [&g.a, &g.b].into_iter().zip(names) { if quick.is_none() && w.outline().is_err() { j.wrong.push(say!("{}: {}", Said::known(n), w.outline().err().unwrap_or_default())); } else if w.tip_width() < 0.2 * self.m { j.beware.push(say!("{}: its teeth are pointed, only {} mm wide at the tip", Said::known(n), num(w.tip_width()))); } }
                if g.play() < 0.0 { j.wrong.push(at(say!("There is no play, the teeth would jam"))); }
                let deep = if quick.is_none() { g.clash(24) } else { 0.0 };
                if deep > 0.003 * self.m { j.wrong.push(at(say!("The teeth run {} mm into each other", num(deep.max(0.01))))); }
                if f.warm > warmest { j.wrong.push(at(say!("The teeth get about {} °C warm, and this plastic carries up to {} °C", f.warm.round(), warmest))); }
                if f.quick > 20.0 { j.beware.push(at(say!("The teeth run at {} m/s, that needs oil sprayed on them and fine teeth", f.quick.round()))); }
                j.gets *= 1.0 - f.lost;
                j.meets.push(Touch { names, contact: f.contact, overlap: f.overlap, play: g.play(), quick: f.quick, root: f.root, flank: f.flank, warm: f.warm, warmest, more: Some(f) });
            }
            // in a planetary set only what rolls loses, not what turns along
            if self.kind == Kind::Planets { j.gets = 1.0 - (1.0 - j.gets) * (1.0 - 1.0 / ratio); }
            j.torque = q.torque * ratio * j.gets;
        }
        let (r, f) = j.least();
        if r < 1.0 { j.wrong.push(say!("A tooth would break")); } else if r < q.root - 0.005 { j.beware.push(say!("The roots hold {} times, {} times was wanted", num(r), num(q.root))); }
        if f < 1.0 { j.wrong.push(say!("The flanks would wear out before their time")); } else if f < q.flank - 0.005 { j.beware.push(say!("The flanks hold {} times, {} times was wanted", num(f), num(q.flank))); }
        if q.of.iter().any(|s| s.kind == Of::Printed) { j.beware.push(say!("Printed teeth are only roughly known: another printer or filament can be half as strong. Print one and try it")); }
        Ok(j)
    }
    /// The pushes on each wheel at this torque on the first one, for its shaft and bearings. Of a planet: those of sun and ring together.
    pub fn pulls(&self, torque: f64) -> Result<Vec<Pull>, Said> {
        if self.kind == Kind::Worm {
            let w = self.worm();
            let (g, rho) = (w.lead(), 0.05f64.atan());
            let f1 = 2000.0 * torque / w.dm();
            let f2 = f1 / (g + rho).tan();
            let r = f2 * w.alpha.tan() / g.cos();
            return Ok(vec![Pull { name: word!("Worm"), around: f1, away: r, along: f2, radius: w.dm() / 2.0, middle: 0.0 }, Pull { name: word!("Worm wheel"), around: f2, away: r, along: f1, radius: w.d2() / 2.0, middle: 0.0 }]);
        }
        let g = self.meshes()?;
        let n = if self.kind == Kind::Planets { f64::from(self.planets.max(1)) } else { 1.0 };
        let one = |g: &Mesh, t: f64| { let r = g.a.db() / 2.0 / g.awt().cos(); let f = 1000.0 * t / r; (f, f * g.awt().tan(), 1000.0 * t / (g.a.d() / 2.0) * g.a.beta.tan().abs(), r) };
        let (f, a, x, r) = one(&g[0], torque / n);
        let first = Pull { name: if n > 1.0 { word!("Sun") } else { word!("Gear 1") }, around: f, away: a, along: x, radius: r, middle: self.wide[0] / 2.0 };
        if self.kind == Kind::Pair { return Ok(vec![first, Pull { name: word!("Gear 2"), radius: g[0].apart - r, middle: self.wide[1] / 2.0, ..first }]); }
        // on the sun and on the ring the planets hold each other's balance; each planet's pin takes both pushes around
        let (f3, a3, x3, r3) = one(&g[1], torque / n * f64::from(self.z[1]) / f64::from(self.z[0]));
        Ok(vec![Pull { name: word!("Sun"), ..first }, Pull { name: word!("Planet"), around: f + f3, away: (a3 - a).abs(), along: (x - x3).abs(), radius: 0.0, middle: self.wide[1] / 2.0 }, Pull { name: word!("Ring"), around: f3, away: a3, along: x3, radius: r3 + g[1].apart, middle: self.wide[2] / 2.0 }])
    }
    /// Takes up this much more room than another one: what has to be small.
    fn bulk(&self) -> f64 { match self.kind { Kind::Worm => self.apart().unwrap_or(1e9).powi(3), Kind::Pair => { let (a, b) = (f64::from(self.z[0]), f64::from(self.z[1])); self.m.powi(2) * (a * a + b * b) * self.wide[0] } Kind::Planets => self.m.powi(2) * (f64::from(self.z[2]) + 5.0).powi(2) * self.wide[0] } }
}
fn apart_of(a: &Wheel, b: &Wheel, x: f64) -> Option<f64> { apart(&Wheel { x, ..*a }, b) }

/// How two wheels share a shift so that both roots and both flanks get about the same (the line that AGMA 901 and MAAG give for reducing gears).
pub fn share(all: f64, z1: f64, z2: f64, lean: f64) -> [f64; 2] {
    let u = (z2 / z1).max(1e-3);
    let c = lean.to_radians().cos().powi(3);
    let (v, n) = (if u >= 1.0 { u } else { 1.0 / u }, (z1 * z2 / (100.0 * c * c)).ln());
    let n = if n.abs() < 0.3 { 0.3f64.copysign(n) } else { n };
    let one = all / 2.0 + (0.5 - all / 2.0) * v.ln() / n;
    // no root may be cut away
    let (za, zb) = (z1.min(z2) / c, z1.max(z2) / c);
    let least = |z: f64| (17.0 - z) / 17.0 * 0.85;
    let mut one = one.clamp(-0.5, 0.8).max(least(za));
    if all - one < least(zb).max(-0.6) { one = (all - least(zb).max(-0.6)).max(least(za)); }
    let r = [(one * 1000.0).round() / 1000.0, 0.0];
    let r = [r[0], all - r[0]];
    if z1 <= z2 { r } else { [r[1], r[0]] }
}

fn up(v: f64, step: f64) -> f64 { (v / step - 1e-9).ceil() * step }
/// A number somebody can set a machine to.
fn even(v: f64) -> f64 { if v < 20.0 { 0.5 } else if v < 200.0 { 1.0 } else { 5.0 } }

/// The smallest set that holds, and why it looks as it does.
pub fn propose(q: &Ask) -> Result<(Set, Vec<Said>), Said> {
    if !(q.torque > 0.0 && q.speed > 0.0 && q.hours > 0.0) { return Err(say!("Torque, speed and life have to be above zero")); }
    if !(q.ratio > 0.0) || !q.ratio.is_finite() { return Err(say!("The ratio has to be above zero")); }
    match q.kind { Kind::Pair => pair(q), Kind::Planets => planets(q), Kind::Worm => with_worm(q) }
}
fn holds(s: &Set, q: &Ask) -> bool { s.weigh(q, Some(0.0)).is_ok_and(|j| { let (r, f) = j.least(); j.wrong.is_empty() && r >= q.root && f >= q.flank }) }
/// The narrowest width between two at which it holds.
fn narrow(s: &mut Set, q: &Ask, lo: f64, hi: f64, set: &dyn Fn(&mut Set, f64)) -> bool {
    let (mut a, mut b) = (up(lo, 0.5), up(hi, 0.5));
    set(s, b);
    if !holds(s, q) { return false; }
    set(s, a);
    if holds(s, q) { return true; }
    while b - a > 0.5 { let m = up((a + b) / 2.0, 0.5); if m >= b { break; } set(s, m); if holds(s, q) { b = m } else { a = m } }
    b = up(b, if b > 10.0 { 1.0 } else { 0.5 });
    set(s, b);
    true
}
fn why_not(q: &Ask) -> Said {
    let (t, u) = (num(q.torque), num(q.ratio));
    match q.kind {
        Kind::Pair => say!("No pair with teeth up to module 25 holds {t} Nm with a ratio of {u}. A stronger material or several steps one after the other help"),
        Kind::Planets => say!("No planetary set with teeth up to module 25 holds {t} Nm with a ratio of {u}. A stronger material or several steps one after the other help"),
        Kind::Worm => say!("No worm with teeth up to module 25 holds {t} Nm with a ratio of {u}. A stronger material or several steps one after the other help"),
    }
}
fn modules(q: &Ask) -> impl Iterator<Item = f64> + '_ { let least = if q.of.iter().any(|s| s.kind == Of::Printed) { 1.0 } else { 0.5 }; MODULES.iter().copied().filter(move |m| *m >= least) }

fn pair(q: &Ask) -> Result<(Set, Vec<Said>), Said> {
    let fast = q.ratio < 1.0;
    let u = if fast { 1.0 / q.ratio } else { q.ratio };
    if u > 10.0 { return Err(say!("One pair can't do a ratio of {} well: the large wheel would be huge. A planetary set or a worm can, or two pairs one after the other", num(q.ratio))); }
    let hard = q.of.iter().all(|s| s.kind.is_hard() || s.kind == Of::Nitrided);
    let mut best: Option<(f64, Set)> = None;
    for small in 15..=32u32 {
        let big = (f64::from(small) * u).round() as u32;
        let off = (f64::from(big) / f64::from(small) / u - 1.0).abs();
        if off > 0.02 { continue; }
        let z = if fast { [big, small, 0] } else { [small, big, 0] };
        // teeth that meet a different partner each turn wear evenly
        let dear = 1.0 + off * 6.0 + if gcd(small, big) > 1 && u > 1.01 { 0.03 } else { 0.0 };
        for m in modules(q) {
            let mut s = Set { kind: Kind::Pair, m, z, lean: q.lean, shift: [0.0; 2], wide: [0.0; 3], play: 0.1, q: 0.0, planets: 0 };
            let none = m / q.lean.to_radians().cos() * f64::from(small + big) / 2.0;
            s.play = least_play(m, none, &q.of);
            let d1 = m * f64::from(small) / q.lean.to_radians().cos();
            let (lo, hi) = ((6.0 * m).max(if q.of.iter().any(|s| s.kind == Of::Printed) { 5.0 } else { 3.0 }), (if hard { 0.8 } else { 1.0 }) * d1);
            if hi < lo { continue; }
            let to = match q.apart {
                Some(a) => a,
                // a little shift makes strong roots; the distance is then one that can be written down
                None => { let want = apart_of(&s.wheel(small.into(), q.lean, 0.0, 1.0), &s.wheel(big.into(), -q.lean, 0.0, 1.0), 0.25).unwrap_or(none); let step = even(want); let a = up(none + 1e-6, step); if (up(want, step) - want).abs() < (a - want).abs() { up(want, step) } else { a } }
            };
            if s.bring(to).is_err() || s.shift.iter().any(|x| !(-0.6..=0.9).contains(x)) { s.shift = share(0.0, z[0].into(), z[1].into(), q.lean); if q.apart.is_some() { continue; } }
            // not even the widest of it can be better than what is found
            if best.as_ref().is_some_and(|b| { s.wide = [lo; 3]; s.bulk() * dear > b.0 }) { break; }
            if narrow(&mut s, q, lo, hi, &|s, w| s.wide = [w; 3]) {
                let c = s.bulk() * dear;
                if best.as_ref().is_none_or(|b| c < b.0) { best = Some((c, s)); }
                break;
            }
        }
    }
    let Some((_, s)) = best else { return Err(match q.apart { Some(a) => say!("No pair with its axes {} mm apart holds that. Leave the distance free, or take a stronger material", num(a)), None => why_not(q) }) };
    let j = s.judge(q)?;
    let mut why = vec![
        if (j.ratio / q.ratio - 1.0).abs() > 1e-4 { say!("{} and {} teeth give {} instead of {}, as teeth are whole", s.z[0], s.z[1], num(j.ratio), num(q.ratio)) } else { say!("{} and {} teeth give {}", s.z[0], s.z[1], num(j.ratio)) },
        say!("Module {} is the smallest compact choice that holds {} Nm for {} hours", s.m, num(q.torque), q.hours.round()),
        say!("{} mm wide: the roots hold {} times, the flanks {} times", num(s.wide[0]), num(j.least().0), num(j.least().1)),
    ];
    if gcd(s.z[0], s.z[1]) == 1 { why.push(say!("Every tooth meets every other one in time, so they wear evenly")); }
    why.push(say!("Their shape is shifted by {} and {} modules: that makes the roots of the small one thicker and the distance {} mm", num(s.shift[0]), num(s.shift[1]), num(j.apart)));
    why.push(say!("{} mm of play leave room for oil, warmth and rough teeth", s.play));
    if q.lean != 0.0 { why.push(say!("Leaning teeth run quieter, and they push along the shaft")); }
    Ok((s, why))
}
fn gcd(a: u32, b: u32) -> u32 { if b == 0 { a } else { gcd(b, a % b) } }

fn planets(q: &Ask) -> Result<(Set, Vec<Said>), Said> {
    if !(2.4..=13.0).contains(&q.ratio) { return Err(if q.ratio > 12.0 { say!("A planetary set with a ring that stands still can do ratios from 3 to 12, not {}. Put two sets one after the other, or take a worm", num(q.ratio)) } else { say!("A planetary set with a ring that stands still can do ratios from 3 to 12, not {}. Take a pair", num(q.ratio)) }); }
    let mut best: Option<(f64, Set)> = None;
    for n in if q.planets > 0 { q.planets..=q.planets } else { 3..=4 } {
        for sun in 12..=45u32 {
            let ring0 = (f64::from(sun) * (q.ratio - 1.0)).round() as i64;
            for more in -2..=2i64 {
                let ring = ring0 + more;
                if ring < 30 || (ring - i64::from(sun)) < 2 * 11 { continue; }
                let ring = ring as u32;
                let off = ((1.0 + f64::from(ring) / f64::from(sun)) / q.ratio - 1.0).abs();
                if off > 0.03 || (sun + ring) % n != 0 { continue; }
                let gap = ring - sun;
                // an odd number leaves the planet one half tooth small, and that is good for the shifts
                let planet = gap / 2;
                let dear = 1.0 + off * 6.0 + if gcd(sun, planet) > 1 { 0.02 } else { 0.0 } + if n > 3 { 0.05 } else { 0.0 };
                for m in modules(q) {
                    let mut s = Set { kind: Kind::Planets, m, z: [sun, planet, ring], lean: q.lean, shift: [0.0; 2], wide: [0.0; 3], play: 0.1, q: 0.0, planets: n };
                    let c = q.lean.to_radians().cos();
                    let none = m / c * f64::from(sun + planet) / 2.0;
                    s.play = least_play(m, none, &q.of);
                    let d1 = m * f64::from(sun) / c;
                    let (lo, hi) = ((5.0 * m).max(if q.of.iter().any(|s| s.kind == Of::Printed) { 5.0 } else { 3.0 }), 1.1 * d1);
                    if hi < lo { continue; }
                    let mid = m / c * f64::from(ring - planet) / 2.0;
                    let to = q.apart.unwrap_or((none + mid) / 2.0);
                    if s.bring(to).is_err() { continue; }
                    if s.shift[0] < 0.1 && q.apart.is_none() { let all = s.shift[0] + s.shift[1]; s.shift = [0.15f64.max(s.shift[0]), all - 0.15f64.max(s.shift[0])]; }
                    s.wide = [lo; 3];
                    if best.as_ref().is_some_and(|b| s.bulk() * dear > b.0) { break; }
                    if narrow(&mut s, q, lo, hi, &|s, w| s.wide = [w; 3]) {
                        let c = s.bulk() * dear;
                        if best.as_ref().is_none_or(|b| c < b.0) { best = Some((c, s)); }
                        break;
                    }
                }
            }
        }
    }
    let Some((_, s)) = best else { return Err(why_not(q)) };
    let j = s.judge(q)?;
    Ok((s, vec![
        say!("The ring stands still, the sun drives and the arm is driven: 1 + {} / {} = {}", s.z[2], s.z[0], num(j.ratio)),
        if s.planets == 3 { say!("Three planets share the load evenly, as three find their middle by themselves") } else { say!("{} planets share the load, a little unevenly", s.planets) },
        say!("{} + {} teeth can be divided by {}, so the planets stand at equal angles", s.z[0], s.z[2], s.planets),
        say!("Module {} and {} mm of width are the smallest that hold {} Nm for {} hours: roots {} times, flanks {} times", s.m, num(s.wide[0]), num(q.torque), q.hours.round(), num(j.least().0), num(j.least().1)),
        say!("{} mm of play leave room for oil, warmth and rough teeth", s.play),
    ]))
}

fn with_worm(q: &Ask) -> Result<(Set, Vec<Said>), Said> {
    if !(4.5..=100.0).contains(&q.ratio) { return Err(if q.ratio < 5.0 { say!("A worm can do ratios from 5 to 100, not {}. Take a pair", num(q.ratio)) } else { say!("A worm can do ratios from 5 to 100, not {}. Put two steps one after the other", num(q.ratio)) }); }
    let mut best: Option<(f64, Set)> = None;
    for z1 in 1..=6u32 {
        let z2 = (f64::from(z1) * q.ratio).round() as u32;
        if !(25..=100).contains(&z2) { continue; }
        let off = (f64::from(z2) / f64::from(z1) / q.ratio - 1.0).abs();
        if off > 0.03 { continue; }
        for thick in [8.0, 9.0, 10.0, 11.2, 12.5, 14.0, 16.0, 18.0] {
            let p = Worm::new(1.0, z1.into(), z2.into(), thick).touch(9).p * 1.05;
            for m in WORMS.iter().copied().filter(|m| *m >= if q.of.iter().any(|s| s.kind == Of::Printed) { 1.0 } else { 0.5 }) {
                let w = Worm::new(m, z1.into(), z2.into(), thick);
                let mut s = Set { kind: Kind::Worm, m, z: [z1, z2, 0], lean: 0.0, shift: [0.0; 2], wide: [up(w.long, 1.0), up(w.width, 0.5), 0.0], play: least_play(m, w.apart(), &q.of), q: thick, planets: 0 };
                let a = q.apart.unwrap_or_else(|| { let step = even(w.apart()); (w.apart() / step).round() * step });
                if s.bring(a).is_err() || s.shift[1].abs() > 0.5 { if q.apart.is_some() { continue; } s.shift[1] = 0.0; }
                if best.as_ref().is_some_and(|b| s.bulk() * 0.9 > b.0) { break; }
                if let Ok(j) = s.weigh(q, Some(p)) && j.wrong.is_empty() && { let (r, f) = j.least(); r >= q.root && f >= q.flank } {
                    // what arrives counts too: a worm that wastes half is no bargain for being small
                    let c = s.bulk() * (1.0 + off * 6.0) / j.gets;
                    if best.as_ref().is_some_and(|b| c >= b.0) { break; }
                    // looked at closely: the shift changes how they touch
                    if s.judge(q).is_ok_and(|j| { let (r, f) = j.least(); j.wrong.is_empty() && r >= q.root && f >= q.flank }) { best = Some((c, s)); break; }
                }
            }
        }
    }
    let Some((_, s)) = best else { return Err(why_not(q)) };
    let j = s.judge(q)?;
    Ok((s, vec![
        say!("{n} thread on the worm and {z} teeth on the wheel give {u}|{n} threads on the worm and {z} teeth on the wheel give {u}", n = s.z[0], z = s.z[1], u = num(j.ratio)),
        say!("{} % of the power arrives; more threads waste less but give less ratio", (j.gets * 100.0).round()),
        say!("Module {} along the worm is the smallest that holds: flanks {} times, teeth {} times", s.m, num(j.least().1), num(j.meets[0].root[1])),
        say!("The worm is {} mm thick in its middle, so that it bends less than it may", num(s.q * s.m)),
        say!("The axes are {} mm apart and stand across each other", num(j.apart)),
    ]))
}
