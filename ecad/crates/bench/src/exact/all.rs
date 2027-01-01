//! All that a board measures, in words, for a window that shows it while the board goes on changing.

use super::{Ask, Exact, When};
use ecad_schematic::Design;
use crate::{Bench, Settings, Work, all_pins, filled};
use ecad_board::Board;
use ecad_intent::Intent;
use ecad_roles::{Drawn, Roles};
use ecad_rules::{NoShapes, Rules};

/// One thing that is measured, with the words for it.
#[derive(Clone, PartialEq, Debug)]
pub struct Reading {
    pub own: Exact,
    /// Where the number is made: `U1 PA0`.
    pub reads: String,
    /// What is measured: `temperature at TH1`.
    pub what: String,
    /// Which part has how much of the whole: `half of it from the reference U3`.
    pub first: String,
    /// The line for the program, if it is one.
    pub formula: Option<String>,
    /// Who is to blame for each cause, in their order.
    pub blames: Vec<String>,
    /// Who makes each noise.
    pub loud: Vec<String>,
    /// What a better part brings: which as what, and the whole by then.
    pub better: Vec<(String, f64)>,
    /// What isn't known, and how to write it into the field `Figures` of the part.
    pub lacks: Vec<(String, &'static str, &'static str)>,
    /// What isn't followed, and what nobody compared with a data sheet.
    pub unread: Vec<String>,
    pub remembered: Vec<String>,
    /// The part where it comes in, if that is a plug on which a sensor may hang.
    pub plug: Option<String>,
    /// All of it for a spreadsheet.
    pub csv: String,
}

/// Everything on a board that is measured.
#[derive(Clone, Default, Debug)]
pub struct Exacts {
    pub all: Vec<Reading>,
    /// Pins with their nets that look as if something is measured there, but it isn't understood what.
    pub open: Vec<String>,
    /// Those that always give the same number, as they see a part of the supply that the converter goes by.
    pub same: Vec<String>,
}

impl Exacts {
    /// Works them out for a board. `design` is its schematic, if there is one.
    pub fn of(board: Board, design: Option<&Design>, know: &Settings, ask: &Ask) -> Result<Exacts, String> {
        let board = filled(board)?;
        let roles = Roles::with_pins(&board, &Drawn::default(), &all_pins(&board, design));
        let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
        let bench = Bench::new(&board, &roles, &intent, know);
        let state = bench.run(Work::Normal)?;
        let ends = bench.measured(&state);
        let mut out = Exacts::default();
        if ends.is_empty() {
            return Ok(out);
        }
        let noise = bench.noise(&bench.run(Work::Most)?);
        for end in &ends {
            match bench.exact(&state, end, Some(&noise), ask) {
                Some(own) => out.all.push(bench.told(own)),
                None => {
                    let place = format!("{} at {}", bench.reads(end), bench.read_net(end));
                    if bench.goes_by_itself(&state, end) { out.same.push(place) } else { out.open.push(place) }
                }
            }
        }
        Ok(out)
    }
}

impl Bench<'_> {
    /// What the window and the command say of one measurement.
    pub fn told(&self, own: Exact) -> Reading {
        let name = |p: &u32| self.name_of(*p).to_owned();
        let sums = self.sums_up(&own, When::Always);
        let better = own.better(When::Always).into_iter();
        let is_plug = |p: &&u32| matches!(self.roles.parts[**p as usize].kind, ecad_roles::Kind::Connector);
        Reading {
            reads: self.reads(&own.ends),
            what: self.what(&own),
            first: sums.split_once(", ").map(|s| s.1.to_owned()).unwrap_or_default(),
            formula: own.converter.and_then(|_| self.formula(&own)),
            blames: own.causes.iter().map(|c| self.blames(c)).collect(),
            loud: own.hiss.iter().map(|h| h.part.map_or(h.why.says().to_owned(), |p| format!("{} {}", h.why.says(), self.name_of(p)))).collect(),
            better: better.map(|b| (format!("{} as {}", b.part.map_or("The supply", |p| self.name_of(p)), b.says), b.likely)).collect(),
            lacks: own.lacks.iter().map(|(p, l)| (name(p), l.says(), l.key())).collect(),
            unread: own.unread.iter().map(name).collect(),
            remembered: own.remembered.iter().map(name).collect(),
            plug: own.from.as_ref().filter(is_plug).map(name),
            csv: own.csv(self),
            own,
        }
    }
}
