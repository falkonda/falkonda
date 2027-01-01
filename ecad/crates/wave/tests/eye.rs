//! Bits through networks for which the answer is known.

use ecad_wave::time::{STEPS, follow, random_bits};
use ecad_wave::{Branch, Clocking, Complex, Edges, Eye, GROUND, Network, Port};

/// What comes through a resistor into a capacitor.
fn slow(tau: f64, clocking: &Clocking) -> Vec<Complex> {
    let mut net = Network::default();
    let at = net.point();
    net.branch(Branch::capacitor(tau / 50.0), at, GROUND);
    net.with(&[Port::new(at, 50.0)]).each(&clocking.hertz(), |s| s.driven(0)[at]).unwrap()
}

#[test]
fn a_capacitor_charges_as_it_should() {
    let clocking = Clocking::new(1e-9, 20e-12, 30e-9);
    let tau = 0.4e-9;
    let pulse = clocking.pulse(&slow(tau, &clocking));
    for (i, &volts) in pulse.iter().enumerate().take(6 * STEPS) {
        let t = (i as f64 / STEPS as f64 - 1.0) * 1e-9;
        let step = |t: f64| if t > 0.0 { 1.0 - (-t / tau).exp() } else { 0.0 };
        // The edge is rounded where it begins and ends.
        if t.abs() > 40e-12 && (t - 1e-9).abs() > 40e-12 {
            assert!((volts - (step(t) - step(t - 1e-9))).abs() < 2e-3, "{volts} at {t}");
        }
    }
}

#[test]
fn no_row_of_bits_is_worse_than_the_eye() {
    let clocking = Clocking::new(0.4e-9, 20e-12, 10e-9);
    let pulse = clocking.pulse(&slow(0.25e-9, &clocking));
    let eye = Eye::of(&clocking, &pulse, &[], 0.0);
    // A bit alone comes to 1 - e^-1.6 at its end, and what is missing is what others still have.
    let missing = (-0.4f64 / 0.25).exp();
    let best = eye.open.iter().copied().fold(f64::MIN, f64::max);
    assert!((best - (1.0 - 2.0 * missing)).abs() < 0.03, "{best} for {}", 1.0 - 2.0 * missing);

    let bits = random_bits(6000);
    let seen = follow(&clocking, &pulse, &bits);
    let shift = (eye.delay / clocking.bit * STEPS as f64).round() as usize + STEPS;
    let (mut ones, mut zeros) = (f64::MAX, f64::MIN);
    for k in clocking.bits..bits.len() - 4 {
        let at = (k - clocking.bits) * STEPS + shift;
        if bits[k] { ones = ones.min(seen[at]) } else { zeros = zeros.max(seen[at]) }
    }
    // Random bits come near to it, but not below.
    let height = ones - zeros;
    assert!(height >= eye.height() - 1e-9 && height < eye.height() + 0.02, "{height} for {}", eye.height());
}

/// Up and down edges of a line that answers slowly, with an echo, as if the driver were quicker one way.
fn edges(up: f64, down: f64) -> Edges {
    let answer = |t: f64, tau: f64| if t > 0.0 { 1.0 - (-t / tau).exp() + 0.1 * (t / 0.3e-9).sin() * (-t / 0.5e-9).exp() } else { 0.0 };
    let each = |i: usize| i as f64 * 0.4e-9 / STEPS as f64;
    Edges {
        up: (0..16 * STEPS).map(|i| 0.2 + answer(each(i), up)).collect(),
        down: (0..16 * STEPS).map(|i| 1.2 - answer(each(i), down)).collect(),
    }
}

/// Where both edges are alike, it has to be the eye of single bits.
#[test]
fn edges_that_are_alike_make_the_same_eye() {
    let own = edges(0.25e-9, 0.25e-9);
    let clocking = Clocking { bit: 0.4e-9, edge: 20e-12, bits: 16 };
    let step = |i: usize| own.up.get(i).map_or(1.0, |v| v - 0.2);
    let pulse: Vec<f64> = (0..16 * STEPS).map(|i| step(i) - if i < STEPS { 0.0 } else { step(i - STEPS) }).collect();
    let other: Vec<f64> = pulse.iter().map(|v| 0.05 * v).collect();
    let usual = Eye::of(&clocking, &pulse, std::slice::from_ref(&other), 0.01);
    let (new, volts) = Eye::of_edges(&clocking, &own, &[other], 0.01);
    assert!((usual.height() - new.height()).abs() < 0.005, "{} {}", usual.height(), new.height());
    assert!((usual.width(0.1) - new.width(0.1)).abs() < 0.04);
    let [low, high] = volts[STEPS / 2];
    assert!((high - low - new.height()).abs() < 1e-9);
}

#[test]
fn no_row_of_bits_is_worse_than_the_edges_say() {
    let own = edges(0.35e-9, 0.15e-9);
    let clocking = Clocking { bit: 0.4e-9, edge: 20e-12, bits: 16 };
    let (eye, _) = Eye::of_edges(&clocking, &own, &[], 0.0);
    let bits = random_bits(30_000);
    let seen = own.follow(&bits);
    let after = (eye.delay / clocking.bit * STEPS as f64).round() as usize;
    let (mut least, mut most) = (f64::INFINITY, f64::NEG_INFINITY);
    for (i, &one) in bits.iter().enumerate().skip(40).take(29_000) {
        let volts = seen[i * STEPS + after];
        if one { least = least.min(volts) } else { most = most.max(volts) }
    }
    let height = least - most;
    assert!(height >= eye.height() - 1e-9 && height < eye.height() + 0.03, "{height} {}", eye.height());
}

/// Half of an edge through a resistor into a capacitor is there after ln 2 of its time. One that goes up and down all the
/// time never gets to its ends, and so is there earlier.
#[test]
fn edges_arrive_when_they_should() {
    let (bit, tau) = (0.4e-9, 0.25e-9);
    let clocking = Clocking::new(bit, 10e-12, 10e-9);
    let eye = Eye::of(&clocking, &clocking.pulse(&slow(tau, &clocking)), &[], 0.0);
    let (once, always) = (tau * 2f64.ln(), tau * (2.0 / (1.0 + (-bit / tau).exp())).ln());
    assert!((eye.edge - once).abs() < 1e-12, "{} {once}", eye.edge);
    assert!((eye.beat - always).abs() < 1e-12, "{} {always}", eye.beat);

    let after = |t: f64| if t > 0.0 { 1.0 - (-t / tau).exp() } else { 0.0 };
    let each = |i: usize| after(i as f64 * bit / STEPS as f64);
    let own = Edges { up: (0..16 * STEPS).map(each).collect(), down: (0..16 * STEPS).map(|i| 1.0 - each(i)).collect() };
    let (same, _) = Eye::of_edges(&clocking, &own, &[], 0.0);
    assert!((same.edge - once).abs() < 1e-12 && (same.beat - always).abs() < 1e-12, "{} {}", same.edge, same.beat);
}

/// The eye opens and shuts where its height says, and later and earlier with a neighbour.
#[test]
fn an_eye_tells_from_when_to_when_it_is_open() {
    let clocking = Clocking::new(0.4e-9, 40e-12, 10e-9);
    let pulse = clocking.pulse(&slow(0.05e-9, &clocking));
    let other: Vec<f64> = pulse.iter().map(|v| 0.1 * v).collect();
    let eye = Eye::of(&clocking, &pulse, &[other], 0.0);
    let [calm, loud] = [true, false].map(|c| eye.times(0.3, c).unwrap());
    assert!(calm[0] < loud[0] && loud[1] < calm[1], "{calm:?} {loud:?}");
    let width = (loud[1] - loud[0]) / clocking.bit;
    assert!((width - eye.width(0.3)).abs() < 2.5 / STEPS as f64, "{width} {}", eye.width(0.3));
    // 30 % of the whole eye is there when 65 % of the edge are, which takes 1.05 of its time.
    assert!((calm[0] - 1.05 * 0.05e-9).abs() < 4e-12, "{:e}", calm[0]);
    assert!(eye.times(2.0, true).is_none());
}
