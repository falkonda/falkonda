//! Circuits with one part that isn't as drawn: the part is found, and what it has.

use ecad_measured::beside::Compared;
use ecad_simulate::cause::{Cause, causes, explained, of_record};
use ecad_measured::line_up::Simulated;
use ecad_measured::why::Around;
use ecad_measured::{Channel, Curve, Measured, Times, Unit};
use ecad_simulate::{Circuit, Sources, Study};
use std::path::Path;

/// A line that is pulled up and switched to ground, and a filter behind an amplifier.
const LINE: &str = "a bus
Vcc vcc 0 3.3
R1 vcc sda 4.7k
C1 sda 0 100p
Bpull sda 0 I = V(gate) > 1 ? V(sda)/25 : 0
Vgate gate 0 PULSE(0 3.3 5u 10n 10n 4u 13u)
Rg gate 0 100k
";

const FILTER: &str = "a filter
V1 in 0 PULSE(0 5 20u 1u 1u 200u 500u)
R1 in a 1k
C1 a 0 10n
E1 b 0 a 0 1
R2 b out 2.2k
L1 out c 10m
C2 c 0 4.7n
R3 c 0 10k
";

fn simulated(text: &str, command: &str, nets: &[&str]) -> Vec<Simulated> {
    let circuit = Circuit::of_netlist(text);
    let sources = Sources::beside(Path::new(""));
    let study = Study::new(&circuit, &sources, Some(command)).unwrap();
    let names: Vec<String> = nets.iter().map(|n| format!("V({n})")).collect();
    let record = study.run(command, &names, &mut |_| true).unwrap();
    names.iter().map(|n| Simulated { name: n.clone(), curve: of_record(&record.axis, &record.curve(n).unwrap().samples).unwrap() }).collect()
}

fn found(drawn: &str, real: &str, command: &str, nets: &[&str], probed: &[usize], gain: f64) -> (Compared, Vec<Cause>) {
    let signals = simulated(drawn, command, nets);
    let truth = simulated(real, command, nets);
    let (from, to) = truth[0].curve.span();
    let step = (to - from) / 20_000.0;
    let mut seed = 1u64;
    let mut noise = || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 40) as f64 / (1u64 << 24) as f64 - 0.5) * 0.06
    };
    let seen = |i: &usize| {
        let values = (0..18_000).map(|k| (gain * (truth[*i].curve.at(from + 1000.0 * step + step * f64::from(k)) + noise())) as f32).collect();
        Channel { name: format!("CH{}", i + 1), unit: Unit::Volts, curve: Curve { times: Times::Even { start: -3e-6, step }, values, holds: false } }
    };
    let measured = Measured { channels: probed.iter().map(seen).collect(), ..Measured::default() };
    let compared = Compared::of(&measured, &signals, &[], &|_| Around::default()).unwrap();
    let circuit = Circuit::of_netlist(drawn);
    let all = causes(&circuit, &Sources::beside(Path::new("")), command, &measured, &signals, &compared.fit, &|_| true).unwrap();
    (compared, all)
}

#[test]
fn more_capacitance_on_a_bus_is_told_in_picofarads() {
    let real = LINE.replace("100p", "320p");
    let (compared, all) = found(LINE, &real, ".tran 20n 60u 0 20n", &["gate", "sda"], &[1], 1.0);
    // The part at the net and more at the net itself are the same for everybody who measures there.
    assert!(all.iter().any(|c| c.part.is_none() && c.text.ends_with("pF more than thought at sda")), "{all:?}");
    let more: f64 = all.iter().find(|c| c.part.is_none()).unwrap().text.english().split(' ').next().unwrap().parse().unwrap();
    assert!((more - 220.0).abs() < 7.0, "{all:?}");
    assert!(all.iter().any(|c| c.part.as_ref().is_some_and(|p| p.0 == "C1" && (p.1 / 320e-12 - 1.0).abs() < 0.02)), "{all:?}");
    assert!(compared.rows[0].reasons.iter().any(|r| r.text.starts_with("It rises slower")));
}

#[test]
fn the_wrong_part_of_a_filter_is_found() {
    let real = FILTER.replace("L1 out c 10m", "L1 out c 22m");
    let (_, all) = found(FILTER, &real, ".tran 200n 1m 0 200n", &["in", "a", "c"], &[0, 2], 0.1);
    assert_eq!(all[0].part.as_ref().unwrap().0, "L1", "{all:?}");
    assert!((all[0].part.as_ref().unwrap().1 / 22e-3 - 1.0).abs() < 0.02, "{all:?}");
    assert_eq!(all.len(), 1, "{all:?}");
}

#[test]
fn nothing_is_blamed_when_all_is_as_drawn() {
    let (compared, all) = found(FILTER, FILTER, ".tran 200n 1m 0 200n", &["in", "a", "c"], &[1], 1.0);
    assert!(all.is_empty(), "{all:?}");
    assert!(compared.rows[0].reasons.is_empty(), "{:?}", compared.rows[0].reasons);
}

/// With another capacitor the signal behind the first resistor looks like the one behind the second.
#[test]
fn a_channel_is_tried_at_the_next_net_too() {
    const LADDER: &str = "a ladder\nV1 in 0 PULSE(0 5 100u 10n 10n 500u 1m)\nR1 in out 10k\nR2 out 0 20k\nC1 out 0 10n\nR3 out far 4.7k\nC2 far 0 2.2n\n";
    let command = ".tran 1u 4m";
    let nets = ["in", "out", "far"];
    let signals = simulated(LADDER, command, &nets);
    let truth = simulated(&LADDER.replace("C1 out 0 10n", "C1 out 0 14.7n"), command, &nets);
    let seen = |i: usize| {
        let values = (0..20_000).map(|k| truth[i].curve.at(2e-7 * f64::from(k)) as f32).collect();
        Channel { name: format!("CH{}", i + 1), unit: Unit::Volts, curve: Curve { times: Times::Even { start: -1.234e-3, step: 2e-7 }, values, holds: false } }
    };
    let measured = Measured { channels: vec![seen(1), seen(0)], ..Measured::default() };
    let circuit = Circuit::of_netlist(LADDER);
    let sources = Sources::beside(Path::new(""));
    let (compared, all) = explained(&circuit, &sources, command, &measured, &signals, &[], &|_| Around::default(), &|_| true).unwrap();
    assert_eq!(compared.fit.pairs.iter().find(|p| p.channel == 0).unwrap().signal, 1, "{all:?}");
    let c1 = all.iter().find(|c| c.part.as_ref().is_some_and(|p| p.0 == "C1")).unwrap_or_else(|| panic!("{all:?}"));
    assert!((c1.part.as_ref().unwrap().1 / 14.7e-9 - 1.0).abs() < 0.01 && c1.leaves < 0.1, "{all:?}");
}
