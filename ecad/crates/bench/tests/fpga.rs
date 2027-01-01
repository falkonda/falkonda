//! A board with an iCE40UP5K that loads its design from the flash beside it. The design is that of the tests of
//! `ecad-fpga`, `small/small.v`: lamps, a button, a colour lamp and a serial line with 115200 bits a second.

mod common;
#[path = "common/table.rs"]
mod table;

use common::{part, two};
use ecad_bench::{Doing, Touch, read_firmware};
use std::io::Read;
use table::{Table, close, period, resistor};

const DESIGN: &[u8] = include_bytes!("../../fpga/tests/small/small.bin.gz");
/// What is before a clock: it takes the design in, and begins with 49 more ticks.
const LOADED: f64 = 0.12;

fn board() -> Table {
    Table::new(&[
        two("Connector_BarrelJack:BarrelJack", "J1", "3.3V", "+3.3V", "GND"),
        two("Connector_BarrelJack:BarrelJack", "J2", "1.2V", "+1.2V", "GND"),
        part(
            "Package_DFN_QFN:QFN-48-1EP_7x7mm_P0.5mm_EP5.3x5.3mm",
            "U1",
            "ICE40UP5K-SG48ITR",
            &[
                ("1", "+3.3V", "VCCIO_2", "power_in"),
                ("5", "+1.2V", "VCC", "power_in"),
                ("6", "/RX", "IOB_13b", "bidirectional"),
                ("7", "/DONE", "CDONE", "open_collector"),
                ("8", "/RESET", "~{CRESET_B}", "input"),
                ("9", "/TX", "IOB_16a", "bidirectional"),
                ("10", "/BUTTON", "IOB_18a", "bidirectional"),
                ("11", "/RED", "IOB_20a", "bidirectional"),
                ("14", "/SO", "IOB_32a_SPI_SO", "bidirectional"),
                ("15", "/SCK", "IOB_34a_SPI_SCK", "bidirectional"),
                ("16", "/SS", "IOB_35b_SPI_SS", "bidirectional"),
                ("17", "/SI", "IOB_33b_SPI_SI", "bidirectional"),
                ("22", "+3.3V", "SPI_VCCIO1", "power_in"),
                ("24", "+3.3V", "VPP_2V5", "power_in"),
                ("29", "+1.2V", "VCCPLL", "power_in"),
                ("30", "+1.2V", "VCC", "power_in"),
                ("33", "+3.3V", "VCCIO_0", "power_in"),
                ("35", "/CLOCK", "IOT_46b_G0", "bidirectional"),
                ("37", "/GREEN", "IOT_45a_G1", "bidirectional"),
                ("39", "/LIT0", "RGB0", "open_collector"),
                ("40", "/LIT1", "RGB1", "open_collector"),
                ("41", "/LIT2", "RGB2", "open_collector"),
                ("49", "GND", "GND", "power_in"),
            ],
        ),
        part(
            "Package_SO:SOIC-8_5.23x5.23mm_P1.27mm",
            "U2",
            "W25Q32JVSS",
            &[
                ("1", "/SS", "~{CS}", "input"),
                ("2", "/MISO", "DO/IO_{1}", "bidirectional"),
                ("3", "+3.3V", "~{WP}/IO_{2}", "bidirectional"),
                ("4", "GND", "GND", "power_in"),
                ("5", "/SO", "DI/IO_{0}", "bidirectional"),
                ("6", "/SCK", "CLK", "input"),
                ("7", "+3.3V", "~{HOLD}/~{RESET}/IO_{3}", "bidirectional"),
                ("8", "+3.3V", "VCC", "power_in"),
            ],
        ),
        part(
            "Oscillator:Oscillator_SMD_Abracon_ASE-4Pin_3.2x2.5mm",
            "X1",
            "12MHz",
            &[
                ("1", "+3.3V", "EN", "input"),
                ("2", "GND", "GND", "power_in"),
                ("3", "/CLOCK", "OUT", "output"),
                ("4", "+3.3V", "Vdd", "power_in"),
            ],
        ),
        part(
            "Package_SO:SOIC-16_3.9x9.9mm_P1.27mm",
            "U3",
            "CH340C",
            &[
                ("1", "GND", "GND", "power_in"),
                ("2", "/RX", "TXD", "output"),
                ("3", "/TX", "RXD", "input"),
                ("4", "+3.3V", "V3", "passive"),
                ("16", "+3.3V", "VCC", "power_in"),
            ],
        ),
        // Closed on the board, as those of an iCEBreaker that lead the flash to one or the other.
        part(
            "Jumper:SolderJumper-2_P1.3mm_Bridged_Pad1.0x1.5mm",
            "JP1",
            "SolderJumper_2_Bridged",
            &[("1", "/MISO", "A", "passive"), ("2", "/SI", "B", "passive")],
        ),
        resistor("R1", "10k", "/RESET", "+3.3V"),
        resistor("R2", "10k", "/SS", "+3.3V"),
        resistor("R3", "10k", "/BUTTON", "+3.3V"),
        resistor("R6", "10k", "/DONE", "+3.3V"),
        resistor("R4", "1k", "/RED", "/A"),
        resistor("R5", "1k", "/GREEN", "/B"),
        two("LED_SMD:LED_0805", "D1", "RED", "/A", "+3.3V"),
        two("LED_SMD:LED_0805", "D2", "GREEN", "/B", "+3.3V"),
        part(
            "LED_SMD:LED_RGB_1210",
            "D3",
            "RGB",
            &[
                ("1", "/LIT0", "RK", "passive"),
                ("2", "/LIT1", "GK", "passive"),
                ("3", "/LIT2", "BK", "passive"),
                ("4", "+3.3V", "A", "passive"),
            ],
        ),
        two("Button_Switch_THT:SW_PUSH_6mm", "SW1", "Push", "/BUTTON", "GND"),
    ])
}

fn load(t: &mut Table) -> u32 {
    let mut design = Vec::new();
    flate2::read::GzDecoder::new(DESIGN).read_to_end(&mut design).unwrap();
    let part = t.live.processors()[0].part;
    t.live.load(part, &read_firmware(&design).unwrap()).unwrap();
    part
}

fn said(t: &mut Table, part: u32) -> String {
    String::from_utf8(t.live.said(part)).unwrap()
}

#[test]
fn a_design_comes_from_the_flash_and_runs() {
    let mut t = board();
    let p = &t.live.processors()[0];
    assert!(p.is_fpga && p.listens, "{p:?}");
    let part = load(&mut t);
    t.run(0.01);
    assert_eq!(t.live.processors()[0].does, Doing::Loads);
    assert!(t.volts("/DONE") < 0.5);
    t.run(LOADED);
    assert_eq!(t.live.processors()[0].does, Doing::Runs, "{:?}", t.live.processors()[0]);
    assert!(t.volts("/DONE") > 2.0);
    assert_eq!(said(&mut t, part), "Ready\n");

    // The highest of 16 bits that count 12 million times a second.
    let [up, _] = t.edges("/RED", 1.6, 0.03);
    close(period(&up), 65536.0 / 12e6, 1e-4);

    t.live.say(part, b"ok");
    t.run(0.001);
    assert_eq!(said(&mut t, part), "OK");

    let button = t.hand(Touch::Button);
    assert!(t.volts("/GREEN") > 3.0);
    t.live.set(button, 1.0);
    t.run(0.003);
    assert!(t.volts("/GREEN") < 0.5);
    // Its contacts bounce, and nothing in the design waits for that.
    let said = said(&mut t, part);
    assert!(said.ends_with("Pressed\n"), "{said}");
    t.live.set(button, 0.0);
    t.run(0.003);
    assert!(t.volts("/GREEN") > 3.0);

    // 4 mA in the mode with half of the current, an eighth of the time and for half of it.
    let d3 = t.live.lights().into_iter().filter(|l| l.amps > 1e-6).count();
    assert!(d3 >= 1, "the colour lamp shines");
}
