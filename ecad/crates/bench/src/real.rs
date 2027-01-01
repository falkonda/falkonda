//! The processors of a board and where a cable reaches them, for the way onto the real board.

use crate::view::{View, is_called};
use ecad_board::{Board, NetId};
use ecad_intent::Intent;
use ecad_mcu::{Chip, Leg};
use ecad_roles::{Kind, PadRef, Roles};
use std::collections::HashMap;

/// A processor that can take a program.
#[derive(Clone, Debug)]
pub struct Mounted {
    pub part: u32,
    /// Its name on the board, such as `U1`.
    pub name: String,
    pub chip: Chip,
    /// Cycles per second of its quartz, if it has one.
    pub quartz: Option<f64>,
    /// The net of each of its pins that is connected, by the number of the pin.
    pub nets: HashMap<usize, NetId>,
    /// What a probe or an adapter is wired to.
    pub leads: Vec<Lead>,
}

/// One wire that a cable needs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Lead {
    /// As probes and adapters call it.
    pub says: &'static str,
    /// Where it is for: a probe, more for JTAG, a programmer or a serial port.
    pub of: Cable,
    /// The pad of the chip.
    pub pad: PadRef,
    /// Connectors and test points on the same net, the best first.
    pub at: Vec<PadRef>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cable {
    Swd,
    Jtag,
    Serial,
    Programmer,
    All,
}

/// Cycles per second of what stands on a quartz. Written as 16 it means MHz, and so does 16mhz.
pub(crate) fn rate_of(value: &str) -> Option<f64> {
    ecad_roles::value::number(value).map(|r| match r {
        ..1.0 => r * 1e9,
        1.0..100.0 => r * 1e6,
        _ => r,
    })
}

/// What is wired for each chip: the pins by their name on the chip, or else what its pad is called.
fn leads(chip: &Chip) -> Vec<(&'static str, Cable, &'static str)> {
    use Cable::*;
    match chip {
        Chip::Stm32(_) => vec![
            ("SWDIO", Swd, "PA13"),
            ("SWCLK", Swd, "PA14"),
            ("TMS", Jtag, "PA13"),
            ("TCK", Jtag, "PA14"),
            ("TDI", Jtag, "PA15"),
            ("TDO", Jtag, "PB3"),
            ("RX of the adapter", Serial, "PA9"),
            ("TX of the adapter", Serial, "PA10"),
            ("Reset", All, "NRST"),
            ("BOOT0", Serial, "BOOT0"),
        ],
        Chip::Nrf(_) => vec![("SWDIO", Swd, "SWDIO"), ("SWCLK", Swd, "SWDCLK"), ("Reset", Swd, "RESET")],
        Chip::Pico => vec![("SWDIO", Swd, "SWD"), ("SWCLK", Swd, "SWCLK"), ("Reset", Swd, "RUN")],
        Chip::Avr(_) => vec![
            ("RX of the adapter", Serial, "PD1"),
            ("TX of the adapter", Serial, "PD0"),
            ("DTR, through 100 nF", Serial, "PC6"),
            ("Pin 10 of the Arduino (RESET)", Programmer, "PC6"),
            ("Pin 11 (MOSI)", Programmer, "PB3"),
            ("Pin 12 (MISO)", Programmer, "PB4"),
            ("Pin 13 (SCK)", Programmer, "PB5"),
        ],
        Chip::Esp(_) => vec![("RX of the adapter", Serial, "TXD0"), ("TX of the adapter", Serial, "RXD0"), ("Reset", Serial, "EN")],
    }
}

/// The processors of a board whose program can be written.
pub fn mounted(board: &Board, roles: &Roles, intent: &Intent) -> Vec<Mounted> {
    let v = View { board, roles, intent, kinds: &[], returns: &[] };
    let all = (0..roles.parts.len() as u32).filter_map(|part| Some((part, v.processor(part)?)));
    all.filter(|(part, _)| v.part_kind(*part) == Kind::Chip || v.ready(*part).is_some())
        .map(|(part, chip)| {
            let pads = v.by_number(part);
            let ready = v.ready(part);
            let legs: Vec<(PadRef, Leg)> = pads.iter().filter_map(|r| Some((*r, v.leg(chip, *r, pads.len())?))).collect();
            let mut nets = HashMap::new();
            for (r, leg) in &legs {
                if let Leg::Pin(pin) = leg
                    && v.net(*r) != NetId::NONE
                {
                    nets.entry(*pin).or_insert(v.net(*r));
                }
            }
            let quartz = |r: &PadRef| v.on(v.net(*r)).iter().map(|o| o.part).find(|p| v.part_kind(*p) == Kind::Crystal);
            let own = legs.iter().filter(|(_, l)| chip.is_for_quartz(*l)).find_map(|(r, _)| quartz(r));
            let quartz = own.map(|p| {
                let (least, most) = chip.facts().quartz;
                rate_of(v.footprint(p).value()).filter(|r| (least..=most).contains(r)).unwrap_or(chip.facts().usual)
            });
            let find = |pin: &str| {
                let wanted = chip.leg(pin);
                let by_leg = || legs.iter().find(|l| Some(l.1) == wanted).map(|l| l.0);
                let by_name = || pads.iter().copied().find(|r| is_called(&v.pin(*r), &[pin]) || v.pin(*r) == pin);
                by_name().or_else(by_leg)
            };
            let lead = |(says, of, pin): (&'static str, Cable, &str)| {
                let pad = find(pin).or_else(|| if pin == "SWDCLK" { find("SWCLK") } else if pin == "SWD" { find("SWDIO") } else { None })?;
                let mut at: Vec<PadRef> = match v.net(pad) {
                    NetId::NONE => Vec::new(),
                    net => v.on(net).iter().copied().filter(|o| o.part != part && matches!(v.part_kind(o.part), Kind::Connector | Kind::TestPoint)).collect(),
                };
                at.sort_by_key(|o| v.part_kind(o.part) != Kind::Connector);
                Some(Lead { says, of, pad, at })
            };
            Mounted {
                part,
                name: v.part(part).reference.clone(),
                chip,
                quartz: quartz.or(ready.map(|r| r.quartz())),
                nets,
                leads: leads(&chip).into_iter().filter_map(lead).collect(),
            }
        })
        .collect()
}
