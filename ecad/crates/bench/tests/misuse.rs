//! Protection circuits that others published, each with what its source says of it, and the same board without.

mod common;

use common::{board, part, two};
use ecad_bench::{Bench, Ending, Misuses, Mishap, Settings, Tries, Work, Wrong};
use ecad_board::Board;
use ecad_intent::Intent;
use ecad_roles::Roles;
use ecad_rules::{NoShapes, Rules};

fn resistor(name: &str, value: &str, a: &str, b: &str) -> String {
    two("Resistor_SMD:R_1206_3216Metric", name, value, a, b)
}

fn outlined(parts: &[String]) -> Board {
    let place = |(i, p): (usize, &String)| p.replacen("(at 10 10)", &format!("(at {} {})", 6 + i % 5 * 12, 6 + i / 5 * 10), 1).replace("(size 0.5 0.5)", "(size 0.9 4)");
    let parts: Vec<String> = parts.iter().enumerate().map(place).collect();
    let edge = r#"(gr_rect (start 0 0) (end 60 40) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))"#;
    board(&[&parts[..], &[edge.to_owned()]].concat())
}

fn tried(board: &Board, volts: Option<f64>, gives: Option<f64>) -> Misuses {
    Misuses::of(board.clone(), None, &Settings::default(), &Tries { volts, gives, ..Tries::default() }, &|_, _| true).unwrap()
}

/// The plug of a board: two contacts for the supply.
fn jack(volts: &str, minus: &str) -> String {
    two("TerminalBlock:TerminalBlock_bornier-2_P5.08mm", "J1", volts, volts, minus)
}

/// A processor that gets its power from `net`, with a pin at a plug of its own if there is one.
fn processor(net: &str, pin: &str) -> String {
    let pins = [("1", "/RESET", "~{RESET}/PC6", "bidirectional"), ("7", net, "VCC", "power_in"), ("8", "GND", "GND", "power_in"), ("4", pin, "PD2", "bidirectional")];
    part("Package_QFP:TQFP-32_7x7mm_P0.8mm", "U1", "ATMEGA328P-AU", &pins)
}

/// A regulator for 5 V that gets its power from `net`, and what hangs on it.
fn regulated(net: &str) -> Vec<String> {
    regulator(net, "AMS1117-5.0", "+5V")
}

fn regulator(net: &str, value: &str, out: &str) -> Vec<String> {
    let chip = [("1", "GND", "GND", "power_in"), ("2", out, "VO", "power_out"), ("3", net, "VI", "power_in")];
    vec![
        part("Package_TO_SOT_SMD:SOT-223-3_TabPin2", "U2", value, &chip),
        two("Capacitor_SMD:CP_Elec_6.3x5.4", "C1", "100uF 50V", net, "GND"),
        resistor("R9", "1k", out, "GND"),
        processor(out, "/PIN"),
    ]
}

fn field(name: &str, value: &str, [g, s, d]: [&str; 3]) -> String {
    part("Package_TO_SOT_SMD:SOT-23", name, value, &[("1", g, "G", "input"), ("2", s, "S", "passive"), ("3", d, "D", "passive")])
}

fn bipolar(name: &str, value: &str, [b, e, c]: [&str; 3]) -> String {
    part("Package_TO_SOT_SMD:SOT-23", name, value, &[("1", b, "B", "input"), ("2", e, "E", "passive"), ("3", c, "C", "passive")])
}

fn diode(name: &str, value: &str, to: &str, from: &str) -> String {
    part("Diode_SMD:D_SMA", name, value, &[("1", to, "K", "passive"), ("2", from, "A", "passive")])
}

const TURNED: fn(&Wrong) -> bool = |w| *w == Wrong::Turned;
const HIGH: fn(&Wrong) -> bool = |w| matches!(w, Wrong::High(_));
const SHORTED: fn(&Wrong) -> bool = |w| *w == Wrong::Shorted;
const SLIPS: fn(&Wrong) -> bool = |w| *w == Wrong::Slips;

/// What happens at a plug.
fn at<'a>(board: &Board, all: &'a Misuses, plug: &str, pin: &str, wrong: fn(&Wrong) -> bool) -> &'a Mishap {
    let is_it = |m: &&Mishap| board.footprints[all.plugs[m.plug].part as usize].reference() == plug && wrong(&m.wrong) && m.what.contains(pin);
    all.all.iter().find(is_it).unwrap_or_else(|| panic!("{plug} was not tried: {all:#?}"))
}

/// What a pin has on a good day.
fn powered(board: &Board, part: &str, number: &str) -> f64 {
    let roles = Roles::of(board);
    let intent = Intent::of(board, &roles, &Rules::load(board, &NoShapes));
    let state = Bench::new(board, &roles, &intent, &Settings::default()).run(Work::Most).unwrap();
    let own = board.footprints.iter().find(|f| f.reference() == part).unwrap();
    state.volts[own.pads.iter().find(|p| &*p.number == number).unwrap().net.0 as usize]
}

struct Published {
    source: &'static str,
    parts: Vec<String>,
    wrong: fn(&Wrong) -> bool,
    volts: Option<f64>,
    /// What the supply outside gives at most, in amperes.
    gives: Option<f64>,
    plug: &'static str,
    /// Whether the source says that it goes well.
    is_well: bool,
}

impl Published {
    fn new(source: &'static str, parts: Vec<String>, wrong: fn(&Wrong) -> bool, volts: Option<f64>, is_well: bool) -> Published {
        Published { source, parts, wrong, volts, gives: None, plug: "J1", is_well }
    }

    fn from(self, amps: f64) -> Published {
        Published { gives: Some(amps), ..self }
    }

    fn at(self, plug: &'static str) -> Published {
        Published { plug, ..self }
    }
}

const RUGGED: &str = "andrew-sterian.squarespace.com/10-ways-to-destroy-an-arduino";
const SOUND: &str = "sound-au.com/appnotes/an013.htm";
const APPLIED: &str = "applied-ee.github.io, power protection";
const DIGEST: &str = "circuitdigest.com/electronic-circuits";
const PARTICLE: &str = "docs.particle.io/hardware/community/input-protection";

fn with(mut own: Vec<String>, more: Vec<String>) -> Vec<String> {
    own.extend(more);
    own
}

/// A header with 5 V, ground and a line, and what is between the line and the pin.
fn line(head: &[&str], more: Vec<String>) -> Vec<String> {
    let pads: Vec<(String, &str)> = head.iter().enumerate().map(|(i, n)| ((i + 1).to_string(), *n)).collect();
    let pads: Vec<(&str, &str, &str, &str)> = pads.iter().map(|(i, n)| (i.as_str(), *n, "Pin", "passive")).collect();
    let header = part("Connector_PinHeader_2.54mm:PinHeader_1x03_P2.54mm_Vertical", "J2", "IO", &pads);
    with(vec![jack("+12V", "GND"), header], with(regulated("+12V"), more))
}

fn published() -> Vec<Published> {
    let all_of = |net: &str, own: Vec<String>| with(own, regulated(net));
    let bare = |volts: &str| all_of(volts, vec![jack(volts, "GND")]);
    let only = |net: &str, own: Vec<String>| with(own, vec![processor(net, "/PIN")]);
    vec![
        // 1: a pin on ground gives 200 mA, and is made for 40. 220 Ω in the way help.
        Published::new(RUGGED, line(&["/PIN", "GND", "+5V"], vec![]), SHORTED, None, false).at("J2"),
        Published::new(RUGGED, line(&["/OUT", "GND", "+5V"], vec![resistor("R1", "220", "/OUT", "/PIN")]), SHORTED, None, true).at("J2"),
        // 3: more than 5.5 V at a pin burns its diode. 220 Ω and a zener diode of 5.1 V bear 24 V.
        Published::new(RUGGED, line(&["/PIN", "+12V", "GND"], vec![]), SLIPS, None, false).at("J2"),
        Published::new(RUGGED, line(&["/OUT", "+12V", "GND"], vec![two("Fuse:Fuse_1206_3216Metric", "F1", "PTC 30mA", "/OUT", "/A"), resistor("R1", "220", "/A", "/PIN"), diode("D1", "BZT52C5V1", "/PIN", "GND")]), SLIPS, None, true).at("J2"),
        // 4: Vin turned round flows back through the regulator. A diode for 30 V blocks it.
        Published::new(RUGGED, bare("+9V"), TURNED, None, false),
        Published::new(RUGGED, all_of("/VIN", vec![jack("+9V", "GND"), diode("D1", "SS34", "/VIN", "+9V")]), TURNED, None, true),
        // 5: more than 6 V at the pin for 5 V kills the processor.
        Published::new(RUGGED, only("+5V", vec![jack("+5V", "GND")]), HIGH, Some(12.0), false),
        // 7: Vin on ground burns the diode behind the jack. A fuse of 500 mA that comes back helps.
        Published::new(RUGGED, line(&["/VIN", "GND", "/PIN"], vec![]).into_iter().filter(|p| !p.contains("\"U2\"")).chain([diode("D1", "1N4148", "/VIN", "+12V"), part("Package_TO_SOT_SMD:SOT-223-3_TabPin2", "U2", "AMS1117-5.0", &[("1", "GND", "GND", "power_in"), ("2", "+5V", "VO", "power_out"), ("3", "/VIN", "VI", "power_in")])]).collect(), SHORTED, None, false).at("J2"),
        // 9: 13 V at reset. 1 kΩ helps.
        Published::new(RUGGED, line(&["/RST", "+12V", "GND"], vec![resistor("R1", "1k", "/RST", "/RESET")]), SLIPS, None, true).at("J2"),
        // Two PNP transistors and a zener diode of 5.1 V: above 5.7 V the second closes the first.
        Published::new("forum.digikey.com/t/71249", only("/VCC", cutoff("BC807", "10k", "1k", "1k")), HIGH, Some(12.0), true),
        Published::new(DIGEST, only("/VCC", cutoff("FMMT718", "6k8", "2k2", "1k")), HIGH, Some(12.0), true),
        // A P-channel transistor with 1 kΩ at its gate blocks what comes the wrong way round, below 20 V.
        Published::new(DIGEST, all_of("/VIN", vec![jack("+12V", "GND"), field("Q1", "IRF9540", ["/G", "/VIN", "+12V"]), resistor("R1", "1k", "/G", "GND")]), TURNED, None, true),
        // A diode in the line, one across with a fuse, a relay, transistors in minus and in plus, a PNP transistor.
        Published::new(SOUND, all_of("/VIN", vec![jack("+12V", "GND"), diode("D1", "1N5819", "/VIN", "+12V")]), TURNED, None, true),
        Published::new(SOUND, all_of("/VIN", vec![jack("+12V", "GND"), two("Fuse:Fuse_1206_3216Metric", "F1", "500mA", "+12V", "/VIN"), diode("D1", "SS54", "/VIN", "GND")]), TURNED, None, true),
        Published::new(SOUND, all_of("+12V", vec![jack("+12V", "/MINUS"), field("Q1", "AO3400A", ["/G", "GND", "/MINUS"]), resistor("R1", "10k", "/G", "+12V")]), TURNED, None, true),
        Published::new(SOUND, all_of("/VIN", vec![jack("+12V", "GND"), field("Q1", "AO3407A", ["/G", "/VIN", "+12V"]), resistor("R1", "10k", "/G", "GND"), diode("D1", "BZT52C12", "/VIN", "/G")]), TURNED, None, true),
        Published::new(SOUND, only("/VCC", vec![jack("+5V", "GND"), bipolar("Q1", "BC559", ["/B", "+5V", "/VCC"]), resistor("R1", "2k2", "/B", "GND")]), TURNED, None, true),
        // P-channel with 100 kΩ, one with a zener diode of 10 V and 10 kΩ for more than 12 V.
        Published::new(APPLIED, only("/VCC", vec![jack("+5V", "GND"), field("Q1", "SI2301", ["/G", "/VCC", "+5V"]), resistor("R1", "100k", "/G", "GND")]), TURNED, None, true),
        Published::new(APPLIED, all_of("/VIN", vec![jack("+12V", "GND"), field("Q1", "AO3401A", ["/G", "/VIN", "+12V"]), resistor("R1", "10k", "/G", "GND"), diode("D1", "BZT52C10", "/VIN", "/G")]), TURNED, None, true),
        // A fuse of 2 A and a surge diode for 5 V, that lets 9.2 V through: good for a regulator, not for a processor. And the
        // supply has to give enough, or the diode burns before the fuse opens.
        Published::new(APPLIED, with(fused(), regulator("/VCC", "AMS1117-3.3", "+3V3")), HIGH, Some(12.0), true).from(10.0),
        Published::new(APPLIED, with(fused(), vec![processor("/VCC", "/PIN")]), HIGH, Some(12.0), false).from(10.0),
        Published::new("quorten.github.io, 2020/03/22, of the Raspberry Pi", with(fused(), regulator("/VCC", "AMS1117-3.3", "+3V3")), HIGH, Some(12.0), false).from(3.0),
        // Dividers for 5 V and 12 V into a pin for 3.3 V.
        Published::new(PARTICLE, line(&["/IN", "+5V", "GND"], vec![resistor("R1", "10k", "/IN", "/PIN"), resistor("R2", "20k", "/PIN", "GND")]), SLIPS, None, true).at("J2"),
        Published::new(PARTICLE, line(&["/IN", "+12V", "GND"], vec![resistor("R1", "27k", "/IN", "/PIN"), resistor("R2", "10k", "/PIN", "GND")]), SLIPS, None, true).at("J2"),
    ]
}

fn fused() -> Vec<String> {
    vec![jack("+5V", "GND"), two("Fuse:Fuse_1206_3216Metric", "F1", "2A", "+5V", "/VCC"), diode("D1", "SMBJ5.0A", "/VCC", "GND")]
}

/// A PNP transistor in the line that a second one closes, once a zener diode of 5.1 V conducts.
fn cutoff(name: &str, pulls: &str, base: &str, zener: &str) -> Vec<String> {
    vec![
        jack("+5V", "GND"),
        bipolar("Q1", name, ["/B1", "+5V", "/VCC"]),
        bipolar("Q2", name, ["/B2", "+5V", "/B1"]),
        resistor("R1", base, "/B1", "GND"),
        resistor("R2", pulls, "/B2", "+5V"),
        resistor("R3", zener, "/B2", "/Z"),
        diode("D1", "BZT52C5V1", "/Z", "GND"),
    ]
}

#[test]
fn what_others_published_does_what_they_say() {
    let mut wrong = Vec::new();
    for (i, p) in published().into_iter().enumerate() {
        let board = outlined(&p.parts);
        let all = tried(&board, p.volts, p.gives);
        // The second plug has the line at its first pin.
        let m = at(&board, &all, p.plug, if p.plug == "J2" { "pin 1 " } else { "" }, p.wrong);
        // It has to do its work on a good day.
        let fed = powered(&board, "U1", "7");
        assert!(fed > 2.9, "{}: {fed} V", i + 1);
        println!("{:>2} {} {}: {:?}: {} {}", i + 1, p.source, if p.is_well { "well" } else { "bad" }, m.fate, m.what, m.happens);
        if m.fate.is_well() != p.is_well || m.fate == Ending::Unknown {
            wrong.push(i + 1);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// A board that somebody protected well: a fuse that comes back, a transistor against a battery turned round, a surge diode
/// behind, a regulator for up to 35 V, and resistors at the pins outside.
fn guarded() -> Board {
    let own = vec![
        jack("+12V", "GND"),
        two("Fuse:Fuse_1812_4532Metric", "F1", "MF-MSMF050", "+12V", "/A"),
        field("Q1", "AO3401A", ["/G", "/VIN", "/A"]),
        resistor("R1", "10k", "/G", "GND"),
        diode("D1", "BZT52C10", "/VIN", "/G"),
        diode("D2", "SMBJ15A", "/VIN", "GND"),
    ];
    let header = [("1", "/OUT", "Pin", "passive"), ("2", "GND", "Pin", "passive"), ("3", "/PIN2", "Pin", "passive")];
    let more = vec![part("Connector_PinHeader_2.54mm:PinHeader_1x03_P2.54mm_Vertical", "J2", "IO", &header), resistor("R2", "1k", "/OUT", "/PIN"), resistor("R3", "1k", "/PIN2", "/RESET")];
    outlined(&with(with(own, regulator("/VIN", "L7805", "+5V")), more))
}

#[test]
fn a_good_protection_gets_no_false_alarm() {
    let board = guarded();
    let all = tried(&board, None, None);
    assert!(powered(&board, "U1", "7") > 4.5);
    for m in &all.all {
        println!("{:?}: {} {}", m.fate, m.what, m.happens);
    }
    assert!(all.all.len() >= 3, "{all:#?}");
    assert!(all.all.iter().all(|m| m.fate.is_well()), "{all:#?}");
    assert!(all.offers.is_empty(), "{:#?}", all.offers);
}

#[test]
fn what_is_offered_works_when_it_is_built() {
    // The same mistake on the bare board, and what is said to help against it.
    let board = outlined(&with(vec![jack("+12V", "GND")], regulated("+12V")));
    let all = tried(&board, None, None);
    let turned = at(&board, &all, "J1", "", TURNED);
    assert!(!turned.fate.is_well());
    assert!(!turned.saves.is_empty(), "{all:#?}");
    assert!(all.offers.iter().any(|o| o.is_best), "{all:#?}");
}
