//! A finished schematic from a list of what the board shall do: `ESP32, battery with charger, temperature, two buttons`.
//!
//! [`read`] understands the list, [`draw`] puts a page for each block on an empty schematic, gives every signal a pin of the
//! processor, works out the supplies with [`crate::ready::offers`], and joins it all. Each block is from a data sheet or a
//! published circuit, which its page names. Afterwards it is a schematic like any other.

mod brain;
mod choices;
pub(crate) mod plate;
pub(crate) mod power;
mod program;
mod read;
mod things;

pub use brain::Given;
pub use choices::{CHOICES, Choice, Group};
pub use program::program;
pub use read::{CELLS, read};

use crate::{NO_ROOM, Refusal};
use crate::draw::label;
use crate::ready::{self, Note, Offer, Ready, Supply, UsbC, Wish};
use brain::{BRAINS, Brain};
use ecad_edit::EditError;
use ecad_edit::values::quoted;
use ecad_geom::{MM, Nm, Pt, format_mm, pt};
use ecad_schematic::{Design, Renumber};
use plate::{Legs, To, V33, net};
use std::collections::BTreeMap;

/// What the board shall have, and how many of each.
#[derive(Clone, PartialEq, Debug)]
pub struct List {
    counts: BTreeMap<&'static str, usize>,
    /// What the battery holds, in milliamperes for an hour.
    pub cell: f64,
}

impl Default for List {
    fn default() -> List {
        List { counts: BTreeMap::from([("usb", 1)]), cell: 1000.0 }
    }
}

/// So many colour lamps are fed by USB alone.
const PIXELS_ON_USB: usize = 8;

impl List {
    pub fn count(&self, key: &str) -> usize {
        self.counts.get(key).copied().unwrap_or(0)
    }

    pub fn has(&self, key: &str) -> bool {
        self.count(key) > 0
    }

    /// Whether nothing was chosen yet but what is always there.
    pub fn is_empty(&self) -> bool {
        self.counts.keys().all(|k| *k == "usb")
    }

    /// Sets how many there shall be of a choice, zero for none. Of the processors there is only one.
    pub fn set(&mut self, key: &str, count: usize) -> Result<(), String> {
        let choice = choices::find(key).ok_or_else(|| format!("there is no block \"{key}\""))?;
        if count > choice.most {
            return Err(match choice.most {
                1 => format!("{}: one is the most", choice.title),
                n => format!("{}: {n} are the most", choice.title),
            });
        }
        if choice.group == Group::Processor && count > 0 {
            for b in BRAINS {
                self.counts.remove(b.name);
            }
        }
        if count > 0 {
            self.counts.insert(choice.key, count);
        } else if choice.key != "usb" {
            self.counts.remove(choice.key);
        }
        Ok(())
    }

    pub fn processor(&self) -> Option<&'static str> {
        BRAINS.iter().find(|b| self.has(b.name)).map(|b| b.name)
    }

    /// Takes the simplest ESP32 that has enough pins.
    pub fn choose_processor(&mut self) -> Result<(), String> {
        let name = self.enough().find(|n| n.starts_with("ESP32")).unwrap_or("ESP32-S3");
        self.set(name, 1)
    }

    /// The processors that have enough pins for the rest of the list, the simplest one first.
    pub fn enough(&self) -> impl Iterator<Item = &'static str> {
        let needs = things::needs(self);
        BRAINS.iter().filter(move |b| brain::give(b, &needs).is_ok()).map(|b| b.name)
    }

    fn uses_i2c(&self) -> bool {
        ["temperature", "weather", "display", "socket"].iter().any(|k| self.has(k))
    }

    /// Why this needs the power input, if it does.
    pub fn needs_plug(&self) -> Option<&'static str> {
        match () {
            () if self.has("switches") => Some("a switched output gives the voltage of the power input"),
            () if self.has("servos") => Some("a servo takes more current than USB gives"),
            () if self.count("pixels") > PIXELS_ON_USB => Some("so many colour lamps take more current than USB gives"),
            () => None,
        }
    }

    /// Adds what is missing for the rest, and says so.
    pub fn complete(&mut self) -> Result<Vec<String>, String> {
        let mut said = Vec::new();
        if self.processor().is_none() {
            self.choose_processor()?;
            said.push(format!("The processor is an {}, the simplest one with enough pins.", self.processor().unwrap_or_default()));
        }
        if let Some(why) = self.needs_plug().filter(|_| !self.has("plug")) {
            self.set("plug", 1)?;
            said.push(format!("The power input for 7 to 24 V comes with it: {why}."));
        }
        Ok(said)
    }

    /// The list in words that [`read`] understands, and that a person would use.
    pub fn text(&self) -> String {
        let all = CHOICES.iter().filter(|c| self.has(c.key));
        let words = all.map(|c| match (c.group, self.count(c.key)) {
            (Group::Processor, _) => c.key.to_owned(),
            _ if c.key == "usb" => c.title.to_owned(),
            _ if c.key == "battery" && self.cell != List::default().cell => format!("{} {} mAh", c.words[0], self.cell),
            (_, 1) => c.words[0].to_owned(),
            (_, n) => format!("{n} {}", c.words[usize::from(c.words.len() > 1)]),
        });
        words.collect::<Vec<_>>().join(", ")
    }
}

/// What came of a list.
#[derive(Clone, Debug)]
pub struct Drawn {
    /// Title of each block, in one line what it does, and why its parts are there.
    pub blocks: Vec<(String, String, Vec<Note>)>,
    /// Which pin of the processor has which net.
    pub pins: Vec<Given>,
    pub processor: &'static str,
    /// What a person has to know or to look at.
    pub check: Vec<String>,
}

/// A block and what its pins are joined to on the first page.
pub(crate) struct Piece {
    pub(crate) ready: Ready,
    pub(crate) joins: Vec<(&'static str, To)>,
    pub(crate) column: Column,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Column {
    Power,
    Brain,
    Rest,
}

fn no(e: String) -> Refusal {
    Refusal::Read("list".into(), e)
}

/// What the supplies that are known here give at 5 V in warm air, in amperes.
const MOST_FIVE: f64 = 2.8;

/// The air around the board is taken this warm, as the supply designer does by itself.
const AMBIENT: f64 = 40.0;

fn best(input: (f64, f64), output: f64, current: f64) -> Result<Offer, String> {
    ready::offers(Supply { input, output, current, ambient: AMBIENT }, Wish::Balanced).map(|o| o.into_iter().next().expect("at least one"))
}

/// The supply that works down to the lowest voltage of a cell, and that voltage.
fn from_cell(current: f64) -> Result<(Offer, f64), String> {
    let mut last = String::new();
    for tenth in 30..=38 {
        let low = f64::from(tenth) / 10.0;
        match best((low, 5.3), 3.3, current) {
            Ok(offer) => return Ok((offer, low)),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// What the 3.3 V supply has to give, rounded up to a tenth.
fn current(list: &List, brain: &Brain) -> f64 {
    let each = [("display", 0.03), ("card", 0.2), ("socket", 0.1), ("row", 0.1), ("lamps", 0.003), ("temperature", 0.001), ("weather", 0.001)];
    let sum: f64 = brain.amps + each.iter().map(|(k, a)| a * list.count(k) as f64).sum::<f64>();
    (sum * 10.0 - 1e-6).ceil() / 10.0
}

fn pieces(list: &List, brain: &Brain, given: &[Given], legs: &Legs, check: &mut Vec<String>) -> Result<Vec<Piece>, Refusal> {
    let (plug, battery) = (list.has("plug"), list.has("battery"));
    let mut out = Vec::new();
    let mut add = |ready: Ready, joins: Vec<(&'static str, To)>, column: Column| out.push(Piece { ready, joins, column });
    let amps = current(list, brain);
    let pixels = 0.036 * list.count("pixels") as f64;
    // What stands for 5 V from a cable: that of USB, or both behind a diode.
    let cable = if plug { power::FIVE } else { power::VBUS };
    let five = if battery { power::FIVE } else { cable.clone() };

    add(ready::usb_c(UsbC { data: true }), vec![("VBUS", power::VBUS)], Column::Power);
    if plug {
        add(power::plug(legs)?, Vec::new(), Column::Power);
        let charge = if battery { power::charge(list.cell).0 } else { 0.0 };
        let all = 0.8 * amps + charge + pixels + 0.8 * list.count("servos") as f64;
        let all = ((all * 10.0).ceil() / 10.0).max(1.0);
        if all > MOST_FIVE {
            return Err(no(format!("the 5 V supply would have to give {all:.1} A, and {MOST_FIVE} A is the most here. Take fewer servos or colour lamps, or a smaller battery")));
        }
        add(best((6.5, 26.0), 5.0, all).map_err(no)?.ready, vec![("VIN", power::PLUG), ("VOUT", power::FIVE)], Column::Power);
        add(power::usb_diode(legs)?, Vec::new(), Column::Power);
    }
    if battery {
        add(power::battery(cable.clone(), list.cell, legs)?, Vec::new(), Column::Power);
        let (offer, low) = from_cell(amps).map_err(no)?;
        check.push(format!("The 3.3 V are held until the battery is down to about {low:.1} V. Below that they fall with it."));
        add(offer.ready, vec![("VIN", net("VSYS")), ("VOUT", V33)], Column::Power);
        if list.has("pixels") && !plug {
            let ready = best((3.3, 4.2), 5.0, ((pixels * 10.0).ceil() / 10.0).max(0.1)).map_err(no)?.ready;
            add(ready, vec![("VIN", power::CELL), ("VOUT", net("LAMPS5V"))], Column::Power);
        }
    } else {
        let input = if plug { (4.0, 5.3) } else { (4.4, 5.5) };
        add(best(input, 3.3, amps).map_err(no)?.ready, vec![("VIN", cable.clone()), ("VOUT", V33)], Column::Power);
    }

    add(brain::page(brain, given, legs)?, Vec::new(), Column::Brain);
    let named = |name: &str| given.iter().filter(|g| g.net.starts_with(name)).cloned().collect::<Vec<_>>();
    let mut thing = |ready: Ready| add(ready, Vec::new(), Column::Rest);
    for c in CHOICES.iter().filter(|c| list.has(c.key)) {
        thing(match c.key {
            "temperature" => things::temperature(legs)?,
            "weather" => things::weather(legs)?,
            "light" => things::light(legs)?,
            "buttons" => things::buttons(&named("BUTTON"), legs)?,
            "knob" => things::knob(legs)?,
            "dial" => things::dial(legs)?,
            "display" => things::display(legs)?,
            "lamps" => things::lamps(&named("LAMP"), legs)?,
            "pixels" => things::pixels(list.count("pixels"), five.clone(), battery && !plug, legs)?,
            "buzzer" => things::buzzer(legs)?,
            "switches" => things::switches(&named("SWITCH"), legs)?,
            "servos" => things::servos(&named("SERVO"), five.clone(), legs)?,
            "card" => things::card(legs)?,
            "socket" => things::socket(legs)?,
            "row" => things::row(&named("IO"), legs)?,
            "holes" => things::holes(legs)?,
            _ => continue,
        });
    }
    Ok(out)
}

/// What a list becomes, before anything is drawn.
#[derive(Clone, Debug)]
pub struct Plan {
    /// Title of each block, what it does, and how many parts it has.
    pub blocks: Vec<(String, String, usize)>,
    pub processor: &'static str,
    /// Pins of the processor that are taken, and how many it has.
    pub pins: (usize, usize),
}

impl Plan {
    pub fn parts(&self) -> usize {
        self.blocks.iter().map(|b| b.2).sum()
    }
}

/// Works out what lists become. It knows the parts it has read, so that the second time is quick.
pub struct Planner(Legs);

impl Default for Planner {
    fn default() -> Planner {
        Planner(Legs::new())
    }
}

impl Planner {
    /// The blocks for a list, or why it can not be.
    pub fn plan(&self, list: &List) -> Result<Plan, Refusal> {
        let work = work_out(list, &self.0)?;
        let blocks = work.pieces.into_iter().map(|p| (p.ready.title.clone(), p.ready.summary.clone(), p.ready.notes.len()));
        Ok(Plan { blocks: blocks.collect(), processor: work.brain.name, pins: (work.given.len(), work.brain.pins.len()) })
    }
}

struct Work {
    brain: &'static Brain,
    given: Vec<Given>,
    pieces: Vec<Piece>,
    check: Vec<String>,
}

fn work_out(list: &List, legs: &Legs) -> Result<Work, Refusal> {
    if let Some(why) = list.needs_plug().filter(|_| !list.has("plug")) {
        return Err(no(format!("the power input is missing: {why}")));
    }
    let name = list.processor().ok_or(Refusal::No("the list needs a processor"))?;
    let brain = BRAINS.iter().find(|b| b.name == name).ok_or(Refusal::No("the list needs a processor"))?;
    let mut needs = things::needs(list);
    if list.has("row") {
        let spare = things::led_out(brain.pins.len().saturating_sub(needs.len()));
        if spare == 0 {
            return Err(no(format!("the {name} has no pins left for a row of free ones")));
        }
        // Their names come with their pins.
        needs.extend((0..spare).map(|i| (format!("IO?{i}"), brain::Need::Any)));
    }
    let mut given = brain::give(brain, &needs).map_err(no)?;
    for g in given.iter_mut().filter(|g| g.net.starts_with("IO?")) {
        g.net = format!("IO{}", g.gpio);
    }
    let mut check = Vec::new();
    let pieces = pieces(list, brain, &given, legs, &mut check)?;
    Ok(Work { brain, given, pieces, check })
}

/// Draws the list on a schematic that is in no file: what there is to say about it, or why it can not be.
pub fn attempt(list: &List) -> Result<(Design, Drawn), Refusal> {
    let page = ecad_schematic::BLANK.replace("UUID", &ecad_edit::new_id());
    let page = ecad_schematic::Page::parse(page).map_err(|e| no(e.to_string()))?;
    let mut design = Design::new(std::path::Path::new("list.kicad_sch"), page);
    let drawn = draw(&mut design, list)?;
    Ok((design, drawn))
}

/// Draws the whole list on a schematic that has nothing on it yet, in one step to undo.
pub fn draw(design: &mut Design, list: &List) -> Result<Drawn, Refusal> {
    let top = &design.pages[design.sheets[0].page].1;
    if !top.symbols.is_empty() || !top.sheets.is_empty() {
        return Err(Refusal::No("the schematic has something on it already. A list begins with an empty one"));
    }
    let legs = Legs::new();
    let Work { brain, given, pieces, mut check } = work_out(list, &legs)?;
    let mut why = None;
    let result = design.as_one("Board from a list", |d| {
        carry_out(d, pieces, &given, &legs).map_err(|e| {
            why = Some(e);
            EditError::Stopped
        })
    });
    let blocks = result.map_err(|e| why.unwrap_or(Refusal::Edit(e)))?;
    for (_, _, more) in &blocks {
        check.extend(more.iter().cloned());
    }
    let blocks = blocks.into_iter().map(|((title, summary), notes, _)| (title, summary, notes)).collect();
    Ok(Drawn { blocks, pins: given, processor: brain.name, check })
}

type Placed = ((String, String), Vec<Note>, Vec<String>);

fn mm(v: f64) -> Nm {
    (v * f64::from(MM)) as Nm / 1_270_000 * 1_270_000
}

/// The papers that are taken, each with how far down boxes go, in mm.
const PAPERS: [(&str, f64); 5] = [("A4", 160.0), ("A3", 235.0), ("A2", 350.0), ("A1", 520.0), ("A0", 760.0)];

pub(crate) fn carry_out(design: &mut Design, pieces: Vec<Piece>, given: &[Given], legs: &Legs) -> Result<Vec<Placed>, Refusal> {
    let top = design.sheets[0].page;
    let rest = pieces.iter().filter(|p| p.column == Column::Rest).count();
    let powers = pieces.iter().filter(|p| p.column == Column::Power).count();
    let is_large = rest > 5 || powers > 4;
    let mut large = match rest.max(powers) {
        _ if !is_large => 0,
        0..=12 => 1,
        13..=20 => 2,
        21..=40 => 3,
        _ => 4,
    };
    let take = |design: &mut Design, large: usize| {
        design.edit_all("Take a larger paper", |all| {
            all.page(top).set_paper(PAPERS[large].0);
            Ok(())
        })
    };
    if large > 0 {
        take(design, large)?;
    }
    // Columns from left to right, each filled from above.
    let mut ends: BTreeMap<u8, (f64, f64)> = BTreeMap::from([(0, (38.0, 25.0)), (1, (120.0, 25.0)), (2, (202.0, 25.0))]);
    let mut out = Vec::new();
    for piece in pieces {
        let (x, y) = ends.get_mut(&(piece.column as u8)).expect("all three are there");
        let near = pt(mm(*x), mm(*y));
        let (put, notes) = loop {
            match ready::add(design, 0, &piece.ready, Some(near)) {
                Err(Refusal::No(NO_ROOM)) if large + 1 < PAPERS.len() => {
                    large += 1;
                    take(design, large)?;
                }
                other => break other?,
            }
        };
        let symbol = design.page(0).sheets.iter().find(|s| s.node == put.symbol).ok_or(Refusal::No("the box of a block is gone"))?;
        let bottom = (symbol.at.y + symbol.size.y) as f64 / f64::from(MM);
        let pins: Vec<(String, Pt, Pt)> = symbol
            .pins
            .iter()
            .map(|p| (p.name.clone(), p.at, if p.at.x <= symbol.at.x { pt(-1, 0) } else { pt(1, 0) }))
            .collect();
        *y = bottom + 17.0;
        if *y > PAPERS[large].1 {
            (*x, *y) = (*x + 82.0, 25.0);
        }
        let joins = piece.joins;
        design.edit_all("Join", |all| {
            for (name, at, side) in &pins {
                let to = joins.iter().find(|j| j.0 == name).map_or_else(|| net(name), |j| j.1.clone());
                join(all, top, *at, *side, &to, legs)?;
            }
            Ok(())
        })?;
        let title = design.page(0).sheets.iter().find(|s| s.node == put.symbol).map(|s| s.name.clone()).unwrap_or_default();
        out.push(((title, piece.ready.summary.clone()), notes, piece.ready.check.clone()));
    }
    if given.is_empty() {
        return Ok(out);
    }
    let mut words = String::from("Pins of the processor, for the program");
    for g in given {
        words.push_str(&format!("\n{}: {}", g.net, g.gpio));
    }
    let (x, y) = ends[&1];
    let at = pt(mm(x - 25.0), mm(y));
    let text = format!(
        "(text {} (at {} {} 0) (effects (font (size 1.27 1.27)) (justify left top)))",
        quoted(&words),
        format_mm(at.x),
        format_mm(at.y)
    );
    design.edit_all("Write the pins down", |all| all.page(top).add(&text).map(|_| ()))?;
    Ok(out)
}

/// Joins a pin of a box to a name or to the sign of a supply.
fn join(all: &mut ecad_schematic::EditAll, page: usize, at: Pt, side: Pt, to: &To, legs: &Legs) -> Result<(), EditError> {
    let end = at + pt(side.x * 2 * 1_270_000, 0);
    let mut e = all.page(page);
    match to {
        To::Supply(sign) => {
            let doc = legs.doc(sign).ok_or(EditError::Stopped)?;
            // Its words stand beside the wire, away from the box.
            let end = at + pt(side.x * 4 * 1_270_000, 0);
            e.add_wire(&[at, end], false)?;
            let node = e.add_symbol(&doc, sign, end, 1)?;
            for _ in 0..if side.x < 0 { 1 } else { 3 } {
                e.rotate(&[node], end, true)?;
            }
            all.number_symbols(page, &[node], Renumber::New)?;
        }
        To::Net(name) => {
            e.add_wire(&[at, end], false)?;
            e.add(&label("label", name, None, end, side))?;
        }
        To::Open => {
            e.add(&format!("(no_connect (at {} {}))", format_mm(at.x), format_mm(at.y)))?;
        }
        _ => {}
    }
    Ok(())
}
