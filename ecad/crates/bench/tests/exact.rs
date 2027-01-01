//! How exactly boards measure, compared with published circuits that somebody has measured. The circuits are
//! written down from the texts that are named at each, with the figures of the chips that those quote.

#[allow(dead_code)]
mod common;
#[path = "common/table.rs"]
#[allow(dead_code)]
mod table;

use common::{board, part, two};
use ecad_bench::{Asked, Bench, Ends, Exact, Sensor, Settings, State, Unit, Moment as When, Reason as Why, Work};
use ecad_board::Board;
use ecad_intent::Intent;
use ecad_roles::{PadRef, Roles};
use ecad_rules::{NoShapes, Rules};
use table::{capacitor, resistor};

/// A part with figures in its own field.
fn known(text: String, figures: &str) -> String {
    text.replacen("(pad ", &format!("(property \"Figures\" \"{figures}\" (at 0 0) (layer \"F.Fab\")) (pad "), 1)
}

fn exact(value: &str, name: &str, figures: &str, nets: [&str; 8]) -> String {
    let [out, minus, plus, low, plus_b, minus_b, out_b, high] = nets;
    let pads = [
        ("1", out, "", "output"), ("2", minus, "-", "input"), ("3", plus, "+", "input"), ("4", low, "V-", "power_in"),
        ("5", plus_b, "+", "input"), ("6", minus_b, "-", "input"), ("7", out_b, "", "output"), ("8", high, "V+", "power_in"),
    ];
    known(part("Package_SO:SOIC-8", name, value, &pads), figures)
}

/// Only the first amplifier of a pair, as if there were one.
fn one(value: &str, name: &str, figures: &str, [plus, minus, out]: [&str; 3], [low, high]: [&str; 2]) -> String {
    exact(value, name, figures, [out, minus, plus, low, "GND", "SPARE", "SPARE", high])
}

fn supplies(volts: &str) -> String {
    let pads = [("1", "VCC", "VCC", "passive"), ("2", "GND", "GND", "passive"), ("3", "VEE", "VEE", "passive")];
    part("Connector_PinHeader:PinHeader_1x03", "J9", &format!("{volts} supply"), &pads)
}

struct Desk {
    board: Board,
    roles: Roles,
}

impl Desk {
    fn new(parts: &[String]) -> Desk {
        let board = board(parts);
        let roles = Roles::of(&board);
        Desk { board, roles }
    }

    fn on<T>(&self, volts: &[(&str, f64)], look: impl FnOnce(&Bench, &State) -> T) -> T {
        let intent = Intent::of(&self.board, &self.roles, &Rules::load(&self.board, &NoShapes));
        let net = |name: &str| ecad_board::NetId(self.board.nets.iter().position(|n| &**n == name).unwrap() as u32);
        let settings = Settings { volts: volts.iter().map(|(n, v)| (net(n), *v)).collect(), ..Settings::default() };
        let bench = Bench::new(&self.board, &self.roles, &intent, &settings);
        let state = bench.run(Work::Normal).unwrap();
        look(&bench, &state)
    }

    fn part(&self, name: &str) -> u32 {
        self.roles.parts.iter().position(|p| p.reference == name).unwrap() as u32
    }

    fn pad(&self, name: &str, number: &str) -> PadRef {
        let part = self.part(name);
        let pad = self.roles.parts[part as usize].pads.iter().position(|p| p.number == number).unwrap() as u32;
        PadRef { part, pad }
    }

    /// What is measured with a converter.
    fn tell(&self, volts: &[(&str, f64)], ask: &Asked) -> Exact {
        self.on(volts, |bench, state| {
            let all = bench.measured(state);
            assert!(!all.is_empty(), "nothing that measures was found");
            bench.exact(state, &all[0], None, ask).expect("it is understood")
        })
    }

    /// What is seen at the output of an amplifier.
    fn see(&self, volts: &[(&str, f64)], plus: (&str, &str), minus: Option<(&str, &str)>, ask: &Asked) -> Exact {
        let pad = |(a, b): (&str, &str)| self.pad(a, b);
        let ends = Ends { plus: pad(plus), minus: minus.map(pad), from: None };
        self.on(volts, |bench, state| bench.exact(state, &ends, None, ask).expect("it is understood"))
    }
}

fn near(what: &str, is: f64, measured: f64) {
    println!("{what}: {is:.4e}, measured {measured:.4e}, {:+.0} %", 100.0 * (is / measured - 1.0));
    assert!((is / measured - 1.0).abs() < 0.3, "{what}: {is} instead of {measured}");
}

fn say(own: &Exact) {
    println!("at {:.4} in {:?} by {:?}, step {:?}, lacks {:?}", own.at, own.range, own.way, own.step, own.lacks);
    for c in &own.causes {
        println!("  {:?} {:?} {} new {:.3e} set {:.3e} warm {:.3e}", c.why, c.part, c.told, c.new, c.set, c.warm);
    }
}

fn band(from: f64, to: f64) -> Asked {
    Asked { band: Some((from, to)), ..Asked::default() }
}

const SPLIT: [(&str, f64); 2] = [("VCC", 5.0), ("VEE", -5.0)];

/// engrxiv 3552: an OPA1612 that turns currents into voltages with 250 ohms and 3.2 nF. 1.94 µV from 10 Hz to
/// 250 kHz, of which the instrument has 1.74 µV.
#[test]
fn a_fast_current_amplifier_is_as_loud_as_measured() {
    let desk = Desk::new(&[
        supplies("5V"),
        two("Connector_Coaxial:SMA", "J1", "IN", "IN", "GND"),
        one("OPA1612", "U1", "way=opamp en=1.1e-9 in=1.7e-12 gbw=4e7 cin=7e-12", ["GND", "IN", "OUT"], ["VEE", "VCC"]),
        resistor("R1", "250", "IN", "OUT"),
        two("Capacitor_SMD:C_0603", "C1", "3.2nF", "IN", "OUT"),
    ]);
    let own = desk.see(&SPLIT, ("U1", "1"), None, &band(10.0, 2.5e5));
    assert_eq!(own.unit, Unit::Amps);
    near("OPA1612 with 250 ohms, V", own.noise() * 250.0, (1.94f64.powi(2) - 1.74f64.powi(2)).sqrt() * 1e-6);
}

/// arXiv 1204.2239: an AD743 with 10 MΩ, 46 fA/√Hz at 1 kHz with nothing but 47 pF at its input.
#[test]
fn a_quiet_current_amplifier_is_as_loud_as_measured() {
    let desk = Desk::new(&[
        supplies("12V"),
        two("Connector_Coaxial:BNC", "J1", "IN", "IN", "GND"),
        one("AD743", "U1", "way=opamp en=2.9e-9 in=6.9e-15 gbw=4.5e6", ["GND", "IN", "OUT"], ["VEE", "VCC"]),
        resistor("R1", "10M", "IN", "OUT"),
        two("Capacitor_SMD:C_0603", "C1", "0.12pF", "IN", "OUT"),
        capacitor("C2", "47pF", "IN"),
    ]);
    let own = desk.see(&SPLIT, ("U1", "1"), None, &band(1000.0, 1001.0));
    near("AD743 with 10 megohms, A/√Hz", own.noise(), 46e-15);
}

/// arXiv 2205.06609: the first stage of an amplifier for the noise of resistors, two halves of an ADA4898-2 with 20 Ω
/// and 1 kΩ. Its own voltage noise at the input is 2.76 nV/√(2 Hz).
#[test]
fn a_pair_of_amplifiers_is_as_loud_as_measured() {
    let desk = Desk::new(&[
        supplies("9V"),
        part("Connector_Wire:SolderWire", "J1", "IN", &[("1", "P", "1", "passive"), ("2", "N", "2", "passive")]),
        exact("ADA4898-2", "U1", "way=opamp en=0.9e-9 in=2.4e-12 gbw=9.8e7", ["A", "FA", "P", "VEE", "N", "FB", "B", "VCC"]),
        resistor("R1", "20", "FA", "FB"),
        resistor("R2", "1k", "A", "FA"),
        resistor("R3", "1k", "B", "FB"),
        resistor("R4", "1M", "P", "GND"),
        resistor("R5", "1M", "N", "GND"),
    ]);
    let own = desk.see(&SPLIT, ("U1", "1"), Some(("U1", "7")), &band(5000.0, 5001.0));
    near("ADA4898-2, V/√Hz", own.noise(), 2.76e-9 / 2f64.sqrt());
}

/// How much a Bessel filter of the sixth order lets through at so many times its frequency.
fn bessel(of: f64) -> f64 {
    let w = 2.703_395 * of;
    let w2 = w * w;
    let re = 10395.0 - 4725.0 * w2 + 210.0 * w2 * w2 - w2.powi(3);
    let im = w * (10395.0 - 1260.0 * w2 + 21.0 * w2 * w2);
    10395.0f64.powi(2) / (re * re + im * im)
}

/// bioRxiv 10.1101/781260, OpenPicoAmp-100k: an ADA4817 with 1 GΩ and a filter of the sixth order at 5 kHz. 2.11 pA
/// with 100 pF behind 10 kΩ. With an open input it has 0.45 pA, half as much again as its resistor alone, and the
/// text doesn't tell what its board adds.
#[test]
fn an_amplifier_for_membranes_is_as_loud_as_measured() {
    let loud = |load: bool| {
        let mut parts = vec![
            supplies("5V"),
            two("Connector_Coaxial:BNC", "J1", "IN", "IN", "GND"),
            one("ADA4817-2", "U1", "way=opamp en=4e-9 in=2.5e-15 cin=1.4e-12 gbw=4.1e8", ["GND", "IN", "OUT"], ["VEE", "VCC"]),
            resistor("R1", "1G", "IN", "OUT"),
        ];
        if load {
            parts.extend([resistor("R2", "10k", "IN", "CELL"), capacitor("C1", "100pF", "CELL")]);
        }
        let desk = Desk::new(&parts);
        let steps: Vec<f64> = (0..=24).map(|k| 10.0 * 2000f64.powf(f64::from(k) / 24.0)).collect();
        let density = |f: f64| desk.see(&SPLIT, ("U1", "1"), None, &band(f, f * 1.001)).noise().powi(2) / (f * 0.001) * bessel(f / 5000.0);
        let all: Vec<f64> = steps.iter().map(|f| density(*f)).collect();
        (1..steps.len()).map(|k| (all[k] + all[k - 1]) / 2.0 * (steps[k] - steps[k - 1])).sum::<f64>().sqrt()
    };
    near("OpenPicoAmp with 100 pF, A", loud(true), 2.11e-12);
    println!("OpenPicoAmp open: {:.3e}, measured 4.5e-13", loud(false));
}

/// Sensors 2018, 18, 3445: a thermistor with an amplifier, held against 2.5 V. Without setting it right it was off by
/// 0.26 °C on average, from 5 to 45 °C. Its authors add the limits of all parts as squares.
#[test]
fn a_thermistor_is_as_exact_as_measured() {
    let exact = |name: &str, value: &str, a: &str, b: &str| resistor(name, &format!("{value} 0.1%"), a, b);
    let desk = Desk::new(&[
        table::plug("5V"),
        part("Connector_PinHeader:PinHeader_1x02", "J2", "2.5V", &[("1", "+2V5", "1", "power_in"), ("2", "GND", "2", "power_in")]),
        resistor("TH1", "NTC 10k 0.5% B3950", "TH", "GND"),
        exact("R1", "28.7k", "+2V5", "TH"),
        exact("R2", "31.6k", "+2V5", "FB"),
        exact("R3", "10k", "OUT", "FB"),
        exact("R4", "7.15k", "FB", "GND"),
        one("OPA2277", "U1", "way=opamp vos=-5e-5~1e-5~5e-5 drift=1e-7 en=8e-9", ["TH", "FB", "OUT"], ["VEE", "VCC"]),
        known(converter("MCP3208", "U2", "OUT", "+2V5"), "way=adc bits=12 inl=-~-~0.5 off=0 gerr=0"),
        supplies("5V"),
    ]);
    let volts = [("VEE", -5.0), ("VCC", 5.0), ("+5V", 5.0), ("+2V5", 2.5)];
    let sensor = Sensor::Ntc { ohms: 1e4, b: 3950.0, off: 0.005, off_b: 0.005 };
    let at = |x: f64| {
        let ask = Asked { at: Some(x), sensors: vec![(desk.part("TH1"), sensor)], ..Asked::default() };
        let own = desk.tell(&volts, &ask);
        assert_eq!((own.unit, own.from), (Unit::Celsius, Some(desk.part("TH1"))));
        say(&own);
        assert!(own.range.0 < 6.0 && own.range.1 > 44.0, "{:?}", own.range);
        assert!(own.causes.iter().all(|c| c.why != Why::Supply || c.new < 1e-3), "the reference cancels: {:?}", own.causes);
        own.likely(When::New)
    };
    let all: Vec<f64> = (0..=8).map(|k| at(5.0 + 5.0 * f64::from(k))).collect();
    near("Thermistor, average, °C", all.iter().sum::<f64>() / 9.0, 0.26);
    near("Thermistor, most, °C", all.iter().copied().fold(0.0, f64::max), 0.36);
}

fn converter(value: &str, name: &str, input: &str, reference: &str) -> String {
    let pads = [
        ("1", input, "CH0", "input"), ("9", "GND", "DGND", "power_in"), ("10", "CS", "~{CS}/SHDN", "input"), ("11", "MOSI", "Din", "input"),
        ("12", "MISO", "Dout", "output"), ("13", "SCK", "CLK", "input"), ("14", "GND", "AGND", "power_in"), ("15", reference, "VREF", "input"), ("16", "+5V", "VDD", "power_in"),
    ];
    part("Package_SO:SOIC-16", name, value, &pads)
}

/// Three Arduino Uno against a converter of 18 bits, forum.arduino.cc 117478: off by 11.7, 11.6 and 12.5 mV at most
/// if 5 V are taken as exact, and by 3.7, 4.9 and 4.1 mV after the best line was taken.
#[test]
fn the_converter_of_an_uno_is_as_exact_as_measured() {
    let desk = Desk::new(&[
        table::plug("5V"),
        two("Connector_PinSocket:PinSocket_1x02", "J2", "A0", "A0", "GND"),
        part("Package_QFP:TQFP-32", "U1", "ATmega328P-AU", &[
            ("4", "+5V", "VCC", "power_in"), ("3", "GND", "GND", "power_in"), ("18", "+5V", "AVCC", "power_in"), ("23", "A0", "PC0", "bidirectional"),
            ("1", "D3", "PD3", "bidirectional"), ("2", "D4", "PD4", "bidirectional"), ("9", "D5", "PD5", "bidirectional"), ("10", "D6", "PD6", "bidirectional"),
            ("11", "D7", "PD7", "bidirectional"), ("12", "D8", "PB0", "bidirectional"), ("13", "D9", "PB1", "bidirectional"), ("14", "D10", "PB2", "bidirectional"),
        ]),
    ]);
    let own = desk.tell(&[("+5V", 5.0)], &Asked::default());
    assert_eq!(own.unit, Unit::Volts);
    let of = |when: fn(&ecad_bench::OffBy) -> f64| own.causes.iter().filter(|c| c.why != Why::Supply).map(when).sum::<f64>();
    say(&own);
    near("Uno, V", of(|c| c.new), (11.69e-3 + 11.62e-3 + 12.53e-3) / 3.0);
    near("Uno after setting it right, V", of(|c| c.set), (3.74e-3 + 4.87e-3 + 4.12e-3) / 3.0);
}

/// SenseTemp, crowdsupply.com: 16 converters MAX31865 with 4.3 kΩ at 0.05 % and platinum of 1 kΩ at one temperature
/// told 0.36 °C from the lowest to the highest. Its step is 0.034 °C.
#[test]
fn a_platinum_thermometer_is_as_exact_as_measured() {
    let desk = Desk::new(&[
        table::plug("3.3V"),
        two("Resistor_SMD:R_0603", "R1", "4.3k 0.05%", "BIAS", "ISN"),
        part("Connector_PinHeader:PinHeader_1x04", "J2", "RTD", &[("1", "ISN", "1", "passive"), ("2", "RP", "2", "passive"), ("3", "RN", "3", "passive"), ("4", "GND", "4", "passive")]),
        part("Package_SO:SSOP-20", "U1", "MAX31865", &[
            ("1", "DRDY", "~{DRDY}", "output"), ("2", "+3.3V", "DVDD", "power_in"), ("3", "+3.3V", "VDD", "power_in"), ("4", "BIAS", "BIAS", "output"),
            ("5", "BIAS", "REFIN+", "input"), ("6", "ISN", "REFIN-", "input"), ("7", "ISN", "ISENSOR", "input"), ("8", "RP", "FORCE+", "input"),
            ("9", "ISN", "FORCE2", "input"), ("10", "RP", "RTDIN+", "input"), ("11", "RN", "RTDIN-", "input"), ("12", "GND", "FORCE-", "input"), ("13", "GND", "GND2", "power_in"),
            ("19", "GND", "DGND", "power_in"),
        ]),
    ]);
    let ask = Asked { sensors: vec![(desk.part("J2"), Sensor::Platinum { ohms: 1000.0, off: 0.0 })], ..Asked::default() };
    let own = desk.tell(&[("+3.3V", 3.3)], &ask);
    assert_eq!(own.unit, Unit::Celsius);
    near("SenseTemp, step in °C", own.step.unwrap(), 0.034);
    say(&own);
    // Nothing of the sensors, which were all at the same block: only what the boards add. Sixteen of them lie in
    // between 3.53 times their usual error.
    let usual = own.causes.iter().filter(|c| c.why != Why::Sensor && c.why != Why::Steps).map(|c| c.new * c.new / 3.0).sum::<f64>().sqrt();
    near("SenseTemp, 16 channels, °C", 3.53 * usual, 0.36);
}

/// Raspberry Pi Pico: 200 Ω in front of the reference and 150 µA into it make about 30 mV, its data sheet says in 4.3.
#[test]
fn current_into_a_reference_is_seen() {
    let desk = Desk::new(&[
        table::plug("3.3V"),
        two("Connector_PinSocket:PinSocket_1x02", "J2", "A0", "A0", "GND"),
        resistor("R7", "200 1%", "+3.3V", "VREF"),
        capacitor("C7", "2.2uF", "VREF"),
        part("Package_DFN_QFN:QFN-56", "U1", "RP2040", &[
            ("1", "+3.3V", "IOVDD", "power_in"), ("57", "GND", "GND", "power_in"), ("43", "VREF", "ADC_AVDD", "power_in"), ("38", "A0", "GPIO26/ADC0", "bidirectional"),
            ("2", "D0", "GPIO0", "bidirectional"), ("3", "D1", "GPIO1", "bidirectional"), ("4", "D2", "GPIO2", "bidirectional"), ("5", "D3", "GPIO3", "bidirectional"),
        ]),
    ]);
    let own = desk.tell(&[("+3.3V", 3.3)], &Asked { at: Some(3.2), ..Asked::default() });
    say(&own);
    let load = own.causes.iter().find(|c| c.why == Why::Load).expect("its reference is loaded");
    near("Pico, V", load.new, 0.03);
}

/// A regulator that switches makes a supply shake, and so the number of whoever measures it. A capacitor keeps it away.
#[test]
fn ripple_of_the_own_regulator_is_seen() {
    let shaken = |more: &[String]| {
        let adc = part("Package_SO:SOIC-16", "U2", "MCP3008", &[
            ("1", "SENSE", "CH0", "input"), ("14", "GND", "AGND", "power_in"), ("15", "+3.3V", "VREF", "input"), ("16", "+3.3V", "VDD", "power_in"),
        ]);
        let chip = part("Package_SO:SOIC-8", "U1", "TPS54331", &[("2", "+12V", "VIN", "power_in"), ("7", "GND", "GND", "power_in"), ("8", "/PH", "PH", "power_out")]);
        let mut parts = vec![
            two("Connector:Conn_01x02", "J1", "Conn", "+12V", "GND"),
            chip,
            two("Inductor_SMD:L_10x10", "L1", "6.8uH", "/PH", "+3.3V"),
            capacitor("C1", "10uF", "+12V"),
            capacitor("C2", "22uF", "+3.3V"),
            resistor("R1", "47k", "+12V", "SENSE"),
            resistor("R2", "10k", "SENSE", "GND"),
            adc,
        ];
        parts.extend_from_slice(more);
        Desk::new(&parts).on(&[("+12V", 12.0), ("+3.3V", 3.3)], |bench, state| {
            let noise = bench.noise(&bench.run(Work::Most).unwrap());
            let own = bench.exact(state, &bench.measured(state)[0], Some(&noise), &Asked::default()).expect("it is understood");
            own.hiss.iter().filter(|h| h.why == Why::Ripple).map(|h| h.rms.powi(2)).sum::<f64>().sqrt()
        })
    };
    // The supply of 12 V goes up and down by 28 mV, which is 10 mV rms.
    let (bare, calm) = (shaken(&[]), shaken(&[capacitor("C3", "100nF", "SENSE")]));
    println!("ripple {bare:.3e} V, with a capacitor {calm:.3e} V");
    assert!((0.005..0.02).contains(&bare), "{bare}");
    assert!(calm < bare / 100.0, "{calm} instead of {bare}");
}

/// A resistor of unknown kind at a plug: numbers that tell nothing aren't offered, and setting it right makes it better.
#[test]
fn a_resistor_at_a_plug_gets_better_when_set_right() {
    let desk = Desk::new(&[
        table::plug("5V"),
        two("Connector:Conn_01x02", "J2", "Sensor", "IN", "GND"),
        resistor("R1", "10k 0.1%", "+5V", "IN"),
        converter("MCP3208", "U2", "IN", "+5V"),
    ]);
    let ask = Asked { at: Some(1e4), ..Asked::default() };
    let own = desk.tell(&[("+5V", 5.0)], &ask);
    say(&own);
    assert_eq!(own.unit, Unit::Ohms);
    assert!((4e5..6e5).contains(&own.range.1), "{:?}", own.range);
    assert!(own.likely(When::Set) < 0.5 * own.likely(When::New), "{} {}", own.likely(When::Set), own.likely(When::New));
}
