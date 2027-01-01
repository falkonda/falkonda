//! How a program talks to usual parts for the first time: `parts.txt`, written from their data sheets.

use crate::formula::Formula;
use std::sync::LazyLock;

/// One thing after the other.
#[derive(Clone, PartialEq, Debug)]
pub enum Step {
    /// Sends bytes. With SPI a register has to be told that it is written.
    Send(Vec<u8>),
    /// Milliseconds.
    Wait(u32),
    /// Reads so many bytes from a register on.
    Get { register: u8, count: usize, name: String },
    /// Reads so many bytes without saying from where.
    Take { count: usize, name: String },
    /// Sends bytes over SPI, and keeps those that come back meanwhile.
    Swap { bytes: Vec<u8>, name: String },
    Let(String, Formula),
    /// A value for the person, with its unit and how many digits it has behind the point.
    Show { name: String, unit: String, digits: usize, value: Formula },
}

/// How pictures get to a display.
#[derive(Clone, PartialEq, Debug)]
pub enum Display {
    /// Dots that are on or off, eight of them in a byte, from this column on.
    Mono { from: usize, start: Vec<u8> },
    /// Each command with its data and how many milliseconds to wait. The bytes of each dot are 2 or 3.
    Colour { size: [usize; 2], dot: usize, start: Vec<(u8, Vec<u8>, u32)> },
}

#[derive(Clone, PartialEq, Debug)]
pub struct Part {
    pub names: Vec<String>,
    /// What it is, for people.
    pub about: String,
    pub steps: Vec<Step>,
    pub display: Option<Display>,
    /// What is added to the number of a register that is read over SPI, if it can do that.
    pub over_spi: Option<u8>,
    /// How SPI has to run: 0 or 3.
    pub mode: u8,
}

static PARTS: LazyLock<Vec<Part>> = LazyLock::new(|| read(include_str!("parts.txt")).expect("the table of parts can be read"));

/// All parts of the table.
#[cfg(test)]
pub fn all() -> &'static [Part] {
    &PARTS
}

/// The part that a value or a type stands for, in capitals. The longest name counts, as in the simulation.
pub fn find(names: &str) -> Option<&'static Part> {
    let is_edge = |c: char| c.is_whitespace() || matches!(c, '_' | '/' | '(' | ')' | ',');
    names.split(is_edge).find_map(|word| {
        let long = |p: &Part| p.names.iter().filter(|n| word.starts_with(n.as_str())).map(String::len).max();
        PARTS.iter().filter_map(|p| Some((long(p)?, p))).max_by_key(|p| p.0).map(|p| p.1)
    })
}

fn hex(words: &[&str]) -> Result<Vec<u8>, String> {
    words.iter().map(|w| u8::from_str_radix(w, 16).map_err(|_| format!("'{w}' is no byte"))).collect()
}

pub fn read(text: &str) -> Result<Vec<Part>, String> {
    let mut out: Vec<Part> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim_end();
        if line.trim().is_empty() {
            continue;
        }
        one(line, &mut out).map_err(|e| format!("line {}: {e}", n + 1))?;
    }
    Ok(out)
}

fn one(line: &str, out: &mut Vec<Part>) -> Result<(), String> {
    let (left, right) = line.split_once('=').map_or((line, ""), |(a, b)| (a, b.trim()));
    let words: Vec<&str> = left.split_whitespace().collect();
    let number = |k: usize| words.get(k).and_then(|w| w.parse::<usize>().ok()).ok_or("a number is missing");
    if !line.starts_with(' ') {
        let names = words.iter().map(|w| (*w).to_owned()).collect();
        out.push(Part { names, about: right.to_owned(), steps: Vec::new(), display: None, over_spi: None, mode: 0 });
        return Ok(());
    }
    let part = out.last_mut().ok_or("no part yet")?;
    let step = match words[0] {
        "send" => Step::Send(hex(&words[1..])?),
        "wait" => Step::Wait(number(1)? as u32),
        "get" => Step::Get { register: hex(&words[2..3])?[0], count: number(1)?, name: right.to_owned() },
        "take" => Step::Take { count: number(1)?, name: right.to_owned() },
        "swap" => Step::Swap { bytes: hex(&words[1..])?, name: right.to_owned() },
        "let" => Step::Let(words.get(1).ok_or("a name is missing")?.to_string(), Formula::read(right)?),
        "show" => {
            // `show Air pressure, hPa, 1 = p / 100`
            let rest = left.trim().strip_prefix("show").unwrap_or("").trim();
            let [name, unit, digits] = rest.split(',').map(str::trim).collect::<Vec<_>>()[..] else {
                return Err("a value has a name, a unit and digits".to_owned());
            };
            let digits = digits.parse().map_err(|_| "how many digits?")?;
            Step::Show { name: name.to_owned(), unit: unit.to_owned(), digits, value: Formula::read(right)? }
        }
        "spi" => {
            part.over_spi = Some(hex(&words[1..2])?[0]);
            return Ok(());
        }
        "mode" => {
            part.mode = number(1)? as u8;
            return Ok(());
        }
        "mono" => {
            part.display = Some(Display::Mono { from: number(1)?, start: hex(&words[2..])? });
            return Ok(());
        }
        "colour" => {
            part.display = Some(Display::Colour { size: [number(1)?, number(2)?], dot: number(3)?, start: Vec::new() });
            return Ok(());
        }
        "tell" => {
            let Some(Display::Colour { start, .. }) = &mut part.display else { return Err("no colour display".to_owned()) };
            let bytes = hex(&words[1..])?;
            let wait = if right.is_empty() { 0 } else { right.parse().map_err(|_| "how long?")? };
            start.push((*bytes.first().ok_or("no command")?, bytes[1..].to_vec(), wait));
            return Ok(());
        }
        other => return Err(format!("'{other}' is unknown")),
    };
    part.steps.push(step);
    Ok(())
}
