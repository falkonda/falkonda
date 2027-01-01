//! Fewer vias on boards with room. The price that is best while everything looks for a place is too low once there is one for
//! all: on small boards a person goes around another track where the plan went below it. So such a board is routed once more
//! with vias that are much dearer, and the better one of the two is taken.

use crate::task::Task;
use crate::{Copper, Outcome, Trial, alike, laid};
use ecad_compute::{Race, Watch};
use ecad_shape::Places;
use std::collections::BTreeMap;

/// What a via costs the second time, in millimetres of track.
const PRICE: f64 = 24.0;
/// So many millimetres of track are as bad as a via when the two are compared.
const WORTH: f64 = 12.0;
/// Whether fast signals and pairs are still about as short: they may get so many times longer, and a millimetre.
pub(crate) fn is_as_short(old: f64, new: f64) -> bool {
    new <= 1.05 * old + 1.0
}
/// The second time may take so many times more steps than the first.
const TIMES: u64 = 8;
/// Where the first time took more steps, the board has little room, or would take minutes more.
const MOST: u64 = 40_000_000;

/// The copper that a person would have to pay for, in millimetres of track. Tracks on layers with planes cut them.
fn cost(out: &Outcome, task: &Task) -> f64 {
    let price = |l| task.layers.iter().position(|o| *o == l).map_or(1.0, |i| task.prices[i] as f64);
    let tracks = out.copper.tracks.iter().map(|t| t.a.distance(t.b) / 1e6 * price(t.layer));
    tracks.sum::<f64>() + WORTH * out.copper.vias.len() as f64
}

/// How long the tracks of fast signals and of pairs are, by the number of the net on the board.
pub(crate) fn fast_ones(copper: &Copper, task: &Task) -> BTreeMap<u32, f64> {
    let pairs = task.pairs.iter().flat_map(|p| p.nets);
    let fast = (0..task.nets.len() as u32).filter(|&n| task.nets[n as usize].edge.is_some());
    let mut long: BTreeMap<u32, f64> = fast.chain(pairs).map(|n| (task.on_board(n), 0.0)).collect();
    for t in &copper.tracks {
        long.entry(t.net.0).and_modify(|l| *l += t.a.distance(t.b) / 1e6);
    }
    long
}

impl Trial<'_> {
    /// Takes a board that is connected and tries it with dearer vias. The first time took so many `steps`.
    pub(crate) fn with_fewer_vias(self, first: Outcome, steps: u64, watch: &Watch) -> Outcome {
        let is_easy = first.open.is_empty() && first.wanted <= laid::LARGE && steps <= MOST;
        // Who says what a via costs gets that. Trials of a placement want an answer soon.
        let is_free = self.task.plan.via_price.is_none() && !watch.is_in_race() && !watch.is_late();
        if !is_easy || !is_free || first.copper.vias.is_empty() {
            return first;
        }
        // Where most of a board is equal circuits, one of them is enough, and the vias of all others are gone at once.
        if let Some((with, copper)) = alike::only_alike(self.board, self.task, &first) {
            let task = Task::planned(&with, self.rules, &Places::new(&with), self.task.plan.clone());
            let own = Race::new(TIMES * steps).part(&watch.quiet_part());
            let (mut second, _) = Trial { task: &task, board: &with, ..self }.run_at(PRICE, false, false, &own, &Default::default());
            second.copper.tracks.extend(copper.tracks);
            second.copper.vias.extend(copper.vias);
            second.wanted = first.wanted;
            if self.is_better(&first, &second, steps, &own) {
                return second;
            }
        }
        let own = Race::new(TIMES * steps).part(&watch.quiet_part());
        let (second, _) = self.run_at(PRICE, false, false, &own, &Default::default());
        if self.is_better(&first, &second, steps, &own) { second } else { first }
    }

    fn is_better(&self, first: &Outcome, second: &Outcome, steps: u64, own: &Watch) -> bool {
        // Fast signals and pairs keep the short way, whatever that takes.
        let is_as_fast = fast_ones(&first.copper, self.task).into_iter().zip(fast_ones(&second.copper, self.task)).all(|(a, b)| is_as_short(a.1, b.1));
        let is_better = is_as_fast && !own.is_late() && second.rank() <= first.rank() && cost(second, self.task) < cost(first, self.task);
        if self.log {
            let (vias, dear) = ([first, second].map(|o| o.copper.vias.len()), [first, second].map(|o| cost(o, self.task)));
            eprintln!("dearer vias: {steps} steps and {}, vias {vias:?}, cost {dear:.0?}, {} open, as fast: {is_as_fast}, taken: {is_better}", own.steps(), second.open.len());
        }
        is_better
    }
}
