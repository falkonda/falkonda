//! Values to look up: screws and materials.

use ecad_say::{Said, say};
pub use crate::materials::*;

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

impl Screw {
    /// Its size without its thread: `1/4` of `1/4-20 UNC`.
    pub fn short(&self) -> &'static str { self.name.split_once('-').map_or(self.name, |n| n.0) }
    pub fn is_inch(&self) -> bool { !self.name.starts_with('M') }
    /// The whole angle of a cone for its flat head.
    pub fn lean(&self) -> f64 { if self.is_inch() { 82.0 } else { 90.0 } }
    /// How deep a cone for its flat head goes that is `w` wide and ends in a bore of `d`.
    pub fn cone_deep(&self, w: f64, d: f64) -> f64 { cone_deep(w, d, self.lean()) }
    /// How far a turn of it goes, as it is written: a length, or how many turns there are on an inch.
    pub fn turns(&self) -> Said { if self.is_inch() { say!("{} on an inch", crate::sums::number((INCH / self.pitch * 2.0).round() / 2.0)) } else { say!("{} mm", crate::sums::number(self.pitch)) } }
}
/// How deep a cone goes that leans this much in all, `w` wide at its mouth and `d` at its end.
pub fn cone_deep(w: f64, d: f64, lean: f64) -> f64 { (w - d) / 2.0 / (lean / 2.0).to_radians().tan() }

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
pub fn screw(name: &str) -> Option<&'static Screw> { SCREWS.iter().chain(&INCHES).find(|s| s.name == name) }
/// The same without minding how it is written: `1/4-20`, `10-32 unf` or `#10-32UNF`.
pub fn screw_said(said: &str) -> Option<&'static Screw> {
    let plain = |s: &str| s.chars().filter(|c| !c.is_whitespace() && *c != '#' && *c != '"').collect::<String>().to_uppercase();
    let p = plain(said);
    SCREWS.iter().chain(&INCHES).find(|s| { let n = plain(s.name); n == p || s.is_inch() && (n.trim_end_matches("UNC") == p || n.trim_end_matches("UNF") == p) })
}

pub const INCH: f64 = 25.4;
/// The numbers of a size in inches: the hole it goes through and its drill, the seat for a cap screw, the cone, the head and its key, the washer, the nut.
const fn inch(name: &'static str, turns: f64, tap: f64, [d, clear, seat, cone, head, high, key, wide, thick, flats, nut]: [f64; 11]) -> Screw {
    const fn mm(v: f64) -> f64 { (v * INCH * 1000.0 + 0.5).floor() / 1000.0 }
    Screw { name, d: d * INCH, pitch: INCH / turns, clear: mm(clear), tap: mm(tap), sunk: (mm(seat), mm(high + 1.0 / 64.0)), cone: mm(cone), head: (mm(head), mm(high)), key: mm(key), washer: (mm(wide), mm(thick)), nut: (mm(flats), mm(nut)), insert: None }
}
const N2: [f64; 11] = [0.086, 0.102, 0.1875, 0.197, 0.140, 0.086, 0.078125, 0.250, 0.020, 0.1875, 0.066];
const N4: [f64; 11] = [0.112, 0.1285, 0.21875, 0.255, 0.183, 0.112, 0.09375, 0.312, 0.032, 0.250, 0.098];
const N6: [f64; 11] = [0.138, 0.170, 0.28125, 0.307, 0.226, 0.138, 0.109375, 0.375, 0.049, 0.3125, 0.114];
const N8: [f64; 11] = [0.164, 0.196, 0.3125, 0.359, 0.270, 0.164, 0.140625, 0.438, 0.049, 0.34375, 0.130];
const N10: [f64; 11] = [0.190, 0.221, 0.375, 0.411, 0.312, 0.190, 0.15625, 0.500, 0.049, 0.375, 0.130];
const I4: [f64; 11] = [0.25, 0.281, 0.4375, 0.531, 0.375, 0.25, 0.1875, 0.625, 0.065, 0.4375, 0.226];
const I5: [f64; 11] = [0.3125, 0.34375, 0.53125, 0.656, 0.469, 0.3125, 0.25, 0.688, 0.065, 0.5, 0.273];
const I6: [f64; 11] = [0.375, 0.40625, 0.625, 0.781, 0.562, 0.375, 0.3125, 0.812, 0.065, 0.5625, 0.337];
const I7: [f64; 11] = [0.4375, 0.46875, 0.71875, 0.844, 0.656, 0.4375, 0.375, 0.922, 0.065, 0.6875, 0.385];
const I8: [f64; 11] = [0.5, 0.5625, 0.8125, 0.938, 0.75, 0.5, 0.375, 1.062, 0.095, 0.75, 0.448];
const I10: [f64; 11] = [0.625, 0.6875, 1.0, 1.188, 0.938, 0.625, 0.5, 1.312, 0.095, 0.9375, 0.559];
const I12: [f64; 11] = [0.75, 0.8125, 1.1875, 1.438, 1.125, 0.75, 0.625, 1.469, 0.134, 1.125, 0.665];
const I14: [f64; 11] = [0.875, 0.9375, 1.375, 1.688, 1.312, 0.875, 0.75, 1.75, 0.134, 1.3125, 0.776];
const I16: [f64; 11] = [1.0, 1.09375, 1.625, 1.938, 1.5, 1.0, 0.75, 2.0, 0.134, 1.5, 0.887];
/// The screws of the United States, coarse and fine.
///
/// Looked up on 31 December 2026, each value in at least two places: threads ASME B1.1, drills for about 75 percent of a thread, holes
/// ASME B18.2.8 (normal), cap screws and their seats ASME B18.3, flat heads the same (cone of 82 degrees, as wide as the sharp edge of
/// the head), washers ASME B18.21.1 type A narrow, nuts ASME B18.2.2 and B18.6.3. A seat is 1/64 inch deeper than its head, which is our own choice.
pub const INCHES: [Screw; 28] = [
    inch("#2-56 UNC", 56.0, 0.070, N2), inch("#2-64 UNF", 64.0, 0.070, N2),
    inch("#4-40 UNC", 40.0, 0.089, N4), inch("#4-48 UNF", 48.0, 0.0935, N4),
    inch("#6-32 UNC", 32.0, 0.1065, N6), inch("#6-40 UNF", 40.0, 0.113, N6),
    inch("#8-32 UNC", 32.0, 0.136, N8), inch("#8-36 UNF", 36.0, 0.136, N8),
    inch("#10-24 UNC", 24.0, 0.1495, N10), inch("#10-32 UNF", 32.0, 0.159, N10),
    inch("1/4-20 UNC", 20.0, 0.201, I4), inch("1/4-28 UNF", 28.0, 0.213, I4),
    inch("5/16-18 UNC", 18.0, 0.257, I5), inch("5/16-24 UNF", 24.0, 0.272, I5),
    inch("3/8-16 UNC", 16.0, 0.3125, I6), inch("3/8-24 UNF", 24.0, 0.332, I6),
    inch("7/16-14 UNC", 14.0, 0.368, I7), inch("7/16-20 UNF", 20.0, 0.390625, I7),
    inch("1/2-13 UNC", 13.0, 0.421875, I8), inch("1/2-20 UNF", 20.0, 0.453125, I8),
    inch("5/8-11 UNC", 11.0, 0.53125, I10), inch("5/8-18 UNF", 18.0, 0.578125, I10),
    inch("3/4-10 UNC", 10.0, 0.65625, I12), inch("3/4-16 UNF", 16.0, 0.6875, I12),
    inch("7/8-9 UNC", 9.0, 0.765625, I14), inch("7/8-14 UNF", 14.0, 0.8125, I14),
    inch("1-8 UNC", 8.0, 0.875, I16), inch("1-12 UNF", 12.0, 0.921875, I16),
];
/// What is used in inches when nothing else is said.
pub const USUAL_INCH: &str = "1/4-20 UNC";

/// Which norm a pipe thread follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sort {
    /// ISO 228: parallel, a seal lies on the face. BSPP.
    G,
    /// ISO 7: runs together by 1 in 16 and is tight by itself. Outside it is called R. BSPT.
    Rc,
    /// ASME B1.20.1: the same in the United States.
    Npt,
}
impl Sort {
    pub const ALL: [Sort; 3] = [Sort::G, Sort::Rc, Sort::Npt];
    pub fn name(self) -> &'static str { match self { Sort::G => "G", Sort::Rc => "Rc", Sort::Npt => "NPT" } }
    pub fn norm(self) -> &'static str { match self { Sort::G => "ISO 228-1", Sort::Rc => "ISO 7-1", Sort::Npt => "ASME B1.20.1" } }
    pub fn tapers(self) -> bool { self != Sort::G }
}
/// How much narrower something gets on every millimetre that runs together by 1 in 16.
pub const RUNS: f64 = 1.0 / 16.0;

/// A pipe thread, in millimetres. Its size says how wide the pipe is inside, not how wide the thread is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pipe {
    pub name: &'static str,
    pub sort: Sort,
    /// The size alone, in inches.
    pub size: &'static str,
    pub pitch: f64,
    /// Its widest and its narrowest place, at the mouth of a bore where it runs together.
    pub d: f64,
    pub inner: f64,
    /// The drill. Where the thread runs together that is the one for work without a reamer.
    pub tap: f64,
    /// How much thread a bore needs.
    pub deep: f64,
    /// How much of a pipe goes in by hand: there it is as wide as the mouth of its bore. 0 where it is parallel.
    pub gauge: f64,
}
impl Pipe {
    pub fn tapers(&self) -> bool { self.sort.tapers() }
    /// Half of the angle between its flanks.
    pub fn flank(&self) -> f64 { if self.sort == Sort::Npt { 30.0 } else { 27.5 } }
    /// How wide its bore is this far below its mouth, before the thread is cut.
    pub fn bore(&self, z: f64) -> f64 { if self.tapers() { self.inner - z.min(self.deep) * RUNS } else { self.tap } }
}
const fn whit(sort: Sort, name: &'static str, size: &'static str, turns: f64, d: f64, tap: f64, deep: f64, gauge: f64) -> Pipe { let pitch = INCH / turns; Pipe { name, sort, size, pitch, d, inner: d - 1.280_654 * pitch, tap, deep, gauge } }
const fn npt(name: &'static str, size: &'static str, turns: f64, d: f64, tap: f64, l1: f64) -> Pipe {
    let p = 1.0 / turns;
    // the pitch diameter at the end of the pipe, and at the mouth of the bore
    let middle = d - (0.05 * d + 1.1) * p + l1 * RUNS;
    Pipe { name, sort: Sort::Npt, size, pitch: p * INCH, d: (middle + 0.8 * p) * INCH, inner: (middle - 0.8 * p) * INCH, tap: tap * INCH, deep: (l1 + 3.0 * p) * INCH, gauge: l1 * INCH }
}
/// Pipe threads.
///
/// Looked up on 31 December 2026: ISO 228-1 and ISO 7-1 from the text of ISO 7-1:1994, whose diameters both share, ASME B1.20.1 worked out
/// by its own formulas and compared with two tables, see the tests; the drills in the tables of makers of taps, for NPT without a reamer.
/// A parallel bore needs as much thread as the tapered one of its size.
pub const PIPES: [Pipe; 32] = [
    whit(Sort::G, "G 1/16", "1/16", 28.0, 7.723, 6.8, 7.4, 0.0), whit(Sort::G, "G 1/8", "1/8", 28.0, 9.728, 8.8, 7.4, 0.0), whit(Sort::G, "G 1/4", "1/4", 19.0, 13.157, 11.8, 11.0, 0.0), whit(Sort::G, "G 3/8", "3/8", 19.0, 16.662, 15.25, 11.4, 0.0),
    whit(Sort::G, "G 1/2", "1/2", 14.0, 20.955, 19.0, 15.0, 0.0), whit(Sort::G, "G 5/8", "5/8", 14.0, 22.911, 21.0, 15.0, 0.0), whit(Sort::G, "G 3/4", "3/4", 14.0, 26.441, 24.5, 16.3, 0.0), whit(Sort::G, "G 7/8", "7/8", 14.0, 30.201, 28.25, 16.3, 0.0),
    whit(Sort::G, "G 1", "1", 11.0, 33.249, 30.75, 19.1, 0.0), whit(Sort::G, "G 1 1/4", "1 1/4", 11.0, 41.910, 39.25, 21.4, 0.0), whit(Sort::G, "G 1 1/2", "1 1/2", 11.0, 47.803, 45.25, 21.4, 0.0), whit(Sort::G, "G 2", "2", 11.0, 59.614, 57.0, 25.7, 0.0),
    whit(Sort::Rc, "Rc 1/16", "1/16", 28.0, 7.723, 6.6, 7.4, 4.0), whit(Sort::Rc, "Rc 1/8", "1/8", 28.0, 9.728, 8.6, 7.4, 4.0), whit(Sort::Rc, "Rc 1/4", "1/4", 19.0, 13.157, 11.5, 11.0, 6.0), whit(Sort::Rc, "Rc 3/8", "3/8", 19.0, 16.662, 15.0, 11.4, 6.4), whit(Sort::Rc, "Rc 1/2", "1/2", 14.0, 20.955, 18.7, 15.0, 8.2),
    whit(Sort::Rc, "Rc 3/4", "3/4", 14.0, 26.441, 24.2, 16.3, 9.5), whit(Sort::Rc, "Rc 1", "1", 11.0, 33.249, 30.4, 19.1, 10.4), whit(Sort::Rc, "Rc 1 1/4", "1 1/4", 11.0, 41.910, 39.1, 21.4, 12.7), whit(Sort::Rc, "Rc 1 1/2", "1 1/2", 11.0, 47.803, 45.0, 21.4, 12.7), whit(Sort::Rc, "Rc 2", "2", 11.0, 59.614, 56.8, 25.7, 15.9),
    npt("1/16-27 NPT", "1/16", 27.0, 0.3125, 0.242, 0.160), npt("1/8-27 NPT", "1/8", 27.0, 0.405, 0.339, 0.1615), npt("1/4-18 NPT", "1/4", 18.0, 0.540, 0.4375, 0.2278), npt("3/8-18 NPT", "3/8", 18.0, 0.675, 0.578125, 0.240), npt("1/2-14 NPT", "1/2", 14.0, 0.840, 0.71875, 0.320), npt("3/4-14 NPT", "3/4", 14.0, 1.050, 0.921875, 0.339),
    npt("1-11.5 NPT", "1", 11.5, 1.315, 1.15625, 0.400), npt("1 1/4-11.5 NPT", "1 1/4", 11.5, 1.660, 1.5, 0.420), npt("1 1/2-11.5 NPT", "1 1/2", 11.5, 1.900, 1.734375, 0.420), npt("2-11.5 NPT", "2", 11.5, 2.375, 2.21875, 0.436),
];
/// What is used for pipes when nothing else is said.
pub const USUAL_PIPE: &str = "G 1/4";
pub fn pipe(name: &str) -> Option<&'static Pipe> { PIPES.iter().find(|p| p.name == name) }
/// The same without minding how it is written: `G1/4`, `rc 1/4`, `1/4 npt`, `1/4 BSPP`.
pub fn pipe_said(said: &str) -> Option<&'static Pipe> {
    let t = said.to_uppercase().replace('"', "");
    let (sort, rest) = if let Some(r) = t.strip_suffix("BSPP").or_else(|| t.strip_suffix("BSP")) { (Sort::G, r) } else if let Some(r) = t.strip_suffix("BSPT") { (Sort::Rc, r) } else if let Some(r) = t.strip_suffix("NPT") { (Sort::Npt, r) } else if let Some(r) = t.strip_prefix("NPT") { (Sort::Npt, r) } else if let Some(r) = t.strip_prefix("RC") { (Sort::Rc, r) } else { (Sort::G, t.strip_prefix('G')?) };
    let size = rest.trim().split('-').next()?.trim();
    PIPES.iter().find(|p| p.sort == sort && p.size == size)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inch_screws_are_those_of_the_norm() {
        for s in &INCHES {
            assert!(s.tap < s.d && s.d < s.clear && s.clear < s.sunk.0 && s.head.0 < s.sunk.0 && s.head.1 < s.sunk.1 && s.key < s.head.0, "{}", s.name);
            assert!(s.cone > s.head.0 && s.washer.0 > s.clear && s.nut.0 > s.d && s.nut.1 < s.d && s.insert.is_none(), "{}", s.name);
            assert!(screw(s.name) == Some(s) && s.is_inch() && s.lean() == 82.0, "{}", s.name);
            // ASME B1.1: sizes with a number are 0.060 and 0.013 for each, the others say what they are, and so do the turns
            let (size, turns) = s.name.split_once('-').unwrap();
            let d = size.strip_prefix('#').map_or_else(|| size.split_once('/').map_or_else(|| size.parse().unwrap(), |(a, b)| a.parse::<f64>().unwrap() / b.parse::<f64>().unwrap()), |n| 0.060 + 0.013 * n.parse::<f64>().unwrap());
            assert!((s.d - d * INCH).abs() < 1e-9 && (INCH / s.pitch - turns.split(' ').next().unwrap().parse::<f64>().unwrap()).abs() < 1e-9, "{}", s.name);
            // the drill leaves between 60 and 100 percent of the thread standing
            let part = (s.d - s.tap) / (5.0 / 8.0 * 3f64.sqrt() * s.pitch);
            assert!((0.6..1.0).contains(&part), "{}: {part}", s.name);
            assert_eq!(s.short(), size);
        }
        let quarter = screw("1/4-20 UNC").unwrap();
        assert_eq!((quarter.tap, quarter.clear, quarter.d), (5.105, 7.137, 6.35));
        for (said, is) in [("1/4-20", "1/4-20 UNC"), ("10-32 unf", "#10-32 UNF"), ("#10-32UNF", "#10-32 UNF"), ("m5", "M5"), ("1-8", "1-8 UNC")] { assert_eq!(screw_said(said).map(|s| s.name), Some(is)); }
        assert!(screw_said("1/4").is_none() && screw_said("").is_none());
        assert!((quarter.cone_deep(10.0, 5.0) - 2.5 / 41f64.to_radians().tan()).abs() < 1e-12 && quarter.turns() == "20 on an inch");
    }
    #[test]
    fn pipe_threads_are_those_of_the_norms() {
        for p in &PIPES {
            assert!(pipe(p.name) == Some(p) && p.inner < p.d && p.tapers() == (p.gauge > 0.0) && p.gauge < p.deep, "{}", p.name);
            // the drill leaves enough for the thread, and is not wider than the bore is where the thread begins
            assert!(p.tap < p.d - 0.5 * (p.d - p.inner) && p.tap > p.inner - p.deep * RUNS - 0.1, "{}: {} in {}", p.name, p.tap, p.inner);
            assert_eq!(p.name.contains(p.size), true);
        }
        // the narrowest places as ISO 7-1 prints them
        for (n, inner) in [("1/16", 6.561), ("1/8", 8.566), ("1/4", 11.445), ("3/8", 14.950), ("1/2", 18.631), ("3/4", 24.117), ("1", 30.291), ("1 1/4", 38.952), ("1 1/2", 44.845), ("2", 56.656)] {
            for s in ["G", "Rc"] { let p = pipe(&format!("{s} {n}")).unwrap(); assert!((p.inner - inner).abs() < 1.1e-3, "{}: {} and not {inner}", p.name, p.inner); }
        }
        // ASME B1.20.1 prints the pitch diameter at the mouth, E1, and the narrowest place at the small end of the pipe, K0
        for (n, e1, k0) in [("1/16", 0.28118, 0.2416), ("1/8", 0.37360, 0.3339), ("1/4", 0.49163, 0.4329), ("3/8", 0.62701, 0.5676), ("1/2", 0.77843, 0.7013), ("3/4", 0.98887, 0.9105), ("1", 1.23863, 1.1441), ("1 1/4", 1.58338, 1.4876), ("1 1/2", 1.82234, 1.7265), ("2", 2.29627, 2.1995)] {
            let p = PIPES.iter().find(|p| p.sort == Sort::Npt && p.size == n).unwrap();
            assert!(((p.d + p.inner) / 2.0 / INCH - e1).abs() < 2e-5, "{n}: {} and not {e1}", (p.d + p.inner) / 2.0 / INCH);
            assert!(((p.inner - p.gauge * RUNS) / INCH - k0).abs() < 1.1e-4, "{n}: {} and not {k0}", (p.inner - p.gauge * RUNS) / INCH);
        }
        for (said, is) in [("G1/4", "G 1/4"), ("g 1 1/2", "G 1 1/2"), ("rc1/2", "Rc 1/2"), ("1/4 npt", "1/4-18 NPT"), ("1/4-18 NPT", "1/4-18 NPT"), ("NPT 3/4", "3/4-14 NPT"), ("1/2 BSPT", "Rc 1/2"), ("1/2\" BSPP", "G 1/2")] { assert_eq!(pipe_said(said).map(|p| p.name), Some(is), "{said}"); }
        assert!(pipe_said("1/4").is_none() && pipe_said("G 9").is_none() && pipe_said("green").is_none());
    }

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
    }
}
