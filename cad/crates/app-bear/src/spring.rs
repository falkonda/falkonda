//! Springs of round wire, wound cold: pushed (EN 13906-1), pulled (EN 13906-2) and twisted (EN 13906-3). The swinging load is judged after
//! Zimmerli and Gerber, as Shigley does, because the lines of the norm are only drawn and not written as numbers.
use ecad_say::word;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wire {
    pub key: &'static str,
    pub name: &'static str,
    /// Its strength at width d, N/mm²: either a − b·lg d (EN 10270-1, annex) or a / d^m (Shigley, table 10-4). `bands`: up to which width each holds.
    pub law: Law,
    pub from: f64,
    pub to: f64,
    pub shear: f64,
    pub stiff: f64,
    pub dense: f64,
    /// The share of its strength that it bears in shear when it is pressed flat, and in bending.
    pub twists: f64,
    pub bends: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Law { Log(f64, f64), Power(&'static [(f64, f64, f64)]) }
const fn log(key: &'static str, name: &'static str, a: f64, b: f64, from: f64, to: f64) -> Wire { Wire { key, name, law: Law::Log(a, b), from, to, shear: 81_500.0, stiff: 206_000.0, dense: 7.85, twists: 0.56, bends: 0.70 } }
pub const WIRES: &[Wire] = &[
    log("SL", word!("Spring steel SL (EN 10270-1), for light loads"), 1720.0, 660.0, 1.0, 10.0),
    log("SM", word!("Spring steel SM (EN 10270-1)"), 1980.0, 740.0, 0.3, 20.0),
    log("SH", word!("Spring steel SH/DH (EN 10270-1), strong"), 2220.0, 820.0, 0.3, 20.0),
    Wire { key: "OQT", name: word!("Oil-tempered spring steel"), law: Law::Power(&[(12.7, 1855.0, 0.187)]), from: 0.5, to: 12.7, shear: 77_200.0, stiff: 200_000.0, dense: 7.85, twists: 0.50, bends: 0.75 },
    Wire { key: "CrSi", name: word!("Chrome-silicon valve spring steel"), law: Law::Power(&[(9.5, 1974.0, 0.108)]), from: 1.6, to: 9.5, shear: 77_200.0, stiff: 203_400.0, dense: 7.85, twists: 0.56, bends: 0.75 },
    Wire { key: "1.4310", name: word!("Stainless spring steel 1.4310 (302)"), law: Law::Power(&[(2.5, 1867.0, 0.146), (5.0, 2065.0, 0.263), (10.0, 2911.0, 0.478)]), from: 0.3, to: 10.0, shear: 70_000.0, stiff: 185_000.0, dense: 7.9, twists: 0.48, bends: 0.65 },
    Wire { key: "CuSn6", name: word!("Spring bronze CuSn6"), law: Law::Power(&[(0.6, 1000.0, 0.0), (2.0, 913.0, 0.028), (7.5, 932.0, 0.064)]), from: 0.1, to: 7.5, shear: 42_000.0, stiff: 115_000.0, dense: 8.73, twists: 0.45, bends: 0.65 },
];
pub fn wire(key: &str) -> Option<&'static Wire> { WIRES.iter().find(|w| w.key == key) }
impl Wire {
    pub fn breaks(&self, d: f64) -> f64 { match self.law { Law::Log(a, b) => a - b * d.log10(), Law::Power(l) => { let (_, a, m) = l.iter().find(|r| d <= r.0 + 1e-9).unwrap_or(&l[l.len() - 1]); a / d.powf(*m) } } }
}
/// Widths of wire one can buy (EN 10270-1).
pub const WIDTHS: &[f64] = &[0.3, 0.32, 0.36, 0.4, 0.45, 0.5, 0.56, 0.6, 0.63, 0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.25, 1.4, 1.5, 1.6, 1.8, 2.0, 2.2, 2.25, 2.5, 2.8, 3.0, 3.2, 3.5, 3.6, 4.0, 4.5, 5.0, 5.5, 5.6, 6.0, 6.3, 7.0, 7.5, 8.0, 9.0, 10.0, 11.0, 12.0];

/// The peak on the inside of the coil in shear (Bergsträsser, EN 13906-1 (8)), and in bending for a twisted spring (Shigley 10-43).
pub fn bow(c: f64) -> f64 { (c + 0.5) / (c - 0.75) }
pub fn bow_bent(c: f64) -> f64 { (4.0 * c * c - c - 1.0) / (4.0 * c * (c - 1.0)) }

/// The ends of one that is pushed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends { /** The last turn lies flat and is ground. */ Ground, /** The last turn lies flat. */ Closed, /** Cut off as it is wound. */ Open }
/// How it stands: what its length counts against toppling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands { /** Both ends flat between faces that stay parallel. */ Flat, /** One end flat, the other on a pivot. */ Half, /** Both on pivots. */ Pivots, /** In a tube or on a rod. */ Led }
impl Stands { pub fn counts(self) -> f64 { match self { Stands::Flat => 0.5, Stands::Half => 0.707, Stands::Pivots => 1.0, Stands::Led => 0.0 } } }

/// One that is pushed: wire, middle width, turns that work, and its length when nothing pushes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push { pub d: f64, pub middle: f64, pub turns: f64, pub free: f64, pub ends: Ends }
/// What it has to do: two forces or lengths, how often, how it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Work { pub low: f64, pub high: f64, pub often: f64, pub stands: Stands, pub peened: bool }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pushed {
    /// N for a mm.
    pub rate: f64,
    pub index: f64,
    /// Pressed flat, and the shortest it may get while it works.
    pub flat: f64,
    pub least: f64,
    /// Lengths under both forces, and the force that presses it flat.
    pub at: (f64, f64),
    pub flat_force: f64,
    /// Stress without the peak while it stands still: under the high force and when it is flat; what it may be.
    pub stress: f64,
    pub flat_stress: f64,
    pub may: f64,
    /// With the peak: the swing and its middle, and how safe it is for ever.
    pub swing: f64,
    pub mean: f64,
    pub safe: f64,
    pub safe_flat: f64,
    pub safe_endless: f64,
    /// As long as it may be before it topples to the side, and the length at which it does. Infinite: never.
    pub topples: Option<f64>,
    /// How often a second it rings by itself.
    pub rings: f64,
    pub mass: f64,
    pub breaks: f64,
}
/// How much a steel spring swings for ever: half the swing and its middle (Zimmerli, in Shigley 10-28), N/mm², from tests up to 9.5 mm.
fn zimmerli(peened: bool) -> (f64, f64) { if peened { (398.0, 534.0) } else { (241.0, 379.0) } }
/// The factor left for a swing `a` around `m`, by Gerber's bow through Zimmerli's point. `su`: what the wire breaks at in shear.
fn gerber(a: f64, m: f64, su: f64, peened: bool, share: f64) -> f64 {
    let (za, zm) = zimmerli(peened);
    let se = za * share / (1.0 - (zm * share / su).powi(2)).max(0.05);
    if a <= 0.0 { return f64::INFINITY; }
    if m <= 0.0 { return se / a; }
    0.5 * (su / m).powi(2) * a / se * (-1.0 + (1.0 + (2.0 * m * se / (su * a)).powi(2)).sqrt())
}
/// More swing is allowed where it swings less often than ten million times: a straight line in logarithms from a thousand times with 0.7 of what it breaks at.
fn often(n: f64, endless: f64, a: f64, m: f64, su: f64) -> f64 {
    if n >= 1e7 || !endless.is_finite() { return endless; }
    let soon = 1.0 / (a / (0.7 * su) + m / su).max(1e-12);
    if n <= 1e3 { return soon.max(endless); }
    let t = (n.log10() - 3.0) / 4.0;
    (soon.max(endless).ln() * (1.0 - t) + endless.ln() * t).exp()
}

impl Push {
    pub fn index(&self) -> f64 { self.middle / self.d }
    pub fn all_turns(&self) -> f64 { self.turns + if self.ends == Ends::Open { 0.0 } else { 2.0 } }
    pub fn flat(&self) -> f64 { self.d * match self.ends { Ends::Ground => self.all_turns(), Ends::Closed => self.all_turns() + 1.0, Ends::Open => self.turns + 1.0 } }
    /// The gaps that stay open while it works, all together (EN 13906-1 (17)).
    pub fn gaps(&self) -> f64 { (0.0015 * self.middle * self.middle / self.d + 0.1 * self.d) * self.turns }
    pub fn check(&self, w: &Wire, k: &Work) -> Pushed {
        let (d, m) = (self.d, self.middle);
        let c = self.index();
        let rate = w.shear * d.powi(4) / (8.0 * m.powi(3) * self.turns);
        let plain = |f: f64| 8.0 * f * m / (PI * d.powi(3));
        let breaks = w.breaks(d);
        let may = w.twists * breaks;
        let (flat, flat_force) = (self.flat(), rate * (self.free - self.flat()));
        let (a, mid) = ((k.high - k.low).abs() / 2.0, (k.high + k.low) / 2.0);
        let (swing, mean) = (bow(c) * plain(a), bow(c) * plain(mid));
        let ratio = 1.0 - w.shear / w.stiff;
        let nu = k.stands.counts();
        let topples = if nu == 0.0 { None } else {
            let x = ratio / (0.5 + w.shear / w.stiff) * (PI * m / (nu * self.free)).powi(2);
            (x <= 1.0).then(|| self.free * (1.0 - 0.5 / ratio * (1.0 - (1.0 - x).sqrt())))
        };
        let wire = PI * m * self.all_turns();
        let (stress, flat_stress) = (plain(k.high), plain(flat_force));
        let su = 0.67 * breaks;
        // other metals than steel swing less: by their strength against that of a steel of the same width
        let share = if w.stiff > 180_000.0 { 1.0 } else { breaks / 1700.0 };
        Pushed { rate, index: c, flat, least: flat + self.gaps(), at: (self.free - k.low / rate, self.free - k.high / rate), flat_force, stress, flat_stress, may, swing, mean, safe: may / stress.max(1e-12), safe_flat: may / flat_stress.max(1e-12),
            safe_endless: often(k.often, gerber(swing, mean, su, k.peened, share), swing, mean, su), topples, rings: 1000.0 * d / (2.0 * PI * self.turns * m * m) * (w.shear / (2.0 * w.dense * 1e-3)).sqrt(), mass: wire * PI / 4.0 * d * d * w.dense * 1e-6, breaks }
    }
}
impl Pushed {
    pub fn holds(&self, k: &Work) -> bool { self.safe_flat >= 1.0 && self.at.1 >= self.least && self.topples.is_none_or(|t| t < self.at.1) && (k.often < 1e4 || self.safe_endless >= 1.2) && (4.0..=20.0).contains(&self.index) }
}
/// What is asked of a new spring that is pushed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Want { pub work: Work, /** How much shorter it gets from the low force to the high one. */ pub travel: f64, /** It has to fit into a tube of that width and over a rod of that one; 0: no matter. */ pub tube: f64, pub rod: f64, /** Its length under the high force; 0: no matter. */ pub length: f64, pub ends: Ends }
/// The lightest spring that does it. Widths of 4 to 16 wires; turns from two on, in quarters.
pub fn pick_push(w: &Wire, q: &Want) -> Option<(Push, Pushed)> {
    let rate = (q.work.high - q.work.low) / q.travel;
    if rate <= 0.0 || !rate.is_finite() { return None; }
    let mut best: Option<(Push, Pushed)> = None;
    for &d in WIDTHS.iter().filter(|d| **d >= w.from && **d <= w.to) {
        for i in 16..=64 {
            let middle = round(d * f64::from(i) / 4.0);
            // room to grow thicker when it is pressed, and to slide
            if q.tube > 0.0 && (middle + d) * 1.03 > q.tube || q.rod > 0.0 && (middle - d) * 0.97 < q.rod { continue; }
            let turns = (w.shear * d.powi(4) / (8.0 * middle.powi(3) * rate) * 4.0).round() / 4.0;
            if !(2.0..=60.0).contains(&turns) { continue; }
            let real = w.shear * d.powi(4) / (8.0 * middle.powi(3) * turns);
            let bare = Push { d, middle, turns, free: 0.0, ends: q.ends };
            let sag = q.work.high / real;
            let least = bare.flat() + bare.gaps() + sag;
            let free = if q.length > 0.0 { q.length + sag } else { (least * 2.0).ceil() / 2.0 };
            if free + 1e-6 < least { continue; }
            let p = Push { free, ..bare };
            let f = p.check(w, &q.work);
            if f.holds(&q.work) && (f.rate / rate - 1.0).abs() < 0.05 && best.as_ref().is_none_or(|b| f.mass < b.1.mass) { best = Some((p, f)); }
        }
    }
    best
}
fn round(x: f64) -> f64 { if x < 10.0 { (x * 10.0).round() / 10.0 } else { (x * 2.0).round() / 2.0 } }

/// One that is pulled: `turns` of its body, wound so tight that `start` has to pull before it opens. The hooks are bent to half a turn of the
/// same width; `hook`: the sharper round where a hook leaves the body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pull { pub d: f64, pub middle: f64, pub turns: f64, pub start: f64, pub hook: f64 }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulled {
    pub rate: f64,
    pub index: f64,
    /// Turns that work, hooks included (Shigley 10-40), its body and its length between the insides of the hooks.
    pub turns: f64,
    pub body: f64,
    pub free: f64,
    pub at: (f64, f64),
    /// Stress from winding, and as much as one may wind in.
    pub wound: f64,
    pub wound_may: (f64, f64),
    pub stress: f64,
    pub may: f64,
    /// Bending and shear in the hook.
    pub hook: f64,
    pub hook_may: f64,
    pub hook_shear: f64,
    pub safe: f64,
    pub safe_hook: f64,
    pub safe_endless: f64,
    pub mass: f64,
    pub breaks: f64,
}
impl Pull {
    pub fn check(&self, w: &Wire, k: &Work) -> Pulled {
        let (d, m) = (self.d, self.middle);
        let c = m / d;
        let turns = self.turns + w.shear / w.stiff;
        let rate = w.shear * d.powi(4) / (8.0 * m.powi(3) * turns);
        let peak = |f: f64| bow(c) * 8.0 * f * m / (PI * d.powi(3));
        let breaks = w.breaks(d);
        let may = 0.45 * breaks;
        let hook_may = 0.75 * breaks;
        // the hook where it is bent, and where it leaves the body (10-34, 10-36)
        let ka = (4.0 * c * c - c - 1.0) / (4.0 * c * (c - 1.0));
        let hook = k.high * (ka * 16.0 * m / (PI * d.powi(3)) + 4.0 / (PI * d * d));
        let c2 = 2.0 * self.hook / d;
        let kb = (4.0 * c2 - 1.0) / (4.0 * c2 - 4.0).max(0.1);
        let hook_shear = kb * 8.0 * k.high * m / (PI * d.powi(3));
        let (a, mid) = ((k.high - k.low).abs() / 2.0, (k.high + k.low) / 2.0);
        let body = d * (self.turns + 1.0);
        let free = 2.0 * (m - d) + body;
        let sag = |f: f64| ((f - self.start) / rate).max(0.0);
        let stress = peak(k.high);
        let su = 0.67 * breaks;
        let share = if w.stiff > 180_000.0 { 1.0 } else { breaks / 1700.0 };
        let coil = often(k.often, gerber(peak(a), peak(mid), su, k.peened, share), peak(a), peak(mid), su);
        // the hook bends: 1/0.577 of what the wire bears in shear
        let bend = |f: f64| hook / k.high.max(1e-12) * f;
        let (za, zm) = zimmerli(false);
        let se = za * share / (1.0 - (zm * share / su).powi(2)).max(0.05) / 0.577;
        let (ha, hm) = (bend(a), bend(mid));
        let h = if ha <= 0.0 { f64::INFINITY } else { 0.5 * (breaks / hm.max(1e-9)).powi(2) * ha / se * (-1.0 + (1.0 + (2.0 * hm * se / (breaks * ha)).powi(2)).sqrt()) };
        let h = often(k.often, h, ha, hm, breaks);
        let wound = 8.0 * self.start * m / (PI * d.powi(3));
        // 10-41, in N/mm²: the middle and its spread
        let best = 231.0 / (0.105 * c).exp();
        let spread = 6.9 * (4.0 - (c - 3.0) / 6.5);
        Pulled { rate, index: c, turns, body, free, at: (free + sag(k.low), free + sag(k.high)), wound, wound_may: (best - spread, best + spread), stress, may, hook, hook_may, hook_shear, safe: may / stress.max(1e-12), safe_hook: (hook_may / hook.max(1e-12)).min(0.4 / 0.45 * may / hook_shear.max(1e-12)),
            safe_endless: coil.min(h), mass: PI * m * (self.turns + 2.0) * PI / 4.0 * d * d * w.dense * 1e-6, breaks }
    }
}
impl Pulled { pub fn holds(&self, k: &Work) -> bool { self.safe >= 1.0 && self.safe_hook >= 1.0 && (k.often < 1e4 || self.safe_endless >= 1.2) && (4.0..=16.0).contains(&self.index) } }
/// The lightest that pulls with both forces over that travel. `tube`: it has to fit through there. `length`: between its hooks when nothing pulls, at most.
pub fn pick_pull(w: &Wire, q: &Want) -> Option<(Pull, Pulled)> {
    let rate = (q.work.high - q.work.low) / q.travel;
    if rate <= 0.0 || !rate.is_finite() { return None; }
    let mut best: Option<(Pull, Pulled)> = None;
    for &d in WIDTHS.iter().filter(|d| **d >= w.from && **d <= w.to) {
        for i in 16..=56 {
            let middle = round(d * f64::from(i) / 4.0);
            if q.tube > 0.0 && (middle + d) * 1.02 > q.tube { continue; }
            let c = middle / d;
            let turns = ((w.shear * d.powi(4) / (8.0 * middle.powi(3) * rate) - w.shear / w.stiff) * 2.0).round() / 2.0;
            if !(3.0..=300.0).contains(&turns) { continue; }
            // wound in the middle of what one can wind in, but it has to open under the low force
            let start = (231.0 / (0.105 * c).exp() * PI * d.powi(3) / (8.0 * middle)).min(0.85 * q.work.low);
            let p = Pull { d, middle, turns, start: (start * 100.0).floor() / 100.0, hook: middle / 4.0 };
            let f = p.check(w, &q.work);
            if f.holds(&q.work) && (q.length <= 0.0 || f.free <= q.length) && (f.rate / rate - 1.0).abs() < 0.05 && best.as_ref().is_none_or(|b| f.mass < b.1.mass) { best = Some((p, f)); }
        }
    }
    best
}

/// One that is twisted: the turns of its body, and how long both legs are from the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Twist { pub d: f64, pub middle: f64, pub turns: f64, pub legs: (f64, f64) }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Twisted {
    /// Nmm for a degree.
    pub rate: f64,
    pub index: f64,
    /// Turns that work, legs included (Shigley 10-46).
    pub turns: f64,
    /// Degrees under both twists.
    pub at: (f64, f64),
    pub stress: f64,
    pub may: f64,
    pub safe: f64,
    pub safe_endless: f64,
    /// How wide it is inside when it is twisted all the way: a rod has to be thinner.
    pub inside: f64,
    pub body: f64,
    pub mass: f64,
    pub breaks: f64,
}
/// Twist for one turn of the whole spring, Nmm: E·d⁴/(k·D·n). 10.19 is the bare sum (EN 13906-3), 10.8 what springs really do because turns rub.
pub const RUBS: f64 = 10.8;
impl Twist {
    /// `k`: low and high are twists in Nmm here.
    pub fn check(&self, w: &Wire, k: &Work) -> Twisted {
        let (d, m) = (self.d, self.middle);
        let c = m / d;
        let turns = self.turns + (self.legs.0 + self.legs.1) / (3.0 * PI * m);
        let a_turn = w.stiff * d.powi(4) / (RUBS * m * turns);
        let bend = |t: f64| bow_bent(c) * 32.0 * t / (PI * d.powi(3));
        let breaks = w.breaks(d);
        let may = w.bends * breaks;
        let (a, mid) = ((k.high - k.low).abs() / 2.0, (k.high + k.low) / 2.0);
        let stress = bend(k.high);
        let share = if w.stiff > 180_000.0 { 1.0 } else { breaks / 1700.0 };
        // from the same tests in shear, as Shigley 10-58
        let (za, zm) = zimmerli(k.peened);
        let (sa, sm) = (za * share / 0.577, zm * share / 0.577);
        let se = sa / (1.0 - (sm / breaks).powi(2)).max(0.05);
        let (ba, bm) = (bend(a), bend(mid));
        let e = if ba <= 0.0 { f64::INFINITY } else { 0.5 * (breaks / bm.max(1e-9)).powi(2) * ba / se * (-1.0 + (1.0 + (2.0 * bm * se / (breaks * ba)).powi(2)).sqrt()) };
        let turned = k.high / a_turn;
        let inside = self.turns * m / (self.turns + turned) - d;
        let body = d * (self.turns + 1.0 + turned);
        Twisted { rate: a_turn / 360.0, index: c, turns, at: (k.low / a_turn * 360.0, k.high / a_turn * 360.0), stress, may, safe: may / stress.max(1e-12), safe_endless: often(k.often, e, ba, bm, breaks), inside, body,
            mass: (PI * m * self.turns + self.legs.0 + self.legs.1) * PI / 4.0 * d * d * w.dense * 1e-6, breaks }
    }
}
impl Twisted { pub fn holds(&self, k: &Work, rod: f64) -> bool { self.safe >= 1.0 && (rod <= 0.0 || self.inside > rod * 1.1) && (k.often < 1e4 || self.safe_endless >= 1.2) && (4.0..=20.0).contains(&self.index) } }
/// The lightest that gives both twists over that angle in degrees (`travel`). The fraction of its turns: how its legs stand, in degrees between them.
pub fn pick_twist(w: &Wire, q: &Want, legs: (f64, f64)) -> Option<(Twist, Twisted)> {
    let rate = (q.work.high - q.work.low) / q.travel;
    if rate <= 0.0 || !rate.is_finite() { return None; }
    let mut best: Option<(Twist, Twisted)> = None;
    for &d in WIDTHS.iter().filter(|d| **d >= w.from && **d <= w.to) {
        for i in 16..=64 {
            let middle = round(d * f64::from(i) / 4.0);
            if q.tube > 0.0 && (middle + d) * 1.03 > q.tube { continue; }
            let legs = (legs.0.max(middle), legs.1.max(middle));
            let all = w.stiff * d.powi(4) / (RUBS * middle * rate * 360.0);
            let turns = ((all - (legs.0 + legs.1) / (3.0 * PI * middle)) * 4.0).round() / 4.0;
            if !(1.0..=60.0).contains(&turns) { continue; }
            let p = Twist { d, middle, turns, legs };
            let f = p.check(w, &q.work);
            if f.holds(&q.work, q.rod) && (f.rate / rate - 1.0).abs() < 0.08 && (q.length <= 0.0 || f.body <= q.length) && best.as_ref().is_none_or(|b| f.mass < b.1.mass) { best = Some((p, f)); }
        }
    }
    best
}
