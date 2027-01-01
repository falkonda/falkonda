//! What the window and the command ask for without a debugger: where the board stands still, why it did, which line of
//! which program ran, and the next line.

use crate::eyes::{Eyes, read};
use crate::lines::{Lines, Place};
use ecad_bench::{Core, Family, Halt, Live, Stopped};
use std::path::{Path, PathBuf};

/// So many small steps are made at once on the way to the next line, so that whoever waits is answered.
const ONCE: usize = 64;

/// The file of the program of a processor, and its lines once somebody wants them.
#[derive(Debug)]
struct Source {
    part: u32,
    path: PathBuf,
    lines: Option<Lines>,
}

/// A place in a program at which the board stands still.
#[derive(Debug)]
struct Spot {
    /// In the words of whoever asked for it.
    text: String,
    /// Processors and instructions. Empty if a new program has no such place any more.
    places: Vec<(u32, u32)>,
}

/// On the way to the next line.
#[derive(Debug)]
struct Way {
    part: u32,
    core: usize,
    /// The line where it began, its function, and the calls to it if the compiler put it into another one.
    line: Option<(u32, u32)>,
    function: Option<String>,
    frame: Vec<u32>,
    stack: u32,
    /// A function was called, and the way goes on once it is done: here, with the stack as it was.
    back: Option<(u32, u32)>,
}

/// Where a program is that stands, or what it ran last, when the board stood still.
#[derive(Clone, PartialEq, Debug)]
pub struct Was {
    pub part: u32,
    /// Which processor of it, if there are several.
    pub core: Option<usize>,
    /// It stands before it. Else it has just done it.
    pub is_next: bool,
    /// `main.c:42 in loop`, or the address if nobody knows more.
    pub place: String,
    /// The same as a file and a line, and then the lines that called that function, as far as that is known.
    pub places: Vec<Place>,
}

/// Why the board stands still, as somebody asked for it, and where the programs were.
#[derive(Clone, PartialEq, Debug)]
pub struct Why {
    /// None if it was a step, or somebody's hand.
    pub wish: Option<String>,
    /// The program asks for a debugger by itself.
    pub is_own: bool,
    pub was: Vec<Was>,
}

/// All of it, for one board.
#[derive(Default, Debug)]
pub struct Stops {
    pub eyes: Eyes,
    programs: Vec<Source>,
    spots: Vec<Spot>,
    way: Option<Way>,
}

fn register(core: &Core, which: usize, names: &[&str]) -> u32 {
    core.registers(which).iter().find(|r| names.contains(&r.name)).map_or(0, |r| r.value as u32)
}

fn stack(core: &Core, which: usize) -> u32 {
    register(core, which, &["sp", "SP"])
}

/// Where a function goes back to that was called just now.
fn back(core: &mut Core, which: usize) -> Option<u32> {
    match core.family().0 {
        Family::Arm { .. } => Some(register(core, which, &["lr"]) & !1),
        Family::RiscV => Some(register(core, which, &["ra"])),
        Family::Avr => {
            // On its stack, counted in words, the high byte first. gdb has the memory for data from here on.
            let at = 0x80_0000 + stack(core, which) + 1;
            let own = core.peek(which, at, 2)?;
            Some(2 * (u32::from(own[0]) << 8 | u32::from(own[1])))
        }
        Family::Xtensa => None,
    }
}

impl Stops {
    /// `nets` in the order of the board.
    pub fn new(nets: Vec<String>) -> Stops {
        Stops { eyes: Eyes::new(nets), ..Stops::default() }
    }

    /// A processor got a program from this file. Places in the old one are looked for in this one.
    pub fn program(&mut self, live: &mut Live, part: u32, path: &Path) {
        self.programs.retain(|p| p.part != part);
        self.programs.push(Source { part, path: path.to_owned(), lines: None });
        self.way = None;
        let mut spots = std::mem::take(&mut self.spots);
        for spot in &mut spots {
            spot.places.retain(|p| p.0 != part);
            let all = self.lines(part).and_then(|l| l.find(&spot.text).ok()).unwrap_or_default();
            spot.places.extend(all.into_iter().map(|at| (part, at)));
        }
        self.spots = spots;
        self.arm(live, part);
    }

    /// The file that the program of a processor is from.
    pub fn path(&self, part: u32) -> Option<&Path> {
        self.programs.iter().find(|p| p.part == part).map(|p| p.path.as_path())
    }

    /// The lines of the program of a processor.
    pub fn lines(&mut self, part: u32) -> Option<&Lines> {
        let own = self.programs.iter_mut().find(|p| p.part == part)?;
        Some(own.lines.get_or_insert_with(|| Lines::open(&own.path)))
    }

    /// What was asked for, in words that [`Stops::add`] takes.
    pub fn wishes(&self) -> Vec<String> {
        let eyes = self.eyes.all.iter().map(|w| w.text());
        eyes.chain(self.spots.iter().map(|s| s.text.clone())).collect()
    }

    /// Takes `LED falls`, `+3V3 < 3`, `main.c:42`, or the name of a function. Gives the words by which it is known.
    pub fn add(&mut self, live: &mut Live, text: &str) -> Result<String, String> {
        let text = text.trim();
        let why = match read(text) {
            Ok(_) => return self.eyes.add(live, text).map(|own| own.text()),
            Err(why) => why,
        };
        if text.is_empty() {
            return Err(why);
        }
        if self.spots.iter().any(|s| s.text == text) {
            return Ok(text.to_owned());
        }
        let parts: Vec<u32> = self.programs.iter().map(|p| p.part).collect();
        let (mut places, mut wrong) = (Vec::new(), None);
        for part in &parts {
            if !live.core(*part).is_some_and(|c| c.family().1) {
                wrong = Some("This kind of processor can't be stopped at a line yet.".to_owned());
                continue;
            }
            match self.lines(*part).map(|l| l.find(text)) {
                Some(Ok(all)) => places.extend(all.into_iter().map(|at| (*part, at))),
                Some(Err(e)) => wrong = Some(e),
                None => {}
            }
        }
        if places.is_empty() {
            return Err(wrong.map_or(why.clone(), |w| format!("{w} {why}")));
        }
        self.spots.push(Spot { text: text.to_owned(), places });
        parts.iter().for_each(|part| self.arm(live, *part));
        Ok(text.to_owned())
    }

    /// Takes one away by its words. False if there is no such one.
    pub fn take_away(&mut self, live: &mut Live, text: &str) -> bool {
        if let Some(k) = self.eyes.all.iter().position(|w| w.text() == text) {
            self.eyes.take_away(live, Some(k));
            return true;
        }
        let Some(k) = self.spots.iter().position(|s| s.text == text) else { return false };
        self.spots.remove(k);
        let parts: Vec<u32> = self.programs.iter().map(|p| p.part).collect();
        parts.iter().for_each(|part| self.arm(live, *part));
        true
    }

    /// Tells a processor where it has to stop.
    fn arm(&self, live: &mut Live, part: u32) {
        let own = self.spots.iter().flat_map(|s| &s.places).filter(|p| p.0 == part);
        let mut all: Vec<u32> = own.map(|p| p.1).collect();
        all.extend(self.way.as_ref().filter(|w| w.part == part).and_then(|w| w.back).map(|b| b.0));
        let is_wanted = !all.is_empty();
        let Some(core) = live.core(part) else { return };
        if is_wanted || !core.probe().own().is_empty() {
            core.probe_mut().stop_also_at(all);
        }
        if is_wanted {
            live.debug(part, true);
        }
    }

    /// The processor of which the next line is meant: that whose program stopped the board, else the one that ran.
    fn meant(&self, live: &mut Live) -> Option<(u32, usize)> {
        let own = live.stands().iter().find_map(|s| match s {
            Stopped::Program { part, core, .. } => Some((*part, *core)),
            _ => None,
        });
        let net = live.stands().iter().find_map(|s| match s {
            Stopped::Eye(id) => self.eyes.by_id(*id).map(|w| w.net),
            _ => None,
        });
        own.or_else(|| live.ran(net).first().map(|r| (r.part, r.core))).or_else(|| {
            let part = self.programs.iter().map(|p| p.part).find(|p| live.core(*p).is_some_and(|c| c.family().1))?;
            live.core(part).map(|c| (part, c.probe().last()))
        })
    }

    /// Lets the board go on up to the next line of the program. Functions that it calls are done on the way.
    pub fn next_line(&mut self, live: &mut Live) -> Result<(), String> {
        let (part, core) = self.meant(live).ok_or("No program on this board can go on line by line.")?;
        live.debug(part, true);
        let none = "This processor has no program.";
        let own = live.core(part).ok_or(none)?;
        let (at, stack) = (own.place(core), stack(own, core));
        let lines = self.lines(part).ok_or(none)?;
        let frame = lines.frame(at);
        let range = lines.range(at, &frame);
        let way = Way {
            part,
            core,
            line: lines.line_in(at, &frame),
            function: lines.function(at).map(str::to_owned),
            frame,
            stack,
            back: None,
        };
        self.way = Some(way);
        if let Some(own) = live.core(part) {
            own.step(core, range);
        }
        live.go_on();
        Ok(())
    }

    /// Lets the board go on.
    pub fn go_on(&mut self, live: &mut Live) {
        self.forget_way(live);
        live.go_on();
    }

    fn forget_way(&mut self, live: &mut Live) {
        let Some(way) = self.way.take() else { return };
        if let Some(core) = live.core(way.part) {
            core.probe_mut().run();
        }
        self.arm(live, way.part);
    }

    /// Whether the board only stands on the way to the next line, and goes on.
    fn is_on_its_way(&mut self, live: &mut Live) -> bool {
        let Some(way) = &self.way else { return false };
        let (part, core) = (way.part, way.core);
        let [Stopped::Program { part: p, core: c, halt }] = live.stands() else { return false };
        if (*p, *c) != (part, core) || !matches!(halt, Halt::Step | Halt::Place) {
            return false;
        }
        let halt = *halt;
        let Some(own) = live.core(part) else { return false };
        let (at, now) = (own.place(core), stack(own, core));
        let to = back(own, core);
        if halt == Halt::Place {
            if self.spots.iter().any(|s| s.places.contains(&(part, at))) {
                return false;
            }
            // The same function may have called itself, and that one is done first.
            if way.back.is_some_and(|b| now < b.1) {
                return true;
            }
        }
        let Some(lines) = self.programs.iter().find(|p| p.part == part).and_then(|p| p.lines.as_ref()) else { return false };
        let Some(way) = &mut self.way else { return false };
        way.back = None;
        let is_known = !lines.is_empty();
        let is_other = lines.is_entry(at) || lines.function(at) != way.function.as_deref();
        let is_called = now <= way.stack && is_other && way.function.is_some();
        let to = to.filter(|to| is_called && lines.function(*to) == way.function.as_deref());
        let mut range = (at, at);
        if let Some(to) = to {
            way.back = Some((to, way.stack));
        } else {
            let mut line = lines.line_in(at, &way.frame);
            if is_other || line.is_none() {
                // It went back to who called it, and ends at the next line there.
                (way.function, way.frame) = (lines.function(at).map(str::to_owned), lines.frame(at));
                line = lines.line_in(at, &way.frame);
            }
            way.stack = now;
            let is_new = line.is_some_and(|l| l.1 > 0) && line != way.line;
            if !is_known || is_new && lines.is_start(at) {
                return false;
            }
            range = lines.range(at, &way.frame);
        }
        let waits = way.back.is_some();
        self.arm(live, part);
        if let Some(own) = live.core(part) {
            if waits { own.probe_mut().run() } else { own.step(core, range) }
        }
        true
    }

    /// As [`Live::run`], and past what only the way to the next line stops at. True if the board stands still for
    /// somebody. To be used in place of it.
    pub fn run(&mut self, live: &mut Live, seconds: f64) -> Result<bool, String> {
        for _ in 0..ONCE {
            if !live.stands().is_empty() {
                if !self.is_on_its_way(live) {
                    self.forget_way(live);
                    return Ok(true);
                }
                live.go_on();
            }
            live.run(seconds)?;
            if live.stands().is_empty() {
                return Ok(false);
            }
        }
        Ok(false)
    }

    /// Why the board stands still, and where the programs were.
    pub fn why(&mut self, live: &mut Live) -> Vec<Why> {
        let mut out = Vec::new();
        // At a stop of its own a program stands before a line, and else it has just done something.
        for stands in live.stands().to_vec() {
            let (mut wish, mut is_own) = (None, false);
            let ran = match stands {
                Stopped::Eye(id) => {
                    let own = self.eyes.by_id(id);
                    wish = own.map(|w| w.text());
                    let net = own.map(|w| w.net);
                    live.ran(net).iter().map(|r| (r.part, r.core, r.at, false)).collect()
                }
                Stopped::Program { part, core, halt } => {
                    let Some(at) = live.core(part).map(|c| c.place(core)) else { continue };
                    wish = self.spots.iter().find(|s| s.places.contains(&(part, at))).map(|s| s.text.clone());
                    is_own = halt == Halt::Program;
                    vec![(part, core, at, true)]
                }
                Stopped::Hand => live.ran(None).iter().map(|r| (r.part, r.core, r.at, false)).collect(),
            };
            let was = ran.into_iter().map(|own| self.was(live, own)).collect();
            out.push(Why { wish, is_own, was });
        }
        out
    }

    fn was(&mut self, live: &mut Live, (part, core, at, is_next): (u32, usize, u32, bool)) -> Was {
        let several = live.core(part).is_some_and(|c| c.count() > 1);
        let lines = self.lines(part);
        let places = lines.map_or(Vec::new(), |l| if is_next { Vec::from_iter(l.next(at)) } else { l.places(at) });
        let place = match places.first() {
            Some(place) => place.to_string(),
            None => self.lines(part).map_or(format!("{at:#010x}"), |l| l.says(at)),
        };
        Was { part, core: several.then_some(core), is_next, place, places }
    }
}
