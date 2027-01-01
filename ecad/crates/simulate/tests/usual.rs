//! Whether the usual models of supplies work in circuits as their data sheets show them.

use ecad_library::{Libraries, Places};
use ecad_schematic::read_lib_symbol;
use ecad_sim::{Probe, Results, Simulation};
use ecad_spice::{Dialect, Netlist};

/// The usual model of a symbol of KiCad's libraries, called as `X1` with the nodes of its pins by number.
fn part(id: &str, pins: &[(&str, &str)]) -> String {
    let libraries = Libraries::with(&Places { built_in: true, ..Places::default() });
    let symbol = libraries.symbol(id).unwrap_or_else(|_| panic!("{id} is in the library"));
    let (lib, _) = read_lib_symbol(&symbol.doc).unwrap();
    let own = ecad_simulate::usual(id, &lib).unwrap_or_else(|| panic!("{id} has a model"));
    let text = own.subcircuit.unwrap();
    let head = text.lines().next().unwrap().to_owned();
    let mut words = head.split_whitespace().skip(1);
    let name = words.next().unwrap();
    let nodes = own.pins.split(' ').map(|p| p.split_once('=').unwrap());
    let nodes: Vec<(&str, &str)> = nodes.collect();
    let call: Vec<String> = words
        .map(|node| {
            let number = nodes.iter().find(|n| n.1 == node).unwrap().0;
            pins.iter().find(|p| p.0 == number).map_or(format!("open{number}"), |p| p.1.to_owned())
        })
        .collect();
    format!("{text}X1 {} {name}\n", call.join(" "))
}

fn run(text: &str, nodes: &[&str]) -> Results {
    let netlist = Netlist::parse(&format!("test\n{text}"), Dialect::LTSPICE_PSPICE).unwrap();
    let simulation = Simulation::new(&netlist).unwrap();
    let probes: Vec<Probe> = nodes
        .iter()
        .map(|n| match n.strip_prefix("i:") {
            Some(source) => simulation.current(source).unwrap(),
            None => simulation.voltage(n).unwrap(),
        })
        .collect();
    simulation.run(&netlist.analyses().unwrap()[0], &probes, &mut |_| true).unwrap()
}

/// The mean and the swing of a value between two times.
fn mean(results: &Results, probe: usize, from: f64, to: f64) -> (f64, f64) {
    let (axis, values) = (&results.axis, results.real(probe));
    let (mut sum, mut time) = (0.0, 0.0);
    let (mut low, mut high) = (f64::MAX, f64::MIN);
    for k in 1..axis.len() {
        if axis[k] > from && axis[k] <= to {
            sum += 0.5 * (values[k] + values[k - 1]) * (axis[k] - axis[k - 1]);
            time += axis[k] - axis[k - 1];
            low = low.min(values[k]);
            high = high.max(values[k]);
        }
    }
    (sum / time, high - low)
}

fn near(a: f64, b: f64, allowed: f64, what: &str) {
    assert!((a - b).abs() <= allowed, "{what}: {a} is not {b}");
}

#[test]
fn a_step_down_converter() {
    // Three amperes out of 12 V, as the data sheet of an AP62301 has it.
    let pins = [("1", "0"), ("2", "sw"), ("3", "in"), ("4", "fb"), ("5", "in"), ("6", "bst")];
    let part = part("Regulator_Switching:AP62301WU", &pins);
    let circuit = format!(
        "{part}Vin in 0 12\nCb bst sw 100n\nL1 sw out 4.7u\nC1 out 0 44u\nR1 out fb 31.6k\nR2 fb 0 10k\n\
         Iload out 0 PULSE(1 3 300u 1u 1u 200u 1)\n"
    );
    let still = rest(&circuit, &["out", "i:vin"]);
    near(still[0], 3.33, 0.03, "at rest");
    near(-still[1], 3.33 / 12.0 / 0.9, 0.01, "what it takes at rest");
    let runs = run(&format!("{circuit}.tran 100n 500u\n"), &["out", "i:vin", "sw"]);
    let (volts, swing) = mean(&runs, 0, 200e-6, 290e-6);
    near(volts, 3.33, 0.02, "with one ampere");
    assert!(swing < 0.02, "{swing}");
    let (volts, _) = mean(&runs, 0, 420e-6, 490e-6);
    near(volts, 3.33, 0.04, "with three amperes");
    let (takes, _) = mean(&runs, 1, 420e-6, 490e-6);
    near(-takes, 3.0 * 3.33 / 12.0 / 0.87, 0.05, "what it takes");
    // It really switches.
    assert!(mean(&runs, 2, 420e-6, 490e-6).1 > 11.0);
    let low = runs.real(0).iter().copied().fold(9.0, f64::min);
    assert!(low > 3.0, "{low}");
}

#[test]
fn a_step_down_converter_comes_up() {
    let part = part("Regulator_Switching:LM2596S-5", &[("1", "in"), ("2", "sw"), ("3", "0"), ("4", "out"), ("5", "0")]);
    let runs = run(
        &format!(
            "{part}Vin in 0 PULSE(0 12 10u 10u)\nD1 0 sw ds\n.model ds d is=1u n=1.05 rs=0.02\nL1 sw out 33u\n\
             C1 out o2 220u\nR1 o2 0 50m\nRl out 0 2.5\n.tran 1u 4m\n"
        ),
        &["out", "i:vin"],
    );
    let (volts, swing) = mean(&runs, 0, 3e-3, 4e-3);
    near(volts, 5.0, 0.03, "its output");
    // 5 V over 33 uH for 3.9 us are 0.59 A, which drop 30 mV at the resistance of the capacitor.
    near(swing, 0.03, 0.005, "its ripple");
    let most = runs.real(0).iter().copied().fold(0.0, f64::max);
    assert!(most < 5.2, "{most}");
}

#[test]
fn a_step_up_converter() {
    let part = part("Regulator_Switching:MT3608", &[("1", "sw"), ("2", "0"), ("3", "fb"), ("4", "in"), ("5", "in")]);
    let runs = run(
        &format!(
            "{part}Vin in 0 5\nL1 in sw 10u\nD1 sw out ds\n.model ds d is=1u n=1.05 rs=0.02\nC1 out 0 22u\n\
             R1 out fb 190k\nR2 fb 0 10k\nRl out 0 24\n.tran 1u 2.5m\n"
        ),
        &["out", "i:vin"],
    );
    near(mean(&runs, 0, 2e-3, 2.5e-3).0, 12.0, 0.05, "its output");
    near(-mean(&runs, 1, 2e-3, 2.5e-3).0, 6.0 / 5.0 / 0.95, 0.06, "what it takes");
}

/// Voltages and currents at rest.
fn rest(text: &str, nodes: &[&str]) -> Vec<f64> {
    let results = run(&format!("{text}.op\n"), nodes);
    (0..nodes.len()).map(|k| results.real(k)[0]).collect()
}

#[test]
fn linear_regulators() {
    let l7805 = part("Regulator_Linear:L7805", &[("1", "in"), ("2", "0"), ("3", "out")]);
    let of = |volts: f64, ohms: f64| rest(&format!("{l7805}V1 in 0 {volts}\nRl out 0 {ohms}\n"), &["out", "i:v1"]);
    near(of(12.0, 10.0)[0], 5.0, 0.01, "7805");
    near(-of(12.0, 10.0)[1], 0.505, 1e-3, "what a 7805 takes");
    near(of(6.0, 10.0)[0], 4.0, 0.01, "7805 with too little");
    near(of(12.0, 1.0)[0], 2.25, 0.01, "7805 at its limit");
    near(of(0.0, 10.0)[0], 0.0, 1e-3, "7805 without a supply");
    let lm7905 = part("Regulator_Linear:LM7905_TO220", &[("1", "0"), ("2", "in"), ("3", "out")]);
    near(rest(&format!("{lm7905}V1 in 0 -12\nRl out 0 10\n"), &["out"])[0], -5.0, 0.01, "7905");
    let lm317 = part("Regulator_Linear:LM317_TO-220", &[("1", "adj"), ("2", "out"), ("3", "in")]);
    let volts = rest(&format!("{lm317}V1 in 0 20\nR1 out adj 240\nR2 adj 0 2k\nRl out 0 100\n"), &["out"])[0];
    near(volts, 1.25 * (1.0 + 2000.0 / 240.0) + 50e-6 * 2000.0, 0.01, "LM317");
    // As a source of current.
    let volts = rest(&format!("{lm317}V1 in 0 20\nR1 out adj 12.5\nRl adj 0 50\n"), &["adj"])[0];
    near(volts, 5.0, 0.01, "LM317 with a set current");
    let lm337 = part("Regulator_Linear:LM337_TO220", &[("1", "adj"), ("2", "in"), ("3", "out")]);
    let volts = rest(&format!("{lm337}V1 in 0 -20\nR1 out adj 120\nR2 adj 0 1k\nRl out 0 100\n"), &["out"])[0];
    near(volts, -(1.25 * (1.0 + 1000.0 / 120.0) + 0.05), 0.01, "LM337");
    let ap2112 = |on: &str| {
        let part = part("Regulator_Linear:AP2112K-3.3", &[("1", "in"), ("2", "0"), ("3", on), ("5", "out")]);
        rest(&format!("{part}V1 in 0 5\nRl out 0 10\n"), &["out"])[0]
    };
    near(ap2112("in"), 3.3, 0.01, "switched on");
    near(ap2112("0"), 0.0, 1e-3, "switched off");
    let tl431 = part("Reference_Voltage:TL431LP", &[("1", "ref"), ("2", "0"), ("3", "k")]);
    let volts = rest(&format!("{tl431}V1 in 0 12\nR0 in k 470\nR1 k ref 10k\nR2 ref 0 10k\n"), &["k"])[0];
    near(volts, 4.99, 0.02, "TL431");
}

#[test]
fn a_module_with_a_ground_of_its_own() {
    let pins = [("1", "0"), ("2", "in"), ("3", "low"), ("4", "high")];
    let module = part("Converter_DCDC_Isolated:MEE1S0505SC", &pins);
    let of = |ohms: f64| {
        let text = format!("{module}V1 in 0 5\nV2 low 0 100\nRl high low {ohms}\n");
        rest(&text, &["high", "i:v1", "i:v2"])
    };
    let [volts, takes, across] = of(25.0)[..] else { panic!() };
    near(volts, 105.0, 0.05, "at its full load");
    near(-takes, 0.265, 0.02, "what it takes");
    assert!(across.abs() < 1e-6, "{across}");
    // Without a load it makes a tenth more, as it isn't regulated.
    near(of(1e4)[0], 105.5, 0.05, "without a load");
}

#[test]
fn several_in_one_package() {
    let bat54s = part("Diode:BAT54S", &[("1", "0"), ("2", "high"), ("3", "pin")]);
    let clamp = |volts: f64| rest(&format!("{bat54s}V1 high 0 3.3\nV2 x 0 {volts}\nR1 x pin 1k\n"), &["pin"])[0];
    near(clamp(9.0), 3.6, 0.1, "held from above");
    near(clamp(-9.0), -0.3, 0.1, "held from below");
    near(clamp(2.0), 2.0, 0.01, "let through");
    let both = part("Transistor_FET:BSD840N", &[("1", "0"), ("2", "in"), ("3", "out"), ("4", "0"), ("5", "mid"), ("6", "mid")]);
    let twice = |volts: f64| rest(&format!("{both}V1 vcc 0 5\nV2 in 0 {volts}\nR1 vcc mid 10k\nR2 vcc out 10k\n"), &["mid", "out"]);
    assert!(twice(5.0)[0] < 0.1 && twice(5.0)[1] > 4.9);
    assert!(twice(0.0)[0] > 4.9 && twice(0.0)[1] < 0.1);
    let bridge = part("Diode_Bridge:DF04M", &[("1", "p"), ("2", "0"), ("3", "a"), ("4", "b")]);
    for volts in [10.0, -10.0] {
        near(rest(&format!("{bridge}V1 a b {volts}\nR1 p 0 1k\n"), &["p"])[0], 8.8, 0.3, "behind a bridge");
    }
    let colors = part("Device:LED_KRGB", &[("1", "0"), ("2", "r"), ("3", "g"), ("4", "b")]);
    let volts = rest(&format!("{colors}V1 v 0 5\nR1 v r 330\nR2 v g 200\nR3 v b 200\n"), &["r", "g", "b"]);
    assert!((1.7..2.1).contains(&volts[0]) && volts[1] > 2.0 && volts[2] > 2.7, "{volts:?}");
}
