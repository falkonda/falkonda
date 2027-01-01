//! Reads the files of gEDA: boards and footprints of `pcb` (also those of pcb-rnd in that form), and
//! schematics and symbols of `gschem` (also those of Lepton EDA).

pub mod pcb;

use ecad_import::{Import, Library};

pub const PROGRAM: &str = "gEDA";

/// Newer files are UTF-8, older ones what Windows or Linux had.
fn letters(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(t) => t.to_owned(),
        Err(_) => ecad_import::letters::decoded(bytes),
    }
}

/// A board. `None` if the file is something else or damaged.
pub fn import(name: &str, data: &[u8]) -> Option<Import> {
    pcb::is_board(data).then(|| pcb::import(name, data))?
}

/// A footprint, which is one file.
pub fn import_library(name: &str, data: &[u8]) -> Option<Library> {
    pcb::is_footprint(data).then(|| pcb::library(name, data))?
}

/// Whether a file begins like a design.
pub fn is_one(head: &[u8]) -> bool {
    pcb::is_board(head)
}

/// Whether a file begins like a part of a library.
pub fn is_part(head: &[u8]) -> bool {
    pcb::is_footprint(head)
}
