//! What chip makers write in their models for PSpice and LTspice.

use ecad_sim::{Error, Probe, Results, Simulation};
use ecad_spice::{Dialect, Netlist};
use std::f64::consts::TAU;

/// Runs the one analysis of a netlist and records voltages.
fn run(text: &str, nodes: &[&str]) -> Results {
    try_run(text, nodes).unwrap_or_else(|error| panic!("{error}"))
}

fn try_run(text: &str, nodes: &[&str]) -> Result<Results, Error> {
    let netlist = Netlist::parse(&format!("test\n{text}"), Dialect::LTSPICE_PSPICE)?;
    let simulation = Simulation::new(&netlist)?;
    let probes: Vec<Probe> =
        nodes.iter().map(|name| simulation.voltage(name).expect("the circuit has this")).collect();
    simulation.run(&netlist.analyses()?[0], &probes, &mut |_| true)
}

fn near(a: f64, b: f64, allowed: f64) {
    assert!((a - b).abs() <= allowed, "{a} is not {b}");
}

fn at(results: &Results, probe: usize, time: f64) -> f64 {
    let (axis, values) = (&results.axis, results.real(probe));
    let next = axis.partition_point(|&x| x < time).clamp(1, axis.len() - 1);
    let part = (time - axis[next - 1]) / (axis[next] - axis[next - 1]);
    values[next - 1] + part * (values[next] - values[next - 1])
}

/// Asserts that two voltages are the same at all times.
fn alike(results: &Results, a: usize, b: usize, allowed: f64) {
    for ((time, x), y) in results.axis.iter().zip(results.real(a)).zip(results.real(b)) {
        assert!((x - y).abs() <= allowed, "{x} is not {y} at {time}");
    }
}

/// A filter from parts and the same as a transfer function, written in three ways.
const FILTERS: &str = "R1 in a 10
L1 a out 1m
C1 out 0 1u
E1 e 0 LAPLACE {V(in)} = {1/(1+{10*1u}*s+1n*s*s)}
E2 l 0 in 0 laplace=1/(1+10u*s+1n*s**2)
B1 b 0 V=2*V(in) laplace=0.5/(1+10u*s+1n*s^2)
Re e 0 1k
Rl l 0 1k
Rb b 0 1k
";

#[test]
fn transfer_functions_over_time() {
    let text = format!("V1 in 0 PULSE(0 1 10u 1u 1u 300u 1)\n{FILTERS}.tran 1u 800u 0 1u");
    let results = run(&text, &["out", "e", "l", "b"]);
    for other in 1..4 {
        alike(&results, 0, other, 2e-3);
    }
    assert!(results.real(0).iter().any(|&v| v > 1.5));
}

#[test]
fn transfer_functions_for_small_signals() {
    let text = format!("V1 in 0 AC 1\n{FILTERS}.ac dec 10 10 1meg");
    let results = run(&text, &["out", "e", "l", "b"]);
    for other in 1..4 {
        for (a, b) in results.complex(0).iter().zip(results.complex(other)) {
            near(a.re, b.re, 1e-9);
            near(a.im, b.im, 1e-9);
        }
    }
}

#[test]
fn transfer_functions_with_a_delay_or_no_end() {
    // An amplifier with an integrator inside, and a delay.
    let text = "V1 in 0 PULSE(0 1 1u 1n 1n 1 2)
E1 out 0 LAPLACE {V(in)-V(out)} = {1e6/s}
E2 late 0 LAPLACE {V(in)} = {exp(-2u*s)}
R1 out 0 1k
R2 late 0 1k
.tran 10n 10u";
    let results = run(text, &["out", "late"]);
    near(at(&results, 0, 0.9e-6), 0.0, 1e-6);
    near(at(&results, 0, 2e-6), 1.0 - (-1f64).exp(), 2e-3);
    near(at(&results, 1, 2.9e-6), 0.0, 1e-6);
    near(at(&results, 1, 3.1e-6), 1.0, 1e-6);
}

#[test]
fn what_no_transfer_function_can_be_is_said() {
    let text = "V1 in 0 1\nE1 out 0 LAPLACE {V(in)} = {1/sqrt(s)}\nR1 out 0 1k\n.op";
    let error = try_run(text, &["out"]).unwrap_err().to_string();
    assert!(error.contains("`sqrt` of `s`"), "{error}");
}

#[test]
fn expressions_remember() {
    let text = "V1 in 0 SIN(0 1 1k)
.func area(x) {idt(x*1k)}
B1 sum 0 V=area(V(in))
B2 from 0 V=sdt(1k, 2, V(in)<-0.9)
B3 late 0 V=delay(V(in), 100u)
B4 one 0 V=buf(V(in))+2*inv(V(in))
B5 noise 0 V=white(1e5*time)
R1 sum 0 1k
R2 from 0 1k
R3 late 0 1k
R4 one 0 1k
R5 noise 0 1k
.tran 1u 2m 0 1u";
    let results = run(text, &["sum", "from", "late", "one", "noise"]);
    for step in 1..200 {
        let time = 1e-5 * step as f64;
        near(at(&results, 0, time), (1.0 - (TAU * 1e3 * time).cos()) / TAU, 1e-3);
        if time > 1e-4 {
            near(at(&results, 2, time), (TAU * 1e3 * (time - 1e-4)).sin(), 1e-3);
        }
    }
    near(at(&results, 1, 0.5e-3), 2.5, 1e-3);
    near(at(&results, 1, 0.75e-3), 2.0, 1e-3);
    near(at(&results, 3, 0.25e-3), 1.0, 1e-6);
    near(at(&results, 3, 0.75e-3), 2.0, 1e-6);
    assert!(results.real(4).iter().all(|v| v.abs() <= 0.5));
    assert!(results.real(4).iter().any(|&v| v > 0.2) && results.real(4).iter().any(|&v| v < -0.2));
}

#[test]
fn losses_of_ltspice_count() {
    let sources = "V1 in 0 PULSE(0 1 1u 10n 10n 20u 50u) Rser=2\nV2 up 0 PULSE(0 1 1u 10n 10n 20u 50u)
Rv up in2 2\n";
    let short = "C1 in 0 1u Rser=0.5 Lser=100n Rpar=1k
L1 in x 10u Rser=0.3 Rpar=2k Cpar=1n
R1 x 0 1\n";
    let long = "Cc in2 m 1u
Rp in2 m 1k
Rc m n 0.5
Lc n 0 100n
Ll in2 y 10u
Rl y z 0.3
Rq in2 z 2k
Cq in2 z 1n
R2 z 0 1\n";
    let results = run(&format!("{sources}{short}{long}.tran 100n 100u 0 100n"), &["in", "in2", "x", "z"]);
    alike(&results, 0, 1, 1e-3);
    alike(&results, 2, 3, 1e-3);
}

#[test]
fn coils_and_capacitors_that_change() {
    // As long as nothing saturates they are 1 mH and 1 µF; beyond that the coil lets more through.
    let text = "I1 0 a PULSE(0 0.1 0 1m 1m 1 2)
L1 a 0 Flux=2m*tanh(0.5*x)
R1 a 0 1meg
V2 b 0 PULSE(0 1 0 1m 1m 1 2)
C1 b s Q=1u*x+1u*x*x
R2 s 0 1
.tran 1u 0.9m";
    let results = run(text, &["a", "s"]);
    near(at(&results, 0, 0.5e-3), 0.1, 1e-3);
    near(at(&results, 1, 0.5e-3), 2e-3, 2e-5);
    let error = try_run("L1 a 0 Hc=16 Bs=0.44 Br=0.1 A=1u Lm=0.01 Lg=0 N=10\nI1 0 a 1\n.op", &[]);
    assert!(error.unwrap_err().to_string().contains("magnetic core"));
}

#[test]
fn switches_of_both_programs() {
    // PSpice slides from one resistance to the other, LTspice jumps with a loop, or limits.
    let text = "V1 c 0 PWL(0 0 1m 5)
V2 v 0 10
S1 v a c 0 p
R1 a 0 1k
S2 v b c 0 l
R2 b 0 1k
D1 v d ideal
R3 d 0 1k
D2 v e limits
R4 e 0 1
.model p vswitch(Ron=1 Roff=1meg Von=3 Voff=2)
.model l sw(Ron=1 Roff=1meg Vt=2.5 Vh=0.5)
.model ideal d(Ron=1 Roff=1g Vfwd=0.5)
.model limits d(Ron=1m Roff=1g Vfwd=0 Ilimit=2)
.tran 1u 1m";
    let results = run(text, &["a", "b", "d", "e"]);
    near(at(&results, 0, 0.39e-3), 0.01, 1e-3);
    near(at(&results, 0, 0.5e-3), 5.0, 0.2);
    near(at(&results, 0, 0.62e-3), 9.99, 1e-2);
    near(at(&results, 1, 0.58e-3), 0.01, 1e-3);
    near(at(&results, 1, 0.62e-3), 9.99, 1e-2);
    near(at(&results, 2, 0.5e-3), 9.4905, 1e-3);
    near(at(&results, 3, 0.5e-3), 2.0, 0.02);
}

#[test]
fn digital_parts_count() {
    let text = "V1 vcc 0 5
V2 clk 0 PULSE(0 5 1u 10n 10n 0.5u 1u)
U1 dff(1) $G_DPWR $G_DGND $D_HI $D_HI clk nb q nq times IO_STD
U2 inv $G_DPWR $G_DGND q nb gate IO_STD
R1 q 0 10k
.model times ueff(tpclkqlhty=20n tpclkqhlty=30n)
.model gate ugate(tplhty=5n tphlty=5n)
.tran 10n 6u";
    let results = run(text, &["q"]);
    // Half as many edges as the clock has rising ones.
    let high: Vec<bool> =
        (0..5).map(|cycle| at(&results, 0, 1.3e-6 + 1e-6 * cycle as f64) > 2.0).collect();
    assert!(high.windows(2).all(|pair| pair[0] != pair[1]), "{high:?}");
}

#[test]
fn logic_of_ltspice() {
    let text = "V1 a 0 PULSE(0 1 1u 1n 1n 1u 2u)
V2 b 0 PULSE(0 1 0.5u 1n 1n 2u 4u)
A1 a b 0 0 0 0 x 0 AND Vhigh=3 Vlow=0.5 Ref=0.5 Td=10n
A2 a 0 0 0 0 n 0 0 BUF
R1 x 0 1k
R2 n 0 1k
.tran 10n 4u";
    let results = run(text, &["x", "n"]);
    near(at(&results, 0, 0.8e-6), 0.5, 0.01);
    near(at(&results, 0, 1.5e-6), 3.0, 0.01);
    near(at(&results, 0, 3.5e-6), 0.5, 0.01);
    near(at(&results, 1, 0.8e-6), 1.0, 0.01);
    near(at(&results, 1, 1.5e-6), 0.0, 0.01);
}

#[test]
fn modern_transistors() {
    // The value is that of ngspice 42.
    let text = "V1 d 0 1.8\nV2 g 0 1.2\nM1 d g s 0 n w=4u l=0.5u ad=4p as=4p pd=6u ps=6u\nR1 s 0 1k
.model n nmos level=7 tox=9n rdsw=600 ngate=5e19\n.op";
    let results = run(text, &["s"]);
    near(results.real(0)[0], 4.270558e-3, 1e-8);
}

#[test]
fn a_core_saturates() {
    // 20 turns: the voltage falls together once the core is full, and the loop costs energy.
    let text = "I1 0 a SIN(0 0.5 10k)
R1 a 0 10k
L1 a 0 20
L2 b 0 10
R2 b 0 1meg
K1 L1 L2 1 c
.model c core(Ms=420E3 A=26 K=18 C=1.05 Area=.371 Path=7.32)
.tran 100n 200u 0 100n";
    let results = run(text, &["a", "b"]);
    // Calculated with ngspice from the same equations written as sources.
    for (time, voltage) in [(1.0873e-5, 8.790), (4.0873e-5, -4.380), (1.12874e-4, 7.400)] {
        near(at(&results, 0, time), voltage, 0.02);
        near(at(&results, 1, time), 0.5 * voltage, 0.01);
    }
}
