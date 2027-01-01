//! Schematics and boards that belong together where neither file names the other, so what both call
//! their parts and nets has to tell.

use ecad_say::word;
use crate::{Import, Level, Report, join};
use std::collections::{BTreeSet, HashMap};

/// What the parts and nets of a design are called, in capital letters.
#[derive(Clone, Debug, Default)]
pub struct Names {
    is_board: bool,
    parts: BTreeSet<String>,
    nets: BTreeSet<String>,
}

fn large(name: &str) -> Option<String> {
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_uppercase())
}

impl Names {
    pub fn new<'a>(
        is_board: bool,
        parts: impl IntoIterator<Item = &'a str>,
        nets: impl IntoIterator<Item = &'a str>,
    ) -> Names {
        let parts = parts.into_iter().filter_map(large).collect();
        Names { is_board, parts, nets: nets.into_iter().filter_map(large).collect() }
    }

    pub fn is_board(&self) -> bool {
        self.is_board
    }

    /// How much is the same if these are the schematic and the board of one design. `is_named` if
    /// their files have the same name.
    pub fn likeness(&self, other: &Names, is_named: bool) -> Option<f64> {
        // Any two designs have an R1 and a net GND, so much has to be the same.
        let share = |a: &BTreeSet<String>, b: &BTreeSet<String>| {
            a.intersection(b).count() as f64 / a.len().max(b.len()).max(1) as f64
        };
        let (parts, nets) = (share(&self.parts, &other.parts), share(&self.nets, &other.nets));
        // Some programs give no net a name. Then nearly all parts have to be the same, and many.
        let is_alike = parts > 0.95 && self.parts.len() >= 10 && (self.nets.is_empty() || other.nets.is_empty());
        let is_same = if is_named { parts > 0.5 } else { parts > 0.7 && nets > 0.5 || is_alike };
        (self.is_board != other.is_board && is_same).then_some(parts + nets)
    }

    /// Whether both are the same schematic or the same board, saved in two ways.
    pub fn is_same(&self, other: &Names) -> bool {
        let is_same = self.is_board == other.is_board && self.parts == other.parts;
        is_same && (!self.parts.is_empty() || self.nets == other.nets)
    }
}

/// Adds the board to the schematic it was made of. The program is that of both.
pub fn add_board(out: &mut Import, board: Import, program: &str) {
    let Some(schematic) = out.schematic.as_mut() else { return };
    out.report.append(board.report);
    let Some(mut own) = board.board else { return };
    let mut report = Report::default();

    let links: HashMap<String, String> = own
        .footprints
        .iter()
        .filter_map(|f| Some((large(f.reference())?, format!("{}:{}", f.library, f.name))))
        .collect();
    for u in schematic.uses() {
        for i in 0..schematic.pages[u.page].parts.len() {
            let part = &schematic.pages[u.page].parts[i];
            let link = large(schematic.reference(part, &u.path)).and_then(|r| links.get(&r));
            let part = &mut schematic.pages[u.page].parts[i];
            let field = part.fields.iter_mut().find(|f| f.name == "Footprint");
            if let (Some(link), Some(field)) = (link, field) {
                field.value.clone_from(link);
            }
        }
    }

    out.rules = board.rules;
    match (out.circuit(), &out.schematic) {
        (Ok(circuit), Some(schematic)) => {
            let old = own.nets.clone();
            let places = schematic.places(own.footprints.iter().map(|f| f.reference()));
            let joined = join(&circuit, schematic, &mut own, &places, &mut report);
            let new = old.into_iter().zip(joined.nets.iter().map(|n| own.nets[*n].clone()));
            out.rules.rename_nets(&new.collect());
        }
        (Err(e), _) => {
            let text = word!("The board and the schematic could not be compared");
            report.item(Level::Lost, text, e);
        }
        _ => {}
    }
    out.source = program.to_owned();
    out.board = Some(own);
    out.models.extend(board.models);
    out.severities.extend(board.severities);
    out.report.append(report);
}
