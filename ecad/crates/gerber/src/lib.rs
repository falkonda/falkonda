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
pub mod plot;
pub mod points;
pub mod set;

use ecad_import::Import;

/// Boards from files with their names, one for each that is among them. `None` if none of them is
/// for a factory.
pub fn import(name: &str, files: &[(String, Vec<u8>)]) -> Option<Import> {
    let mut all = set::read(name, files).into_iter().filter(|s| !s.sheets.is_empty() || !s.bores.is_empty());
    let again = |file: &str, form| drill::read(&files.iter().find(|f| f.0 == file)?.1, Some(form)).ok();
    let mut one = |mut s: set::Set| {
        s.align(&again);
        build::import(&s)
    };
    let mut first = one(all.next()?);
    first.more = all.map(&mut one).collect();
    Some(first)
}
