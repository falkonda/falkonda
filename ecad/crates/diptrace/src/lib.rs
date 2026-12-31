//! Reads designs of DipTrace: boards, schematics and libraries.

pub mod binary;
pub mod board;
pub mod design;
pub mod pattern;
pub mod schematic;

use binary::bytes::Bytes;
use ecad_import::{Import, Level, Severity};

pub const PROGRAM: &str = "DipTrace";

/// What a file is by the word that it begins with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileKind {
    Board,
    Schematic,
    Library,
}

/// The kind of a file and where its head ends.
pub fn kind(data: &[u8]) -> Option<(FileKind, usize)> {
    let word = data.get(1..=usize::from(*data.first()?))?;
    let kind = match word {
        b"DTBOARD" => FileKind::Board,
        b"DTSCHEM" => FileKind::Schematic,
        b"DTCLIB" => FileKind::Library,
        _ => return None,
    };
    Some((kind, 1 + word.len()))
}

/// A board or a schematic. `None` if the file is something else.
pub fn import(name: &str, data: &[u8]) -> Option<Import> {
    let (kind, at) = kind(data)?;
    let mut bytes = Bytes { data, at, wide: true };
    match kind {
        FileKind::Board => {
            let file = binary::board::read(&mut bytes)?;
            let details = binary::details::read(&mut bytes, &file);
            Some(import_board(name, board::convert(&file, &details)))
        }
        FileKind::Schematic => {
            let file = binary::schematic::read(&mut bytes)?;
            Some(schematic::convert(name, &file))
        }
        FileKind::Library => None,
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
    let text = "DipTrace does not measure silkscreen against pads, other silkscreen and the board edge, so those checks of KiCad are off";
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
