//! How long a battery lasts while the board runs its real program.
//!
//! The running board tells what goes through every element, the processors tell what they take by what they are at, and
//! a table tells what chips and regulators take for themselves. Everything is followed back to the battery, so that all
//! shares together are what it gives. What nobody knows is named and never guessed.

mod asks;
mod flows;
mod read;

pub use asks::{Asks, Told};
pub use read::{Cells, Way};

use crate::live::tally::{WAYS, way};
use crate::element::{Curve, Does, Element, End};
use crate::figures::Loss;
use crate::input::Input;
pub use crate::live::watch::{Looks, Rhythm, Seen};

use crate::{Bench, Grade, State, amps, three};
use ecad_board::NetId;
use ecad_mcu::Phase;
use ecad_roles::{Kind, NetKind, PadRef};
use ecad_say::{Said, code, say, word};
use flows::{Branch, Gains, Is, sinks};
use std::collections::{BTreeMap, HashMap, HashSet};


const DAY: f64 = 86400.0;
/// More days than this are only told as so many years, as a battery empties by itself.
const YEARS: f64 = 10.0;

/// A battery that a board can run from.
#[derive(Clone, PartialEq, Debug)]
pub struct Battery {
    /// Its part or the plug for it.
    pub part: Option<u32>,
    pad: Option<PadRef>,
    pub net: NetId,
    /// What it has most of the time, all cells together.
    pub volts: f64,
    pub count: u32,
    pub cells: Cells,
    /// Ampere hours, if anything tells them.
    pub ah: Option<f64>,
    /// The place of another supply, such as a USB plug, which a battery takes here.
    pub is_instead: bool,
}

impl Battery {
    /// `LiPo 1200 mAh`, `CR2032`, `2x AA`, `9 V 500 mAh`: what somebody says of it changes what it is.
    pub fn told(&mut self, text: &str) -> Result<(), Said> {
        let upper = text.to_uppercase().replace(',', ".");
        let mut words = upper.split_whitespace().peekable();
        let (mut count, mut is_read) = (None, false);
        let mut number: Option<f64> = None;
        while let Some(word) = words.next() {
            let (count_of, word) = match word.split_once('X') {
                Some((n, rest)) if n.parse::<u32>().is_ok_and(|n| (1..=12).contains(&n)) => (n.parse().ok(), rest),
                _ => (None, word),
            };
            count = count.or(count_of);
            if word.is_empty() {
                continue;
            }
            let bare = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
            let unit = &word[bare.len()..];
            let own = bare.parse::<f64>().ok();
            let (value, unit) = match (own, unit) {
                (Some(n), "") => {
                    number = Some(n);
                    continue;
                }
                (Some(n), unit) => (Some(n), unit),
                (None, _) => (number.take(), word),
            };
            is_read = true;
            match (value, unit) {
                (Some(n), "MAH") => self.ah = Some(1e-3 * n),
                (Some(n), "AH") => self.ah = Some(n),
                (Some(n), "V") => {
                    self.volts = n;
                    let usual = [(Cells::Lithium, 3.7), (Cells::Coin, 3.0), (Cells::Alkaline, 1.5)];
                    let near = usual.into_iter().find(|(_, one)| (n / one - (n / one).round()).abs() < 0.03);
                    (self.cells, self.count) = near.map_or((Cells::Other, 1), |(cells, one)| (cells, (n / one).round() as u32));
                }
                (Some(n), "S") => count = Some(n as u32),
                (None, "LIPO" | "LI-PO" | "LIION" | "LI-ION" | "18650" | "21700") => self.is_of(Cells::Lithium, 3.7),
                (None, "AA" | "AAA" | "C" | "D") => {
                    self.is_of(Cells::Alkaline, 1.5);
                    // What the usual ones give to a small current down to 0.8 V.
                    self.ah = Some(match unit { "AAA" => 1.0, "AA" => 2.2, "C" => 7.0, _ => 13.0 });
                }
                (None, word) if crate::ages::cell(word).is_some() => {
                    self.is_of(Cells::Coin, 3.0);
                    self.ah = crate::ages::cell(word);
                }
                _ => return Err(say!("`{text}` can't be read as a battery. It should look like LiPo 1200 mAh, CR2032 or 3xAA")),
            }
        }
        if let Some(n) = count {
            self.volts *= f64::from(n) / f64::from(self.count.max(1));
            self.count = n;
        }
        if !is_read {
            return Err(say!("it should look like LiPo 1200 mAh, CR2032 or 3xAA"));
        }
        Ok(())
    }

    fn is_of(&mut self, cells: Cells, volts: f64) {
        (self.cells, self.volts, self.count) = (cells, volts, 1);
    }

    /// `3.7 V, 1200 mAh`.
    pub fn says(&self) -> Said {
        let of = match (self.cells, self.count) {
            (Cells::Other, _) if self.is_instead => say!("a supply"),
            (Cells::Lithium, 1) => say!("a lithium cell"),
            (Cells::Lithium, n) => say!("{n} lithium cells in a row"),
            (Cells::Coin, 1) => say!("a coin cell"),
            (Cells::Coin, n) => say!("{n} coin cells in a row"),
            (Cells::Alkaline, 1) => say!("an alkaline cell"),
            (Cells::Alkaline, n) => say!("{n} alkaline cells in a row"),
            (Cells::Other, _) => say!("a battery"),
        };
        let ah = self.ah.map_or(Said::default(), |ah| Said::measure(format!("{} mAh", three(1e3 * ah))));
        say!("{of} with {} V", three(self.volts)).then(ah, ", ")
    }
}

/// The field of a battery or its plug that tells what it is, such as `LiPo 1200 mAh`.
pub const FIELD: &str = code("Battery");

/// What takes something from the battery.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Taker {
    Processor,
    /// What a regulator needs for itself.
    Regulator,
    Chip,
    Light,
    /// Resistors that lead from a supply to ground, such as a divider.
    Resistors,
    Charger,
    Other,
}

/// Something that takes a share of what the battery gives.
#[derive(Clone, PartialEq, Debug)]
pub struct Eater {
    pub parts: Vec<u32>,
    pub sort: Taker,
    /// Amperes of the battery while the board is awake and while it sleeps.
    pub amps: [f64; 2],
    /// Over the whole time.
    pub mean: f64,
    /// Why it takes that, or what isn't sure about it.
    pub says: Said,
}

/// What the board takes while its processor is at something.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stage {
    pub phase: Phase,
    /// The part of the time, up to 1.
    pub share: f64,
    /// Amperes of the battery for the whole board.
    pub amps: f64,
}

impl Stage {
    pub fn says(&self) -> &'static str {
        match self.phase {
            Phase::Works => word!("awake, computing"),
            Phase::Waits => word!("awake, waiting"),
            Phase::Naps => word!("light sleep"),
            Phase::Sleeps => word!("deep sleep"),
            Phase::Hears => word!("radio listening"),
            Phase::Sends => word!("radio sending"),
        }
    }
}

/// What would help.
#[derive(Clone, PartialEq, Debug)]
pub struct Help {
    pub parts: Vec<u32>,
    pub says: Said,
    /// The mean current that would be left.
    pub amps: f64,
}

/// How a battery empties.
#[derive(Clone, PartialEq, Debug)]
pub struct Drain {
    pub battery: Battery,
    pub rhythm: Rhythm,
    /// The board on average, in amperes of the battery.
    pub mean: f64,
    /// While it is awake and while it sleeps, and the seconds of both that were watched.
    pub amps: [f64; 2],
    pub seconds: [f64; 2],
    /// What it takes at most, as far as the processors tell.
    pub peak: f64,
    /// Ampere seconds and seconds from plugging in until it slept for the first time.
    pub start: Option<(f64, f64)>,
    pub stages: Vec<Stage>,
    /// Those that take the most first.
    pub eaters: Vec<Eater>,
    /// The best first.
    pub helps: Vec<Help>,
    /// Parts whose current nobody knows, with what that means.
    pub unknown: Vec<(u32, Said)>,
    /// Where figures stand that nobody has read again.
    pub open: Vec<(u32, String)>,
    /// The part of its charge that is still in it when the first supply fails, and at which voltage.
    pub left: Option<(f64, f64)>,
    pub names: Vec<String>,
}

impl Drain {
    /// Seconds until the battery is empty at a mean current. None if nothing tells what is in it.
    fn lasts_at(&self, mean: f64) -> Option<f64> {
        let ah = self.battery.ah?;
        let mut ah = ah * (1.0 - self.left.map_or(0.0, |l| l.0));
        if self.battery.cells == Cells::Coin {
            // A coin cell gives less if much is taken at a time.
            let taken: f64 = (0..2).map(|k| self.seconds[k] * self.amps[k]).sum();
            let worth: f64 = (0..2).map(|k| self.seconds[k] * self.amps[k] / crate::ages::gives(ah, self.amps[k])).sum();
            if worth > 0.0 {
                ah *= taken / worth;
            }
        }
        Some(crate::ages::empties(ah, mean, 25.0) * 3600.0)
    }

    /// The same if something took so many amperes more all the time.
    pub fn lasts_with(&self, more: f64) -> Option<f64> {
        self.lasts_at(self.mean + more)
    }

    pub fn lasts(&self) -> Option<f64> {
        self.lasts_at(self.mean)
    }

    /// `41 days`, `7 hours`, `3.2 years`.
    pub fn time(seconds: f64) -> Said {
        match seconds / DAY {
            d if d >= YEARS * 365.0 => say!("{YEARS} years or more"),
            d if d >= 730.0 => say!("{} years", three(d / 365.0)),
            d if d >= 3.0 => say!("{} days", three(d)),
            d if d * 24.0 >= 1.0 => say!("{} hours", three(d * 24.0)),
            d => say!("{} minutes", three(d * 1440.0)),
        }
    }

    /// `about 41 days`, and without `about` where it is a limit.
    pub fn about(&self, seconds: f64) -> Said {
        if seconds / DAY >= YEARS * 365.0 { Drain::time(seconds) } else { say!("about {}", Drain::time(seconds)) }
    }

    /// How long it would last with a help.
    pub fn with(&self, help: &Help) -> Option<f64> {
        self.lasts_at(help.amps)
    }

    /// The names of parts.
    pub fn named(&self, parts: &[u32]) -> String {
        let names: Vec<&str> = parts.iter().filter_map(|p| self.names.get(*p as usize)).map(String::as_str).collect();
        names.join(" + ")
    }

    /// The same without their values: `R1 + R3`.
    pub fn called(&self, parts: &[u32]) -> String {
        let bare = |p: &u32| self.names.get(*p as usize)?.split(" (").next();
        parts.iter().filter_map(bare).collect::<Vec<_>>().join(" + ")
    }

    /// One sentence for all of it.
    pub fn sums_up(&self) -> Said {
        let takes = say!("It takes {} on average", amps(self.mean));
        let lasts = match (self.lasts(), self.battery.ah) {
            (Some(seconds), Some(ah)) => say!("so {} mAh last about {}", three(1e3 * ah), Drain::time(seconds)),
            _ => say!("so each 1000 mAh last about {}", Drain::time(3600.0 / self.mean.max(1e-12))),
        };
        let how = match self.rhythm {
            Rhythm::Rounds(_, round) => say!("It wakes every {} and is awake {} % of the time.", span(round), three(100.0 * self.seconds[0] / (self.seconds[0] + self.seconds[1]))),
            Rhythm::Forever => say!("It sleeps, and nothing on the board woke it while it was watched."),
            Rhythm::Never => say!("Its program didn't sleep once in the {} that were watched.", span(self.seconds[0])),
            Rhythm::Plain => say!("No processor runs a program from it."),
        };
        say!("{takes}, {lasts}. {how}")
    }

    /// As a table for other programs.
    pub fn csv(&self) -> String {
        let mut out = code("part,what,awake in A,asleep in A,on average in A,share,why\n").to_owned();
        for e in &self.eaters {
            let quoted = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
            out += &format!(
                "{},{:?},{:e},{:e},{:e},{:.4},{}\n",
                quoted(&self.named(&e.parts)), e.sort, e.amps[0], e.amps[1], e.mean, e.mean / self.mean.max(1e-15), quoted(e.says.english())
            );
        }
        out
    }
}

/// `3.5 s`, `10 min`.
pub(crate) fn span(seconds: f64) -> String {
    match seconds {
        s if s >= 7200.0 => format!("{} h", three(s / 3600.0)),
        s if s >= 120.0 => format!("{} min", three(s / 60.0)),
        s if s >= 1.0 => format!("{} s", three(s)),
        s => format!("{} ms", three(1e3 * s)),
    }
}

impl Bench<'_> {
    /// The batteries that this board can run from: those that feed it, and plugs for one that it charges.
    pub fn batteries(&self) -> Vec<Battery> {
        let view = self.view();
        let new = |part: u32, pad: Option<PadRef>, net: NetId, volts: Option<f64>| {
            let (one, count) = crate::input::cells_of(&view.about(part), volts);
            let ah = crate::ages::capacity(&view, part);
            let mut out = Battery { part: Some(part), pad, net, volts: one * f64::from(count), count, cells: Cells::of(one), ah, is_instead: false };
            // A value that tells volts, as 5V 2000mAh does.
            let value = view.footprint(part).value().to_owned();
            let has_volts = value.split_whitespace().any(|w| w.trim_end_matches(['V', 'v']).parse::<f64>().is_ok() && w.ends_with(['V', 'v']));
            let mut said = out.clone();
            if has_volts && said.told(&value).is_ok() {
                out = said;
            }
            // Somebody has said it, and it stays with the design.
            if let Some(said) = view.footprint(part).field(FIELD) {
                let _ = out.told(said);
            }
            out
        };
        let is_battery = |part: u32| view.part(part).kind == Kind::Battery;
        let mut out: Vec<Battery> = Vec::new();
        for input in &self.inputs {
            let Some(part) = input.part else { continue };
            let is_one = input.cells > 0 || is_battery(part) || self.elements[input.element].ends.first().is_some_and(|e| matches!(e, End::Pad(r) if crate::input::is_cell(&view, *r)));
            if is_one {
                out.push(new(part, None, input.net, Some(input.volts)));
            }
        }
        for part in 0..self.parts.len() as u32 {
            if view.is_absent(part) && !view.is_entry(part) || out.iter().any(|b| b.part == Some(part)) {
                continue;
            }
            let is_plug = |r: &PadRef| view.part_kind(part) == Kind::Connector && crate::input::is_cell(&view, *r);
            let is_upper = |r: &PadRef| view.net(*r) != NetId::NONE && view.kind(*r) != NetKind::Ground && !view.is_low(view.net(*r));
            let pad = view.pads(part).filter(is_upper).find(|r| is_battery(part) || is_plug(r));
            if let Some(r) = pad
                && !out.iter().any(|b| b.net == view.net(r))
            {
                out.push(new(part, Some(r), view.net(r), None));
            }
        }
        out
    }

    /// The other supplies that a battery can take the place of.
    pub fn instead_of(&self) -> Vec<Battery> {
        let own = self.batteries();
        let others = self.inputs.iter().filter(|i| !i.is_mains && !own.iter().any(|b| b.net == i.net));
        others.map(|i| self.battery_at(i.net)).collect()
    }

    /// A battery at any supply, for boards that don't tell where one belongs.
    pub fn battery_at(&self, net: NetId) -> Battery {
        let input = self.inputs.iter().find(|i| i.net == net);
        let volts = input.map_or(3.7, |i| i.volts);
        Battery { part: input.and_then(|i| i.part), pad: None, net, volts, count: 1, cells: Cells::Other, ah: None, is_instead: true }
    }

    /// From now on only this battery feeds the board. Everything else is pulled out.
    pub fn runs_from(&mut self, battery: &Battery) {
        /// A plug that nothing is in.
        const OPEN: f64 = 1e12;
        let place = self.inputs.iter().position(|i| i.net == battery.net && (battery.part.is_none() || i.part == battery.part));
        let kept = place.map(|p| self.inputs[p].element);
        for (i, e) in self.elements.iter_mut().enumerate() {
            match &mut e.does {
                Does::Source { volts, .. } if Some(i) == kept => *volts = battery.volts,
                Does::Source { .. } => e.does = Does::Resistor { ohms: OPEN },
                _ => {}
            }
        }
        let cells = if battery.cells == Cells::Lithium { battery.count } else { 0 };
        let input = match place {
            Some(p) => Input { volts: battery.volts, cells, ..self.inputs[p].clone() },
            None => {
                let end = battery.pad.map_or(End::Net(battery.net), End::Pad);
                let ground = battery.part.map_or(End::Ground, |p| self.view().ground(p));
                let does = Does::Source { volts: battery.volts, ohms: crate::input::CELL };
                self.elements.push(Element { part: battery.part.unwrap_or(crate::input::NOBODY), does, ends: vec![end, ground] });
                Input {
                    element: self.elements.len() - 1, net: battery.net, part: battery.part, volts: battery.volts,
                    is_guess: false, cells, is_mains: false, span: None,
                }
            }
        };
        self.inputs = vec![input];
        self.is_exact = true;
    }

    /// The part that an element of the circuit stands for.
    fn owner(&self, name: &str, pins: &HashMap<usize, u32>) -> Option<u32> {
        let letters = name.find(|c: char| c.is_ascii_digit())?;
        let (kind, rest) = name.split_at(letters);
        let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let number: usize = rest[..digits].parse().ok()?;
        let part = |p: u32| (p != crate::input::NOBODY).then_some(p);
        match (kind, &rest[digits..]) {
            ("ro" | "do", _) => pins.get(&number).copied(),
            ("rs" | "rc" | "bc" | "rb" | "cb" | "bz", _) => None,
            (_, "") => self.elements.get(number).and_then(|e| part(e.part)),
            _ => (number < self.parts.len()).then_some(number as u32),
        }
    }

    /// What takes how much of the battery, by what was seen of a board that [`Bench::runs_from`] it. `most`: its state
    /// with all chips at their most.
    pub fn drain(&self, seen: &Seen, battery: &Battery, most: &State) -> Result<Drain, Said> {
        let view = self.view();
        let source = self.inputs.first().ok_or_else(|| say!("nothing feeds this board"))?.element;
        let total = seen.count.all_seconds();
        if total <= 0.0 {
            return Err(say!("the board didn't run"));
        }
        let low: HashSet<usize> = seen.grounds(self);
        let mut found: BTreeMap<(Taker, Vec<u32>), ([f64; WAYS], Said)> = BTreeMap::new();
        let (mut unknown, mut open) = (BTreeMap::new(), BTreeMap::new());
        let mut stages: Vec<Stage> = Vec::new();
        let mut others = [0.0; WAYS];
        let mut feeds: HashMap<u32, [f64; WAYS]> = HashMap::new();
        let idle: HashMap<usize, f64> = self.elements.iter().enumerate().filter_map(|(i, e)| match e.does {
            Does::Switching { loss: Loss { idle, .. }, .. } if idle > 0.0 => Some((i, idle)),
            _ => None,
        }).collect();
        let is_told = |p: u32| view.footprint(p).field(crate::told::FIELD).is_some_and(|t| !t.trim().is_empty());
        for k in 0..WAYS {
            let seconds = seen.count.seconds[k];
            if seconds <= 0.0 {
                continue;
            }
            let branches: Vec<Branch> = seen.branches(k, source, &low);
            let volts = |node: usize| seen.count.volts[k][node] / seconds;
            let gains = Gains::of(seen.count.volts[k].len(), &branches, &idle);
            // Who brings current into a node.
            let mut into: HashMap<usize, Vec<(f64, usize)>> = HashMap::new();
            for (i, b) in branches.iter().enumerate().filter(|(_, b)| b.is != Is::Store) {
                for (node, amps) in b.ends.iter().zip(&b.amps).filter(|(n, a)| **n != 0 && **a < 0.0) {
                    into.entry(*node).or_default().push((-amps, i));
                }
            }
            let mut add = |sort: Taker, parts: Vec<u32>, amps: f64, says: Said| {
                if amps > 0.0 {
                    let own = found.entry((sort, parts)).or_insert(([0.0; WAYS], says));
                    own.0[k] += amps;
                }
            };
            for (i, b) in branches.iter().enumerate() {
                let name = seen.names[i].as_str();
                let owner = self.owner(name, &seen.pins);
                if let Is::In(n) = b.is {
                    // What a regulator takes for itself.
                    let Some(e) = self.elements.get(n).filter(|e| e.part != crate::input::NOBODY) else { continue };
                    let gain = gains.at(b.ends[0]);
                    if volts(b.ends[0]).abs() < 0.5 || gain <= 0.0 {
                        continue;
                    }
                    let is_on = branches.iter().find(|o| o.is == Is::Out(n)).is_some_and(|o| o.ends.iter().any(|e| *e != 0 && volts(*e).abs() > 0.5));
                    let row = read::row(&view.names(e.part));
                    let is_linear = matches!(e.does, Does::Linear { .. });
                    match (is_linear.then(|| view.idle(e.part)).flatten(), idle.get(&n), row) {
                        // That one is a load of its own, counted below.
                        (Some(_), ..) => {}
                        (_, Some(own), _) => add(Taker::Regulator, vec![e.part], own * gain, say!("needs that for itself, by its data sheet")),
                        (_, _, Some(row)) if row.way == Way::Regulator => {
                            let own = if is_on { row.works } else { row.rests.unwrap_or(row.works) };
                            add(Taker::Regulator, vec![e.part], own * gain, say!("needs that for itself ({})", row.source));
                            if row.is_open {
                                open.insert(e.part, row.source.to_owned());
                            }
                        }
                        _ => {
                            unknown.insert(e.part, say!("what it needs for itself is in no sheet that was read, so it isn't counted"));
                        }
                    }
                    continue;
                }
                let amount = sinks(b);
                let gain = gains.feeds(b);
                let is_load = |p: u32| name.strip_suffix('l').is_some_and(|n| n == format!("rx{p}"));
                if let Some(p) = owner.filter(|p| is_load(*p)) {
                    // Its processor tells better.
                    feeds.entry(p).or_insert([0.0; WAYS])[k] = gains.at(b.ends.iter().copied().find(|n| *n != 0).unwrap_or(0));
                    if seen.count.brains.iter().any(|(own, spent)| *own == p && spent.seconds.iter().sum::<f64>() > 0.0) {
                        continue;
                    }
                    unknown.insert(p, say!("has no program here, so it counts as if it always worked"));
                    add(Taker::Processor, vec![p], amount * gain, say!("without its program"));
                    continue;
                }
                if amount * gain < 1e-11 {
                    continue;
                }
                let element = name.strip_prefix('b').and_then(|n| n.parse::<usize>().ok()).and_then(|n| self.elements.get(n));
                if let Some((e, Does::Load { normal, .. })) = element.map(|e| (e, e.does)) {
                    let part = e.part;
                    if part == crate::input::NOBODY {
                        add(Taker::Other, Vec::new(), amount * gain, say!("what hangs on the board, as told"));
                        continue;
                    }
                    let kind = view.part_kind(part);
                    if kind == Kind::Regulator && !is_told(part) {
                        add(Taker::Regulator, vec![part], amount * gain, say!("needs that for itself, by its data sheet"));
                        continue;
                    }
                    // Less where its supply is low or off.
                    let share = if normal > 0.0 { (amount / normal).min(1.0) } else { 0.0 };
                    // Several supply pins share what it takes.
                    let all: f64 = self.elements.iter().filter(|e| e.part == part).map(|e| if let Does::Load { normal, .. } = e.does { normal } else { 0.0 }).sum();
                    let own = share * normal / all.max(1e-15);
                    match read::row(&view.names(part)).filter(|_| !is_told(part)) {
                        Some(row) => {
                            let (amps, says) = match (row.way, row.rests) {
                                (Way::Itself, Some(rests)) if k > 0 => (rests, say!("rests by itself between two measurements")),
                                (Way::Itself, _) => (row.works, say!("rests by itself between two measurements")),
                                (Way::Told, _) => (row.works, say!("works until its program tells it to sleep")),
                                _ => (row.works, say!("never rests")),
                            };
                            add(Taker::Chip, vec![part], own * amps * gain, say!("{says} ({})", row.source));
                            if row.is_open {
                                open.insert(part, row.source.to_owned());
                            }
                        }
                        None if is_told(part) => add(Taker::Chip, vec![part], amount * gain, say!("as its field Load tells")),
                        // Behind a switch that is off, or with a supply of its own that isn't there.
                        None if share < 0.01 => add(Taker::Chip, vec![part], amount * gain, say!("has no supply now")),
                        None => {
                            let is_guess = self.parts[part as usize].grade == Grade::Guess;
                            let says = match is_guess {
                                true => say!("nothing tells what it takes, so {} by its size", amps(amount)),
                                false => say!("nothing tells what it takes at rest, so {} as if it always worked", amps(amount)),
                            };
                            unknown.insert(part, say!("{says}. Its field Load tells it, such as Load = 5 uA"));
                            add(Taker::Chip, vec![part], amount * gain, says);
                        }
                    }
                    continue;
                }
                // Anything else is a way from a supply to ground, with all the parts along it.
                let mut parts: Vec<u32> = owner.into_iter().collect();
                seen.way(b, &branches, &into, &mut |name| self.owner(name, &seen.pins), &mut parts, 0);
                let kind = |p: &u32| view.part_kind(*p);
                let lights: Vec<u32> = parts.iter().copied().filter(|p| kind(p) == Kind::Led || self.is_light(*p)).collect();
                let resistors = parts.iter().any(|p| kind(p) == Kind::Resistor);
                let device = name.starts_with("rd") && name.ends_with('l') || name.starts_with("rg") && name.ends_with('l');
                if device && let Some(p) = owner {
                    // A display or a lamp with a chip tells itself what it takes, and the table what it takes when it is dark.
                    add(Taker::Light, vec![p], amount * gain, say!("what it shows"));
                } else if !lights.is_empty() {
                    add(Taker::Light, lights, amount * gain, say!("shines"));
                } else if resistors {
                    parts.retain(|p| kind(p) == Kind::Resistor);
                    parts.sort_unstable();
                    parts.dedup();
                    add(Taker::Resistors, parts, amount * gain, say!("lead from a supply to ground"));
                } else {
                    parts.sort_unstable();
                    parts.dedup();
                    parts.truncate(3);
                    add(Taker::Other, parts, amount * gain, say!("leads current to ground"));
                }
            }
            // Chargers hang on the battery itself.
            for part in 0..self.parts.len() as u32 {
                let row = read::row(&view.names(part)).filter(|r| r.way == Way::Charger);
                let is_charger = self.elements.iter().any(|e| e.part == part && matches!(e.does, Does::Charger { .. }));
                match row {
                    Some(row) if !view.is_absent(part) && matches!(view.part_kind(part), Kind::Chip | Kind::Regulator) => {
                        add(Taker::Charger, vec![part], row.works, say!("leads that back while nothing charges ({})", row.source));
                    }
                    None if is_charger => {
                        unknown.insert(part, say!("what it takes back from the battery is in no sheet that was read, so it isn't counted"));
                    }
                    _ => {}
                }
            }
            for (part, says) in &seen.lacks {
                unknown.insert(*part, says.clone());
            }
            others[k] = found.values().map(|v| v.0[k]).sum();
        }
        self.finish(seen, battery, most, Parts { found, unknown, open, others, feeds }, &mut stages)
    }

    /// Whether a part is a lamp with a chip in it.
    fn is_light(&self, part: u32) -> bool {
        self.elements.iter().any(|e| e.part == part && matches!(e.does, Does::Diode(Curve::Light(_))))
    }

    fn finish(&self, seen: &Seen, battery: &Battery, most: &State, parts: Parts, stages: &mut Vec<Stage>) -> Result<Drain, Said> {
        let view = self.view();
        let Parts { mut found, unknown, open, others, feeds } = parts;
        let seconds = seen.count.seconds;
        let total = seen.count.all_seconds();
        let asleep: f64 = seconds[1..].iter().sum();
        // What the processors tell, by what they are at.
        let mut brains: Vec<_> = seen.count.brains.iter().filter(|b| b.1.seconds.iter().sum::<f64>() > 0.0).collect();
        brains.sort_by(|a, b| b.1.charge.iter().sum::<f64>().total_cmp(&a.1.charge.iter().sum()));
        let gain = |part: u32, phase: Phase| {
            let own = feeds.get(&part).copied().unwrap_or([1.0; WAYS]);
            let first = own.into_iter().find(|g| *g > 0.0).unwrap_or(0.0);
            if own[way(phase)] > 0.0 { own[way(phase)] } else { first }
        };
        let mut peak: f64 = 0.0;
        for (part, spent) in &brains {
            let mut own = [0.0; WAYS];
            for phase in Phase::ALL {
                own[way(phase)] += spent.charge[phase as usize] * gain(*part, phase);
                peak = peak.max(spent.amps(phase) * gain(*part, phase));
            }
            let amps = std::array::from_fn(|k| if seconds[k] > 0.0 { own[k] / seconds[k] } else { 0.0 });
            found.insert((Taker::Processor, vec![*part]), (amps, say!("by its program")));
        }
        if let Some((main, spent)) = brains.first() {
            let all: f64 = spent.seconds.iter().sum();
            for phase in Phase::ALL {
                let own = spent.seconds[phase as usize];
                if own > 1e-9 {
                    let rest = others[way(phase)];
                    stages.push(Stage { phase, share: own / all, amps: spent.amps(phase) * gain(*main, phase) + rest });
                }
            }
        }
        // Both kinds of sleep together, for whoever only wants to know what is left then.
        let two = |amps: &[f64; WAYS]| {
            let sum: f64 = (1..WAYS).map(|k| amps[k] * seconds[k]).sum();
            [amps[0], if asleep > 0.0 { sum / asleep } else { 0.0 }]
        };
        let mean_of = |amps: &[f64; WAYS]| (0..WAYS).map(|k| amps[k] * seconds[k]).sum::<f64>() / total;
        let mut eaters: Vec<Eater> =
            found.into_iter().map(|((sort, parts), (amps, says))| Eater { parts, sort, amps: two(&amps), mean: mean_of(&amps), says }).collect();
        eaters.retain(|e| e.mean >= 1e-8);
        eaters.sort_by(|a, b| b.mean.total_cmp(&a.mean));
        if eaters.is_empty() {
            return Err(say!("nothing on this board takes a current from there"));
        }
        let amps: [f64; 2] = std::array::from_fn(|k| eaters.iter().map(|e| e.amps[k]).sum());
        let mean = eaters.iter().map(|e| e.mean).sum();
        let usual = battery.volts;
        let left = match battery.cells {
            Cells::Other => None,
            cells => self.fade(most, 0, [cells.empty() * usual, usual], 0.01 * usual)?.map(|f| (cells.left(f.below / usual), f.below)),
        };
        let start = seen.start.as_ref().map(|s| {
            let gone: f64 = s.brains.iter().map(|b| b.1.charge.iter().sum::<f64>()).sum();
            (gone + others[0] * s.seconds[0], s.all_seconds())
        });
        let names = (0..self.parts.len() as u32).map(|p| view.name(p)).collect();
        let mut out = Drain {
            battery: battery.clone(), rhythm: seen.rhythm, mean, amps, seconds: [seconds[0], asleep], peak: peak + others[0], start, stages: std::mem::take(stages),
            eaters, helps: Vec::new(), unknown: unknown.into_iter().collect(), open: open.into_iter().collect(), left, names,
        };
        out.helps = out.find_helps(seen);
        Ok(out)
    }
}

/// What was found of all parts but the processors.
struct Parts {
    found: BTreeMap<(Taker, Vec<u32>), ([f64; WAYS], Said)>,
    unknown: BTreeMap<u32, Said>,
    open: BTreeMap<u32, String>,
    others: [f64; WAYS],
    feeds: HashMap<u32, [f64; WAYS]>,
}

impl Seen {
    /// The nodes that are ground, whatever they are called.
    fn grounds(&self, bench: &Bench) -> HashSet<usize> {
        let _ = bench;
        // Grounds with a name of their own hang on the real one by a contact of nearly nothing.
        let joined = |name: &str| {
            let place = name.strip_prefix('r').and_then(|n| n.parse::<usize>().ok()).and_then(|n| bench.elements.get(n));
            place.is_some_and(|e| e.part == crate::input::NOBODY && matches!(e.does, Does::Switch { .. }) && e.ends[1] == End::Ground)
        };
        self.names.iter().zip(&self.ends).filter(|(n, _)| joined(n)).flat_map(|(_, e)| e.iter().copied()).collect()
    }

    fn branches(&self, k: usize, source: usize, low: &HashSet<usize>) -> Vec<Branch> {
        let seconds = self.count.seconds[k];
        let own = |e: usize| {
            let name = self.names[e].as_str();
            let number = |start: &str| name.strip_prefix(start).and_then(|n| n.parse::<usize>().ok());
            let is = match name {
                _ if number("v") == Some(source) => Is::Battery,
                _ if name.starts_with('c') => Is::Store,
                _ => match (number("bi"), number("bo")) {
                    (Some(n), _) => Is::In(n),
                    (_, Some(n)) => Is::Out(n),
                    _ => Is::Plain,
                },
            };
            let ends: Vec<usize> = self.ends[e].iter().map(|n| if low.contains(n) { 0 } else { *n }).collect();
            let amps: Vec<f64> = self.count.charge[k][self.places[e]..self.places[e + 1]].iter().map(|c| c / seconds).collect();
            // What only joins two grounds, or is all in one place.
            let is = if ends.iter().all(|n| *n == 0) { Is::Nothing } else { is };
            Branch { ends, amps, is }
        };
        (0..self.names.len()).map(own).collect()
    }

    /// The parts along the way from a supply to a branch.
    fn way(
        &self, b: &Branch, all: &[Branch], into: &HashMap<usize, Vec<(f64, usize)>>, owner: &mut dyn FnMut(&str) -> Option<u32>,
        parts: &mut Vec<u32>, depth: usize,
    ) {
        for (&node, &amps) in b.ends.iter().zip(&b.amps) {
            if amps <= 0.0 || node == 0 || self.rails.contains(&node) || depth > 6 {
                continue;
            }
            let brings = into.get(&node).map_or(&[][..], |v| v);
            let sum: f64 = brings.iter().map(|b| b.0).sum();
            for (own, i) in brings.iter().filter(|b| b.0 > 0.2 * sum) {
                let _ = own;
                let part = owner(&self.names[*i]);
                if matches!(all[*i].is, Is::Out(_) | Is::Battery) || part.is_some_and(|p| parts.contains(&p)) {
                    continue;
                }
                parts.extend(part);
                self.way(&all[*i], all, into, owner, parts, depth + 1);
            }
        }
    }
}

impl Drain {
    /// What would make it last longer, with the mean current that would be left. Each for itself.
    fn find_helps(&self, seen: &Seen) -> Vec<Help> {
        /// Less than this isn't worth the trouble.
        const WORTH: f64 = 0.03;
        /// What a regulator for batteries needs for itself.
        const GOOD: f64 = 2e-6;
        let total = self.seconds[0] + self.seconds[1];
        let mut out: Vec<Help> = Vec::new();
        let mut add = |parts: &[u32], says: Said, saves: f64| {
            if saves > WORTH * self.mean {
                out.push(Help { parts: parts.to_vec(), says, amps: (self.mean - saves).max(0.0) });
            }
        };
        let asleep = self.seconds[1] / total;
        for e in &self.eaters {
            let name = self.called(&e.parts);
            let is_always = e.amps[1] > 0.3 * e.amps[0] || self.seconds[1] == 0.0;
            match e.sort {
                Taker::Regulator if e.mean > 1.5 * GOOD => {
                    add(&e.parts, say!("Take a regulator for {name} that needs only {} for itself", amps(GOOD)), e.mean - GOOD);
                }
                Taker::Light if is_always => add(&e.parts, say!("Leave {name} out, or switch it off while nobody looks"), e.mean),
                Taker::Light => {
                    add(&e.parts, say!("Let {name} shine only for a moment"), 0.9 * e.amps[0] * (1.0 - asleep));
                    add(&e.parts, say!("Switch the supply of {name} off while the board sleeps"), e.amps[1] * asleep);
                }
                Taker::Resistors if is_always => add(&e.parts, say!("Take ten times the ohms for {name}, or switch their supply off in sleep"), 0.9 * e.mean),
                Taker::Chip if self.unknown.iter().all(|u| !e.parts.contains(&u.0)) && asleep > 0.0 => {
                    add(&e.parts, say!("Switch the supply of {name} off while the board sleeps"), e.amps[1] * asleep);
                }
                _ => {}
            }
        }
        let processor = self.eaters.iter().find(|e| e.sort == Taker::Processor);
        let stage = |phase: Phase| self.stages.iter().find(|s| s.phase == phase);
        if let Some(p) = processor {
            let name = self.called(&p.parts);
            let rest = self.stages.iter().filter(|s| s.phase.is_asleep()).map(|s| s.amps).reduce(f64::min);
            match self.rhythm {
                Rhythm::Rounds(_, round) => {
                    // Twice the round, with the same work in it.
                    let awake = self.seconds[0] / total;
                    let mean = (awake * self.amps[0] + (2.0 - awake) * self.amps[1]) / 2.0;
                    add(&p.parts, say!("Let {name} wake only every {} instead of every {}", span(2.0 * round), span(round)), self.mean - mean);
                    if let (Some(waits), Some(rest)) = (stage(Phase::Waits), rest) {
                        add(&p.parts, say!("Let {name} sleep while it only waits, which is {} % of the time that it is awake", three(100.0 * waits.share * total / self.seconds[0].max(1e-9))), waits.share * (waits.amps - rest));
                    }
                    if let (Some(naps), Some(sleeps)) = (stage(Phase::Naps), stage(Phase::Sleeps)) {
                        add(&p.parts, say!("Let {name} go into deep sleep instead of light sleep"), naps.share * (naps.amps - sleeps.amps));
                    }
                }
                Rhythm::Never => {
                    if let Some(waits) = stage(Phase::Waits) {
                        // What is left asleep isn't known here, so only the processor counts.
                        let own = waits.amps - (self.mean - p.mean);
                        add(&p.parts, say!("Let {name} sleep while it only waits, which is {} % of the time. That is the most it can bring", three(100.0 * waits.share)), 0.99 * waits.share * own.max(0.0));
                    }
                }
                _ => {}
            }
            let air: f64 = [Phase::Hears, Phase::Sends].iter().filter_map(|p| stage(*p)).map(|s| s.share * (s.amps - stage(Phase::Waits).map_or(0.0, |w| w.amps))).sum();
            if air > 0.0 {
                add(&p.parts, say!("Send with the radio of {name} half as often, and switch it off in between"), 0.5 * air);
            }
        }
        let _ = seen;
        out.sort_by(|a, b| a.amps.total_cmp(&b.amps));
        out.truncate(6);
        out
    }
}
