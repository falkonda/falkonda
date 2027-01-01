//! Reads what factories get: Gerber files, drill files and ODB++.

pub mod build;
pub mod compare;
pub mod drill;
pub mod edge;
pub mod job;
mod macros;
pub mod model;
pub mod names;
pub mod nets;
pub mod odb;
pub mod open;
pub mod pack;
pub mod plot;
pub mod points;
pub mod set;

use ecad_import::Import;

/// The boards among files with their names, each with its holes where its pads are.
pub fn sets(name: &str, files: &[(String, Vec<u8>)]) -> Vec<set::Set> {
    let (mut all, rest) = odb::read(name, files);
    let is_all = all.is_empty();
    let rest: Vec<(String, Vec<u8>)> = if is_all { Vec::new() } else { rest.into_iter().cloned().collect() };
    let rest = if is_all { files } else { &rest };
    let again = |file: &str, form| drill::read(&rest.iter().find(|f| f.0 == file)?.1, Some(form)).ok();
    all.extend(set::read(name, rest).into_iter().map(|mut s| {
        s.align(&again);
        s
    }));
    // Those of which nothing could be read still say why.
    all.retain(|s| !s.sheets.is_empty() || !s.bores.is_empty() || !s.remarks.is_empty());
    all
}

/// All boards as one import: the first with the others in it.
pub fn import(sets: &[set::Set]) -> Option<Import> {
    let (first, more) = sets.split_first()?;
    let mut first = build::import(first);
    first.more = more.iter().map(build::import).collect();
    Some(first)
}
