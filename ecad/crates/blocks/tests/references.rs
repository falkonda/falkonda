//! Thirteen supplies that the makers of the chips built and measured, asked for here. The values in brackets of the makers are from
//! the circuits in their data sheets; efficiency is read
//! from their plots by eye, to about half a percent, and the ripple with its spikes is measured in their pictures.
//! `ripple_is_that_of_the_plots` in `power.rs` has more of these, with the makers' own capacitors.

use ecad_blocks::ready::{Offer, Supply, offer_with};

struct Made {
    chip: &'static str,
    input: f64,
    output: f64,
    amps: f64,
    /// Coil and capacitors at the output in the maker's circuit.
    henries: f64,
    farads: f64,
    /// Upper over lower resistor of the divider.
    divider: f64,
    efficiency: f64,
    /// Volts from the lowest to the highest at the output, and at which current, where the sheet shows it.
    ripple: Option<(f64, f64)>,
}

const fn made(chip: &'static str, [input, output, amps]: [f64; 3], [henries, farads, divider]: [f64; 3], efficiency: f64, ripple: Option<(f64, f64)>) -> Made {
    Made { chip, input, output, amps, henries, farads, divider, efficiency, ripple }
}

/// Sheets of SG Micro: SGM61137, SGM61032A, SGM61430, SGM61410, SGM61630A, SGM6603, SGM66051,
/// SGM61060, SGM61162 and SGM62112, as named in `chips.rs`.
const ALL: [Made; 13] = [
    made("SGM61137A", [12.0, 3.3, 3.0], [1.5e-6, 44e-6, 4.53], 0.905, Some((7.6e-3, 3.0))),
    made("SGM61137A", [12.0, 5.0, 3.0], [2.2e-6, 44e-6, 7.5], 0.930, None),
    made("SGM61032A", [5.0, 1.8, 3.0], [1e-6, 22e-6, 2.0], 0.884, Some((5.8e-3, 3.0))),
    made("SGM61032A", [5.0, 3.3, 3.0], [1e-6, 22e-6, 4.5], 0.925, None),
    made("SGM61430", [12.0, 5.0, 3.0], [10e-6, 98.7e-6, 75.0 / 14.3], 0.900, Some((6.2e-3, 3.0))),
    made("SGM61410", [24.0, 5.0, 0.6], [22e-6, 22e-6, 5.25], 0.888, None),
    made("SGM61410", [18.0, 12.0, 0.6], [47e-6, 47e-6, 14.0], 0.946, None),
    made("SGM61630A", [12.0, 5.0, 3.0], [10e-6, 94e-6, 57.6 / 10.2], 0.887, Some((11.6e-3, 3.0))),
    made("SGM6603-ADJ", [2.4, 3.3, 0.1], [4.7e-6, 10e-6, 5.6], 0.930, None),
    made("SGM66051-ADJ", [3.6, 5.0, 0.5], [2.2e-6, 22e-6, 1000.0 / 110.0], 0.955, Some((31.5e-3, 0.5))),
    made("SGM61060", [5.0, 1.2, 6.0], [1e-6, 235e-6, 1.0], 0.878, None),
    made("SGM61162", [12.0, 3.3, 6.0], [2.2e-6, 44e-6, 100.0 / 22.1], 0.910, Some((27.2e-3, 6.0))),
    made("SGM62112-ADJ", [4.2, 3.3, 0.5], [2.2e-6, 20e-6, 5.6], 0.944, Some((4.5e-3, 0.5))),
];

/// `2.2uH 4.1A`, `22uF 25V`, `45.3k`, `15p`.
fn value(words: &str) -> f64 {
    let word = words.split_whitespace().next().unwrap();
    let end = word.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(word.len());
    let size = match word[end..].chars().next() {
        Some('p') => 1e-12,
        Some('n') => 1e-9,
        Some('u' | 'µ') => 1e-6,
        Some('m') => 1e-3,
        Some('k') => 1e3,
        Some('M') => 1e6,
        _ => 1.0,
    };
    word[..end].parse::<f64>().unwrap() * size
}

fn sum(offer: &Offer, roles: &[&str]) -> f64 {
    offer.ready.notes.iter().filter(|n| roles.contains(&n.role)).map(|n| value(&n.value)).sum()
}

#[test]
fn supplies_of_the_makers() {
    let (mut worst, mut mean) = (0.0f64, 0.0);
    println!("{:<14}{:>16}{:>18}{:>18}{:>14}{:>20}{:>18}", "chip", "asked", "coil uH", "output uF", "divider", "efficiency %", "ripple mV");
    for m in &ALL {
        let ask = |amps: f64| Supply { input: (m.input, m.input), output: m.output, current: amps, ambient: 25.0 };
        let offer = offer_with(ask(m.amps), m.chip).unwrap();
        let henries = sum(&offer, &["Inductor"]);
        let farads = sum(&offer, &["Output capacitor"]);
        let divider = sum(&offer, &["Upper divider resistor"]) / sum(&offer, &["Lower divider resistor"]);
        let efficiency = offer.figures.efficiency.0;
        let ripple = m.ripple.map(|(v, amps)| (offer_with(ask(amps), m.chip).unwrap().figures.ripple, v));
        let off = 100.0 * (efficiency - m.efficiency);
        println!(
            "{:<14}{:>16}{:>18}{:>18}{:>14}{:>20}{:>18}",
            m.chip,
            format!("{} V {} V {} A", m.input, m.output, m.amps),
            format!("{:.1} ({:.1})", 1e6 * henries, 1e6 * m.henries),
            format!("{:.0} ({:.0})", 1e6 * farads, 1e6 * m.farads),
            format!("{divider:.2} ({:.2})", m.divider),
            format!("{:.1} ({:.1}) {off:+.1}", 100.0 * efficiency, 100.0 * m.efficiency),
            ripple.map_or(String::new(), |(r, v)| format!("{:.1} ({:.1})", 1e3 * r, 1e3 * v)),
        );
        worst = worst.max(off.abs());
        mean += off.abs() / ALL.len() as f64;
        assert!((divider / m.divider - 1.0).abs() < 0.03, "{}: the divider is {divider}", m.chip);
        assert!((0.45..=2.2).contains(&(henries / m.henries)), "{}: the coil is {henries}", m.chip);
        assert!((0.45..=4.0).contains(&(farads / m.farads)), "{}: the output has {farads}", m.chip);
        // Where the page says why its plot shows more, it may.
        let is_told = offer.ready.check.iter().any(|c| c.starts_with("Ripple:"));
        if let Some((r, v)) = ripple.filter(|_| !is_told) {
            assert!((0.4..=1.4).contains(&(r / v)), "{}: the ripple is {r}", m.chip);
        }
    }
    println!("efficiency: {mean:.1} points off on average, {worst:.1} at most");
    assert!(worst < 3.0 && mean < 1.5);
}
