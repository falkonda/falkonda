//! What ages on a board, and when: from what it bears in the simulation, and from what is said about its parts.

mod common;
#[path = "common/table.rs"]
mod table;

use common::{board, part, two};
use ecad_bench::{Age, Ages, By, Habits, Often, Settings, Until, Wears, Worn, read_firmware};
use table::{Table, capacitor, close, plug, resistor};

fn with(part: String, fields: &[(&str, &str)]) -> String {
    let own = |(name, text): &(&str, &str)| format!(r#"(property "{name}" "{text}" (at 0 0) (layer "F.Fab") (hide yes))"#);
    let fields: String = fields.iter().map(own).collect();
    part.replacen("(pad ", &format!("{fields} (pad "), 1)
}

/// A relay with a coil at 12 V that switches 12 V to `/WORK`.
fn relay(value: &str, coil: &str, fields: &[(&str, &str)]) -> String {
    let pads = [("1", "+12V"), ("2", coil), ("3", "/WORK"), ("4", "/REST"), ("5", "GND")];
    let pads = pads.map(|(n, net)| (n, net, "", "passive"));
    with(part("Relay_THT:Relay_SPDT", "K1", value, &pads), fields)
}

fn ages(parts: &[String]) -> Ages {
    let edge = r#"(gr_rect (start -5 -15) (end 50 35) (stroke (width 0.1)) (layer "Edge.Cuts"))"#.to_owned();
    let all: Vec<String> = parts.iter().cloned().chain([edge]).collect();
    Ages::of(board(&all), None, &Settings::default()).unwrap()
}

fn age<'a>(ages: &'a Ages, name: &str) -> &'a Age {
    ages.all.iter().find(|a| ages.name(a.part) == name).unwrap_or_else(|| panic!("{name} is not among {ages:#?}"))
}

fn times(ages: &Ages, name: &str) -> f64 {
    match age(ages, name).until(&Habits::default()) {
        Some([Until::Times(times), _]) => times,
        other => panic!("{name}: {other:?}"),
    }
}

fn years(ages: &Ages, name: &str, habits: &Habits) -> f64 {
    match age(ages, name).until(habits) {
        Some([Until::Years(years, _), _]) => years,
        other => panic!("{name}: {other:?}"),
    }
}

/// The sheet of the Panasonic JW has 30,000 switchings at 10 A, and at 5 A at least 100,000. Of what the rule gains
/// from less current only a part is counted, so that nobody is promised too much. What flows here is found by closing
/// the contact in the simulation.
#[test]
fn a_relay_lasts_as_its_current_lets_it() {
    let of = |ohms: &str, fields: &[(&str, &str)]| {
        let mut own = fields.to_vec();
        if fields.iter().all(|f| f.0 != "Life") {
            own.push(("Life", "30000 at 10 A, 5000000 mechanical"));
        }
        ages(&[plug("12V"), relay("SRD-12VDC-SL-C", "/COIL", &own), resistor("R1", ohms, "/WORK", "GND")])
    };
    let half = of("2.4", &[]);
    let known = age(&half, "K1").known.as_ref().unwrap();
    assert!(known.under.contains("as simulated. Counted for neither a motor nor a lamp"), "{known:?}");
    close(times(&half, "K1"), 60_600.0, 0.02);
    // Nothing lasts longer than its spring.
    close(times(&of("1k", &[("Life", "30000 at 10 A, 50000 mechanical")]), "K1"), 50e3, 1e-6);
    let too_much = of("0.6", &[]);
    let Some([Until::TooMuch(why), _]) = age(&too_much, "K1").until(&Habits::default()) else { panic!("{too_much:#?}") };
    assert!(why.contains("made for 10 A"), "{why:?}");
    // What a person says counts more than what is found, and a motor wears contacts more.
    let [plain, motor] = ["5 A", "5 A motor"].map(|s| times(&of("1k", &[("Switches", s)]), "K1"));
    close(plain, 60_600.0, 0.01);
    assert!(motor < 0.7 * plain, "{motor} and {plain}");
    let used = of("2.4", &[("Used", "100 a day")]);
    let habits = Habits::default();
    close(years(&used, "K1", &habits), times(&half, "K1") / 36_525.0, 1e-6);
    // Once more is said on the page.
    let twice = Habits { often: vec![(age(&used, "K1").part, Often::ADay(200.0))], ..habits };
    close(years(&used, "K1", &twice), times(&half, "K1") / 73_050.0, 1e-6);
    // By the hour it is used only while the board is on.
    let hourly = of("2.4", &[("Used", "10 an hour")]);
    for hours in [24.0, 6.0] {
        let habits = Habits { hours, often: Vec::new() };
        close(years(&hourly, "K1", &habits), times(&half, "K1") / 3_652.5 / hours, 1e-6);
    }
}

/// Sparks of direct current last longer above 30 V, which no rule here knows. So there is a number only if the data
/// sheet has one for as many volts.
#[test]
fn a_relay_with_much_direct_current_needs_a_number_for_it() {
    let of = |rail: &str, life: &str| {
        let life = [("Life", life)];
        let nets = |part: String| part.replace("+12V", &format!("+{rail}"));
        let own = ages(&[plug(rail), nets(relay("SRD-12VDC-SL-C", "/COIL", &life)), resistor("R1", "48", "/WORK", "GND")]);
        age(&own, "K1").known.as_ref().map(|_| times(&own, "K1")).map_err(|e| e.english().to_owned())
    };
    let why = of("48V", "100000 at 10 A 250 V AC").unwrap_err();
    assert!(why.contains("48 V of direct current") && why.contains("Life = 100000 at 0.3 A 48 V DC"), "{why}");
    assert!(of("48V", "100000 at 10 A, 100000 at 10 A 30 V DC").is_err());
    close(of("48V", "100000 at 10 A, 20000 at 1 A 60 V DC").unwrap(), 20_000.0, 0.03);
    assert!(of("12V", "100000 at 10 A, 20000 at 1 A 60 V DC").unwrap() > 100_000.0);
}

/// Without anything that hangs on it, the most that it is made for is taken, and that is said.
#[test]
fn a_relay_with_nothing_on_it_says_what_was_taken() {
    let ages = ages(&[plug("12V"), relay("SRD-12VDC-SL-C", "/COIL", &[]), two("Connector_JST:JST_XH", "J2", "OUT", "/WORK", "GND")]);
    let known = age(&ages, "K1").known.as_ref().unwrap();
    assert!(known.under.contains("nothing tells what hangs on it"), "{known:?}");
    close(times(&ages, "K1"), 10_000.0, 1e-6);
}

/// A footprint fits many relays, so its name alone is only a hint, and that is said.
#[test]
fn the_name_of_a_footprint_is_a_hint() {
    let own = relay("G2R-1-DC12", "/COIL", &[]).replace("Relay_SPDT\"", "Relay_SPDT_SANYOU_SRD_Series_Form_C\"");
    let ages = ages(&[plug("12V"), own, resistor("R1", "12", "/WORK", "GND")]);
    let known = age(&ages, "K1").known.as_ref().unwrap();
    assert!(known.by == By::Usual && known.told.contains("only by the name of its footprint"), "{known:?}");
}

/// The sheet of the Panasonic CR2032: 1,200 hours at 15 kΩ.
#[test]
fn a_coin_cell_gets_empty_as_in_its_sheet() {
    let own = ages(&[two("Battery:BatteryHolder_Keystone_3034_1x20mm", "BT1", "CR2032", "+3V0", "GND"), resistor("R1", "15k", "+3V0", "GND")]);
    let hours = |habits: &Habits| years(&own, "BT1", habits) * 8766.0;
    // For so small a current more is in it than the 225 mAh that are told, so this is 7 % too short.
    assert!(hours(&Habits::default()) < 1200.0);
    close(hours(&Habits::default()), 1200.0, 0.07);
    // It gives nothing while the board is off.
    let half = Habits { hours: 12.0, ..Habits::default() };
    close(hours(&half), 2.0 * hours(&Habits::default()), 0.02);
}

/// ebm-papst promises 57,500 h at 40 °C for its 4414 H. Around the board it is 25 °C.
#[test]
fn a_fan_at_a_plug_has_the_air_around_the_board() {
    let own = ages(&[plug("12V"), two("Connector_JST:JST_XH", "J2", "Fan 4414H", "+12V", "GND")]);
    let known = age(&own, "J2").known.as_ref().unwrap();
    assert!(known.under.contains("25 °C") && known.told.contains("57,500 hours at 40 °C"), "{known:?}");
    // Colder than 40 °C nothing is gained.
    close(years(&own, "J2", &Habits::default()), 57_500.0 / 8766.0, 1e-3);
    assert_eq!(age(&own, "J2").wears, Wears::Fan);
}

/// Nothing is guessed in silence: who is not known is named, with what has to be written down.
#[test]
fn a_part_without_data_is_named() {
    let pads = [("1", "GND", "A0"), ("2", "GND", "A1"), ("3", "GND", "A2"), ("4", "GND", "VSS"), ("5", "/SDA", "SDA"), ("6", "/SCL", "SCL"), ("7", "GND", "WP"), ("8", "+12V", "VCC")];
    let pads = pads.map(|(n, net, pin)| (n, net, pin, "passive"));
    let own = ages(&[
        plug("12V"),
        relay("G2R-1-DC12", "/COIL", &[]),
        two("Connector_JST:JST_XH", "J2", "Fan", "+12V", "GND"),
        part("Package_SO:SOIC-8", "U2", "24LC256", &pads),
        with(two("Motor:Motor", "M1", "Motor", "+12V", "GND"), &[("Life", "very long")]),
        two("Motor:Motor", "M2", "Motor", "+12V", "GND"),
    ]);
    let missing = own.unknown();
    let why = |name: &str| {
        let own = missing.iter().find(|m| m.2.iter().any(|p| own.name(*p) == name));
        own.map(|m| m.1.english()).unwrap_or_else(|| panic!("{name} is not among {missing:?}"))
    };
    assert!(why("K1").contains("Life = 100000 at 10 A"));
    assert!(why("J2").contains("Life = 50000 h at 40 °C"));
    assert!(why("U2").contains("not for programs"));
    assert!(why("M1").contains("very long"));
    assert!(why("M2").contains("Life = 1000 h"));
    let text = own.csv(&Habits::default());
    for name in ["K1", "J2", "U2", "M1"] {
        assert!(text.lines().any(|l| l.starts_with(&format!("\"{name}\"")) && l.contains("not known")), "{text}");
        assert!(age(&own, name).until(&Habits::default()).is_none());
    }
}

/// What the page asks for can be read, and what stands in the wrong place is refused.
#[test]
fn examples_can_be_read() {
    use Wears::*;
    for wears in [Capacitor, Contacts, Fan, Motor, Filament, Light, Accumulator, Cell, Memory, Plug, Button, Knob, Other] {
        for (field, example) in wears.fields() {
            let first = example.split(", ").next().unwrap();
            assert!(wears.reads(field, first), "{wears:?} {field} {first}");
        }
        assert!(!wears.reads("Life", "long") && wears.reads("Used", "3 a week") && !wears.reads("Used", "often"));
        assert!(wears.fields().iter().filter(|f| f.0 != "Switches").all(|f| wears.asks().contains(f.0)), "{wears:?}");
    }
    assert!(!Contacts.reads("Life", "100000"), "at how many amperes?");
}

fn worn(t: &Table, part: u32) -> Worn {
    *t.live.worn().iter().find(|w| w.part == part).unwrap()
}

/// The button bounces, and the contacts don't follow that.
#[test]
fn the_running_board_counts_a_relay() {
    let button = two("Button_Switch_SMD:SW_Push_4x4mm", "SW1", "Push", "+12V", "/COIL");
    let mut t = Table::new(&[plug("12V"), relay("SRD-12VDC-SL-C", "/COIL", &[]), resistor("R1", "1k", "/WORK", "GND"), button]);
    t.run(0.02);
    let hand = t.live.hands().iter().position(|h| h.part == Some(3)).unwrap();
    assert_eq!(worn(&t, 1).count, 0);
    for k in 1..=3 {
        for on in [1.0, 0.0] {
            t.live.set(hand, on);
            t.run(0.02);
        }
        assert_eq!(worn(&t, 1).count, k);
    }
}

/// A program that writes the same byte of the EEPROM as soon as the one before is done. The sheet of the
/// ATmega328P has 3.4 ms for each.
#[test]
fn the_running_board_counts_what_a_program_writes() {
    // wait: sbic EECR,EEPE; rjmp wait; ldi r16,0x55; out EEDR,r16; sbi EECR,EEMPE; sbi EECR,EEPE; rjmp wait
    let words = [0x99F9_u16, 0xCFFE, 0xE505, 0xBD00, 0x9AFA, 0x9AF9, 0xCFF9];
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    let sum = bytes.iter().fold(bytes.len() as u8, |sum, b| sum.wrapping_add(*b));
    let hex: String = bytes.iter().map(|b| format!("{b:02X}")).collect();
    let program = format!(":{:02X}000000{hex}{:02X}\n:00000001FF\n", bytes.len(), sum.wrapping_neg());
    let pads = [("1", "/RESET", "PC6/~{RESET}"), ("7", "+5V", "VCC"), ("8", "GND", "GND"), ("20", "+5V", "AVCC"), ("22", "GND", "GND")];
    let pads = pads.map(|(n, net, pin)| (n, net, pin, if net == "/RESET" { "bidirectional" } else { "power_in" }));
    let mut t = Table::new(&[
        plug("5V"),
        part("Package_DIP:DIP-28_W7.62mm", "U1", "ATmega328P-PU", &pads),
        capacitor("C1", "100nF", "+5V"),
        resistor("R1", "10k", "+5V", "/RESET"),
    ]);
    t.live.load(1, &read_firmware(program.as_bytes()).unwrap()).unwrap();
    // Until it has begun.
    t.run(0.1);
    let before = worn(&t, 1).count;
    t.run(0.34);
    let after = worn(&t, 1);
    assert!((99..=101).contains(&(after.count - before)), "{before} and {after:?}");
    assert_eq!(after.places, 1);
}
