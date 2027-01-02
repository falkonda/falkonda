//! Reads schematics (`.asc`) and symbols (`.asy`) of LTspice.

pub mod asc;
pub mod asy;
pub mod commands;
pub mod home;
pub mod library;
pub mod made;
pub mod model;
pub mod nets;
pub mod parts;
pub mod sheet;
pub mod shelf;
pub mod text;
pub mod usual;

#[cfg(test)]
mod tests;

use ecad_import::Import;
use shelf::Files;

pub const PROGRAM: &str = "LTspice";

/// Whether a file that begins like this is a schematic of LTspice.
pub fn is_one(head: &[u8]) -> bool {
    asc::is_one(head)
}

/// Whether it is a symbol.
pub fn is_symbol(head: &[u8]) -> bool {
    asy::is_one(head)
}

/// A symbol as a library of one part.
pub fn import_library(name: &str, data: &[u8]) -> Option<ecad_import::Library> {
    parts::import(name, data)
}

/// The pages below this one, by their paths from it.
pub fn below(data: &[u8], beside: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<String> {
    let sheet = asc::read(&text::read(data));
    let mut all: Vec<String> = sheet.parts.iter().flat_map(|p| [format!("{}.asc", p.name), format!("{}.asc", shelf::title(&p.name))]).collect();
    all.sort();
    all.dedup();
    all.retain(|p| beside(p).is_some_and(|d| is_one(&d)));
    all
}

/// A schematic with the pages below it. `beside` gives files by their paths from it. `None` if it
/// is something else.
pub fn import(name: &str, data: &[u8], beside: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<Import> {
    is_one(data).then(|| sheet::convert(name, data, &Files { beside, homes: home::libraries() }))
}
