//! What notches take from a shaft that turns, and how safe it is for ever (DIN 743:2012). Nominal stresses; the factors of part 2.
use crate::line::{resists, ring};
use crate::stuff::{Kind, Steel};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Notch {
    /** Nothing but its skin. */ Smooth,
    /** A step up to `big`, rounded with r. */ Shoulder { r: f64, big: f64 },
    /** The groove of a retaining ring; the width asked for is that at its bottom. */ Ring { deep: f64, wide: f64, r: f64 },
    /** A round groove. */ Round { deep: f64, r: f64 },
    /** The end of a groove for a key; two of them over each other. */ Key { two: bool },
    /** A hub or a bearing pressed on. */ Press,
    /** A hole across. */ Hole { d: f64 },
    /** Factors somebody knows: bending and pulling, twisting. */ Known { bend: f64, twist: f64 },
}
/// Factors of a notch: pulled, bent, twisted.
pub type Three = [f64; 3];

/// How a notch counts for a steel: β of part 2, and whether roughness still has to be added. `grows`: the stress at its bottom by shape alone, α.
pub fn factors(n: Notch, s: &Steel, d: f64) -> (Three, Option<Three>) {
    let (kb, ks) = s.size(d);
    let (breaks, yields) = (s.breaks * kb, s.yields * ks);
    // n of equation 7 and following: soft steels feel a sharp notch less
    let feels = |slope: f64| if s.kind == Kind::Case { 1.0 + slope.sqrt() * 10f64.powf(-0.7) } else { 1.0 + slope.sqrt() * 10f64.powf(-(0.33 + yields / 712.0)) };
    let part = |a: f64, slope: f64| (a / feels(slope)).max(1.0);
    match n {
        Notch::Smooth => ([1.0; 3], None),
        Notch::Shoulder { r, big } => {
            let t = ((big - d) / 2.0).max(1e-3);
            let r = r.max(0.01);
            let a = |a: f64, b: f64, c: f64| 1.0 + 1.0 / (a * r / t + 2.0 * b * r / d * (1.0 + 2.0 * r / d).powi(2) + c * (r / t).powi(3) * d / big).sqrt();
            let al = [a(0.62, 5.8, 0.2), a(0.62, 3.5, 0.2), a(3.4, 19.0, 1.0)];
            let phi = if d / big > 0.67 && r > 0.0 { 1.0 / (4.0 * (t / r).sqrt() + 2.0) } else { 0.0 };
            let g = 2.3 * (1.0 + phi) / r;
            ([part(al[0], g), part(al[1], g), part(al[2], 1.15 / r)], Some(al))
        }
        Notch::Round { deep, r } => {
            let (t, r) = (deep.max(1e-3), r.max(0.01));
            let a = |a: f64, b: f64| 1.0 + 1.0 / (a * r / t + 2.0 * b * r / d * (1.0 + 2.0 * r / d).powi(2)).sqrt();
            let al = [a(0.22, 1.37), a(0.20, 2.75), a(0.7, 10.3)];
            let phi = 1.0 / (4.0 * (t / r).sqrt() + 2.0);
            let g = 2.0 * (1.0 + phi) / r;
            ([part(al[0], g), part(al[1], g), part(al[2], 1.0 / r)], Some(al))
        }
        Notch::Ring { deep, wide, r } => {
            let sharp = 10f64.powf(-(0.514 + 0.00152 * yields));
            let x = (deep / (r + 2.9 * sharp)).sqrt();
            let narrow = if wide / deep >= 1.4 || wide <= 0.0 { 1.0 } else { 1.08 * (wide / deep).powf(-0.2) };
            let y = (deep / (r + sharp)).sqrt();
            ([0.9 * (1.27 + 1.17 * x) * narrow, 0.9 * (1.14 + 1.08 * x) * narrow, (1.48 + 0.45 * y) * narrow.max(1.0)].map(|b: f64| b.clamp(1.0, 6.0)), None)
        }
        Notch::Key { two } => {
            let b = 3.0 * (breaks / 1000.0).powf(0.38) * if two { 1.15 } else { 1.0 };
            (thick([b, b, 0.56 * b + 0.1], d), None)
        }
        Notch::Press => { let b = 2.7 * (breaks / 1000.0).powf(0.43); (thick([b, b, 0.65 * b], d), None) }
        Notch::Hole { d: h } => {
            let x = (h / d).clamp(0.01, 0.6);
            let al = [3.0 - x, 3.0 - 2.8 * x.sqrt() + 1.4 * x, 2.023 - 1.125 * x.sqrt()].map(|a| a.max(1.0));
            let r = h / 2.0;
            ([part(al[0], 2.3 / r), part(al[1], 2.3 / r + 2.0 / d), part(al[2], 1.15 / r + 2.0 / d)], Some(al))
        }
        Notch::Known { bend, twist } => ([bend, bend, twist], None),
    }
}
/// The measured factors are for bars of 40 mm: K3, equation 9.
fn thick(b: Three, d: f64) -> Three { let k3 = |a: f64, d: f64| 1.0 - 0.2 * a.log10() * (d.max(7.5) / 7.5).log10() / 20f64.log10(); b.map(|a| a * k3(a, 40.0) / k3(a, d)) }

/// Swing and middle of the three stresses in a section: pulled, bent, twisted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Strain { pub swing: Three, pub mean: Three }
/// What goes through a section: along, bending, twisting, each as swing and middle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cut { pub along: (f64, f64), pub bend: (f64, f64), pub twist: (f64, f64) }
/// What carries in a section: area and both resistances, the notch's own loss of metal taken off where DIN 743 does.
pub fn section(d: f64, bore: f64, n: Notch) -> (f64, f64, f64) {
    let (a, w) = (ring(d, bore), resists(d, bore));
    match n { Notch::Hole { d: h } => { let x = (h / d).min(0.6); (a - h * (d - bore), w * (1.0 - 1.7 * x).max(0.1), 2.0 * w * (1.0 - 0.9 * x).max(0.1)) } _ => (a, w, 2.0 * w) }
}
pub fn strain(c: &Cut, d: f64, bore: f64, n: Notch) -> Strain {
    let (a, w, wt) = section(d, bore, n);
    Strain { swing: [c.along.0 / a, c.bend.0 / w, c.twist.0 / wt], mean: [c.along.1 / a, c.bend.1 / w, c.twist.1 / wt] }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Safe {
    /// For ever, and against bending for good at the worst moment.
    pub endless: f64,
    pub still: f64,
    /// The whole factors K and what the notched bar stands: pulled, bent, twisted.
    pub k: Three,
    pub stands: Three,
    pub beta: Three,
    pub strain: Strain,
}
/// How safe a section is (part 1, equations 2 to 40). `thick`: the width of the bar it was cut from; `rough`: Rz in µm; `peak`: how much more than
/// swing and middle together comes once in a while.
pub fn safe(s: &Steel, c: &Cut, d: f64, bore: f64, thick: f64, n: Notch, rough: f64, peak: f64) -> Safe {
    let (kb, ks) = s.size(thick.max(d));
    let (breaks, yields) = (s.breaks * kb, s.yields * ks);
    let (beta, _) = factors(n, s, d);
    // K2, equations 18 and 19: a thin bar stands more bending than a thick one
    let k2 = if d <= 7.5 { 1.0 } else { 1.0 - 0.2 * (d.min(150.0) / 7.5).log10() / 20f64.log10() };
    // K_F, equation 21. The factors of a key are measured with Rz 20 and those of a press fit have it in them.
    let skin = |rz: f64| if rz <= 1.0 { 1.0 } else { 1.0 - 0.22 * rz.log10() * ((breaks.min(2000.0) / 20.0).log10() - 1.0) };
    let kf = match n { Notch::Press | Notch::Known { .. } => 1.0, Notch::Key { .. } | Notch::Ring { .. } => (skin(rough) / skin(20.0)).min(1.0), _ => skin(rough) };
    let kft = 0.575 * kf + 0.425;
    let k = [beta[0] + 1.0 / kf - 1.0, beta[1] / k2 + 1.0 / kf - 1.0, beta[2] / k2 + 1.0 / kft - 1.0];
    let bare = [s.pulled() * kb, s.bent() * kb, s.twisted() * kb];
    let stands = [bare[0] / k[0], bare[1] / k[1], bare[2] / k[2]];
    let st = strain(c, d, bore, n);
    // how much the middle stress costs, equations 20 to 25, with the middle of all three together
    let mid = ((st.mean[0] + st.mean[1]).powi(2) + 3.0 * st.mean[2].powi(2)).sqrt();
    let psi = [stands[0] / (2.0 * breaks - stands[0]), stands[1] / (2.0 * breaks - stands[1]), stands[2] / (2.0 * breaks - stands[2])];
    let left = [(stands[0] - psi[0] * mid).max(1e-3), (stands[1] - psi[1] * mid).max(1e-3), (stands[2] - psi[2] * mid / 3f64.sqrt()).max(1e-3)];
    let x = ((st.swing[0].abs() / left[0] + st.swing[1].abs() / left[1]).powi(2) + (st.swing[2].abs() / left[2]).powi(2)).sqrt();
    // and the worst moment, equation 27: a bent or twisted bar gives first outside and is held by its middle
    let hold = if bore > 0.0 { 1.0 } else { 1.2 };
    let top = |i: usize| (st.swing[i].abs() + st.mean[i].abs()) * peak;
    let y = ((top(0) / yields + top(1) / (yields * hold)).powi(2) + (top(2) * 3f64.sqrt() / (yields * hold)).powi(2)).sqrt();
    Safe { endless: if x > 0.0 { 1.0 / x } else { f64::INFINITY }, still: if y > 0.0 { 1.0 / y } else { f64::INFINITY }, k, stands, beta, strain: st }
}

/// The American way to the same question (Shigley, chapter 7): what is left by four lines through the swing and the middle of the stress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line { Goodman, Gerber, Ellipse, Soderberg }
/// `se`: what the finished shaft stands for ever; `kf`, `kfs`: the factors of the notch, bent and twisted; `cut` with bending and twisting.
pub fn american(line: Line, c: &Cut, d: f64, kf: f64, kfs: f64, se: f64, breaks: f64, yields: f64) -> f64 {
    let p = 16.0 / (PI * d.powi(3));
    let a = p * (4.0 * (kf * c.bend.0).powi(2) + 3.0 * (kfs * c.twist.0).powi(2)).sqrt();
    let m = p * (4.0 * (kf * c.bend.1).powi(2) + 3.0 * (kfs * c.twist.1).powi(2)).sqrt();
    match line {
        Line::Goodman => 1.0 / (a / se + m / breaks),
        Line::Soderberg => 1.0 / (a / se + m / yields),
        Line::Ellipse => 1.0 / ((a / se).powi(2) + (m / yields).powi(2)).sqrt(),
        Line::Gerber => if a <= 0.0 { breaks / m } else { 1.0 / (a / (2.0 * se) * (1.0 + (1.0 + (2.0 * m * se / (a * breaks)).powi(2)).sqrt())) },
    }
}
/// The same against bending for good (7-16).
pub fn american_yield(c: &Cut, d: f64, kf: f64, kfs: f64, yields: f64) -> f64 {
    let p = 16.0 / (PI * d.powi(3));
    yields / (p * (4.0 * (kf * (c.bend.0 + c.bend.1)).powi(2) + 3.0 * (kfs * (c.twist.0 + c.twist.1)).powi(2)).sqrt())
}
