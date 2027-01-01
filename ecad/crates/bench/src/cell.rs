//! Boards that run from a battery: how far down they work, and how warm it gets to fill it.

use ecad_say::{Said, say};
use crate::element::Does;
use crate::state::Other;
use crate::{Bench, Note, State, Work, three};
use std::collections::HashMap;

/// A cell counts as empty here, in volts. Below that its protection cuts it off soon.
pub(crate) const EMPTY: f64 = 3.0;
/// What a cell has most of the time.
pub(crate) const USUAL: f64 = 3.7;
/// The voltage that chargers fill a cell to.
pub(crate) const FULL: f64 = 4.2;

/// A supply that fails before the battery is empty.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fades {
    /// By its place in [`Bench::inputs`].
    pub input: usize,
    /// The supply that fails.
    pub net: ecad_board::NetId,
    /// Below this voltage of the battery, while all chips take their most.
    pub below: f64,
    /// What the supply has left then.
    pub volts: f64,
}

impl Bench<'_> {
    /// The state while the chargers work on batteries that are nearly empty, which is when they get
    /// warmest. `None` if there are none, or what they do isn't known.
    pub fn charging(&self, near: &State) -> Result<Option<State>, Said> {
        let has_one = self.elements.iter().any(|e| matches!(e.does, Does::Charger { .. }));
        let empty = |i: usize| Some(self.inputs[i].cells).filter(|c| *c > 0).map(|c| EMPTY * f64::from(c));
        let state = has_one
            .then(|| self.run_with(Work::Normal, true, &Other { near: Some(near), ..Other::of(&self.fed_with(empty)) }, &HashMap::new()))
            .transpose()?;
        Ok(state)
    }

    /// Supplies that get too low while a battery still has something in it. The voltages of the
    /// others are those of `most`.
    pub fn fades(&self, most: &State) -> Result<Vec<Fades>, Said> {
        /// So close is the voltage found, per cell.
        const STEP: f64 = 0.02;
        let mut out = Vec::new();
        for (i, input) in self.inputs.iter().enumerate().filter(|(_, input)| input.cells > 0) {
            let cells = f64::from(input.cells);
            let ends = [EMPTY * cells, input.volts.max(USUAL * cells)];
            out.extend(self.fade(most, i, ends, STEP * cells)?);
        }
        Ok(out)
    }

    /// The first supply that gets too low while the battery at an input goes down from `usual` to `empty` volts, found to
    /// a `step`.
    pub(crate) fn fade(&self, most: &State, i: usize, [empty, usual]: [f64; 2], step: f64) -> Result<Option<Fades>, String> {
        // The battery itself gets lower, which is no fault.
        let mut watched: Vec<_> = self.supplies(most);
        watched.retain(|s| {
            let is_good = s.wanted.is_some_and(|w| w.abs() > 0.5 && s.volts / w >= LEAST);
            is_good && !s.from.is_empty() && self.is_made(s)
        });
        let low = |state: &State| {
            let mut found = watched.iter().filter_map(|s| {
                let part = state.volts[s.net.0 as usize] / s.wanted?;
                (part < LEAST).then_some((s.net, part))
            });
            let first = found.next()?;
            Some(found.fold(first, |a, b| if b.1 < a.1 { b } else { a }).0)
        };
        let at = |volts: f64| {
            let own = |input: usize| (input == i).then_some(volts);
            self.run_changed(Work::Most, &self.fed_with(own), Some(most))
        };
        let Some(mut net) = low(&at(empty)?) else { return Ok(None) };
        let (mut bad, mut good) = (empty, usual);
        if low(&at(good)?).is_some() {
            return Ok(None);
        }
        let mut volts = 0.0;
        while good - bad > step {
            let middle = (bad + good) / 2.0;
            let state = at(middle)?;
            match low(&state) {
                Some(found) => (bad, net, volts) = (middle, found, state.volts[found.0 as usize]),
                None => good = middle,
            }
        }
        Ok(Some(Fades { input: i, net, below: good, volts }))
    }

    /// Whether a regulator holds a supply, so that it should not follow the battery.
    fn is_made(&self, supply: &crate::Supply) -> bool {
        supply
            .from
            .iter()
            .any(|&e| matches!(self.elements[e].does, Does::Linear { .. } | Does::Switching { .. }))
    }

    /// The same as notes for people.
    pub(crate) fn note_of(&self, f: &Fades) -> Note {
        let view = self.view();
        let (net, battery) = (view.net_name(f.net), view.net_name(self.inputs[f.input].net));
        let text = say!(
            "{net} gets too low once {battery} is below about {} V when all chips take their most, \
             so the board stops before the battery is empty.",
            three((f.below * 20.0).round() / 20.0)
        );
        Note { part: None, net: Some(f.net), during: None, is_bad: false, text }
    }
}

/// The part of its voltage that a supply needs at least.
pub(crate) const LEAST: f64 = 0.93;
