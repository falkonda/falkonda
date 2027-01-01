//! Reads the files of gEDA: boards and footprints of `pcb` (also those of pcb-rnd in that form), and
//! schematics and symbols of `gschem` (also those of Lepton EDA).

pub mod pcb;
pub mod sch;

#[cfg(test)]
mod tests;

use ecad_say::{Said, say};
use ecad_import::pair::{Names, add_board};
use ecad_import::{Import, Library};
use std::path::Path;

pub const PROGRAM: &str = "gEDA";

/// Newer files are UTF-8, older ones what Windows or Linux had.
fn letters(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(t) => t.to_owned(),
        Err(_) => ecad_import::letters::decoded(bytes),
    }
}

/// A board or a schematic. `path` is where it is, for the symbols and pages beside it. `None` if
/// the file is something else or damaged.
pub fn import(name: &str, data: &[u8], path: Option<&Path>) -> Option<Import> {
    if pcb::is_board(data) {
        return pcb::import(name, data);
    }
    sch::import(name, data, path).map(|i| i.0)
}

/// A schematic and its board, in any order.
pub fn import_pair(name: &str, one: (&[u8], &Path), other: (&[u8], &Path)) -> Option<Import> {
    let (sheet, board) = if pcb::is_board(one.0) { (other, one) } else { (one, other) };
    let mut board = pcb::import(name, board.0).filter(|_| sch::is_one(sheet.0))?;
    let (mut out, renamed) = sch::import(name, sheet.0, Some(sheet.1))?;
    // The board calls parts of pages below by the way to them: `S1/R1`.
    for f in board.board.iter_mut().flat_map(|b| &mut b.footprints) {
        if let Some(ours) = renamed.get(f.reference()).cloned() {
            f.fields.iter_mut().filter(|f| f.name == "Reference").for_each(|f| f.text.text.clone_from(&ours));
        }
    }
    add_board(&mut out, board, PROGRAM);
    Some(out)
}

/// What a schematic or a board calls its parts and nets, to find its other half.
pub fn names(data: &[u8]) -> Option<Names> {
    if pcb::is_board(data) { pcb::names(data) } else { sch::is_one(data).then(|| sch::names(data)) }
}

/// A footprint or a symbol, each of which is one file.
pub fn import_library(name: &str, data: &[u8]) -> Option<Library> {
    if pcb::is_footprint(data) {
        return pcb::library(name, data);
    }
    (name.to_ascii_lowercase().ends_with(".sym") && sch::is_one(data)).then(|| sch::library(name, data))
}

/// Whether a file begins like a board or a schematic. Symbols begin like schematics.
pub fn is_one(head: &[u8]) -> bool {
    pcb::is_board(head) || sch::is_one(head)
}

/// Whether a file begins like a part of a library.
pub fn is_part(head: &[u8]) -> bool {
    pcb::is_footprint(head) || sch::is_one(head)
}

/// Why a file of these programs can't be read, in words for its owner. `None` if it can, or if it
/// is from another program.
pub fn trouble(data: &[u8]) -> Option<Said> {
    let head = letters(&data[..data.len().min(200)]);
    let start = head.lines().find(|l| !l.trim().is_empty() && !l.starts_with('#')).unwrap_or_default().trim_start();
    if start.starts_with("ha:pcb-rnd") || start.starts_with("li:pcb-rnd") || start.starts_with("ha:coraleda") {
        return Some(say!("This file is in pcb-rnd's own form. Save it there in the form of gEDA PCB, which can be read here: File, Save as, and choose the format"));
    }
    let is_damaged = (pcb::is_board(data) || pcb::is_footprint(data)) && !pcb::is_whole(data);
    is_damaged.then(|| say!("This file of gEDA PCB is damaged, or ends too early. Open it in gEDA PCB or pcb-rnd and save it again"))
}
