//! All of it from a board alone, for whoever has no bench yet.

use super::{Cycles, Scene, Watched};
use crate::live::{Lack, Live, Program, programs_near};
use crate::report::{all_pins, filled};
use crate::{Bench, Settings, Work};
use ecad_board::Board;
use ecad_intent::Intent;
use ecad_roles::{Drawn, Roles};
use ecad_rules::{NoShapes, Rules};
use ecad_schematic::Design;
use std::path::{Path, PathBuf};

/// Where the programs of the processors are.
#[derive(Clone, Default, Debug)]
pub struct Programs {
    /// Chosen by hand, each with the name of its part. Without one it is for the first.
    pub chosen: Vec<(Option<String>, PathBuf)>,
    /// With nothing chosen, the newest in this folder goes into the processor of a board that has one.
    pub folder: Option<PathBuf>,
}

impl Cycles {
    /// Works all out for a board. `design` is its schematic, if there is one.
    pub fn of(board: Board, design: Option<&Design>, know: &Settings, programs: &Programs, goes_on: &Watched) -> Result<Cycles, String> {
        let board = filled(board)?;
        let roles = Roles::with_pins(&board, &Drawn::default(), &all_pins(&board, design));
        let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
        let bench = Bench::new(&board, &roles, &intent, know);
        // The programs are one step more.
        let all = Scene::ALL.len() + 1;
        let mut cycles = bench.cycles(&|now, _| goes_on(now, all))?;
        let (rest, most) = (bench.run(Work::Normal)?, bench.run(Work::Most)?);
        let story = bench.story(&rest, &most).ok();
        // A board that can't be run has all the rest.
        if let Ok(mut live) = bench.live(&rest, &most, story.as_ref()) {
            let (named, without) = give(&mut live, &roles, programs);
            let is_any = without.len() < live.processors().len();
            cycles.assumes.extend(named);
            cycles.without = without;
            if is_any {
                if let Err(why) = bench.programs_after(&mut live, &mut cycles) {
                    cycles.assumes.push(format!("The program could not be run through the breaks: {why}."));
                }
            }
        }
        goes_on(all, all).then_some(cycles).ok_or_else(|| "stopped".into())
    }
}

/// Puts the programs into the processors. Gives a sentence for each that runs, or why it doesn't, and the processors without one.
fn give(live: &mut Live, roles: &Roles, programs: &Programs) -> (Vec<String>, Vec<String>) {
    let all: Vec<(u32, &'static str)> = live.processors().iter().map(|p| (p.part, p.name)).collect();
    let name = |part: u32| &roles.parts[part as usize].reference;
    let mut begin = |(part, chip): (u32, &str), path: &Path| {
        let program = Program::open(path, chip).map_err(|lack| match lack {
            Lack::Python(_) => "it is written in Python, and MicroPython has to be loaded first".to_owned(),
            Lack::Other(why) => why,
        })?;
        live.begin(part, &program)?;
        Ok::<String, String>(format!("{} runs {}.", name(part), path.file_name().unwrap_or_default().to_string_lossy()))
    };
    let (mut out, mut runs) = (Vec::new(), Vec::new());
    for (part, path) in &programs.chosen {
        let Some(own) = all.iter().find(|p| part.as_ref().is_none_or(|n| name(p.0) == n)) else { continue };
        out.push(match begin(*own, path) {
            Ok(words) => {
                runs.push(own.0);
                words
            }
            Err(why) => format!("{} does not run its program: {why}.", name(own.0)),
        });
    }
    if let (true, [own], Some(folder)) = (programs.chosen.is_empty(), &all[..], &programs.folder) {
        if let Some(words) = programs_near(folder).iter().find_map(|path| begin(*own, path).ok()) {
            runs.push(own.0);
            out.push(words);
        }
    }
    let without = all.iter().filter(|p| !runs.contains(&p.0)).map(|p| name(p.0).clone()).collect();
    (out, without)
}
