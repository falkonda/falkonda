//! What an oscilloscope or a logic analyser really measured: what is in the file, and beside the simulation.

use ecad_measured::beside::{Compared, lines};
use ecad_measured::line_up::Simulated;
use ecad_measured::why::{three, with_unit};
use ecad_measured::{Measured, Settings, Unit, bus, open, shape::Shape};
use std::path::Path;
use std::process::ExitCode;

/// Messages of a bus that are shown.
const FEW: usize = 40;
const WIDE: usize = 150;

/// What the command line says about a measurement.
#[derive(Default, Clone)]
pub struct Asked<'a> {
    pub file: Option<&'a str>,
    /// Channels with their nets.
    pub told: Vec<(String, String)>,
    step: Option<f64>,
    all: bool,
}

impl<'a> Asked<'a> {
    /// Takes an option that belongs to it.
    pub fn read(&mut self, options: &mut &[&'a str]) -> Result<bool, String> {
        *options = match *options {
            ["--measured", file, rest @ ..] => {
                self.file = Some(file);
                rest
            }
            ["--as", pair, rest @ ..] => {
                let (channel, net) = pair.split_once('=').filter(|p| !p.0.is_empty() && !p.1.is_empty())
                    .ok_or_else(|| format!("`{pair}` should say which net a channel was at, such as CH1=SDA"))?;
                self.told.push((channel.to_owned(), net.to_owned()));
                rest
            }
            ["--sampled", time, rest @ ..] => {
                let bare = time.strip_suffix('s').unwrap_or(time);
                let step = ecad_roles::value::number(bare).filter(|s| *s > 0.0);
                self.step = Some(step.ok_or_else(|| format!("`{time}` should be the time from one value to the next, such as 1us"))?);
                rest
            }
            _ => return Ok(false),
        };
        Ok(true)
    }

    pub fn open(&self) -> Result<Option<Measured>, String> {
        let read = |file| open(Path::new(file), &Settings { step: self.step });
        Ok(self.file.map(read).transpose()?)
    }
}

/// `ecad measured FILE`
pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let mut asked = Asked { file: Some(file), ..Asked::default() };
    let mut options = options;
    while let [first, rest @ ..] = options {
        if *first == "--all" {
            asked.all = true;
            options = rest;
        } else if !asked.read(&mut options)? {
            return Err(format!("unknown or incomplete option {first}").into());
        }
    }
    let Some(measured) = asked.open()? else { return Ok(ExitCode::FAILURE) };
    head(&measured);
    println!();
    let mut rows = Vec::new();
    for c in &measured.channels {
        let (from, to) = c.curve.span();
        let shape = Shape::of(&c.curve, from, to);
        let level = |v: f64| match c.unit {
            Unit::Volts => with_unit(v, "V"),
            Unit::Amperes => with_unit(v, "A"),
            _ => three(v),
        };
        let mut row = vec![c.name.clone()];
        row.push(if shape.least == shape.most { level(shape.mean) } else { format!("{} to {}", level(shape.least), level(shape.most)) });
        row.push(shape.beat.map_or(String::new(), |(hertz, high)| format!("{}, high for {} %", with_unit(hertz, "Hz"), three(100.0 * high))));
        row.push(shape.rise.filter(|_| c.unit != Unit::Logic).map_or(String::new(), |r| format!("rises in {}", with_unit(r, "s"))));
        rows.push(row);
    }
    crate::bench::table(&rows);
    let own = lines(&measured);
    for bus in bus::find(&own) {
        println!();
        said(&measured, &bus, asked.all);
    }
    println!("\nTo see it beside the simulation: ecad live BOARD --measured FILE, or ecad simulate SCHEMATIC --measured FILE");
    Ok(ExitCode::SUCCESS)
}

fn head(measured: &Measured) {
    let (from, to) = measured.span();
    let most = measured.channels.iter().map(|c| c.curve.len()).max().unwrap_or(0);
    let from_whom = if measured.from == "a table" { "A table".to_owned() } else { format!("A file of {}", measured.from.english()) };
    println!("{from_whom} with {} channel{}, {} long, {most} values each at most", measured.channels.len(), if measured.channels.len() == 1 { "" } else { "s" }, with_unit(to - from, "s"));
    measured.remarks.iter().for_each(|r| println!("  {}", r.english()));
}

fn said(measured: &Measured, bus: &bus::Bus, is_all: bool) {
    let roles = bus.roles();
    let at: Vec<String> = bus.lines.iter().enumerate().map(|(i, l)| match roles.get(i) {
        Some(role) if *role != measured.channels[*l].name => format!("{role} on {}", measured.channels[*l].name),
        _ => measured.channels[*l].name.clone(),
    }).collect();
    println!("{} at {}, {}", bus.name(), at.join(", "), bus.says.english());
    let told = bus.told();
    let shown = if is_all { told.len() } else { FEW };
    let rows: Vec<Vec<String>> = told.iter().take(shown).map(|(t, text)| {
        let is_long = !is_all && text.chars().count() > WIDE;
        let short: String = if is_long { text.chars().take(WIDE).chain("...".chars()).collect() } else { text.clone() };
        vec![with_unit(*t, "s"), short]
    }).collect();
    crate::bench::table(&rows);
    if told.len() > shown {
        println!("  and {} more, seen with ecad measured FILE --all", told.len() - shown);
    }
}

/// Prints a comparison. `causes` are values of parts with which the simulation fits better.
pub fn compared(measured: &Measured, signals: &[Simulated], compared: &Compared, causes: &[ecad_simulate::cause::Cause]) {
    println!("\nMeasured");
    head(measured);
    println!("  {}", compared.place().english());
    for row in &compared.rows {
        let channel = &measured.channels[row.channel];
        let alike = row.alike.map_or(String::new(), |a| format!(", {} % alike", three(100.0 * a)));
        println!("\n{} lies at {}{alike}", channel.name, signals[row.signal].name);
        let mut rows = vec![vec![String::new(), "measured".into(), "simulated".into()]];
        rows.extend(compared.numbers(row, channel.unit).into_iter().map(|(what, a, b, is_same)| {
            vec![what.to_owned(), a, b, if is_same { String::new() } else { "differs".to_owned() }]
        }));
        crate::bench::table(&rows);
        if let Some((mean, most, at)) = row.apart {
            println!("  They are {} apart on average, and {} at most, at {}", with_unit(mean, "V"), with_unit(most.abs(), "V"), with_unit(at, "s"));
        }
        for (i, reason) in row.reasons.iter().enumerate() {
            println!("  {} {}", if i == 0 { "Likely reason:" } else { "or also:" }, reason.text.english());
        }
    }
    if !causes.is_empty() {
        println!("\nWith one of these changes the simulation comes nearest to what was measured");
        for c in causes {
            println!("  {}: {} % of the difference is left", c.text.english(), three(100.0 * c.leaves));
        }
    }
    for c in &compared.fit.left {
        println!("\n{} fits no signal of the simulation. Say where it was with --as {}=NET", measured.channels[*c].name, measured.channels[*c].name);
    }
    for s in &compared.buses {
        println!();
        said(measured, &s.bus, false);
        println!("  {}", s.beside.english());
    }
}
