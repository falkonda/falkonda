//! How warm the whole board gets, and what that changes.

use crate::copper::{Copper, Losses};
use crate::element::{Does, End};
use crate::input::NOBODY;
use crate::{Bench, State, Work};
use ecad_board::NetId;
use ecad_heat::{Air, Body, Flow, Source, Spot, Warmth};
use ecad_roles::{Kind, NetKind};

const ROUNDS: usize = 3;
/// Parts with less power than this, in watts, don't get warm.
const LEAST: f64 = 1e-5;

impl Bench<'_> {
    pub fn air(&self) -> Air {
        let flow = if self.wind > 0.0 { Flow::Wind(self.wind) } else { Flow::Still };
        Air { celsius: self.around, flow }
    }

    /// The board as warmth sees it, in its case if it has one. `None` without an outline.
    pub fn warm_body(&self) -> Option<Body<'_>> {
        Some(self.in_case(Body::with(self.board, self.memory.clone())?))
    }

    /// The body of this board, in the case if it has one.
    pub(crate) fn in_case<'b>(&self, body: Body<'b>) -> Body<'b> {
        match &self.case {
            Some(case) => body.within(&**case),
            None => body,
        }
    }

    /// Finds out how warm the board and its parts get in a state.
    pub fn warm(&self, body: &Body, state: &mut State, losses: Option<&Losses>) -> Warmth {
        self.warm_from(body, state, losses, None)
    }

    fn warm_from(
        &self,
        body: &Body,
        state: &mut State,
        losses: Option<&Losses>,
        before: Option<&Warmth>,
    ) -> Warmth {
        let spots = losses.into_iter().flat_map(|l| &l.spots).flat_map(|s| &s.1);
        let spots: Vec<Spot> = spots.copied().collect();
        let warmth = body.warmth_from(self.air(), &self.sources(state), &spots, before);
        self.keep(body, state, &warmth);
        warmth
    }

    /// The same to about one part in a hundred, for hundreds of boards that are nearly like `before`.
    pub(crate) fn warm_about(&self, body: &Body, state: &mut State, before: Option<&Warmth>) -> Warmth {
        let warmth = body.warmth_about(self.air(), &self.sources(state), before);
        self.keep(body, state, &warmth);
        warmth
    }

    fn sources(&self, state: &State) -> Vec<Source> {
        let parts = (0..state.watts.len() as u32).filter(|&p| state.watts[p as usize] > LEAST);
        let view = self.view();
        let cables = self.cables(state);
        let mut all: Vec<Source> = parts
            .filter(|p| !cables.iter().any(|c| c.0 == *p))
            .map(|p| Source::new(p, view.footprint(p), state.watts[p as usize]))
            .collect();
        all.extend(cables.iter().map(|&(p, wires, amps)| Source::cable(p, state.watts[p as usize], wires, amps)));
        all
    }

    /// The connectors at which a cable must hang, as current comes in or goes out there, with its wires and the current.
    /// In a case it leads to air that isn't known, so that none counts there.
    fn cables(&self, state: &State) -> Vec<(u32, usize, f64)> {
        /// Less doesn't tell whether anything is plugged in, in amperes.
        const FLOWS: f64 = 1e-4;
        let view = self.view();
        let mut found: Vec<(u32, usize, f64)> = Vec::new();
        if self.case.is_some() {
            return found;
        }
        let mut add = |part: u32, amps: f64| {
            let is_one = view.part_kind(part) == Kind::Connector || view.is_plug(part);
            if !is_one || view.is_absent(part) || amps < FLOWS {
                return;
            }
            match found.iter_mut().find(|f| f.0 == part) {
                Some(own) => (own.1, own.2) = (own.1 + 1, own.2.max(amps)),
                None => {
                    let has_ground = view.pads(part).any(|r| view.kind(r) == NetKind::Ground);
                    found.push((part, 1 + usize::from(has_ground), amps));
                }
            }
        };
        for input in &self.inputs {
            let amps = state.amps.get(input.element).and_then(|a| a.first()).map_or(0.0, |a| a.abs());
            if let Some(part) = input.part {
                add(part, amps);
            }
        }
        for (e, amps) in self.elements.iter().zip(&state.amps) {
            let (NOBODY, End::Net(net)) = (e.part, e.ends[0]) else { continue };
            if !matches!(e.does, Does::Load { .. }) {
                continue;
            }
            // Where a load is told of a supply, it hangs on the connector for it.
            let plug = view.on(net).iter().map(|r| r.part).filter(|&p| view.is_entry(p) && !view.is_absent(p));
            if let Some(part) = plug.min_by_key(|&p| view.by_number(p).len()) {
                add(part, amps.first().map_or(0.0, |a| a.abs()));
            }
        }
        found
    }

    fn keep(&self, body: &Body, state: &mut State, warmth: &Warmth) {
        let view = self.view();
        let celsius = |p: u32| {
            let f = view.footprint(p);
            let below = || warmth.at(body, f.transform.translate, f.side);
            warmth.parts.get(&p).copied().or_else(below).unwrap_or(self.around)
        };
        state.celsius = (0..state.watts.len() as u32).map(celsius).collect();
    }

    /// Powers the board up like [`Bench::run_in_copper`], with copper that is as warm as the board
    /// gets by it.
    pub fn run_warm(
        &self,
        copper: &mut Copper,
        body: &Body,
        work: Work,
    ) -> Result<(State, Losses, Warmth), String> {
        let mut round = 0;
        let mut before: Option<Warmth> = None;
        loop {
            let (mut state, losses) = self.run_in_copper(copper, work)?;
            let warmth = self.warm_from(body, &mut state, Some(&losses), before.as_ref());
            let mean = |(net, spots): &(NetId, Vec<Spot>)| {
                let all: f64 = spots.iter().map(|s| s.watts).sum();
                let celsius =
                    spots.iter().map(|s| s.watts * warmth.at(body, s.at, s.layer).unwrap_or(0.0));
                (all > 0.0).then(|| (*net, celsius.sum::<f64>() / all))
            };
            round += 1;
            if !copper.learn(losses.spots.iter().filter_map(mean)) || round == ROUNDS {
                return Ok((state, losses, warmth));
            }
            before = Some(warmth);
        }
    }
}
