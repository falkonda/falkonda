//! `ecad tie`: nets that meet at one place of the board.

use crate::around::{save, texts};
use ecad_helper::star::{Bridge, joinable, tie};
use ecad_schematic::{Design, Nets, unescape};
use std::path::Path;
use std::process::ExitCode;

/// `ecad tie SCHEMATIC [NET NET...] [--wide|--through] [--sheet NAME]`
pub fn run(top: &str, words: &[&str]) -> crate::Outcome {
    let mut design = Design::load(Path::new(top)).map_err(|e| format!("{top}: {e}"))?;
    let (mut names, mut bridge, mut sheet) = (Vec::new(), Bridge::default(), 0);
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        match word {
            "--wide" => bridge = Bridge::Wide,
            "--through" => bridge = Bridge::Through,
            "--sheet" => {
                let name = words.next().ok_or("expected the name of a sheet after --sheet")?;
                let is_it = |s: &ecad_schematic::Sheet| s.name.trim_matches('/') == name.trim_matches('/');
                sheet = design.sheets.iter().position(is_it).ok_or(format!("there is no sheet {name}"))?;
            }
            _ if word.starts_with("--") => return Err(format!("ecad tie does not know {word}").into()),
            _ => names.push(word.to_owned()),
        }
    }
    let nets = Nets::new(&design);
    let all = joinable(&design, &nets, sheet);
    if names.is_empty() {
        for j in &all {
            println!("{}\t{} pins{}", unescape(&j.name), j.pins, if j.is_ground { "\tground" } else { "" });
        }
        if all.is_empty() {
            println!("No net of this page has a name yet");
        }
        return Ok(ExitCode::SUCCESS);
    }
    // A net of the page may be called without the slash before it.
    for name in &mut names {
        let is_it = |j: &&ecad_helper::star::Joinable| unescape(&j.name) == *name || unescape(&j.name).rsplit('/').next() == Some(name);
        if let Some(j) = all.iter().find(is_it) {
            *name = j.name.clone();
        }
    }
    let old = texts(&design);
    let parts = tie(&mut design, sheet, &names, bridge)?.map_err(String::from)?;
    println!("added {}, where these nets meet", parts.join(" and "));
    save(&design, &old)?;
    Ok(ExitCode::SUCCESS)
}
