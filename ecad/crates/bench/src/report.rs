//! Everything that a board on the bench tells, in one go and in the form in which it is shown.

use crate::copper::Losses;
use crate::ages::Ages;
use crate::life::Life;
use crate::lost::Lost;
use crate::state::State;
use crate::spread::Spreads;
use crate::strain::{Choice, Strain};
use crate::{Bench, Copper, Grade, Memory, Noise, Note, Settings, Story, Work};
use ecad_board::{Board, Layer, NetId};
use ecad_heat::{Body, Map, Warmth};
use ecad_intent::Intent;
use ecad_roles::{Drawn, Pins, Roles};
use ecad_rules::{NoShapes, Rules};
use ecad_schematic::Design;
use std::collections::BTreeMap;
use std::sync::Arc;

/// A supply that carries less than this, in amperes, is not in use.
const USED: f64 = 1e-5;
/// So many parts are moved to the ends of their tolerance. Hardly any board has more that matter.
const MOVED: usize = 120;
/// Parts with less power than this, in watts, are only as warm as others make them.
const OWN: f64 = 1e-3;

/// A board in all states that matter.
#[derive(Clone, Debug)]
pub struct Runs {
    pub normal: State,
    /// With all chips at their most.
    pub most: State,
    /// With its batteries empty and its chargers at work, if it has any.
    pub charging: Option<State>,
    /// With batteries full and empty, or at both ends of the voltage that a connector tells.
    pub extremes: Vec<State>,
    /// How far voltages can be off, as no part has exactly its value.
    pub spreads: Spreads,
    /// What is lost in the copper, and how warm the board gets. Both belong to `most`.
    pub losses: Losses,
    pub warmth: Warmth,
    /// From being plugged in on, or why that can't be told.
    pub story: Result<Story, String>,
    /// The same losses, place by place.
    pub lost: Vec<Lost>,
    /// How quiet the supplies are while all chips take their most.
    pub noise: Noise,
}

/// A part that makes heat.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hot {
    pub part: u32,
    /// Watts in normal use, and at most.
    pub normal: f64,
    pub most: f64,
    /// Inside, at most.
    pub celsius: f64,
}

impl Runs {
    /// Everything at rest that parts have to bear.
    pub fn states(&self) -> Vec<&State> {
        [&self.normal, &self.most].into_iter().chain(&self.charging).chain(&self.extremes).collect()
    }

    /// The state in which a part has the most power. Chargers only work while they charge.
    pub fn hardest(&self, part: u32) -> &State {
        let watts = |s: &State| s.watts[part as usize];
        self.charging.as_ref().filter(|s| watts(s) > watts(&self.most)).unwrap_or(&self.most)
    }
}

impl Bench<'_> {
    /// Powers the board up in all states.
    pub fn run_all(&self, body: &Body) -> Result<Runs, String> {
        if self.inputs.is_empty() {
            return Err("no supply was found on this board, so there is nothing to power up".into());
        }
        let mut copper: Copper = self.copper();
        let (normal, _) = self.run_in_copper(&mut copper, Work::Normal)?;
        let normal = &normal;
        // What doesn't need each other is done at the same time.
        let at_most = || {
            let (most, losses, warmth) = self.run_warm(&mut copper, body, Work::Most)?;
            let (lost, (story, noise)) = rayon::join(
                || self.lost(&copper, &most, &losses),
                || rayon::join(|| self.story(normal, &most), || self.noise(&most)),
            );
            Ok((most, losses, warmth, lost, story, noise))
        };
        let warmed = |mut state: State| {
            self.warm(body, &mut state, None);
            state
        };
        let charging = || Ok(self.charging(normal)?.map(warmed));
        let others = || {
            let (spreads, extremes) = rayon::join(|| self.spreads(normal, MOVED), || self.extremes(normal));
            Ok((spreads?, extremes?))
        };
        let (at_most, (others, (charging, normal))) = rayon::join(at_most, || {
            rayon::join(others, || rayon::join(charging, || warmed(normal.clone())))
        });
        let (most, losses, warmth, lost, story, noise) = at_most.map_err(|e: String| e)?;
        let (spreads, extremes) = others.map_err(|e: String| e)?;
        let charging = charging.map_err(|e: String| e)?;
        Ok(Runs { normal, most, charging, extremes, spreads, losses, lost, warmth, story, noise })
    }

    /// The parts that make heat, the warmest first.
    pub fn hot(&self, runs: &Runs) -> Vec<Hot> {
        let parts = 0..self.parts.len() as u32;
        let mut out: Vec<Hot> = parts
            .map(|part| {
                let state = runs.hardest(part);
                let normal = runs.normal.watts[part as usize];
                let most = state.watts[part as usize];
                Hot { part, normal, most, celsius: self.celsius(state, part) }
            })
            .filter(|h| h.most > OWN)
            .collect();
        out.sort_by(|a, b| b.celsius.total_cmp(&a.celsius));
        out
    }

    /// How warm each part gets, also those that only take on the warmth of others.
    fn inside(&self, runs: &Runs) -> Vec<Option<f64>> {
        let celsius = |(i, p): (usize, &crate::Stand)| {
            (p.grade != Grade::Out).then(|| self.celsius(runs.hardest(i as u32), i as u32))
        };
        self.parts.iter().enumerate().map(celsius).collect()
    }

    /// What a person should look at in any of the states.
    pub fn all_notes(&self, runs: &Runs, body: &Body) -> Vec<Note> {
        let mut notes = self.notes(&runs.normal, &runs.most, runs.charging.as_ref());
        notes.extend(self.strain_notes(&self.strains(&runs.states())));
        notes.extend(self.spread_notes(&runs.spreads));
        notes.extend(self.copper_notes(&runs.most, &runs.losses));
        notes.extend(self.warm_note(&runs.most, body, &runs.warmth));
        notes.extend(runs.story.iter().flat_map(|story| self.story_notes(story)));
        notes.extend(self.noise_notes(&runs.noise));
        notes.extend(self.life_notes(&self.lives(runs)));
        // What can kill comes first.
        notes.splice(0..0, self.mains_note());
        notes
    }

    /// Where power comes from, as far as it is used.
    fn fed(&self, runs: &Runs) -> Vec<Fed> {
        let fed = self.inputs.iter().map(|i| Fed {
            net: i.net,
            part: i.part,
            volts: i.volts,
            is_guess: i.is_guess,
            is_mains: i.is_mains,
            amps: -runs.most.amps[i.element][0],
        });
        fed.filter(|f| f.amps.abs() > USED).collect()
    }

    fn rails(&self, runs: &Runs) -> Vec<Rail> {
        let lost = |net: NetId| {
            let way = runs.losses.ways.iter().find(|w| w.net == net)?;
            way.to.first().map(|r| (r.volts.abs(), r.part))
        };
        let normal = self.supplies(&runs.normal);
        let mut out: Vec<Rail> = Vec::new();
        for s in self.supplies(&runs.most) {
            let amps = normal.iter().find(|n| n.net == s.net).map_or(0.0, |n| n.amps);
            let most = s.amps.max(amps);
            if most < USED {
                continue;
            }
            let from = s.from.first().map(|&e| self.elements[e].part);
            let from = from.filter(|&p| (p as usize) < self.parts.len());
            out.push(Rail { net: s.net, volts: s.volts, amps, most, from, lost: lost(s.net) });
        }
        out.sort_by(|a, b| (b.volts * b.most).abs().total_cmp(&(a.volts * a.most).abs()));
        out
    }
}

/// Where power comes onto the board.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fed {
    pub net: NetId,
    pub part: Option<u32>,
    pub volts: f64,
    pub is_guess: bool,
    pub is_mains: bool,
    /// At most.
    pub amps: f64,
}

/// A supply of the board.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rail {
    pub net: NetId,
    /// While all take their most.
    pub volts: f64,
    /// What is taken from it in normal use, and at most.
    pub amps: f64,
    pub most: f64,
    /// The part that gives most of it.
    pub from: Option<u32>,
    /// Volts that are lost in the copper on the way to the part that is worst off.
    pub lost: Option<(f64, u32)>,
}

/// What a board does when it is powered up, kept without the board.
#[derive(Clone, Debug)]
pub struct Report {
    pub fed: Vec<Fed>,
    /// Those with the most power first.
    pub rails: Vec<Rail>,
    /// The warmest first.
    pub hot: Vec<Hot>,
    /// How warm each part gets inside, at most, by its number. None for those that have no model, as nobody
    /// knows what they add to the warmth of the board below them.
    pub inside: Vec<Option<f64>>,
    /// What already happens in normal use first.
    pub notes: Vec<Note>,
    /// What parts have to bear, the closest to its limit first.
    pub strains: Vec<Strain>,
    /// What voltage the capacitors need that don't say theirs.
    pub choices: Vec<Choice>,
    /// How far supplies and what chips measure can be off.
    pub spreads: Spreads,
    /// How warm the front and the back get, both on one scale from the air to the warmest place.
    pub maps: [Map; 2],
    pub scale: (f64, f64),
    /// The case, if the board is in one.
    pub around: Option<ecad_heat::Around>,
    /// Watts that warm the board.
    pub watts: f64,
    /// From being plugged in on, if that can be told.
    pub story: Option<Story>,
    pub noise: Noise,
    /// What nets lose along their copper, the most first.
    pub lost: Vec<Lost>,
    /// How long parts last that age by themselves, the shortest first.
    pub lives: Vec<Life>,
    /// The same for all that wears out or gets empty.
    pub ages: Ages,
    /// What it takes while everything sleeps, if anything feeds it.
    pub asleep: Option<crate::Asleep>,
    /// Parts whose model is a guess, and those that have none.
    pub guessed: Vec<u32>,
    /// Chips and other parts with figures that are usual for their family, which nobody has compared
    /// with their data sheets.
    pub typical: Vec<u32>,
    pub left_out: Vec<u32>,
    /// Parts that run a program, which is not simulated.
    pub programs: Vec<u32>,
}

/// Fills the areas of a board if a net has some of which none ever was.
pub fn filled(mut board: Board) -> Result<Board, String> {
    let mut has_copper: BTreeMap<u32, bool> = BTreeMap::new();
    let areas = board.zones.iter().filter(|z| z.keepout.is_none() && z.net != NetId::NONE);
    for z in areas.filter(|z| z.layers.iter().any(Layer::is_copper)) {
        *has_copper.entry(z.net.0).or_default() |= !z.fills.is_empty();
    }
    if has_copper.values().any(|has| !has) {
        let new = ecad_fill::refill(board.clone());
        board.edit("Fill zones", |e| new.store(e)).map_err(|e| e.to_string())?;
    }
    Ok(board)
}

/// What the board says about its pins, or else its schematic and the library.
pub fn all_pins(board: &Board, design: Option<&Design>) -> Pins {
    match board.footprints.iter().any(|f| Pins::are_missing(board, f)) {
        true => crate::pins(board, design),
        false => Pins::default(),
    }
}

impl Report {
    /// Powers a board up. `design` is its schematic, if there is one.
    pub fn of(board: Board, design: Option<&Design>, know: &Settings) -> Result<Report, String> {
        Report::again(board, design, know, &Arc::default())
    }

    /// The same after something was changed. Only what the change touches is worked out anew, all else comes
    /// from the memory that the last ones filled. What comes out is the same as without one, to the last
    /// digit.
    pub fn again(board: Board, design: Option<&Design>, know: &Settings, memory: &Arc<Memory>) -> Result<Report, String> {
        memory.next();
        let board = filled(board)?;
        let (body, (roles, intent)) = rayon::join(
            || Body::with(&board, memory.clone()),
            || {
                let roles = Roles::with_pins(&board, &Drawn::default(), &all_pins(&board, design));
                let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
                (roles, intent)
            },
        );
        let body = body.ok_or("this board has no outline yet")?;
        let bench = Bench::new(&board, &roles, &intent, know).with_memory(memory.clone());
        let body = bench.in_case(body);
        let runs = bench.run_all(&body)?;
        let sides = [Layer::F_CU, Layer::B_CU].map(|l| runs.warmth.warmest(&body, l));
        let warmest = sides.iter().flatten().map(|s| s.1).fold(know.around + 1.0, f64::max);
        let scale = (know.around, warmest);
        let mut notes = bench.all_notes(&runs, &body);
        let lives = bench.lives(&runs);
        let ages = bench.ages(&runs, &lives);
        notes.extend(bench.age_notes(&ages));
        notes.sort_by_key(|n| !n.is_bad);
        let of = |grade: Grade| -> Vec<u32> {
            let parts = 0..bench.parts.len() as u32;
            parts.filter(|&p| bench.parts[p as usize].grade == grade).collect()
        };
        Ok(Report {
            fed: bench.fed(&runs),
            rails: bench.rails(&runs),
            hot: bench.hot(&runs),
            inside: bench.inside(&runs),
            notes,
            strains: bench.strains(&runs.states()),
            choices: bench.choices(&runs.states()),
            lives,
            ages,
            asleep: bench.asleep().ok().flatten(),
            spreads: runs.spreads,
            maps: runs.warmth.maps(&body, scale.0, scale.1),
            scale,
            watts: runs.warmth.watts,
            around: runs.warmth.around.clone(),
            story: runs.story.ok(),
            noise: runs.noise,
            lost: runs.lost,
            guessed: of(Grade::Guess),
            typical: bench.typical(),
            left_out: of(Grade::Out),
            programs: bench.programs(),
        })
    }
}
