//! How a measurement is told: what it is, where the number is made, and how far it is off.

use super::converter::Converter;
use super::sensor::{Sensor, Unit};
use super::{Cause, Ends, Exact, When, Why};
use crate::{Bench, State};
use ecad_roles::{Kind, PadRef};
use std::fmt::Write;

impl Bench<'_> {
    /// `U1 PA0` or `J2 pin 3`.
    fn place(&self, r: PadRef) -> String {
        let view = self.view();
        let part = &view.part(r.part).reference;
        let number = &self.roles.parts[r.part as usize].pads[r.pad as usize].number;
        if view.part_kind(r.part) != Kind::Chip {
            return format!("{part} pin {number}");
        }
        let pin = view.pin(r);
        let words = || pin.split(['/', ' ', '(', ')']).filter(|w| !w.is_empty());
        // Of the many names that processors have for a pin, the one of its port.
        let is_port = |w: &&str| {
            let end = w.trim_end_matches(|c: char| c.is_ascii_digit());
            end.len() < w.len() && (matches!(end, "GPIO" | "IO" | "GP") || end.len() == 2 && end.starts_with('P'))
        };
        match words().find(is_port).or_else(|| words().next()) {
            Some(name) if name != number => format!("{part} {name}"),
            _ => format!("{part} pin {number}"),
        }
    }

    /// Where the number is made: `U1 PA0` or `U4 IN+ and IN-`.
    pub fn reads(&self, ends: &Ends) -> String {
        let plus = self.place(ends.plus);
        match ends.minus {
            Some(minus) => {
                let other = self.place(minus);
                let same = other.split_once(' ').filter(|o| plus.starts_with(&format!("{} ", o.0))).map(|o| o.1.to_owned());
                format!("{plus} and {}", same.unwrap_or(other))
            }
            None => plus,
        }
    }

    pub fn name_of(&self, part: u32) -> &str {
        &self.roles.parts[part as usize].reference
    }

    /// The net at the place where the number is made.
    pub fn read_net(&self, ends: &Ends) -> String {
        let view = self.view();
        view.net_name(view.net(ends.plus)).to_owned()
    }

    /// What is measured: `temperature at TH1`.
    pub fn what(&self, own: &Exact) -> String {
        let view = self.view();
        if let Some(net) = own.supply {
            return format!("voltage of {}", view.net_name(net));
        }
        let kind = match own.unit {
            Unit::Volts => "voltage",
            Unit::Amps => "current",
            Unit::Ohms => "resistance",
            Unit::Celsius => "temperature",
            Unit::Kilogram => "weight",
            Unit::Newton => "force",
            Unit::PerVolt => "bridge",
            Unit::Own(_) => "what is felt",
        };
        match (own.pads.first(), own.from) {
            (Some(pad), _) => format!("{kind} at {}, {}", self.place(*pad), view.net_name(view.net(*pad))),
            (None, Some(part)) => {
                let by = if own.unit == Unit::Amps && matches!(own.sensor, Some(Sensor::Amps)) { "through" } else { "by" };
                format!("{kind} {by} {}", view.part(part).reference)
            }
            _ => kind.to_owned(),
        }
    }

    /// Where a measurement ends that a person names: a converter's pin as `U1.PA0` or `U1.14`, any pin where a voltage
    /// is looked at, two of them as `U1.1-U1.7`, or the name of a net.
    pub fn ends(&self, text: &str) -> Result<Vec<Ends>, String> {
        let view = self.view();
        let parts = 0..self.roles.parts.len() as u32;
        let channels: Vec<Ends> = parts.clone().filter_map(|p| Converter::of(&view, p)).flat_map(|c| {
            c.channels.iter().map(|ch| Ends { plus: ch.0, minus: ch.1, from: None }).collect::<Vec<_>>()
        }).collect();
        let called = |r: PadRef, name: &str| {
            let number = &self.roles.parts[r.part as usize].pads[r.pad as usize].number;
            number.eq_ignore_ascii_case(name) || view.pin(r).split(['/', ' ', '(', ')']).any(|w| w.eq_ignore_ascii_case(name))
        };
        let pad = |text: &str| -> Option<PadRef> {
            let (part, pin) = text.split_once(['.', ' '])?;
            let p = parts.clone().find(|p| view.part(*p).reference.eq_ignore_ascii_case(part))?;
            view.pads(p).find(|r| called(*r, pin))
        };
        let text = text.trim();
        if let Some(r) = pad(text) {
            let own: Vec<Ends> = channels.iter().copied().filter(|c| c.plus == r || c.minus == Some(r)).collect();
            return Ok(if own.is_empty() { vec![Ends { plus: r, minus: None, from: None }] } else { own });
        }
        if let Some((plus, minus)) = text.split_once('-').and_then(|(a, b)| Some((pad(a)?, pad(b)?))) {
            return Ok(vec![Ends { plus, minus: Some(minus), from: None }]);
        }
        if let Some(part) = parts.clone().find(|p| view.part(*p).reference.eq_ignore_ascii_case(text)) {
            let own: Vec<Ends> = channels.into_iter().filter(|c| c.plus.part == part).collect();
            return if own.is_empty() { Err(format!("{text} makes no number of a voltage. Name a pin of it, as {text}.1")) } else { Ok(own) };
        }
        let is_net = |c: &Ends| {
            let name = view.net_name(view.net(c.plus));
            name.eq_ignore_ascii_case(text) || name.rsplit('/').next().is_some_and(|n| n.eq_ignore_ascii_case(text))
        };
        let own: Vec<Ends> = channels.into_iter().filter(is_net).collect();
        if own.is_empty() { Err(format!("there is no converter at {text}. Name a pin as U1.PA0, or a net that leads to one")) } else { Ok(own) }
    }

    /// The same, and where a pin may be measured alone or against its neighbour only what fits to the circuit.
    pub fn named(&self, state: &State, text: &str) -> Result<Vec<Ends>, String> {
        let all = self.ends(text)?;
        if all.len() < 2 {
            return Ok(all);
        }
        let seen = self.measured(state);
        let own: Vec<Ends> = all.iter().copied().filter(|e| seen.contains(e)).collect();
        Ok(if own.is_empty() { all } else { own })
    }

    /// Who is to blame, in a few words: `reference U3`.
    pub fn blames(&self, cause: &Cause) -> String {
        match cause.part {
            Some(part) => {
                let name = &self.view().part(part).reference;
                match cause.why {
                    Why::Offset => format!("offset of {name}"),
                    Why::Bias => format!("bias current of {name}"),
                    Why::Gain => format!("gain of {name}"),
                    Why::Converter => format!("converter of {name}"),
                    Why::ConverterOffset => format!("zero of {name}"),
                    Why::ConverterGain => format!("gain of {name}"),
                    Why::Bend => format!("bent line of {name}"),
                    Why::Steps => format!("steps of {name}"),
                    Why::Load => format!("load by {name}"),
                    Why::Leak => format!("leak of {name}"),
                    Why::Settle => format!("hurry of {name}"),
                    _ => format!("{} {name}", cause.why.says()),
                }
            }
            None => cause.told.split(", ±").next().map_or_else(|| cause.why.says().to_owned(), |net| format!("supply {net}")),
        }
    }

    /// `±0.4 °C, half of it from the reference U3`.
    pub fn sums_up(&self, own: &Exact, when: When) -> String {
        let mut out = format!("±{}", own.unit.text(own.likely(when)));
        if let Some(first) = own.first(when).first() {
            let much = match own.share(first, when) {
                s if s > 0.85 => "nearly all of it",
                s if s > 0.6 => "most of it",
                s if s > 0.4 => "half of it",
                s if s > 0.28 => "a third of it",
                _ => "the most",
            };
            _ = write!(out, ", {much} from the {}", self.blames(first));
        }
        out
    }

    /// The line that a program needs, if it is one: `°C = 0.0322 × number - 12.4`.
    pub fn formula(&self, own: &Exact) -> Option<String> {
        let (slope, start) = own.line()?;
        let five = |v: f64| {
            let places = (4 - v.abs().max(1e-30).log10().floor() as i32).clamp(0, 16) as usize;
            format!("{:.*}", places, v.abs())
        };
        let is_small = start.abs() < own.step.unwrap_or(0.0) * 0.1;
        let rest = if is_small { String::new() } else { format!(" {} {}", if start < 0.0 { "-" } else { "+" }, five(start)) };
        Some(format!("{} = {}{} × number{rest}", own.unit.says(), if slope < 0.0 { "-" } else { "" }, five(slope)))
    }
}

impl Exact {
    /// All causes as a table for other programs.
    pub fn csv(&self, bench: &Bench) -> String {
        let unit = self.unit.says();
        let mut out = format!("cause,figure,new ({unit}),warmth ({unit}),age ({unit}),new and set right ({unit}),share\n");
        let clean = |t: &str| t.replace('"', "'");
        for c in &self.causes {
            _ = writeln!(out, "\"{}\",\"{}\",{:e},{:e},{:e},{:e},{:.3}", clean(&bench.blames(c)), clean(&c.told), c.new, c.warm, c.aged, c.set, self.share(c, When::Always));
        }
        out += &format!("\nnoise,figure,rms ({unit})\n");
        for h in &self.hiss {
            let part = h.part.map_or("", |p| &bench.view().part(p).reference);
            _ = writeln!(out, "\"{} {part}\",\"{}\",{:e}", h.why.says(), clean(&h.told), h.rms);
        }
        out
    }
}
