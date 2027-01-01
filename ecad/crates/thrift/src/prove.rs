//! Makes a change on a copy, and keeps it only if nothing got worse.

use crate::LABEL;
use crate::look::{Hint, Todo};
use crate::values::Join;
use ecad_bench::{Report, Settings};
use ecad_board::{Board, Edit, EditError, Layer};
use ecad_edit::values::set_value;
use ecad_geom::{Nm, format_mm, pt};
use ecad_mend::Mender;
use ecad_outline::{Form, find, put};
use ecad_say::{Measure, Said, say};
use ecad_schematic::Design;
use ecad_sexpr::NodeId;
use ecad_table::{Change, check};
use std::collections::{BTreeMap, HashSet};

/// A change that does no harm.
#[derive(Clone, Debug)]
pub struct Done {
    /// The board with it, one step after the one that it was made from.
    pub board: Board,
    /// The same change for the schematic.
    pub design: Vec<Change>,
    /// What was done.
    pub words: Said,
    /// How it was proven, and what was left out and why.
    pub notes: Vec<Said>,
}

/// Why nothing was changed.
#[derive(Clone, PartialEq, Debug)]
pub struct No {
    pub words: Said,
    /// What is in the way.
    pub nodes: Vec<NodeId>,
}

impl No {
    fn new(words: Said) -> No {
        No { words, nodes: Vec::new() }
    }
}

/// How often what is in the way is left out and the rest tried again.
const ROUNDS: usize = 6;

/// Changes what a hint is about, on a copy. `know` is what the person told about its supplies.
pub fn prove(board: &Board, design: Option<&Design>, hint: &Hint, know: &Settings) -> Result<Done, No> {
    // The zones flow anew with each change. What that alone does to a board is no harm done by the change, so the board
    // that it is measured against has them filled anew too.
    let found = Mender::new(board.clone());
    let before = found.after_change(LABEL, |_| Ok(())).map_err(|e| No::new(say!("The copper zones could not be filled: {e}")))?;
    let simulated = Report::of(before.board().clone(), design, know);
    let proof = Proof { found, before, simulated, design, know };
    match &hint.todo {
        Todo::Nothing => Err(No::new(say!("This can only be changed by hand"))),
        Todo::Holes { hole, via, ring } => proof.holes(&hint.nodes, *hole, *via, *ring),
        Todo::Through => proof.through(&hint.nodes),
        Todo::Values => proof.values(&hint.joins),
        Todo::Size { to, radius } => {
            let (w, h) = to.size();
            let form = Form::Rectangle { width: w as Nm, height: h as Nm, radius: *radius };
            let center = pt(to.min.x + (w / 2) as Nm, to.min.y + (h / 2) as Nm);
            let old = find(proof.before.board());
            let after = proof.changed(|e| put(e, old.as_ref(), &form.paths(center), false).map(|_| ()))?;
            // The edge is drawn anew, so its findings can't be told apart by what they are about.
            let kinds = |m: &Mender| {
                let mut all: BTreeMap<String, (usize, _)> = BTreeMap::new();
                m.findings().for_each(|f| all.entry(format!("{:?}", f.kind)).or_insert((0, f.kind)).0 += 1);
                all
            };
            let was = kinds(&proof.before);
            if let Some((_, (_, kind))) = kinds(&after).into_iter().find(|(k, n)| n.0 > was.get(k).map_or(0, |w: &(usize, _)| w.0)) {
                return Err(No::new(say!("Something at the edge is in the way: the checks would find {} more", Said::known(kind.title()).inside())));
            }
            let note = proof.simulate(&after)?;
            let words = say!("The board is {} × {} mm now", mm(w as Nm), mm(h as Nm));
            Ok(Done { board: after.board().clone(), design: Vec::new(), words, notes: vec![proof.checked(&after), note] })
        }
    }
}

fn mm(v: Nm) -> Said {
    Said::measure(format_mm(v))
}

struct Proof<'a> {
    /// The board as it came.
    found: Mender,
    /// The same with its zones filled anew.
    before: Mender,
    simulated: Result<Report, Said>,
    design: Option<&'a Design>,
    know: &'a Settings,
}

impl Proof<'_> {
    fn checked(&self, after: &Mender) -> Said {
        let words = match after.findings().count() {
            0 => say!("All checks ran again and find nothing"),
            n => say!("All checks ran again and find nothing new, {n} as before"),
        };
        match self.before.new_since(&self.found).len() {
            0 => words,
            n => words.then(
                say!(
                    "{n} of them is there only because the copper zones were filled anew|\
                     {n} of them are there only because the copper zones were filled anew"
                ),
                ". ",
            ),
        }
    }

    fn changed(&self, change: impl FnOnce(&mut Edit) -> Result<(), EditError>) -> Result<Mender, No> {
        self.found.after_change(LABEL, change).map_err(|e| No::new(say!("This could not be changed: {e}")))
    }

    /// Whether the board still does what it did. Gives the sentence about it.
    fn simulate(&self, after: &Mender) -> Result<Said, No> {
        let before = match &self.simulated {
            Ok(before) => before,
            Err(why) => return Ok(say!("It was not simulated, before or after: {why}")),
        };
        let now = Report::of(after.board().clone(), self.design, self.know);
        let now = now.map_err(|why| No::new(say!("The simulation doesn't run with this change: {why}")))?;
        match worse(before, &now) {
            Some(why) => Err(No::new(say!("The simulation says that it does harm: {why}"))),
            None => Ok(say!("The simulation ran again, with the tolerance of all parts, and every voltage stays within its limits")),
        }
    }

    /// Changes all of them or nothing, as the price goes by the smallest. What stands in the way is told.
    fn whole(&self, nodes: &[NodeId], change: impl Fn(&mut Edit, NodeId) -> Result<(), EditError>) -> Result<Mender, Vec<NodeId>> {
        let (mut free, mut stuck): (Vec<NodeId>, Vec<NodeId>) = (nodes.to_vec(), Vec::new());
        let board = self.before.board();
        let locked: HashSet<NodeId> = board.vias.iter().filter(|v| v.locked).map(|v| v.node).collect();
        free.retain(|n| !locked.contains(n));
        stuck.extend(nodes.iter().filter(|n| locked.contains(n)));
        for _ in 0..ROUNDS {
            if free.is_empty() {
                break;
            }
            let Ok(after) = self.changed(|e| free.iter().try_for_each(|n| change(e, *n))) else { break };
            let new = after.new_since(&self.before);
            if new.is_empty() {
                return if stuck.is_empty() { Ok(after) } else { Err(stuck) };
            }
            let about: HashSet<NodeId> = new.iter().flat_map(|f| f.items.iter().map(|i| i.node)).collect();
            let near = |n: &NodeId| {
                let at = board.vias.iter().find(|v| v.node == *n).map(|v| v.position);
                at.is_some_and(|at| new.iter().any(|f| f.at.distance(at) < 1e6))
            };
            let (mut bad, mut good): (Vec<NodeId>, Vec<NodeId>) = free.iter().partition(|n| about.contains(n));
            if bad.is_empty() {
                (bad, good) = free.iter().partition(|n| near(n));
            }
            if bad.is_empty() {
                // Nobody knows which of them it is.
                return Err(nodes.to_vec());
            }
            stuck.extend(bad);
            free = good;
        }
        if stuck.is_empty() {
            stuck = free;
        }
        Err(stuck)
    }

    fn holes(&self, nodes: &[NodeId], hole: Nm, via: Nm, ring: Nm) -> Result<Done, No> {
        let size_of = |n: NodeId| self.before.board().vias.iter().find(|v| v.node == n).map_or(0, |v| v.largest_size());
        let after = self.whole(nodes, |e, n| {
            let size = size_of(n).max(hole + 2 * ring).max(via);
            e.change(n, |doc| {
                set_value(doc, n, "size", &format_mm(size))?;
                set_value(doc, n, "drill", &format_mm(hole))
            })?
        });
        let hole = mm(hole);
        let after = after.map_err(|stuck| {
            let words = match (stuck.len(), nodes.len()) {
                (1, 1) => say!("It has no room for a hole of {hole} mm"),
                (n, all) if n == all => say!("The {n} have no room for a hole of {hole} mm"),
                (n, all) => say!("{n} of {all} have no room for a hole of {hole} mm. As long as they stay, the price does too, so nothing was changed. Move them first"),
            };
            No { words, nodes: stuck }
        })?;
        let note = self.simulate(&after)?;
        let words = match nodes.len() {
            1 => say!("The hole is {hole} mm wide now"),
            n => say!("{n} holes are {hole} mm wide now"),
        };
        Ok(Done { board: after.board().clone(), design: Vec::new(), words, notes: vec![self.checked(&after), note] })
    }

    fn through(&self, nodes: &[NodeId]) -> Result<Done, No> {
        let after = self.whole(nodes, |e, n| {
            let names = [Layer::F_CU, Layer::B_CU].map(|l| format!("\"{}\"", e.layer_name(l)));
            e.change(n, |doc| {
                doc.remove_where(n, |doc, a| matches!(doc.raw(a), "blind" | "buried"));
                set_value(doc, n, "layers", &names.join(" "))
            })?
        });
        let after = after.map_err(|stuck| {
            let words = match (stuck.len(), nodes.len()) {
                (1, 1) => say!("It has something in its way on another layer"),
                (n, all) if n == all => say!("The {n} have something in their way on another layer"),
                (n, all) => say!("{n} of {all} have something in their way on another layer. As long as they stay, the price does too, so nothing was changed. Move them first"),
            };
            No { words, nodes: stuck }
        })?;
        let note = self.simulate(&after)?;
        let words = match nodes.len() {
            1 => say!("The via goes through the whole board now"),
            n => say!("All {n} vias go through the whole board now"),
        };
        Ok(Done { board: after.board().clone(), design: Vec::new(), words, notes: vec![self.checked(&after), note] })
    }


    fn values(&self, joins: &[Join]) -> Result<Done, No> {
        let changes_of = |joins: &[&Join]| -> Vec<Change> {
            let one = |j: &&Join| {
                let change = |column: &str, text: &str| Change { names: j.names.clone(), column: column.to_owned(), text: text.to_owned() };
                let mut out = vec![change("Value", &j.to)];
                out.extend(j.fields.iter().map(|(name, value)| change(name, value)));
                out
            };
            joins.iter().flat_map(one).collect()
        };
        let mut notes = Vec::new();
        // The same symbol can stand for several parts, if its sheet is used more than once.
        let (ready, clash): (Vec<&Join>, Vec<&Join>) = joins.iter().partition(|j| self.design.is_none_or(|d| fits(d, &changes_of(&[j]), j)));
        if !clash.is_empty() {
            let all: Vec<String> = clash.iter().map(|j| ecad_table::short(&j.names)).collect();
            notes.push(say!("{} stay: in the schematic they stand on a sheet that is used several times, or are missing", all.join(", ")));
        }
        if ready.iter().any(|j| !j.is_same) && let Err(why) = &self.simulated {
            return Err(No::new(say!("Other values need the simulation, and this board can't be simulated: {why}")));
        }
        let attempt = |joins: &[&Join]| -> Result<(Mender, Said), No> {
            let after = self.changed(|e| {
                let nodes: Vec<NodeId> = e.board().footprints.iter().map(|f| f.node).collect();
                for j in joins {
                    for &p in &j.parts {
                        e.set_field(nodes[p], "Value", &j.to)?;
                        j.fields.iter().try_for_each(|(name, value)| e.set_field(nodes[p], name, value))?;
                    }
                }
                Ok(())
            })?;
            if let Some(f) = after.new_since(&self.before).first() {
                return Err(No::new(say!("The checks would find something new: {}", Said::known(f.kind.title()).inside())));
            }
            let note = self.simulate(&after)?;
            Ok((after, note))
        };
        let (mut good, mut best) = (ready.clone(), None);
        match attempt(&ready) {
            _ if ready.is_empty() => {}
            Ok(done) => best = Some(done),
            // One after the other, to keep those that do no harm.
            Err(why) if ready.len() == 1 => return Err(why),
            Err(_) => {
                good.clear();
                for j in ready {
                    good.push(j);
                    match attempt(&good) {
                        Ok(done) => best = Some(done),
                        Err(why) => {
                            good.pop();
                            let names = ecad_table::short(&j.names);
                            notes.push(match j.names.len() {
                                1 => say!("{names} stays: {}", why.words),
                                _ => say!("{names} stay: {}", why.words),
                            });
                        }
                    }
                }
            }
        }
        let Some((after, note)) = best else {
            return Err(No::new(if notes.is_empty() { say!("Nothing was chosen") } else { Said::join(notes, ". ") }));
        };
        let words: Vec<Said> = good.iter().map(|j| {
            let names = ecad_table::short(&j.names);
            match (j.from == j.to, j.names.len()) {
                (true, 1) => say!("{names} is like the others with {} now", j.to),
                (true, _) => say!("{names} are like the others with {} now", j.to),
                (false, 1) => say!("{names} is {} now, not {}", j.to, j.from),
                (false, _) => say!("{names} are {} now, not {}", j.to, j.from),
            }
        }).collect();
        notes.splice(0..0, [self.checked(&after), note]);
        if self.design.is_none() {
            notes.push(say!("No schematic was found. Change it there too, or the next update brings the old values back"));
        }
        Ok(Done { board: after.board().clone(), design: changes_of(&good), words: Said::join(words, ". "), notes })
    }
}

/// Whether the schematic can have these changes.
fn fits(design: &Design, changes: &[Change], join: &Join) -> bool {
    let checked = check(design, changes);
    // A sheet that is used twice has one symbol for two parts. Then both have to be in here.
    let nodes: HashSet<(usize, NodeId)> = (design.parts.iter())
        .filter(|p| join.names.contains(&p.reference))
        .map(|p| (design.sheets[p.sheet].page, design.symbol(p).node))
        .collect();
    let is_shared = design.parts.iter().any(|p| {
        nodes.contains(&(design.sheets[p.sheet].page, design.symbol(p).node)) && !join.names.contains(&p.reference)
    });
    checked.unknown.is_empty() && checked.clash.is_empty() && !is_shared
}

/// What is worse on the second board, if anything.
fn worse(before: &Report, now: &Report) -> Option<Said> {
    // Notes change their numbers with everything, so only what they are about counts.
    let notes = |r: &Report| {
        let mut all: BTreeMap<String, (usize, Said)> = BTreeMap::new();
        for n in &r.notes {
            let words: String = n.text.english().chars().filter(|c| !c.is_ascii_digit() && *c != '.').collect();
            let key = format!("{:?} {:?} {:?} {} {words}", n.part, n.net, n.during, n.is_bad);
            all.entry(key).or_insert((0, n.text.clone())).0 += 1;
        }
        all
    };
    let was = notes(before);
    if let Some((_, (_, text))) = notes(now).into_iter().find(|(k, n)| n.0 > was.get(k).map_or(0, |w| w.0)) {
        return Some(text);
    }
    for s in &now.spreads.nets {
        let Some(old) = before.spreads.nets.iter().find(|o| o.net == s.net) else {
            // So little that it was not worth telling before.
            if s.worst < 0.01 * s.volts.abs() {
                continue;
            }
            return Some(say!("a voltage of {} V is no longer exact", Measure(&ecad_bench::three(s.volts))));
        };
        let slack = 0.002 * old.volts.abs();
        if s.volts + s.worst > old.volts + old.worst + slack || s.volts - s.worst < old.volts - old.worst - slack {
            let all = [old.volts, s.volts].map(ecad_bench::three);
            return Some(say!("a voltage of {} V could leave its range, at {} V", Measure(&all[0]), Measure(&all[1])));
        }
    }
    for s in now.strains.iter().filter(|s| s.share() > 0.8) {
        let old = before.strains.iter().filter(|o| o.part == s.part && o.what == s.what).map(|o| o.share()).fold(0.0, f64::max);
        if s.share() > 1.02 * old {
            return Some(say!("a part has to bear {}", s.shown()));
        }
    }
    None
}
