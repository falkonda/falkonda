//! The circuits that chance picks from, as lines of text: `circuits.txt` says how they are written.

use crate::Refusal;
use crate::list::plate::{Legs, Plate, To, bit, net};
use crate::ready::Ready;
use ecad_schematic::Shape;
use std::collections::HashMap;
use std::sync::OnceLock;

/// What a port of a circuit has to be joined to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wants {
    /// Needs somebody who says high or low.
    In,
    /// Says high or low.
    Out,
    /// A pin of a processor, which can do either.
    Io,
    /// Needs a voltage to measure or to make larger.
    Volts,
    /// Gives a voltage between ground and its supply.
    Gives,
    /// A line that all chips with this port share under its own name, such as SDA or SCK.
    Bus,
    /// Goes to the outside, never to another circuit.
    Outside,
}

impl Wants {
    fn read(word: &str) -> Option<Wants> {
        Some(match word {
            "in" => Wants::In,
            "out" => Wants::Out,
            "io" => Wants::Io,
            "volts" => Wants::Volts,
            "gives" => Wants::Gives,
            "bus" => Wants::Bus,
            "outside" => Wants::Outside,
            _ => return None,
        })
    }

    fn shape(self) -> Shape {
        match self {
            Wants::In | Wants::Volts => Shape::Input,
            Wants::Out | Wants::Gives => Shape::Output,
            Wants::Io | Wants::Bus => Shape::Bidirectional,
            Wants::Outside => Shape::Passive,
        }
    }
}

/// Where a pin goes, as it is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum End {
    Ground,
    Supply,
    Open,
    Net(&'static str),
}

#[derive(Debug)]
enum Part {
    Chip { symbol: &'static str, value: &'static str, footprint: &'static str, pins: Vec<(String, End)> },
    /// Between two places, drawn from top to bottom.
    Two { kind: &'static str, value: &'static str, top: End, bottom: End },
    /// A net with a source that the symbols don't tell of.
    Flag(&'static str),
}

#[derive(Debug)]
pub struct Circuit {
    pub title: &'static str,
    /// The supplies it can live on, `3V3` or `5V`. None if it takes none.
    pub rails: Vec<&'static str>,
    /// Where the circuit is from.
    pub source: &'static str,
    pub ports: Vec<(&'static str, Wants)>,
    parts: Vec<Part>,
}

/// Small parts come in one size on the whole board.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Size(pub &'static str, [&'static str; 3]);

pub const SIZES: [Size; 4] = [
    Size("0402", ["Resistor_SMD:R_0402_1005Metric", "Capacitor_SMD:C_0402_1005Metric", "LED_SMD:LED_0402_1005Metric"]),
    Size("0603", ["Resistor_SMD:R_0603_1608Metric", "Capacitor_SMD:C_0603_1608Metric", "LED_SMD:LED_0603_1608Metric"]),
    Size("0805", ["Resistor_SMD:R_0805_2012Metric", "Capacitor_SMD:C_0805_2012Metric", "LED_SMD:LED_0805_2012Metric"]),
    Size("with legs", [
        "Resistor_THT:R_Axial_DIN0207_L6.3mm_D2.5mm_P7.62mm_Horizontal", "Capacitor_THT:C_Disc_D5.0mm_W2.5mm_P5.00mm", "LED_THT:LED_D3.0mm",
    ]),
];

/// Two-legged parts by the word that begins their line.
fn two(kind: &str, value: &str, size: Size) -> Option<(&'static str, &'static str, &'static str)> {
    // Large capacitors don't come in the smallest size.
    let micro = value.split("uF").next().and_then(|v| v.parse::<f64>().ok()).filter(|_| value.contains("uF")).unwrap_or(0.0);
    let is_small = size.0 == "0402" && micro > 1.0;
    Some(match kind {
        "R" => ("Device:R", size.1[0], "Resistor"),
        "C" if is_small || size.0 == "0603" && micro > 4.0 => ("Device:C", "Capacitor_SMD:C_0805_2012Metric", "Capacitor"),
        "C" => ("Device:C", size.1[1], "Capacitor"),
        "E" => ("Device:C_Polarized", "Capacitor_SMD:CP_Elec_6.3x7.7", "Capacitor"),
        "LED" => ("Device:LED", size.1[2], "Lamp"),
        "D" => ("Diode:1N4148W", "Diode_SMD:D_SOD-123", "Diode"),
        "SS" => ("Diode:SS34", "Diode_SMD:D_SMA", "Diode"),
        "SHUNT" => ("Device:R", "Resistor_SMD:R_2512_6332Metric", "Shunt"),
        "FUSE" => ("Device:Fuse", "Fuse:Fuse_1206_3216Metric", "Fuse"),
        "KEY" => ("Switch:SW_Push", "Button_Switch_SMD:SW_SPST_TL3342", "Button"),
        _ => return None,
    })
}

const TEXT: &str = include_str!("circuits.txt");

/// All circuits. A mistake in the text is one of ours, and a test finds it.
pub fn circuits() -> Result<&'static [Circuit], Refusal> {
    static ALL: OnceLock<Result<Vec<Circuit>, String>> = OnceLock::new();
    match ALL.get_or_init(|| read(TEXT)) {
        Ok(all) => Ok(all),
        Err(e) => Err(Refusal::Read("circuits.txt".into(), e.clone())),
    }
}

fn read(text: &'static str) -> Result<Vec<Circuit>, String> {
    let mut all: Vec<Circuit> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        let wrong = |what: &str| format!("line {}: {what}", i + 1);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(head) = line.strip_prefix("= ") {
            let mut words = head.split(" | ").map(str::trim);
            let mut next = || words.next().ok_or_else(|| wrong("a circuit needs a title, its supplies and a source"));
            let (title, rails, source) = (next()?, next()?, next()?);
            all.push(Circuit { title, rails: rails.split(' ').filter(|r| *r != "-").collect(), source, ports: Vec::new(), parts: Vec::new() });
            continue;
        }
        let circuit = all.last_mut().ok_or_else(|| wrong("no circuit has begun"))?;
        let mut end = |word: &'static str| -> Result<End, String> {
            Ok(match word {
                "GND" => End::Ground,
                "V" => End::Supply,
                "-" => End::Open,
                _ => match word.strip_prefix('*') {
                    None => End::Net(word),
                    Some(port) => {
                        let (name, wants) = port.split_once(':').ok_or_else(|| wrong("a port needs its kind"))?;
                        let wants = Wants::read(wants).ok_or_else(|| wrong("nobody knows this kind of port"))?;
                        circuit.ports.push((name, wants));
                        End::Net(name)
                    }
                },
            })
        };
        let part = if let Some(name) = line.strip_prefix("FLAG ") {
            Part::Flag(name)
        } else if let Some(chip) = line.strip_prefix("chip ") {
            let words: Vec<&'static str> = chip.split(" | ").map(str::trim).collect();
            let [symbol, value, footprint, joins] = words[..] else {
                return Err(wrong("a chip needs a symbol, a value, a footprint and its pins"));
            };
            let mut pins = Vec::new();
            for join in joins.split_whitespace() {
                let (numbers, to) = join.rsplit_once('=').ok_or_else(|| wrong("a pin needs a ="))?;
                pins.push((numbers.replace(',', " "), end(to)?));
            }
            Part::Chip { symbol, value, footprint, pins }
        } else {
            let (kind, rest) = line.split_once(' ').ok_or_else(|| wrong("a part needs a value"))?;
            let (value, ends) = rest.rsplit_once(' ').ok_or_else(|| wrong("a part needs its ends"))?;
            let (top, bottom) = ends.split_once('>').ok_or_else(|| wrong("a part has two ends, with > between them"))?;
            two(kind, value, SIZES[0]).ok_or_else(|| wrong("nobody knows this kind of part"))?;
            Part::Two { kind, value, top: end(top)?, bottom: end(bottom)? }
        };
        circuit.parts.push(part);
    }
    Ok(all)
}

impl Circuit {
    fn uses(&self, name: &str) -> usize {
        let is_it = |e: &End| matches!(e, End::Net(n) if *n == name);
        self.parts
            .iter()
            .map(|p| match p {
                Part::Chip { pins, .. } => pins.iter().filter(|(_, e)| is_it(e)).count(),
                Part::Two { top, bottom, .. } => [top, bottom].into_iter().filter(|e| is_it(e)).count(),
                Part::Flag(_) => 0,
            })
            .sum()
    }

    pub fn count(&self) -> usize {
        self.parts.len()
    }

    /// The circuit on a page of its own, fed from `rail`.
    pub fn draw(&self, rail: To, size: Size, legs: &Legs) -> Result<Ready, Refusal> {
        let mut p = Plate::new(legs);
        // A port stands on the page once, everything else there goes by its name.
        let mut shown: HashMap<&str, ()> = HashMap::new();
        let mut to = |end: End| match end {
            End::Ground => To::Ground,
            End::Supply => rail.clone(),
            End::Open => To::Open,
            End::Net(name) => match self.ports.iter().find(|p| p.0 == name) {
                Some((_, wants)) if shown.insert(name, ()).is_none() => {
                    let name = name.to_owned();
                    if self.uses(&name) > 1 { To::Both(name, wants.shape()) } else { To::Port(name, wants.shape()) }
                }
                _ => net(name),
            },
        };
        let mut was_chip = false;
        for part in &self.parts {
            match part {
                Part::Chip { symbol, value, footprint, pins } => {
                    let joins: Vec<(&str, To)> = pins.iter().map(|(n, e)| (n.as_str(), to(*e))).collect();
                    p.chip(&bit(symbol, value, footprint, "Chip", self.source), &joins)?;
                    was_chip = true;
                }
                Part::Flag(name) => {
                    if std::mem::take(&mut was_chip) {
                        p.next_row();
                    }
                    p.flag(net(name));
                }
                Part::Two { kind, value, top, bottom } => {
                    if std::mem::take(&mut was_chip) {
                        p.next_row();
                    }
                    let (symbol, footprint, role) = two(kind, value, size).ok_or(Refusal::No("nobody knows this kind of part"))?;
                    let part = bit(symbol, value, footprint, role, self.source);
                    let (top, bottom) = (to(*top), to(*bottom));
                    p.hang(top, vec![(part, bottom)])?;
                }
            }
        }
        let below = p.below();
        Ok(Ready::new(self.title.into(), self.source.into(), Vec::new(), p.d, below))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_circuit_can_be_drawn_in_every_size() {
        let all = circuits().unwrap();
        assert!(all.len() > 30);
        let legs = Legs::new();
        for c in all {
            assert!(c.count() > 0);
            for size in SIZES {
                c.draw(To::Supply("power:+3V3"), size, &legs).unwrap_or_else(|e| panic!("{}: {e}", c.title));
            }
        }
    }
}
