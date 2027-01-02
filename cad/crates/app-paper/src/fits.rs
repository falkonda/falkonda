//! How far a size may be off: fits after ISO 286 for sizes up to 500 mm, and the general tolerances of ISO 2768.

use ecad_say::{Said, say};

/// The ranges of ISO 286 by their upper ends, in millimetres.
const UPTO: [f64; 13] = [3.0, 6.0, 10.0, 18.0, 30.0, 50.0, 80.0, 120.0, 180.0, 250.0, 315.0, 400.0, 500.0];
/// The finer ranges in which most letters are listed.
const FINE: [f64; 25] = [3.0, 6.0, 10.0, 14.0, 18.0, 24.0, 30.0, 40.0, 50.0, 65.0, 80.0, 100.0, 120.0, 140.0, 160.0, 180.0, 200.0, 225.0, 250.0, 280.0, 315.0, 355.0, 400.0, 450.0, 500.0];

/// Widths of the grades IT01, IT0, IT1 to IT18, in thousandths of a millimetre.
const GRADES: [[f64; 13]; 20] = [
    [0.3, 0.4, 0.4, 0.5, 0.6, 0.6, 0.8, 1.0, 1.2, 2.0, 2.5, 3.0, 4.0],
    [0.5, 0.6, 0.6, 0.8, 1.0, 1.0, 1.2, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0],
    [0.8, 1.0, 1.0, 1.2, 1.5, 1.5, 2.0, 2.5, 3.5, 4.5, 6.0, 7.0, 8.0],
    [1.2, 1.5, 1.5, 2.0, 2.5, 2.5, 3.0, 4.0, 5.0, 7.0, 8.0, 9.0, 10.0],
    [2.0, 2.5, 2.5, 3.0, 4.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 13.0, 15.0],
    [3.0, 4.0, 4.0, 5.0, 6.0, 7.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0],
    [4.0, 5.0, 6.0, 8.0, 9.0, 11.0, 13.0, 15.0, 18.0, 20.0, 23.0, 25.0, 27.0],
    [6.0, 8.0, 9.0, 11.0, 13.0, 16.0, 19.0, 22.0, 25.0, 29.0, 32.0, 36.0, 40.0],
    [10.0, 12.0, 15.0, 18.0, 21.0, 25.0, 30.0, 35.0, 40.0, 46.0, 52.0, 57.0, 63.0],
    [14.0, 18.0, 22.0, 27.0, 33.0, 39.0, 46.0, 54.0, 63.0, 72.0, 81.0, 89.0, 97.0],
    [25.0, 30.0, 36.0, 43.0, 52.0, 62.0, 74.0, 87.0, 100.0, 115.0, 130.0, 140.0, 155.0],
    [40.0, 48.0, 58.0, 70.0, 84.0, 100.0, 120.0, 140.0, 160.0, 185.0, 210.0, 230.0, 250.0],
    [60.0, 75.0, 90.0, 110.0, 130.0, 160.0, 190.0, 220.0, 250.0, 290.0, 320.0, 360.0, 400.0],
    [100.0, 120.0, 150.0, 180.0, 210.0, 250.0, 300.0, 350.0, 400.0, 460.0, 520.0, 570.0, 630.0],
    [140.0, 180.0, 220.0, 270.0, 330.0, 390.0, 460.0, 540.0, 630.0, 720.0, 810.0, 890.0, 970.0],
    [250.0, 300.0, 360.0, 430.0, 520.0, 620.0, 740.0, 870.0, 1000.0, 1150.0, 1300.0, 1400.0, 1550.0],
    [400.0, 480.0, 580.0, 700.0, 840.0, 1000.0, 1200.0, 1400.0, 1600.0, 1850.0, 2100.0, 2300.0, 2500.0],
    [600.0, 750.0, 900.0, 1100.0, 1300.0, 1600.0, 1900.0, 2200.0, 2500.0, 2900.0, 3200.0, 3600.0, 4000.0],
    [1000.0, 1200.0, 1500.0, 1800.0, 2100.0, 2500.0, 3000.0, 3500.0, 4000.0, 4600.0, 5200.0, 5700.0, 6300.0],
    [1400.0, 1800.0, 2200.0, 2700.0, 3300.0, 3900.0, 4600.0, 5400.0, 6300.0, 7200.0, 8100.0, 8900.0, 9700.0],
];

/// How far a shaft of a letter stays away from its size: below it for a to g, above it from k on. A list that is shorter than the
/// ranges begins with the smallest, or for t, v and y where the letter begins.
const SHAFTS: [(&str, usize, &[f64]); 27] = [
    ("a", 0, &[270.0, 270.0, 280.0, 290.0, 290.0, 300.0, 300.0, 310.0, 320.0, 340.0, 360.0, 380.0, 410.0, 460.0, 520.0, 580.0, 660.0, 740.0, 820.0, 920.0, 1050.0, 1200.0, 1350.0, 1500.0, 1650.0]),
    ("b", 0, &[140.0, 140.0, 150.0, 150.0, 150.0, 160.0, 160.0, 170.0, 180.0, 190.0, 200.0, 220.0, 240.0, 260.0, 280.0, 310.0, 340.0, 380.0, 420.0, 480.0, 540.0, 600.0, 680.0, 760.0, 840.0]),
    ("c", 0, &[60.0, 70.0, 80.0, 95.0, 95.0, 110.0, 110.0, 120.0, 130.0, 140.0, 150.0, 170.0, 180.0, 200.0, 210.0, 230.0, 240.0, 260.0, 280.0, 300.0, 330.0, 360.0, 400.0, 440.0, 480.0]),
    ("cd", 0, &[34.0, 46.0, 56.0]),
    ("d", 0, &[20.0, 30.0, 40.0, 50.0, 50.0, 65.0, 65.0, 80.0, 80.0, 100.0, 100.0, 120.0, 120.0, 145.0, 145.0, 145.0, 170.0, 170.0, 170.0, 190.0, 190.0, 210.0, 210.0, 230.0, 230.0]),
    ("e", 0, &[14.0, 20.0, 25.0, 32.0, 32.0, 40.0, 40.0, 50.0, 50.0, 60.0, 60.0, 72.0, 72.0, 85.0, 85.0, 85.0, 100.0, 100.0, 100.0, 110.0, 110.0, 125.0, 125.0, 135.0, 135.0]),
    ("ef", 0, &[10.0, 14.0, 18.0]),
    ("f", 0, &[6.0, 10.0, 13.0, 16.0, 16.0, 20.0, 20.0, 25.0, 25.0, 30.0, 30.0, 36.0, 36.0, 43.0, 43.0, 43.0, 50.0, 50.0, 50.0, 56.0, 56.0, 62.0, 62.0, 68.0, 68.0]),
    ("fg", 0, &[4.0, 6.0, 8.0]),
    ("g", 0, &[2.0, 4.0, 5.0, 6.0, 6.0, 7.0, 7.0, 9.0, 9.0, 10.0, 10.0, 12.0, 12.0, 14.0, 14.0, 14.0, 15.0, 15.0, 15.0, 17.0, 17.0, 18.0, 18.0, 20.0, 20.0]),
    ("h", 0, &[0.0; 25]),
    ("k", 0, &[0.0, 1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 3.0, 3.0, 3.0, 3.0, 3.0, 4.0, 4.0, 4.0, 4.0, 4.0, 4.0, 4.0, 5.0, 5.0]),
    ("m", 0, &[2.0, 4.0, 6.0, 7.0, 7.0, 8.0, 8.0, 9.0, 9.0, 11.0, 11.0, 13.0, 13.0, 15.0, 15.0, 15.0, 17.0, 17.0, 17.0, 20.0, 20.0, 21.0, 21.0, 23.0, 23.0]),
    ("n", 0, &[4.0, 8.0, 10.0, 12.0, 12.0, 15.0, 15.0, 17.0, 17.0, 20.0, 20.0, 23.0, 23.0, 27.0, 27.0, 27.0, 31.0, 31.0, 31.0, 34.0, 34.0, 37.0, 37.0, 40.0, 40.0]),
    ("p", 0, &[6.0, 12.0, 15.0, 18.0, 18.0, 22.0, 22.0, 26.0, 26.0, 32.0, 32.0, 37.0, 37.0, 43.0, 43.0, 43.0, 50.0, 50.0, 50.0, 56.0, 56.0, 62.0, 62.0, 68.0, 68.0]),
    ("r", 0, &[10.0, 15.0, 19.0, 23.0, 23.0, 28.0, 28.0, 34.0, 34.0, 41.0, 43.0, 51.0, 54.0, 63.0, 65.0, 68.0, 77.0, 80.0, 84.0, 94.0, 98.0, 108.0, 114.0, 126.0, 132.0]),
    ("s", 0, &[14.0, 19.0, 23.0, 28.0, 28.0, 35.0, 35.0, 43.0, 43.0, 53.0, 59.0, 71.0, 79.0, 92.0, 100.0, 108.0, 122.0, 130.0, 140.0, 158.0, 170.0, 190.0, 208.0, 232.0, 252.0]),
    ("t", 6, &[41.0, 48.0, 54.0, 66.0, 75.0, 91.0, 104.0, 122.0, 134.0, 146.0, 166.0, 180.0, 196.0, 218.0, 240.0, 268.0, 294.0, 330.0, 360.0]),
    ("u", 0, &[18.0, 23.0, 28.0, 33.0, 33.0, 41.0, 48.0, 60.0, 70.0, 87.0, 102.0, 124.0, 144.0, 170.0, 190.0, 210.0, 236.0, 258.0, 284.0, 315.0, 350.0, 390.0, 435.0, 490.0, 540.0]),
    ("v", 4, &[39.0, 47.0, 55.0, 68.0, 81.0, 102.0, 120.0, 146.0, 172.0, 202.0, 228.0, 252.0, 284.0, 310.0, 340.0, 385.0, 425.0, 475.0, 530.0, 595.0, 660.0]),
    ("x", 0, &[20.0, 28.0, 34.0, 40.0, 45.0, 54.0, 64.0, 80.0, 97.0, 122.0, 146.0, 178.0, 210.0, 248.0, 280.0, 310.0, 350.0, 385.0, 425.0, 475.0, 525.0, 590.0, 660.0, 740.0, 820.0]),
    ("y", 5, &[63.0, 75.0, 94.0, 114.0, 144.0, 174.0, 214.0, 254.0, 300.0, 340.0, 380.0, 425.0, 470.0, 520.0, 580.0, 650.0, 730.0, 820.0, 920.0, 1000.0]),
    ("z", 0, &[26.0, 35.0, 42.0, 50.0, 60.0, 73.0, 88.0, 112.0, 136.0, 172.0, 210.0, 258.0, 310.0, 365.0, 415.0, 465.0, 520.0, 575.0, 640.0, 710.0, 790.0, 900.0, 1000.0, 1100.0, 1250.0]),
    ("za", 0, &[32.0, 42.0, 52.0, 64.0, 77.0, 98.0, 118.0, 148.0, 180.0, 226.0, 274.0, 335.0, 400.0, 470.0, 535.0, 600.0, 670.0, 740.0, 820.0, 920.0, 1000.0, 1150.0, 1300.0, 1450.0, 1600.0]),
    ("zb", 0, &[40.0, 50.0, 67.0, 90.0, 108.0, 136.0, 160.0, 200.0, 242.0, 300.0, 360.0, 445.0, 525.0, 620.0, 700.0, 780.0, 880.0, 960.0, 1050.0, 1200.0, 1300.0, 1500.0, 1650.0, 1850.0, 2100.0]),
    ("zc", 0, &[60.0, 80.0, 97.0, 130.0, 150.0, 188.0, 218.0, 274.0, 325.0, 405.0, 480.0, 585.0, 690.0, 800.0, 900.0, 1000.0, 1150.0, 1250.0, 1350.0, 1550.0, 1700.0, 1900.0, 2100.0, 2400.0, 2600.0]),
    ("js", 0, &[0.0; 25]),
];
/// j has no rule: how far it goes below the size, for the grades 5 and 6, and for 7. Grade 8 only exists up to 3 mm.
const J56: [f64; 13] = [2.0, 2.0, 2.0, 3.0, 4.0, 5.0, 7.0, 9.0, 11.0, 13.0, 16.0, 18.0, 20.0];
const J7: [f64; 13] = [4.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 15.0, 18.0, 21.0, 26.0, 28.0, 32.0];
/// J for holes: how far it goes above the size, for the grades 6, 7 and 8.
const J_UP: [[f64; 13]; 3] = [
    [2.0, 5.0, 5.0, 6.0, 8.0, 10.0, 13.0, 16.0, 18.0, 22.0, 25.0, 29.0, 33.0],
    [4.0, 6.0, 8.0, 10.0, 12.0, 14.0, 18.0, 22.0, 26.0, 30.0, 36.0, 39.0, 43.0],
    [6.0, 10.0, 12.0, 15.0, 20.0, 24.0, 28.0, 34.0, 41.0, 47.0, 55.0, 60.0, 66.0],
];

/// The largest and the smallest a size may be, as differences in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits { pub up: f64, pub lo: f64 }

/// What a fit like `H7` or `g6` allows at a diameter. Capitals are holes, small letters are shafts. The error says in words what is wrong.
pub fn fit(code: &str, d: f64) -> Result<Limits, Said> {
    let code = code.trim();
    let cut = code.find(|c: char| c.is_ascii_digit()).ok_or_else(|| say!("“{code}” is no fit. One looks like H7."))?;
    let (letter, grade) = code.split_at(cut);
    let hole = letter.starts_with(|c: char| c.is_ascii_uppercase());
    let small = letter.to_ascii_lowercase();
    let row = match grade { "01" => 0, "0" => 1, g => g.parse::<usize>().ok().filter(|g| (1..=18).contains(g) && !grade.starts_with('0')).map(|g| g + 1).ok_or_else(|| say!("There is no grade {grade}. They go from 01 to 18."))? };
    let mixed = letter.is_empty() || (letter != small && letter != letter.to_ascii_uppercase());
    if mixed || !(small == "j" || SHAFTS.iter().any(|s| s.0 == small)) { return Err(if letter.len() > 1 { say!("There is no fit with the letters {letter}.") } else { say!("There is no fit with the letter {}.", if letter.is_empty() { "–" } else { letter }) }); }
    if !(d > 0.0) { return Err(say!("A fit needs a diameter above zero.")); }
    let Some(i) = UPTO.iter().position(|u| d <= *u + 1e-9) else { return Err(say!("Fits of ISO 286 are only listed here up to 500 mm.")) };
    let k = FINE.iter().position(|u| d <= *u + 1e-9).unwrap_or(24);
    let none = || Err(say!("There is no {code} at {} mm.", crate::words::num(d, 3)));
    let t = GRADES[row][i];
    let g = row as i32 - 1;
    let mm = |up: f64, lo: f64| Ok(Limits { up: if up == 0.0 { 0.0 } else { up / 1000.0 }, lo: if lo == 0.0 { 0.0 } else { lo / 1000.0 } });
    if small == "js" { return mm(t / 2.0, -t / 2.0); }
    if small == "j" {
        return match (hole, g) {
            (false, 5 | 6) => mm(t - J56[i], -J56[i]),
            (false, 7) => mm(t - J7[i], -J7[i]),
            (false, 8) if i == 0 => mm(t - 6.0, -6.0),
            (true, 6..=8) => { let up = J_UP[g as usize - 6][i]; mm(up, up - t) }
            _ => none(),
        };
    }
    let Some(v) = SHAFTS.iter().find(|s| s.0 == small).and_then(|(_, from, v)| v.get(k.checked_sub(*from)?).copied()) else { return none() };
    // a to h stay on their side of the size, for holes as for shafts
    if small.as_str() < "i" { return if hole { mm(v + t, v) } else { mm(-v, -v - t) }; }
    if !hole { let lo = if small == "k" && !(4..=7).contains(&g) { 0.0 } else { v }; return mm(lo + t, lo); }
    // a hole of a fine grade sits as tight on a shaft one grade finer as the other way around
    let last = match small.as_str() { "k" | "m" | "n" => 8, _ => 7 };
    let more = if i > 0 && g > 1 && g <= last { t - GRADES[row - 1][i] } else { 0.0 };
    let up = match (small.as_str(), g > last) {
        ("k", true) if i > 0 => return none(),
        ("n", true) => if i > 0 { 0.0 } else { -4.0 },
        ("m", _) if g == 6 && i == 10 => -9.0,
        _ => more - v,
    };
    mm(up, up - t)
}

/// The classes of ISO 2768-1 for sizes without a tolerance of their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum General { Fine, #[default] Medium, Coarse, VeryCoarse }

impl General {
    pub const ALL: [General; 4] = [General::Fine, General::Medium, General::Coarse, General::VeryCoarse];
    pub fn letter(self) -> char { match self { General::Fine => 'f', General::Medium => 'm', General::Coarse => 'c', General::VeryCoarse => 'v' } }
    pub fn from_letter(c: char) -> Option<Self> { Self::ALL.into_iter().find(|g| g.letter() == c) }
    /// How far a length may be off, up or down, in millimetres. The standard says nothing below 0.5 mm and above 4 m.
    pub fn length(self, d: f64) -> Option<f64> {
        const UPTO: [f64; 8] = [3.0, 6.0, 30.0, 120.0, 400.0, 1000.0, 2000.0, 4000.0];
        const ALL: [[f64; 8]; 4] = [[0.05, 0.05, 0.1, 0.15, 0.2, 0.3, 0.5, 0.0], [0.1, 0.1, 0.2, 0.3, 0.5, 0.8, 1.2, 2.0], [0.2, 0.3, 0.5, 0.8, 1.2, 2.0, 3.0, 4.0], [0.0, 0.5, 1.0, 1.5, 2.5, 4.0, 6.0, 8.0]];
        pick(&UPTO, &ALL[self as usize], d, 0.5)
    }
    /// The same for sizes in inches with this many decimals, in inches, and for angles in degrees: what most workshops in America write
    /// into their title blocks. No standard says it.
    pub fn places(self) -> ([(usize, f64); 3], f64) {
        match self { General::Fine => ([(2, 0.005), (3, 0.002), (4, 0.0002)], 0.25), General::Medium => ([(2, 0.01), (3, 0.005), (4, 0.0005)], 0.5), General::Coarse => ([(2, 0.03), (3, 0.01), (4, 0.001)], 1.0), General::VeryCoarse => ([(2, 0.06), (3, 0.03), (4, 0.005)], 2.0) }
    }
    /// The same for the radius of a round and the size of a chamfer.
    pub fn corner(self, r: f64) -> Option<f64> { pick(&[3.0, 6.0, f64::INFINITY], if matches!(self, General::Fine | General::Medium) { &[0.2, 0.5, 1.0] } else { &[0.4, 1.0, 2.0] }, r, 0.5) }
    /// The same for an angle, in degrees, by the length of its shorter side.
    pub fn angle(self, side: f64) -> Option<f64> {
        let v = match self { General::Fine | General::Medium => [1.0, 0.5, 1.0 / 3.0, 1.0 / 6.0, 1.0 / 12.0], General::Coarse => [1.5, 1.0, 0.5, 0.25, 1.0 / 6.0], General::VeryCoarse => [3.0, 2.0, 1.0, 0.5, 1.0 / 3.0] };
        pick(&[10.0, 50.0, 120.0, 400.0, f64::INFINITY], &v, side, 0.0)
    }
}
fn pick(upto: &[f64], v: &[f64], d: f64, least: f64) -> Option<f64> { if !(d >= least) { return None; } upto.iter().position(|u| d <= *u + 1e-9).map(|i| v[i]).filter(|v| *v > 0.0) }

/// The pitch of a metric thread that says none, after ISO 261.
pub fn coarse_pitch(d: f64) -> Option<f64> {
    const ALL: [(f64, f64); 32] = [(1.0, 0.25), (1.2, 0.25), (1.4, 0.3), (1.6, 0.35), (1.8, 0.35), (2.0, 0.4), (2.5, 0.45), (3.0, 0.5), (3.5, 0.6), (4.0, 0.7), (5.0, 0.8), (6.0, 1.0), (7.0, 1.0), (8.0, 1.25), (10.0, 1.5), (12.0, 1.75), (14.0, 2.0), (16.0, 2.0), (18.0, 2.5), (20.0, 2.5), (22.0, 2.5), (24.0, 3.0), (27.0, 3.0), (30.0, 3.5), (33.0, 3.5), (36.0, 4.0), (39.0, 4.0), (42.0, 4.5), (45.0, 4.5), (48.0, 5.0), (56.0, 5.5), (64.0, 6.0)];
    ALL.iter().find(|t| (t.0 - d).abs() < 1e-6).map(|t| t.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_complete_and_grow() {
        for g in GRADES.windows(2) { assert!(g[0].iter().zip(&g[1]).all(|(a, b)| a < b), "{g:?}"); }
        for g in &GRADES { assert!(g.windows(2).all(|w| w[0] <= w[1]), "{g:?}"); }
        for (c, from, v) in &SHAFTS { assert!(v.windows(2).all(|w| w[0] <= w[1]) && (from + v.len() == 25 || v.len() == 3), "{c}"); }
        // from one letter to the next everything sits tighter
        let at = |c: &str, k: usize| SHAFTS.iter().find(|s| s.0 == c).and_then(|s| s.2.get(k.checked_sub(s.1)?).copied());
        for w in ["a", "b", "c", "cd", "d", "e", "ef", "f", "fg", "g", "h"].windows(2) { for k in 0..25 { if let (Some(a), Some(b)) = (at(w[0], k), at(w[1], k)) { assert!(a > b, "{w:?} {k}"); } } }
        for w in ["k", "m", "n", "p", "r", "s", "t", "u", "v", "x", "y", "z", "za", "zb", "zc"].windows(2) { for k in 0..25 { if let (Some(a), Some(b)) = (at(w[0], k), at(w[1], k)) { assert!(a < b, "{w:?} {k}: {a} {b}"); } } }
    }
}
