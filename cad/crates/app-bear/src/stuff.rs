//! What shafts are made of, and how a steel gets weaker where it is thick (DIN 743-3).

use ecad_say::word;

/// How a steel was treated. It decides how its strength falls with its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { /** Rolled as it is, or normalised. */ Plain, /** Hardened and tempered. */ Tempered, /** A hard skin over a tough core. */ Case, Stainless }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steel {
    pub key: &'static str,
    pub name: &'static str,
    pub kind: Kind,
    /// Breaks at, and begins to give at, both for a test bar of `reference` mm.
    pub breaks: f64,
    pub yields: f64,
    pub reference: f64,
    pub stiff: f64,
    pub dense: f64,
}
const fn of(key: &'static str, name: &'static str, kind: Kind, breaks: f64, yields: f64, stiff: f64) -> Steel { Steel { key, name, kind, breaks, yields, reference: 16.0, stiff, dense: 7.85 } }

/// The values for 16 mm after EN 10025-2, EN 10083, EN 10084 (core) and EN 10088-3. The keys are those of the gears where both have the same steel.
pub const ALL: &[Steel] = &[
    of("S235", word!("S235 structural steel"), Kind::Plain, 360.0, 235.0, 210_000.0),
    of("S355", word!("S355 structural steel"), Kind::Plain, 470.0, 355.0, 210_000.0),
    of("E335", word!("E335 machine steel"), Kind::Plain, 590.0, 335.0, 210_000.0),
    of("C45", word!("C45 steel, tempered"), Kind::Tempered, 700.0, 490.0, 210_000.0),
    of("42CrMo4", word!("42CrMo4 steel, tempered"), Kind::Tempered, 1100.0, 900.0, 210_000.0),
    of("34CrNiMo6", word!("34CrNiMo6 steel, tempered"), Kind::Tempered, 1200.0, 1000.0, 210_000.0),
    of("30CrNiMo8", word!("30CrNiMo8 steel, tempered"), Kind::Tempered, 1250.0, 1050.0, 210_000.0),
    of("16MnCr5", word!("16MnCr5 steel, case-hardened"), Kind::Case, 1000.0, 695.0, 210_000.0),
    of("18CrNiMo7-6", word!("18CrNiMo7-6 steel, case-hardened"), Kind::Case, 1200.0, 850.0, 210_000.0),
    of("1.4301", word!("Stainless steel 1.4301 (304)"), Kind::Stainless, 500.0, 190.0, 200_000.0),
    of("1.4305", word!("Stainless steel 1.4305 (303)"), Kind::Stainless, 500.0, 190.0, 200_000.0),
    of("1.4057", word!("Stainless steel 1.4057, tempered"), Kind::Stainless, 800.0, 600.0, 215_000.0),
];
pub fn find(key: &str) -> Option<&'static Steel> { ALL.iter().find(|s| s.key == key) }

impl Steel {
    /// What is left of its strength and of its yield point where the bar is `d` thick: K1(d), DIN 743-2, equations 11 to 16.
    pub fn size(&self, d: f64) -> (f64, f64) {
        let fall = |from: f64, by: f64, d: f64| if d <= from { 1.0 } else { 1.0 - by * (d.min(300.0) / from).log10() };
        match self.kind {
            Kind::Plain => (if d <= 100.0 { 1.0 } else { fall(100.0, 0.23, d) }, fall(32.0, 0.26, d)),
            Kind::Tempered => (fall(16.0, 0.26, d), fall(16.0, 0.34, d)),
            Kind::Case if self.key.contains("NiMo") => (fall(16.0, 0.26, d), fall(16.0, 0.34, d)),
            Kind::Case => (fall(16.0, 0.41, d), fall(16.0, 0.41, d)),
            Kind::Stainless => (1.0, 1.0),
        }
    }
    /// What a smooth bar stands for ever when it is bent to and fro, pulled and pushed, and twisted to and fro (DIN 743-3).
    pub fn bent(&self) -> f64 { 0.5 * self.breaks }
    pub fn pulled(&self) -> f64 { 0.4 * self.breaks }
    pub fn twisted(&self) -> f64 { 0.3 * self.breaks }
    pub fn shear(&self) -> f64 { self.stiff / 2.6 }
}
