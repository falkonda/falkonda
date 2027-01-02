//! Whether two wheels hold: tooth roots and flanks after ISO 6336, edition of 2006 (method B, and C where B asks for measurements).
//! The newer edition of 2019 counts leaning teeth a little differently; the free texts this rests on are ISO 9083 (edition 2001) and IACS UR M56.

use crate::stuff::{Kind, Stuff};
use crate::tooth::*;
use std::f64::consts::PI;

/// What is asked of a pair, and what is known about how it is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duty {
    /// On the first wheel: torque in Nm and speed in 1/min.
    pub torque: f64,
    pub speed: f64,
    pub hours: f64,
    /// How rough machine and motor are (KA). 1: smooth.
    pub rough: f64,
    /// How evenly several planets share (Kγ). 1: evenly.
    pub share: f64,
    /// Meshes one tooth of each wheel sees per turn: of the first and of the second.
    pub meets: [f64; 2],
    /// Teeth that are bent both ways (an idle wheel, a planet).
    pub both_ways: [bool; 2],
    /// Gear quality after ISO 1328.
    pub grade: f64,
    /// Roughness Rz of flanks and roots, in µm.
    pub flank: [f64; 2],
    pub root: [f64; 2],
    /// Thickness of the oil at 40 °C in mm²/s. Below 0: dry.
    pub oil: f64,
    /// Hole in each wheel, in mm.
    pub hole: [f64; 2],
    /// The flanks are a little crowned, or set in place, so that they carry in the middle.
    pub crowned: bool,
    /// Where the wheel sits on its shaft: K'·l·s/d² of ISO 6336-1. 0: in the middle between two bearings.
    pub bent: f64,
    /// The limits hold for ever, as older norms count, instead of falling slowly.
    pub endless: bool,
    /// Factors somebody knows better: Kv, KHβ, KFβ, KHα, KFα.
    pub known: [Option<f64>; 5],
    /// Around the wheels, in °C.
    pub air: f64,
}
impl Default for Duty {
    fn default() -> Duty { Duty { torque: 1.0, speed: 100.0, hours: 5000.0, rough: 1.25, share: 1.0, meets: [1.0; 2], both_ways: [false; 2], grade: 7.0, flank: [4.8; 2], root: [20.0; 2], oil: 220.0, hole: [0.0; 2], crowned: true, bent: 0.0, endless: false, known: [None; 5], air: 25.0 } }
}

/// What came out. Stresses in N/mm².
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Found {
    /// The force around the reference circle, in N, and the speed there in m/s.
    pub force: f64,
    pub quick: f64,
    pub contact: f64,
    pub overlap: f64,
    pub kv: f64,
    pub khb: f64,
    pub kfb: f64,
    pub kha: f64,
    pub kfa: f64,
    pub zh: f64,
    pub ze: f64,
    pub zeps: f64,
    pub zbeta: f64,
    pub zb: [f64; 2],
    /// Of the lubricant, the speed, the roughness, against wear of the softer one, of life.
    pub zl: f64,
    pub zv: f64,
    pub zr: f64,
    pub zw: [f64; 2],
    pub znt: [f64; 2],
    pub press0: f64,
    pub press: [f64; 2],
    pub press_may: [f64; 2],
    /// How often the flank holds: a limit over what there is.
    pub flank: [f64; 2],
    pub yf: [f64; 2],
    pub ys: [f64; 2],
    pub yb: f64,
    pub ynt: [f64; 2],
    pub notch: [f64; 2],
    pub skin: [f64; 2],
    pub bend0: [f64; 2],
    pub bend: [f64; 2],
    pub bend_may: [f64; 2],
    pub root: [f64; 2],
    /// Share of the power that becomes heat in the teeth, and how warm they get (plastic only).
    pub lost: f64,
    pub warm: f64,
    /// How often each tooth is loaded.
    pub turns: [f64; 2],
    pub bendy: f64,
}

/// The dangerous place of a tooth root: lever, thickness and round in mm, and the angle of the force.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Root { pub lever: f64, pub thick: f64, pub round: f64, pub lean: f64 }

/// Where a tooth breaks if the force stands at the outer end of where it carries alone. `contact` is the contact ratio of the straight wheel alike.
pub fn root_of(w: &Wheel, contact: f64) -> Option<Root> {
    let v = w.alike();
    // the straight wheel that has the same tooth across
    let s = Wheel { z: v, beta: 0.0, ..*w };
    let ring = s.is_ring();
    let (pts, _) = s.side(1500, 2);
    let pts = &pts[..1501];
    // where the root leans 30 degrees to the tooth's middle, 60 for a ring. The places run from the ground up
    let want = if ring { 60f64 } else { 30.0 }.to_radians();
    let at = |p: &Spot| (p.0 * p.1.sin(), p.0 * p.1.cos());
    let mut found = None;
    let list: Vec<(f64, f64)> = pts.iter().map(at).collect();
    let (mut before, n) = (f64::NAN, list.len());
    for i in 1..n {
        let (a, b) = (list[i - 1], list[i]);
        let lean = (b.0 - a.0).abs().atan2((b.1 - a.1).abs());
        if before.is_finite() && (before - want) * (lean - want) <= 0.0 && found.is_none() { let k = (before - want) / (before - lean); found = Some((i - 1, k.clamp(0.0, 1.0))); }
        before = lean;
    }
    let (i, _) = match found { Some(f) => f, None => { (n - 2, 0.0) } };
    let p = list[i];
    // the round there, through three places
    let round = { let k = 12.min(i).min(n - 1 - i).max(1); let (a, b, c) = (list[i - k.min(i)], list[i], list[(i + k).min(n - 1)]); circle(a, b, c) };
    // the outer end of single contact
    let (rb, ra) = (s.db().abs() / 2.0, s.da().abs() / 2.0);
    let pb = PI * s.m * s.alpha.cos();
    let t = (ra * ra - rb * rb).max(0.0).sqrt() + if ring { (contact - 1.0) * pb } else { -(contact - 1.0) * pb };
    let re = t.max(0.0).hypot(rb);
    let ae = (rb / re).acos();
    let lean = if ring { ae + s.flank(re) } else { ae - s.flank(re) };
    Some(Root { lever: (rb / lean.cos() - p.1).abs(), thick: 2.0 * p.0, round, lean })
}
fn circle(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    let d = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).hypot(p.1 - q.1);
    let cross = ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).abs();
    d(a, b) * d(b, c) * d(a, c) / (2.0 * cross.max(1e-15))
}

/// Tolerances of ISO 1328-1 in µm: of a pitch, of the profile's form, of the lead's slope.
pub fn slack(grade: f64, m: f64, d: f64, b: f64) -> [f64; 3] {
    let k = 2f64.powf((grade - 5.0) / 2.0);
    [(0.3 * (m + 0.4 * d.sqrt()) + 4.0) * k, (2.5 * m.sqrt() + 0.17 * d.sqrt() + 0.5) * k, (0.07 * d.sqrt() + 0.45 * b.sqrt() + 3.0) * k]
}

fn between(x: f64, a: (f64, f64), b: (f64, f64)) -> f64 { let k = ((x.ln() - a.0.ln()) / (b.0.ln() - a.0.ln())).clamp(0.0, 1.0); (a.1.ln() + (b.1.ln() - a.1.ln()) * k).exp() }
/// What a flank stands for this many loads, against what it stands for ever.
fn life_flank(s: &Stuff, n: f64, endless: bool) -> f64 {
    let low = if endless { 1.0 } else { 0.85 };
    match s.kind {
        Kind::Nitrided | Kind::Cast => if n < 2e6 { between(n.max(1e5), (1e5, 1.3), (2e6, 1.0)) } else { between(n, (2e6, 1.0), (1e10, low)) },
        Kind::Plastic | Kind::Printed => (1e7 / n.max(1e4)).powf(0.1),
        _ => if n < 5e7 { between(n.max(1e5), (1e5, 1.6), (5e7, 1.0)) } else { between(n, (5e7, 1.0), (1e10, low)) },
    }
}
fn life_root(s: &Stuff, n: f64, endless: bool) -> f64 {
    let low = if endless { 1.0 } else { 0.85 };
    match s.kind {
        Kind::Plastic | Kind::Printed => (1e7 / n.max(1e4)).powf(0.1),
        Kind::Through | Kind::Nodular => if n < 3e6 { between(n.max(1e4), (1e4, 2.5), (3e6, 1.0)) } else { between(n, (3e6, 1.0), (1e10, low)) },
        Kind::Case | Kind::Induction => if n < 3e6 { between(n.max(1e3), (1e3, 2.5), (3e6, 1.0)) } else { between(n, (3e6, 1.0), (1e10, low)) },
        _ => if n < 3e6 { between(n.max(1e3), (1e3, 1.6), (3e6, 1.0)) } else { between(n, (3e6, 1.0), (1e10, low)) },
    }
}

/// Stiffness of a pair of teeth, in N/(mm·µm).
fn stiffness(g: &Mesh, s: [&Stuff; 2], load: f64) -> f64 {
    let (z1, z2) = (1.0 / g.a.alike(), if g.b.is_ring() { 0.0 } else { 1.0 / g.b.alike() });
    let (x1, x2) = (g.a.x, if g.b.is_ring() { 0.0 } else { g.b.x });
    let q = 0.04723 + 0.15551 * z1 + 0.25791 * z2 - 0.00635 * x1 - 0.11654 * x1 * z1 - 0.00193 * x2 - 0.24188 * x2 * z2 + 0.00529 * x1 * x1 + 0.00182 * x2 * x2;
    let rack = (1.0 + 0.5 * (1.2 - (g.a.rack.deep + g.b.rack.deep) / 2.0)) * (1.0 - 0.02 * (20.0 - g.a.alpha.to_degrees()));
    let e = 2.0 * s[0].stiff * s[1].stiff / (s[0].stiff + s[1].stiff) / 206_000.0;
    0.8 / q * rack * g.a.beta.cos() * e * if load < 100.0 { (load / 100.0).powf(0.25) } else { 1.0 }
}

/// Everything about a pair. `s`: what both are made of.
pub fn check(g: &Mesh, s: [&Stuff; 2], d: &Duty) -> Option<Found> {
    let w = [&g.a, &g.b];
    let b = g.width();
    let (m, beta) = (g.a.m, g.a.beta);
    let d1 = g.a.d();
    let u = (g.b.z / g.a.z).abs();
    let sign = if g.b.is_ring() { -1.0 } else { 1.0 };
    let ft = 2000.0 * d.torque / d1;
    let v = PI * d1 * d.speed / 60_000.0;
    let (ea, eb) = (g.contact(), g.overlap());
    if !(ea > 0.0 && b > 0.0 && ft.is_finite()) { return None; }
    let eg = ea + eb;
    let cos_bb = g.a.base_lean().cos();
    let plastic = s.iter().any(|s| s.kind.is_plastic());
    let mut f = Found { force: ft, quick: v, contact: ea, overlap: eb, ..Found::default() };
    f.turns = [60.0 * d.speed * d.hours * d.meets[0], 60.0 * d.speed * d.hours / u * d.meets[1]];

    // how the load is spread
    let load = ft * d.rough * d.share / b;
    let c = stiffness(g, s, load);
    f.bendy = c;
    let (ca, cb) = (c * (0.75 * ea + 0.25).max(0.1), 0.85 * c * (0.75 * ea + 0.25).max(0.1));
    let tol = [slack(d.grade, m, g.a.d(), g.a.width), slack(d.grade, m, g.b.d().abs(), g.b.width)];
    let pitch = tol[0][0].max(tol[1][0]) * g.a.at().cos();
    let form = tol[0][1].max(tol[1][1]);
    let run = |s: &Stuff, e: f64, lead: bool| match s.kind {
        Kind::Case | Kind::Induction | Kind::Nitrided => (if lead { 0.15 } else { 0.075 } * e).min(if lead { 6.0 } else { 3.0 }),
        Kind::Cast => (if lead { 0.55 } else { 0.275 }) * e,
        Kind::Plastic | Kind::Printed => 0.5 * e,
        _ => (if lead { 320.0 } else { 160.0 } / s.press * e).min(e),
    };
    let gone = |e: f64, lead: bool| (run(s[0], e, lead) + run(s[1], e, lead)) / 2.0;
    let kv = {
        // the mass of each wheel at its base circle, per mm of width
        let mass = |w: &Wheel, s: &Stuff, hole: f64| {
            let dm = (w.da() + w.df()).abs() / 2.0;
            let q = if w.is_ring() { (dm + 8.0 * m) / dm } else { (hole / dm).min(0.95) };
            (PI / 8.0 * (dm / w.db()).powi(2) * dm * dm * (1.0 - q.powi(4)).abs() * s.dense * 1e-6, w.db().abs())
        };
        let (m1, m2) = (mass(w[0], s[0], d.hole[0]), mass(w[1], s[1], d.hole[1]));
        let red = m1.0 * m2.0 / (m1.0 + m2.0);
        let own = 30_000.0 / (PI * g.a.z) * (ca / red).sqrt();
        let n = d.speed / own;
        let edge = if load < 100.0 { 0.5 + 0.35 * (load / 100.0).sqrt() } else { 0.85 };
        let bp = c * (pitch - gone(pitch, false)) / load;
        let bf = c * (form - gone(form, false)) / load;
        let bk = if d.grade <= 5.0 { 0.5 } else { 1.0 };
        let (v1, v2, v3) = (0.32, if eg <= 2.0 { 0.34 } else { 0.57 / (eg - 0.3) }, if eg <= 2.0 { 0.23 } else { 0.096 / (eg - 1.56) });
        let (v4, v5, v6) = (if eg <= 2.0 { 0.90 } else { (0.57 - 0.05 * eg) / (eg - 1.44) }, 0.47, if eg <= 2.0 { 0.47 } else { 0.12 / (eg - 1.74) });
        let v7 = if eg <= 1.5 { 0.75 } else if eg <= 2.5 { 0.125 * (PI * (eg - 2.0)).sin() + 0.875 } else { 1.0 };
        let slow = |n: f64| n * (v1 * bp + v2 * bf + v3 * bk) + 1.0;
        let peak = v1 * bp + v2 * bf + v4 * bk + 1.0;
        let fast = v5 * bp + v6 * bf + v7;
        if n <= edge { slow(n) } else if n <= 1.15 { peak } else if n < 1.5 { fast + (peak - fast) / 0.35 * (1.5 - n) } else { fast.max(1.0) }
    };
    f.kv = d.known[0].unwrap_or(if plastic { kv.min(1.1) } else { kv });
    let fm = load * f.kv;
    f.khb = d.known[1].unwrap_or_else(|| {
        let h = if d.crowned { 0.5 } else { 1.0 };
        let fsh = fm * 0.023 * ((1.0 + d.bent - 0.3).abs() + 0.3) * (b / d1).powi(2);
        let fma = tol[0][2].hypot(tol[1][2]);
        let fbx = (1.33 * h * fsh + h * fma).max(0.0);
        let fby = fbx - gone(fbx, true);
        let k = fby * cb / (2.0 * fm);
        if k >= 1.0 { 2.0 * k.sqrt() } else { 1.0 + k }
    });
    let h = (g.a.da() - g.a.df()) / 2.0;
    let nf = { let r = (h / b).min(1.0 / 3.0); 1.0 / (1.0 + r + r * r) };
    f.kfb = d.known[2].unwrap_or(f.khb.powf(nf));
    f.zeps = if eb >= 1.0 { (1.0 / ea).sqrt() } else { ((4.0 - ea) / 3.0 * (1.0 - eb) + eb / ea).max(0.0).sqrt() };
    let ka = {
        let x = ca * (pitch - gone(pitch, false)) / (fm * f.khb);
        if eg <= 2.0 { eg / 2.0 * (0.9 + 0.4 * x) } else { 0.9 + 0.4 * (2.0 * (eg - 1.0) / eg).sqrt() * x }
    };
    let yeps = |ean: f64| 0.25 + 0.75 / ean;
    let ean = ea / cos_bb.powi(2);
    f.kha = d.known[3].unwrap_or(ka.min(eg / (ea * f.zeps * f.zeps)).max(1.0));
    f.kfa = d.known[4].unwrap_or(ka.min(eg / (ea * yeps(ean))).max(1.0));

    // flanks
    let (at, aw) = (g.a.at(), g.awt());
    f.zh = (2.0 * cos_bb * aw.cos() / (at.cos().powi(2) * aw.sin())).sqrt();
    f.ze = (1.0 / (PI * ((1.0 - s[0].cross.powi(2)) / s[0].stiff + (1.0 - s[1].cross.powi(2)) / s[1].stiff))).sqrt();
    f.zbeta = beta.cos().sqrt();
    f.press0 = f.zh * f.ze * f.zeps * f.zbeta * (ft / (d1 * b) * (u + sign) / u).max(0.0).sqrt();
    // where a tooth carries alone, the flank is curved more there
    let tan = aw.tan();
    let roll = |w: &Wheel| ((w.da() / w.db()).powi(2) - 1.0).max(0.0).sqrt();
    let (r1, r2) = (roll(w[0]), roll(w[1]));
    let (p1, p2) = (2.0 * PI / g.a.z, 2.0 * PI / g.b.z.abs());
    let single = |a: f64, b: f64| if a > 0.0 && b > 0.0 { (tan / (a * b).sqrt()).max(1.0) } else { 1.0 };
    let (m1, m2) = if g.b.is_ring() { (single(r1 - p1, r2 + p2), 1.0) } else { (single(r1 - p1, r2 - (ea - 1.0) * p2), single(r2 - p2, r1 - (ea - 1.0) * p1)) };
    let lean = |m: f64| if eb >= 1.0 { 1.0 } else { m - eb * (m - 1.0) };
    f.zb = [lean(m1), lean(m2)];
    let much = (d.rough * d.share * f.kv * f.khb * f.kha).sqrt();
    f.press = [f.press0 * f.zb[0] * much, f.press0 * f.zb[1] * much];
    let soft = s[0].press.min(s[1].press);
    if d.oil > 0.0 && !plastic {
        let hl = soft.clamp(850.0, 1200.0);
        let cl = (hl / 4375.0 + 0.6357).clamp(0.83, 0.91);
        f.zl = cl + 4.0 * (1.0 - cl) / (1.2 + 134.0 / d.oil).powi(2);
        let cv = cl + 0.02;
        f.zv = cv + 2.0 * (1.0 - cv) / (0.8 + 32.0 / v.max(1e-3)).sqrt();
        let r = |w: &Wheel| 0.5 * w.db().abs() * tan;
        let red = r(w[0]) * r(w[1]) / (r(w[0]) + sign * r(w[1])).abs();
        let rz = (d.flank[0] + d.flank[1]) / 2.0 * (10.0 / red).cbrt();
        f.zr = (3.0 / rz).powf(0.32 - 0.0002 * hl).min(1.15);
    } else { f.zl = 1.0; f.zv = 1.0; f.zr = if plastic { 1.0 } else { 0.85 }; }
    let hardens = |soft: &Stuff, by: &Stuff, rough: [f64; 2]| if by.kind.is_hard() && matches!(soft.kind, Kind::Through | Kind::Nodular) {
        let r = |w: &Wheel| 0.5 * w.db().abs() * tan;
        let red = r(w[0]) * r(w[1]) / (r(w[0]) + sign * r(w[1])).abs();
        // a rough hard flank files the soft one instead of rolling it smooth
        let rz = (rough[0] * (10.0 / red).powf(0.33) * (rough[0] / rough[1]).powf(0.66) / (v * d.oil.max(50.0) / 1500.0).clamp(0.05, 10.0).powf(0.33)).clamp(3.0, 16.0);
        ((1.2 - (soft.hard.clamp(130.0, 470.0) - 130.0) / 1700.0) * (3.0 / rz).powf(0.15)).max(1.0)
    } else { 1.0 };
    f.zw = [hardens(s[0], s[1], [d.flank[1], d.flank[0]]), hardens(s[1], s[0], d.flank)];

    // roots
    f.yb = 1.0 - eb.min(1.0) * beta.to_degrees().abs().min(30.0) / 120.0;
    let zw_warm = if plastic { warmth(g, s, d, ft, v, u, sign) } else { (0.0, d.air) };
    f.lost = if plastic { zw_warm.0 } else { let l = 0.05 * (1.0 / g.a.z + sign / g.b.z.abs()) * PI * loss(g); l.max(0.0) };
    f.warm = zw_warm.1;
    for i in 0..2 {
        let r = root_of(w[i], ean)?;
        let (h, t) = (r.lever / m, r.thick / m);
        let q = (r.thick / 2.0 / r.round).clamp(1.0, 8.0);
        f.yf[i] = 6.0 * h * r.lean.cos() / (t * t * g.a.alpha.cos());
        let l = r.thick / r.lever;
        f.ys[i] = (1.2 + 0.13 * l) * q.powf(1.0 / (1.21 + 2.3 / l));
        // a wider wheel helps its root by a module on each side at most
        let bw = w[i].width.min(b + 2.0 * m);
        f.bend0[i] = ft / (bw * m) * f.yf[i] * f.ys[i] * f.yb;
        f.bend[i] = f.bend0[i] * d.rough * d.share * f.kv * f.kfb * f.kfa;
        let slip: f64 = match s[i].kind { Kind::Nitrided => 0.1005, Kind::Case | Kind::Induction => 0.0030, Kind::Cast => 0.3, Kind::Nodular => 0.03, _ => between(s[i].yields.clamp(500.0, 1000.0), (500.0, 0.0281), (1000.0, 0.0014)) };
        f.notch[i] = if s[i].kind.is_plastic() { 1.0 } else { (1.0 + (slip * 0.2 * (1.0 + 2.0 * q)).sqrt()) / (1.0 + (slip * 1.2f64).sqrt()) };
        let rz = d.root[i];
        f.skin[i] = match s[i].kind { Kind::Case | Kind::Induction | Kind::Through | Kind::Nodular if rz < 1.0 => 1.1, Kind::Through | Kind::Nodular => 1.674 - 0.529 * (rz + 1.0).powf(0.1), Kind::Case | Kind::Induction => 5.306 - 4.203 * (rz + 1.0).powf(0.01), Kind::Nitrided | Kind::Cast => 4.299 - 3.259 * (rz + 1.0).powf(0.0058), _ => 1.0 };
        let big = match s[i].kind { Kind::Through | Kind::Nodular => (1.03 - 0.006 * m).clamp(0.85, 1.0), Kind::Case | Kind::Induction | Kind::Nitrided => (1.05 - 0.01 * m).clamp(0.8, 1.0), Kind::Cast => (1.075 - 0.015 * m).clamp(0.7, 1.0), _ => 1.0 };
        f.ynt[i] = life_root(s[i], f.turns[i], d.endless);
        f.znt[i] = life_flank(s[i], f.turns[i], d.endless);
        let cool = if s[i].kind.is_plastic() { cooler(s[i], f.warm) } else { 1.0 };
        f.bend_may[i] = 2.0 * s[i].bend * f.ynt[i] * f.notch[i] * f.skin[i] * big * if d.both_ways[i] { 0.7 } else { 1.0 } * cool;
        f.press_may[i] = s[i].press * f.znt[i] * f.zl * f.zv * f.zr * f.zw[i] * cool;
        f.root[i] = f.bend_may[i] / f.bend[i];
        f.flank[i] = f.press_may[i] / f.press[i];
    }
    Some(f)
}
/// How much of a plastic's strength is left when it is warm: all at room temperature, half at the warmest it may be.
fn cooler(s: &Stuff, warm: f64) -> f64 { (1.0 - 0.5 * (warm - 23.0) / (s.warm - 23.0).max(5.0)).clamp(0.05, 1.0) }
fn loss(g: &Mesh) -> f64 {
    let p = g.pbt();
    let (e1, e2) = { let t = g.awt().tan(); let r = |w: &Wheel| { let rb = w.db().abs() / 2.0; let o = ((w.da().abs() / 2.0).powi(2) - rb * rb).max(0.0).sqrt(); if w.is_ring() { rb * t - o } else { o - rb * t } }; (r(&g.a) / p, r(&g.b) / p) };
    (1.0 - e1 - e2 + e1 * e1 + e2 * e2).max(0.2) / g.a.base_lean().cos()
}
/// Heat of plastic teeth, after Hachmann and Strickle as VDI 2545 took it over: the share of the power lost, and how warm the teeth get.
fn warmth(g: &Mesh, s: [&Stuff; 2], d: &Duty, ft: f64, v: f64, u: f64, sign: f64) -> (f64, f64) {
    let both = s.iter().all(|s| s.kind.is_plastic());
    let mu = match (d.oil > 0.0, both) { (true, _) => 0.07, (false, true) => 0.35, (false, false) => 0.2 };
    let power = ft * v * d.rough;
    let lost = (PI * mu * loss(g) * (1.0 / g.a.z + sign / (g.a.z * u))).max(0.0);
    // half of the heat each; it leaves through the teeth into air that the wheel moves itself
    let out = 2.0 * PI * g.a.d() * 1e-3 * (g.width() + 2.0 * g.a.m) * 1e-3 * 2.5;
    let carry = (12.0 + 40.0 * v.max(0.0).powf(0.6)) * if d.oil > 0.0 { 3.0 } else { 1.0 };
    (lost, d.air + power * lost * 0.5 / (out * carry).max(1e-9))
}
