//! What is said: what may be wrong, what to do about it, where to measure, and how a meter shows it.

use super::{Entry, Spot, Take, Wrong};
use crate::first::{Fed, Reach, round_up};
use crate::{Bench, State, amps, three};
use crate::fault::shown;
use ecad_board::NetId;
use ecad_roles::{Kind, NetKind, PadRef};

/// So many places are named for solder between two nets.
const FEW: usize = 3;

impl Bench<'_> {
    /// `pin 3 (VDD) of U1 (ATmega328P)`.
    fn pin_of(&self, r: PadRef) -> String {
        format!("{} of {}", self.pin_alone(r), self.view().name(r.part))
    }

    fn pin_alone(&self, r: PadRef) -> String {
        let view = self.view();
        let number = &view.roles.pad(r).number;
        let name = view.pin(r);
        if name.is_empty() || name == *number { format!("pin {number}") } else { format!("pin {number} ({name})") }
    }

    fn net_named(&self, net: NetId) -> String {
        let view = self.view();
        if view.roles.kind(net) == NetKind::Ground { "ground".to_owned() } else { shown(&view, net) }
    }

    fn spot(&self, spot: &Spot) -> String {
        match spot {
            Spot::Pads { a, b, .. } if a.part == b.part => format!("between {} and {} of {}", self.pin_alone(*a), self.pin_alone(*b), self.view().name(a.part)),
            Spot::Pads { a, b, .. } => format!("between {} and {}", self.pin_of(*a), self.pin_of(*b)),
            Spot::Inside(p) => format!("inside or under {}", self.view().name(*p)),
        }
    }

    pub(super) fn worded(&self, wrong: Wrong, spots: &[Spot], is_unseen: bool) -> Entry {
        let view = self.view();
        let name = |p: u32| view.name(p);
        let kind = |p: u32| view.part_kind(p);
        let solder = "Switch off. Touch each of its joints with the iron and a bit of fresh solder until it shines and flows";
        let (says, cure) = match wrong {
            Wrong::Open(p) => match kind(p) {
                Kind::Fuse => (format!("{} has blown, or isn't soldered", name(p)), "A fuse blows for a reason: look for solder between pins and for parts that are turned round before you put in a new one.".to_owned()),
                Kind::Switch => (format!("{} is open, or isn't soldered", name(p)), format!("Turn it on. If nothing changes: {}.", lower(solder))),
                _ => (format!("{} is missing, broken or not soldered at one end", name(p)), format!("{solder}. If nothing changes, put in a new one.")),
            },
            Wrong::Joint(r) => (
                format!("{} isn't soldered", self.pin_of(r)),
                "Switch off. Heat this pin and its pad together and add a bit of fresh solder. Under a flat package, put flux around it and use hot air.".to_owned(),
            ),
            Wrong::Joined(a, b) => {
                let places: Vec<String> = spots.iter().take(FEW).map(|s| self.spot(s)).collect();
                let at = places.first().map(|p| format!(", most likely {p}")).unwrap_or_default();
                let mut cure = "Switch off. Look there with a magnifier and take the solder away with wick.".to_owned();
                if places.len() > 1 {
                    cure += &format!(" Then look {}.", places[1..].join(", and "));
                }
                if let Some(part) = spots.iter().find_map(|s| if let Spot::Inside(p) = s { Some(*p) } else { None }) {
                    cure += &format!(" Nothing to see? Take {} off and measure again: a broken part can conduct inside.", name(part));
                }
                (format!("{} and {} are joined{at}", self.net_named(a), self.net_named(b)), cure)
            }
            Wrong::Turned(p) => (format!("{} is the wrong way round", name(p)), "Switch off, and compare its mark with the drawing. Take it off and turn it. It may have died by this, so have a new one ready.".to_owned()),
            Wrong::Value(p) => (format!("{} has another value than drawn", name(p)), "Read what is printed on it. Without print, take it off and measure it alone, as what is around it counts too on the board.".to_owned()),
            Wrong::Swapped(a, b) => (format!("{} and {} are swapped", name(a), name(b)), "Switch off, and put each in the place of the other.".to_owned()),
            Wrong::Dead(p) => match kind(p) {
                Kind::Regulator => (format!("{} makes nothing: it is dead, or is the wrong part", name(p)), "Compare what is printed on it with the parts list, heat its joints with fresh solder, and put in a new one if nothing changes. Look for a short behind it first, as that is what kills them.".to_owned()),
                _ => (format!("{} does nothing: it is dead, or is the wrong part", name(p)), "Compare what is printed on it with the parts list, heat its joints with fresh solder, and put in a new one if nothing changes.".to_owned()),
            },
            Wrong::Nothing => (
                "nothing that a meter shows while the board is at rest".to_owned(),
                "The supplies and the plain parts are as they should be. So look at what a meter can't see: the program of its processor, a crystal, a plug, or data lines.".to_owned(),
            ),
        };
        let mut parts: Vec<u32> = wrong.part().into_iter().collect();
        if let Wrong::Swapped(_, b) = wrong {
            parts.push(b);
        }
        for p in spots.iter().take(FEW).flat_map(Spot::parts) {
            if !parts.contains(&p) {
                parts.push(p);
            }
        }
        Entry { wrong, says, cure, parts, is_unseen }
    }

    pub(super) fn asks(&self, take: Take, also: Option<PadRef>) -> String {
        let name = |n: NetId| self.net_named(n);
        match take {
            Take::Volts(n) => format!("Volts on {}", name(n)),
            Take::Ohms(a, b) if self.view().roles.kind(a) == NetKind::Ground => format!("Ohms from {} to ground", name(b)),
            Take::Ohms(a, b) => format!("Ohms between {} and {}", name(a), name(b)),
            Take::Diode(p) => format!("Diode test on {}", self.view().name(p)),
            Take::Clamp(n) => format!("Diode test from ground to {}", name(n)),
            Take::Joint(r) => match also {
                Some(b) => format!("Ohms from the leg of {} to that of {}", self.pin_of(r), self.pin_of(b)),
                None => format!("Ohms from the leg of {} to the rest of its net", self.pin_of(r)),
            },
        }
    }

    /// How to give the board power for a start.
    pub(super) fn feeds(&self, state: &State, fed: &Fed) -> Vec<String> {
        let view = self.view();
        let reach = Reach::new(view);
        fed.inputs.iter().enumerate().map(|(i, input)| {
            let input = &self.inputs[*input];
            let normal = -state.amps[input.element][0];
            let at = input.part.map_or(String::new(), |p| format!(" at {}", view.name(p)));
            if input.net == NetId::NONE {
                return format!("Plug in the USB cable{at}. Use a charger or a hub with its own supply, never the only port of your computer.");
            }
            let poles = self.plugs(&reach, input).map_or("watch plus and minus".to_owned(), |t| format!("plus to {}, minus to {}", self.pin_of(t.red), self.pin_of(t.black)));
            let volts = input.span.map_or(input.volts, |s| s.0);
            let guess = if input.is_guess { " That voltage is a guess: check it against the drawing first." } else { "" };
            let from = if i == 0 { "Set a supply" } else { "Set a second supply" };
            format!("{from} to {} V and at most {}, {poles}.{guess}", three(volts), amps(round_up((2.0 * normal).max(0.05))))
        }).collect()
    }
}

fn lower(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().into_iter().flat_map(char::to_lowercase).chain(letters).collect()
}

/// Ohms as a meter shows them: `4.7 kΩ`.
pub fn ohms(ohms: f64) -> String {
    match ohms {
        o if !o.is_finite() || o >= 2e7 => "OL".to_owned(),
        o if o >= 999_500.0 => format!("{} MΩ", three(o * 1e-6)),
        o if o >= 999.5 => format!("{} kΩ", three(o * 1e-3)),
        o => format!("{} Ω", three(o)),
    }
}

/// What somebody writes who reads a meter: `3.3`, `3,3 V`, `120m`, `47k`, `4k7`, `OL`. In volts or ohms. OL means
/// more than the meter can show. None if it makes no sense there.
pub fn reading(text: &str, take: Take) -> Option<f64> {
    let is_ohms = matches!(take, Take::Ohms(..) | Take::Joint(_));
    let text: String = text.trim().replace(',', ".").replace('−', "-").chars().filter(|c| !c.is_whitespace()).collect();
    let small = text.to_lowercase();
    if matches!(&*small, "ol" | "0l" | "o.l" | "o.l." | "0.l" | "open" | "inf" | "∞" | "1." | "over") && !(small == "1." && !is_ohms) {
        return match take {
            Take::Volts(_) => None,
            Take::Diode(_) | Take::Clamp(_) => Some(3.0),
            _ => Some(f64::INFINITY),
        };
    }
    let units: &[&str] = if is_ohms { &["ohms", "ohm", "Ω", "Ω", "R"] } else { &["volts", "volt", "V", "v"] };
    let bare = units.iter().find_map(|u| text.strip_suffix(u)).unwrap_or(&text);
    let times = |c: char| match c {
        'k' | 'K' => Some(1e3),
        // Nobody has thousandths of an ohm on such a meter.
        'M' | 'm' if is_ohms => Some(1e6),
        'm' => Some(1e-3),
        'R' | 'r' | 'Ω' if is_ohms => Some(1.0),
        'V' | 'v' if !is_ohms => Some(1.0),
        _ => None,
    };
    let value = match bare.find(|c: char| times(c).is_some()) {
        Some(place) => {
            let letter = bare[place..].chars().next()?;
            let (front, back) = (&bare[..place], &bare[place + letter.len_utf8()..]);
            let whole = if back.is_empty() { front.to_owned() } else if front.contains('.') || !back.chars().all(|c| c.is_ascii_digit()) { return None } else { format!("{front}.{back}") };
            whole.parse::<f64>().ok()? * times(letter)?
        }
        None => bare.parse::<f64>().ok()?,
    };
    (value.is_finite() && value.abs() < 1e9 && (!is_ohms || value >= -1.0)).then_some(if is_ohms { value.max(0.0) } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_meters() {
        let (volts, ohms) = (Take::Volts(NetId(1)), Take::Ohms(NetId(1), NetId(2)));
        let near = |text: &str, take: Take, want: f64| {
            let got = reading(text, take).unwrap_or(f64::NAN);
            assert!((got - want).abs() <= 1e-9 * want.abs().max(1.0), "{text}: {got}");
        };
        near("3.3", volts, 3.3);
        near("3,3 V", volts, 3.3);
        near("-0.01", volts, -0.01);
        near("120mV", volts, 0.12);
        near("3V3", volts, 3.3);
        near("47k", ohms, 47e3);
        near("4k7", ohms, 4700.0);
        near("2.2 MΩ", ohms, 2.2e6);
        near("0.5 ohm", ohms, 0.5);
        near("4R7", ohms, 4.7);
        near("OL", Take::Diode(0), 3.0);
        assert_eq!(reading("ol", ohms), Some(f64::INFINITY));
        for bad in ["", "OL", "abc", "3..3", "k", "1e999"] {
            assert_eq!(reading(bad, volts), None, "{bad}");
        }
    }

    #[test]
    fn shows_ohms() {
        assert_eq!(super::ohms(4700.0), "4.70 kΩ".replace("4.70", &three(4.7)));
        assert_eq!(super::ohms(f64::INFINITY), "OL");
    }
}
