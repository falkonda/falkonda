//! Draws a supply: what is at the input on the left, the chip in the middle, what is at the output on the right. Names of
//! nets join them, so that each chip can stay as its symbol is.

use ecad_say::Said;
use super::chips::{Chip, Net, Pin};
use super::draw::{At, Drawing};
use crate::list::plate::Legs;
use ecad_schematic::{PinKind, Shape};

/// A part beside the chip, between two nets.
#[derive(Clone, Debug)]
pub struct Bit {
    pub symbol: &'static str,
    pub between: (Net, Net),
    pub value: String,
    pub footprint: String,
    pub role: &'static str,
    pub why: Said,
}

const GAP: i32 = 16;
const RAIL: i32 = 28;
const BELOW: i32 = 56;

pub fn name(net: Net) -> &'static str {
    match net {
        Net::In => "VIN",
        Net::Out => "VOUT",
        Net::Ground => "GND",
        Net::Switch => "SW",
        Net::Boost => "BOOT",
        Net::Feedback => "FB",
        Net::Enable => "EN",
        Net::Own => "VCC",
        Net::Rate => "RT",
        Net::Slow => "SS",
        Net::Switch2 => "SW2",
        Net::Compare => "COMP",
        Net::Open | Net::Middle => "",
    }
}

/// Away from the symbol.
fn out_of(pin: &Pin) -> At {
    match pin.at {
        (_, y) if y <= -8 => (0, -1),
        (x, y) if y >= 6 && x.abs() <= 4 => (0, 1),
        (x, _) => (x.signum(), 0),
    }
}

impl Bit {
    fn draw(&self, d: &mut Drawing, at: At, turns: u8) {
        d.part(self.symbol, at, self.value.clone(), &self.footprint, self.role, self.why.clone()).turns = turns;
    }

    /// Upright, from a wire at `at` to ground.
    fn hang(&self, d: &mut Drawing, (x, y): At) {
        // A diode has its first pin on the left, the others above.
        let turns = if self.symbol.contains(":D") { 3 } else { 0 };
        self.draw(d, (x, y + 3), turns);
        d.wire(&[(x, y + 6), (x, y + 8)]);
        d.ground((x, y + 8));
    }
}

/// The drawing, and where words can begin below it.
pub fn sketch(chip: &Chip, why: Said, bits: &[Bit]) -> (Drawing, At) {
    let mut d = Drawing::default();
    let on = |a: Net, b: Net| bits.iter().filter(move |p| p.between == (a, b));
    let is_fixed = chip.fixed.is_some();

    // The input.
    let mut x = 22;
    for c in on(Net::In, Net::Ground) {
        c.hang(&mut d, (x, RAIL));
        x += GAP;
    }
    d.wire(&[(12, RAIL), (x, RAIL)]);
    d.label("VIN", (x, RAIL), (1, 0));
    d.ports.push(("VIN".into(), Shape::Input, (12, RAIL), false));
    d.ground_flag = vec![(22, RAIL + 7), (15, RAIL + 7)];

    // The chip.
    let wide = chip.pins.iter().map(|p| p.at.0.abs()).max().unwrap_or(0);
    let (cx, cy) = (x + wide + 18, 36);
    d.part(chip.symbol, (cx, cy), chip.name.to_owned(), chip.footprint, "Regulator", why);
    let mut done = vec![false; chip.pins.len()];
    for (i, pin) in chip.pins.iter().enumerate() {
        if done[i] {
            continue;
        }
        let out = out_of(pin);
        let end = |p: &Pin| (cx + p.at.0 + 2 * out.0, cy + p.at.1 + 2 * out.1);
        // All of one net on one side share one name.
        let same = |p: &Pin| p.net == pin.net && out_of(p) == out;
        let group: Vec<usize> = (i..chip.pins.len()).filter(|&k| same(&chip.pins[k])).collect();
        for &k in &group {
            done[k] = true;
            let p = &chip.pins[k];
            match p.net {
                Net::Open => d.crosses.push((cx + p.at.0, cy + p.at.1)),
                _ => d.wire(&[(cx + p.at.0, cy + p.at.1), end(p)]),
            }
        }
        for two in group.windows(2) {
            d.wire(&[end(&chip.pins[two[0]]), end(&chip.pins[two[1]])]);
        }
        match pin.net {
            Net::Open => {}
            Net::Ground => d.ground(end(pin)),
            Net::Enable if !bits.iter().any(|b| b.between.1 == Net::Enable) => d.label("VIN", end(pin), out),
            Net::Feedback if is_fixed => d.label("VOUT", end(pin), out),
            net => d.label(name(net), end(pin), out),
        }
    }

    // The output.
    let mut x = cx + wide + 18;
    if let Some(coil) = on(Net::Switch, Net::Out).next() {
        d.label("SW", (x, RAIL), (-1, 0));
        let start = x;
        x += 2;
        for diode in on(Net::Switch, Net::Ground) {
            diode.hang(&mut d, (x, RAIL));
            x += 4;
        }
        d.wire(&[(start, RAIL), (x + 2, RAIL)]);
        coil.draw(&mut d, (x + 5, RAIL), 1);
        x += 8;
    } else {
        d.label("VOUT", (x, RAIL), (-1, 0));
    }
    let start = x;
    x += 8;
    if let (Some(upper), Some(lower)) = (on(Net::Out, Net::Feedback).next(), on(Net::Feedback, Net::Ground).next()) {
        upper.draw(&mut d, (x, RAIL + 3), 0);
        d.wire(&[(x, RAIL + 6), (x, RAIL + 10)]);
        d.wire(&[(x, RAIL + 9), (x - 2, RAIL + 9)]);
        d.label("FB", (x - 2, RAIL + 9), (-1, 0));
        lower.hang(&mut d, (x, RAIL + 10));
        if let Some(forward) = on(Net::Out, Net::Feedback).nth(1) {
            forward.draw(&mut d, (x + GAP, RAIL + 3), 0);
            d.wire(&[(x + GAP, RAIL + 6), (x + GAP, RAIL + 9), (x, RAIL + 9)]);
            x += GAP;
        }
        x += GAP;
    }
    for c in on(Net::Out, Net::Ground) {
        c.hang(&mut d, (x, RAIL));
        x += GAP;
    }
    d.wire(&[(start, RAIL), (x, RAIL)]);
    // A pin that says it is an output does not go together with the sign for a source. So it has to be one itself.
    let legs = Legs::new();
    let is = |net: Net, kind| chip.pins.iter().any(|p| p.net == net && legs.has(chip.symbol, p.numbers, kind));
    if !is(Net::Out, PinKind::PowerOut) && !is(Net::Out, PinKind::Output) {
        d.flag((x - 4, RAIL));
    }
    let plain = chip.pins.iter().filter(|p| p.net == Net::Out && legs.has(chip.symbol, p.numbers, PinKind::Output));
    d.brings.extend(plain.map(|p| (chip.symbol, p.numbers)));
    d.ports.push(("VOUT".into(), Shape::Output, (x, RAIL), true));

    // What only the chip needs.
    let (mut x, mut below) = (22, BELOW + 16);
    // The chip makes this one by itself, but its symbol calls the pin an input.
    let mut waits = is(Net::Own, PinKind::PowerIn) && !is(Net::Own, PinKind::PowerOut);
    for b in bits {
        let (a, z) = b.between;
        match (a, z) {
            (Net::In | Net::Out | Net::Feedback, Net::Ground) | (Net::Switch, Net::Ground | Net::Out) | (Net::Out, Net::Feedback) => {}
            // The two that set the loop stand on each other.
            (Net::Compare, Net::Middle) => {
                d.wire(&[(x, BELOW), (x, BELOW - 2)]);
                d.label(name(a), (x, BELOW - 2), (0, -1));
                b.draw(&mut d, (x, BELOW + 3), 0);
                for c in on(Net::Middle, Net::Ground) {
                    c.hang(&mut d, (x, BELOW + 6));
                }
                below = BELOW + 22;
                x += GAP;
            }
            (Net::Middle, _) => {}
            (_, Net::Ground) => {
                d.wire(&[(x, BELOW), (x, BELOW - 2)]);
                d.label(name(a), (x, BELOW - 2), (0, -1));
                b.hang(&mut d, (x, BELOW));
                if a == Net::Own && std::mem::take(&mut waits) {
                    d.wire(&[(x, BELOW), (x + 4, BELOW)]);
                    d.flag((x + 4, BELOW));
                }
                x += GAP;
            }
            _ => {
                x += 4;
                d.wire(&[(x, BELOW), (x + 2, BELOW)]);
                b.draw(&mut d, (x + 5, BELOW), 1);
                d.wire(&[(x + 8, BELOW), (x + 10, BELOW)]);
                d.label(name(a), (x, BELOW), (-1, 0));
                d.label(name(z), (x + 10, BELOW), (1, 0));
                x += 12 + GAP;
            }
        }
    }
    (d, (12, if x > 22 { below } else { BELOW }))
}
