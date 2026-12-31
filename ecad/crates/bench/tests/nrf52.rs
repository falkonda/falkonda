//! Boards with an nRF52840. Its program is that of the tests of `ecad-mcu`: a wave of 1 kHz, a quarter of it high,
//! at P0.13, and answers to the letters that it hears.

mod common;
#[path = "common/table.rs"]
mod table;

use common::{part, two};
use ecad_bench::{Doing, Touch, read_firmware};
use table::{Table, capacitor, close, period, plug, resistor};

const PROGRAM: &[u8] = include_bytes!("../../mcu/tests/nrf52.bin");

fn load(t: &mut Table) -> u32 {
    let part = t.live.processors()[0].part;
    t.live.load(part, &read_firmware(PROGRAM).unwrap()).unwrap();
    t.run(0.06);
    assert_eq!(t.does(), Doing::Sleeps, "until it hears something");
    assert_eq!(said(t), "ready 4\r\n");
    part
}

fn said(t: &mut Table) -> String {
    let part = t.live.processors()[0].part;
    String::from_utf8(t.live.said(part)).unwrap()
}

/// What the converter finds at P0.02 and in the supply, in volts.
fn measured(t: &mut Table) -> [f64; 2] {
    let part = t.live.processors()[0].part;
    t.live.say(part, b"a");
    t.run(0.005);
    let said = said(t);
    let mut counts = said.split(' ').map(|w| w.trim().parse::<f64>().unwrap());
    [(); 2].map(|()| counts.next().unwrap() * 3.6 / 4096.0)
}

impl Table {
    fn does(&self) -> Doing {
        self.live.processors()[0].does.clone()
    }
}

#[test]
fn a_chip_blinks_writes_and_reads() {
    let mut t = Table::new(&[
        plug("3.3V"),
        part(
            "Package_DFN_QFN:Nordic_AQFN-73-1EP_7x7mm_P0.5mm",
            "U1",
            "nRF52840",
            &[
                ("B1", "+3.3V", "VDD", "power_in"),
                ("AD23", "+3.3V", "VDD", "passive"),
                ("Y2", "+3.3V", "VDDH", "power_in"),
                ("74", "GND", "VSS", "power_in"),
                ("B24", "/X1", "XC1", "input"),
                ("A23", "/X2", "XC2", "output"),
                ("AC13", "/RESET", "P0.18/~{RESET}", "bidirectional"),
                ("A12", "/TURN", "P0.02/AIN0", "bidirectional"),
                ("AD8", "/LAMP", "P0.13", "bidirectional"),
                ("K2", "/TX", "P0.06", "bidirectional"),
                ("N1", "/RX", "P0.08", "bidirectional"),
                ("T2", "/BUTTON", "P0.11/TRACEDATA2", "bidirectional"),
            ],
        ),
        two("Crystal:Crystal_SMD_2016-4Pin_2.0x1.6mm", "Y1", "32MHz", "/X1", "/X2"),
        resistor("R1", "1k", "/LAMP", "/A"),
        two("LED_SMD:LED_0805", "D1", "red", "GND", "/A"),
        two("Button_Switch_THT:SW_PUSH_6mm", "SW1", "Reset", "/RESET", "GND"),
        part(
            "Potentiometer_THT:Potentiometer_Bourns_3386P_Vertical",
            "RV1",
            "10k",
            &[
                ("1", "GND", "1", "passive"),
                ("2", "/TURN", "2", "passive"),
                ("3", "+3.3V", "3", "passive"),
            ],
        ),
    ]);
    load(&mut t);
    assert_eq!(t.live.processors()[0].hertz, 64e6);
    let [up, down] = t.edges("/LAMP", 1.0, 0.02);
    close(period(&up), 1e-3, 1e-6);
    close(down.iter().find(|d| **d > up[0]).unwrap() - up[0], 250e-6, 1e-3);
    let knob = t.hand(Touch::Knob);
    for turn in [0.2, 0.8] {
        t.live.set(knob, turn);
        t.run(0.001);
        let [pin, supply] = measured(&mut t);
        assert!((pin - t.volts("/TURN")).abs() < 2e-3, "{pin}");
        assert!((supply - t.volts("+3.3V")).abs() < 2e-3, "{supply}");
    }
    // The button at its reset begins the program again.
    let button = t.hand(Touch::Button);
    t.live.set(button, 1.0);
    t.run(0.01);
    assert_ne!(t.does(), Doing::Sleeps);
    t.live.set(button, 0.0);
    t.run(0.03);
    assert_eq!(said(&mut t), "ready 1\r\n");
}

/// An Arduino Nano 33 BLE by the numbers of its pads. Its own lamp hangs on P0.13, and A5 is P0.02.
#[test]
fn a_ready_board_blinks_writes_and_reads() {
    let numbers: Vec<String> = (1..=30).map(|n| n.to_string()).collect();
    let pads: Vec<_> = numbers
        .iter()
        .map(|n| match &**n {
            "4" | "29" => (&**n, "GND", "", "passive"),
            "17" => (&**n, "+3.3V", "", "passive"),
            "16" => (&**n, "/WAVE", "", "passive"),
            "24" => (&**n, "/HALF", "", "passive"),
            _ => (&**n, "", "", "passive"),
        })
        .collect();
    let mut t = Table::new(&[
        part("Module:Arduino_Nano", "U1", "Arduino_Nano_33_BLE", &pads),
        resistor("R1", "10k", "/HALF", "+3.3V"),
        resistor("R2", "10k", "/HALF", "GND"),
        resistor("R3", "100k", "/WAVE", "GND"),
    ]);
    let part = load(&mut t);
    close(t.volts("+3.3V"), 3.3, 0.01);
    let [up, _] = t.edges("/WAVE", 1.6, 0.01);
    close(period(&up), 1e-3, 1e-6);
    let [pin, supply] = measured(&mut t);
    close(pin, t.volts("/HALF"), 2e-3);
    close(supply, 3.3, 0.01);
    // A quarter of the time 1.4 V over a thousand ohms and its transistor.
    let lights = t.live.lights();
    let own = lights.iter().find(|l| l.part == part && l.amps > 1e-6 && l.colour[2] < 100).unwrap();
    assert!((0.2e-3..0.5e-3).contains(&own.amps), "{}", own.amps);
}

/// With a USB socket: 5 V at its own pin for them, and a regulator for the rest. A computer is at the other end.
#[test]
fn a_chip_with_usb_stands_on_its_lower_supply() {
    let mut t = Table::new(&[
        part(
            "Connector_USB:USB_Micro-B",
            "J1",
            "USB_B_Micro",
            &[
                ("1", "+5V", "VBUS", "power_out"),
                ("2", "/D-", "D-", "bidirectional"),
                ("3", "/D+", "D+", "bidirectional"),
                ("5", "GND", "GND", "power_out"),
            ],
        ),
        part(
            "Package_TO_SOT_SMD:SOT-223-3_TabPin2",
            "U2",
            "AMS1117-3.3",
            &[("1", "GND", "GND", "power_in"), ("2", "+3.3V", "VO", "power_out"), ("3", "+5V", "VI", "power_in")],
        ),
        capacitor("C1", "10uF", "+5V"),
        capacitor("C2", "22uF", "+3.3V"),
        part(
            "Package_DFN_QFN:Nordic_AQFN-73-1EP_7x7mm_P0.5mm",
            "U1",
            "nRF52840",
            &[
                ("AD2", "+5V", "VBUS", "power_in"),
                ("AD4", "/D-", "D-", "bidirectional"),
                ("AD6", "/D+", "D+", "bidirectional"),
                ("B1", "+3.3V", "VDD", "power_in"),
                ("W1", "+3.3V", "VDD", "passive"),
                ("Y2", "+3.3V", "VDDH", "power_in"),
                ("74", "GND", "VSS", "power_in"),
                ("AC13", "", "P0.18/~{RESET}", "bidirectional"),
                ("A12", "/HALF", "P0.02/AIN0", "bidirectional"),
                ("AD8", "/LAMP", "P0.13", "bidirectional"),
                ("K2", "", "P0.06", "bidirectional"),
                ("B24", "/X1", "XC1", "input"),
                ("A23", "/X2", "XC2", "output"),
            ],
        ),
        two("Crystal:Crystal_SMD_2016-4Pin_2.0x1.6mm", "Y1", "32MHz", "/X1", "/X2"),
        resistor("R1", "10k", "/HALF", "+3.3V"),
        resistor("R2", "10k", "/HALF", "GND"),
        resistor("R3", "10k", "/LAMP", "GND"),
    ]);
    let part = load(&mut t);
    let [pin, supply] = measured(&mut t);
    close(supply, 3.3, 0.01);
    close(pin, 1.65, 0.01);
    // It opens its USB port and says so there.
    t.live.say(part, b"u");
    t.run(0.5);
    let said = said(&mut t);
    assert!(said == "usb\r\nhello\r\n", "{said}");
}
