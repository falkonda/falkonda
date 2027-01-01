//! How long parts last that wear out or get empty: relays, fans, motors, lamps, LEDs, batteries, memories,
//! plugs, buttons and knobs, beside the capacitors of [`crate::life`]. Which goes first, and what helps.
//!
//! What a part promises comes from its field `Life` or from `ages.txt`, how it is used from the simulation, from
//! its field `Used` or from a person. Without both there is no number: such a part is named, with what is
//! missing. The rules and their sources stand in `rules.rs`.

mod read;
mod rules;

pub use read::{Often, often};
pub use rules::Load;

use ecad_say::{Said, code, say};
use crate::element::{Does, Element, End};
use crate::life::{self, Aging, Life, years};
use crate::made::By;
use crate::note::{Note, degrees};
use crate::state::Other;
use crate::view::View;
use crate::{Bench, Runs, Settings, State, Work, all_pins, filled, relay, three};
use ecad_board::{Board, NetId};
use ecad_intent::Intent;
use ecad_roles::{Drawn, Kind, PadRef, Roles};
use ecad_rules::{NoShapes, Rules};
use ecad_schematic::Design;
use read::{Figures, figures, has_word};
use rules::YEAR;
use std::collections::HashMap;

/// Contacts that carry less than this, in amperes, lead to something that the simulation doesn't know.
const SWITCHES: f64 = 1e-3;
/// Above so many volts of direct current sparks last longer, and what data sheets say for less doesn't count.
const CALM: f64 = 30.0;
/// The resistance of a closed contact, in ohms.
const CONTACT: f64 = 0.02;
/// Whoever uses a part should know if it lasts less than this, in years.
const SHORT: f64 = 3.0;
/// Nobody promises more, in years.
const LONGEST: f64 = life::LONGEST / YEAR;
/// What can only be told as a number of uses is spread over so many years.
const SPREAD: f64 = 10.0;

/// What of a part wears out.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Wears {
    Capacitor,
    Contacts,
    Fan,
    Motor,
    Filament,
    Light,
    /// A battery that is charged again and again.
    Accumulator,
    /// One that is thrown away.
    Cell,
    Memory,
    Plug,
    Button,
    Knob,
    /// Something else with a field `Life`.
    Other,
}

impl Wears {
    pub fn says(self) -> Said {
        match self {
            Wears::Capacitor => say!("capacitor, dries out"),
            Wears::Contacts => say!("contacts of a relay"),
            Wears::Fan => say!("bearings of a fan"),
            Wears::Motor => say!("motor"),
            Wears::Filament => say!("lamp, its wire burns through"),
            Wears::Light => say!("LED, gets darker"),
            Wears::Accumulator => say!("battery, holds less and less"),
            Wears::Cell => say!("battery, gets empty"),
            Wears::Memory => say!("memory, can be written so often"),
            Wears::Plug => say!("plug"),
            Wears::Button => say!("button or switch"),
            Wears::Knob => say!("knob"),
            Wears::Other => say!("as its field Life says"),
        }
    }

    /// What has to be known of such a part, as it would be written into its fields.
    pub fn asks(self) -> &'static str {
        match self {
            Wears::Capacitor => code("Life = 2000 h at 105 °C"),
            Wears::Contacts => code("Life = 100000 at 10 A"),
            Wears::Fan => code("Life = 50000 h at 40 °C"),
            Wears::Motor => code("Life = 1000 h"),
            Wears::Filament => code("Life = 1500 h at 14 V"),
            Wears::Light => code("Life = 50000 h at 85 °C"),
            Wears::Accumulator => code("Life = 500 charges and Capacity = 1200 mAh"),
            Wears::Cell => code("Capacity = 225 mAh"),
            Wears::Memory => code("Life = 100000 times"),
            Wears::Plug => code("Life = 1500 times"),
            Wears::Button | Wears::Knob => code("Life = 100000 times"),
            Wears::Other => code("Life = 10000 h, or 5000 times"),
        }
    }

    /// The fields of a part that tell it, each with an example.
    pub fn fields(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Wears::Capacitor => &[("Life", "2000 h at 105 °C")],
            Wears::Contacts => &[("Life", "100000 at 10 A"), ("Switches", "3 A, or 2 A motor")],
            Wears::Fan => &[("Life", "50000 h at 40 °C")],
            Wears::Motor => &[("Life", "1000 h")],
            Wears::Filament => &[("Life", "1500 h at 14 V")],
            Wears::Light => &[("Life", "50000 h at 85 °C")],
            Wears::Accumulator => &[("Life", "500 charges"), ("Capacity", "1200 mAh")],
            Wears::Cell => &[("Capacity", "225 mAh")],
            Wears::Memory | Wears::Button | Wears::Knob => &[("Life", "100000 times")],
            Wears::Plug => &[("Life", "1500 times")],
            Wears::Other => &[("Life", "10000 h, or 5000 times")],
        }
    }

    /// Whether what stands in one of these fields, or in `Used`, tells what is needed.
    pub fn reads(self, field: &str, text: &str) -> bool {
        let life = |f: Figures| match self {
            Wears::Capacitor | Wears::Fan | Wears::Light => !f.hours_by_celsius().is_empty(),
            Wears::Contacts => !f.times_by_amps().is_empty(),
            Wears::Motor => f.hours().is_some(),
            Wears::Filament => !f.hours_by_volts().is_empty(),
            Wears::Other => f.hours().is_some() || f.times().is_some(),
            _ => f.times().is_some(),
        };
        match field {
            "Life" => figures(text).is_some_and(life),
            "Capacity" => figures(text).is_some_and(|f| f.capacity.is_some()),
            "Switches" => switches(text).is_some(),
            _ => often(text).is_some(),
        }
    }

    /// What is counted as one use, if uses wear it out.
    pub fn use_says(self) -> Option<Said> {
        Some(match self {
            Wears::Contacts => say!("switched on"),
            Wears::Accumulator => say!("charged"),
            Wears::Memory => say!("written at the same place"),
            Wears::Plug => say!("plugged in"),
            Wears::Button => say!("pressed"),
            Wears::Knob => say!("turned"),
            Wears::Other => say!("used"),
            _ => return None,
        })
    }

    /// The word in `ages.txt`.
    fn word(self) -> &'static str {
        match self {
            Wears::Contacts => "contacts",
            Wears::Fan => "fan",
            Wears::Filament => "filament",
            Wears::Cell => "cell",
            Wears::Memory => "memory",
            Wears::Plug => "plug",
            Wears::Button => "button",
            Wears::Knob => "knob",
            _ => "",
        }
    }
}

/// How a board is used, as only a person knows.
#[derive(Clone, PartialEq, Debug)]
pub struct Habits {
    /// Hours a day that it is on.
    pub hours: f64,
    /// How often parts are used, in place of what their fields say.
    pub often: Vec<(u32, Often)>,
}

impl Default for Habits {
    fn default() -> Habits {
        Habits { hours: 24.0, often: Vec::new() }
    }
}

/// What runs down.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Store {
    /// Hours that it is on.
    Hours(f64),
    /// How often it can be used.
    Times(f64),
    /// A cell with so many ampere hours that gives some amperes while the board is on, at some °C.
    Cell { ah: f64, amps: f64, celsius: f64 },
    /// One that can be charged so often.
    Accumulator { ah: f64, amps: f64, charges: f64, celsius: f64 },
}

/// How a part does while the board does something.
#[derive(Clone, PartialEq, Debug)]
pub enum Fate {
    Wears(Store),
    /// More than it is made for, and what.
    TooMuch(Said),
}

/// What is known of a part that wears out.
#[derive(Clone, PartialEq, Debug)]
pub struct Known {
    /// In normal use, and with all chips at their most.
    pub normal: Fate,
    pub most: Fate,
    /// It doesn't last longer than this however little it is used, in years.
    pub longest: Option<f64>,
    /// How often it is used, as its field says.
    pub often: Option<Often>,
    pub by: By,
    /// What its maker promises, and who says so.
    pub told: Said,
    /// What it has to bear here.
    pub under: Said,
    pub helps: Said,
}

/// A part that wears out.
#[derive(Clone, PartialEq, Debug)]
pub struct Age {
    pub part: u32,
    pub wears: Wears,
    /// Else what is missing.
    pub known: Result<Known, Said>,
}

/// How long something lasts.
#[derive(Clone, PartialEq, Debug)]
pub enum Until {
    /// Years, and whether it is the longest that is told at all, so that it may be more.
    Years(f64, bool),
    /// So many uses, as nobody has said how often it is used.
    Times(f64),
    TooMuch(Said),
}

impl Until {
    pub fn says(&self) -> Said {
        match self {
            Until::Years(y, true) => say!("{} or more", years(y * YEAR)),
            Until::Years(y, false) => years(y * YEAR),
            Until::Times(n) => say!("{} times", count(*n)),
            Until::TooMuch(what) => what.clone(),
        }
    }

    /// How often a day something can be used to last ten years, if that is not known.
    pub fn a_day(&self) -> Option<f64> {
        match self {
            Until::Times(n) => Some(n / SPREAD / 365.25),
            _ => None,
        }
    }

    /// What goes first comes first. Uses that nobody told are taken as one each hour.
    fn order(&self) -> f64 {
        match self {
            Until::TooMuch(_) => -1.0,
            Until::Years(y, _) => *y,
            Until::Times(n) => LONGEST + 1.0 + n / YEAR,
        }
    }
}

/// A number of uses that people can read: `100,000`.
pub fn count(n: f64) -> String {
    // Three figures are more than anybody knows.
    let digits = n.max(1.0).log10().floor() as i32;
    let step = 10_f64.powi((digits - 2).max(0));
    let text = format!("{:.0}", (n / step).round() * step);
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        if i > 0 && (text.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// How often something happens: `20 times a day`, `twice a week`.
pub fn rate(a_day: f64) -> Said {
    let (n, unit) = match a_day {
        d if d >= 0.95 => (d, say!("a day")),
        d if 7.0 * d >= 0.95 => (7.0 * d, say!("a week")),
        d if 365.25 / 12.0 * d >= 0.95 => (365.25 / 12.0 * d, say!("a month")),
        d => (365.25 * d, say!("a year")),
    };
    times(n, unit)
}

fn times(n: f64, unit: Said) -> Said {
    match n {
        n if (0.95..1.05).contains(&n) => say!("once {unit}"),
        n if n < 9.95 => say!("{} times {unit}", three((n * 10.0).round() / 10.0)),
        n => say!("{} times {unit}", count(n)),
    }
}

impl Age {
    /// How often it is used, if that is known.
    pub fn often(&self, habits: &Habits) -> Option<Often> {
        let told = habits.often.iter().rfind(|o| o.0 == self.part).map(|o| o.1);
        told.or_else(|| self.known.as_ref().ok()?.often)
    }

    /// How long it lasts in normal use and with all chips at their most.
    pub fn until(&self, habits: &Habits) -> Option<[Until; 2]> {
        let known = self.known.as_ref().ok()?;
        let often = self.often(habits).map(|o| o.a_day(habits.hours));
        let of = |fate: &Fate| {
            let store = match fate {
                Fate::TooMuch(what) => return Until::TooMuch(what.clone()),
                Fate::Wears(store) => store,
            };
            let on = (habits.hours / 24.0).clamp(1e-3, 1.0);
            let longest = known.longest.unwrap_or(LONGEST).min(LONGEST);
            let cap = |years: f64| Until::Years(years.min(longest), years >= longest && self.wears != Wears::Capacitor);
            match *store {
                Store::Hours(hours) => cap(hours / YEAR / on),
                Store::Times(times) => match often {
                    Some(often) => cap(times / often.max(1e-9) / 365.25),
                    None => Until::Times(times),
                },
                Store::Cell { ah, amps, celsius } => cap(rules::empties(ah * rules::gives(ah, amps), amps * on, celsius) / YEAR),
                Store::Accumulator { ah, amps, charges, celsius } => {
                    let often = often.unwrap_or(24.0 * on * amps / ah);
                    match rules::fades(charges, often, celsius) {
                        Some(years) => cap(years),
                        None => Until::TooMuch(say!("no number for a battery at {}", degrees(celsius))),
                    }
                }
            }
        };
        Some([of(&known.normal), of(&known.most)])
    }
}

/// The ampere hours of a coin cell or another one with a name of its own.
pub(crate) fn cell(name: &str) -> Option<f64> {
    read::row(name, "cell")?.figures.as_ref()?.capacity
}

/// Those of a battery on a board, as far as it is drawn or known.
pub(crate) fn capacity(view: &View, part: u32) -> Option<f64> {
    let drawn = view.footprint(part).field("Capacity").and_then(figures).and_then(|f| f.capacity);
    let drawn = drawn.or_else(|| figures(&view.about(part))?.capacity);
    drawn.or_else(|| cell(&view.names(part)))
}

pub(crate) use rules::{empties, gives};

/// What on a board wears out.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Ages {
    pub all: Vec<Age>,
    /// The name and the value of each part of the board.
    pub parts: Vec<(String, String)>,
}

impl Ages {
    /// Works them out for a board. `design` is its schematic, if there is one.
    pub fn of(board: Board, design: Option<&Design>, know: &Settings) -> Result<Ages, Said> {
        let board = filled(board)?;
        let roles = Roles::with_pins(&board, &Drawn::default(), &all_pins(&board, design));
        let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
        let bench = Bench::new(&board, &roles, &intent, know);
        let body = bench.warm_body().ok_or(say!("this board has no outline yet"))?;
        let runs = bench.run_all(&body)?;
        Ok(bench.ages(&runs, &bench.lives(&runs)))
    }

    /// The name of a part.
    pub fn name(&self, part: u32) -> &str {
        self.parts.get(part as usize).map_or("", |p| &p.0)
    }

    /// Those with a number, what goes first at the beginning.
    pub fn first(&self, habits: &Habits) -> Vec<(&Age, [Until; 2])> {
        let mut out: Vec<_> = self.all.iter().filter_map(|a| Some((a, a.until(habits)?))).collect();
        let order = |u: &[Until; 2]| (u[0].order(), u[1].order());
        out.sort_by(|a, b| order(&a.1).partial_cmp(&order(&b.1)).unwrap_or(std::cmp::Ordering::Equal));
        out
    }

    /// Those without one, by what is missing: the parts and why.
    pub fn unknown(&self) -> Vec<(Wears, Said, Vec<u32>)> {
        let mut out: Vec<(Wears, Said, Vec<u32>)> = Vec::new();
        for age in &self.all {
            let Err(why) = &age.known else { continue };
            match out.iter_mut().find(|o| o.0 == age.wears && o.1 == *why) {
                Some(own) => own.2.push(age.part),
                None => out.push((age.wears, why.clone(), vec![age.part])),
            }
        }
        out.sort_by_key(|o| o.0);
        out
    }

    /// The value of a part.
    pub fn value(&self, part: u32) -> &str {
        self.parts.get(part as usize).map_or("", |p| &p.1)
    }

    /// One sentence for all of it.
    pub fn sums_up(&self, habits: &Habits) -> Said {
        let first = self.first(habits);
        let name = |a: &Age| self.name(a.part);
        let hidden = self.all.len() - first.len();
        let rest = match hidden {
            0 => Said::default(),
            n => say!("Of {n} more part nothing is known.|Of {n} more parts nothing is known."),
        };
        match first.first() {
            None if hidden == 0 => say!("Nothing on this board is known to wear out."),
            None => say!("Nothing tells how long the {hidden} parts last that wear out."),
            Some((a, [Until::TooMuch(what), _])) => say!("{} goes first: {what}.", name(a)).then(rest, " "),
            Some((a, [Until::Years(y, true), _])) => {
                say!("All that is known lasts {} or more, {} among them.", years(y * YEAR), name(a)).then(rest, " ")
            }
            Some((a, [u @ Until::Years(..), _])) => say!("{} goes first, after about {}.", name(a), u.says()).then(rest, " "),
            Some((a, [u, _])) => {
                let (name, uses) = (name(a), u.says());
                let text = match u.a_day() {
                    Some(d) => say!("{name} can be used least often, {uses}, which is {} for ten years.", rate(d)),
                    None => say!("{name} can be used least often, {uses}."),
                };
                text.then(rest, " ")
            }
        }
    }

    /// A table that other programs open.
    pub fn csv(&self, habits: &Habits) -> String {
        let mut out = String::from(code("Part,Value,What wears,Normal use,All chips at their most,Used,Promised,Here,What helps\n"));
        let mut row = |part: u32, cells: [&str; 7]| {
            let (name, value) = &self.parts[part as usize];
            let all = [name.as_str(), value].into_iter().chain(cells);
            let quoted: Vec<String> = all.map(|c| format!("\"{}\"", c.replace('"', "\"\""))).collect();
            out += &(quoted.join(",") + "\n");
        };
        for (age, [normal, most]) in self.first(habits) {
            let Ok(known) = &age.known else { continue };
            let often = age.often(habits).map_or(Said::default(), Often::says);
            let cells = [&age.wears.says(), &normal.says(), &most.says(), &often, &known.told, &known.under, &known.helps];
            row(age.part, cells.map(Said::english));
        }
        for (wears, why, parts) in self.unknown() {
            parts.iter().for_each(|p| row(*p, [wears.says().english(), code("not known"), code("not known"), "", why.english(), "", ""]));
        }
        out
    }
}

/// What a part promises.
struct Told {
    figures: Figures,
    /// Its capacity stands on the drawing, where it is what most have and not the least.
    is_mean: bool,
    by: By,
    /// Behind what it promises.
    from: Said,
}

/// The names of fields that tell how long a part lasts.
fn life_field<'a>(view: &View<'a>, part: u32) -> Option<&'a str> {
    let own = view.footprint(part).texts.iter().filter(|t| {
        let name = t.field.as_deref().unwrap_or("").to_lowercase();
        ["life", "endurance", code("load life")].iter().any(|w| name.starts_with(w)) && !name.starts_with("lifecycle") && !name.starts_with("life cycle")
    });
    own.map(|t| t.text.trim()).find(|t| !t.is_empty())
}

fn told(view: &View, part: u32, wears: Wears) -> Result<Told, Said> {
    let row = read::row(&view.names(part), wears.word());
    let mut own = match row {
        Some(row) => match &row.figures {
            Some(figures) => {
                // A plug or a button is what its footprint says. Others only sit on it.
                let names = view.names(part);
                let own = names.strip_suffix(&view.footprint(part).lib_id.rsplit(':').next().unwrap_or("").to_uppercase());
                let is_hint = !matches!(wears, Wears::Plug | Wears::Button) && !own.is_some_and(|own| read::row(own, wears.word()).is_some());
                let by = if row.is_usual || is_hint { By::Usual } else { By::Library };
                let from = match is_hint {
                    true => say!("only by the name of its footprint: {}", row.source),
                    false => Said::same(row.source),
                };
                Some(Told { figures: figures.clone(), is_mean: false, by, from })
            }
            None => None,
        },
        None => None,
    };
    if let Some(text) = life_field(view, part) {
        let mut drawn = figures(text).ok_or_else(|| say!("its field Life says \"{text}\", which can't be read as in {}", wears.asks()))?;
        // The rest is as it is known.
        if let Some(own) = &own {
            drawn.remembers = drawn.remembers.or(own.figures.remembers);
            drawn.capacity = drawn.capacity.or(own.figures.capacity);
        }
        own = Some(Told { is_mean: false, figures: drawn, by: By::Drawing, from: say!("its field Life") });
    }
    let capacity = view.footprint(part).field(code("Capacity")).and_then(figures).and_then(|f| f.capacity);
    let capacity = capacity.or_else(|| figures(&view.about(part))?.capacity);
    if let Some(ah) = capacity {
        let base = || Told { figures: Figures::default(), is_mean: true, by: By::Drawing, from: say!("as drawn") };
        let own = own.get_or_insert_with(base);
        (own.figures.capacity, own.is_mean) = (Some(ah), true);
    }
    own.ok_or_else(|| missing(view, part, wears))
}

fn missing(view: &View, part: u32, wears: Wears) -> Said {
    let is_banned = wears == Wears::Memory && read::row(&view.names(part), "memory").is_some();
    match is_banned {
        true => say!("its data sheet is not for programs to read. Write it into a field, as {}", wears.asks()),
        false => say!("nothing tells how long it lasts. Write it into a field, as {}", wears.asks()),
    }
}

/// What a relay switches, as its field `Switches` has it: `3 A`, `2 A motor`, `0.5 A lamp`.
fn switches(text: &str) -> Option<(f64, Load)> {
    let upper = text.trim().to_uppercase();
    let end = upper.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(upper.len());
    let number: f64 = upper[..end].parse().ok()?;
    let rest = upper[end..].trim_start();
    let amps = match rest {
        r if r.starts_with("MA") => 1e-3 * number,
        r if r.starts_with('A') => number,
        _ => return None,
    };
    Some((amps, load_of(&upper)))
}

fn load_of(words: &str) -> Load {
    let has = |all: &[&str]| all.iter().any(|w| words.contains(w));
    match () {
        () if has(&["MOTOR", "PUMP", "VALVE", "SOLENOID", "COIL", "INDUCTIVE", "FAN", "COMPRESSOR"]) => Load::Coil,
        () if has(&["LAMP", "BULB", "INCANDESCENT", "HALOGEN"]) => Load::Lamp,
        () => Load::Plain,
    }
}

/// Relays without contacts.
const SOLID: [&str; 12] = ["SSR", "SOLID", "OPTO", "TLP", "ASSR", "CPC1", "G3MB", "G3VM", "AQV", "AQY", "PHOTO", "MOSFET"];
/// Batteries that can be charged.
const CHARGED: [&str; 13] =
    ["LIPO", "LI-PO", "LI-ION", "LIION", "LIFEPO", "NIMH", "NICD", "18650", "21700", "14500", "LIR2", "ML20", "ACCU"];

impl Bench<'_> {
    /// Whether a part wears out, and what of it.
    fn wears(&self, part: u32) -> Option<Wears> {
        let view = self.view();
        if view.is_absent(part) {
            return None;
        }
        let names = view.names(part);
        let reference = view.part(part).reference.to_uppercase();
        let kind = view.part_kind(part);
        let is = |words: &[&str]| has_word(&names, words) || has_word(&reference, words);
        let nets = || view.by_number(part).into_iter().map(|r| view.net(r)).filter(|n| *n != NetId::NONE);
        // What drives a fan or a motor is none. But a motor on the board looks like a chip, or, with the TO in its
        // name, like a transistor.
        let letters = reference.trim_end_matches(|c: char| c.is_ascii_digit());
        let is_mover = nets().count() <= 2 || ["M", "MOT", "MG", "MOTOR", "FAN"].contains(&letters);
        let is_chip = matches!(kind, Kind::Regulator | Kind::Transistor | Kind::Chip) && !is_mover;
        let is_driver = is_chip || ["DRIVER", "CONTROLLER"].iter().any(|w| names.contains(w));
        let own = match kind {
            Kind::Relay => return (!SOLID.iter().any(|w| names.contains(w))).then_some(Wears::Contacts),
            _ if !is_driver && is(&["FAN", "FANS", "BLOWER"]) => Wears::Fan,
            Kind::Connector if nets().count() <= 4 && nets().any(|n| has_word(&view.net_name(n).to_uppercase(), &["FAN"])) => Wears::Fan,
            _ if !is_driver && is(&["MOTOR", "PUMP", "SERVO", "STEPPER"]) => Wears::Motor,
            Kind::Battery => self.battery(part, &names),
            Kind::Connector if self.inputs.iter().any(|i| i.part == Some(part) && i.cells > 0) => self.battery(part, &names),
            _ if read::row(&names, "filament").is_some() => Wears::Filament,
            _ if !is_chip && kind != Kind::Led && is(&["LAMP", "BULB", "INCANDESCENT"]) && !is(&["NEON", "FLASH", "LED"]) => Wears::Filament,
            Kind::Led => Wears::Light,
            _ if kind != Kind::Connector && read::row(&names, "memory").is_some() => Wears::Memory,
            _ if read::row(&names, "knob").is_some() || is(&["POTENTIOMETER", "ENCODER", "ROTARYENCODER", "TRIMMER", "POT"]) => Wears::Knob,
            Kind::Switch => Wears::Button,
            Kind::Connector => Wears::Plug,
            _ => return life_field(&view, part).filter(|_| kind != Kind::Capacitor).map(|_| Wears::Other),
        };
        Some(own)
    }

    fn battery(&self, part: u32, names: &str) -> Wears {
        let cells = self.inputs.iter().any(|i| i.part == Some(part) && i.cells > 0);
        let is_charged = CHARGED.iter().any(|w| names.contains(w)) || cells && read::row(names, "cell").is_none();
        if is_charged { Wears::Accumulator } else { Wears::Cell }
    }

    /// What flows through the contacts of a relay once they close, at most, in normal use and with all chips at
    /// their most. None if nothing on the board tells.
    fn contact_amps(&self, runs: &Runs, part: u32) -> Option<[f64; 2]> {
        let view = self.view();
        let relay = relay::of(&view, part)?;
        let mut out = [0.0_f64; 2];
        for [middle, closed, open] in relay.contacts {
            for other in [closed, open].into_iter().flatten() {
                let Some(middle) = middle else { continue };
                let has_more = |r| view.net(r) != NetId::NONE && view.on(view.net(r)).len() > 1;
                if !has_more(middle) || !has_more(other) || view.net(middle) == view.net(other) {
                    continue;
                }
                let mut list = self.elements.clone();
                let ends = vec![End::Pad(middle), End::Pad(other)];
                list.push(Element { part, does: Does::Resistor { ohms: CONTACT }, ends });
                for (amps, (work, near)) in out.iter_mut().zip([(Work::Normal, &runs.normal), (Work::Most, &runs.most)]) {
                    let as_drawn = |_| None;
                    let other = Other { list: Some(&list), near: Some(near), ..Other::of(&as_drawn) };
                    // What can't be solved is left as not known.
                    let Ok(state) = self.run_with(work, false, &other, &HashMap::new()) else { continue };
                    let own = state.amps.last().and_then(|a| a.first()).copied().unwrap_or(0.0);
                    *amps = amps.max(own.abs());
                }
            }
        }
        (out[1].max(out[0]) >= SWITCHES).then(|| [out[0], out[1].max(out[0])])
    }

    /// The most volts of direct current that a relay takes away with an open contact.
    fn contact_volts(&self, runs: &Runs, part: u32) -> f64 {
        let view = self.view();
        if self.inputs.iter().any(|i| i.is_mains) {
            return 0.0;
        }
        let volts = |r: PadRef| view.net(r).0;
        let volts = |r: PadRef| runs.normal.volts.get(volts(r) as usize).copied().filter(|v| v.is_finite());
        let contacts = relay::of(&view, part).map_or(Vec::new(), |r| r.contacts);
        let pairs = contacts.iter().flat_map(|[middle, closed, open]| [(*middle, *closed), (*middle, *open)]);
        let across = pairs.filter_map(|(a, b)| Some((volts(a?)? - volts(b?)?).abs()));
        across.fold(0.0, f64::max)
    }

    /// All on the board that wears out. `lives` are its capacitors.
    pub fn ages(&self, runs: &Runs, lives: &[Life]) -> Ages {
        let view = self.view();
        let mut all: Vec<Age> = lives.iter().map(|l| self.capacitor(l)).collect();
        for part in 0..self.parts.len() as u32 {
            let Some(wears) = self.wears(part) else { continue };
            let known = self.known_age(runs, part, wears).map(|mut known| {
                known.often = view.footprint(part).field(code("Used")).and_then(often);
                known
            });
            all.push(Age { part, wears, known });
        }
        let parts = (0..self.parts.len() as u32).map(|p| (view.footprint(p).reference().to_owned(), view.footprint(p).value().to_owned())).collect();
        Ages { all, parts }
    }

    fn capacitor(&self, l: &Life) -> Age {
        let known = l.endures.map(|e| {
            let of = |s: &crate::Lasts| match s.hours {
                Some(hours) => Fate::Wears(Store::Hours(hours)),
                None => Fate::TooMuch(say!("it gets {} warm, and is made for {} °C", degrees(s.celsius + s.warmer), e.celsius)),
            };
            let base = if l.aging == Aging::Hybrid { say!("1.7 times or twice") } else { say!("twice") };
            Known {
                normal: of(&l.normal),
                most: of(&l.most),
                longest: None,
                often: None,
                by: e.by,
                told: say!("{} hours at {} °C, {}", count(e.hours), e.celsius, if e.by == By::Library { say!("by its order number") } else { say!("as drawn") }),
                under: say!("{} inside", degrees(l.normal.celsius + l.normal.warmer)),
                helps: say!("10 °C less make it last {base} as long. So does one made for more hours."),
            }
        });
        Age { part: l.part, wears: Wears::Capacitor, known: known.ok_or_else(|| missing(&self.view(), l.part, Wears::Capacitor)) }
    }

    fn known_age(&self, runs: &Runs, part: u32, wears: Wears) -> Result<Known, Said> {
        let view = self.view();
        let own = told(&view, part, wears)?;
        let lacks = || say!("what is told of it lacks something. It should be as in {}", wears.asks());
        let f = &own.figures;
        let states: [&State; 2] = [&runs.normal, runs.hardest(part)];
        let celsius = states.map(|s| match view.part_kind(part) {
            // It is only plugged in here.
            Kind::Connector => self.around,
            _ => s.celsius[part as usize],
        });
        let warm = degrees(celsius[0]);
        let both = |of: &dyn Fn(usize) -> Fate| -> [Fate; 2] { [of(0), of(1)] };
        let hours = |hours: Option<f64>, else_: &dyn Fn() -> Said| match hours {
            Some(h) => Fate::Wears(Store::Hours(h)),
            None => Fate::TooMuch(else_()),
        };
        let mut longest = None;
        let (promises, fates, under, helps): (Said, [Fate; 2], Said, Said) = match wears {
            Wears::Contacts => {
                let volts = self.contact_volts(runs, part);
                let points = f.times_by_amps_at(volts, CALM);
                if points.is_empty() && !f.times_by_amps().is_empty() {
                    let v = three(volts);
                    return Err(say!(
                        "it switches {v} V of direct current. Above {CALM} V sparks last longer, and its figure is not for that. Write what its data sheet says for it into a field, as Life = 100000 at 0.3 A {v} V DC"
                    ));
                }
                let rated = points.iter().map(|p| p.1).reduce(f64::max).ok_or_else(lacks)?;
                let drawn = match view.footprint(part).field(code("Switches")).map(str::trim).filter(|t| !t.is_empty()) {
                    Some(text) => Some(switches(text).ok_or_else(|| say!("its field Switches says \"{text}\", which can't be read as 3 A, 2 A motor or 0.5 A lamp"))?),
                    None => None,
                };
                let ends: String = relay::of(&view, part).iter().flat_map(|r| r.contacts.iter().flatten().flatten().copied().collect::<Vec<_>>())
                    .map(|r| view.net_name(view.net(r)).to_uppercase() + " ").collect();
                let load = drawn.map_or_else(|| load_of(&ends), |d| d.1);
                let found = drawn.map(|d| [d.0; 2]).or_else(|| self.contact_amps(runs, part));
                let amps = found.unwrap_or([rated; 2]);
                let mechanical = f.mechanical().unwrap_or(f64::INFINITY);
                let bears = |amps: f64| rules::contacts(&points, amps, load).map(|n| n.min(mechanical));
                let bears_so = crate::amps(amps[0]);
                let what = match load {
                    Load::Plain => say!("switches {bears_so}"),
                    Load::Coil => say!("switches {bears_so} of a motor or coil"),
                    Load::Lamp => say!("switches {bears_so} of a lamp"),
                };
                let from = match (drawn, found) {
                    (Some(_), _) => say!("as its field Switches says"),
                    (None, Some(_)) => say!("as simulated"),
                    (None, None) => say!("the most it is made for, as nothing tells what hangs on it. A field Switches = 3 A does"),
                };
                // Nobody has said what it is, and a motor or a lamp wears them faster.
                let but = match (drawn, load) {
                    (None, Load::Plain) => say!("Counted for neither a motor nor a lamp, which wear them faster: say so with Switches = 2 A motor"),
                    _ => Said::default(),
                };
                let fate = |k: usize| match bears(amps[k]) {
                    Some(n) => Fate::Wears(Store::Times(n)),
                    None => Fate::TooMuch(say!("its contacts switch {}, and are made for {rated} A", crate::amps(amps[k]))),
                };
                let gains = bears(amps[0] / 2.0).zip(bears(amps[0])).map(|(a, b)| a / b).filter(|g| *g >= 1.15);
                let helps = match gains {
                    Some(gain) => say!("With half the current they last {gain:.1} times as long. A switch without contacts, such as a solid state relay, doesn't wear out."),
                    None => say!("Switch it less often, or take one without contacts, such as a solid state relay."),
                };
                let promises: Vec<Said> = points.iter().map(|(n, a)| say!("{} times at {a} A", count(*n))).collect();
                (Said::join(promises, ", "), both(&fate), what.then(from, ", ").then(but, ". "), helps)
            }
            Wears::Fan => {
                let points = f.hours_by_celsius();
                if points.is_empty() {
                    return Err(lacks());
                }
                let fate = |k: usize| hours(rules::fan(&points, celsius[k]), &|| say!("its air of {} is warmer than fans are made for", degrees(celsius[k])));
                let promises: Vec<Said> = points.iter().map(|(h, c)| say!("{} hours at {c} °C", count(*h))).collect();
                let helps = say!("Cooler air, and letting it stand still or turn slowly while nothing is warm.");
                (Said::join(promises, ", "), both(&fate), say!("in air of {warm}"), helps)
            }
            Wears::Light => {
                let points = f.hours_by_celsius();
                if points.is_empty() {
                    return Err(lacks());
                }
                let fate = |k: usize| hours(rules::light(&points, celsius[k]), &|| say!("it gets {} warm, more than its hours are told for", degrees(celsius[k])));
                let promises: Vec<Said> = points.iter().map(|(h, c)| say!("{} hours at {c} °C", count(*h))).collect();
                (Said::join(promises, ", "), both(&fate), say!("on a board of {warm}"), say!("More copper under it, or less current."))
            }
            Wears::Filament => {
                let point = *f.hours_by_volts().first().ok_or_else(lacks)?;
                let pads = view.by_number(part);
                let across = |s: &State| match pads[..] {
                    [a, b] => (s.volts[view.net(a).0 as usize] - s.volts[view.net(b).0 as usize]).abs(),
                    _ => 0.0,
                };
                let volts = states.map(across);
                let is_seen = volts[0] > 0.5;
                let volts = if is_seen { volts } else { [point.1; 2] };
                let fate = |k: usize| hours(rules::filament(point, volts[k]), &|| say!("it gets {} V, and is made for {} V", three(volts[k]), point.1));
                let volts_is = three(volts[0]);
                let under = match is_seen {
                    true => say!("at {volts_is} V"),
                    false => say!("at {volts_is} V, its own voltage, as the simulation doesn't tell what it gets"),
                };
                let helps = say!("5 % less voltage makes it last almost twice as long. An LED lasts far longer.");
                (say!("{} hours at {} V", count(point.0), point.1), both(&fate), under, helps)
            }
            Wears::Cell | Wears::Accumulator => {
                let ah = f.capacity.ok_or_else(|| say!("nothing tells how much is in it. Write it into a field, as {}", wears.asks()))?;
                let mine: Vec<usize> = self.inputs.iter().filter(|i| i.part == Some(part)).map(|i| i.element).collect();
                let gives = |s: &State| mine.iter().map(|e| -s.amps[*e][0]).sum::<f64>().max(0.0);
                let amps = states.map(gives);
                let gives = match mine.is_empty() {
                    true => say!("gives nothing in the simulation, so only its age counts"),
                    false => say!("gives {} while the board is awake", crate::amps(amps[0])),
                };
                let is_cell = wears == Wears::Cell;
                let charges = f.times().filter(|_| !is_cell);
                if !is_cell && charges.is_none() {
                    return Err(say!("nothing tells how often it can be charged. Write it into a field, as {}", wears.asks()));
                }
                let ah = if is_cell && own.is_mean { ah * rules::LEAST } else { ah };
                let fate = |k: usize| Fate::Wears(match charges {
                    None => Store::Cell { ah, amps: amps[k], celsius: celsius[k] },
                    Some(charges) => Store::Accumulator { ah, amps: amps[k], charges, celsius: celsius[k] },
                });
                let promises = match charges {
                    None => say!("{} mAh", three(1e3 * ah)),
                    Some(n) => say!("{} mAh, {} charges until 80 % are left", three(1e3 * ah), count(n)),
                };
                if is_cell {
                    longest = Some(rules::CELL_YEARS);
                }
                let helps = match is_cell {
                    true => say!("Let the board sleep more, or take a larger one."),
                    false => say!("Keep it cool and don't leave it full all the time. A larger one is charged less often."),
                };
                (promises, both(&fate), say!("{gives}, at {warm}"), helps)
            }
            Wears::Motor => {
                let own = f.hours().ok_or_else(lacks)?;
                let fate = |_| Fate::Wears(Store::Hours(own));
                (say!("{} hours", count(own)), both(&fate), say!("turns all the time that the board is on"), say!("Let it turn only while it has to. One without brushes lasts longer."))
            }
            Wears::Memory | Wears::Plug | Wears::Button | Wears::Knob => {
                let times = f.times().ok_or_else(lacks)?;
                longest = f.remembers;
                let (under, helps) = match wears {
                    Wears::Memory => (say!("counted for the place that is written most, at {warm}"), say!("Write to ten places by turns, and it lasts ten times as long. Collect what is new, and write less often.")),
                    Wears::Plug => (Said::default(), say!("A short cable that stays in it takes the wear.")),
                    _ => (Said::default(), say!("One that is made for more.")),
                };
                let promises = match f.remembers {
                    Some(years) => say!("{} times, and remembers for {years} years", count(times)),
                    None => say!("{} times", count(times)),
                };
                let told_at = f.points.first().and_then(|p| p.celsius).unwrap_or(25.0);
                let bears = |k: usize| match wears {
                    Wears::Memory => (rules::writes(celsius[k]) / rules::writes(told_at)).min(1.0),
                    _ => 1.0,
                };
                let fate = |k: usize| Fate::Wears(Store::Times(times * bears(k)));
                (promises, both(&fate), under, helps)
            }
            Wears::Other | Wears::Capacitor => {
                let store = f.hours().map(Store::Hours).or(f.times().map(Store::Times)).ok_or_else(lacks)?;
                let says = match store {
                    Store::Hours(h) => say!("{} hours", count(h)),
                    _ => say!("{} times", count(f.times().unwrap_or(0.0))),
                };
                (says, both(&|_| Fate::Wears(store)), say!("taken as it is told, whatever it has to bear"), say!("One that is made for more."))
            }
        };
        let [normal, most] = fates;
        let by = match own.by {
            By::Drawing => own.from.clone(),
            By::Library => say!("data sheet: {}", own.from),
            By::Usual => own.from.clone(),
        };
        Ok(Known { normal, most, longest, often: None, by: own.by, told: say!("{promises} ({by})"), under, helps })
    }

    /// Parts that wear out soon or bear too much. Capacitors have notes of their own.
    pub fn age_notes(&self, ages: &Ages) -> Vec<Note> {
        let view = self.view();
        let habits = Habits::default();
        let first = ages.first(&habits).into_iter();
        // Everybody knows that a battery gets empty.
        let first = first.filter(|(a, _)| !matches!(a.wears, Wears::Capacitor | Wears::Cell | Wears::Accumulator));
        let note = |(age, [normal, most]): (&Age, [Until; 2])| {
            let name = view.name(age.part);
            let known = age.known.as_ref().ok()?;
            let (is_bad, text) = match (&normal, &most) {
                (Until::TooMuch(what), _) => (true, say!("{name}: {what}.")),
                (_, Until::TooMuch(what)) => (false, say!("{name}: {what} when all chips take their most.")),
                (Until::Years(y, _), _) if *y < SHORT => {
                    (false, say!("{name} is worn out after about {}, if the board is always on. {}", normal.says(), known.helps))
                }
                _ => return None,
            };
            Some(Note { part: Some(age.part), net: None, during: None, is_bad, text })
        };
        first.filter_map(note).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_numbers_for_people() {
        assert_eq!((count(97_403.0), count(1e6), count(312.4)), ("97,400".to_owned(), "1,000,000".to_owned(), "312".to_owned()));
        for (a_day, says) in [
            (27.4, "27 times a day"), (1.0, "once a day"), (0.41, "2.9 times a week"), (0.054, "1.6 times a month"),
            (0.005, "1.8 times a year"), (96.0, "96 times a day"), (14_400.0, "14,400 times a day"),
        ] {
            assert_eq!(rate(a_day), says);
        }
    }

    #[test]
    fn reads_what_a_relay_switches() {
        assert_eq!(switches("3 A"), Some((3.0, Load::Plain)));
        assert_eq!(switches("2A motor"), Some((2.0, Load::Coil)));
        assert_eq!(switches("500 mA lamp"), Some((0.5, Load::Lamp)));
        assert_eq!(switches("a lot"), None);
    }
}

/// Why something isn't known, without where to write it.
pub fn only_why(why: &Said) -> Said {
    let all = [
        say!("its data sheet is not for programs to read"),
        say!("nothing tells how long it lasts"),
        say!("nothing tells how much is in it"),
        say!("nothing tells how often it can be charged"),
    ];
    let own = all.into_iter().find(|s| why.starts_with(&format!("{}. Write it into", s.english())));
    own.unwrap_or_else(|| why.clone())
}
