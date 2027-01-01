//! What a board still takes when everything on it sleeps, which decides how long a battery lasts.

use crate::drain::{Drain, Way, row};
use crate::element::{Does, Element, End};
use crate::figures::IDLE;
use crate::input::{Input, LITHIUM, NOBODY, is_cell_name};
use crate::known::{self, ChipKind};
use crate::state::Other;
use crate::stand::is_supply;
use crate::view::is_called;
use crate::{Bench, State, Work};
use ecad_board::NetId;
use ecad_roles::{Kind, NetKind};
use std::collections::HashMap;

/// What a chip takes asleep of which nothing is known, in amperes. Half of those that are known take less than 3 µA.
const USUAL: f64 = 3e-6;
/// The same of a linear regulator.
const LINEAR: f64 = 50e-6;
/// The pins that turn something on, and less than this doesn't.
const TURNS_ON: [&str; 8] = ["EN", "ENABLE", "ON", "CE", "SHDN", "ON/OFF", "EN1", "EN2"];
const ON: f64 = 0.4;
/// As good as cut.
const CUT: f64 = 1e9;
/// The field in which the drawing can say it: `Sleep = 5uA`.
const FIELD: &str = "Sleep";

/// How well something is known that a part takes asleep.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// By its field `Sleep`, by its data sheet or by what is usual for its family.
    Sheet,
    /// Nobody knows it: usual for chips.
    Guess,
    /// It follows from the circuit, as for a lamp or two resistors.
    Follows,
}

/// Who takes how much of what the board takes asleep.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sleeper {
    pub part: u32,
    /// Its share of what comes out of the battery, in amperes.
    pub amps: f64,
    pub how: Why,
}

/// A board on which all programs sleep.
#[derive(Clone, PartialEq, Debug)]
pub struct Asleep {
    /// What feeds it then, and with how many volts. A cable that isn't needed is out.
    pub net: NetId,
    pub volts: f64,
    pub is_battery: bool,
    pub amps: f64,
    /// Those that take the most first.
    pub takers: Vec<Sleeper>,
}

impl Asleep {
    /// How long each 1,000 mAh last, in words.
    pub fn lasts(&self) -> String {
        Drain::time(crate::ages::empties(1.0, self.amps, 25.0) * 3600.0)
    }

    /// The part of it that is only guessed.
    pub fn guessed(&self) -> f64 {
        let own = self.takers.iter().filter(|t| t.how == Why::Guess);
        own.map(|t| t.amps).sum::<f64>() / self.amps.max(1e-12)
    }
}

impl Bench<'_> {
    /// What a part takes asleep for itself.
    fn rests(&self, part: u32) -> Option<f64> {
        let view = self.view();
        let told = view.footprint(part).field(FIELD).and_then(|text| {
            let text = text.trim().trim_end_matches(['a', 'A']);
            ecad_roles::value::number(text).filter(|v| (0.0..10.0).contains(v))
        });
        let names = view.names(part);
        let read = || row(&names).map(|r| match (r.way, r.rests) {
            (Way::Itself | Way::Told, Some(rests)) => rests,
            _ => r.works,
        });
        told.or_else(read).or_else(|| known::asleep(&names))
    }

    /// Whether a program decides if a part is on, so that it is off while that sleeps.
    fn is_led(&self, part: u32) -> bool {
        let view = self.view();
        let is_program = |p: u32| {
            // A plug can be called like the board that goes into it.
            p != part && view.known(p).is_some_and(|k| k.kind == ChipKind::Program) && !view.is_absent(p) && !view.is_entry(p)
        };
        view.pads(part)
            .filter(|&r| is_called(&view.pin(r), &TURNS_ON))
            .any(|r| !is_supply(&view, view.net(r)) && view.on(view.net(r)).iter().any(|r| is_program(r.part)))
    }

    /// The nets of a battery to which nothing on the board is made to bring one, as it is soldered on.
    fn bare_battery(&self) -> Option<NetId> {
        let view = self.view();
        let nets = (0..self.board.nets.len() as u32).map(NetId);
        nets.filter(|&n| view.on(n).len() >= 3 && !view.is_low(n))
            .find(|&n| is_cell_name(view.net_name(n)))
            // The backup of a clock is no battery that feeds the board.
            .filter(|&n| view.on(n).iter().any(|r| matches!(view.part_kind(r.part), Kind::Transistor | Kind::Regulator | Kind::Diode)))
    }

    /// Lets everything sleep: programs, and what they can send to sleep or switch off. What nobody can turn off goes on:
    /// regulators, lamps at a supply, resistors. `None` if nothing is known to feed it.
    pub fn asleep(&self) -> Result<Option<Asleep>, String> {
        let view = self.view();
        let mut list: Vec<Element> = self.elements.clone();
        let mut how: HashMap<u32, Why> = HashMap::new();
        let own = |i: &Input| i.cells > 0 || i.part.is_some_and(|p| view.part(p).kind == Kind::Battery);
        let mut fed: Option<(usize, NetId, f64, bool)> =
            self.inputs.iter().find(|i| own(i)).map(|i| (i.element, i.net, i.volts, true));
        let bare = if fed.is_none() { self.bare_battery() } else { None };
        // Without a battery the strongest supply stays.
        if fed.is_none() && bare.is_none() {
            let known = self.inputs.iter().filter(|i| i.part.is_some());
            fed = known.max_by(|a, b| a.volts.total_cmp(&b.volts)).map(|i| (i.element, i.net, i.volts, false));
        }
        for i in self.inputs.iter().filter(|i| fed.is_none_or(|f| f.0 != i.element)) {
            list[i.element].does = Does::Resistor { ohms: CUT };
        }
        if let Some(net) = bare {
            fed = Some((list.len(), net, LITHIUM, true));
            let does = Does::Source { volts: LITHIUM, ohms: 0.08 };
            list.push(Element { part: NOBODY, does, ends: vec![End::Net(net), End::Ground] });
        }
        let Some((source, net, volts, is_battery)) = fed else { return Ok(None) };
        // What chips and regulators take by themselves.
        let loads = |part: u32| {
            let own = self.elements.iter().filter(move |e| e.part == part);
            own.filter_map(|e| if let Does::Load { normal, .. } = e.does { Some(normal) } else { None }).sum::<f64>()
        };
        let mut more = Vec::new();
        for (i, e) in self.elements.iter().enumerate() {
            if e.part == NOBODY {
                if matches!(e.does, Does::Load { .. }) {
                    list[i].does = Does::Resistor { ohms: CUT };
                }
                continue;
            }
            let part = e.part;
            let is_off = self.is_led(part);
            let is_program = view.known(part).is_some_and(|k| k.kind == ChipKind::Program);
            let mut take = |known: Option<f64>, usual: f64| {
                how.insert(part, if known.is_some() { Why::Sheet } else { Why::Guess });
                known.unwrap_or(usual)
            };
            match e.does {
                // It holds the gate of a transistor only while its program runs.
                Does::Resistor { .. } if is_program => list[i].does = Does::Resistor { ohms: CUT },
                Does::Load { normal, volts, .. } => {
                    // Regulators have what they take for themselves here.
                    let is_idle = view.part_kind(part) == Kind::Regulator && self.elements.iter().any(|o| o.part == part && matches!(o.does, Does::Linear { .. }));
                    let own = match is_idle {
                        true => take(Some(normal), normal),
                        false => take(self.rests(part), USUAL.min(loads(part))) * normal / loads(part).max(1e-12),
                    };
                    list[i].does = Does::Load { normal: own, most: own, volts };
                }
                Does::Linear { .. } | Does::Switching { .. } | Does::Switch { .. } if is_off => {
                    list[i].does = Does::Resistor { ohms: CUT };
                    list[i].ends.truncate(2);
                }
                Does::Linear { .. } if loads(part) == 0.0 => {
                    let own = take(self.rests(part), LINEAR);
                    more.push(Element { part, does: Does::Load { normal: own, most: own, volts: 1.0 }, ends: vec![e.ends[0], e.ends[2]] });
                }
                Does::Switching { volts, mut loss, is_up } => {
                    let sheet = view.idle(part).map(|i| i.0);
                    loss.idle = take(sheet.or_else(|| self.rests(part)), IDLE);
                    list[i].does = Does::Switching { volts, loss, is_up };
                }
                _ => {}
            }
        }
        list.extend(more);
        let run = |list: &[Element]| -> Result<State, String> {
            self.run_with(Work::Normal, false, &Other { list: Some(list), keeps: false, ..Other::of(&|_| None) }, &HashMap::new())
        };
        let mut state = run(&list)?;
        // What a supply turned on that is away now goes off too, and maybe the next one with it.
        for _ in 0..4 {
            let is_low = |e: &Element| {
                e.part != NOBODY
                    && matches!(e.does, Does::Linear { .. } | Does::Switching { .. } | Does::Switch { .. })
                    && view.pads(e.part).any(|r| is_called(&view.pin(r), &TURNS_ON)
                        && (view.pin(r) == "SHDN" || !view.roles.pad(r).function.contains("~{"))
                        && view.net(r) != NetId::NONE && view.kind(r) != NetKind::Ground
                        && view.on(view.net(r)).len() > 1 && state.volts[view.net(r).0 as usize].abs() < ON)
            };
            let off: Vec<u32> = list.iter().filter(|e| is_low(e)).map(|e| e.part).collect();
            if off.is_empty() {
                break;
            }
            for e in list.iter_mut().filter(|e| off.contains(&e.part)) {
                if matches!(e.does, Does::Linear { .. } | Does::Switching { .. } | Does::Switch { .. } | Does::Load { .. }) {
                    e.does = Does::Resistor { ohms: CUT };
                    e.ends.truncate(2);
                }
            }
            state = run(&list)?;
        }
        let amps = state.amps[source][0].abs();
        let at = state.volts[net.0 as usize].abs().max(0.1);
        // All that comes in becomes heat somewhere, so that the heat tells who takes it.
        let mut takers: Vec<Sleeper> = state.watts.iter().zip(0..).filter(|w| *w.0 / at > 1e-9).map(|(w, part)| Sleeper {
            part,
            amps: w / at,
            how: how.get(&part).copied().unwrap_or(Why::Follows),
        }).collect();
        takers.sort_by(|a, b| b.amps.total_cmp(&a.amps));
        Ok(Some(Asleep { net, volts, is_battery, amps, takers }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nobody would notice a line here that the other table hides.
    #[test]
    fn no_chip_stands_in_both_tables() {
        let names = include_str!("asleep.txt").lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_whitespace().next());
        let twice: Vec<&str> = names.filter(|n| row(n).is_some()).collect();
        assert!(twice.is_empty(), "{twice:?}");
    }
}
