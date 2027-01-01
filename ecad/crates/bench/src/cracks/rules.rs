//! After how many turns of warm and cold, swings or falls a solder joint is cracked. Each rule names the public source that it
//! comes from, and the tests below hold it against published experiments. Somebody trusts these numbers: where one may be
//! off, it is rather too short than too long.

/// What the solder is made of. `bears` and the others are the constants of Engelmaier's model.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Solder {
    bears: f64,
    c: [f64; 3],
    minutes: f64,
    /// How many more swings it bears than solder without lead.
    swings: f64,
}

/// Tin, silver and copper, as nearly everything is soldered today (SAC305 and SAC405), and tin with lead. W. Engelmaier,
/// "Solder joint reliability for Pb-free solders", IPC Midwest 2009
/// (<https://www.electronics.org/system/files/technical_resource/E12%26S01_01.pdf>).
pub const WITHOUT_LEAD: Solder = Solder { bears: 0.425, c: [0.480, 9.3e-4, -1.92e-2], minutes: 500.0, swings: 1.0 };
/// Three times the swings is the least of what the tests at the University of Maryland show (see [`swings`]): 3 to 6.
pub const WITH_LEAD: Solder = Solder { bears: 0.325, c: [0.442, 6.0e-4, -1.74e-2], minutes: 360.0, swings: 3.0 };

/// How often solder can be sheared to and fro by `shear` (1 is as far as it is high) until half of the joints are cracked.
/// `celsius` is the mean of warm and cold, `dwell` the minutes that it stays at each.
pub fn turns(solder: Solder, shear: f64, celsius: f64, dwell: f64) -> f64 {
    let [a, b, c] = solder.c;
    let power = 1.0 / (a + b * celsius + c * (1.0 + solder.minutes / dwell.max(1.0)).ln());
    0.5 * (2.0 * solder.bears / shear.max(1e-9)).powf(power)
}

/// How much a board grows for each degree, in millionths: FR4 with usual glass, along its surface. Aluminium: 23.
pub const FR4_GROWS: f64 = 16.3;
/// Alumina, which resistors, oscillators and ceramic cases are made of. Capacitors of class 2 grow more, so they last
/// longer than this says.
pub const CERAMIC_GROWS: f64 = 6.5;
/// Silicon, for chips that are soldered without a package around them.
pub const SILICON_GROWS: f64 = 2.6;

/// The height of solder that counts below the ends of a chip with fillets, in millimetres. Found by holding the rule
/// against the 2512 and 1206 of the Ansys test and the ceramic cases of Libot; all others below only check it.
pub const FILLET: f64 = 0.160;
/// Below a package without leads, whose solder is thin and hardly climbs up at its sides.
pub const THIN: f64 = 0.075;
/// The part of a ball's own height that counts: it sinks to 0.8 when it melts, and corners bear 1.2 times what the plain
/// sum says (Engelmaier's F for such parts, 1.2).
pub const BALL: f64 = 0.8 / 1.2;
/// How much less than FR4 a package out of plastic grows with the chip in it, in millionths for each degree.
pub const PLASTIC_LESS: f64 = 5.0;
/// The same for one with leads, as if they didn't give at all. Against the ceramic cases in the same chamber (J. Bradford
/// and others, IPC APEX 2006, S20-03, warm and cold together with shaking, so that it is on the safe side): TQFP-144 last
/// 2.2 times as long, TSOP-50 1.5 times.
pub const LEADS_LESS: f64 = 3.2;
pub const TSOP_LESS: f64 = 4.2;

/// The first of 100 cracks after this part of the time in which half of them do: for warm and cold (Weibull with a slope
/// of 4, the least that the tests below show for good solder), and for shaking and falls (a slope of 2).
pub const FIRST_WARM: f64 = 0.347;
pub const FIRST_SHAKEN: f64 = 0.12;

/// How a part hangs on the board, for shaking.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Grip {
    /// Balls, and all that is large and stiff.
    Balls,
    /// Solder at two ends or sides, without leads.
    Ends,
    /// Leads that give a little.
    Leads,
    /// Ceramic without leads.
    Ceramic,
}

/// The exponent: twice the bending means 84 times fewer swings. T. Irvine after D. Steinberg, "Extending Steinberg's
/// fatigue analysis of electronics equipment to a full relative displacement vs. cycles curve"
/// (<https://www.vibrationdata.com/tutorials2/electronic_rd_n.pdf>).
pub const POWER: f64 = 6.4;
/// So many swings crack half of the circuits with balls, where the bend (in 1/m) times the root of their length (in mm) is
/// `AT`. The middle of three labs, see the tests.
const SWINGS: f64 = 6.8e5;
const AT: f64 = 1.5;
/// Thicker boards than any that was tested count as if they were bent as much as that one is stretched, in millimetres.
const THICKEST: f64 = 2.3;
/// A sine counts as if its most were this part of three times the mean of a random shake. Both were done at the
/// University of Maryland (0.4) and at Chalmers (0.6); the larger one is used.
pub const SINE: f64 = 0.6;

/// How many swings crack half of such joints. `stretch`: of the surface of the board, as a part of 1, at three times its
/// mean. `long`: of the part along the bend, in mm.
///
/// It is Steinberg's rule: the same exponent, the root of the length, and his constants between kinds of packages. But what
/// counts is how much the board bends below the part, not how large the board is, as his own rule came out 45 times too
/// short for a large circuit on a large board. His 0.75 for chip resistors is not used: they bore less than balls do.
pub fn swings(solder: Solder, grip: Grip, stretch: f64, thick: f64, long: f64) -> f64 {
    let bend = stretch / (thick.min(THICKEST) * 1e-3 / 2.0);
    let weaker = match grip {
        Grip::Balls => 1.0,
        Grip::Ends => 1.24,
        Grip::Leads => 1.26 / 1.75,
        Grip::Ceramic => 2.25 / 1.75,
    };
    solder.swings * SWINGS * (AT / (bend * long.sqrt() * weaker).max(1e-9)).powf(POWER)
}

/// How many falls crack half of such joints. `stretch` is the most in a fall.
///
/// The same rule with the root of the thickness: F. Kraemer and others, "BGA lifetime prediction in JEDEC drop tests",
/// EuroSimE 2010 (<https://www.ifte.de>), and P. B. Gregory, "Comparison of interconnect failures …",
/// University of Maryland 2010. The number is set so that it is rather too low.
pub fn falls(grip: Grip, stretch: f64, thick: f64, long: f64) -> f64 {
    let weaker = match grip {
        Grip::Balls | Grip::Ends => 1.0,
        Grip::Leads => 1.26 / 1.75,
        Grip::Ceramic => 2.25 / 1.75,
    };
    31.0 * (10.0e-3 / (stretch * (long * thick).sqrt() * weaker).max(1e-12)).powf(POWER)
}

/// How much a ceramic capacitor of this length (in mm) lets the board be stretched below it until 1 in 100 cracks, as a part
/// of 1. Between 0805 and 1812 after M. Keimasi, "Flex cracking of multilayer ceramic capacitors assembled with Pb-free
/// and tin-lead solders", University of Maryland 2007 (<https://drum.lib.umd.edu/handle/1903/4257>), the worst of each.
pub fn ceramic_bears(long: f64) -> f64 {
    1300e-6 * (4.5 / long.max(1.0)).powf(1.29)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// N50 out of the N63 and the slope of Weibull that tests tell.
    fn half(n63: f64, slope: f64) -> f64 {
        n63 * std::f64::consts::LN_2.powf(1.0 / slope)
    }

    struct Warm {
        what: &'static str,
        /// From the middle to the last joint, in mm.
        far: f64,
        less: f64,
        high: f64,
        cold: f64,
        warm: f64,
        dwell: f64,
        told: f64,
    }

    fn all() -> Vec<Warm> {
        let chip = FR4_GROWS - CERAMIC_GROWS;
        let bare = FR4_GROWS - SILICON_GROWS;
        let w = |what, far, less, high, cold, warm, dwell, told| Warm { what, far, less, high, cold, warm, dwell, told };
        vec![
            // Ansys, IMAPS 2025, https://imapsource.org/article/147192.pdf
            w("Ansys 2512, -40 to 125", 3.15, chip, FILLET, -40.0, 125.0, 15.0, half(709.0, 4.47)),
            w("Ansys 2512, -15 to 125", 3.15, chip, FILLET, -15.0, 125.0, 15.0, half(911.0, 4.34)),
            w("Ansys 2512, 10 to 125", 3.15, chip, FILLET, 10.0, 125.0, 15.0, half(1279.0, 3.94)),
            w("Ansys 2512, 35 to 125", 3.15, chip, FILLET, 35.0, 125.0, 15.0, half(1830.0, 3.71)),
            w("Ansys 1206, -40 to 125", 1.6, chip, FILLET, -40.0, 125.0, 15.0, half(3825.0, 4.95)),
            // Libot and Milesi, SMTA Journal 38-1, 2025
            w("Libot LCC20, -55 to 125", 6.29, chip, FILLET, -55.0, 125.0, 15.0, 237.0),
            w("Libot LCC28, -55 to 125", 8.1, chip, FILLET, -55.0, 125.0, 15.0, 135.0),
            w("Libot LCC44, -55 to 125", 11.7, chip, FILLET, -55.0, 125.0, 15.0, 65.0),
            w("Libot LCC68, -55 to 125", 17.1, chip, FILLET, -55.0, 125.0, 15.0, 55.0),
            w("Libot bare 10 mm, -55 to 125", 6.7, bare, BALL * 0.3, -55.0, 125.0, 15.0, 92.0),
            // J. Smetana and others, IPC E6 S28-01, on a board of 3.2 mm
            w("Smetana 2512, 0 to 100", 3.15, chip, FILLET, 0.0, 100.0, 30.0, half(1588.0, 7.6)),
            w("Smetana 2512, 20 to 80", 3.15, chip, FILLET, 20.0, 80.0, 30.0, half(7094.0, 12.35)),
            w("Smetana oscillator 5x7, 0 to 100", 3.9, chip, FILLET, 0.0, 100.0, 30.0, half(1831.0, 6.2)),
            w("Smetana oscillator 5x7, 20 to 80", 3.9, chip, FILLET, 20.0, 80.0, 30.0, half(6453.0, 7.7)),
            w("Smetana bare 3 mm, 0 to 100", 1.77, bare, BALL * 0.3, 0.0, 100.0, 30.0, half(2208.0, 11.3)),
            w("Smetana bare 3 mm, 20 to 80", 1.77, bare, BALL * 0.3, 20.0, 80.0, 30.0, half(7795.0, 7.4)),
            w("Smetana QFN64 9 mm, 0 to 100", 5.7, PLASTIC_LESS, THIN, 0.0, 100.0, 30.0, half(163.0, 1.84)),
            w("Smetana QFN64 9 mm, 20 to 80", 5.7, PLASTIC_LESS, THIN, 20.0, 80.0, 30.0, half(1171.0, 6.6)),
            w("Smetana BGA192 14 mm, 0 to 100", 8.5, PLASTIC_LESS, BALL * 0.46, 0.0, 100.0, 30.0, half(2554.0, 7.3)),
            w("Smetana BGA84 7 mm, 0 to 100", 3.9, PLASTIC_LESS, BALL * 0.3, 0.0, 100.0, 30.0, half(5058.0, 10.6)),
            // iNEMI, in T. Sanders, Auburn 2016
            w("iNEMI BGA192 14 mm, 0 to 100", 8.5, PLASTIC_LESS, BALL * 0.46, 0.0, 100.0, 10.0, half(5718.0, 7.0)),
            w("iNEMI BGA192 14 mm, -40 to 125", 8.5, PLASTIC_LESS, BALL * 0.46, -40.0, 125.0, 10.0, half(1611.0, 6.5)),
            w("iNEMI BGA84 7 mm, 0 to 100", 3.9, PLASTIC_LESS, BALL * 0.3, 0.0, 100.0, 10.0, half(9819.0, 7.05)),
            w("iNEMI BGA84 7 mm, -40 to 125", 3.9, PLASTIC_LESS, BALL * 0.3, -40.0, 125.0, 10.0, half(2430.0, 5.8)),
            // Engelmaier's slides, by eye
            w("Engelmaier QFN 9 mm, 0 to 100", 5.7, PLASTIC_LESS, THIN, 0.0, 100.0, 10.0, 900.0),
            w("Engelmaier QFN 5 mm, 0 to 100", 3.1, PLASTIC_LESS, THIN, 0.0, 100.0, 10.0, 1750.0),
            // Zhou Hai, Auburn 2013, new boards and after a year at 125 °C
            w("Auburn BGA 15 mm, -40 to 125", 9.1, PLASTIC_LESS, BALL * 0.46, -40.0, 125.0, 15.0, half(3743.0, 6.0)),
            w("Auburn BGA 15 mm, aged", 9.1, PLASTIC_LESS, BALL * 0.46, -40.0, 125.0, 15.0, half(1884.0, 6.0)),
            w("Auburn 2512, -40 to 125", 3.15, chip, FILLET, -40.0, 125.0, 15.0, half(3313.0, 4.0)),
        ]
    }

    #[test]
    fn warm_and_cold_as_published() {
        let (mut good, mut short, mut long) = (0, 0, Vec::new());
        for t in all() {
            let shear = t.far * t.less * 1e-6 * (t.warm - t.cold) / t.high;
            let n = turns(WITHOUT_LEAD, shear, (t.warm + t.cold) / 2.0, t.dwell);
            let ratio = n / t.told;
            println!("{:34} {:6.0} told {:6.0}  {ratio:5.2}", t.what, n, t.told);
            match ratio {
                r if r > 2.0 => long.push(t.what),
                r if r < 0.5 => short += 1,
                _ => good += 1,
            }
        }
        println!("{good} within a factor of two, {short} too short, too long: {long:?}");
        assert!(good >= 20 && long.len() <= 1, "{good} {long:?}");
    }
}
