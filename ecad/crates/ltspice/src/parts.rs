//! A symbol of LTspice as a part for a library.

use ecad_say::word;
use crate::shelf::{self, field};
use crate::{PROGRAM, asy, text};
use ecad_import::{Level, Library};

/// `None` if it is something else. A symbol does not say its name, so its file has to.
pub fn import(name: &str, data: &[u8]) -> Option<Library> {
    if !asy::is_one(data) {
        return None;
    }
    let d = asy::read(&text::read(data));
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let title = base.rsplit_once('.').map_or(base, |b| b.0);
    let about = d.attribute("Description");
    let numbers = shelf::numbers(&d);
    let mut symbol = shelf::symbol(title, &d, about, &numbers);
    let mut out = Library { source: PROGRAM.to_owned(), ..Library::default() };
    let first = d.attribute("SpiceModel").trim();
    let file = match d.attribute("ModelFile").trim() {
        "" if first.contains('.') && !first.to_ascii_lowercase().starts_with("level.") => first,
        file => file,
    };
    let is_whole = d.attribute("Prefix").trim().to_ascii_uppercase().starts_with('X');
    if is_whole && !file.is_empty() {
        let words = [d.attribute("Value2"), d.attribute("Value"), title];
        let model = words.iter().find_map(|w| w.split_whitespace().next()).unwrap_or(title);
        let file = file.rsplit(['/', '\\']).next().unwrap_or(file);
        let pins: Vec<String> = (1..=numbers.len()).map(|i| format!("{i}={i}")).collect();
        for (name, value) in [("Sim.Library", file), ("Sim.Name", model), ("Sim.Pins", &pins.join(" "))] {
            symbol.fields.push(field(name, value, true));
        }
        let text = word!("Symbols whose model is in a file of its own. Put the file into the folder of the project and it simulates");
        out.report.item(Level::Info, text, format!("{title}: {file}"));
    }
    if numbers.is_empty() {
        out.report.item(Level::Info, word!("Symbols without pins, in LTspice too"), title);
    }
    out.report.add(Level::Info, word!("LTspice knows no footprints, so choose one for each part that goes on a board"));
    out.symbols.push(symbol);
    Some(out)
}
