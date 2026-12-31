//! How fast parts age, each rule with the public source that it comes from. What a rule was not made for
//! gives no number. Somebody trusts these numbers: where one may be off, it is too short and never too long.

/// Hours in a year.
pub(crate) const YEAR: f64 = 8766.0;

/// Data sheets stop here: a primary lithium cell lasts "more than 10 years" (VARTA Microbattery, "Lithium
/// Primary Cells", <https://farnell.com/datasheets/3200590.pdf>).
pub(crate) const CELL_YEARS: f64 = 10.0;

/// What the contacts of a relay switch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Load {
    /// What only takes its current, such as heaters and supplies.
    Plain,
    /// Motors, valves and coils, which make sparks.
    Coil,
    /// Lamps with a filament, which take much more while they are cold.
    Lamp,
}

impl Load {
    /// At this part of the rated current the wear is e times that without any.
    fn bears(self) -> f64 {
        match self {
            Load::Plain => 0.8,
            Load::Coil => 0.4,
            Load::Lamp => 0.2,
        }
    }
}

/// The part of what the rule promises for less current that is counted. With more than 0.69 it would be above the
/// curve of the Hongfa HF46F at 3 A, and those curves were read by eye.
const GAIN: f64 = 0.6;

/// How often contacts switch some amperes. `told`: how often they switch how much without coil or lamp, by the
/// data sheet. `None` above the highest current that is told.
///
/// The wear grows with exp((S / 0.8)²), S being the part of the rated current: MIL-HDBK-217F, section 13.1,
/// "Load Stress Factor" (<https://www.dinfo.unifi.it/upload/sub/laboratori/labmaq/labme_1/mil_hdbk_217f.pdf>).
pub(crate) fn contacts(told: &[(f64, f64)], amps: f64, load: Load) -> Option<f64> {
    let rated = told.iter().map(|t| t.1).reduce(f64::max)?;
    if amps > rated * (1.0 + 1e-9) {
        return None;
    }
    // The nearest that is told for as much or more.
    let above = told.iter().filter(|t| t.1 >= amps * (1.0 - 1e-9));
    let (count, at) = above.min_by(|a, b| a.1.total_cmp(&b.1))?;
    let wear = |amps: f64, bears: f64| (amps / rated / bears).powi(2);
    let gain = wear(*at, Load::Plain.bears()) - wear(amps, load.bears());
    // Not more than what is told for less.
    let below = told.iter().filter(|t| t.1 < amps).map(|t| t.0).fold(f64::INFINITY, f64::min);
    Some((count * (if gain > 0.0 { GAIN * gain } else { gain }).exp()).min(below))
}

/// Fans gain nothing from being colder than this, in °C.
const FAN_COLDEST: f64 = 40.0;
/// Hardly any fan is made for more, in °C.
const FAN_WARMEST: f64 = 70.0;
/// How much longer a fan lasts for each 10 °C less. Data sheets with two temperatures say 1.28 (ebm-papst 4414 H)
/// and 1.32 (Sanyo Denki 9GA0312P3K001).
const FAN_GAIN: f64 = 1.25;

/// How many hours the bearings of a fan last in air of some °C. `told`: hours at temperatures.
///
/// The grease lasts 1.5 times shorter for each 10 °C more, by the rule of Booser as it stands in "How to
/// evaluate fan life", Electronics Cooling, May 1996
/// (<https://electronics-cooling.com/1996/05/how-to-evaluate-fan-life>). For less than what is told it is only
/// `FAN_GAIN` times longer, which is less than what makers use.
pub(crate) fn fan(told: &[(f64, f64)], celsius: f64) -> Option<f64> {
    let mut told = told.to_vec();
    told.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (first, last) = (*told.first()?, *told.last()?);
    if celsius > last.1.max(FAN_WARMEST) {
        return None;
    }
    let celsius = celsius.max(FAN_COLDEST.min(first.1));
    if celsius <= first.1 {
        return Some(first.0 * FAN_GAIN.powf((first.1 - celsius) / 10.0));
    }
    if celsius >= last.1 {
        return Some(last.0 * 1.5_f64.powf((last.1 - celsius) / 10.0));
    }
    between(&told, celsius, |c| c)
}

/// Between two that are told, along a straight line of the logarithm over `scale`.
fn between(told: &[(f64, f64)], celsius: f64, scale: impl Fn(f64) -> f64) -> Option<f64> {
    let pair = told.windows(2).find(|w| w[0].1 <= celsius && celsius <= w[1].1)?;
    let [a, b] = [pair[0], pair[1]];
    if b.1 - a.1 < 1e-9 {
        return Some(a.0.min(b.0));
    }
    let part = (scale(celsius) - scale(a.1)) / (scale(b.1) - scale(a.1));
    Some(a.0 * (b.0 / a.0).powf(part))
}

/// The life of a filament follows its voltage to this power, says Oshino Lamps, "General Information"
/// (<https://so-much-stuff.com/pdp8/repair/OSHINO%20LAMPS%20Ltd%20_%20Product%20_%20General%20Information.pdf>).
///
/// The power lies between 12 and 16 (<https://en.wikipedia.org/wiki/Lamp_rerating>). So below its voltage a lamp gains
/// with the smaller one, and above it loses with the larger one.
const FILAMENT: [i32; 2] = [12, 16];

/// How many hours a lamp with a filament lasts at some volts. Far below its own voltage other things break it,
/// and nobody measures what lies far above.
pub(crate) fn filament(told: (f64, f64), volts: f64) -> Option<f64> {
    let share = volts / told.1;
    (share <= 1.15).then(|| told.0 * share.max(0.8).powi(-FILAMENT[usize::from(share > 1.0)]))
}

/// How many hours an LED for light keeps what its data sheet calls its life. Between two temperatures that are
/// told it follows Arrhenius, as IES TM-21 has it (`https://www.energystar.gov/`, "TM-21 Calculator"). Colder
/// than all of them nothing is gained, and warmer there is no number.
pub(crate) fn light(told: &[(f64, f64)], celsius: f64) -> Option<f64> {
    let mut told = told.to_vec();
    told.sort_by(|a, b| a.1.total_cmp(&b.1));
    if celsius <= told.first()?.1 {
        return Some(told[0].0);
    }
    between(&told, celsius, |c| 1.0 / (c + 273.15))
}

/// The part of its capacity that a cell gives if it is emptied by so many amperes at a time.
///
/// The CR2032 of Panasonic holds at least 225 mAh at 0.2 mA, and with pulses of 10 mA at least 12.5 hours of
/// them, 125 mAh (<https://docs.rs-online.com/34df/A700000016242140.pdf>). Between and beyond that along a
/// straight line of the logarithms, and for other cells by their size. The same sheet has 155 hours at 2 kΩ, and
/// this line 120.
pub(crate) fn gives(ah: f64, amps: f64) -> f64 {
    (amps * 1125.0 / ah).max(1.0).powf(-0.151)
}

/// What stands on a cell is what most have. The least is 225 of 240 mAh in the same sheet.
pub(crate) const LEAST: f64 = 225.0 / 240.0;

/// How often a memory can be written at some °C, as a part of how often at 25 °C: 4,000,000 times there, and
/// 1,200,000 at 85 °C, 500,000 at 105 °C and 300,000 at 125 °C (ROHM BR24H64-5AC,
/// <https://fscdn.rohm.com/en/products/databook/datasheet/ic/memory/eeprom/br24h64xxx-5ac-e.pdf>).
pub(crate) fn writes(celsius: f64) -> f64 {
    const TOLD: [(f64, f64); 4] = [(1.0, 25.0), (0.3, 85.0), (0.125, 105.0), (0.075, 125.0)];
    between(&TOLD, celsius.clamp(25.0, 125.0), |c| c).unwrap_or(0.075)
}

/// The hours until a cell is empty that isn't charged. By itself it loses at most 2 % a year (data sheet of the
/// CR2032 of Panasonic, <https://docs.rs-online.com/34df/A700000016242140.pdf>). That doubles for each 10 °C
/// above 25: 1 % becomes 16 % at 65 °C in Panasonic's "Lithium Whitepaper"
/// (<https://energy.panasonic.com/dam/master/pdf/eu/material/Lithium%20Whitepaper_.pdf>).
pub(crate) fn empties(ah: f64, amps: f64, celsius: f64) -> f64 {
    let own = 0.02 * 2_f64.powf((celsius - 25.0).max(0.0) / 10.0) * ah / YEAR;
    (ah / (amps.max(0.0) + own)).min(CELL_YEARS * YEAR)
}

/// The part of its capacity that a full lithium cell has left after so many years at some °C, without use.
///
/// Werner, Paarmann, Wetzel, "Calendar Aging of Li-Ion Cells", Batteries 2021, 7, 28, equations 5 to 8 with
/// table 3 (<https://doi.org/10.3390/batteries7020028>). It was measured on one kind of cell at 40 to 60 °C.
pub(crate) fn rests(years: f64, celsius: f64) -> f64 {
    /// Full, in percent, as nothing ages a cell more.
    const FULL: f64 = 100.0;
    let warmth = |energy: f64| (-energy / (8.314 * (celsius + 273.15))).exp();
    let weeks = years * YEAR / 168.0;
    let falls = (2635.0 * FULL - 52.16 * FULL.powi(2) + 0.3072 * FULL.powi(3)) * warmth(36040.0);
    let quick = (27200.0 + 749.5 * FULL) * warmth(36040.0);
    let steady = (-1225.0 - 21.61 * FULL) * warmth(39400.0);
    1.0 + falls * ((-quick * weeks).exp() - 1.0) + steady * weeks
}

/// The years until a cell that is charged again and again has 80 % left: what it loses by lying there and by
/// `times` full charges a day, added up. `told` are the charges that its maker promises until then.
pub(crate) fn fades(told: f64, times: f64, celsius: f64) -> Option<f64> {
    /// Where it was measured, in °C. Colder than that nothing is said to be gained.
    const RANGE: (f64, f64) = (40.0, 60.0);
    if celsius > RANGE.1 {
        return None;
    }
    let lost = |years: f64| (1.0 - rests(years, celsius.max(RANGE.0))) / 0.2 + times * 365.25 * years / told;
    let (mut good, mut bad) = (0.0, 50.0);
    for _ in 0..60 {
        let middle = (good + bad) / 2.0;
        if lost(middle) < 1.0 { good = middle } else { bad = middle }
    }
    Some(good)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, part: f64) {
        assert!((a - b).abs() <= part * b.abs(), "{a} is not near {b}");
    }

    /// Shorter than what a sheet says, but not by more than some part.
    fn below(a: f64, sheet: f64, part: f64) {
        assert!(a <= sheet && a >= sheet * (1.0 - part), "{a} for {sheet}");
    }

    /// Panasonic, JW relays, 1 Form A, sealed, high capacity (ASCTB190E): at least 30,000 times 10 A and
    /// 100,000 times 5 A at 250 V AC. The one with a changeover 20,000 times 10 A and 100,000 times 6 A.
    #[test]
    fn a_relay_of_panasonic_is_not_promised_too_much() {
        below(contacts(&[(30e3, 10.0)], 5.0, Load::Plain).unwrap(), 100e3, 0.40);
        below(contacts(&[(20e3, 10.0)], 6.0, Load::Plain).unwrap(), 100e3, 0.65);
        // Between two that are told it never gets better than the one for less.
        let both = [(30e3, 10.0), (32e3, 5.0)];
        assert_eq!(contacts(&both, 5.1, Load::Plain), Some(32e3));
    }

    /// Two curves of data sheets, read off by eye: Hongfa HF46F (AgNi) and Finder 40.31. The rule stays
    /// below both.
    #[test]
    fn curves_of_two_makers_are_not_passed() {
        for (amps, times) in [(4.0, 150e3), (3.0, 200e3), (2.0, 330e3)] {
            below(contacts(&[(100e3, 5.0)], amps, Load::Plain).unwrap(), times, 0.34);
        }
        below(contacts(&[(200e3, 10.0)], 4.0, Load::Plain).unwrap(), 600e3, 0.28);
    }

    #[test]
    fn contacts_bear_less_of_motors_and_lamps() {
        let told = [(100e3, 10.0), (300e3, 4.0)];
        let of = |amps, load| contacts(&told, amps, load);
        near(of(10.0, Load::Plain).unwrap(), 100e3, 1e-9);
        near(of(4.0, Load::Plain).unwrap(), 300e3, 1e-9);
        assert!(of(4.0, Load::Coil) < of(4.0, Load::Plain) && of(4.0, Load::Lamp) < of(4.0, Load::Coil));
        assert_eq!(of(10.5, Load::Plain), None);
    }

    /// ebm-papst 4414 H: 57,500 hours at 40 °C and 27,500 at 70 °C. Sanyo Denki 9GA0312P3K001: 70,000 at 40 °C
    /// and 40,000 at 60 °C.
    #[test]
    fn two_fans_come_out() {
        below(fan(&[(27_500.0, 70.0)], 40.0).unwrap(), 57_500.0, 0.07);
        below(fan(&[(40_000.0, 60.0)], 40.0).unwrap(), 70_000.0, 0.11);
        // The other way it is careful.
        let hot = fan(&[(57_500.0, 40.0)], 70.0).unwrap();
        assert!((15_000.0..27_500.0).contains(&hot), "{hot}");
        let both = [(57_500.0, 40.0), (27_500.0, 70.0)];
        near(fan(&both, 55.0).unwrap(), (57_500.0_f64 * 27_500.0).sqrt(), 1e-9);
        assert_eq!(fan(&both, 20.0), fan(&both, 40.0));
        assert_eq!(fan(&both, 71.0), None);
    }

    /// Panasonic CR2032: at least 1,200 hours at 15 kΩ, which are about 0.193 mA, 155 hours at 2 kΩ, and 12.5
    /// hours of pulses of 10 mA.
    #[test]
    fn a_button_cell_is_not_promised_too_much() {
        let hours = |amps: f64| empties(0.225 * gives(0.225, amps), amps, 20.0);
        below(hours(0.193e-3), 1200.0, 0.04);
        below(hours(1.4e-3), 155.0, 0.24);
        below(hours(10e-3), 12.5, 0.01);
        assert!(0.24 * LEAST <= 0.225 + 1e-9);
        // Hardly used it is its age that counts, unless it lies in the warm.
        near(empties(0.225, 1e-7, 25.0), 10.0 * YEAR, 1e-9);
        assert!(empties(0.225, 1e-7, 65.0) < 3.5 * YEAR);
    }

    /// The figure of the paper for 60 °C after 26 weeks, for a cell that is less full: about 88 % measured. A
    /// full one has less left.
    #[test]
    fn a_warm_cell_fades() {
        let left = rests(26.0 * 7.0 / 365.25, 60.0);
        assert!((0.78..0.88).contains(&left), "{left}");
        let idle = |celsius: f64| fades(500.0, 0.0, celsius).unwrap();
        near(idle(40.0), 3.2, 0.05);
        assert_eq!(idle(25.0), idle(40.0));
        // 500 charges, one each day, take less than the 1.4 years that they alone would.
        let used = fades(500.0, 1.0, 25.0).unwrap();
        assert!((0.7..0.9).contains(&used), "{used}");
        assert_eq!(fades(500.0, 0.0, 61.0), None);
    }

    #[test]
    fn a_warm_memory_is_written_less_often() {
        near(writes(85.0) * 4e6, 1.2e6, 1e-9);
        near(writes(105.0) * 4e6, 0.5e6, 1e-9);
        assert!(writes(0.0) == 1.0 && (0.7..0.8).contains(&writes(40.0)) && writes(150.0) == writes(125.0));
    }

    #[test]
    fn lamps_and_leds() {
        // Five percent less make almost twice as many hours.
        near(filament((1500.0, 14.0), 13.3).unwrap(), 1500.0 * 1.85, 0.01);
        near(filament((1500.0, 14.0), 14.0).unwrap(), 1500.0, 1e-9);
        near(filament((1500.0, 14.0), 14.7).unwrap(), 1500.0 * 0.458, 0.01);
        assert_eq!(filament((1500.0, 14.0), 5.0), filament((1500.0, 14.0), 11.0));
        assert_eq!(filament((1500.0, 14.0), 17.0), None);
        // Cree XP-G4: until 90 % are left, 48,400 hours at 85 °C and 43,800 at 105 °C.
        let told = [(43_800.0, 105.0), (48_400.0, 85.0)];
        let middle = light(&told, 95.0).unwrap();
        assert!((43_800.0..48_400.0).contains(&middle), "{middle}");
        assert_eq!((light(&told, 40.0), light(&told, 106.0)), (Some(48_400.0), None));
    }
}
