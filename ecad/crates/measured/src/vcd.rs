//! Value change dumps (IEEE 1364), as logic analysers and simulators of logic write them.

use ecad_say::{Said, say};
use crate::curve::{Channel, Curve, Measured, Times, Unit};
use std::collections::HashMap;

/// Signals and bits of them that are kept.
const MOST: usize = 2048;

pub fn is_one(text: &str) -> bool {
    let head = text.trim_start();
    ["$date", "$version", "$timescale", "$comment", "$scope", "$var"].iter().any(|w| head.starts_with(w))
}

struct Signal {
    name: String,
    is_real: bool,
    times: Vec<f64>,
    values: Vec<f32>,
}

impl Signal {
    fn put(&mut self, t: f64, v: f32) {
        if self.values.last() == Some(&v) {
            return;
        }
        if self.times.last() == Some(&t) {
            self.times.pop();
            self.values.pop();
        }
        self.times.push(t);
        self.values.push(v);
    }
}

/// `10us` or `1 ns` in seconds.
fn scale(text: &str) -> Option<f64> {
    let text: String = text.split_whitespace().collect();
    let end = text.find(|c: char| !c.is_ascii_digit())?;
    let unit = match &text[end..] {
        "s" => 1.0,
        "ms" => 1e-3,
        "us" => 1e-6,
        "ns" => 1e-9,
        "ps" => 1e-12,
        "fs" => 1e-15,
        _ => return None,
    };
    Some(text[..end].parse::<f64>().ok()? * unit).filter(|s| *s > 0.0)
}

pub fn read(text: &str) -> Result<Measured, Said> {
    let mut words = text.split_whitespace();
    let mut out = Measured { from: say!("a value change dump"), ..Measured::default() };
    let (mut second, mut scopes) = (1e-9, Vec::new());
    let mut signals: Vec<Signal> = Vec::new();
    // The signals of each short name, from the highest bit on.
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut left = 0;
    while let Some(word) = words.next() {
        if !word.starts_with('$') {
            return Err(say!("`{}` stands where the signals should be named.", word.chars().take(20).collect::<String>()));
        }
        if word == "$enddefinitions" {
            words.by_ref().take_while(|w| *w != "$end").for_each(drop);
            break;
        }
        let own: Vec<&str> = words.by_ref().take_while(|w| *w != "$end").collect();
        match word {
            "$timescale" => second = scale(&own.concat()).ok_or_else(|| say!("The time scale of this file can't be read."))?,
            "$version" if own.iter().any(|w| w.contains("sigrok")) => out.from = Said::same("sigrok"),
            "$scope" => scopes.push(own.get(1).copied().unwrap_or("")),
            "$upscope" => drop(scopes.pop()),
            "$var" => {
                let [kind, wide, short, name, more @ ..] = &own[..] else { return Err(say!("A signal of this file has no name.")) };
                let wide: usize = wide.parse().map_err(|_| say!("The signal {name} of this file has no width."))?;
                let is_real = matches!(*kind, "real" | "realtime");
                let count = if is_real { 1 } else { wide };
                if signals.len() + count > MOST {
                    left += 1;
                    continue;
                }
                // `[7:0]` says how the bits are counted.
                let range = more.concat();
                let ends = range.trim_matches(['[', ']']).split_once(':').and_then(|(a, b)| Some((a.trim().parse::<i64>().ok()?, b.trim().parse::<i64>().ok()?)));
                let (high, low) = ends.unwrap_or((count as i64 - 1, 0));
                let begin = signals.len();
                for i in 0..count as i64 {
                    let bit = if high >= low { high - i } else { high + i };
                    let name = if count == 1 { (*name).to_owned() } else { format!("{name}[{bit}]") };
                    signals.push(Signal { name, is_real, times: Vec::new(), values: Vec::new() });
                }
                // Several names may share the same wire. The first one is enough.
                match places.contains_key(short) {
                    true => signals.truncate(begin),
                    false => drop(places.insert(short, (begin..signals.len()).collect())),
                }
            }
            _ => {}
        }
    }
    if signals.is_empty() {
        return Err(say!("No signal is named in this file."));
    }
    let (mut now, mut unknown) = (0.0, 0);
    while let Some(word) = words.next() {
        let first = word.as_bytes()[0];
        match first {
            b'#' => {
                let to = word[1..].parse::<f64>().map_err(|_| say!("`{word}` is no time."))? * second;
                if to < now {
                    return Err(say!("The times in this file don't go forward."));
                }
                now = to;
            }
            b'$' => {
                if word == "$comment" {
                    words.by_ref().take_while(|w| *w != "$end").for_each(drop);
                }
            }
            b'b' | b'B' | b'r' | b'R' => {
                let Some(own) = words.next().and_then(|short| places.get(short)) else {
                    unknown += 1;
                    continue;
                };
                if matches!(first, b'r' | b'R') {
                    let v: f64 = word[1..].parse().map_err(|_| say!("`{word}` is no number."))?;
                    own.iter().for_each(|i| signals[*i].put(now, v as f32));
                } else {
                    // Bits that aren't written are as the first one, or nothing if that is a one.
                    let bits = &word.as_bytes()[1..];
                    let lacks = own.len().saturating_sub(bits.len());
                    let fill = bits.first().copied().filter(|b| *b != b'1').unwrap_or(b'0');
                    for (k, i) in own.iter().enumerate() {
                        let bit = if k < lacks { fill } else { bits[k - lacks + bits.len().saturating_sub(own.len())] };
                        put(&mut signals[*i], now, bit);
                    }
                }
            }
            b'0' | b'1' | b'x' | b'X' | b'z' | b'Z' => match word.get(1..).and_then(|short| places.get(short)) {
                Some(own) => own.iter().for_each(|i| put(&mut signals[*i], now, first)),
                None => unknown += 1,
            },
            _ => return Err(say!("`{}` is no change of a value.", word.chars().take(20).collect::<String>())),
        }
    }
    if unknown > 0 {
        out.remarks.push(say!("{unknown} changes belong to signals that have no name."));
    }
    if left > 0 {
        out.remarks.push(say!("{left} more signals are left out."));
    }
    let begin = signals.iter().filter_map(|s| s.times.first()).copied().fold(f64::INFINITY, f64::min);
    for mut s in signals.into_iter().filter(|s| !s.times.is_empty()) {
        // Each lasts until the end of the file.
        if s.times[0] > begin {
            s.times.insert(0, begin);
            s.values.insert(0, s.values[0]);
        }
        if s.times.last() < Some(&now) {
            s.times.push(now);
            s.values.push(s.values[s.values.len() - 1]);
        }
        let unit = if s.is_real { Unit::Volts } else { Unit::Logic };
        out.channels.push(Channel { name: s.name, unit, curve: Curve { times: Times::At(s.times), values: s.values, holds: true } });
    }
    match out.channels.is_empty() {
        true => Err(say!("No signal in this file has a value.")),
        false => Ok(out),
    }
}

/// What is unknown or drives nothing stays as it was.
fn put(signal: &mut Signal, now: f64, bit: u8) {
    let v = match bit {
        b'1' => 1.0,
        b'0' => 0.0,
        _ => signal.values.last().copied().unwrap_or(0.0),
    };
    signal.put(now, v);
}
