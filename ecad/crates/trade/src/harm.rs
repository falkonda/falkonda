//! What a change does to a board in the simulation: two reports side by side.

use ecad_bench::{Report, Strain, What, three};
use ecad_board::{Board, NetId};
use std::collections::{BTreeMap, HashSet};

/// A supply may move so much before it counts.
const MOVES: f64 = 0.05;
/// A part may get so much more before that is the fault of the change.
const MORE: f64 = 1.02;

/// A powered board.
pub struct Powered<'a> {
    pub board: &'a Board,
    pub report: &'a Report,
}

impl Powered<'_> {
    fn name(&self, part: u32) -> String {
        self.board.footprints.get(part as usize).map(|f| f.reference().to_owned()).unwrap_or_default()
    }

    fn net(&self, net: NetId) -> String {
        let name = self.board.nets.get(net.0 as usize).map_or("", String::as_str);
        ecad_sexpr::markup::unescape(name.rsplit('/').next().unwrap_or(name)).to_string()
    }

    /// By part and kind, as the numbers of pads may differ.
    fn strains(&self) -> BTreeMap<(String, &'static str), &Strain> {
        let mut out: BTreeMap<(String, &'static str), &Strain> = BTreeMap::new();
        for s in &self.report.strains {
            let kind = if matches!(s.what, What::Turned) { "the wrong way round" } else { s.about() };
            let old = out.entry((self.name(s.part), kind)).or_insert(s);
            if s.share() > old.share() {
                *old = s;
            }
        }
        out
    }
}

/// What is worse after a change, as sentences about the board. Empty if nothing is.
/// Heat and noise come from the copper, so without a laid board they tell nothing.
pub fn harms(before: &Powered, after: &Powered, is_laid: bool) -> Vec<String> {
    let mut out = Vec::new();
    let old = before.strains();
    for ((part, kind), s) in after.strains() {
        if s.share() <= 1.0 || matches!(s.what, What::Watts) && !is_laid {
            continue;
        }
        let was = old.get(&(part.clone(), kind)).map_or(0.0, |o| o.share());
        if s.share() > was.max(1.0) * MORE {
            out.push(format!("{part} gets {} {kind}", s.shown()));
        }
    }
    for rail in &before.report.rails {
        let name = before.net(rail.net);
        let Some(new) = after.report.rails.iter().find(|r| after.net(r.net) == name) else {
            // What only hangs on a program or a load of its own may come and go.
            if rail.most > 1e-3 && rail.volts.abs() > 0.5 {
                out.push(format!("{name} has no voltage any more"));
            }
            continue;
        };
        if (new.volts - rail.volts).abs() > rail.volts.abs().max(0.5) * MOVES {
            out.push(format!("{name} has {} V instead of {} V", three(new.volts), three(rail.volts)));
        }
    }
    // The same note with other numbers was there before.
    let plain = |text: &str| -> String { text.chars().filter(|c| c.is_alphabetic()).collect() };
    let about = |p: &Powered, n: &ecad_bench::Note| (n.part.map(|i| p.name(i)), plain(&n.text));
    let known: HashSet<_> = before.report.notes.iter().filter(|n| n.is_bad).map(|n| about(before, n)).collect();
    let known_parts: HashSet<_> = known.iter().filter_map(|k| k.0.clone()).collect();
    for note in after.report.notes.iter().filter(|n| n.is_bad && n.during.is_none()) {
        let key = about(after, note);
        let is_known = known.contains(&key) || key.0.as_ref().is_some_and(|p| known_parts.contains(p));
        if !is_known && is_laid {
            out.push(note.text.trim_end_matches('.').to_owned());
        }
    }
    out
}
