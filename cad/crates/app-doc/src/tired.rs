//! How often a load may come: how strong a metal is at last, how much of that it stands for ever or nearly so, and what its surface,
//! its size and a steady pull take away. After Shigley's Mechanical Engineering Design (stress life), checked with its examples.
use crate::materials::{Group, Material};
use crate::trial::Skin;

/// What a material stands when it is bent to and fro.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tires {
    /// N/mm² at which it breaks when it is pulled once.
    pub breaks: f64,
    /// N/mm² that a polished sample stands to and fro, and how often. Steel stands it for ever, other metals only so often.
    pub stands: f64, pub often: f64, pub ever: bool,
    /// Nobody has measured it for this material: taken from its strength as is usual for its kind.
    pub guess: bool,
}
/// Ultimate and fatigue strength in N/mm², and after how many times. MakeItFrom, ASM and the sheets named in `materials.rs`, December 2026.
#[rustfmt::skip]
const KNOWN: [(&str, f64, f64, f64); 24] = [
    ("al6061", 310.0, 97.0, 5e8), ("al7075", 572.0, 159.0, 5e8), ("al6082", 310.0, 95.0, 5e8), ("al5083", 290.0, 110.0, 5e8), ("al2024", 483.0, 138.0, 5e8), ("a380", 320.0, 110.0, 5e8),
    ("steel", 490.0, 245.0, 1e6), ("s235", 360.0, 180.0, 1e6), ("c45", 580.0, 290.0, 1e6), ("42crmo4", 1000.0, 500.0, 1e6),
    ("inox", 520.0, 208.0, 1e6), ("316l", 490.0, 196.0, 1e6), ("430", 450.0, 200.0, 1e6), ("17-4", 1310.0, 520.0, 1e7),
    ("iron", 250.0, 100.0, 1e6), ("gjs400", 400.0, 180.0, 1e7),
    ("brass", 340.0, 110.0, 1e8), ("copper", 220.0, 70.0, 1e8), ("bronze", 340.0, 120.0, 1e8),
    ("ti2", 420.0, 210.0, 1e7), ("ti64", 1000.0, 500.0, 1e7), ("zamak", 280.0, 48.0, 5e8), ("az31", 250.0, 90.0, 5e8), ("in718", 1375.0, 480.0, 1e8),
];
impl Material {
    /// None where nobody can say it in good faith: plastic, prints, wood, glass and circuit boards.
    pub fn tires(&self) -> Option<Tires> {
        if !self.group.metal() || !self.known() { return None; }
        let ever = matches!(self.group, Group::Steel | Group::Stainless | Group::Iron);
        if let Some(k) = KNOWN.iter().find(|k| k.0 == self.id || self.like == Some(crate::materials::material(k.0).name)) { return Some(Tires { breaks: k.1, stands: k.2, often: k.3, ever, guess: self.like.is_some() }); }
        // one of the user's own: it breaks not far above where it yields
        let breaks = self.yields * if self.yields < 500.0 { 1.25 } else { 1.1 };
        let (share, most, often) = match self.group { Group::Steel | Group::Stainless => (0.4, 700.0, 1e6), Group::Titanium => (0.45, 550.0, 1e7), Group::Iron => (0.35, 300.0, 1e7), Group::Copper => (0.3, 150.0, 1e8), _ => (0.3, 130.0, 5e8) };
        Some(Tires { breaks, stands: (share * breaks).min(most), often, ever, guess: true })
    }
}
/// Which share of the strength of a polished sample is left with this surface.
pub fn surface(skin: Skin, breaks: f64) -> f64 { let (a, b) = match skin { Skin::Smooth => (1.38, -0.067), Skin::Machined => (3.04, -0.217), Skin::Rolled => (38.6, -0.650), Skin::Raw => (54.9, -0.758) }; (a * breaks.max(60.0).powf(b)).min(1.0) }
/// Which share is left because a part is larger than a sample and pulled all through, and because of 100 parts 99 shall last.
pub const LARGER: f64 = 0.85;
pub const SURE: f64 = 0.814;

impl Tires {
    /// Which share of `breaks` it stands a thousand times.
    fn soon(&self) -> f64 { let k = self.breaks / 6.894_757; if k < 70.0 { 0.9 } else { (1.06 - 2.8e-3 * k + 6.9e-6 * k * k).clamp(0.77, 0.9) } }
    /// How often a stress `to_and_fro` around a steady one can come until a crack is there. `left` is the share of `stands` that is left.
    /// Infinite: for ever.
    pub fn lasts(&self, to_and_fro: f64, steady: f64, left: f64) -> f64 {
        if to_and_fro <= 0.0 { return f64::INFINITY; }
        // what is pulled all the time gets tired sooner (Goodman); what is pressed is not taken as better
        let room = 1.0 - steady.max(0.0) / self.breaks;
        if room <= 0.0 { return 0.0; }
        let s = to_and_fro / room;
        let (end, begin) = (self.stands * left, self.soon() * self.breaks);
        if s <= end { return if self.ever { f64::INFINITY } else { self.often }; }
        if s >= self.breaks { return 0.0; }
        let b = (begin / end).log10() / (self.often.log10() - 3.0);
        if s >= begin { return 1000f64.powf((self.breaks / s).ln() / (self.breaks / begin).ln()); }
        1000.0 * (begin / s).powf(1.0 / b)
    }
    /// How many times larger both may be so that they can come `often`.
    pub fn room(&self, to_and_fro: f64, steady: f64, left: f64, often: f64) -> f64 {
        let ok = |k: f64| self.lasts(to_and_fro * k, steady * k, left) >= often.min(if self.ever { f64::INFINITY } else { self.often });
        let (mut lo, mut hi) = (1e-6, 1e6);
        if !ok(lo) { return 0.0; }
        if ok(hi) { return f64::INFINITY; }
        for _ in 0..80 { let m = f64::sqrt(lo * hi); if ok(m) { lo = m; } else { hi = m; } }
        lo
    }
}
/// The stress to and fro, N/mm², that the thread of a rolled steel screw stands two million times, whatever its strength (VDI 2230).
pub fn thread_stands(d: f64) -> f64 { 0.85 * (150.0 / d + 45.0) }
/// How often it stands `to_and_fro`.
pub fn thread_lasts(d: f64, to_and_fro: f64) -> f64 { let s = thread_stands(d); if to_and_fro <= s { f64::INFINITY } else { 2e6 * (s / to_and_fro).powi(3) } }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::MATERIALS;

    /// Shigley, 10th edition, examples 6-2 and 6-9.
    #[test]
    fn as_in_the_book() {
        // SAE 1050: 105 kpsi, stands 52.5; 84.. kpsi after 1e4, and 55 kpsi lasts about 6e5 times
        let k = 6.894_757;
        let t = Tires { breaks: 105.0 * k, stands: 52.5 * k, often: 1e6, ever: true, guess: false };
        let n = t.lasts(55.0 * k, 0.0, 1.0);
        assert!((n / 5.7e5 - 1.0).abs() < 0.06, "{n}");
        // a stepped shaft: 690 breaks, 236 are left of 345, 335.1 at the step: 68 000 times
        let t = Tires { breaks: 690.0, stands: 345.0, often: 1e6, ever: true, guess: false };
        let n = t.lasts(335.1, 0.0, 236.0 / 345.0);
        println!("stepped shaft: {n:.0} times, in the book 68000");
        assert!((n.log10() / 68e3f64.log10() - 1.0).abs() < 0.01, "{n}");
        assert!(t.lasts(235.0, 0.0, 236.0 / 345.0).is_infinite());
        // pulled all the time as well: Goodman
        assert!(t.lasts(118.0, 345.0, 236.0 / 345.0).is_infinite() && t.lasts(119.0, 345.0, 236.0 / 345.0).is_finite());
    }
    #[test]
    fn more_is_never_better() {
        for m in MATERIALS.iter() {
            assert_eq!(m.tires().is_some(), m.group.metal(), "{}", m.id);
            let Some(t) = m.tires() else { continue };
            assert!(!t.guess && t.breaks >= m.yields && t.stands < 0.6 * t.breaks, "{}", m.id);
            let l: Vec<f64> = (1..200).map(|i| t.lasts(t.breaks * f64::from(i) / 199.0, 0.0, 0.5)).collect();
            assert!(l.windows(2).all(|w| w[1] <= w[0]), "{}", m.id);
            let k = t.room(100.0, 50.0, 0.5, 1e5);
            assert!((t.lasts(100.0 * k, 50.0 * k, 0.5) / 1e5 - 1.0).abs() < 1e-3 , "{}", m.id);
        }
        assert!((surface(Skin::Machined, 690.0) - 0.736).abs() < 0.002);
        let own = MATERIALS[0].called("Mine").unwrap();
        assert!(own.tires().unwrap().guess);
    }
}
