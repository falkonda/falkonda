//! `ecad label-pins`: labels for the open pins of parts.

use crate::around::{save, texts};
use ecad_helper::stubs::name_pins;
use ecad_schematic::Design;
use std::path::Path;
use std::process::ExitCode;

/// `ecad label-pins SCHEMATIC PART... [--try]`
pub fn run(top: &str, words: &[&str]) -> crate::Outcome {
    let mut design = Design::load(Path::new(top)).map_err(|e| format!("{top}: {e}"))?;
    let (options, names): (Vec<&str>, Vec<&str>) = words.iter().copied().partition(|w| w.starts_with("--"));
    if let Some(other) = options.iter().find(|o| **o != "--try") {
        return Err(format!("ecad label-pins does not know {other}").into());
    }
    if names.is_empty() {
        return Err("say which parts: ecad label-pins board.kicad_sch U1".into());
    }
    let old = texts(&design);
    let mut count = 0;
    for name in names {
        let parts: Vec<(usize, usize)> = design.parts.iter().enumerate().filter(|(_, p)| p.reference == name).map(|(i, p)| (p.sheet, i)).collect();
        if parts.is_empty() {
            return Err(format!("there is no part {name}").into());
        }
        // The units of a chip can be on several sheets.
        let mut sheets: Vec<usize> = parts.iter().map(|p| p.0).collect();
        sheets.dedup();
        for sheet in sheets {
            // The places of parts stay the same, as only labels and wires are new.
            let own: Vec<usize> = parts.iter().filter(|p| p.0 == sheet).map(|p| p.1).collect();
            let done = name_pins(&mut design, sheet, &own)?;
            count += done.labels.len();
            println!("{name}: {} labels{}{}", done.labels.len(), if done.labels.is_empty() { "" } else { ": " }, done.labels.join(", "));
            if !done.supplies.is_empty() {
                println!("left alone, as they wait for their supply: {}", done.supplies.join(", "));
            }
            if !done.crowded.is_empty() {
                println!("no room for: {}", done.crowded.join(", "));
            }
        }
    }
    if count > 0 && options.is_empty() {
        save(&design, &old)?;
    }
    Ok(ExitCode::SUCCESS)
}
