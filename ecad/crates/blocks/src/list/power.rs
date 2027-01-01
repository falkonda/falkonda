//! Where a board from a list gets its power: a battery with its charger, a plug for more voltage, and the diode that lets
//! USB step in.

use ecad_say::Said;
use super::plate::{Bit, Legs, Plate, To, bit, capacitor, net, resistor};
use crate::Refusal;
use crate::ready::Ready;
use ecad_schematic::Shape;

/// The supply of 5 V, seen by those who take from it.
pub const VBUS: To = To::Supply("power:VBUS");
pub const FIVE: To = To::Supply("power:+5V");
pub const PLUG: To = To::Supply("power:+VDC");
pub const CELL: To = To::Supply("power:+BATT");

fn port(name: &str, shape: Shape) -> To {
    To::Port(name.to_owned(), shape)
}

/// The resistor at PROG for a charging current in amperes, and what comes of it, from the table on page 8 of the sheet.
const CHARGE: [(f64, &str); 7] = [(0.05, "30k 1%"), (0.07, "20k 1%"), (0.13, "10k 1%"), (0.25, "5.1k 1%"), (0.3, "3.9k 1%"), (0.4, "3k 1%"), (0.58, "2k 1%")];

/// The most that is let into a battery, so that USB still has something for the rest.
pub const MOST_CHARGE: f64 = 0.3;

/// For a cell of so many milliamperes for an hour: half of it in an hour is what nearly every cell bears.
pub fn charge(cell: f64) -> (f64, &'static str) {
    let most = (cell / 2000.0).min(MOST_CHARGE);
    let fits = CHARGE.iter().rev().find(|c| c.0 <= most + 1e-9);
    *fits.unwrap_or(&CHARGE[0])
}

pub fn schottky(why: &str) -> Bit {
    bit("Diode:MBR1020VL", "MBR1020VL", "Diode_SMD:D_SOD-123F", "Schottky diode", why)
}

/// A battery that is charged from `from`, and takes over when that is gone.
pub fn battery(from: To, cell: f64, legs: &Legs) -> Result<Ready, Refusal> {
    let (amps, prog) = charge(cell);
    let mut p = Plate::new(legs);
    let why = format!("charges the cell with {:.0} mA up to 4.2 V, then stops (Top Power TP4056X data sheet, pages 3, 6 and 8)", 1e3 * amps);
    p.chip(&bit("Battery_Management:TP4056-42-ESOP8", "TP4056-42-ESOP8", "Package_SO:SOIC-8-1EP_3.9x4.9mm_P1.27mm_EP2.29x3mm_ThermalVias", "Charger", &why), &[
        ("4", from.clone()), ("8", from.clone()), ("3 9", To::Ground), ("1", To::Ground), ("2", net("PROG")), ("5", CELL), ("6", net("FULL")), ("7", net("CHARGING")),
    ])?;
    let plug = bit(
        "Connector:Conn_01x02_Pin", "Battery", "Connector_JST:JST_PH_S2B-PH-K_1x02_P2.00mm_Horizontal", "Plug of the battery",
        "takes a lithium cell of 3.7 V with a JST PH plug. Look at plus and minus first, as some makers swap them",
    );
    p.chip(&plug, &[("1", net("CELL+")), ("2", To::Ground)])?;
    let guard = "keeps a battery that is plugged in the wrong way round from the board, while no cable is plugged in";
    p.chip(&pmos("Guard of the battery", guard), &[("1", net("GUARD")), ("2", CELL), ("3", net("CELL+"))])?;
    let over = "lets the battery take over when the cable is gone: its gate falls with 5 V. The same way as on Adafruit's Feather boards";
    p.chip(&pmos("Switch-over", over), &[("1", from.clone()), ("2", net("VSYS")), ("3", CELL)])?;
    p.next_row();
    p.head("Charger");
    p.stores(&from, &[("10uF 16V X5R", "steadies the input of the charger")])?;
    p.stores(&CELL, &[("10uF 10V X5R", "keeps the charger steady, also without a battery")])?;
    let why = format!("sets {:.0} mA, right for cells of {:.0} mAh and more", 1e3 * amps, (2000.0 * amps).max(100.0));
    p.hang(net("PROG"), vec![(resistor(prog, "Charging current", &why), To::Ground)])?;
    for (colour, role, line, why) in [("red", "Lamp: charging", "CHARGING", "lights while the battery is charged"), ("green", "Lamp: full", "FULL", "lights when the battery is full")] {
        let limit = "gives the lamp its current, as in the data sheet of the charger, page 3";
        p.hang(from.clone(), vec![(resistor("1k", "Lamp resistor", limit), To::Open), (bit("Device:LED", colour, "LED_SMD:LED_0603_1608Metric", role, why), net(line))])?;
    }
    p.next_row();
    p.head("Cable or battery");
    p.hang(from.clone(), vec![(schottky("lets the cable feed the board, and nothing back into the cable"), To::Both("VSYS".into(), Shape::Output)),
        (capacitor("10uF 16V X5R", "Switch-over capacitor", "carries the board while the switch turns"), To::Ground)])?;
    p.hang(from, vec![(resistor("4.7k", "Gate resistor", "empties 5 V quickly when the cable is pulled, so that the battery takes over at once"), To::Ground)])?;
    p.hang(net("GUARD"), vec![(resistor("10k", "Gate resistor", "turns the guard on"), To::Ground)])?;
    p.head("Voltage of the battery");
    let half = "halves the voltage of the battery, so that the processor can measure it. Both take 20 uA";
    p.hang(CELL, vec![
        (resistor("100k 1%", "Divider", half), port("BATTERY", Shape::Output)),
        (resistor("100k 1%", "Divider", half), To::Ground),
    ])?;
    p.hang(net("BATTERY"), vec![(capacitor("100nF 16V X7R", "Filter", "makes the reading calm. The makers of the processors ask for it"), To::Ground)])?;
    p.flag(net("VSYS"));
    p.flag(net("CELL+"));
    let below = p.below();
    let check = vec![
        Said::same("Take a cell with a protection circuit in it (most with a plug have one). The charger stops when it is full, but nothing here turns the board off when the cell is empty."),
        Said::same("The charger does not feel how warm the cell is. Don't charge below 0 °C or above 45 °C."),
        Said::same("While a cable is plugged in, a battery that is the wrong way round is not kept off."),
    ];
    let summary = format!("Battery with charger: {:.0} mA from USB, the board runs from the cable while there is one", 1e3 * amps);
    Ok(Ready::new(Said::same("Battery"), Said::name(summary), check, p.d, below))
}

fn pmos(role: &'static str, why: &str) -> Bit {
    let why = format!("{why}. 0.12 ohm at 2.5 V (onsemi NTR4101P, Rev. 13, page 2)");
    bit("Transistor_FET:Q_PMOS_GSD", "NTR4101P", "Package_TO_SOT_SMD:SOT-23", role, &why)
}

/// A screw terminal for 7 to 24 V.
pub fn plug(legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let why = "takes 7 to 24 V from a power supply or a 12 V battery";
    p.chip(&bit("Connector:Screw_Terminal_01x02", "7-24V", "TerminalBlock_Phoenix:TerminalBlock_Phoenix_MKDS-3-2-5.08_1x02_P5.08mm_Horizontal", "Power input", why), &[
        ("1", net("INPUT")), ("2", To::Ground),
    ])?;
    p.head("Wrong way round, and jumps when it is plugged in");
    let wrong = "keeps plus and minus from being swapped, and loses half a volt";
    p.hang(net("INPUT"), vec![(bit("Diode:SS34", "SS34", "Diode_SMD:D_SMA", "Polarity diode", wrong), PLUG)])?;
    let jump = "takes the jump away that comes when a live cable is plugged in. One with a liquid inside, as ceramic ones let it ring";
    p.hang(PLUG, vec![(bit("Device:C_Polarized", "100uF 35V", "Capacitor_SMD:CP_Elec_8x10", "Input capacitor", jump), To::Ground)])?;
    let spike = "takes short jumps above 27 V away, such as those from a car or a long cable";
    p.hang(PLUG, vec![(Bit { top: "1", ..bit("Diode:SMAJ24A", "SMAJ24A", "Diode_SMD:D_SMA", "Surge diode", spike) }, To::Ground)])?;
    p.flag(PLUG);
    let below = p.below();
    let check = vec![Said::same("The plug has no fuse. The power supply should have a limit, as nearly all with a plug do; put a fuse into the cable of a car or lead battery.")];
    Ok(Ready::new(Said::same("Power plug"), Said::same("Power input: 7 to 24 V, kept from the wrong way round"), check, p.d, below))
}

/// Lets USB feed 5 V while the plug has nothing.
pub fn usb_diode(legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    p.head("USB or plug");
    let why = "lets USB feed the board while nothing is at the plug, and keeps the plug from feeding the computer";
    p.hang(VBUS, vec![(schottky(why), FIVE)])?;
    p.hang(FIVE, vec![(capacitor("10uF 16V X5R", "Capacitor", "steadies 5 V"), To::Ground)])?;
    let below = p.below();
    Ok(Ready::new(Said::same("USB or plug"), Said::same("USB takes over while nothing is at the plug"), Vec::new(), p.d, below))
}
