//! What gears are made of. The limits of the steels are the lines of ISO 6336-5 for usual quality (MQ); those of plastics are rough and say so.
use ecad_say::word;

/// How a material behaves in ISO 6336.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { /** Soft or hardened all through. */ Through, /** A hard skin: case-hardened. */ Case, /** Hardened by flame or induction. */ Induction, Nitrided, Cast, Nodular, /** Moulded or milled plastic. */ Plastic, /** Plastic laid down in layers. */ Printed }
impl Kind {
    pub fn is_plastic(self) -> bool { matches!(self, Kind::Plastic | Kind::Printed) }
    pub fn is_hard(self) -> bool { matches!(self, Kind::Case | Kind::Induction) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stuff {
    pub key: &'static str,
    pub name: &'static str,
    pub kind: Kind,
    /// What a tooth root and a flank stand for a very long time, in N/mm².
    pub bend: f64,
    pub press: f64,
    /// Hardness after Brinell or Vickers; where it begins to give, in N/mm².
    pub hard: f64,
    pub yields: f64,
    pub stiff: f64,
    pub cross: f64,
    /// In g/cm³.
    pub dense: f64,
    /// The warmest it may be while it carries, in °C. 0: of no matter here.
    pub warm: f64,
}
const fn steel(key: &'static str, name: &'static str, kind: Kind, bend: f64, press: f64, hard: f64, yields: f64) -> Stuff { Stuff { key, name, kind, bend, press, hard, yields, stiff: 206_000.0, cross: 0.3, dense: 7.83, warm: 0.0 } }
const fn soft(key: &'static str, name: &'static str, kind: Kind, bend: f64, press: f64, stiff: f64, yields: f64, dense: f64, warm: f64) -> Stuff { Stuff { key, name, kind, bend, press, hard: 0.0, yields, stiff, cross: 0.38, dense, warm } }

/// The plastics: a quarter of the strength in a tensile test for a tooth root that is bent ten million times, a fifth less again and layers for
/// printed ones; the flank by the same share of its hardness. Rough on purpose: a print of somebody else's machine can be half as strong.
pub const ALL: &[Stuff] = &[
    steel("16MnCr5", word!("16MnCr5 steel, case-hardened"), Kind::Case, 430.0, 1500.0, 700.0, 695.0),
    steel("18CrNiMo7-6", word!("18CrNiMo7-6 steel, case-hardened"), Kind::Case, 500.0, 1500.0, 720.0, 850.0),
    steel("42CrMo4-nitrided", word!("42CrMo4 steel, nitrided"), Kind::Nitrided, 370.0, 1000.0, 550.0, 900.0),
    steel("31CrMoV9", word!("31CrMoV9 steel, nitrided"), Kind::Nitrided, 425.0, 1250.0, 800.0, 900.0),
    steel("42CrMo4-hard", word!("42CrMo4 steel, induction-hardened"), Kind::Induction, 365.0, 1180.0, 550.0, 900.0),
    steel("42CrMo4", word!("42CrMo4 steel, tempered to 300 HV"), Kind::Through, 314.0, 767.0, 300.0, 750.0),
    steel("34CrNiMo6", word!("34CrNiMo6 steel, tempered to 250 HV"), Kind::Through, 290.0, 700.0, 250.0, 800.0),
    steel("C45", word!("C45 steel, tempered to 210 HV"), Kind::Through, 213.0, 554.0, 210.0, 430.0),
    steel("S235", word!("S235 structural steel"), Kind::Through, 124.0, 310.0, 120.0, 235.0),
    Stuff { key: "GJS-600", name: word!("Nodular cast iron GJS-600"), kind: Kind::Nodular, bend: 203.0, press: 555.0, hard: 240.0, yields: 370.0, stiff: 174_000.0, cross: 0.275, dense: 7.2, warm: 0.0 },
    Stuff { key: "GJL-250", name: word!("Grey cast iron GJL-250"), kind: Kind::Cast, bend: 61.0, press: 344.0, hard: 205.0, yields: 165.0, stiff: 110_000.0, cross: 0.26, dense: 7.2, warm: 0.0 },
    soft("POM", word!("POM (acetal)"), Kind::Plastic, 16.0, 42.0, 2_800.0, 65.0, 1.41, 80.0),
    soft("PA66", word!("PA66 (nylon)"), Kind::Plastic, 15.0, 40.0, 1_700.0, 60.0, 1.14, 80.0),
    soft("PEEK", "PEEK", Kind::Plastic, 25.0, 65.0, 3_700.0, 98.0, 1.3, 130.0),
    soft("PLA", word!("PLA, printed"), Kind::Printed, 9.0, 26.0, 2_600.0, 45.0, 1.24, 45.0),
    soft("PETG", word!("PETG, printed"), Kind::Printed, 8.0, 22.0, 1_800.0, 40.0, 1.27, 60.0),
    soft("ABS", word!("ABS or ASA, printed"), Kind::Printed, 6.5, 19.0, 1_900.0, 33.0, 1.05, 75.0),
    soft("PA12", word!("PA12 (nylon), printed from powder"), Kind::Printed, 9.5, 28.0, 1_600.0, 46.0, 1.01, 80.0),
    soft("PA6-CF", word!("Nylon with carbon fibre, printed"), Kind::Printed, 12.0, 32.0, 4_500.0, 70.0, 1.18, 100.0),
    soft("Resin", word!("Tough resin, printed"), Kind::Printed, 8.0, 24.0, 1_800.0, 42.0, 1.18, 45.0),
];
pub fn find(key: &str) -> Option<&'static Stuff> { ALL.iter().find(|s| s.key == key) }
