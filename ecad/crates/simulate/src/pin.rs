//! One pin of a chip, by the signal model of its maker (IBIS): it listens, holds a level, sends a square wave or bits by
//! chance. It becomes a subcircuit that any SPICE can read. Its supply comes from the file.

use crate::fields::{Fields, LIBRARY, NAME, PARAMS, SUBTYPE, pairs};
use crate::kind::Kind;
use crate::model::{Model, Pin};
use crate::several::{Wrapper, encode, hash};
use crate::sources::Sources;
use crate::value::number;
use ecad_ibis::{Buffer, Corner, Side, Way};
use std::fmt::Write;
use std::path::Path;

const PIN: &str = "Sim.Ibis.Pin";
const MODEL: &str = "Sim.Ibis.Model";
const PAIR: &str = "Sim.Ibis.Diff";
/// The pins of the symbol, in their order.
const PINS: [&str; 2] = ["GND", "IN/OUT"];
/// More edges than this would be a netlist that nobody can read.
const MOST: usize = 4000;
/// Square waves and bits, if nobody says how many.
const USUAL: f64 = 10.0;

pub(crate) fn is_file(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ibs"))
}

/// The pin as a subcircuit, and what is said about it.
pub(crate) fn of_maker(fields: &Fields, sources: &Sources) -> Result<(Wrapper, Vec<String>), String> {
    let library = fields.get(LIBRARY);
    if library.is_empty() {
        return Err(format!("the field `{LIBRARY}` does not say which IBIS file"));
    }
    let path = sources.find(library, None).ok_or_else(|| format!("no file `{library}`"))?;
    let bad = |e: std::io::Error| format!("can't read `{library}`: {e}");
    let opened = match path.is_file() {
        true => ecad_ibis::open(&path).map_err(bad)?,
        false => ecad_ibis::open_bytes(library, &sources.read(&path).map_err(bad)?),
    };
    let file = opened.files.first().ok_or_else(|| format!("`{library}` is no IBIS file"))?;
    if matches!(fields.get(PAIR), "1" | "true") {
        return Err("a pair of pins by an IBIS file can't be simulated yet, one pin can".to_owned());
    }
    let chip = fields.get(NAME);
    let component = match (chip.is_empty(), file.components.as_slice()) {
        (true, [only]) => only,
        (true, _) => return Err(format!("the field `{NAME}` does not say which chip of `{library}`")),
        _ => file.components.iter().find(|c| c.name.eq_ignore_ascii_case(chip)).ok_or_else(|| format!("`{library}` has no chip `{chip}`"))?,
    };
    let pin = component.pin(fields.get(PIN)).ok_or_else(|| format!("`{}` has no pin `{}`", component.name, fields.get(PIN)))?;
    // A pin with several settings takes the first one, which is that of the maker.
    let selector = file.selectors.iter().find(|s| s.name.eq_ignore_ascii_case(&pin.model));
    let usual = selector.and_then(|s| s.choices.first()).map_or(&*pin.model, |c| &*c.model);
    let wanted = Some(fields.get(MODEL)).filter(|m| !m.is_empty()).unwrap_or(usual);
    let model = file.model(wanted).ok_or_else(|| format!("`{library}` has no model `{wanted}`"))?;

    let mut says = Vec::new();
    let all = pairs(fields.get(PARAMS))?;
    let text = |name: &str| all.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str());
    let value = |name: &str| match text(name) {
        Some(v) => number(v).map(Some).ok_or_else(|| format!("`{v}` is no value for `{name}`")),
        None => Ok(None),
    };
    let needs = |name: &str| value(name)?.filter(|v| *v > 0.0).ok_or_else(|| format!("`{name}` has to say how long or how fast"));
    let (kind, known): (&str, &[&str]) = match fields.get(SUBTYPE) {
        "" | "DEVICE" => ("DEVICE", &[]),
        k @ "DCDRIVER" => (k, &["dc"]),
        k @ "RECTDRIVER" => (k, &["ton", "toff", "td", "n"]),
        k @ "PRBSDRIVER" => (k, &["f0", "td", "n"]),
        other => return Err(format!("unknown model `IBIS {other}`")),
    };
    for (name, _) in all.iter().filter(|(n, _)| !known.iter().any(|k| k.eq_ignore_ascii_case(n))) {
        says.push(format!("`{name}` is not used for a pin of an IBIS file"));
    }
    let many = |each: usize| -> Result<usize, String> { Ok((value("n")?.unwrap_or(USUAL).max(1.0) as usize).min(MOST / each)) };
    let begin = value("td")?.unwrap_or(0.0).max(0.0);
    let (mut side, mut starts_high, mut changes) = (Side::Sends, false, Vec::new());
    match kind {
        "DCDRIVER" => match text("dc").map(str::to_ascii_lowercase).as_deref() {
            Some("high" | "1") => starts_high = true,
            Some("low" | "0") => {}
            // It lets go of the line.
            _ => side = Side::Hears,
        },
        "RECTDRIVER" => {
            let (on, off) = (needs("ton")?, needs("toff")?);
            for i in 0..many(2)? {
                let at = begin + i as f64 * (on + off);
                changes.extend([(at, true), (at + on, false)]);
            }
        }
        "PRBSDRIVER" => {
            let bit = 1.0 / needs("f0")?;
            let (mut row, mut now) = (0x7fu32, false);
            for i in 0..many(1)? {
                // The bits by chance that all instruments use: x⁷ + x⁶ + 1.
                let next = ((row >> 6) ^ (row >> 5)) & 1;
                row = (row << 1 | next) & 0x7f;
                if (next == 1) != now {
                    now = !now;
                    changes.push((begin + i as f64 * bit, now));
                }
            }
        }
        _ => side = Side::Hears,
    }
    // One that rests needs no edges, which some files do not have.
    if side == Side::Sends && changes.is_empty() {
        side = Side::Still;
    }
    let corner = Corner::Typical;
    let buffer = Buffer::new(file, model, corner, side).map_err(|e| format!("`{wanted}` of `{library}`: {e}"))?;
    let end = changes.last().map_or(0.0, |c| c.0) + buffer.lasts();
    let mut body = buffer.spice_from("p", "die", "gnd_", starts_high, &changes, end);
    let Way { ohms, henries, farads } = file.way(component, pin, corner);
    // A resistor of nothing is a mistake for some programs.
    let _ = writeln!(body, "Rway die way {:.6e}", ohms.max(1e-4));
    let _ = match henries > 0.0 {
        true => writeln!(body, "Lway way pin {henries:.6e}"),
        false => writeln!(body, "Rway2 way pin 1e-4"),
    };
    if farads > 0.0 {
        let _ = writeln!(body, "Cway pin gnd_ {farads:.6e}");
    }
    // Equal pins have the same subcircuit, and so the same name.
    let name = format!("ibis_{}_{:016x}", encode(wanted), hash(&body));
    let definition = format!(".subckt {name} gnd_ pin\n{body}.ends\n");
    let mut out = Model::new(Kind::subcircuit());
    out.pins = PINS.map(|name| Pin { name: name.to_owned(), number: String::new() }).into();
    Ok((Wrapper { name, definition, model: out }, says))
}
