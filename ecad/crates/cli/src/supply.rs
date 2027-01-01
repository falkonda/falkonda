//! `ecad supply SCHEMATIC`: whether its switched supplies stay calm, and the parts that make one calm.

use crate::Outcome;
use crate::around::texts;
use ecad_blocks::ready::{Looked, Own, Told, look, make_calm};
use ecad_roles::value::number;
use ecad_schematic::{Design, Nets};
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "ecad supply SCHEMATIC [CHIP] [--in LOW[-HIGH]] [--current AMPS] [--curve] [--calm] \
                     [--gm 1160u --power-gm 17 --limit 14.5 --frequency 500k --feedback 0.6]";

pub fn run(words: &[&str]) -> Outcome {
    let [top, words @ ..] = words else { return Err(USAGE.into()) };
    let (mut told, mut only, mut curve, mut calm) = (Told::default(), None, false, false);
    let mut sheet: Vec<(&str, f64)> = Vec::new();
    let mut words = words.iter();
    while let Some(&word) = words.next() {
        let mut value = || {
            let text = words.next().ok_or(format!("{word} needs a number"))?;
            Ok::<_, String>((*text, number(text).filter(|v| *v > 0.0).ok_or(format!("'{text}' after {word} is not a number"))?))
        };
        match word {
            "--curve" => curve = true,
            "--calm" => calm = true,
            "--in" => {
                let (text, low) = value()?;
                let high = text.split_once('-').map(|(_, high)| number(high).ok_or(format!("'{high}' is not a number"))).transpose()?;
                told.input = Some((low, high.unwrap_or(low)));
            }
            "--current" => told.amps = Some(value()?.1),
            "--gm" | "--power-gm" | "--limit" | "--frequency" | "--feedback" => {
                let (_, v) = value()?;
                sheet.push((word, v));
            }
            _ if !word.starts_with("--") && only.is_none() => only = Some(word),
            _ => return Err(USAGE.into()),
        }
    }
    if !sheet.is_empty() {
        let get = |name: &str| sheet.iter().find(|s| s.0 == name).map(|s| s.1).ok_or(format!("{name} is missing: all five are in the data sheet"));
        told.own = Some(Own { siemens: get("--gm")?, gain: get("--power-gm")?, stops: get("--limit")?, hertz: get("--frequency")?, reference: get("--feedback")? });
    }
    let mut design = Design::load(Path::new(top)).map_err(|e| format!("{top}: {e}"))?;
    let nets = Nets::new(&design);
    let all: Vec<Looked> = look(&design, &nets, &|_| told).into_iter().filter(|l| only.is_none_or(|o| o == l.reference)).collect();
    if all.is_empty() {
        println!("no switched supply found{}: a chip with a coil at its pin SW, and pins VIN, GND and FB", only.map_or(String::new(), |o| format!(" at {o}")));
        return Ok(ExitCode::SUCCESS);
    }
    let old = texts(&design);
    let mut is_bad = false;
    for s in &all {
        tell(s, curve);
        is_bad |= s.steady.is_calm() == Some(false) && !(calm && s.then.as_ref().is_some_and(|t| t.0.is_calm() == Some(true)));
        if calm && !s.changes.is_empty() {
            make_calm(&mut design, s)?;
            println!("  changed, take it back with `ecad earlier`");
        }
    }
    let new = texts(&design);
    crate::files::keep_pages(&design);
    for (i, (path, _)) in design.pages.iter().enumerate() {
        if design.is_used(i) && old.get(i) != Some(&new[i]) {
            ecad_save::write(path, &new[i])?;
            eprintln!("saved {}", path.display());
        }
    }
    Ok(if is_bad { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

fn tell(s: &Looked, curve: bool) {
    let volts = (s.circuit.output * 1000.0).round() / 1000.0;
    println!("{} ({}) makes {volts} V on {}", s.reference, s.chip, s.net);
    println!("  {}", s.says().english());
    let dips = |c: &ecad_blocks::ready::Curves| match c.jump.volts {
        v if v.is_finite() => format!("dips by {:.0} mV if {:.1} A more are drawn at once", 1e3 * v, c.amps),
        _ => "it never comes to rest after a jump of the load".to_owned(),
    };
    if let Some(c) = &s.curves {
        println!("  {}", dips(c));
    }
    s.check.iter().for_each(|c| println!("  {}", c.english()));
    if !s.counts.is_empty() {
        println!("  counted with {}", s.counts.iter().map(|c| c.english()).collect::<Vec<_>>().join(", "));
    }
    for c in &s.changes {
        println!("  {} {} -> {}  {}", c.reference, c.from, c.to, c.role);
    }
    if let Some((steady, c)) = &s.then {
        println!("  with these: a margin of {}, {}", steady.words().english(), dips(c));
    }
    if let Some(c) = s.curves.as_ref().filter(|_| curve) {
        println!("  {:>10} {:>8} {:>8}", "hertz", "dB", "degrees left");
        c.gain.iter().step_by(8).for_each(|(hz, db, left)| println!("  {hz:>10.0} {db:>8.1} {left:>8.0}"));
    }
}
