//! Three circuits that others built, measured and published with all their values, against what is worked out here.
//! The levels are read off their figures, to about 1.5 dB.

use super::sender::{Flow, Sender};
use super::{Entry, Filter, Ports, Setup};
use crate::web::{Link, Web};
use ecad_board::NetId;

fn series(ohms: f64, henries: f64, farads: f64) -> Link {
    Link::Series { ohms, henries, farads }
}

/// The whole board at two places: the plug, and the converter behind `between`, with `links` to ground there.
fn entry(between: Link, links: &[Link], sender: Sender) -> Entry {
    let mut web = Web::default();
    let [plug, converter] = [0, 1].map(|p| web.place(p, NetId(1)));
    web.links.push((plug, Some(converter), between));
    web.links.extend(links.iter().map(|l| (converter, None, *l)));
    Entry {
        net: NetId(1),
        part: 0,
        volts: 12.0,
        lowest: 12.0,
        amps: 1.0,
        watts: 12.0,
        is_alone: true,
        fastest: sender.hertz,
        senders: vec![sender],
        ports: Ports::of(&web, &[plug, converter]),
    }
}

/// A current that `at` tells for each part of a turn.
fn any(at: impl Fn(f64) -> f64) -> Flow {
    Flow::Any((0..8192).map(|i| at((i as f64 + 0.5) / 8192.0)).collect())
}

/// How far what is worked out is above what was measured at each frequency in megahertz: the mean, the mean without
/// the sign, and the worst. A tone counts as the loudest within 15 %, as the figures show the brim of all tones.
fn errors(name: &str, entry: &Entry, setup: &Setup, measured: &[(f64, f64)]) -> [f64; 3] {
    let heard = entry.heard(setup, &Filter::default());
    println!("{name}\n{:>8} {:>9} {:>11} {:>7} {:>7} {:>7}", "MHz", "measured", "worked out", "error", "apart", "alike");
    let one = |&(mega, level): &(f64, f64)| {
        let near = heard.iter().filter(|l| (l.hertz / 1e6 / mega).ln().abs() < 0.15);
        let own = near.max_by(|a, b| a.level.total_cmp(&b.level)).unwrap();
        let error = own.level - level;
        println!("{mega:>8} {level:>9} {:>11.1} {error:>+7.1} {:>7.1} {:>7.1}", own.level, own.apart, own.alike);
        error
    };
    let all: Vec<f64> = measured.iter().map(one).collect();
    let count = all.len() as f64;
    let mean = all.iter().sum::<f64>() / count;
    let size = all.iter().map(|e| e.abs()).sum::<f64>() / count;
    let worst = all.iter().fold(0.0f64, |m, e| m.max(e.abs()));
    println!("mean {mean:+.1} dB, {size:.1} dB without the sign, worst {worst:.1} dB\n");
    [mean, size, worst]
}

/// Riener and others, "Broadband Modeling and Simulation Strategy for Conducted Emissions of Power Electronic Systems
/// Up to 400 MHz", Electronics 2022, 11, 4217, figure 25. A half bridge of GaN at 200 kHz with a coil of 12 µH and
/// 10 ohms as its load, which stands on the table.
fn half_bridge(volts: f64) -> Entry {
    // The current of the load comes from the supply for 40 % of the time, and turns around by itself for the rest.
    let (whole, on, falls) = (5e-6, 2e-6, 12e-6 / 10.0);
    let most = volts / 10.0;
    let [left, stays]: [f64; 2] = [on, whole - on].map(|t: f64| (-t / falls).exp());
    let top = most * (1.0 - left) / (1.0 - left * stays);
    let at = move |t: f64| match t * whole {
        t if t < on => most + (top * stays - most) * (-t / falls).exp(),
        _ => 0.0,
    };
    let mut sender = Sender::new(1, Some(200e3), 0.0, any(at), volts, 0.4);
    sender.stray = 14.4e-12;
    let capacitor = series(0.012, 3e-9, 0.55e-6);
    entry(series(0.001, 5e-9, 0.0), &[capacitor, capacitor], sender)
}

/// Johannesson and Fransson, "EMI measurements and modeling of a DC-DC Buck converter", Chalmers 2008, figures 6.8
/// and F.1. From 60 to 12 V with a filter, and a slow diode.
fn buck() -> Entry {
    let flow = Flow::Steps { amps: 4.5, more: 48.0 * 0.9e-6 / 57e-6, duty: 0.9 / 4.87 };
    let sender = Sender::new(1, Some(205.3e3), 0.0, flow, 60.0, 0.9 / 4.87);
    let links = [series(0.001, 5e-9, 0.7e-6), series(0.61, 15e-9, 5e-6), series(10.0, 10e-9, 33e-6)];
    entry(series(0.01, 40e-6, 0.0), &links, sender)
}

/// Yoppy and others, "Estimating the Differential Mode Noise of Basic DC-DC Converters", BRIN 2023, figures 4, 10 and
/// 11. A converter from 7.4 up to 12 V and one from 8 down to 5 V, each with three capacitors at its input. A separator
/// took what goes the same way in both wires out, and gave the difference of both.
fn with_capacitor(is_up: bool, capacitor: Link) -> Entry {
    let sender = if is_up {
        let duty = 1.0 - 7.4 / 12.5;
        let flow = Flow::Ramps { more: 7.4 * duty / (200e3 * 33e-6), duty };
        Sender::new(1, Some(200e3), 0.0, flow, 12.0, duty)
    } else {
        let duty = 5.5 / 8.5;
        let flow = Flow::Steps { amps: 5.0 / 4.7, more: 3.0 * duty / (184e3 * 47e-6), duty };
        Sender { edge: 110e-9, ..Sender::new(1, Some(184e3), 0.0, flow, 8.0, duty) }
    };
    entry(series(0.001, 1e-9, 0.0), &[capacitor], sender)
}

#[test]
fn as_measured() {
    let short = Setup { cable: [0.2e-6, 0.2e-6], ..Setup::CAR };
    let ten = [(0.2, 98.5), (0.4, 86.0), (0.6, 80.0), (1.0, 74.0), (1.4, 70.5), (3.0, 63.5), (6.0, 67.0), (12.0, 68.0), (20.0, 64.0), (30.0, 60.0)];
    let sixty = [(0.2, 114.5), (0.4, 102.0), (0.6, 96.0), (1.0, 88.0), (1.4, 85.0), (3.0, 82.5), (6.0, 82.5), (12.0, 82.5), (20.0, 80.0), (30.0, 73.0)];
    let long = Setup { cable: [3.3e-6, 1.65e-6], ..Setup::CAR };
    let filtered = [(0.206, 85.3), (0.412, 78.5), (0.62, 74.3), (0.825, 71.7), (1.03, 75.2), (1.235, 75.2), (1.44, 74.5), (1.65, 72.1)];
    let near = Setup { cable: [0.1e-6, 0.1e-6], ..Setup::CAR };
    // Into 50 ohms, and both wires together: 107 dB less 6.
    let of = |own: &[(f64, f64)]| -> Vec<(f64, f64)> { own.iter().map(|o| (o.0, o.1 + 101.0)).collect() };
    let can = |more: f64| series(0.46, 2e-9 + more, 100e-6);
    let solid = |more: f64| series(0.034, 1e-9 + more, 47e-6);
    let larger = |more: f64| series(0.021, 0.9e-9 + more, 100e-6);
    let up = [
        of(&[(0.2, -12.0), (0.4, -29.0), (0.6, -35.0), (0.8, -37.0), (1.0, -47.0), (1.2, -43.0), (2.0, -48.5), (3.0, -51.0), (5.0, -60.0), (10.0, -67.0)]),
        of(&[(0.2, -25.0), (0.4, -50.0), (0.6, -60.0), (2.0, -65.0), (3.4, -63.0), (5.0, -66.0)]),
        of(&[(0.2, -41.0), (0.4, -56.0), (0.6, -57.0), (1.0, -65.0), (3.0, -59.0), (5.0, -63.0), (10.0, -66.0)]),
    ];
    let down = [
        of(&[(0.184, -3.0), (0.368, -8.0), (0.552, -22.0), (0.736, -17.0), (0.92, -16.5), (1.1, -25.0), (1.5, -22.0), (2.0, -28.0), (3.5, -38.0)]),
        of(&[(0.184, -16.0), (0.368, -27.0), (0.552, -50.0), (0.736, -43.0), (0.92, -43.0), (1.5, -41.5), (2.4, -41.0), (4.0, -43.0)]),
        of(&[(0.184, -32.0), (0.368, -38.0), (0.552, -50.0), (0.736, -38.0), (0.92, -34.0), (1.5, -34.0), (2.0, -36.0), (3.2, -37.0), (5.0, -38.0), (7.0, -40.0), (15.0, -43.0), (30.0, -57.0)]),
    ];
    let mut all = vec![
        errors("Half bridge, 10 V", &half_bridge(10.0), &short, &ten),
        errors("Half bridge, 60 V", &half_bridge(60.0), &short, &sixty),
        errors("Buck with a filter, 60 V", &buck(), &long, &filtered),
    ];
    // The impedances of these capacitors were measured alone. On a board the way through such cans is a loop of some
    // nanohenries more, so they are looked at with and without it.
    for more in [0.0, 6e-9] {
        println!("--- the loop through the capacitor {:.0} nH larger", more * 1e9);
        all.extend([
            errors("Up from 7.4 to 12 V, can", &with_capacitor(true, can(more)), &near, &up[0]),
            errors("Up from 7.4 to 12 V, solid", &with_capacitor(true, solid(more)), &near, &up[1]),
            errors("Up from 7.4 to 12 V, larger", &with_capacitor(true, larger(more)), &near, &up[2]),
            errors("Down from 8 to 5 V, can", &with_capacitor(false, can(more)), &near, &down[0]),
            errors("Down from 8 to 5 V, solid", &with_capacitor(false, solid(more)), &near, &down[1]),
            errors("Down from 8 to 5 V, larger", &with_capacitor(false, larger(more)), &near, &down[2]),
        ]);
    }
    // What the note tells of them, so that nobody makes it worse without seeing it.
    let told = [2.8, 2.6, 8.5, 2.9, 8.5, 10.9, 5.0, 5.3, 9.0, 2.5, 4.9, 5.4, 5.1, 8.0, 3.1];
    for (i, (own, told)) in all.iter().zip(told).enumerate() {
        assert!((own[1] - told).abs() < 0.3, "{i}: {} instead of {told} dB", own[1]);
    }
}
