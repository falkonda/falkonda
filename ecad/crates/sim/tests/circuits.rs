//! Circuits whose behaviour is known from formulas.

use ecad_sim::{Error, Failure, Probe, Results, Simulation};
use ecad_spice::{Dialect, Netlist};
use std::f64::consts::TAU;

/// Runs the one analysis that a netlist asks for and records voltages and, for names with a `#`,
/// currents into elements.
fn run(text: &str, probes: &[&str]) -> Result<Results, Error> {
    let netlist = Netlist::parse(text, Dialect::LTSPICE_PSPICE)?;
    let simulation = Simulation::new(&netlist)?;
    let probes: Vec<Probe> = probes
        .iter()
        .map(|name| match name.strip_prefix('#') {
            Some(element) => simulation.current(element),
            None => simulation.voltage(name),
        })
        .map(|probe| probe.expect("the circuit has this"))
        .collect();
    simulation.run(&netlist.analyses()?[0], &probes, &mut |_| true)
}

fn near(a: f64, b: f64, allowed: f64) {
    assert!((a - b).abs() <= allowed, "{a} is not {b}");
}

/// The value at a moment between the points.
fn at(results: &Results, probe: usize, time: f64) -> f64 {
    let (axis, values) = (&results.axis, results.real(probe));
    let next = axis.partition_point(|&x| x < time).clamp(1, axis.len() - 1);
    let part = (time - axis[next - 1]) / (axis[next] - axis[next - 1]);
    values[next - 1] + part * (values[next] - values[next - 1])
}

#[test]
fn a_capacitor_charges() {
    let text = "charge\nV1 in 0 PULSE(0 5 0 1n 1n 1 2)\nR1 in out 1k\nC1 out 0 1u\n.tran 10u 5m";
    let results = run(text, &["out", "#c1"]).unwrap();
    for step in 1..50 {
        let time = 1e-4 * step as f64;
        let expected = 5.0 * (1.0 - (-time / 1e-3).exp());
        near(at(&results, 0, time), expected, 5e-3);
        near(at(&results, 1, time), (5.0 - expected) / 1e3, 5e-6);
    }
}

#[test]
fn a_resonance_keeps_its_frequency_and_energy() {
    let text = "swing\nC1 a 0 1u ic=1\nL1 a 0 1m\n.tran 1u 2m 0 1u uic";
    let results = run(text, &["a"]).unwrap();
    let omega = 1.0 / (1e-3f64 * 1e-6).sqrt();
    for step in 1..200 {
        let time = 1e-5 * step as f64;
        near(at(&results, 0, time), (omega * time).cos(), 0.01);
    }
}

#[test]
fn a_filter_has_its_corner() {
    let text = "filter\nV1 in 0 AC 1\nR1 in out 1k\nC1 out 0 1u\n.ac dec 10 1 100k";
    let results = run(text, &["out"]).unwrap();
    assert_eq!(results.axis.len(), 51);
    for (frequency, value) in results.axis.iter().zip(results.complex(0)) {
        let part = TAU * frequency * 1e-3;
        let size = 1.0 / (1.0 + part * part);
        near(value.re, size, 1e-12);
        near(value.im, -part * size, 1e-12);
    }
}

#[test]
fn a_diode_follows_its_law() {
    let text = "law\nI1 0 a 1m\nD1 a 0 d\n.model d d(is=1e-14 n=1.5 rs=2)\n.dc I1 1u 10m 1m";
    let results = run(text, &["a"]).unwrap();
    let vt = 1.38064852e-23 / 1.6021766208e-19 * 300.15;
    for (current, voltage) in results.axis.iter().zip(results.real(0)) {
        near(*voltage, 1.5 * vt * (current / 1e-14 + 1.0).ln() + 2.0 * current, 1e-4);
    }
}

#[test]
fn transistors_amplify() {
    // Each stage multiplies the current: 10 µA into the base of one, 1 V above the threshold of
    // the other.
    let text =
        "gain\nV1 v 0 10\nI1 0 b 10u\nQ1 v b e q\nVe e 0 0\nVg g 0 3\nM1 v g s 0 m l=1u w=10u
Vs s 0 0\n.model q npn(bf=200 is=1e-15)\n.model m nmos(vto=2 kp=100u)\n.op";
    let results = run(text, &["#ve", "#vs"]).unwrap();
    near(results.real(0)[0], 201.0 * 10e-6, 1e-7);
    near(results.real(1)[0], 0.5 * 100e-6 * 10.0, 1e-9);
}

#[test]
fn a_line_delays_and_reflects() {
    let text = "line\nV1 in 0 PULSE(0 2 1n 10p 10p 1 2)\nR1 in a 50\nT1 a 0 b 0 z0=50 td=5n
R2 b 0 1meg\n.tran 10p 20n";
    let results = run(text, &["a", "b"]).unwrap();
    // Half of the step goes in, doubles at the open end, and comes back.
    near(at(&results, 0, 5e-9), 1.0, 1e-3);
    near(at(&results, 1, 5.5e-9), 0.0, 1e-3);
    near(at(&results, 1, 7e-9), 2.0, 1e-3);
    near(at(&results, 0, 10.5e-9), 1.0, 1e-3);
    near(at(&results, 0, 12e-9), 2.0, 1e-3);
}

#[test]
fn a_converter_lowers_the_voltage() {
    let text = "buck\nV1 v 0 12\nVg g x PULSE(0 10 0 20n 20n 4u 10u)
M1 v g x n\nD1 0 x d\nL1 x out 47u ic=0.5\nC1 out 0 22u ic=4.5\nR1 out 0 10
.model n vdmos(vto=3 kp=50 rd=5m rs=5m cgdmax=1n cgdmin=50p cgs=1n cjo=300p is=1p)
.model d d(is=1u n=1.05 rs=10m cjo=200p)\n.tran 100n 1m uic";
    let results = run(text, &["out"]).unwrap();
    // 4 of 10 µs of 12 V, with the diode's drop in between.
    let last: Vec<f64> = (900..1000).map(|step| at(&results, 0, 1e-6 * step as f64)).collect();
    near(last.iter().sum::<f64>() / 100.0, 4.6, 0.15);
}

#[test]
fn parts_expand_with_parameters() {
    let text = "nested\n.param r=2k\nV1 in 0 {r/1k}\n.subckt half a b params: x=1\nR1 a b {x*r}
R2 b 0 {x*r}\n.ends\nX1 in m half x=2\nX2 in n half\nB1 o 0 V=V(m)*V(n)+limit(5,0,1)\n.op";
    let results = run(text, &["m", "n", "o"]).unwrap();
    near(results.real(0)[0], 1.0, 1e-9);
    near(results.real(1)[0], 1.0, 1e-9);
    near(results.real(2)[0], 2.0, 1e-9);
}

#[test]
fn power_comes_out_of_sources() {
    let netlist = Netlist::parse("power\nV1 a 0 10\nR1 a 0 20\n.op", Dialect::NGSPICE).unwrap();
    let simulation = Simulation::new(&netlist).unwrap();
    let analysis = &netlist.analyses().unwrap()[0];
    let results =
        simulation.run(analysis, &[Probe::Power(0), Probe::Power(1)], &mut |_| true).unwrap();
    near(results.real(0)[0], -5.0, 1e-9);
    near(results.real(1)[0], 5.0, 1e-9);
}

#[test]
fn says_what_is_wrong() {
    let message = |text| run(text, &[]).unwrap_err().to_string();
    let missing = message("no model\nD1 a 0 nothing\nV1 a 0 1\n.op");
    assert!(missing.contains("nothing") && missing.contains(":2"), "{missing}");
    let loops = message("two sources\nV1 a 0 1\nV2 a 0 2\n.op");
    assert!(loops.contains("v2") || loops.contains("v1"), "{loops}");
}

#[test]
fn can_be_stopped() {
    let text = "long\nV1 a 0 SIN(0 1 1k)\nR1 a 0 1k\n.tran 1u 1";
    let netlist = Netlist::parse(text, Dialect::NGSPICE).unwrap();
    let simulation = Simulation::new(&netlist).unwrap();
    let analysis = &netlist.analyses().unwrap()[0];
    let found = simulation.run(analysis, &[], &mut |part| part < 0.01);
    let Err(Error::Partly(Failure::Stopped, results)) = found else { panic!("{found:?}") };
    let last = *results.axis.last().unwrap();
    assert!(last > 0.005 && last < 0.02, "{last}");
}

/// In LTspice the resistance of a real part stands on its line, as `Rser` and others.
#[test]
fn parts_can_be_real() {
    // A drop across the resistance of the source, a divider with that of the coil, and leakage of the capacitor.
    let text = "real\nV1 in 0 10 Rser=1 Cpar=1n\nL1 in out 1m Rser=4 Cpar=1p\nC1 out 0 1u Rser=1m Rpar=5 Lser=1n RLshunt=10\n.tran 1u 1m";
    let results = run(text, &["in", "out", "#v1", "#l1"]).unwrap();
    near(at(&results, 0, 9e-4), 9.0, 1e-3);
    near(at(&results, 1, 9e-4), 5.0, 1e-3);
    near(at(&results, 2, 9e-4), -1.0, 1e-3);
    near(at(&results, 3, 9e-4), 1.0, 1e-3);
    // The same written out.
    let whole = "whole\nV1 in 0 AC 1\nR1 in out 50\nC1 out 0 1u Rser=2 Lser=10n\n.ac dec 10 1k 10meg";
    let parts = "parts\nV1 in 0 AC 1\nR1 in out 50\nR2 out a 2\nL2 a b 10n\nC1 b 0 1u\n.ac dec 10 1k 10meg";
    let [whole, parts] = [whole, parts].map(|text| run(text, &["out"]).unwrap());
    for (a, b) in whole.complex(0).iter().zip(parts.complex(0)) {
        near(a.re, b.re, 1e-9);
        near(a.im, b.im, 1e-9);
    }
}

/// As a part of its own, copper does the same as the resistors and coils it is made of: a stem and two
/// branches.
#[test]
fn copper_is_its_resistors_and_coils() {
    let load = "R1 a 0 3\nC1 a 0 100n\nR2 b 0 5\nI2 b 0 PULSE(0 1 1u 20n 20n 2u 10u)\n";
    let star = "RS in s1 20m\nLS s1 s 8n\nRA s a1 5m\nLA a1 a 3n\nRB s b1 10m\nLB b1 b 6n\n";
    let copper = "Yin in a b ohms: 25e-3 20e-3 30e-3 henries: 11e-9 8e-9 14e-9\n";
    let ask = |parts: &str, source: &str, view: &str| {
        run(&format!("copper\nV1 in 0 {source}\n{parts}{load}{view}\n"), &["a", "b", "#v1"]).unwrap()
    };
    let [is, wanted] = [copper, star].map(|c| ask(c, "3", ".tran 5n 5u 0 5n"));
    for probe in 0..3 {
        for step in 0..500 {
            let time = 1e-8 * step as f64;
            near(at(&is, probe, time), at(&wanted, probe, time), 2e-3);
        }
    }
    let [is, wanted] = [copper, star].map(|c| ask(c, "3 AC 1", ".ac dec 5 1k 100meg"));
    for probe in 0..3 {
        for (a, b) in is.complex(probe).iter().zip(wanted.complex(probe)) {
            assert!((a.re - b.re).hypot(a.im - b.im) < 1e-9 * b.re.hypot(b.im).max(1e-3), "{a:?} is not {b:?}");
        }
    }
}
