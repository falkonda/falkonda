//! What is said about noise on the supply cable and about filters, the same in the window and in a terminal, and the
//! parts to buy for a filter.

use ecad_say::{Said, say, word};
use super::filter::{Coil, Filter, Group, Holds, Steady, Tried, rated};
use super::{Conducted, Entry, Past, Rule};
use crate::{Bench, Says, amps, three};
use ecad_roles::NetKind;

/// What all of this can't say.
pub const NO_LAB: &str = word!("This is an estimate and never a pass: only a laboratory can tell. Against three published \
measurements it was 3 to 11 dB off in the mean, and up to 24 dB at single tones. It knows nothing of edges that ring, of \
transformers and mains inputs, of drivers for motors and lights, and of heat sinks. A device with an adapter for the wall is \
measured at the wall, behind the adapter.");

/// Where a part of a filter goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spot {
    /// In both wires, right at the plug.
    Choke,
    /// From the supply to ground, before the coil.
    First,
    /// In the supply.
    Coil,
    /// From the supply to ground, behind the coil.
    Behind,
    /// Between the capacitors behind the coil and ground.
    Resistor,
}

/// A part of a filter, as it is drawn and bought.
#[derive(Clone, PartialEq, Debug)]
pub struct Bought {
    pub spot: Spot,
    pub symbol: &'static str,
    /// `10uF 25V X7R`.
    pub value: String,
    /// Empty where makers don't agree on one.
    pub footprint: &'static str,
}

/// `4.7uH`. All parts here are sold by their micro.
fn text(value: f64, unit: &str) -> String {
    format!("{}u{unit}", three(value * 1e6))
}

impl Group {
    fn bought(&self, volts: f64, spot: Spot, out: &mut Vec<Bought>) {
        let rated = rated(1.5 * volts.abs()).unwrap_or(100.0);
        let value = format!("{} {rated}V", text(self.told, "F"));
        let one = match self.kind {
            Holds::Can { wide } => Bought {
                spot,
                symbol: "Device:C_Polarized",
                value: format!("{value} aluminium"),
                footprint: match wide {
                    ..=50 => "Capacitor_SMD:CP_Elec_5x5.4",
                    ..=63 => "Capacitor_SMD:CP_Elec_6.3x7.7",
                    ..=80 => "Capacitor_SMD:CP_Elec_8x10",
                    _ => "Capacitor_SMD:CP_Elec_10x10",
                },
            },
            _ => Bought {
                spot,
                symbol: "Device:C",
                value: format!("{value} X7R"),
                footprint: match self.size {
                    "0603" => "Capacitor_SMD:C_0603_1608Metric",
                    "0805" => "Capacitor_SMD:C_0805_2012Metric",
                    "1206" => "Capacitor_SMD:C_1206_3216Metric",
                    _ => "Capacitor_SMD:C_1210_3225Metric",
                },
            },
        };
        out.extend(std::iter::repeat_n(one, self.count));
        if let Holds::WithResistor { ohms } = self.kind {
            let footprint = "Resistor_SMD:R_1206_3216Metric";
            out.push(Bought { spot: Spot::Resistor, symbol: "Device:R", value: three(ohms), footprint });
        }
    }

    fn told(&self) -> Said {
        let times = if self.count > 1 { format!("{} × ", self.count) } else { String::new() };
        let micro = three(self.told * 1e6);
        match self.kind {
            Holds::Can { .. } => say!("{times}{micro} µF in a can"),
            Holds::Ceramic => say!("{times}{micro} µF ceramic"),
            Holds::WithResistor { ohms } => {
                say!("{times}{micro} µF ceramic with {} Ω", three(ohms))
            }
        }
    }
}

impl Coil {
    fn bought(&self, spot: Spot) -> Bought {
        let value = format!("{} {}A", text(self.henries, "H"), three((self.amps * 10.0).ceil() / 10.0));
        let footprint = match self.wide {
            _ if spot == Spot::Choke => "",
            ..=2.7 => "Inductor_SMD:L_1008_2520Metric",
            ..=4.1 => "Inductor_SMD:L_Coilcraft_XxL4020",
            ..=5.7 => "Inductor_SMD:L_Bourns_SRP5030T",
            ..=7.4 => "Inductor_SMD:L_7.3x7.3_H4.5",
            ..=10.5 => "Inductor_SMD:L_10.4x10.4_H4.8",
            _ => "Inductor_SMD:L_12x12mm_H6mm",
        };
        let symbol = if spot == Spot::Choke { "Device:Filter_EMI_LL" } else { "Device:L" };
        Bought { spot, symbol, value, footprint }
    }
}

impl Filter {
    /// What to buy, from the plug to the board, for a supply of so many volts.
    pub fn bought(&self, volts: f64) -> Vec<Bought> {
        let mut out: Vec<Bought> = self.choke.iter().map(|c| c.bought(Spot::Choke)).collect();
        if let Some(first) = &self.first {
            first.bought(volts, Spot::First, &mut out);
        }
        out.extend(self.coil.iter().map(|c| c.bought(Spot::Coil)));
        if let Some(calms) = &self.calms {
            calms.bought(volts, Spot::Behind, &mut out);
        }
        out
    }

    /// `10 µF ceramic, 2.2 µH, 100 µF in a can`, from the plug to the board.
    pub fn told(&self) -> Said {
        let mut out: Vec<Said> = Vec::new();
        out.extend(self.choke.map(|c| say!("choke of {} µH in both wires", three(c.henries * 1e6))));
        out.extend(self.first.map(|g| g.told()));
        out.extend(self.coil.map(|c| Said::measure(format!("{} µH", three(c.henries * 1e6)))));
        out.extend(self.calms.map(|g| g.told()));
        Said::join(out, ", ")
    }
}

/// `150 kHz`, `2.4 MHz`.
pub fn hertz(value: f64) -> String {
    match value {
        v if v >= 0.9995e6 => format!("{} MHz", three(v / 1e6)),
        v => format!("{} kHz", three(v / 1e3)),
    }
}

/// `3 dB over the limit`.
pub fn against(over: f64) -> Said {
    match over {
        o if o >= 0.5 => say!("{o:.0} dB over the limit"),
        o if o > -0.5 => say!("right at the limit"),
        o => say!("{:.0} dB under the limit", -o),
    }
}

impl Bench<'_> {
    /// `J1 (+12V)`.
    pub fn entry_name(&self, entry: &Entry) -> Said {
        let view = self.view();
        say!("{} ({})", view.part(entry.part).reference, view.net_name(entry.net).trim_start_matches('/'))
    }

    /// What comes out of one place where power comes in.
    pub fn entry_says(&self, entry: &Entry, rule: Rule) -> Says {
        let view = self.view();
        let head = self.entry_name(entry);
        let Some((line, over)) = entry.loudest(rule, &Filter::default()) else {
            let what = say!("No tone of its converters falls where this standard has a limit, or their noise isn't known.");
            return Says { head: say!("{head}: nothing to compare"), what: what.to_owned(), cure: Said::default() };
        };
        let sender = entry.senders.iter().find(|s| s.part == line.part);
        let name = &view.part(line.part).reference;
        let mut what = Said::default();
        if let Some(sender) = sender {
            let wave = (line.hertz / sender.hertz).round();
            let (own, was) = (hertz(sender.hertz), sender.is_guess);
            what = match (wave == 1.0, was) {
                (true, true) => say!("{name} switches at {own}, which is a guess as its data sheet isn't known here."),
                (true, false) => say!("{name} switches at {own}."),
                (false, true) => {
                    say!("This is {wave} times the {own} at which {name} switches, which is a guess as its data sheet isn't known here.")
                }
                (false, false) => say!("This is {wave} times the {own} at which {name} switches."),
            };
        }
        what = what.then(match line.apart >= line.alike {
            true => say!("Most of it goes out in one wire and back in the other: current that the capacitors at the converter don't \
                deliver, so the cable has to."),
            false => say!("Most of it goes the same way in both wires: what jumps at its coil pushes a current through the air \
                into the table, and that comes back through the cable. A smaller area of copper there or a shielded coil helps."),
        }, " ");
        let past = entry.goes_past(rule, 6.0);
        if let Some(past) = &past {
            what = say!("Most of it goes past the filter on the board, through the field of {}.", view.part(past.part).reference);
        }
        let cure = match over {
            _ if past.is_some() => say!("more space between the two"),
            o if o > 0.0 => say!("a filter at the plug"),
            o if o > -6.0 => say!("little room for what this doesn't know: a small filter gives more"),
            _ => Said::default(),
        };
        Says { head: say!("{head}: {} at {}", against(over), hertz(line.hertz)), what, cure }
    }

    /// Whether the supply keeps still as it is. Nothing if it does.
    pub fn restless_says(&self, entry: &Entry) -> Option<Says> {
        let steady = entry.steady(&Filter::default());
        (!steady.is_safe()).then(|| Says {
            head: say!("{}: the supply may swing by itself with some cables", self.entry_name(entry)),
            what: say!(
                "With the least favourable cable it has {} Ω at {}. The converters take {} at {} V, which stands for {} Ω, \
                 and the supply should have half of that at most.",
                three(steady.ohms),
                hertz(steady.hertz),
                watts(entry.watts),
                three(entry.lowest),
                three(steady.takes),
            ),
            cure: match entry.has_filter() {
                true => say!("a can of 47 µF or more behind the coil of the filter, at the converter: its resistance calms the two"),
                false => say!("a can of 47 µF or more at the plug, whose resistance calms it"),
            },
        })
    }

    /// What a filter does, and why it is safe.
    pub fn filter_says(&self, entry: &Entry, tried: &Tried) -> Says {
        let Tried { filter, over, steady, away, is_enough } = tried;
        let parts = match filter.parts() {
            1 => say!("1 part"),
            n => say!("{n} parts"),
        };
        let head = say!("{}: {}", filter.told(), against(*over));
        let mut what = say!("{parts}, about {:.0} mm² of board.", filter.area());
        if let Some(coil) = filter.coil {
            let volts = entry.amps * coil.ohms;
            what = what.then(say!("The coil loses {} V at {}.", three(volts), amps(entry.amps)), " ");
        }
        what = what.then(
            say!(
            "The supply keeps still, with short and long cables and with capacitors new, old and cold: its ohms are {} times \
             below what the converters stand for, and {} times are needed.",
            if steady.times() > 50.0 { say!("more than 50") } else { Said::measure(three(steady.times())) },
            Steady::ROOM
            ),
            " ",
        );
        if *away >= 5.0 {
            what = what.then(
                say!(
                "Keep its parts and {} at least {away:.0} mm away from {}, or the field there goes past the filter.",
                self.view().part(entry.part).reference,
                self.senders_of(entry),
                ),
                " ",
            );
        }
        let cure = match *over > 0.0 {
            true => say!("Not enough by itself, but the most that a filter of common parts does here. Look for the reason at the \
                converter: more ceramic right at its input, a shorter loop, a slower edge."),
            false if !is_enough => say!("Less room than there should be, but the most that a filter of common parts does here."),
            false if filter.choke.is_some() => say!("Choose the footprint of the choke by its data sheet: makers number its pins \
                in different ways."),
            false => Said::default(),
        };
        Says { head, what, cure }
    }

    /// `U1`, `U1 and U2`.
    fn senders_of(&self, entry: &Entry) -> Said {
        let mut names: Vec<&str> = entry.senders.iter().map(|s| self.view().part(s.part).reference.as_str()).collect();
        names.dedup();
        names.into_iter().map(|n| Said::name(n.to_owned())).reduce(|a, b| say!("{a} and {b}")).unwrap_or_default()
    }

    /// Why no filter is offered for a place that is over its limit.
    pub fn none_says(&self, entry: &Entry, rule: Rule, room: f64) -> Said {
        if let Some(Past { part, mm, needs }) = entry.goes_past(rule, room) {
            let (name, plug) = (&self.view().part(part).reference, &self.view().part(entry.part).reference);
            return say!(
                "The filter that is on the board already would do, but the field of {name} goes past it: the copper between {plug} \
                 and the filter begins only {mm:.1} mm away. With {needs:.1} mm in between, or a lid of metal over {name}, too little \
                 of it gets there. This distance is a rule of thumb."
            );
        }
        let why = if entry.is_alone {
            say!("No filter of common parts helps here without making the supply swing. Look at the converter itself: more ceramic \
             right at its input, a shorter loop, a slower edge.")
        } else {
            say!("No filter in the supply helps here. Other wires go through the same plug, so that a choke in the supply alone \
             would be passed by. Look at the converter: a smaller area of copper at its coil, a shielded coil, a slower edge.")
        };
        why
    }

    /// What isn't counted, a line for each.
    pub fn conducted_left_out(&self, all: &Conducted) -> Vec<Said> {
        let view = self.view();
        let mut out: Vec<Said> =
            all.left_out.iter().map(|(part, why)| say!("{} {why}", view.part(*part).reference)).collect();
        let mut told = std::collections::HashSet::new();
        out.retain(|words| told.insert(words.clone()));
        if !all.entries.is_empty() && !all.has_plane {
            let has_ground = self.board.nets.iter().enumerate().any(|(n, _)| view.roles.kind(ecad_board::NetId(n as u32)) == NetKind::Ground);
            if has_ground {
                out.push(say!("The board has no plane of ground, so what goes the same way in both wires is less sure"));
            }
        }
        out
    }
}

fn watts(watts: f64) -> String {
    if watts >= 0.9995 { format!("{} W", three(watts)) } else { format!("{} mW", three(watts * 1e3)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_written_as_they_are_sold() {
        assert_eq!(text(10e-6, "F"), "10uF");
        assert_eq!(text(0.1e-6, "F"), "0.1uF");
        assert_eq!(text(0.47e-6, "H"), "0.47uH");
        assert_eq!(text(1000e-6, "F"), "1000uF");
        assert_eq!(hertz(2.4e6), "2.4 MHz");
        assert_eq!(hertz(150e3), "150 kHz");
        assert_eq!(against(-7.6), "8 dB under the limit");
    }
}
