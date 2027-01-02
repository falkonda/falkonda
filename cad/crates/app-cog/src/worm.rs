//! A worm and its wheel: where they touch, and whether they hold, after DIN 3996 and ISO/TR 14521.
//! The places where they touch are worked out here line by line (method B of these norms), not taken from their short formulas.

use ecad_say::word;
use crate::stuff::{Kind, Stuff};
use std::f64::consts::PI;

/// The line that makes the thread: straight along the axis (ZA), or an involute, as a slanted gear has it (ZI).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form { Straight, Involute }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Worm {
    /// Module along the worm, threads, teeth of the wheel, the worm's thickness in modules, and the shift of the wheel.
    pub m: f64,
    pub z1: f64,
    pub z2: f64,
    pub q: f64,
    pub x: f64,
    /// Pressure angle across the thread, in radians.
    pub alpha: f64,
    /// Width of the wheel and length of the thread, in mm.
    pub width: f64,
    pub long: f64,
    pub form: Form,
    /// How much thinner than half a pitch the thread and the wheel's teeth are along the worm, in mm.
    pub thin: [f64; 2],
}
impl Worm {
    pub fn new(m: f64, z1: f64, z2: f64, q: f64) -> Worm {
        let w = Worm { m, z1, z2, q, x: 0.0, alpha: 20f64.to_radians(), width: 0.0, long: 0.0, form: Form::Straight, thin: [0.0; 2] };
        // as wide as the tips of the worm are seen from the wheel, and as long as the wheel's teeth reach
        let width = 2.0 * m * (q + 1.0).sqrt();
        let long = 2.0 * (w.m * z2 / 2.0 + m).powi(2) - 2.0 * (w.m * z2 / 2.0 - m).powi(2);
        Worm { width, long: long.sqrt() + 2.0 * m, ..w }
    }
    pub fn dm(&self) -> f64 { self.q * self.m }
    pub fn d2(&self) -> f64 { self.z2 * self.m }
    pub fn apart(&self) -> f64 { (self.dm() + self.d2()) / 2.0 + self.x * self.m }
    /// How steep the thread is, in radians.
    pub fn lead(&self) -> f64 { (self.z1 / self.q).atan() }
    pub fn mn(&self) -> f64 { self.m * self.lead().cos() }
    pub fn tip(&self) -> f64 { self.dm() + 2.0 * self.m }
    pub fn root(&self) -> f64 { self.dm() - 2.4 * self.m }
    pub fn tip2(&self) -> f64 { self.d2() + 2.0 * self.m * (1.0 + self.x) }
    pub fn root2(&self) -> f64 { self.d2() - 2.0 * self.m * (1.2 - self.x) }
    /// The widest the wheel gets at its sides.
    pub fn outer(&self) -> f64 { self.tip2() + self.m }
    pub fn ratio(&self) -> f64 { self.z2 / self.z1 }
    /// The thread's side along the axis: where it is at a distance from the axis, and how fast that changes. 0 at the reference circle.
    pub fn side(&self, r: f64) -> (f64, f64) {
        match self.form {
            Form::Straight => { let t = (self.alpha.tan() / self.lead().cos()).abs(); (-(r - self.dm() / 2.0) * t, -t) }
            Form::Involute => {
                let p = self.m * self.z1 / 2.0;
                let steep = (self.lead().cos() * self.alpha.cos()).acos();
                let rb = p / steep.tan();
                let f = |r: f64| { let k = (r / rb).max(1.0); (k * k - 1.0).sqrt() - (1.0 / k).acos() };
                (-(f(r) - f(self.dm() / 2.0)) * p, -p * ((r / rb).powi(2) - 1.0).max(0.0).sqrt() / r)
            }
        }
    }
    /// The thread cut flat beside its axis, `y` away from it: where its side is at a depth toward the wheel, and how fast that changes.
    pub fn cut(&self, y: f64, z: f64) -> (f64, f64) {
        let p = self.m * self.z1 / 2.0;
        let r = y.hypot(z);
        let (x, dx) = self.side(r);
        (x + p * y.atan2(z), dx * z / r - p * y / (r * r))
    }
    /// How far the wheel reaches toward the worm, as a depth from the worm's axis.
    pub fn throat(&self, y: f64) -> f64 {
        let a = self.apart();
        let rk = a - self.tip2() / 2.0;
        (if y.abs() < rk { (rk * rk - y * y).sqrt() } else { 0.0 }).max(a - self.outer() / 2.0)
    }

    /// Where both touch: mean of the pressure they would have, as the norm's number p*, and how far the lines reach. `n`: how finely.
    pub fn touch(&self, n: usize) -> Touch {
        // the ends of the lines fall between two planes: what is missing halves when there are twice as many
        let (half, all) = (self.lines(n / 2), self.lines(n));
        let on = |a: f64, b: f64| (2.0 * b - a).clamp(0.8 * b, 1.25 * b);
        Touch { p: on(half.p, all.p), lines: on(half.lines, all.lines) }
    }
    fn lines(&self, n: usize) -> Touch {
        let (a, r2) = (self.apart(), self.d2() / 2.0);
        let zp = a - r2;
        let pitch = PI * self.m;
        let (gamma, r1) = (self.lead(), self.tip() / 2.0);
        // for every plane: the depths, and where the thread then stands
        let planes: Vec<(f64, Vec<[f64; 4]>)> = (0..n).map(|i| {
            let y = self.width * ((i as f64 + 0.5) / n as f64 - 0.5);
            let (lo, hi) = (self.throat(y), (r1 * r1 - y * y).max(0.0).sqrt());
            // only where there is a wheel: a flank that leans hardly any more would touch far outside of it
            let v: Vec<[f64; 4]> = if hi <= lo { vec![] } else { (0..=60).map(|k| { let z = lo + (hi - lo) * k as f64 / 60.0; let (x, s) = self.cut(y, z); let xc = (zp - z) / s; [z, xc - x, xc, s] }).collect() };
            let v = v.into_iter().filter(|v| v[3].abs() > 1e-6 && v[2].hypot(a - v[0]) <= self.outer() / 2.0).collect();
            (y, v)
        }).collect();
        let (mut sum, mut lines, mut most) = (0.0, 0.0, 0.0f64);
        let steps = 24;
        let all = planes.iter().flat_map(|p| p.1.iter().map(|v| v[1]));
        let (min, max) = all.fold((f64::INFINITY, f64::NEG_INFINITY), |s, v| (s.0.min(v), s.1.max(v)));
        for k in 0..steps {
            let at = pitch * k as f64 / steps as f64;
            let (mut long, mut dense) = (0.0, 0.0);
            let (from, to) = (((min - at) / pitch).ceil() as i64, ((max - at) / pitch).floor() as i64);
            for t in from..=to {
                let want = at + t as f64 * pitch;
                let mut last: Option<[f64; 4]> = None;
                for (y, v) in &planes {
                    let spot = v.windows(2).find(|w| (w[0][1] - want) * (w[1][1] - want) <= 0.0 && w[0][1] != w[1][1]).map(|w| {
                        let f = (want - w[0][1]) / (w[1][1] - w[0][1]);
                        let g = |i: usize| w[0][i] + (w[1][i] - w[0][i]) * f;
                        [g(2), *y, g(0), g(3)]
                    });
                    if let (Some(p), Some(q)) = (last, spot) {
                        let d = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
                        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                        let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, (p[2] + q[2]) / 2.0];
                        if let Some(c) = self.curve(m, d, l, zp, r2) { long += l; dense += c * l; }
                    }
                    last = spot;
                }
            }
            if long > 0.0 { sum += dense / long / long; lines += long; most = most.max(long); }
        }
        let (mean, lines) = (sum / steps as f64, lines / steps as f64);
        // the force across the flank for a torque on the wheel
        let across = 1.0 / (r2 * self.alpha.cos() * gamma.cos());
        Touch { p: PI * a.powi(3) / 32.0 * across * mean, lines }
    }
    /// How sharply both are curved against each other, across the line on which they touch, in 1/mm.
    fn curve(&self, m: [f64; 3], d: [f64; 3], l: f64, zp: f64, r2: f64) -> Option<f64> {
        let (y, z) = (m[1], m[2]);
        let (_, s) = self.cut(y, z);
        let h = 1e-3;
        let bend = (self.cut(y, z + h).1 - self.cut(y, z - h).1) / (2.0 * h);
        // in the plane: the way along the flank, and across it toward the wheel
        let k = s.hypot(1.0);
        let along = [s / k, 1.0 / k];
        let mut norm = [1.0 / k, -s / k];
        if norm[1] < 0.0 { norm = [-norm[0], -norm[1]]; }
        let c = m[0] * norm[0] + (z - zp) * norm[1];
        // the thread's own curve there
        let own = bend / k.powi(3) * if norm[0] > 0.0 { 1.0 } else { -1.0 };
        let sin = norm[1];
        // Euler and Savary: the centre of the one gives the centre of the other
       
        let first = if own.abs() < 1e-12 { 0.0 } else { let centre = c + 1.0 / own; if centre.abs() < 1e-9 { return None; } 1.0 / centre };
        let second = first + 1.0 / (r2 * sin);
        if second.abs() < 1e-12 { return None; }
        let between = 1.0 / (1.0 / second - c) - own;
        // from the plane to the true direction across the line
        let e = (self.cut(y + h, z).0 - self.cut(y - h, z).0) / (2.0 * h);
        let full = (1.0 + s * s + e * e).sqrt();
        let lean = k / full;
        let dir = [d[0] / l, d[2] / l];
        let cos = dir[0] * along[0] + dir[1] * along[1];
        let sin2 = (1.0 - cos * cos).max(1e-4);
        let r = (between * lean / sin2).abs();
        r.is_finite().then_some(r)
    }
}
/// The plain sum over the lines after Hertz, with every place left out that lies outside of the wheel, gives the three values published for
/// straight and involute threads within 5 %.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Touch { /** The norm's number for the pressure. */ pub p: f64, /** How long the lines are together, in mm. */ pub lines: f64 }

/// The oil a worm runs in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Oil { Mineral, Pao, Glycol, Grease }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duty {
    /// On the wheel, in Nm; the worm's speed in 1/min.
    pub torque: f64,
    pub speed: f64,
    pub hours: f64,
    pub rough: f64,
    pub oil: Oil,
    /// Roughness Ra of the worm's thread, in µm.
    pub ra: f64,
    /// From one bearing of the worm to the other, in mm. 0: one and a half times the distance of the axes.
    pub bearings: f64,
    /// How much of each tooth of the wheel may be rubbed off before it is counted as done, along the worm in modules. The norm allows 0.3.
    pub worn: f64,
    pub air: f64,
}
impl Default for Duty { fn default() -> Duty { Duty { torque: 10.0, speed: 1500.0, hours: 5000.0, rough: 1.0, oil: Oil::Glycol, ra: 0.5, bearings: 0.0, worn: 0.3, air: 20.0 } } }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Found {
    pub slide: f64,
    pub p: f64,
    pub press: f64,
    pub press_may: f64,
    pub flank: f64,
    pub shear: f64,
    pub shear_may: f64,
    pub root: f64,
    pub bow: f64,
    pub bow_may: f64,
    pub shaft: f64,
    /// Friction, how much of the power arrives with the worm driving, and with the wheel driving (0: it locks itself).
    pub mu: f64,
    pub gets: f64,
    pub back: f64,
    /// On the worm, in Nm, and the force around the wheel in N.
    pub torque1: f64,
    pub force: f64,
    pub turns: f64,
}

/// What a wheel stands for: pressure and shear at its root in N/mm², and how it rubs against steel.
pub fn limits(s: &Stuff) -> Option<(f64, f64, f64)> {
    Some(match s.key { "CuSn12Ni" => (520.0, 90.0, 0.95), "CuSn12" => (425.0, 82.0, 1.0), "CuAl10" => (550.0, 128.0, 1.1), _ if matches!(s.kind, Kind::Cast | Kind::Nodular) => (if s.kind == Kind::Cast { 350.0 } else { 490.0 }, if s.kind == Kind::Cast { 70.0 } else { 115.0 }, if s.kind == Kind::Cast { 1.05 } else { 1.05 }), _ if s.kind.is_plastic() => (s.press * 1.1, s.bend * 1.2, 1.3), _ => return None })
}
/// What a wheel can be made of, beside plastics and cast iron.
pub const BRONZES: &[Stuff] = &[
    Stuff { key: "CuSn12Ni", name: word!("Bronze CuSn12Ni2, spun"), kind: Kind::Cast, bend: 90.0, press: 520.0, hard: 95.0, yields: 180.0, stiff: 98_100.0, cross: 0.35, dense: 8.7, warm: 0.0 },
    Stuff { key: "CuSn12", name: word!("Bronze CuSn12, spun"), kind: Kind::Cast, bend: 82.0, press: 425.0, hard: 90.0, yields: 150.0, stiff: 88_300.0, cross: 0.35, dense: 8.7, warm: 0.0 },
];
pub fn find(key: &str) -> Option<&'static Stuff> { BRONZES.iter().chain(crate::stuff::ALL).find(|s| s.key == key) }

pub fn check(w: &Worm, worm: &Stuff, wheel: &Stuff, d: &Duty) -> Option<Found> { check_by(w, worm, wheel, d, w.touch(61).p) }
/// The same where the number for the pressure is known: it stays when a set only gets larger.
pub fn check_by(w: &Worm, worm: &Stuff, wheel: &Stuff, d: &Duty, p: f64) -> Option<Found> {
    let (hlim, tlim, rub) = limits(wheel)?;
    let plastic = wheel.kind.is_plastic() || worm.kind.is_plastic();
    let t2 = d.torque * d.rough;
    let (a, gamma) = (w.apart(), w.lead());
    let mut f = Found { slide: w.dm() * d.speed / (19_098.0 * gamma.cos()), ..Found::default() };
    f.p = p;
    let ered = 2.0 / ((1.0 - worm.cross.powi(2)) / worm.stiff + (1.0 - wheel.cross.powi(2)) / wheel.stiff);
    f.press = 4.0 / PI * (f.p * t2 * 1000.0 * ered / a.powi(3)).sqrt();
    f.turns = 60.0 * d.speed / w.ratio() * d.hours;
    let life = (25_000.0 / d.hours.max(1.0)).powf(1.0 / 6.0).min(1.6);
    let quick = (5.0 / (4.0 + f.slide)).sqrt();
    let size = (3000.0 / (2900.0 + a)).sqrt();
    let oil = if matches!(d.oil, Oil::Glycol) { 1.0 } else { 0.89 };
    let ratio = (w.ratio() / 20.5).min(1.0).powf(1.0 / 6.0);
    // a plastic gets weaker with the number of turns, not with the hours
    f.press_may = if plastic { let s = if wheel.kind.is_plastic() { wheel } else { worm }; s.press * 1.1 * (1e7 / f.turns.max(1e4)).powf(0.1) * quick } else { hlim * life * quick * size * oil * ratio };
    f.flank = f.press_may / f.press;
    f.force = 2000.0 * t2 / w.d2();
    // the thinnest place of a tooth of the wheel, sheared off
    let thick = 1.06 * (w.m * PI / 2.0 - w.thin[1] - d.worn * w.m + (w.d2() - w.root2()) * w.alpha.tan() / gamma.cos());
    f.shear = f.force / (w.width * w.m) * 0.5 * (2.9 * w.m / thick) / gamma.cos();
    f.shear_may = tlim * if plastic { (1e7 / f.turns.max(1e4)).powf(0.1) } else { (3e6 / f.turns.max(1e5)).powf(0.16).max(1.0) };
    f.root = f.shear_may / f.shear;
    let v = f.slide;
    let base = match d.oil { Oil::Mineral => (0.033 + 0.0079 / (v + 0.2).powf(1.87)).min(0.1), Oil::Pao => (0.027 + 0.0056 / (v + 0.15).powf(1.63)).min(0.096), Oil::Glycol => (0.024 + 0.0032 / (v + 0.1).powf(1.71)).min(0.094), Oil::Grease => (0.05 + 0.02 / (v + 0.2)).min(0.14) };
    f.mu = base * (100.0 / a).sqrt().clamp(0.9, 1.6) * (d.ra / 0.5).powf(0.25) * rub;
    let rho = f.mu.atan();
    f.gets = gamma.tan() / (gamma + rho).tan();
    f.back = ((gamma - rho).tan() / gamma.tan()).max(0.0);
    f.torque1 = t2 / (w.ratio() * f.gets);
    // how far the worm bows between its bearings
    let l = if d.bearings > 0.0 { d.bearings } else { 1.5 * a };
    let side = f.force * ((gamma + rho).tan().powi(2) + w.alpha.tan().powi(2) / gamma.cos().powi(2)).sqrt();
    f.bow = side * l.powi(3) / (48.0 * worm.stiff * PI * (1.1 * w.root()).powi(4) / 64.0);
    f.bow_may = 0.04 * w.m.sqrt();
    f.shaft = f.bow_may / f.bow;
    Some(f)
}
