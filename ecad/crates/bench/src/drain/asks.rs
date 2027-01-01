//! The whole way from a board and its program to how long a battery lasts, for the command and the window alike.

use super::{Battery, Drain, Looks};
use crate::live::{Missing, Live, Program, Wifi, programs_near};
use crate::{Bench, Settings, Work, all_pins, filled};
use ecad_board::{Board, NetId};
use ecad_intent::Intent;
use ecad_roles::{Drawn, Roles};
use ecad_rules::{NoShapes, Rules};
use ecad_say::{Said, say};
use ecad_schematic::Design;
use std::path::{Path, PathBuf};

/// What somebody wants to know.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Asks {
    /// The battery, the plug for it, or a net. Without one the first that is found.
    pub from: Option<String>,
    /// What it is, as `LiPo 1200 mAh`.
    pub battery: Option<String>,
    /// Programs, for the processors of these names or for the first one.
    pub programs: Vec<(Option<String>, PathBuf)>,
    /// Where a program is looked for if none is named.
    pub folder: Option<PathBuf>,
    pub wifi: Wifi,
    pub looks: Looks,
}

/// What came of it.
#[derive(Clone, PartialEq, Debug)]
pub struct Told {
    pub drain: Drain,
    /// What else could feed the board, by the name to ask for it and what it is.
    pub others: Vec<(String, Said)>,
    /// Which program ran in which part.
    pub ran: Vec<(u32, PathBuf)>,
}

impl Drain {
    /// Works it out for a board. `design` is its schematic, if there is one. `tell` hears how many seconds of the board
    /// have passed, and can stop it.
    pub fn of(board: Board, design: Option<&Design>, know: &Settings, asks: &Asks, tell: &mut dyn FnMut(f64) -> bool) -> Result<Told, Said> {
        let board = filled(board)?;
        let roles = Roles::with_pins(&board, &Drawn::default(), &all_pins(&board, design));
        let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
        Bench::new(&board, &roles, &intent, know).lasts(asks, tell)
    }
}

impl Bench<'_> {
    /// The one that feeds the board, by the name of its part or its net.
    pub fn feeding(&self, from: Option<&str>) -> Result<Battery, Said> {
        let all = self.batteries();
        let Some(name) = from else {
            let none = say!("nothing on this board looks like a battery, a plug for one or another supply");
            return all.into_iter().chain(self.instead_of()).next().ok_or(none);
        };
        let is_part = |b: &Battery| b.part.is_some_and(|p| self.roles.parts[p as usize].reference.eq_ignore_ascii_case(name));
        if let Some(own) = all.iter().chain(&self.instead_of()).find(|b| is_part(b)) {
            return Ok(own.clone());
        }
        let is_net = |n: &String| n == name || n.rsplit('/').next() == Some(name);
        let net = self.board.nets.iter().position(is_net).map(|n| NetId(n as u32));
        let net = net.ok_or_else(|| say!("{name} is no battery, no plug for one and no net of this board"))?;
        Ok(all.into_iter().find(|b| b.net == net).unwrap_or_else(|| self.battery_at(net)))
    }

    /// Runs the board from its battery with its real program, and says how long that lasts.
    pub fn lasts(mut self, asks: &Asks, tell: &mut dyn FnMut(f64) -> bool) -> Result<Told, Said> {
        let mut battery = self.feeding(asks.from.as_deref())?;
        if let Some(text) = &asks.battery {
            battery.told(text)?;
        }
        let name = |b: &Battery| match b.part {
            Some(p) => self.roles.parts[p as usize].reference.clone(),
            None => self.board.nets[b.net.0 as usize].clone(),
        };
        let others = self.batteries().iter().chain(&self.instead_of()).filter(|b| b.net != battery.net).map(|b| (name(b), b.says())).collect();
        self.runs_from(&battery);
        let (normal, most) = (self.run(Work::Normal)?, self.run(Work::Most)?);
        let story = self.story(&normal, &most).ok();
        let mut live = self.live(&normal, &most, story.as_ref())?;
        live.set_wifi(asks.wifi.clone());
        let ran = self.starts(&mut live, asks)?;
        let seen = live.watch_drain(asks.looks, tell)?;
        Ok(Told { drain: self.drain(&seen, &battery, &most)?, others, ran })
    }

    /// Puts the programs in.
    fn starts(&self, live: &mut Live, asks: &Asks) -> Result<Vec<(u32, PathBuf)>, Said> {
        let all = live.processors();
        let mut ran = Vec::new();
        for (name, path) in &asks.programs {
            let is_it = |p: u32| name.as_ref().is_none_or(|n| self.roles.parts[p as usize].reference.eq_ignore_ascii_case(n));
            let own = all.iter().find(|p| is_it(p.part)).ok_or_else(|| say!("there is no processor on the board whose program can be run here"))?;
            begins(live, own.part, own.name, path).map_err(|e| say!("{}: {e}", path.display().to_string()))?;
            ran.push((own.part, path.clone()));
        }
        // One beside the board can only be meant for the only one.
        if let ([], [own], Some(folder)) = (&asks.programs[..], &all[..], &asks.folder) {
            let found = programs_near(folder).into_iter().find(|path| begins(live, own.part, own.name, path).is_ok());
            ran.extend(found.map(|path| (own.part, path)));
        }
        Ok(ran)
    }
}

fn begins(live: &mut Live, part: u32, chip: &str, path: &Path) -> Result<(), Said> {
    let program = Program::find(path, chip).map_err(|lack| match lack {
        Missing::Python(_) => say!("it is written in Python, and MicroPython has to be loaded first, with `ecad live` or in the window"),
        Missing::Other(why) => why,
    })?;
    Ok(live.begin(part, &program)?)
}
