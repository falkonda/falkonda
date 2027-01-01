//! Reads the archives of CADSTAR: boards (`.cpa`), schematics (`.csa`) and libraries of both, and its
//! lists of parts (`.lib`).

mod attributes;
pub mod board;
pub mod library;
pub mod path;
pub mod pins;
pub mod schematic;
#[cfg(test)]
mod tests;
pub mod text;
pub mod tree;

use ecad_say::{Said, say, word};
use ecad_import::pair::{self, Names};
use ecad_import::{Import, Level, Severity};
use tree::Node;

pub const PROGRAM: &str = "CADSTAR";

/// What an archive holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileKind {
    Board,
    Schematic,
    /// Footprints only.
    Footprints,
    /// Symbols only.
    Symbols,
}

/// The kind of a file by how it begins.
pub fn kind(data: &[u8]) -> Option<FileKind> {
    let head = &data[..data.len().min(2_000)];
    let text = ecad_import::letters::latin(head);
    let word = |w: &str| text.contains(w);
    if word("(CADSTARPCB") {
        Some(if word("(FORMAT LIBRARY") { FileKind::Footprints } else { FileKind::Board })
    } else if word("(CADSTARSCM") {
        Some(if word("(FORMAT SYMBOL") { FileKind::Symbols } else { FileKind::Schematic })
    } else {
        None
    }
}

fn read(data: &[u8]) -> Option<Node> {
    tree::read(&ecad_import::letters::latin(data))
}

/// Whether a file that begins like this is one of CADSTAR.
pub fn is_one(head: &[u8]) -> bool {
    kind(head).is_some()
}

/// Why a file of CADSTAR can't be read. `None` if it can, or is something else.
pub fn trouble(data: &[u8]) -> Option<Said> {
    kind(data)?;
    Some(match read(data) {
        Some(root) if ["LAYOUT", "SCHEMATIC", "LIBRARY"].iter().any(|n| root.has(n)) => return None,
        Some(_) => say!("This archive of CADSTAR has nothing in it. Export it again: File, Export, with CADSTAR PCB Archive or CADSTAR Schematic Archive as the format"),
        None => say!("This archive of CADSTAR is damaged, or ends too early. Export it again: File, Export, with CADSTAR PCB Archive or CADSTAR Schematic Archive as the format"),
    })
}

/// What the parts and nets are called, for finding the board of a schematic. `None` if it is
/// neither.
pub fn names(data: &[u8]) -> Option<Names> {
    let is_board = match kind(data)? {
        FileKind::Board => true,
        FileKind::Schematic => false,
        _ => return None,
    };
    let root = read(data)?;
    let all = || root.all(if is_board { "LAYOUT" } else { "SCHEMATIC" }).flat_map(|l| &l.nodes);
    let parts = all().filter_map(|n| match n.name.as_str() {
        "COMP" if is_board => Some(n.text(1)),
        "SYMBOL" if !is_board => n.get("COMP").map(|c| c.text(0)),
        _ => None,
    });
    let nets: Vec<String> = all().filter(|n| n.name == "NET").map(attributes::net_name).collect();
    Some(Names::new(is_board, parts, nets.iter().map(String::as_str)))
}

/// A schematic with its board, whichever of the two is the first.
pub fn import_pair(name: &str, one: &[u8], other: &[u8]) -> Option<Import> {
    let (schematic, board) = match (kind(one)?, kind(other)?) {
        (FileKind::Schematic, FileKind::Board) => (one, other),
        (FileKind::Board, FileKind::Schematic) => (other, one),
        _ => return None,
    };
    let (mut out, board) = (import(name, schematic)?, import(name, board)?);
    pair::add_board(&mut out, board, PROGRAM);
    if out.schematic.as_ref().is_some_and(|s| !s.variants.is_empty()) {
        // The schematic has them, with all that differs.
        out.report.notes.retain(|n| n.text != board::VARIANTS);
    }
    Some(out)
}

/// A board or a schematic. `None` if the file is something else or damaged.
pub fn import(name: &str, data: &[u8]) -> Option<Import> {
    match kind(data)? {
        FileKind::Board => Some(import_board(name, board::convert(&read(data)?))),
        FileKind::Schematic => Some(schematic::convert(name, &read(data)?)),
        FileKind::Footprints | FileKind::Symbols => None,
    }
}

fn import_board(name: &str, mut c: board::Converted) -> Import {
    let mut out = Import { name: name.to_owned(), source: PROGRAM.to_owned(), ..Import::default() };
    for name in c.board.repair_courtyards() {
        let text = word!("Lines in courtyards that enclose nothing moved to the fabrication layer");
        c.report.item(Level::Info, text, name);
    }
    c.board.repair_edge().tell(&mut c.report);
    c.board.name_parts(&mut c.report);
    c.board.footprints.iter_mut().for_each(|f| f.library.clone_from(&out.name));
    c.board.name_variants();
    c.board.allow_mask_bridges();
    c.board.center_on_page();
    let text = word!("CADSTAR does not measure silkscreen against pads, other silkscreen and the board edge, so those checks of KiCad are off");
    c.report.add(Level::Info, text);
    for kind in ["silk_over_copper", "silk_overlap", "silk_edge_clearance"] {
        out.severities.push((kind.to_owned(), Severity::Ignore));
    }
    out.rules = c.rules;
    out.rules.minimum.allow_present(&c.board);
    out.board = Some(c.board);
    out.report.append(c.report);
    out
}
