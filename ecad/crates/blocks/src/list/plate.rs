//! Draws a page from what each pin is joined to: chips in the upper rows, below them the parts that belong to them,
//! hung from top to bottom. Where the pins are comes from the library, so nobody has to know it here.

use crate::Refusal;
use ecad_say::Said;
use crate::ready::draw::{At, Drawing};
use ecad_geom::Nm;
use ecad_library::{Libraries, Places};
use ecad_schematic::{PinKind, Shape, read_lib_symbol};
use ecad_sexpr::Doc;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

/// What a pin, or the end of a part, is joined to.
#[derive(Clone, PartialEq, Debug)]
pub enum To {
    /// A name that holds on this page.
    Net(String),
    /// A pin of the box of this page.
    Port(String, Shape),
    /// The same, where the page has the name at other places too.
    Both(String, Shape),
    Ground,
    /// The sign of a supply, which holds on all pages.
    Supply(&'static str),
    /// Nothing, and that is right.
    Open,
}

pub fn net(name: &str) -> To {
    To::Net(name.to_owned())
}

pub const V33: To = To::Supply("power:+3V3");

/// A part with its reason.
#[derive(Clone, Debug)]
pub struct Bit {
    pub symbol: &'static str,
    pub value: String,
    pub footprint: &'static str,
    pub role: &'static str,
    pub why: Said,
    /// The pin that is above in a row from top to bottom.
    pub top: &'static str,
}

pub fn bit(symbol: &'static str, value: &str, footprint: &'static str, role: &'static str, why: &str) -> Bit {
    // Current runs down: into the anode, out of the cathode.
    let top = if symbol.contains(":LED") || symbol.contains(":D") || symbol.contains("Diode:") { "2" } else { "1" };
    Bit { symbol, value: value.to_owned(), footprint, role, why: Said::name(why.to_owned()), top }
}

const R0603: &str = "Resistor_SMD:R_0603_1608Metric";
const C0603: &str = "Capacitor_SMD:C_0603_1608Metric";
const C0805: &str = "Capacitor_SMD:C_0805_2012Metric";

pub fn resistor(value: &str, role: &'static str, why: &str) -> Bit {
    bit("Device:R", value, R0603, role, why)
}

pub fn capacitor(value: &str, role: &'static str, why: &str) -> Bit {
    // From 4.7 uF on the small package loses most of it to the voltage.
    let large = value.split("uF").next().and_then(|v| v.parse::<f64>().ok()).is_some_and(|v| v > 4.0);
    bit("Device:C", value, if large && value.contains("uF") { C0805 } else { C0603 }, role, why)
}

/// A pin of a symbol: its number, where its end is, in steps of 1.27 mm from the middle, and which way leads out.
#[derive(Clone, Debug)]
struct Leg {
    number: String,
    kind: PinKind,
    at: At,
    out: At,
}

/// The pins of the symbols that were asked for.
pub struct Legs {
    libraries: Libraries,
    known: RefCell<HashMap<&'static str, Rc<Vec<Leg>>>>,
}

const STEP: Nm = 1_270_000;

impl Legs {
    pub fn new() -> Legs {
        Legs { libraries: Libraries::with(&Places { built_in: true, ..Default::default() }), known: RefCell::default() }
    }

    /// The numbers of all pins that can be joined to something.
    pub fn numbers(&self, symbol: &'static str) -> Result<Vec<String>, Refusal> {
        let legs = self.of(symbol)?;
        Ok(legs.iter().filter(|l| l.kind != PinKind::NoConnect).map(|l| l.number.clone()).collect())
    }

    /// A symbol as the library has it.
    pub fn doc(&self, symbol: &str) -> Option<Doc> {
        self.libraries.symbol(symbol).ok().map(|s| s.doc)
    }

    /// Whether a pin of the symbol is of this kind, one of those with these numbers.
    pub fn has(&self, symbol: &'static str, numbers: &[&str], kind: PinKind) -> bool {
        self.of(symbol).is_ok_and(|all| all.iter().any(|l| l.kind == kind && numbers.contains(&l.number.as_str())))
    }

    fn of(&self, symbol: &'static str) -> Result<Rc<Vec<Leg>>, Refusal> {
        if let Some(legs) = self.known.borrow().get(symbol) {
            return Ok(legs.clone());
        }
        let read = |e: String| Refusal::Read(PathBuf::from(symbol), e);
        let found = self.libraries.symbol(symbol).map_err(|e| read(e.to_string()))?;
        let (lib, _) = read_lib_symbol(&found.doc).ok_or_else(|| read("it has no symbol".into()))?;
        let legs = lib.pins.iter().filter(|p| p.body <= 1 && p.unit <= 1);
        let legs = legs.map(|p| Leg {
            number: p.number.clone(),
            kind: p.kind,
            at: ((p.at.x / STEP) as i32, (p.at.y / STEP) as i32),
            // The angle leads from the end of the pin to the body.
            out: match p.angle {
                90 => (0, 1),
                180 => (1, 0),
                270 => (0, -1),
                _ => (-1, 0),
            },
        });
        let legs = Rc::new(legs.collect::<Vec<_>>());
        self.known.borrow_mut().insert(symbol, legs.clone());
        Ok(legs)
    }
}

/// How long a name is, in steps.
fn long(name: &str) -> i32 {
    name.chars().count() as i32 + 1
}

/// The width of a row from top to bottom, with the words beside its parts.
const COLUMN: i32 = 17;
const LEFT: i32 = 10;
const RIGHT: i32 = 205;

/// A page in the making.
pub struct Plate<'a> {
    legs: &'a Legs,
    pub d: Drawing,
    x: i32,
    /// Where this row begins, and the lowest that something in it reaches.
    y: i32,
    low: i32,
}

impl<'a> Plate<'a> {
    pub fn new(legs: &'a Legs) -> Plate<'a> {
        Plate { legs, d: Drawing::default(), x: LEFT, y: 24, low: 24 }
    }

    /// Goes on below all that is there.
    pub fn next_row(&mut self) {
        (self.x, self.y) = (LEFT, self.low + 10);
    }

    /// Where words can begin.
    pub fn below(&self) -> At {
        (LEFT, self.low + 8)
    }

    /// Words above what comes next in this row.
    pub fn head(&mut self, words: &str) {
        self.d.heads.push((words.to_owned(), (self.x, self.y - 5)));
    }

    /// The end of a wire that leads away in the direction `out`.
    fn end(&mut self, at: At, out: At, to: &To) {
        let turns = |rest: At| {
            // Quarters against the clock from how the sign stands by itself.
            let order = [(0, 1), (1, 0), (0, -1), (-1, 0)];
            let place = |a: At| order.iter().position(|o| *o == a).unwrap_or(0);
            ((4 + place(out) - place(rest)) % 4) as u8
        };
        match to {
            To::Open => {}
            To::Ground => self.d.sign_turned("power:GND", at, turns((0, 1))),
            To::Supply(sign) => self.d.sign_turned(sign, at, turns((0, -1))),
            To::Net(name) => self.d.label(name, at, out),
            To::Port(name, shape) => self.d.ports.push((name.clone(), *shape, at, out.0 >= 0)),
            To::Both(name, shape) => {
                let far = (at.0 + out.0 * long(name), at.1 + out.1 * long(name));
                self.d.wire(&[at, far]);
                self.d.label(name, if out.0 < 0 { far } else { at }, (1, 0));
                self.d.ports.push((name.clone(), *shape, far, out.0 >= 0));
            }
        }
    }

    /// A chip with all its pins. `joins` names pins by their numbers; one that isn't named is a mistake here.
    pub fn chip(&mut self, chip: &Bit, joins: &[(&str, To)]) -> Result<(), Refusal> {
        let legs = self.legs.of(chip.symbol)?;
        let mut pins: Vec<(Leg, To)> = Vec::new();
        for leg in legs.iter() {
            let to = joins.iter().find(|j| j.0.split(' ').any(|n| n == leg.number)).map(|j| j.1.clone());
            let to = match to {
                Some(to) => to,
                None if leg.kind == PinKind::NoConnect => continue,
                // Several pins of one supply lie on each other in most symbols.
                None if legs.iter().any(|l| l.at == leg.at && joins.iter().any(|j| j.0.split(' ').any(|n| n == l.number))) => continue,
                None => return Err(Refusal::Read(chip.symbol.into(), format!("pin {} has no use", leg.number))),
            };
            if !pins.iter().any(|(l, _)| l.at == leg.at) {
                pins.push((leg.clone(), to));
            }
        }
        let room = |side: i32| {
            let own = pins.iter().filter(|(l, _)| l.out.0 == side);
            let names = own.clone().filter(|(_, to)| !is_sign(to)).map(|(_, to)| words(to)).max().unwrap_or(0);
            own.map(|(l, to)| l.at.0.abs() + if is_sign(to) { names + 10 } else { 3 + words(to) }).max().unwrap_or(0).max(legs.iter().map(|l| l.at.0 * side).max().unwrap_or(0))
        };
        // Its name stands beside or above its right side.
        let body = legs.iter().map(|l| l.at.0).max().unwrap_or(0);
        let (left, right) = (room(-1), room(1).max(body + long(&chip.value)));
        let above = -legs.iter().map(|l| l.at.1).min().unwrap_or(0);
        let under = legs.iter().map(|l| l.at.1).max().unwrap_or(0);
        if self.x > LEFT && self.x + left + right > RIGHT {
            self.next_row();
        }
        let middle = (self.x + left, self.y + above + 4);
        self.d.part(chip.symbol, middle, chip.value.clone(), chip.footprint, chip.role, chip.why.clone());
        let on = |at: At, out: At, by: i32| (middle.0 + at.0 + by * out.0, middle.1 + at.1 + by * out.1);
        for out in [(0, -1), (0, 1), (-1, 0), (1, 0)] {
            let mut side: Vec<&(Leg, To)> = pins.iter().filter(|(l, _)| l.out == out).collect();
            side.sort_by_key(|(l, _)| if out.0 == 0 { l.at.0 } else { l.at.1 });
            // Signs stand across the wires, so beside others they need a place further out.
            let names = side.iter().filter(|(_, to)| !is_sign(to) && *to != To::Open).map(|(_, to)| words(to)).max();
            let (mut last, mut stub) = (i32::MIN / 2, 2);
            // Neighbours that go to the same place share one end.
            for same in side.chunk_by(|a, b| a.1 == b.1 && a.1 != To::Open) {
                if same[0].1 == To::Open {
                    self.d.crosses.push(on(same[0].0.at, out, 0));
                    continue;
                }
                stub = match &same[0].1 {
                    To::Supply(_) | To::Ground if out.0 != 0 => {
                        let is_near = same[0].0.at.1 - last <= 4;
                        last = same[same.len() - 1].0.at.1;
                        let near = 2 + names.unwrap_or(0);
                        if is_near && stub == near { near + 5 } else { near }
                    }
                    _ => 2,
                };
                for (leg, _) in same {
                    self.d.wire(&[on(leg.at, out, 0), on(leg.at, out, stub)]);
                }
                for two in same.windows(2) {
                    self.d.wire(&[on(two[0].0.at, out, stub), on(two[1].0.at, out, stub)]);
                }
                self.end(on(same[0].0.at, out, stub), out, &same[0].1);
            }
        }
        self.low = self.low.max(middle.1 + under + 6);
        self.x += left + right + 6;
        Ok(())
    }

    /// Parts between `top` and what stands at the end, one below the other. What is behind a part is what its lower end is
    /// joined to; [`To::Open`] between two parts gives that place no name.
    pub fn hang(&mut self, top: To, parts: Vec<(Bit, To)>) -> Result<(), Refusal> {
        let widest = parts.iter().map(|(b, _)| long(&b.value)).max().unwrap_or(0);
        let ports = std::iter::once(&top).chain(parts.iter().map(|p| &p.1)).map(words).max().unwrap_or(0);
        let wide = COLUMN.max(widest + 9).max(ports + 8);
        if self.x > LEFT && self.x + wide > RIGHT {
            self.next_row();
        }
        let x = self.x + 4;
        let mut y = self.y;
        let up = matches!(top, To::Supply(_));
        self.end((x, y), if up { (0, -1) } else { (1, 0) }, &top);
        let count = parts.len();
        for (i, (part, below)) in parts.into_iter().enumerate() {
            let legs = self.legs.of(part.symbol)?;
            let find = |n: &str| legs.iter().find(|l| l.number == n);
            let gone = || Refusal::Read(part.symbol.into(), "it has no such pin".into());
            let first = find(part.top).ok_or_else(gone)?;
            let last = legs.iter().find(|l| l.number != part.top).ok_or_else(gone)?;
            // The way from its upper to its lower pin, as the library has it, to lead down.
            let way = ((last.at.0 - first.at.0).signum(), (last.at.1 - first.at.1).signum());
            let turns = match way {
                (0, 1) => 0,
                (-1, _) => 1,
                (0, _) => 2,
                _ => 3,
            };
            let length = (last.at.0 - first.at.0).abs().max((last.at.1 - first.at.1).abs());
            let start = y + 1;
            self.d.wire(&[(x, y), (x, start)]);
            // The middle lies between both pins for all that is used here.
            self.d.part(part.symbol, (x, start + length / 2), part.value.clone(), part.footprint, part.role, part.why.clone()).turns = turns;
            y = start + length + 1;
            self.d.wire(&[(x, start + length), (x, y)]);
            let is_last = i + 1 == count;
            match below {
                To::Open if is_last => {}
                To::Open => {}
                To::Ground | To::Supply(_) => self.end((x, y), (0, 1), &below),
                _ => {
                    if is_last {
                        // Away from the words of the part.
                        self.d.wire(&[(x, y), (x, y + 2)]);
                        y += 2;
                    }
                    self.end((x, y), (1, 0), &below);
                    if !is_last {
                        self.d.wire(&[(x, y), (x, y + 2)]);
                        y += 2;
                    }
                }
            }
        }
        self.low = self.low.max(y + 4);
        self.x += wide;
        Ok(())
    }

    /// The same part several times from a supply to ground.
    pub fn stores(&mut self, supply: &To, parts: &[(&str, &str)]) -> Result<(), Refusal> {
        for (value, why) in parts {
            self.hang(supply.clone(), vec![(capacitor(value, "Capacitor", why), To::Ground)])?;
        }
        Ok(())
    }

    /// Says that a net has a source where the electrical check could not know it.
    pub fn flag(&mut self, to: To) {
        let (x, y) = (self.x + 4, self.y + 4);
        self.d.flag((x, y));
        self.d.wire(&[(x, y), (x + 4, y)]);
        self.end((x + 4, y), (1, 0), &to);
        self.low = self.low.max(y + 4);
        self.x += COLUMN.max(words(&to) + 12);
    }
}

fn is_sign(to: &To) -> bool {
    matches!(to, To::Supply(_) | To::Ground)
}

fn words(to: &To) -> i32 {
    match to {
        To::Net(name) => long(name),
        To::Port(name, _) => long(name) + 3,
        To::Both(name, _) => 2 * long(name) + 3,
        To::Supply(sign) => long(sign) - 4,
        To::Ground => 4,
        To::Open => 1,
    }
}
