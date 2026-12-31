//! Reads the archives of CADSTAR: boards (`.cpa`), schematics (`.csa`) and libraries.

mod attributes;
pub mod board;
pub mod path;
pub mod pins;
pub mod schematic;
pub mod text;
pub mod tree;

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
        let text = "Lines in courtyards that enclose nothing moved to the fabrication layer";
        c.report.item(Level::Info, text, name);
    }
    c.board.repair_edge().tell(&mut c.report);
    c.board.name_parts(&mut c.report);
    c.board.footprints.iter_mut().for_each(|f| f.library.clone_from(&out.name));
    c.board.name_variants();
    c.board.allow_mask_bridges();
    c.board.center_on_page();
    let text = "CADSTAR does not measure silkscreen against pads, other silkscreen and the board edge, so those checks of KiCad are off";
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
