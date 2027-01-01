//! A board that is switched on in several ways, unplugged, and plugged in again at once.
//!
//! [`crate::time`] has the circuit. Here it is played in scenes, and what comes out is held against what data
//! sheets ask of a supply that comes and goes. What only one look at rest needs, which chip feeds which while one
//! of them has no supply, is in `feeds`.

mod feeds;
mod look;
mod program;
mod rules;
mod scene;
mod whole;

pub use whole::Programs;

use crate::{Bench, Work, three};
use ecad_board::NetId;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

/// What happens to the plug.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Scene {
    /// The supply comes up slowly, as that of a large power pack, or of a solar panel in the morning.
    Slow,
    /// A live plug with the usual cable of some 1 m, into empty capacitors.
    Quick,
    /// The same with a long cable.
    Cable,
    /// The contact is gone for a moment.
    Dip,
    /// Unplugged, and left alone.
    Off,
    /// Unplugged, and plugged in again at the worst moment.
    Back,
}

impl Scene {
    pub const ALL: [Scene; 6] = [Scene::Slow, Scene::Quick, Scene::Cable, Scene::Dip, Scene::Off, Scene::Back];

    /// A few words for a list.
    pub fn says(self) -> &'static str {
        match self {
            Scene::Slow => "switched on slowly",
            Scene::Quick => "plugged in live",
            Scene::Cable => "the same with a long cable",
            Scene::Dip => "supply gone for 10 ms",
            Scene::Off => "unplugged",
            Scene::Back => "plugged in again at once",
        }
    }
}

/// How sure and how bad it is, the worst first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Weight {
    /// It breaks something, or the board doesn't start.
    Bad,
    /// It can go wrong, and somebody should look at it.
    Look,
}

/// What a find is about.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum About {
    /// More volts than a part is made for, for a moment.
    Jump,
    /// The current when it is plugged in.
    Current,
    /// A supply that never comes, or comes several times.
    Supply,
    /// The order of supplies, and how fast they rise.
    Order,
    /// A chip that is let go before its supply is there.
    Early,
    /// A chip that doesn't start anew, as its supply never was low enough.
    Stuck,
    /// A chip without supply that is fed through a pin.
    Fed,
    /// A program that doesn't go on as before.
    Program,
}

impl About {
    pub fn says(self) -> &'static str {
        match self {
            About::Jump => "Jump of the voltage",
            About::Current => "Current at the plug",
            About::Supply => "Supply that doesn't stay",
            About::Order => "Order and rise of supplies",
            About::Early => "Reset ends too early",
            About::Stuck => "No clean start after a short break",
            About::Fed => "Chip fed through a pin",
            About::Program => "Program after a break",
        }
    }
}

/// Something that somebody should know.
#[derive(Clone, PartialEq, Debug)]
pub struct Find {
    pub weight: Weight,
    pub about: About,
    /// In which scenes. None for what is seen at rest.
    pub scenes: Vec<Scene>,
    pub part: Option<u32>,
    pub net: Option<NetId>,
    /// What the voltage of that net has to be seen beside, as the supply beside a reset.
    pub beside: Option<NetId>,
    pub text: String,
    /// What helps.
    pub cure: String,
    /// Where the limit is written, if it is one of a data sheet.
    pub source: &'static str,
}

/// One scene as it went.
#[derive(Clone, PartialEq, Debug)]
pub struct Played {
    pub scene: Scene,
    /// In seconds since the first contact.
    pub times: Vec<f64>,
    pub volts: BTreeMap<NetId, Vec<f64>>,
    /// The current at each plug that moves, by its place in [`Bench::inputs`].
    pub amps: BTreeMap<usize, Vec<f64>>,
    /// When the contact closes, opens, and closes again.
    pub moves: Vec<f64>,
}

/// What a supply does in all scenes, in a line.
#[derive(Clone, PartialEq, Debug)]
pub struct Supplied {
    pub net: NetId,
    pub rest: f64,
    /// When it is up after a quick plug, in seconds.
    pub up: Option<f64>,
    /// The most that it gets to with a long cable.
    pub peak: f64,
    /// The least that it has in a break of 10 ms.
    pub dip: f64,
    /// How long it takes to fall below half a volt once it is unplugged. None if longer than was looked.
    pub empty: Option<f64>,
}

/// A board that was switched on and off in all ways, kept without the board.
#[derive(Clone, PartialEq, Debug)]
pub struct Cycles {
    /// What was assumed.
    pub assumes: Vec<String>,
    pub played: Vec<Played>,
    /// Those that could not be worked out, and why.
    pub failed: Vec<(Scene, String)>,
    pub supplies: Vec<Supplied>,
    /// The worst first.
    pub finds: Vec<Find>,
    /// What was looked at and is fine.
    pub fine: Vec<String>,
    /// Chips of which nobody here knows what they ask of their supply.
    pub unknown: Vec<u32>,
    /// What people call the nets, by their numbers.
    pub names: Vec<String>,
    /// The plugs that move, and what they are called.
    pub plugs: Vec<(usize, String)>,
    /// Processors without a program, so that nobody knows what they do after a break.
    pub without: Vec<String>,
    /// How long it stayed unplugged in the last scene, in seconds.
    pub gap: f64,
}

/// For how long the contact is gone in a dip, in seconds.
pub const DIP: f64 = 0.01;
/// How long a slow supply takes to come up.
pub const SLOW: f64 = 0.1;
/// How long it is looked at after it was unplugged.
pub const LEFT: f64 = 20.0;
/// A hand can't plug in again sooner than this, and hardly anybody waits longer, in seconds.
pub(crate) const HAND: (f64, f64) = (0.1, 10.0);
/// If nothing asks for another one.
const USUAL: f64 = 0.3;

/// Hears how many scenes of how many are done, and says whether the rest is still wanted.
pub type Watched<'a> = dyn Fn(usize, usize) -> bool + Sync + 'a;

impl Bench<'_> {
    /// Switches the board on in all ways, unplugs it, and plugs it in again.
    pub fn cycles(&self, goes_on: &Watched) -> Result<Cycles, String> {
        if self.inputs.is_empty() {
            return Err("no supply was found on this board, so there is nothing to switch on".into());
        }
        let view = self.view();
        let (rest, most) = (self.run(Work::Normal)?, self.run(Work::Most)?);
        let (rest, most) = (&rest.rounded(), &most.rounded());
        let story = self.story(rest, most)?;
        let plugs = self.plugs_that_move();
        if plugs.is_empty() {
            return Err("nothing on this board can be unplugged, as no supply of it comes from outside".into());
        }
        // Until the last supply is up, and a bit.
        let last = story.courses.iter().filter_map(|c| c.up).fold(0.0, f64::max);
        let on = (1.5 * last + 5e-3).clamp(0.02, 0.6);
        let asked = self.asked(rest);
        let done = AtomicUsize::new(0);
        let is_stopped = || "stopped".to_owned();
        let tell = || {
            let now = done.fetch_add(1, Ordering::Relaxed) + 1;
            goes_on(now, Scene::ALL.len())
        };
        let play = |scene: Scene, gap: f64| {
            let out = self.play(scene, rest, most, story.waits, on, gap, &plugs, &asked);
            tell().then_some(out).ok_or_else(is_stopped)
        };
        let first = [Scene::Slow, Scene::Quick, Scene::Cable, Scene::Dip, Scene::Off];
        let mut all: Vec<(Scene, Result<Played, String>)> = first
            .into_par_iter()
            .map(|s| Ok((s, play(s, 0.0)?)))
            .collect::<Result<_, String>>()?;
        // The worst moment to plug it in again is when most chips have too little to work, but too much to
        // start anew.
        let off = all.iter().find(|a| a.0 == Scene::Off).and_then(|a| a.1.as_ref().ok());
        let gap = off.and_then(|off| self.worst_gap(off, &asked)).unwrap_or(USUAL);
        all.push((Scene::Back, play(Scene::Back, gap)?));
        let mut played = Vec::new();
        let mut failed = Vec::new();
        for (scene, out) in all {
            match out {
                Ok(p) => played.push(p),
                Err(why) => failed.push((scene, self.plainly(&why))),
            }
        }
        let mut fine = Vec::new();
        let mut finds = self.look(&played, &asked, rest, &mut fine);
        finds.extend(self.fed_finds(rest, &mut fine));
        finds.sort_by_key(|f| (f.weight, f.about));
        let name = |net: NetId| view.net_name(net).to_owned();
        let supplies = self.supplied(&played, rest);
        let called = |i: usize| match self.inputs[i].part {
            Some(p) => view.name(p),
            None => name(self.inputs[i].net),
        };
        let mut assumes = self.assumes(&plugs, gap);
        if story.courses.iter().any(|c| c.up.is_none()) {
            assumes.push("Not every supply comes up in the simulation of the first switch-on, see `ecad simulate`.".into());
        }
        Ok(Cycles {
            assumes,
            played: played.iter().map(Played::thin).collect(),
            failed,
            supplies,
            finds,
            fine,
            unknown: self.not_asked(),
            names: self.board.nets.iter().map(|n| n.to_string()).collect(),
            plugs: plugs.iter().map(|i| (*i, called(*i))).collect(),
            without: Vec::new(),
            gap,
        })
    }

    /// The inputs that somebody can unplug: those from outside, or else the battery.
    fn plugs_that_move(&self) -> Vec<usize> {
        let view = self.view();
        let is_battery = |i: &usize| {
            let input = &self.inputs[*i];
            input.cells > 0 || input.part.is_some_and(|p| view.part(p).kind == ecad_roles::Kind::Battery)
        };
        let used = (0..self.inputs.len()).filter(|i| self.inputs[*i].volts != 0.0);
        let (own, outside): (Vec<usize>, Vec<usize>) = used.partition(is_battery);
        if outside.is_empty() { own } else { outside }
    }

    fn assumes(&self, plugs: &[usize], gap: f64) -> Vec<String> {
        let view = self.view();
        let mut out = vec![
            format!(
                "The supply comes up in {} ms, or at once at a live plug; a long cable adds 1.5 µH and 0.15 Ω (USB 1 µH and \
                 0.35 Ω); the break is {} ms; plugged in again after {} s.",
                three(SLOW * 1e3),
                three(DIP * 1e3),
                three(gap)
            ),
            "Chips take their usual current down to half of their voltage, and then next to nothing. How long the last volts stay \
             is only known roughly, as nobody measures what chips leak without a supply."
                .to_owned(),
        ];
        let others = (0..self.inputs.len()).filter(|i| !plugs.contains(i)).filter_map(|i| self.inputs[i].part);
        let others: Vec<String> = others.map(|p| view.name(p)).collect();
        if !others.is_empty() {
            out.push(format!("{} stays in while the rest is unplugged.", others.join(", ")));
        }
        if plugs.len() > 1 {
            out.push("All plugs that bring a supply go in and out together. Each alone is looked at only for chips that are fed through a pin.".into());
        }
        out
    }
}

impl Cycles {
    pub fn name(&self, net: NetId) -> &str {
        self.names.get(net.0 as usize).map_or("", |n| n)
    }

    /// How many finds have this weight.
    pub fn count(&self, weight: Weight) -> usize {
        self.finds.iter().filter(|f| f.weight == weight).count()
    }

    /// The highest current at a plug, where, and in which scene.
    pub fn highest(&self) -> Option<(usize, f64, Scene)> {
        let of = |p: &Played| -> Vec<(usize, f64, Scene)> {
            p.amps.iter().map(|(i, a)| (*i, a.iter().copied().fold(0.0, f64::max), p.scene)).collect()
        };
        self.played.iter().flat_map(of).max_by(|a, b| a.1.total_cmp(&b.1))
    }
}

impl Cycles {
    /// All curves as a table for a spreadsheet, one scene below the other.
    pub fn csv(&self) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        for p in &self.played {
            let _ = write!(out, "{},seconds", p.scene.says());
            p.volts.keys().for_each(|n| _ = write!(out, ",{} V", self.name(*n).replace(',', " ")));
            for i in p.amps.keys() {
                let name = self.plugs.iter().find(|x| x.0 == *i).map_or("", |x| &x.1);
                let _ = write!(out, ",{} A", name.replace(',', " "));
            }
            out.push('\n');
            for (k, t) in p.times.iter().enumerate() {
                let _ = write!(out, ",{t:e}");
                p.volts.values().for_each(|v| _ = write!(out, ",{:.4}", v[k]));
                p.amps.values().for_each(|v| _ = write!(out, ",{:.4}", v[k]));
                out.push('\n');
            }
            out.push('\n');
        }
        out
    }
}
