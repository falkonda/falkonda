//! Boards that are switched on in several ways, unplugged, and plugged in again. Each known fault here is one
//! that somebody has met on a real board; its source stands at the test.

mod common;

use common::{board, part, two};
use ecad_bench::{About, Bench, Cycles, Scene, Settings, Weight};
use ecad_intent::Intent;
use ecad_roles::Roles;
use ecad_rules::{NoShapes, Rules};

fn cycles(parts: &[String]) -> Cycles {
    let board = board(parts);
    let roles = Roles::of(&board);
    let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
    let bench = Bench::new(&board, &roles, &intent, &Settings::default());
    let out = bench.cycles(&|_, _| true).unwrap();
    for p in &out.played {
        println!("{:?} {} points", p.scene, p.times.len());
    }
    for s in &out.supplies {
        println!("  {} rest {:.2} up {:?} peak {:.2} dip {:.2} empty {:?}", out.name(s.net), s.rest, s.up, s.peak, s.dip, s.empty);
    }
    for f in &out.finds {
        println!("- {:?} {:?} {:?}\n    {}\n    {}", f.weight, f.about, f.scenes, f.text, f.cure);
    }
    out.fine.iter().for_each(|f| println!("+ {f}"));
    println!("failed {:?} gap {}", out.failed, out.gap);
    out
}

fn has(c: &Cycles, about: About) -> bool {
    c.finds.iter().any(|f| f.about == about)
}

fn cap(name: &str, value: &str, lib: &str, net: &str) -> String {
    two(&format!("Capacitor:{lib}"), name, value, net, "GND")
}

fn resistor(name: &str, value: &str, a: &str, b: &str) -> String {
    two("Resistor_SMD:R_0603", name, value, a, b)
}

fn jack(volts: &str, net: &str) -> String {
    two("Connector_BarrelJack:BarrelJack", "J1", volts, net, "GND")
}

fn linear(name: &str, input: &str, output: &str) -> String {
    let pads = [("1", "GND", "GND", "power_in"), ("2", output, "VO", "power_out"), ("3", input, "VI", "power_in")];
    part("Package_TO_SOT_SMD:SOT-223-3", name, "AMS1117-3.3", &pads)
}

fn esp32(enable: &str) -> String {
    let pads = [("1", "GND", "GND", "power_in"), ("2", "+3V3", "VDD", "power_in"), ("3", enable, "EN", "input"), ("35", "/TXD0", "TXD0/IO1", "bidirectional"), ("34", "/RXD0", "RXD0/IO3", "bidirectional")];
    part("RF_Module:ESP32-WROOM-32", "U2", "ESP32-WROOM-32", &pads)
}

/// An ESP32 whose EN hangs right on its supply. Espressif asks for 10 kΩ and 1 µF there, and for a reset chip if
/// the supply is slow: https://docs.espressif.com/projects/esp-hardware-design-guidelines/en/latest/esp32/schematic-checklist.html.
/// Users met it in https://esp32.com/viewtopic.php?p=134142, "does not always reset on power-up".
#[test]
fn an_esp32_that_is_let_go_too_early() {
    let of = |rest: &[String]| {
        let mut all = vec![jack("5V", "+5V"), linear("U1", "+5V", "+3V3"), cap("C1", "10uF", "C_0805", "+5V"), cap("C2", "22uF", "C_0805", "+3V3"), esp32("/EN")];
        all.extend(rest.iter().cloned());
        cycles(&all)
    };
    let bare = of(&[resistor("R1", "10k", "+3V3", "/EN")]);
    assert!(bare.finds.iter().any(|f| f.about == About::Early && f.scenes.contains(&Scene::Quick)));
    let good = of(&[resistor("R1", "10k", "+3V3", "/EN"), cap("C3", "1uF", "C_0603", "/EN")]);
    assert!(!good.finds.iter().any(|f| f.about == About::Early && f.scenes.contains(&Scene::Quick)));
}

/// 12 V over leads of 36 inches on 10 µF of ceramic, at a regulator for less than 24 V: Pololu measured almost 40 V
/// there, https://www.pololu.com/docs/0J16/all, and 100 µF of the usual kind beside it as the cure.
#[test]
fn a_live_cable_that_kills_a_regulator() {
    let of = |rest: &[String]| {
        let pads = [("1", "GND", "GND", "power_in"), ("2", "+3V3", "VO", "power_out"), ("3", "+12V", "VI", "power_in")];
        let regulator = part("Package_TO_SOT_SMD:SOT-223-3", "U1", "NCP1117-3.3", &pads);
        let mut all = vec![jack("12V", "+12V"), regulator, cap("C1", "10uF", "C_1206", "+12V"), cap("C2", "22uF", "C_0805", "+3V3"), esp32("/EN")];
        all.push(resistor("R1", "10k", "+3V3", "/EN"));
        all.push(cap("C3", "1uF", "C_0603", "/EN"));
        all.extend(rest.iter().cloned());
        cycles(&all)
    };
    let bare = of(&[]);
    assert!(bare.finds.iter().any(|f| f.about == About::Jump && f.weight == Weight::Bad));
    let peak = bare.supplies.iter().find(|s| bare.name(s.net) == "+12V").unwrap();
    println!("{peak:?}");
    let good = of(&[cap("C4", "100uF", "CP_Elec_6.3x7.7", "+12V")]);
    assert!(!has(&good, About::Jump));
}

fn display(net: &str) -> String {
    let pads = [("1", "GND", "VSS", "power_in"), ("2", net, "VDD", "power_in"), ("3", "/VO", "VO", "input"), ("4", "/RS", "RS", "input"), ("5", "GND", "R/W", "input"), ("6", "/E", "E", "input"),
        ("11", "/D4", "D4", "bidirectional"), ("12", "/D5", "D5", "bidirectional"), ("13", "/D6", "D6", "bidirectional"), ("14", "/D7", "D7", "bidirectional")];
    part("Display:WC1602A", "DS1", "WC1602A", &pads)
}

fn avr(net: &str, rx: &str) -> String {
    let pads = [("7", net, "VCC", "power_in"), ("8", "GND", "GND", "power_in"), ("2", rx, "PD0/RXD", "bidirectional"), ("3", "/TX", "PD1/TXD", "bidirectional"), ("1", "/RESET", "~{RESET}/PC6", "bidirectional"),
        ("4", "/RS", "PD2", "bidirectional"), ("5", "/E", "PD3", "bidirectional"), ("9", "/X1", "PB6", "bidirectional")];
    part("Package_DIP:DIP-28_W7.62mm", "U3", "ATmega328P", &pads)
}

/// A display of letters that shows blocks after a quick off and on: its own reset asks for less than 0.2 V for 1 ms,
/// and for a rise within 10 ms. Hitachi, HD44780U, figure 30. An ATmega beside it hangs in the same way while its
/// brown-out reset is off, as it is in new chips: Microchip, ATmega328PB, tables 34-7 and 34-8.
#[test]
fn a_display_and_an_atmega_that_do_not_start_anew() {
    let all = |rest: &[String]| {
        let mut all = vec![jack("5V", "+5V"), cap("C1", "470uF", "CP_Radial_D8.0mm_P3.50mm", "+5V"), cap("C2", "100nF", "C_0603", "+5V"), display("+5V"), avr("+5V", "/RX"), resistor("R1", "10k", "+5V", "/RESET")];
        all.extend(rest.iter().cloned());
        cycles(&all)
    };
    let bare = all(&[]);
    let stuck = |c: &Cycles| c.finds.iter().filter(|f| f.about == About::Stuck).count();
    assert_eq!(stuck(&bare), 2);
    assert!(bare.finds.iter().any(|f| f.about == About::Order && f.scenes == [Scene::Slow]));
    // Something that empties it at once.
    assert_eq!(stuck(&all(&[resistor("R9", "22", "+5V", "GND")])), 0);
}

/// A card that stays awake after a short break, as its supply doesn't get below 0.5 V. Swissbit, AN2111, 2.1.
#[test]
fn a_memory_card_that_is_not_reset() {
    let pads = [("1", "/D2", "DAT2", "bidirectional"), ("2", "/CS", "DAT3/CD", "bidirectional"), ("3", "/MOSI", "CMD", "input"), ("4", "+3V3", "VDD", "power_in"), ("5", "/SCK", "CLK", "input"), ("6", "GND", "VSS", "power_in"), ("7", "/MISO", "DAT0", "bidirectional")];
    let card = part("Connector_Card:microSD_HC_Hirose", "J2", "Micro_SD_Card", &pads);
    let c = cycles(&[jack("5V", "+5V"), linear("U1", "+5V", "+3V3"), cap("C1", "10uF", "C_0805", "+5V"), cap("C2", "220uF", "CP_Elec_6.3x7.7", "+3V3"), card, esp32("/EN"), resistor("R1", "10k", "+3V3", "/EN"), cap("C3", "1uF", "C_0603", "/EN")]);
    assert!(c.finds.iter().any(|f| f.about == About::Stuck && f.text.contains("Micro_SD_Card")));
}

/// An ATmega that runs from the line of a serial adapter while it has no supply:
/// https://forum.pololu.com/t/pgm03-connecting-tx-causes-chip-to-power-up/3108. The cure there is a resistor in series.
#[test]
fn a_chip_that_is_fed_by_a_serial_adapter() {
    let of = |rx: &str, rest: &[String]| {
        let header = part("Connector_PinHeader:PinHeader_1x03", "J5", "SERIAL", &[("1", "GND", "Pin_1", "passive"), ("2", "/RXI", "Pin_2", "passive"), ("3", "/TX", "Pin_3", "passive")]);
        let mut all = vec![jack("5V", "+5V"), cap("C1", "10uF", "C_0805", "+5V"), avr("+5V", rx), resistor("R1", "10k", "+5V", "/RESET"), header];
        all.extend(rest.iter().cloned());
        cycles(&all)
    };
    let bare = of("/RXI", &[]);
    let fed = bare.finds.iter().find(|f| f.about == About::Fed).expect("it is fed");
    assert!(fed.text.contains("may run without a supply"));
    let good = of("/RXD", &[resistor("R2", "4.7k", "/RXI", "/RXD")]);
    assert!(!good.finds.iter().any(|f| f.about == About::Fed && f.text.contains("9.8")));
}

/// A processor with a battery beside a converter for USB that only has a supply while USB is plugged in: the line that
/// it sends on feeds the converter, https://forum.arduino.cc/t/phantom-power-between-two-arduino-boards/1069070.
#[test]
fn a_usb_chip_that_is_fed_by_a_processor_on_battery() {
    let usb = part("Connector_USB:USB_C_Receptacle", "J1", "USB_C_Receptacle", &[("A4", "VBUS", "VBUS", "power_in"), ("A1", "GND", "GND", "power_in"), ("A6", "/D+", "D+", "bidirectional"), ("A7", "/D-", "D-", "bidirectional"), ("A5", "/CC1", "CC1", "bidirectional")]);
    let bridge = part("Package_SO:SOP-16", "U4", "CH340C", &[("16", "VBUS", "VCC", "power_in"), ("1", "GND", "GND", "power_in"), ("2", "/RX", "TXD", "output"), ("3", "/TX", "RXD", "input"), ("5", "/D+", "UD+", "bidirectional"), ("6", "/D-", "UD-", "bidirectional"), ("4", "/V3", "V3", "passive")]);
    let battery = two("Battery:BatteryHolder_Keystone_1042_1x18650", "BT1", "3xAA 4.5V", "+4V5", "GND");
    let c = cycles(&[usb, bridge, battery, avr("+4V5", "/RX"), cap("C1", "10uF", "C_0805", "+4V5"), cap("C2", "4.7uF", "C_0805", "VBUS"), resistor("R1", "10k", "+4V5", "/RESET"), resistor("R2", "5.1k", "/CC1", "GND")]);
    let is_it = |f: &&ecad_bench::Find| f.about == About::Fed && f.text.starts_with("With only BT1") && f.text.contains("U4 (CH340C) has no supply");
    assert!(c.finds.iter().any(|f| is_it(&f)));
}

/// A memory of DDR4 whose VPP comes after its VDD, which Samsung's sheet (1.3.1) never allows.
#[test]
fn supplies_in_the_wrong_order() {
    let memory = part("Package_BGA:FBGA-96", "U7", "MT40A512M16", &[("B1", "+2V5", "VPP", "power_in"), ("B3", "+1V2", "VDD", "power_in"), ("A2", "GND", "VSS", "power_in"), ("P1", "/RST", "~{RESET}", "input"), ("K7", "/CK", "CK_t", "input"), ("K8", "/CKN", "CK_c", "input")]);
    let of = |name: &str, out: &str, volts: &str| part("Package_TO_SOT_SMD:SOT-223-3", name, volts, &[("1", "GND", "GND", "power_in"), ("2", out, "VO", "power_out"), ("3", "+5V", "VI", "power_in")]);
    let c = cycles(&[jack("5V", "+5V"), cap("C0", "10uF", "C_0805", "+5V"), of("U1", "+2V5", "AMS1117-2.5"), of("U2", "+1V2", "AMS1117-1.2"), cap("C1", "1000uF", "CP_Radial_D10.0mm_P5.00mm", "+2V5"), cap("C2", "10uF", "C_0805", "+1V2"), memory]);
    assert!(c.finds.iter().any(|f| f.about == About::Order && f.weight == Weight::Bad));
}
