//! How near to the real ones the chips of a running board are. What isn't simulated is said.

use ecad_say::{Said, say, word};
use super::brain::Brain;
use super::build::Plan;
use super::Doing;
use crate::Grade;
use crate::checked::{Checked, checked};
use crate::known::{self, ChipKind, Way};
use crate::relay;
use crate::sounder;
use crate::stand::RESISTORS;
use crate::triangle;
use ecad_roles::Kind;

/// How a part does its work on the running board, the best first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Likeness {
    /// Runs its real program, instruction by instruction.
    Program,
    /// Does what its data sheet says, and its figures were compared with it.
    Sheet,
    /// The same, but with typical figures that nobody has compared with the sheet yet, or not all of them.
    Typical,
    /// Does its work in a simpler way than the real one, or with usual figures.
    Near,
    /// Takes its current at most. What it would do is missing.
    Not,
}

/// The sheet of figures that somebody wrote into the part.
const BY_HAND: &str = word!("the figures in its own field");

/// How a part does its work.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Mark {
    pub part: u32,
    pub like: Likeness,
    /// What is like the real one, and what isn't.
    pub says: Said,
    /// The data sheet that its figures were compared with, if they were.
    pub sheet: Option<String>,
    /// If nobody read its sheet, what else a part of it was compared with.
    pub partly: Option<Checked>,
}

/// The marks of all parts that do more than resist and keep, but for processors.
pub(super) fn marks(plan: &Plan) -> Vec<Mark> {
    let view = &plan.view;
    let present = (0..plan.bench.parts.len() as u32).filter(|p| !view.is_absent(*p));
    let of = |part: u32| {
        let names = view.names(part);
        let kind = view.part_kind(part);
        let stand = &plan.bench.parts[part as usize];
        let is_out = stand.grade == Grade::Out;
        let has_current = plan.bench.elements.iter().any(|e| e.part == part);
        let is_network = RESISTORS.iter().any(|w| view.about(part).contains(w));
        let chip = view.known(part).map(|k| k.kind);
        let (like, says) = match kind {
            _ if plan.brains.iter().any(|b| b.part == part) => return None,
            _ if let Some(m) = plan.motors.iter().find(|m| m.part == part) => {
                (Likeness::Near, m.says.clone())
            }
            _ if let Some(d) = plan.devices.iter().find(|d| d.part == part) => {
                let like = if d.lacks.is_empty() { Likeness::Sheet } else { Likeness::Near };
                let board = say!("with resistors of 10 kΩ at its bus, as such small boards have");
                let all = [Said::known(d.lacks), if d.is_board { board } else { Said::default() }];
                (like, Said::join(all.into_iter().filter(|s| !s.is_empty()), ", "))
            }
            _ if let Some(own) = sounder::of(view, part) => {
                let says = if own.says.is_empty() { say!("with a usual sound") } else { own.says };
                (Likeness::Near, says)
            }
            _ if plan.works.contains(&part) => match kind {
                Kind::Relay => {
                    let own = relay::of(view, part);
                    let says = match own.filter(|r| !r.is_told) {
                        Some(r) => say!(
                            "switches at a usual share of its voltage, after 5 ms, its name doesn't tell its coil, one for {} V is a guess",
                            r.volts
                        ),
                        None => say!("switches at a usual share of its voltage, after 5 ms"),
                    };
                    (Likeness::Near, says)
                }
                _ if let Some(fit) = plan.wired.get(&part) => {
                    let like = if fit.lacks.is_empty() { Likeness::Sheet } else { Likeness::Near };
                    let takes = if has_current && chip.is_none() { say!("its own current is guessed") } else { Said::default() };
                    let all = [fit.lacks.clone(), takes].into_iter().filter(|s| !s.is_empty());
                    (like, Said::join(all, ", "))
                }
                _ => (Likeness::Sheet, Said::default()),
            },
            _ if has_current && known::shunt(&names).is_some() => (Likeness::Sheet, stand.says.clone()),
            _ if is_out && !kind.is_mechanical() => (Likeness::Not, stand.says.clone()),
            Kind::Regulator => match view.regulator(part).map(|r| r.way) {
                Some(Way::Linear | Way::Adjust | Way::Set) if stand.grade == Grade::Known => {
                    (Likeness::Sheet, stand.says.clone())
                }
                Some(Way::Switching | Way::Mirror) => {
                    let says = match stand.says.is_empty() {
                        true => say!("evenly and not in pulses"),
                        false => say!("{}, evenly and not in pulses", stand.says),
                    };
                    (Likeness::Near, says)
                }
                _ => (Likeness::Near, stand.says.clone()),
            },
            Kind::Relay => (Likeness::Not, say!("which of its pins are the coil isn't known")),
            Kind::Transistor => (Likeness::Near, stand.says.clone()),
            Kind::Chip if is_network => return None,
            Kind::Chip | Kind::Connector if has_current => match chip {
                Some(ChipKind::Amplifiers(_)) if ecad_roles::amps::find(&names).is_some() => {
                    (Likeness::Sheet, say!("speed and limits as usual for its type"))
                }
                Some(ChipKind::Amplifiers(_)) => {
                    (Likeness::Near, say!("speed and limits are guessed"))
                }
                Some(ChipKind::Comparators(_)) => match triangle::delay(&names) {
                    Some(_) => (Likeness::Sheet, Said::default()),
                    None => (Likeness::Near, say!("with a usual delay")),
                },
                _ if kind == Kind::Connector && chip != Some(ChipKind::Program) => return None,
                Some(ChipKind::Protector) => (Likeness::Near, stand.says.clone()),
                Some(ChipKind::Program) => {
                    (Likeness::Not, say!("its kind of processor can't be run yet"))
                }
                _ => (Likeness::Not, say!("only takes its current")),
            },
            Kind::Chip => (Likeness::Not, say!("nothing is known of it")),
            _ => return None,
        };
        let untold = if view.regulator(part).is_some() { view.untold(part) } else { Vec::new() };
        let says = match (&untold[..], says.is_empty()) {
            ([], _) => says,
            (all, is_empty) => {
                let all = Said::join(all.iter().map(|w| Said::known(*w)), ", ");
                match is_empty {
                    true => say!("its sheet doesn't say {all}, so usual values stand in"),
                    false => say!("{says}; its sheet doesn't say {all}, so usual values stand in"),
                }
            }
        };
        // Until somebody compares them, figures are only typical ones.
        let told = view.facts(part).map(|f| f.sheet.clone().unwrap_or_else(|| BY_HAND.to_owned()));
        let own = checked(&names).filter(|_| like != Likeness::Not);
        let sheet = told.or_else(|| own.filter(|c| c.open.is_none()).map(|c| c.with.to_owned()));
        let partly = own.filter(|_| sheet.is_none());
        let like = if like == Likeness::Sheet && (sheet.is_none() || !untold.is_empty()) { Likeness::Typical } else { like };
        Some(Mark { part, like, says, sheet, partly })
    };
    present.filter_map(of).collect()
}

/// That of a processor whose program can be run.
pub(super) fn mark(brain: &Brain, does: &Doing) -> Mark {
    let misses = brain.misses();
    let (like, says) = match does {
        Doing::Nothing => (Likeness::Not, say!("waits for its program")),
        Doing::Other => {
            (Likeness::Not, say!("what its maker put in, as BOOT0 is high, isn't known"))
        }
        Doing::Waits(pin) => (Likeness::Not, say!("waits for a new program, as {pin} was low")),
        _ if misses.is_empty() && !brain.lacks.is_empty() => (Likeness::Near, Said::known(brain.lacks)),
        _ if misses.is_empty() => (Likeness::Program, Said::default()),
        _ => (Likeness::Near, say!("its program uses what is missing: {}", Said::join(misses.iter().map(|m| Said::known(*m)), ", "))),
    };
    Mark { part: brain.part, like, says, sheet: None, partly: None }
}
