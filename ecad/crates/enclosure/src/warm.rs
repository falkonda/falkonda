//! A board that is powered up, in the open air and in its case.

use crate::fitted::Fitted;
use crate::inside::Inside;
use crate::look::{Finding, Look, of_heat};
use crate::setup::Setup;
use ecad_bench::{Bench, Settings};
use ecad_board::Layer;
use ecad_heat::{Air, Around, Body, Flow, Source, Warmth};
use ecad_intent::Intent;
use std::sync::Arc;

const NO_OUTLINE: &str = "this board has no outline yet";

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
}

/// Parts with their warmth, that of the board, all heat, and what became of the case.
type Run = (Vec<(u32, f64)>, f64, f64, Option<Around>);

impl Warm {
    /// `about` is the case as [`Look::inside`] gives it. `settings` say how the board is used; a case in them doesn't count.
    pub fn new(about: Arc<Inside>, fitted: &Fitted, intent: &Intent, mut settings: Settings) -> Result<Warm, String> {
        // Wind outside is no wind for the board, so there is none in the open air either.
        let wind = std::mem::replace(&mut settings.wind, 0.0);
        settings.case = None;
        let is_told = Bench::new(fitted.board, fitted.roles, intent, &settings).inputs.is_empty();
        if is_told && settings.heat.is_empty() {
            return Err("nothing was found that feeds this board".to_owned());
        }
        let run = |settings: &Settings| if is_told { by_word(fitted, settings) } else { powered(fitted, intent, settings) };
        let mut boxed = settings.clone();
        boxed.wind = wind;
        boxed.case = Some(about.clone());
        let (open, boxed) = rayon::join(|| run(&settings), || run(&boxed));
        let ((first, open, _, _), (second, inside, watts, around)) = (open?, boxed?);
        let around = around.ok_or("the case has no size")?;
        let open_at = |part: u32| first.iter().find(|f| f.0 == part).map_or(settings.around, |f| f.1);
        let mut parts: Vec<(u32, f64, f64)> = second.iter().map(|&(p, c)| (p, open_at(p), c)).collect();
        parts.sort_by(|a, b| b.2.total_cmp(&a.2));
        Ok(Warm { watts, around, outside: settings.around, parts, board: [open, inside], about, is_told })
    }

    /// The same from what was said about the case.
    pub fn of(look: &Look, fitted: &Fitted, setup: &Setup, intent: &Intent, mut settings: Settings) -> Result<Warm, String> {
        setup.heats(fitted.board, &mut settings);
        Warm::new(Arc::new(look.inside(fitted, setup)?), fitted, intent, settings)
    }

    /// What is too warm to touch.
    pub fn findings(&self) -> Vec<Finding> {
        of_heat(&self.about, &self.around, self.outside)
    }

    /// Which way the warmth goes, in a sentence or two.
    pub fn says(&self) -> String {
        let by = |w: f64| format!("{} %", (100.0 * w / self.watts.max(1e-9)).round());
        let (around, open) = (&self.around, self.about.open_area() / 100.0);
        match around.flow > 0.001 {
            true => format!(
                "{} litres of air a minute go through openings of {} cm², and take {} of the warmth. The walls take {}.",
                ecad_bench::three(around.flow),
                ecad_bench::three(open),
                by(around.by_air),
                by(around.by_walls)
            ),
            false if open > 0.05 => format!("Air hardly goes through its openings of {} cm², as they are all at one height. Some below and some above let it through.", ecad_bench::three(open)),
            false => "All warmth goes through the walls, as there are no openings for air.".to_owned(),
        }
    }
}

fn warmest(warmth: &Warmth, body: &Body, around: f64) -> f64 {
    [Layer::F_CU, Layer::B_CU].iter().filter_map(|l| warmth.warmest(body, *l)).map(|w| w.1).fold(around, f64::max)
}

fn powered(fitted: &Fitted, intent: &Intent, settings: &Settings) -> Result<Run, String> {
    let bench = Bench::new(fitted.board, fitted.roles, intent, settings);
    let body = bench.warm_body().ok_or(NO_OUTLINE)?;
    let runs = bench.run_all(&body)?;
    let hot = bench.hot(&runs).iter().map(|h| (h.part, h.celsius)).collect();
    let board = warmest(&runs.warmth, &body, settings.around);
    Ok((hot, board, runs.warmth.watts, runs.warmth.around))
}

/// Only with the heat of parts that somebody told.
fn by_word(fitted: &Fitted, settings: &Settings) -> Result<Run, String> {
    let mut body = Body::new(fitted.board).ok_or(NO_OUTLINE)?;
    if let Some(case) = &settings.case {
        body = body.within(&**case);
    }
    let sources: Vec<Source> = settings.heat.iter().map(|&(p, watts)| Source::new(p, &fitted.board.footprints[p as usize], watts)).collect();
    let flow = if settings.wind > 0.0 { Flow::Wind(settings.wind) } else { Flow::Still };
    let warmth = body.warmth(Air { celsius: settings.around, flow }, &sources, &[]);
    let hot = settings.heat.iter().filter_map(|h| Some((h.0, *warmth.parts.get(&h.0)?))).collect();
    let board = warmest(&warmth, &body, settings.around);
    Ok((hot, board, warmth.watts, warmth.around))
}
