//! A board that is powered up, in the open air and in its case.

use ecad_say::{Said, say, word};
use crate::fitted::Fitted;
use crate::inside::Inside;
use crate::look::{Finding, Look, of_heat};
use crate::setup::Setup;
use ecad_bench::{Bench, Settings};
use ecad_board::Layer;
use ecad_heat::{Air, Around, Body, Flow, Source, Warmth};
use ecad_intent::Intent;
use std::sync::Arc;

const NO_OUTLINE: &str = word!("this board has no outline yet");

#[derive(Clone, Debug)]
pub struct Warm {
    pub watts: f64,
    pub around: Around,
    /// How warm it is outside of the case.
    pub outside: f64,
    /// Of each part that gets warm, in the open air and in the case. The warmest first.
    pub parts: Vec<(u32, f64, f64)>,
    /// The warmest place of the board itself, the same way.
    pub board: [f64; 2],
    pub about: Arc<Inside>,
    /// Only the heat that somebody told, as nothing feeds the board.
    pub is_told: bool,
    /// Watts that other boards in the same case make.
    pub others: f64,
}

/// A board that has run.
#[derive(Clone, Debug)]
pub(crate) struct Run {
    /// Parts with their warmth.
    pub parts: Vec<(u32, f64)>,
    /// The warmest place of the board.
    pub board: f64,
    pub watts: f64,
    pub around: Option<Around>,
    /// What each part turns into heat.
    pub heats: Vec<(u32, f64)>,
    /// The voltage of each net, and what each input takes: its connector, its net and amperes.
    pub volts: Vec<f64>,
    pub takes: Vec<(Option<u32>, u32, f64)>,
}

impl Warm {
    /// `about` is the case as [`Look::inside`] gives it. `settings` say how the board is used; a case in them doesn't count.
    pub fn new(about: Arc<Inside>, fitted: &Fitted, intent: &Intent, mut settings: Settings) -> Result<Warm, Said> {
        // Wind outside is no wind for the board, so there is none in the open air either.
        let wind = std::mem::replace(&mut settings.wind, 0.0);
        settings.case = None;
        let is_told = Bench::new(fitted.board, fitted.roles, intent, &settings).inputs.is_empty();
        if is_told && settings.heat.is_empty() {
            return Err(say!("nothing was found that feeds this board"));
        }
        let run = |settings: &Settings| if is_told { by_word(fitted, settings) } else { powered(fitted, intent, settings) };
        let mut boxed = settings.clone();
        boxed.wind = wind;
        boxed.case = Some(about.clone());
        let (open, boxed) = rayon::join(|| run(&settings), || run(&boxed));
        Warm::told(open?, boxed?, about, settings.around, is_told, 0.0)
    }

    /// Joins what a board did in the open air and in its case.
    pub(crate) fn told(open: Run, boxed: Run, about: Arc<Inside>, outside: f64, is_told: bool, others: f64) -> Result<Warm, Said> {
        let around = boxed.around.ok_or_else(|| say!("the case has no size"))?;
        let open_at = |part: u32| open.parts.iter().find(|f| f.0 == part).map_or(outside, |f| f.1);
        let mut parts: Vec<(u32, f64, f64)> = boxed.parts.iter().map(|&(p, c)| (p, open_at(p), c)).collect();
        parts.sort_by(|a, b| b.2.total_cmp(&a.2));
        Ok(Warm { watts: boxed.watts, around, outside, parts, board: [open.board, boxed.board], about, is_told, others })
    }

    /// The same from what was said about the case.
    pub fn of(look: &Look, fitted: &Fitted, setup: &Setup, intent: &Intent, mut settings: Settings) -> Result<Warm, Said> {
        setup.heats(fitted.board, &mut settings);
        Warm::new(Arc::new(look.inside(fitted, setup)?), fitted, intent, settings)
    }

    /// What is too warm to touch.
    pub fn findings(&self) -> Vec<Finding> {
        of_heat(&self.about, &self.around, self.outside)
    }

    /// Which way the warmth goes, in a sentence or two.
    pub fn says(&self) -> Said {
        let by = |w: f64| Said::measure(format!("{} %", (100.0 * w / (self.watts + self.others).max(1e-9)).round()));
        let three = |v: f64| Said::measure(ecad_bench::three(v));
        let (around, open) = (&self.around, self.about.open_area() / 100.0);
        match around.flow > 0.001 {
            true => say!(
                "{} litres of air a minute go through openings of {} cm², and take {} of the warmth. The walls take {}.",
                three(around.flow),
                three(open),
                by(around.by_air),
                by(around.by_walls)
            ),
            false if open > 0.05 => say!("Air hardly goes through its openings of {} cm², as they are all at one height. Some below and some above let it through.", three(open)),
            false => say!("All warmth goes through the walls, as there are no openings for air."),
        }
    }
}

fn warmest(warmth: &Warmth, body: &Body, around: f64) -> f64 {
    [Layer::F_CU, Layer::B_CU].iter().filter_map(|l| warmth.warmest(body, *l)).map(|w| w.1).fold(around, f64::max)
}

pub(crate) fn powered(fitted: &Fitted, intent: &Intent, settings: &Settings) -> Result<Run, Said> {
    let bench = Bench::new(fitted.board, fitted.roles, intent, settings);
    let body = bench.warm_body().ok_or_else(|| Said::known(NO_OUTLINE))?;
    let runs = bench.run_all(&body)?;
    let hot = bench.hot(&runs);
    let (parts, heats) = hot.iter().map(|h| ((h.part, h.celsius), (h.part, h.most))).unzip();
    let takes = bench.inputs.iter().map(|i| (i.part, i.net.0, (-runs.most.amps[i.element][0]).max(0.0))).collect();
    let board = warmest(&runs.warmth, &body, settings.around);
    Ok(Run { parts, board, watts: runs.warmth.watts, around: runs.warmth.around, heats, volts: runs.normal.volts, takes })
}

/// Only with the heat of parts that somebody told.
pub(crate) fn by_word(fitted: &Fitted, settings: &Settings) -> Result<Run, Said> {
    let mut body = Body::new(fitted.board).ok_or_else(|| Said::known(NO_OUTLINE))?;
    if let Some(case) = &settings.case {
        body = body.within(&**case);
    }
    let sources: Vec<Source> = settings.heat.iter().map(|&(p, watts)| Source::new(p, &fitted.board.footprints[p as usize], watts)).collect();
    let flow = if settings.wind > 0.0 { Flow::Wind(settings.wind) } else { Flow::Still };
    let warmth = body.warmth(Air { celsius: settings.around, flow }, &sources, &[]);
    let parts = settings.heat.iter().filter_map(|h| Some((h.0, *warmth.parts.get(&h.0)?))).collect();
    let board = warmest(&warmth, &body, settings.around);
    Ok(Run { parts, board, watts: warmth.watts, around: warmth.around, heats: settings.heat.clone(), volts: Vec::new(), takes: Vec::new() })
}
