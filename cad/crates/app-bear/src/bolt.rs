//! Bolted joints after the public method of VDI 2230, part 1 (2015): one bolt at a time, steps R0 to R13. The steps are named where they are done.
use crate::line::{disc, ring, second};
use ecad_say::word;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thread { pub d: f64, pub pitch: f64 }
impl Thread {
    /// Its middle and its root, and the width that carries (ISO 724, ISO 898-1).
    pub fn flank(&self) -> f64 { self.d - 0.649_519 * self.pitch }
    pub fn root(&self) -> f64 { self.d - 1.226_869 * self.pitch }
    pub fn carries(&self) -> f64 { 0.5 * (self.flank() + self.root()) }
    pub fn area(&self) -> f64 { disc(self.carries()) }
}

/// A strength class: breaks at, gives at (ISO 898-1 and ISO 3506-1, the least values, above 16 mm too).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grade { pub name: &'static str, pub breaks: f64, pub yields: f64, /** Shear strength over tensile strength. */ pub shear: f64, pub stiff: f64, pub thick: Option<(f64, f64)> }
pub const GRADES: &[Grade] = &[
    Grade { name: "4.6", breaks: 400.0, yields: 240.0, shear: 0.70, stiff: 205_000.0, thick: None },
    Grade { name: "5.6", breaks: 500.0, yields: 300.0, shear: 0.70, stiff: 205_000.0, thick: None },
    Grade { name: "8.8", breaks: 800.0, yields: 640.0, shear: 0.65, stiff: 205_000.0, thick: Some((830.0, 660.0)) },
    Grade { name: "10.9", breaks: 1040.0, yields: 940.0, shear: 0.62, stiff: 205_000.0, thick: None },
    Grade { name: "12.9", breaks: 1220.0, yields: 1100.0, shear: 0.60, stiff: 205_000.0, thick: None },
    Grade { name: "A2-70", breaks: 700.0, yields: 450.0, shear: 0.72, stiff: 200_000.0, thick: None },
    Grade { name: "A4-80", breaks: 800.0, yields: 600.0, shear: 0.72, stiff: 200_000.0, thick: None },
];
pub fn grade(name: &str) -> Option<&'static Grade> { GRADES.iter().find(|g| g.name == name) }
impl Grade {
    pub fn at(&self, d: f64) -> (f64, f64) { match self.thick { Some(t) if d > 16.0 => t, _ => (self.breaks, self.yields) } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Head { /** Six flats, ISO 4014 and 4017. */ Hex, /** A cap with a socket, ISO 4762. */ Cap }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End { /** A nut, and how wide it presses. */ Nut { wide: f64 }, /** A thread in the last part: its stiffness, its strength, how deep the bolt goes in, and how wide the collar around it is (0: as wide as it likes). */ Tapped { stiff: f64, breaks: f64, deep: f64, wide: f64 } }

/// What is clamped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer { pub thick: f64, /** As wide as the force can spread in it. */ pub outer: f64, pub stiff: f64, /** The pressure it bears under a head. */ pub bears: f64, /** How much it grows, 1/K. */ pub grows: f64 }

#[derive(Clone, Debug, PartialEq)]
pub struct Joint {
    pub thread: Thread,
    pub grade: Grade,
    pub head: Head,
    /// The ring on which the head presses: its outside. The inside is the hole.
    pub seat: f64,
    /// Pieces of the shank between the seat and the thread: length and width. Then how long the free thread is.
    pub shank: Vec<(f64, f64)>,
    pub free: f64,
    /// A bore along the whole bolt.
    pub bore: f64,
    pub hole: f64,
    pub layers: Vec<Layer>,
    pub end: End,
    /// How much the parts resist bending, the hole taken off, in mm⁴, where somebody knows it better than the cone does.
    pub bending: Option<f64>,
}

/// What pulls on one bolt and how it is tightened.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duty {
    /// The most and the least that pulls along it.
    pub pull: (f64, f64),
    /// What shoves across it, and how many faces rub against that.
    pub shove: f64,
    pub faces: f64,
    /// The least force that has to press the parts together, as for a seal.
    pub keep: f64,
    /// Where the pull acts: its distance from the middle of what is clamped, and that of the bolt.
    pub off: f64,
    pub beside: f64,
    /// How deep inside the parts the pull enters, n: 1 under the head, 0 in the joint.
    pub enters: f64,
    /// How much the force may scatter when it is tightened, and how much of the yield point is used.
    pub scatter: f64,
    pub used: f64,
    /// Rubbing in the thread, under the head, between the parts.
    pub thread_rubs: f64,
    pub head_rubs: f64,
    pub parts_rub: f64,
    /// How rough the faces are, Rz in µm.
    pub rough: f64,
    /// How much warmer the bolt and the parts get than when it was tightened.
    pub hotter: (f64, f64),
    /// Overrides what settles, in µm, where somebody knows better.
    pub settles: Option<f64>,
    /// The force that keeps a joint closed that is pulled beside its middle, where somebody knows it for the real shape of the faces.
    pub opens: Option<f64>,
}
impl Default for Duty {
    fn default() -> Self { Self { pull: (0.0, 0.0), shove: 0.0, faces: 1.0, keep: 0.0, off: 0.0, beside: 0.0, enters: 0.5, scatter: 1.6, used: 0.9, thread_rubs: 0.12, head_rubs: 0.12, parts_rub: 0.12, rough: 16.0, hotter: (0.0, 0.0), settles: None, opens: None } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    /// mm that bolt and parts give for a newton; those of the parts with the bolt beside their middle, and with the pull there.
    pub bolt_gives: f64,
    pub parts_give: f64,
    pub parts_beside: f64,
    pub parts_pulled: f64,
    /// Half the angle of the cone of pressure, and how wide it gets.
    pub cone: f64,
    pub cone_wide: f64,
    /// What the bolt takes of the pull, Φ.
    pub takes: f64,
    /// Force needed between the parts, and lost by settling and by warmth.
    pub needs: f64,
    pub settles: f64,
    pub lost: f64,
    pub warm: f64,
    /// Tightening: the least force needed, the most that can come about, the one the bolt may have, and the torque for it in Nmm.
    pub least: f64,
    pub most: f64,
    pub may: f64,
    pub torque: f64,
    /// Force in the bolt and left between the parts while it works.
    pub bolt: f64,
    pub left: f64,
    /// Stresses, and how safe: yield, endless, under the head, against sliding, against shearing, the thread in the part.
    pub stress: f64,
    pub swings: f64,
    pub endless: f64,
    pub pressure: f64,
    pub safe_yield: f64,
    pub safe_endless: f64,
    pub safe_press: f64,
    pub safe_slide: f64,
    pub safe_shear: f64,
    /// How deep the thread has to go in, and how deep it does. 0, 0 for a nut.
    pub thread_needs: f64,
    pub thread_has: f64,
}

/// What settles in a joint, µm (VDI 2230, table 5): thread, head and nut, each face between the parts.
fn settling(rough: f64, shoves: bool, faces: usize, nut: bool) -> f64 {
    let (t, h, f) = match (rough, shoves) { (r, false) if r < 10.0 => (3.0, 2.5, 1.5), (r, true) if r < 10.0 => (3.0, 3.0, 2.0), (r, false) if r < 40.0 => (3.0, 3.0, 2.0), (r, true) if r < 40.0 => (3.0, 4.5, 2.5), (_, false) => (3.0, 4.0, 3.0), _ => (3.0, 6.5, 3.5) };
    t + h * if nut { 2.0 } else { 1.0 } + f * faces as f64
}

impl Joint {
    pub fn grip(&self) -> f64 { self.layers.iter().map(|l| l.thick).sum() }
    /// The stiffness of all clamped parts together.
    fn mean_stiff(&self) -> f64 { self.grip() / self.layers.iter().map(|l| l.thick / l.stiff).sum::<f64>() }
    fn outer(&self) -> f64 { self.layers.iter().map(|l| l.outer).fold(f64::INFINITY, f64::min) }
    /// The widths on which it presses at both ends. None at the end: a thread that lets the force spread as it likes.
    fn seats(&self) -> (f64, Option<f64>) { (self.seat, match self.end { End::Nut { wide } => Some(wide), End::Tapped { wide, .. } if wide > 0.0 => Some(wide), End::Tapped { .. } => None }) }

    /// R3, the bolt: δS, equation 5.1/8 and following.
    fn bolt_gives(&self) -> (f64, f64) {
        let (e, t) = (self.grade.stiff, self.thread);
        let (full, root) = (ring(t.d, self.bore), ring(t.root(), self.bore));
        let head = match self.head { Head::Hex => 0.5, Head::Cap => 0.4 } * t.d / (e * full);
        let in_thread = 0.5 * t.d / (e * root);
        let other = match self.end { End::Nut { .. } => 0.4 * t.d / (e * full), End::Tapped { stiff, .. } => 0.33 * t.d / (stiff * full) };
        let shank: f64 = self.shank.iter().map(|(l, d)| l / (e * ring(*d, self.bore))).sum();
        (head + shank + self.free / (e * root) + in_thread + other, other)
    }
    /// The slope of the cone of pressure (5.1/23 and 5.1/24), and the width from which it starts.
    fn cone(&self) -> (f64, f64) {
        let (a, b) = self.seats();
        let w = 0.5 * (a + b.unwrap_or(a));
        let (long, out) = (self.grip() / w, (self.outer() / w).clamp(1.0, 10.0));
        (if b.is_some() { 0.362 + 0.032 * (long / 2.0).ln() + 0.153 * out.ln() } else { 0.348 + 0.013 * long.ln() + 0.193 * out.ln() }.max(0.05), w)
    }
    /// R3, the parts: δP, the cone and its collar summed layer by layer.
    fn parts_give(&self) -> (f64, f64, f64) {
        let (tan, _) = self.cone();
        let (l, both) = (self.grip(), self.seats().1.is_some());
        // each end has its own cone, and they meet where they are equally wide
        let (a, b) = self.seats();
        let b = b.unwrap_or(a);
        let meet = if both { (l / 2.0 + (b - a) / (4.0 * tan)).clamp(0.0, l) } else { l };
        let wide = |z: f64| if z <= meet { a + 2.0 * tan * z } else { b + 2.0 * tan * (l - z) };
        let h = self.hole;
        let (mut sum, mut z, mut most) = (0.0, 0.0, 0.0f64);
        for y in &self.layers {
            // where the width changes its slope: the middle, and where the cone reaches the rim
            let mut cuts = vec![z, z + y.thick];
            for c in [meet, (y.outer - a) / (2.0 * tan), l - (y.outer - b) / (2.0 * tan)] { if c > z + 1e-9 && c < z + y.thick - 1e-9 { cuts.push(c); } }
            cuts.sort_by(f64::total_cmp);
            for p in cuts.windows(2) {
                let (da, db) = (wide(p[0]).min(y.outer.max(h * 1.01)), wide(p[1]).min(y.outer.max(h * 1.01)));
                most = most.max(da).max(db);
                sum += (p[1] - p[0]) / y.stiff * if (da - db).abs() < 1e-7 { 1.0 / ring(da, h) } else { let f = |d: f64| ((d - h) / (d + h)).ln(); (f(db) - f(da)) * 2.0 / (PI * h * (db - da)) };
            }
            z += y.thick;
        }
        (sum, tan.atan().to_degrees(), most)
    }
    /// How much the clamped parts resist bending, the hole taken off (5.1/46 and following).
    fn bends(&self) -> f64 {
        if let Some(i) = self.bending { return i; }
        let (tan, from) = self.cone();
        let (l, both, out) = (self.grip(), self.seats().1.is_some(), self.outer());
        let w = if both { 1.0 } else { 2.0 };
        let top = (from + w * l * tan).min(out);
        let cone = ((top - from) / (2.0 * tan)).clamp(0.0, l * w / 2.0);
        let ic = 0.147 * (top - from).max(1e-9) * from.powi(3) * top.powi(3) / (top.powi(3) - from.powi(3)).max(1e-9);
        let rest = (l - 2.0 / w * cone).max(0.0);
        let i = l / (2.0 / w * cone / ic + rest / second(out, 0.0));
        (i - second(self.hole, 0.0)).max(1.0)
    }
    /// How deep the thread has to go into the part so that the bolt tears before the thread does (5.5/46, with both factors for the width and
    /// the play), with what is lost at its ends.
    fn thread_needs(&self, breaks: f64) -> f64 {
        let t = self.thread;
        let slope = 30f64.to_radians().tan();
        let (bolt, _) = self.grade.at(t.d);
        let hole = t.d - 1.082_532 * t.pitch;
        let (inside, outside) = (PI * t.d * (t.pitch / 2.0 + (t.d - t.flank()) * slope), PI * hole * (t.pitch / 2.0 + (t.flank() - hole) * slope));
        let shear = if breaks < 420.0 { 0.7 } else { 0.6 };
        let rs = shear * breaks * inside / (self.grade.shear * bolt * outside);
        let (nut, screw) = (if rs >= 1.0 { 0.897 } else if rs > 0.4 { 0.728 + 1.769 * rs - 2.896 * rs * rs + 1.296 * rs.powi(3) } else { 0.897 }, if rs <= 1.0 { 0.897 } else if rs < 2.2 { 5.594 - 13.682 * rs + 14.107 * rs * rs - 6.057 * rs.powi(3) + 0.9353 * rs.powi(4) } else { 0.897 });
        let force = bolt * ring(t.carries(), self.bore) * 1.2;
        let m = (force * t.pitch / (nut.clamp(0.6, 1.0) * shear * breaks * inside)).max(force * t.pitch / (screw.clamp(0.6, 1.0) * self.grade.shear * bolt * 1.2 * outside));
        m + 0.8 * t.pitch
    }

    /// The whole of it, R1 to R13.
    pub fn check(&self, d: &Duty) -> Found {
        let t = self.thread;
        let (breaks, yields) = self.grade.at(t.d);
        let (gives, in_part) = self.bolt_gives();
        let (parts, cone, cone_wide) = self.parts_give();
        let l = self.grip();
        // R3: the bolt beside the middle, and the pull beside it (5.1/60, 5.1/63)
        let bend = l / (self.mean_stiff() * self.bends());
        let (beside, pulled) = (parts + d.beside * d.beside * bend, parts + d.off * d.beside * bend);
        let extra = if matches!(self.end, End::Tapped { .. }) { in_part } else { 0.0 };
        let takes = (d.enters * (pulled + extra) / (gives + beside)).clamp(0.0, 1.0);
        // R2: what has to stay between the parts
        let by_rubbing = if d.shove > 0.0 { d.shove / (d.faces.max(1.0) * d.parts_rub.max(1e-3)) } else { 0.0 };
        let opens = if let Some(f) = d.opens { f } else if d.pull.0 > 0.0 && (d.off != 0.0 || d.beside != 0.0) {
            let (u, area, i) = (self.outer() / 2.0, ring(self.outer(), self.hole), second(self.outer(), self.hole));
            d.pull.0 * (area * (d.off * u - d.beside * u) / (i + d.beside * u * area)).max(0.0)
        } else { 0.0 };
        let needs = by_rubbing.max(d.keep).max(opens);
        // R4: what settles
        let fz = d.settles.unwrap_or_else(|| settling(d.rough, d.shove > 0.0, self.layers.len() - usize::from(!matches!(self.end, End::Tapped { .. })), !matches!(self.end, End::Tapped { .. })));
        let lost = fz * 1e-3 / (gives + parts);
        let warm = (l * 11.5e-6 * d.hotter.0 - self.layers.iter().map(|y| y.thick * y.grows * d.hotter.1).sum::<f64>()) / (gives + parts);
        let (pull, low) = (d.pull.0.max(0.0), d.pull.1);
        // R5 and R6
        let least = needs + (1.0 - takes) * pull + lost + warm.max(0.0);
        let most = d.scatter * least;
        // R7
        let (area, across) = {
            let thin = self.shank.iter().map(|s| s.1).fold(t.carries(), f64::min);
            (ring(thin, self.bore), thin)
        };
        let twist = PI / 12.0 * (across.powi(3) - self.bore.powi(3));
        let in_thread = t.flank() / 2.0 * (t.pitch / (PI * t.flank()) + 1.155 * d.thread_rubs);
        let may = d.used * yields * area / (1.0 + 3.0 * (in_thread * area / twist).powi(2)).sqrt();
        let torque = may * (0.16 * t.pitch + 0.58 * t.flank() * d.thread_rubs + (self.seat + self.hole) / 4.0 * d.head_rubs);
        // R8
        let heat = (-warm).max(0.0);
        let bolt = may + takes * pull + heat;
        let (sz, tau) = (bolt / area, may * in_thread / (PI / 16.0 * (across.powi(4) - self.bore.powi(4)) / across));
        let stress = (sz * sz + 3.0 * (0.5 * tau).powi(2)).sqrt();
        // R9
        let bent = |f: f64| if d.off == 0.0 && d.beside == 0.0 || takes <= 0.0 { 1.0 } else {
            let i = (1.0 + (1.0 / takes - d.beside / d.off.abs().max(1e-9)) * self.grade.stiff / self.mean_stiff() * PI * d.off.abs() * t.carries().powi(3) / (8.0 * self.bends())).max(1.0);
            if f == 0.0 { 1.0 } else { i }
        };
        let swings = (bent(pull) * takes * pull - bent(low) * takes * low).abs() / (2.0 * t.area());
        let endless = 0.85 * (150.0 / t.d + 45.0);
        // R10
        let inner = self.hole.max(t.d);
        let press = |wide: f64| bolt / ring(wide, inner);
        let bears = |i: usize| self.layers.get(i).map_or(f64::INFINITY, |y| y.bears);
        let mut pressure = press(self.seat);
        let mut safe_press = bears(0) / pressure;
        if let End::Nut { wide } = self.end { let p = press(wide); let s = bears(self.layers.len() - 1) / p; if s < safe_press { pressure = p; safe_press = s; } }
        // R11
        let (thread_needs, thread_has) = match self.end { End::Tapped { breaks, deep, .. } => (self.thread_needs(breaks), deep), End::Nut { .. } => (0.0, 0.0) };
        // R12
        let left = may / d.scatter - (1.0 - takes) * pull - lost - warm.abs();
        let safe_slide = if by_rubbing > 0.0 { left / by_rubbing } else if needs > 0.0 { left / needs } else if pull > 0.0 { left / (0.01 * pull).max(1.0) } else { f64::INFINITY };
        let safe_shear = if d.shove > 0.0 { self.grade.shear * breaks * ring(t.carries(), self.bore) * d.faces.max(1.0) / d.shove } else { f64::INFINITY };
        Found { bolt_gives: gives, parts_give: parts, parts_beside: beside, parts_pulled: pulled, cone, cone_wide, takes, needs, settles: fz, lost, warm, least, most, may, torque, bolt, left, stress, swings, endless, pressure,
            safe_yield: yields / stress, safe_endless: if swings > 0.0 { endless / swings } else { f64::INFINITY }, safe_press, safe_slide, safe_shear, thread_needs, thread_has }
    }
}
impl Found {
    /// What is wrong with it, the worst first; nothing if it holds. The least values are those of the guideline, and 1.2 against sliding.
    pub fn weak(&self, moves: bool) -> Vec<(Weak, f64)> {
        let mut l = vec![(Weak::Tighten, self.may / self.most.max(1e-9)), (Weak::Yield, self.safe_yield), (Weak::Press, self.safe_press), (Weak::Slide, self.safe_slide / 1.2), (Weak::Shear, self.safe_shear / 1.1)];
        if moves { l.push((Weak::Endless, self.safe_endless / 1.2)); }
        if self.thread_needs > 0.0 { l.push((Weak::Thread, self.thread_has / self.thread_needs)); }
        l.retain(|w| w.1 < 1.0);
        l.sort_by(|a, b| a.1.total_cmp(&b.1));
        l
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weak { /** It can't be tightened enough. */ Tighten, Yield, Endless, Press, Slide, Shear, Thread }

/// A size one can buy: thread, six flats and the ring under them, the cap and the ring under it, the hole, both heads' heights and the nut's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size { pub name: &'static str, pub d: f64, pub pitch: f64, pub hex: f64, pub cap: f64, pub hole: f64 }
/// ISO 4014 and ISO 4762 (width of the ring on which the head presses, the least), ISO 273 middle (holes).
pub const SIZES: &[Size] = &[
    Size { name: "M3", d: 3.0, pitch: 0.5, hex: 4.57, cap: 5.07, hole: 3.4 }, Size { name: "M4", d: 4.0, pitch: 0.7, hex: 5.88, cap: 6.53, hole: 4.5 }, Size { name: "M5", d: 5.0, pitch: 0.8, hex: 6.88, cap: 8.03, hole: 5.5 },
    Size { name: "M6", d: 6.0, pitch: 1.0, hex: 8.88, cap: 9.38, hole: 6.6 }, Size { name: "M8", d: 8.0, pitch: 1.25, hex: 11.63, cap: 12.33, hole: 9.0 }, Size { name: "M10", d: 10.0, pitch: 1.5, hex: 14.63, cap: 15.33, hole: 11.0 },
    Size { name: "M12", d: 12.0, pitch: 1.75, hex: 16.63, cap: 17.23, hole: 13.5 }, Size { name: "M14", d: 14.0, pitch: 2.0, hex: 19.64, cap: 20.17, hole: 15.5 }, Size { name: "M16", d: 16.0, pitch: 2.0, hex: 22.49, cap: 23.17, hole: 17.5 },
    Size { name: "M20", d: 20.0, pitch: 2.5, hex: 28.19, cap: 28.87, hole: 22.0 }, Size { name: "M24", d: 24.0, pitch: 3.0, hex: 33.61, cap: 34.81, hole: 26.0 }, Size { name: "M30", d: 30.0, pitch: 3.5, hex: 42.75, cap: 43.61, hole: 33.0 },
    Size { name: "M36", d: 36.0, pitch: 4.0, hex: 51.11, cap: 52.54, hole: 39.0 },
];
pub const LONG: &[f64] = &[6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 55.0, 60.0, 65.0, 70.0, 80.0, 90.0, 100.0, 110.0, 120.0, 130.0, 140.0, 150.0, 160.0, 180.0, 200.0];
impl Size {
    /// The bolt of that size for these parts: the shortest length that reaches, with the thread it has. None if there is none that long.
    pub fn joint(&self, head: Head, grade: &Grade, layers: &[Layer], end: End) -> Option<(Joint, f64)> {
        let grip: f64 = layers.iter().map(|l| l.thick).sum();
        let wants = grip + match end { End::Nut { .. } => 0.9 * self.d + 2.0 * self.pitch, End::Tapped { deep, .. } => deep };
        let long = match end { End::Nut { .. } => LONG.iter().find(|l| **l >= wants - 1e-6), End::Tapped { .. } => LONG.iter().rev().find(|l| **l <= wants + 1e-6 && **l > grip + 0.8 * self.d * 0.5) }.copied()?;
        let thread = match head { Head::Cap => 2.0 * self.d + 12.0, Head::Hex => 2.0 * self.d + if long <= 125.0 { 6.0 } else { 12.0 } };
        let plain = if long - thread > 5.0 * self.pitch { (long - thread).min(grip) } else { 0.0 };
        let end = match end { End::Nut { wide } => End::Nut { wide: if wide > 0.0 { wide } else { self.hex } }, End::Tapped { stiff, breaks, wide, .. } => End::Tapped { stiff, breaks, deep: long - grip, wide } };
        Some((Joint { thread: Thread { d: self.d, pitch: self.pitch }, grade: *grade, head, seat: match head { Head::Hex => self.hex, Head::Cap => self.cap }, shank: if plain > 0.0 { vec![(plain, self.d)] } else { Vec::new() }, free: grip - plain, bore: 0.0, hole: self.hole, layers: layers.to_vec(), end, bending: None }, long))
    }
}
/// The smallest size that holds, with its length.
pub fn pick(head: Head, grade: &Grade, layers: &[Layer], end: End, d: &Duty) -> Option<(&'static Size, f64, Found)> {
    SIZES.iter().find_map(|s| {
        let end = match end { End::Tapped { stiff, breaks, deep, wide } if deep <= 0.0 => End::Tapped { stiff, breaks, deep: 2.0 * s.d, wide }, e => e };
        let (j, long) = s.joint(head, grade, layers, end)?;
        let f = j.check(d);
        f.weak(d.pull.0 != d.pull.1).is_empty().then_some((s, long, f))
    })
}

/// Several bolts in one face that share a force and a moment: what comes on each, along it and across it. All points in the plane z = 0, the
/// force at `at`. Like rivets on a stiff plate: the force in equal shares, the moments by the distance from their middle.
pub fn share(bolts: &[[f64; 2]], force: [f64; 3], at: [f64; 3], moment: [f64; 3]) -> Vec<(f64, f64)> {
    let n = bolts.len() as f64;
    if bolts.is_empty() { return Vec::new(); }
    let mid = [bolts.iter().map(|b| b[0]).sum::<f64>() / n, bolts.iter().map(|b| b[1]).sum::<f64>() / n];
    let r = [at[0] - mid[0], at[1] - mid[1], at[2]];
    let m = [moment[0] + r[1] * force[2] - r[2] * force[1], moment[1] + r[2] * force[0] - r[0] * force[2], moment[2] + r[0] * force[1] - r[1] * force[0]];
    let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
    for b in bolts { let (x, y) = (b[0] - mid[0], b[1] - mid[1]); xx += x * x; yy += y * y; xy += x * y; }
    // a pull of p·x + q·y on each bolt that makes the moments mx and my
    let det = xx * yy - xy * xy;
    let (p, q) = if det > 1e-9 * (xx + yy).powi(2) { ((-m[1] * yy - m[0] * xy) / det, (m[0] * xx + m[1] * xy) / det) } else if xx + yy > 0.0 {
        // all in one row: only the moment across the row can be held
        let (s, c, k) = (xx + yy, (xx / (xx + yy)).sqrt(), (yy / (xx + yy)).sqrt() * if xy < 0.0 { -1.0 } else { 1.0 });
        let pull = (m[0] * k - m[1] * c) / s;
        (pull * c, pull * k)
    } else { (0.0, 0.0) };
    let polar = xx + yy;
    bolts.iter().map(|b| {
        let (x, y) = (b[0] - mid[0], b[1] - mid[1]);
        let turn = if polar > 0.0 { m[2] / polar } else { 0.0 };
        (force[2] / n + p * x + q * y, (force[0] / n - turn * y).hypot(force[1] / n + turn * x))
    }).collect()
}

/// What parts are made of that bolts hold together: stiffness, the pressure they bear under a head (VDI 2230, table A9), what they break at and how
/// they grow. The plastics are rough: they creep, and nothing in the guideline covers them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stuff { pub key: &'static str, pub name: &'static str, pub stiff: f64, pub bears: f64, pub breaks: f64, pub grows: f64, pub creeps: bool }
const fn stuff(key: &'static str, name: &'static str, n: [f64; 4], creeps: bool) -> Stuff { Stuff { key, name, stiff: n[0], bears: n[1], breaks: n[2], grows: n[3] * 1e-6, creeps } }
pub const PARTS: &[Stuff] = &[
    stuff("S235", word!("S235 structural steel"), [205_000.0, 490.0, 360.0, 11.5], false),
    stuff("S355", word!("S355 structural steel"), [205_000.0, 760.0, 490.0, 11.5], false),
    stuff("C45", word!("C45 steel, tempered"), [205_000.0, 770.0, 700.0, 11.5], false),
    stuff("42CrMo4", word!("42CrMo4 steel, tempered"), [205_000.0, 1300.0, 1000.0, 11.5], false),
    stuff("16MnCr5", word!("16MnCr5 steel, hard skin"), [205_000.0, 1300.0, 1000.0, 11.5], false),
    stuff("1.4301", word!("Stainless steel 1.4301"), [200_000.0, 630.0, 500.0, 16.5], false),
    stuff("GJL-250", word!("Grey cast iron GJL-250"), [110_000.0, 850.0, 250.0, 10.0], false),
    stuff("GJS-400", word!("Nodular cast iron GJS-400"), [169_000.0, 600.0, 400.0, 12.5], false),
    stuff("6082", word!("Aluminium 6082 T6"), [70_000.0, 260.0, 310.0, 23.4], false),
    stuff("7075", word!("Aluminium 7075 T6"), [71_000.0, 410.0, 540.0, 23.4], false),
    stuff("AlSi10Mg", word!("Cast aluminium AlSi10Mg"), [75_000.0, 220.0, 240.0, 21.0], false),
    stuff("CuZn39Pb3", word!("Brass CuZn39Pb3"), [97_000.0, 300.0, 430.0, 21.0], false),
    stuff("POM", word!("POM (acetal), creeps"), [2_800.0, 60.0, 65.0, 110.0], true),
    stuff("PA6-GF30", word!("PA6 with glass fibre, creeps"), [6_000.0, 80.0, 110.0, 35.0], true),
];
pub fn part(key: &str) -> Option<&'static Stuff> { PARTS.iter().find(|p| p.key == key) }
