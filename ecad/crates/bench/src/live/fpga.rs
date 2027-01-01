//! FPGAs on a running board: the clock that comes in, the flash with their design, and the serial line to a computer.

use super::Live;
use crate::view::View;
use ecad_mcu::Chip;
use ecad_roles::{Kind, PadRef};

/// What a mark says if the design didn't come from a flash.
const STRAIGHT: &str = "no flash chip that is known is at its pins, so the design went straight into it";
/// How names of oscillators begin that say their speed in another way than others.
const OSCILLATORS: [&str; 12] = ["DSC1", "DSC6", "SIT1", "SIT8", "SIT9", "ASE", "ASDM", "ASCO", "ECS-", "SG-", "KC2", "OSC"];

/// The speed in the name of an oscillator, in hertz: `12MHz`, `DSC6001CI2A-016.0000T`, `SIT8008BI-73-33E-25.000000`.
pub(crate) fn speed(names: &str) -> Option<f64> {
    let names = names.to_uppercase();
    let number = |text: &str| {
        let begin = text.rfind(|c: char| !c.is_ascii_digit() && c != '.').map_or(0, |k| k + 1);
        text[begin..].trim_matches('.').parse::<f64>().ok().filter(|n| *n > 0.0)
    };
    for (unit, by) in [("MHZ", 1e6), ("KHZ", 1e3)] {
        if let Some(n) = names.match_indices(unit).find_map(|(k, _)| number(names[..k].trim_end_matches([' ', '_', '-']))) {
            return Some(n * by);
        }
    }
    let words = || names.split(|c: char| !c.is_ascii_digit() && c != '.').filter(|w| w.contains('.'));
    let plain = words().filter_map(|w| w.trim_matches('.').parse::<f64>().ok());
    // `12M`, and `25M000`.
    let short = names.split(|c: char| !c.is_ascii_alphanumeric()).find_map(|w| {
        let (a, b) = w.split_once('M')?;
        let is_all = !a.is_empty() && (a.to_owned() + b).bytes().all(|c| c.is_ascii_digit());
        is_all.then(|| format!("{a}.{b}0").parse::<f64>().ok())?
    });
    plain.chain(short).find(|n| (1.0..800.0).contains(n)).map(|n| n * 1e6)
}

/// The clock that an oscillator gives to a pin of an FPGA all the time.
pub(super) fn beat(v: &View, chip: Chip, pad: PadRef) -> Option<f64> {
    let Chip::Fpga(_) = chip else { return None };
    v.on(v.net(pad)).iter().filter(|o| o.part != pad.part).find_map(|o| {
        let names = v.names(o.part);
        let pins = v.by_number(o.part).len();
        let is_crystal = v.part_kind(o.part) == Kind::Crystal;
        let word = names.split_whitespace().next().unwrap_or("");
        let is_called = OSCILLATORS.iter().any(|w| names.contains(w)) || word.ends_with("HZ") && number_first(word);
        (is_crystal || is_called && (3..=8).contains(&pins)).then(|| speed(&names))?
    })
}

fn number_first(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_digit())
}

/// Chips that join a serial line to USB, and the pins there by their names and numbers: the one that talks, and the
/// one that listens. Those with two lines mostly use the second one, as the first loads the flash.
type Bridge = (&'static str, &'static [(&'static str, &'static str, &'static str, &'static str)]);
const BRIDGES: [Bridge; 9] = [
    ("FT2232", &[("BDBUS0", "BDBUS1", "38", "39"), ("ADBUS0", "ADBUS1", "16", "17")]),
    ("FT4232", &[("BDBUS0", "BDBUS1", "26", "27"), ("CDBUS0", "CDBUS1", "38", "39"), ("DDBUS0", "DDBUS1", "48", "52")]),
    ("FT231", &[("TXD", "RXD", "", "")]),
    ("FT230", &[("TXD", "RXD", "", "")]),
    ("FT232", &[("TXD", "RXD", "1", "5"), ("ADBUS0", "ADBUS1", "", "")]),
    ("CP210", &[("TXD", "RXD", "", ""), ("TX", "RX", "", "")]),
    ("CH340", &[("TXD", "RXD", "2", "3")]),
    ("CH341", &[("TXD", "RXD", "", "")]),
    ("CH9102", &[("TXD", "RXD", "", "")]),
];

/// The pins of an FPGA at the serial line of such a chip: the one where the design talks, and where it listens.
pub(super) fn serial(v: &View, part: u32, pin: &dyn Fn(PadRef) -> Option<usize>) -> Option<(usize, usize)> {
    // Through a resistor or a closed jumper as well.
    let far = |from: PadRef| {
        let near = |r: PadRef| v.on(v.net(r)).iter().copied().filter(|o| o.part != r.part).collect::<Vec<_>>();
        let first = near(from);
        let through = first.iter().filter(|o| matches!(v.part_kind(o.part), Kind::Resistor | Kind::Jumper | Kind::NetTie));
        let others = through.flat_map(|o| {
            let pads = v.by_number(o.part);
            let is_plain = pads.len() == 2;
            pads.into_iter().filter(move |p| is_plain && p.pad != o.pad).flat_map(near).collect::<Vec<_>>()
        });
        let all: Vec<PadRef> = first.iter().copied().chain(others).collect();
        all.into_iter().find(|o| o.part == part).and_then(pin)
    };
    (0..v.board.footprints.len() as u32).find_map(|chip| {
        let names = v.names(chip);
        let (_, lines) = BRIDGES.iter().find(|b| names.contains(b.0))?;
        lines.iter().find_map(|(talks, listens, by_talk, by_listen)| {
            let find = |name: &str, number: &str| {
                let all = v.by_number(chip);
                let called = all.iter().find(|r| v.pin(**r).to_uppercase().split(['/', '|', ' ']).any(|w| w == name));
                let is_it = |r: &&PadRef| v.pin(**r).is_empty() && v.roles.pad(**r).number == number;
                called.or_else(|| all.iter().find(is_it)).copied()
            };
            Some((far(find(listens, by_listen)?)?, far(find(talks, by_talk)?)?))
        })
    })
}

impl Live {
    /// Puts the design of an FPGA into the flash at its pins, as a programmer does.
    pub(super) fn fill_flash(&mut self, part: u32) {
        let world = &mut self.host.world;
        let Some(brain) = world.brains.iter_mut().find(|b| b.part == part) else { return };
        let node = |pin: usize| brain.joints.iter().find(|j| j.pin == pin).map(|j| j.sense.node);
        let Some(own) = brain.core.as_mut().and_then(|c| c.as_fpga()) else { return };
        let wires: Vec<usize> = own.loads().into_iter().flatten().filter_map(node).collect();
        let at = |d: &super::world::Device| d.pins.iter().flatten().filter(|s| wires.contains(&s.node)).count();
        let file = own.file();
        let mut all: Vec<_> = world.devices.iter_mut().filter(|d| at(d) > 0).collect();
        all.sort_by_key(|d| std::cmp::Reverse(at(d)));
        let is_filled = all.into_iter().any(|d| d.act.fill(&file));
        if is_filled {
            own.has_flash();
        }
        brain.lacks = if is_filled { "" } else { STRAIGHT };
    }
}

#[cfg(test)]
mod tests {
    use super::speed;

    #[test]
    fn names_of_oscillators_tell_their_speed() {
        for (name, mega) in [
            ("12MHz SOT-23-5", 12.0), ("DSC6001CI2A-016.0000T CDFN3225-4LD-PL-1", 16.0), ("SIT8008BI-73-33E-25.000000", 25.0), ("48.000MHZ", 48.0),
            ("ASEM1-12.000MHZ-LC-T", 12.0), ("100M", 100.0), ("32.768kHz", 0.032768),
        ] {
            assert!(speed(name).is_some_and(|s| (s / mega / 1e6 - 1.0).abs() < 1e-9), "{name}: {:?}", speed(name));
        }
        assert_eq!(speed("74HC14"), None);
    }
}
