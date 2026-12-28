//! Values to look up: screws and materials.

/// Everything about a metric screw that a hole for it needs, in millimetres.
///
/// Looked up on 24 December 2026, each value in at least two places: threads ISO 262 and ISO 965, thread drills ISO 2306,
/// holes ISO 273 (medium), cap screws ISO 4762 with seats after DIN 974-1, flat heads ISO 10642 with cones after DIN 74 form F,
/// washers ISO 7089, nuts ISO 4032, inserts the standard series of CNC Kitchen. M1.6 has no flat head in ISO 10642; its cone
/// is that of ISO 15065. The cones of M2 and M2.5 and the seat depths below M3 rest on one source each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screw {
    pub name: &'static str,
    /// The thread's own diameter, and how far a turn goes.
    pub d: f64,
    pub pitch: f64,
    /// A hole it goes through.
    pub clear: f64,
    /// A hole to cut its thread in.
    pub tap: f64,
    /// The seat for the head of a cap screw: width and depth.
    pub sunk: (f64, f64),
    /// Width of a 90 degree cone that takes a flat head.
    pub cone: f64,
    /// The head of a cap screw: width and height, and its key.
    pub head: (f64, f64),
    pub key: f64,
    pub washer: (f64, f64),
    /// The nut: across its flats, and its height.
    pub nut: (f64, f64),
    /// A hole for a brass insert that is melted into plastic: width, and the least depth.
    pub insert: Option<(f64, f64)>,
}

pub const SCREWS: [Screw; 12] = [
    Screw { name: "M1.6", d: 1.6, pitch: 0.35, clear: 1.8, tap: 1.25, sunk: (3.5, 2.0), cone: 3.7, head: (3.0, 1.6), key: 1.5, washer: (4.0, 0.3), nut: (3.2, 1.3), insert: None },
    Screw { name: "M2", d: 2.0, pitch: 0.4, clear: 2.4, tap: 1.6, sunk: (4.4, 2.4), cone: 4.9, head: (3.8, 2.0), key: 1.5, washer: (5.0, 0.3), nut: (4.0, 1.6), insert: Some((3.2, 4.0)) },
    Screw { name: "M2.5", d: 2.5, pitch: 0.45, clear: 2.9, tap: 2.05, sunk: (5.5, 2.9), cone: 6.1, head: (4.5, 2.5), key: 2.0, washer: (6.0, 0.5), nut: (5.0, 2.0), insert: Some((4.0, 5.0)) },
    Screw { name: "M3", d: 3.0, pitch: 0.5, clear: 3.4, tap: 2.5, sunk: (6.5, 3.4), cone: 6.94, head: (5.5, 3.0), key: 2.5, washer: (7.0, 0.5), nut: (5.5, 2.4), insert: Some((4.0, 6.7)) },
    Screw { name: "M4", d: 4.0, pitch: 0.7, clear: 4.5, tap: 3.3, sunk: (8.0, 4.4), cone: 9.18, head: (7.0, 4.0), key: 3.0, washer: (9.0, 0.8), nut: (7.0, 3.2), insert: Some((5.7, 9.1)) },
    Screw { name: "M5", d: 5.0, pitch: 0.8, clear: 5.5, tap: 4.2, sunk: (10.0, 5.4), cone: 11.47, head: (8.5, 5.0), key: 4.0, washer: (10.0, 1.0), nut: (8.0, 4.7), insert: Some((6.5, 10.5)) },
    Screw { name: "M6", d: 6.0, pitch: 1.0, clear: 6.6, tap: 5.0, sunk: (11.0, 6.4), cone: 13.71, head: (10.0, 6.0), key: 5.0, washer: (12.0, 1.6), nut: (10.0, 5.2), insert: Some((8.1, 13.7)) },
    Screw { name: "M8", d: 8.0, pitch: 1.25, clear: 9.0, tap: 6.8, sunk: (15.0, 8.6), cone: 18.25, head: (13.0, 8.0), key: 6.0, washer: (16.0, 1.6), nut: (13.0, 6.8), insert: Some((9.7, 13.7)) },
    Screw { name: "M10", d: 10.0, pitch: 1.5, clear: 11.0, tap: 8.5, sunk: (18.0, 10.6), cone: 22.73, head: (16.0, 10.0), key: 8.0, washer: (20.0, 2.0), nut: (16.0, 8.4), insert: None },
    Screw { name: "M12", d: 12.0, pitch: 1.75, clear: 13.5, tap: 10.2, sunk: (20.0, 12.6), cone: 27.21, head: (18.0, 12.0), key: 10.0, washer: (24.0, 2.5), nut: (18.0, 10.8), insert: None },
    Screw { name: "M16", d: 16.0, pitch: 2.0, clear: 17.5, tap: 14.0, sunk: (26.0, 16.6), cone: 33.99, head: (24.0, 16.0), key: 14.0, washer: (30.0, 3.0), nut: (24.0, 14.8), insert: None },
    Screw { name: "M20", d: 20.0, pitch: 2.5, clear: 22.0, tap: 17.5, sunk: (33.0, 20.6), cone: 40.71, head: (30.0, 20.0), key: 17.0, washer: (37.0, 3.0), nut: (30.0, 18.0), insert: None },
];
/// What is used when nothing else is said.
pub const USUAL: &str = "M4";
pub fn screw(name: &str) -> Option<&'static Screw> { SCREWS.iter().find(|s| s.name == name) }

/// How a material looks on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish { Aluminium, Steel, White, Graphite, Green }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub id: &'static str,
    pub name: &'static str,
    /// Grams in a cubic centimetre.
    pub density: f64,
    /// Newtons on a square millimetre, for one times its length.
    pub stiffness: f64,
    /// How much thinner it gets when it is pulled longer.
    pub poisson: f64,
    /// Newtons on a square millimetre until it stays bent.
    pub yields: f64,
    /// How well it leads heat, W/(m K), and how much it grows, millionths of its length for one degree.
    pub leads: f64,
    pub grows: f64,
    /// Joules that make a gram one degree warmer.
    pub stores: f64,
    /// From this temperature on, °C, it is noticeably weaker than when it is cold.
    pub softens: f64,
    pub finish: Finish,
    /// Printed or moulded, so thinner walls hold.
    pub plastic: bool,
}
impl Material {
    /// Grams of a volume in cubic millimetres.
    pub fn grams(&self, volume: f64) -> f64 { volume * self.density / 1000.0 }
}

/// Warmth looked up on 28 December 2026: MakeItFrom, EN 1993-1-2, the data sheets of Swiss Steel (1.4301), Nolte and Direct Plastics
/// (PETG), Xometry and Formlabs (PA12). `softens` is a careful choice of ours, well below where the tables end.
pub const MATERIALS: [Material; 7] = [
    Material { id: "al6061", name: "Aluminium 6061-T6", density: 2.70, stiffness: 69e3, poisson: 0.33, yields: 276.0, leads: 167.0, grows: 23.6, stores: 0.896, softens: 100.0, finish: Finish::Aluminium, plastic: false },
    Material { id: "al7075", name: "Aluminium 7075-T6", density: 2.81, stiffness: 71.7e3, poisson: 0.33, yields: 503.0, leads: 130.0, grows: 23.4, stores: 0.96, softens: 100.0, finish: Finish::Aluminium, plastic: false },
    Material { id: "steel", name: "Steel S355", density: 7.85, stiffness: 210e3, poisson: 0.3, yields: 355.0, leads: 53.0, grows: 12.0, stores: 0.44, softens: 200.0, finish: Finish::Steel, plastic: false },
    Material { id: "inox", name: "Stainless 304", density: 8.0, stiffness: 193e3, poisson: 0.29, yields: 215.0, leads: 15.0, grows: 16.0, stores: 0.5, softens: 60.0, finish: Finish::Steel, plastic: false },
    Material { id: "petg", name: "PETG, printed", density: 1.27, stiffness: 2100.0, poisson: 0.38, yields: 47.0, leads: 0.2, grows: 68.0, stores: 1.2, softens: 60.0, finish: Finish::White, plastic: true },
    Material { id: "pa12", name: "Nylon PA12, printed", density: 1.01, stiffness: 1700.0, poisson: 0.39, yields: 48.0, leads: 0.2, grows: 111.0, stores: 1.6, softens: 50.0, finish: Finish::Graphite, plastic: true },
    Material { id: "fr4", name: "Circuit board, FR4", density: 1.9, stiffness: 22e3, poisson: 0.17, yields: 300.0, leads: 0.4, grows: 14.0, stores: 1.1, softens: 130.0, finish: Finish::Green, plastic: true },
];
/// Chips, sockets and all else on a board, taken together. Nobody chooses it for a part.
const ELECTRONICS: Material = Material { id: "electronics", name: "Electronics", density: 1.8, stiffness: 15e3, poisson: 0.3, yields: 60.0, leads: 1.0, grows: 10.0, stores: 0.9, softens: 85.0, finish: Finish::Graphite, plastic: true };

/// The first one for a name that is not known.
pub fn material(id: &str) -> &'static Material { if id == ELECTRONICS.id { &ELECTRONICS } else { MATERIALS.iter().find(|m| m.id == id).unwrap_or(&MATERIALS[0]) } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screw_fits_its_own_hole() {
        for s in SCREWS {
            assert!(s.tap < s.d && s.d < s.clear && s.clear < s.sunk.0 && s.head.0 < s.sunk.0 && s.head.1 < s.sunk.1 && s.key < s.head.0, "{}", s.name);
            assert!(s.cone > s.clear && s.washer.0 > s.clear && s.nut.0 > s.d && s.nut.1 < s.d, "{}", s.name);
            assert_eq!(screw(s.name), Some(&s));
            assert_eq!(s.name, format!("M{}", s.d));
            // the drill leaves between 60 and 100 percent of the thread standing
            let whole = 5.0 / 8.0 * 3f64.sqrt() * s.pitch;
            assert!((0.6..1.0).contains(&((s.d - s.tap) / whole)), "{}: {}", s.name, (s.d - s.tap) / whole);
            if let Some((w, t)) = s.insert { assert!(w > s.d && t > s.d, "{}", s.name); }
        }
        assert!(SCREWS.windows(2).all(|p| p[0].d < p[1].d && p[0].clear < p[1].clear && p[0].sunk.0 < p[1].sunk.0 && p[0].cone < p[1].cone));
        assert!(screw(USUAL).is_some());
        assert_eq!(screw("M7"), None);
        // A litre of water would weigh a kilogram; a cube of steel of 10 cm nearly eight.
        assert!((material("steel").grams(1e6) - 7850.0).abs() < 1e-6);
        assert_eq!(material("?").id, "al6061");
    }
}
