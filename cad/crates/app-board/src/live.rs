//! A circuit board that runs, for the simulation of a whole product: its program works, its motors have the joints of an assembly on
//! their shafts, and joints press its buttons.

use ecad_say::{Said, say};
use app_run::{Burden, Port, Power, Shaft};
pub use ecad_bench::Touch;
use ecad_bench::{Bench, Doing, Live, Settings, Sort, Work, all_pins, filled};
use ecad_board::Board;
use ecad_intent::Intent;
use ecad_roles::{Drawn, Roles};
use ecad_rules::{NoShapes, Rules};
use std::path::{Path, PathBuf};

/// So long a board runs before it is asked what is on it: a plug for a servo is known by its pulses.
const WARMS: f64 = 0.15;
/// So much of what its program said is kept.
const SAID: usize = 4000;

/// A board on the table, plugged in.
pub struct Desk {
    live: Live,
    /// What each part of it is called.
    names: Vec<String>,
    values: Vec<String>,
    /// The parts whose shafts turn joints, in the order of the drives.
    motors: Vec<u32>,
    said: String,
    /// Each processor and the file that it runs.
    pub programs: Vec<(String, PathBuf)>,
}

/// What somebody or something can do to a board, and what turns on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kit {
    pub motors: Vec<Mover>,
    pub hands: Vec<Hand>,
    pub feels: Vec<Feel>,
    /// The processors that can run a program, and the one that was found for each.
    pub chips: Vec<Chip>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Mover { pub id: String, pub value: String, pub servo: bool }
#[derive(Clone, Debug, PartialEq)]
pub struct Hand { /** `SW1`, or `SW1.3` for the third of several. */ pub id: String, pub value: String, pub touch: Touch }
#[derive(Clone, Debug, PartialEq)]
pub struct Feel { /** `U3.temperature` */ pub id: String, pub name: String, pub unit: String, pub least: f64, pub most: f64 }
#[derive(Clone, Debug, PartialEq)]
pub struct Chip { pub id: String, pub name: String, pub program: Option<PathBuf> }

/// What a board does at this moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub motors: Vec<Turns>,
    /// How far each button, switch and knob is pressed or turned, in the order of [`Kit::hands`].
    pub hands: Vec<f64>,
    pub feels: Vec<f64>,
    /// Lights that are on: which part, its colour and its current in amperes.
    pub lights: Vec<(String, [u8; 3], f64)>,
    pub said: String,
    /// Why a program does not run, if one does not.
    pub trouble: Vec<Said>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Turns { pub id: String, /** Turns a minute; degrees for a servo. */ pub speed: f64, pub amps: f64, pub lost: u32, pub stuck: bool, pub servo: bool }

fn bare(t: &str) -> String { t.to_lowercase().replace(|c: char| !c.is_alphanumeric(), "") }

impl Desk {
    /// Plugs a board in. `joined` are the motors that move something outside of it. A processor without a program of its own gets the
    /// newest one that lies near the board and fits.
    pub fn open(path: &Path, joined: &[String], programs: &[(String, PathBuf)]) -> Result<Self, Said> {
        let board = filled(Board::open(path).map_err(|e| Said::name(path.display().to_string()).then(crate::unread(&e), ": "))?)?;
        let roles = Roles::with_pins(&board, &Drawn::default(), &all_pins(&board, None));
        let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
        let mut bench = Bench::new(&board, &roles, &intent, &Settings::default());
        let names: Vec<String> = roles.parts.iter().map(|p| p.reference.to_string()).collect();
        let motors = joined.iter().map(|n| names.iter().position(|r| r == n).map(|i| i as u32).ok_or_else(|| say!("There is no {n} on the board any more"))).collect::<Result<Vec<u32>, _>>()?;
        bench.joined.clone_from(&motors);
        let (rest, most) = (bench.run(Work::Normal)?, bench.run(Work::Most)?);
        let story = bench.story(&rest, &most).ok();
        let live = bench.live(&rest, &most, story.as_ref())?;
        let values = board.footprints.iter().map(|f| f.value().to_string()).collect();
        let mut d = Self { live, names, values, motors, said: String::new(), programs: vec![] };
        d.load(path, programs)?;
        Ok(d)
    }
    fn load(&mut self, board: &Path, named: &[(String, PathBuf)]) -> Result<(), Said> {
        let all = self.live.processors();
        for p in &all {
            let id = self.names[p.part as usize].clone();
            if let Some((_, file)) = named.iter().find(|(n, _)| *n == id) {
                self.begin(p.part, p.name, file).map_err(|e| Said::name(file.display().to_string()).then(e, ": "))?;
            } else if all.len() == 1 {
                let near = ecad_bench::programs_near(board.parent().unwrap_or(Path::new("")));
                for f in near { if self.begin(p.part, p.name, &f).is_ok() { break; } }
            }
        }
        Ok(())
    }
    fn begin(&mut self, part: u32, chip: &str, file: &Path) -> Result<(), Said> {
        let p = ecad_bench::Program::open(file, chip).map_err(|e| match e { ecad_bench::Lack::Python(_) => say!("It needs MicroPython. Open the board and load it there once."), ecad_bench::Lack::Other(why) => why.into() })?;
        self.live.begin(part, &p)?;
        self.programs.push((self.names[part as usize].clone(), file.to_path_buf()));
        Ok(())
    }
    fn hand_name(&self, h: &ecad_bench::Hand) -> String { let n = h.part.map_or(ecad_say::code("Supply"), |p| &self.names[p as usize][..]); h.place.map_or_else(|| n.to_string(), |k| format!("{n}.{k}")) }
    fn value(&self, part: u32) -> String { self.values.get(part as usize).cloned().unwrap_or_default() }

    /// What is on it, as far as it is known by now.
    pub fn kit(&self) -> Kit {
        let motors = self.live.shafts().iter().map(|s| Mover { id: self.names[s.part as usize].clone(), value: self.value(s.part), servo: s.sort == Sort::Servo }).collect();
        let hands = self.live.hands().iter().map(|h| Hand { id: self.hand_name(h), value: h.part.map(|p| self.value(p)).unwrap_or_default(), touch: h.touch }).collect();
        let feels = self.live.feels().iter().map(|(p, f)| Feel { id: format!("{}.{}", self.names[*p as usize], bare(f.name)), name: f.name.into(), unit: f.unit.into(), least: f.least, most: f.most }).collect();
        let chips = self.live.processors().iter().map(|p| { let id = self.names[p.part as usize].clone(); Chip { program: self.programs.iter().find(|q| q.0 == id).map(|q| q.1.clone()), name: p.name.into(), id } }).collect();
        Kit { motors, hands, feels, chips }
    }
    /// Looks at a board without anything around it: what can be tied to joints there.
    pub fn look(path: &Path, programs: &[(String, PathBuf)]) -> Result<Kit, Said> {
        let mut d = Self::open(path, &[], programs)?;
        d.live.run(WARMS)?;
        Ok(d.kit())
    }
    /// Where something goes in by its name, as [`Kit`] has it.
    pub fn port(&self, id: &str) -> Option<Port> {
        let hand = self.live.hands().iter().position(|h| self.hand_name(h).eq_ignore_ascii_case(id));
        hand.map(Port::Hand).or_else(|| {
            let (part, what) = id.split_once('.')?;
            self.live.feels().iter().position(|(p, f)| self.names[*p as usize].eq_ignore_ascii_case(part) && bare(f.name) == bare(what)).map(Port::Feel)
        })
    }
    /// Makes a servo so strong, in Nm.
    pub fn strengthen(&mut self, motor: usize, most: f64) { if let Some(p) = self.motors.get(motor) { self.live.strengthen(*p, most); } }
    /// Types something to all processors.
    pub fn say(&mut self, text: &str) { for p in self.live.processors() { self.live.say(p.part, text.as_bytes()); } }

    pub fn seen(&mut self) -> Seen {
        let shafts = self.live.shafts();
        let motors = self.live.motors().iter().map(|m| {
            let servo = m.sort == Sort::Servo;
            let speed = if servo { 360.0 * m.turns } else { shafts.iter().find(|s| s.part == m.part).map_or(m.speed, |s| s.speed * 30.0 / std::f64::consts::PI) };
            Turns { id: self.names[m.part as usize].clone(), speed, amps: m.amps, lost: m.lost, stuck: m.is_stuck, servo }
        }).collect();
        let mut trouble = vec![];
        for p in self.live.processors() {
            let raw = self.live.said(p.part);
            self.said.push_str(&String::from_utf8_lossy(&raw).replace('\r', ""));
            let n = &self.names[p.part as usize];
            match p.does {
                Doing::Nothing => trouble.push(say!("{n} has no program")),
                Doing::Held => trouble.push(say!("{n} is held in reset or has too little supply")),
                Doing::Lost(why) => trouble.push(say!("{n} failed: {why}")),
                _ => {}
            }
        }
        if self.said.len() > SAID { let cut = (self.said.len() - SAID..self.said.len()).find(|i| self.said.is_char_boundary(*i)).unwrap_or(0); self.said.drain(..cut); }
        Seen {
            motors, trouble, said: self.said.clone(),
            hands: self.live.hands().iter().map(|h| h.value).collect(),
            feels: self.live.feels().iter().map(|f| f.1.value).collect(),
            lights: self.live.lights().iter().filter(|l| l.amps > 1e-5).map(|l| (self.names[l.part as usize].clone(), l.colour, l.amps)).collect(),
        }
    }
}

impl Power for Desk {
    fn run(&mut self, seconds: f64) -> Result<(), String> { self.live.run(seconds) }
    fn shaft(&self, motor: usize) -> Option<Shaft> {
        let part = *self.motors.get(motor)?;
        self.live.shafts().iter().find(|s| s.part == part).map(|s| Shaft { angle: s.angle, speed: s.speed, own: s.own })
    }
    fn burden(&mut self, motor: usize, b: Burden) {
        if let Some(p) = self.motors.get(motor) { self.live.burden(*p, ecad_bench::Burden { inertia: b.inertia, torque: b.torque, friction: b.friction, ends: b.ends }); }
    }
    fn give(&mut self, to: Port, value: f64) { match to { Port::Hand(i) => self.live.set(i, value), Port::Feel(i) => self.live.feel(i, value) } }
}
