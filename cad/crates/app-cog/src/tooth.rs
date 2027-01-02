//! The shape of a tooth: an involute that a rack or a cutter rolls out, with the root it leaves behind.
//! A ring counts its teeth below zero, as DIN 3960 does, and then every formula holds for both.

use std::f64::consts::PI;

pub fn inv(a: f64) -> f64 { a.tan() - a }
/// The angle with this involute.
pub fn inv_back(v: f64) -> f64 {
    if v <= 0.0 { return 0.0; }
    let mut a = if v < 0.5 { (3.0 * v).cbrt().min(1.0) } else { (v + 1.5).atan() };
    for _ in 0..60 { let t = a.tan(); let d = (t - a - v) / (t * t).max(1e-18); a = (a - d).clamp(1e-9, 1.5707); if d.abs() < 1e-15 { break; } }
    a
}

/// The rack that makes a tooth, in modules: how deep below its middle line it cuts, the round of its tips, and how far the tooth reaches above.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rack { pub deep: f64, pub round: f64, pub high: f64 }
impl Rack {
    /// ISO 53, profile A.
    pub const A: Rack = Rack { deep: 1.25, round: 0.38, high: 1.0 };
    /// The largest round that fits between its flanks.
    pub fn most_round(&self, alpha: f64) -> f64 { ((PI / 4.0 - self.deep * alpha.tan()) * alpha.cos() / (1.0 - alpha.sin())).min(self.deep / (1.0 - alpha.sin())) }
}
impl Default for Rack { fn default() -> Rack { Rack::A } }
/// The small wheel that cuts the teeth of a ring: its teeth, its shift, and its tips in modules.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cutter { pub z: f64, pub x: f64, pub high: f64, pub round: f64 }
impl Default for Cutter { fn default() -> Cutter { Cutter { z: 20.0, x: 0.1, high: 1.25, round: 0.2 } } }

/// One wheel. Lengths in mm, angles in radians. `z` below zero: a ring, and then `x` counts as in DIN 3960, so that a thinner tooth has the smaller one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    pub z: f64,
    /// The module across the teeth, the pressure angle, and how far the teeth lean.
    pub m: f64,
    pub alpha: f64,
    pub beta: f64,
    pub x: f64,
    /// How much thinner each tooth is across than without play. Above zero.
    pub thin: f64,
    /// How much lower its tips are than the rack says.
    pub short: f64,
    pub width: f64,
    pub rack: Rack,
    pub cutter: Cutter,
}

/// A place on a tooth: how far from the axis, and how far from the middle of the tooth, as an angle.
pub type Spot = (f64, f64);

impl Wheel {
    pub fn new(z: f64, m: f64, alpha_deg: f64, beta_deg: f64, x: f64, width: f64) -> Wheel {
        // a ring of few teeth needs a cutter of fewer
        let cutter = Cutter { z: (z.abs() * 0.5).floor().clamp(10.0, 20.0), ..Cutter::default() };
        Wheel { z, m, alpha: alpha_deg.to_radians(), beta: beta_deg.to_radians(), x, thin: 0.0, short: 0.0, width, rack: Rack::A, cutter }
    }
    pub fn is_ring(&self) -> bool { self.z < 0.0 }
    /// Across the axis: module and pressure angle.
    pub fn mt(&self) -> f64 { self.m / self.beta.cos() }
    pub fn at(&self) -> f64 { (self.alpha.tan() / self.beta.cos()).atan() }
    /// Reference, base, tip and root diameter. Below zero for a ring.
    pub fn d(&self) -> f64 { self.z * self.mt() }
    pub fn db(&self) -> f64 { self.d() * self.at().cos() }
    pub fn da(&self) -> f64 { self.d() + 2.0 * (self.m * (self.rack.high + self.x) - self.short) }
    pub fn df(&self) -> f64 {
        if self.is_ring() { let (c, a) = self.cutting(); return -2.0 * (a + c.da() / 2.0); }
        self.d() - 2.0 * self.m * (self.rack.deep - self.xe())
    }
    /// The shift that is really cut, with the play.
    pub fn xe(&self) -> f64 { self.x - self.thin / (2.0 * self.m * self.alpha.tan()) }
    /// How far the teeth lean at the base circle.
    pub fn base_lean(&self) -> f64 { (self.beta.sin() * self.alpha.cos()).asin() }
    /// Teeth of the straight wheel that has the same tooth across.
    pub fn alike(&self) -> f64 { self.z / (self.base_lean().cos().powi(2) * self.beta.cos()) }
    /// Half a tooth on the reference circle, as an angle, and half a tooth of the involute carried on to the base circle.
    fn half(&self) -> f64 { self.m * (PI / 2.0 + 2.0 * self.xe() * self.alpha.tan()) / self.beta.cos() / self.d().abs() }
    /// Half a tooth of the involute at a distance from the axis.
    pub fn flank(&self, r: f64) -> f64 {
        let rb = self.db().abs() / 2.0;
        let a = (rb / r.max(rb)).acos();
        if self.is_ring() { self.half() - inv(self.at()) + inv(a) } else { self.half() + inv(self.at()) - inv(a) }
    }
    /// The thickness of a tooth across, at its tip.
    pub fn tip_width(&self) -> f64 { let r = self.da().abs() / 2.0; let lean = (self.beta.tan() * r / (self.d().abs() / 2.0)).atan(); 2.0 * r * self.flank(r) * lean.cos() }

    /// The cutter of a ring, and how far its axis is from the ring's.
    fn cutting(&self) -> (Wheel, f64) {
        let c = Wheel { z: self.cutter.z, x: self.cutter.x, thin: 0.0, short: 0.0, rack: Rack { deep: 1.25, round: 0.2, high: self.cutter.high }, ..*self };
        (c, apart(&c, &Wheel { x: self.xe(), thin: 0.0, ..*self }).unwrap_or(0.0))
    }

    /// The root from its deepest place to where the flank begins, as half teeth. Falls with the distance for a ring.
    fn root(&self, n: usize) -> Vec<Spot> {
        let gap = PI / self.z.abs();
        if self.is_ring() {
            let (c, a) = self.cutting();
            let (r0, r2) = (c.db() / 2.0 / (self.working_cut(&c, a)).cos(), 0.0);
            let _ = r2;
            let ring = r0 + a;
            let (rb, tip) = (c.db() / 2.0, c.da() / 2.0);
            let round = (self.cutter.round * self.m).min(most_round_tip(&c));
            let rc = tip - round;
            let long = (rc * rc - rb * rb).max(0.0).sqrt();
            let mid = (c.half() + inv(c.at()) - round / rb - inv((rb / rc.max(rb)).acos())).max(0.0);
            // from the flank, where the line across it touches the base circle, to straight out
            let lean = (rb / rc).min(1.0).asin();
            let _ = long;
            return (0..=n).map(|i| {
                let k = lean * i as f64 / n as f64;
                let p = rc * k.sin();
                let (nu, c0) = (mid + k, mid);
                let turn = (p / r0).clamp(-1.0, 1.0).asin() - nu;
                let (ca, na) = (c0 + turn, nu + turn);
                let (x, y) = (rc * ca.sin() + round * na.sin(), a + rc * ca.cos() + round * na.cos());
                (x.hypot(y), gap - (x.atan2(y) - turn * r0 / ring))
            }).collect();
        }
        let r = self.d() / 2.0;
        let (x, m, al) = (self.xe(), self.m, self.alpha);
        let round = self.rack.round.min(self.rack.most_round(al)).max(0.0) * m;
        let yc = -(self.rack.deep - x) * m + round;
        let xc = PI * m / 4.0 + (yc - x * m) * al.tan() - round / al.cos();
        let cb = self.beta.cos();
        (0..=n).rev().map(|i| {
            let k = al + (PI / 2.0 - al) * i as f64 / n as f64;
            let (px, py) = ((xc + round * k.cos()) / cb, yc - round * k.sin());
            let roll = py * (k.cos() * cb) / -k.sin() - px;
            // the tool's middle is a gap, so what is left of half a pitch is the tooth
            (( px + roll).hypot(r + py), gap - ((px + roll).atan2(r + py) - roll / r))
        }).collect()
    }
    fn working_cut(&self, c: &Wheel, a: f64) -> f64 { ((c.db() + self.db()).abs() / 2.0 / a.max(1e-9)).min(1.0).acos() }

    /// Half a tooth from root to tip, with this many places on the root and on the flank. And where the flank begins.
    pub fn side(&self, root: usize, flank: usize) -> (Vec<Spot>, f64) {
        let (mut v, tip) = (self.root(root), self.da().abs() / 2.0);
        let ring = self.is_ring();
        let rb = self.db().abs() / 2.0;
        let last = v[v.len() - 1];
        let mut from = last.0;
        // a root that cuts into the flank: they meet where both are equally wide
        let off = |s: &Spot| s.1 - self.flank(s.0);
        if !ring {
            let r = self.d() / 2.0;
            let begin = { let m = self.m; let round = self.rack.round.min(self.rack.most_round(self.alpha)).max(0.0) * m; (self.rack.deep - self.xe()) * m - round * (1.0 - self.alpha.sin()) };
            if begin > r * self.at().sin().powi(2) + 1e-9 {
                // the flank's first place is not reached any more
                let fine = self.root(2000);
                if let Some(i) = (1..fine.len()).find(|i| fine[*i].0 > rb && off(&fine[*i]) > 0.0 && fine[*i].0 > fine[*i - 1].0) {
                    from = fine[i].0;
                    v = (0..=root).map(|k| fine[i * k / root]).collect();
                }
            }
        }
        for i in 1..=flank {
            // evenly along the line of contact
            let t = |r: f64| (r * r - rb * rb).max(0.0).sqrt();
            let s = t(from) + (t(tip) - t(from)) * i as f64 / flank as f64;
            let r = s.hypot(rb);
            v.push((r, self.flank(r)));
        }
        (v, from)
    }

    /// All around, one tooth after the other, the first one's middle straight up. In mm.
    pub fn around(&self, root: usize, flank: usize) -> Vec<[f64; 2]> {
        let (side, _) = self.side(root, flank);
        let n = self.z.abs().round() as usize;
        let mut out = Vec::with_capacity(n * side.len() * 2);
        for i in 0..n {
            let at = std::f64::consts::TAU * i as f64 / n as f64;
            let put = |r: f64, a: f64| [r * a.sin(), r * a.cos()];
            out.extend(side.iter().map(|(r, a)| put(*r, at - a)));
            out.extend(side.iter().rev().map(|(r, a)| put(*r, at + a)));
        }
        out
    }
}
fn most_round_tip(c: &Wheel) -> f64 {
    // the round that fills the whole tip
    let (rb, tip) = (c.db() / 2.0, c.da() / 2.0);
    let (mut lo, mut hi) = (0.0, c.m);
    for _ in 0..50 { let r = (lo + hi) / 2.0; let rc = tip - r; if rc > rb && c.half() + inv(c.at()) - r / rb - inv((rb / rc).acos()) > 0.0 { lo = r } else { hi = r } }
    lo
}

/// The pressure angle two wheels work at if they touch without play. None: they can't.
pub fn working(a: &Wheel, b: &Wheel) -> Option<f64> {
    let s = a.z + b.z;
    if s.abs() < 1e-9 { return None; }
    let v = inv(a.at()) + 2.0 * a.alpha.tan() * (a.x + b.x) / s;
    (v > 0.0).then(|| inv_back(v))
}
/// How far apart their axes are then.
pub fn apart(a: &Wheel, b: &Wheel) -> Option<f64> { Some((a.d() + b.d()).abs() / 2.0 * a.at().cos() / working(a, b)?.cos()) }
/// The shifts together that bring two wheels to a distance.
pub fn shifts(a: &Wheel, b: &Wheel, apart: f64) -> Option<f64> {
    let c = (a.d() + b.d()).abs() / 2.0 * a.at().cos() / apart;
    (c < 1.0).then(|| (a.z + b.z) * (inv(c.acos()) - inv(a.at())) / 2.0 / a.alpha.tan())
}

/// Two wheels that drive each other, `b` may be a ring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mesh { pub a: Wheel, pub b: Wheel, /** Between the axes, in mm. */ pub apart: f64 }

impl Mesh {
    /// At the distance at which they have only the play of their thinner teeth.
    pub fn new(a: Wheel, b: Wheel) -> Option<Mesh> { Some(Mesh { a, b, apart: apart(&a, &b)? }) }
    /// The pressure angle they work at.
    pub fn awt(&self) -> f64 { ((self.a.db() + self.b.db()).abs() / 2.0 / self.apart).min(1.0).acos() }
    pub fn ratio(&self) -> f64 { self.b.z / self.a.z }
    pub fn width(&self) -> f64 { self.a.width.min(self.b.width) }
    pub fn pbt(&self) -> f64 { self.a.mt() * PI * self.a.at().cos() }
    /// How far on the line of contact each one's tip reaches past the pitch point.
    fn reach(&self, w: &Wheel) -> f64 {
        let (ra, rb) = (w.da().abs() / 2.0, w.db().abs() / 2.0);
        let (out, mid) = ((ra * ra - rb * rb).max(0.0).sqrt(), rb * self.awt().tan());
        if w.is_ring() { mid - out } else { out - mid }
    }
    /// How many teeth carry at once, seen along the axis; and how much leaning teeth add.
    pub fn contact(&self) -> f64 { (self.reach(&self.a) + self.reach(&self.b)) / self.pbt() }
    pub fn overlap(&self) -> f64 { self.width() * self.a.beta.sin().abs() / (PI * self.a.m) }
    /// The play around the pitch circle, in mm.
    pub fn play(&self) -> f64 {
        let w = self.awt();
        let free = inv(w) - inv(self.a.at());
        let (za, zb) = (self.a.z, self.b.z);
        // the widths of both teeth on their pitch circles, against a pitch
        let dw = self.a.db() / w.cos();
        let pitch = PI * dw / za;
        let wa = dw * (self.a.half() + inv(self.a.at()) - inv(w));
        let db = (self.b.db() / w.cos()).abs();
        let wb = if zb < 0.0 { db * (self.b.half() - inv(self.b.at()) + inv(w)) } else { db * (self.b.half() + inv(self.b.at()) - inv(w)) };
        let _ = free;
        pitch - wa - wb
    }
    /// Free room between the tip of the one and the ground of the other: for `a`'s tip, and for `b`'s.
    pub fn room(&self) -> [f64; 2] {
        if self.b.is_ring() { [-self.b.df() / 2.0 - self.apart - self.a.da() / 2.0, -self.b.da() / 2.0 - self.apart - self.a.df() / 2.0] }
        else { [self.apart - self.a.da() / 2.0 - self.b.df() / 2.0, self.apart - self.a.df() / 2.0 - self.b.da() / 2.0] }
    }
    /// How much lower the tips have to be so that this much free room stays, in mm.
    pub fn shorten(&mut self, room: f64) {
        let [a, b] = self.room();
        self.a.short += (room - a).max(0.0);
        self.b.short += (room - b).max(0.0);
    }

    /// How deep their teeth stand in each other while `a` turns by one tooth, in mm. 0 or below: they don't, and it is the least gap seen.
    pub fn clash(&self, steps: usize) -> f64 {
        // the one's outline is looked up in the other's half teeth
        let (pa, pb) = (self.a.side(24, 40).0, self.b.side(24, 40).0);
        let ring = self.b.is_ring();
        let wide = |v: &[Spot], r: f64, ring: bool| -> f64 {
            let (first, last) = (v[0].0, v[v.len() - 1].0);
            if ring { if r >= first { return PI } if r <= last { return -1.0 } } else { if r <= first { return PI } if r >= last { return -1.0 } }
            let i = v.windows(2).position(|w| (w[0].0 - r) * (w[1].0 - r) <= 0.0).unwrap_or(0);
            let (p, q) = (v[i], v[i + 1]);
            p.1 + (q.1 - p.1) * ((r - p.0) / (q.0 - p.0)).clamp(0.0, 1.0)
        };
        let near = |a: f64, step: f64| a - (a / step).round() * step;
        let (ta, tb) = (std::f64::consts::TAU / self.a.z, std::f64::consts::TAU / self.b.z.abs());
        let mut worst = f64::NEG_INFINITY;
        for s in 0..steps {
            let turn = ta * s as f64 / steps as f64;
            // a's tooth points at b's gap; b sits at (0, apart) above, a ring's middle below its edge
            let other = turn * self.a.z / self.b.z.abs() * if ring { 1.0 } else { -1.0 };
            let (oy, flip) = if ring { (-self.apart, 0.0) } else { (self.apart, PI) };
            for i in -3i32..=3 { for (r, h) in &pa { for side in [-1.0, 1.0] {
                let g = turn + i as f64 * ta + side * h;
                let (x, y) = (r * g.sin(), r * g.cos() - oy);
                let (q, at) = (x.hypot(y), x.atan2(y));
                if (self.b.da().abs() / 2.0 - q) * if ring { -1.0 } else { 1.0 } < 0.0 { continue; }
                // b's gap points at a
                let off = near(at - flip - other - tb / 2.0, tb).abs();
                worst = worst.max((wide(&pb, q, ring) - off) * q);
            } } }
            let (tip, kind) = (&pb, ring);
            for i in -3i32..=3 { for (r, h) in tip.iter() { for side in [-1.0, 1.0] {
                let g = flip + other + tb / 2.0 + i as f64 * tb + side * h;
                let (x, y) = (r * g.sin(), r * g.cos() + oy);
                let (q, at) = (x.hypot(y), x.atan2(y));
                if q > self.a.da() / 2.0 { continue; }
                let off = near(at - turn, ta).abs();
                worst = worst.max((wide(&pa, q, false) - off) * q);
                let _ = kind;
            } } }
        }
        worst
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_involute_turns_back() { for d in [1.0f64, 5.0, 14.5, 20.0, 25.0, 40.0, 60.0, 80.0] { let a = d.to_radians(); assert!((inv_back(inv(a)) - a).abs() < 1e-10, "{d}"); } }
    #[test]
    fn a_root_meets_its_flank() {
        for w in [Wheel::new(22.0, 1.3, 20.0, 0.0, 0.3, 10.0), Wheel::new(27.0, 1.5, 20.0, 14.0, 0.3, 20.0), Wheel::new(-77.0, 1.3, 20.0, 0.0, -0.9, 10.0), Wheel::new(-60.0, 2.0, 20.0, 12.0, 0.0, 10.0), Wheel::new(9.0, 2.0, 20.0, 0.0, 0.0, 10.0), Wheel::new(12.0, 2.0, 20.0, 25.0, 0.0, 10.0)] {
            let (v, from) = w.side(40, 40);
            let at = v[40];
            assert!((at.1 - w.flank(from.max(at.0))).abs() * at.0 < 2e-3, "{w:?}: {} {}", at.1, w.flank(at.0));
            for p in v.windows(2) { assert!((p[1].0 - p[0].0) * w.z.signum() > -1e-9, "{} {:?}", w.z, p); }
            assert!((v[0].0 - w.df().abs() / 2.0).abs() < 1e-6, "{} {}", v[0].0, w.df() / 2.0);
        }
    }
}
