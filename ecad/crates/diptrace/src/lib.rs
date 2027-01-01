//! Reads designs of DipTrace: boards, schematics and libraries.

pub mod binary;
pub mod board;
pub mod design;
pub mod library;
pub mod pattern;
pub mod rows;
pub mod schematic;
#[cfg(test)]
mod tests;

use ecad_say::{Said, say, word};
use binary::bytes::Bytes;
use ecad_import::pair::{self, Names};
use ecad_import::{Import, Level, Library, Severity};

pub const PROGRAM: &str = "DipTrace";

/// What a file is by the word that it begins with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileKind {
    Board,
    Schematic,
    /// A library of parts with their patterns, `.eli`.
    Parts,
    /// A library of patterns alone, `.lib`.
    Patterns,
}

/// The kind of a file and where its head ends.
pub fn kind(data: &[u8]) -> Option<(FileKind, usize)> {
    let word = data.get(1..=usize::from(*data.first()?))?;
    let kind = match word {
        b"DTBOARD" => FileKind::Board,
        b"DTSCHEM" => FileKind::Schematic,
        b"DTELIB" => FileKind::Parts,
        b"DTCLIB" => FileKind::Patterns,
        _ => return None,
    };
    Some((kind, 1 + word.len()))
}

/// Whether a file that begins like this is a board or a schematic of DipTrace.
pub fn is_one(head: &[u8]) -> bool {
    matches!(kind(head), Some((FileKind::Board | FileKind::Schematic, _)))
}

/// Whether a file that begins like this is a library of DipTrace.
pub fn is_library(head: &[u8]) -> bool {
    matches!(kind(head), Some((FileKind::Parts | FileKind::Patterns, _)))
}

/// Why a file of DipTrace can't be read, in words for its owner. `None` if it can, or if it is not
/// one of DipTrace.
pub fn trouble(data: &[u8]) -> Option<Said> {
    let head = &data[..data.len().min(1_000)];
    if head.windows(15).any(|w| w == b"Type=\"DipTrace-") {
        return Some(say!("This is an XML export of DipTrace. Open the file that DipTrace itself saves (.dip, .dch, .eli or .lib) instead"));
    }
    let (kind, at) = kind(data)?;
    let mut bytes = Bytes { data, at, wide: true };
    let can = match kind {
        FileKind::Board => binary::board::read(&mut bytes).is_some(),
        FileKind::Schematic => binary::schematic::read(&mut bytes).is_some(),
        FileKind::Parts => binary::library::parts(&mut bytes).is_some(),
        FileKind::Patterns => binary::library::patterns(&mut bytes).is_some(),
    };
    let version = Bytes { data, at, wide: true }.int().unwrap_or_default();
    let version = version.to_string();
    (!can).then(|| say!("This file of DipTrace is damaged, or its version ({version}) is one that cannot be read yet. Saving it with another version of DipTrace can help"))
}

/// What a design calls its parts and nets. `None` if the file is something else.
pub fn names(data: &[u8]) -> Option<Names> {
    let (kind, at) = kind(data)?;
    let mut bytes = Bytes { data, at, wide: true };
    match kind {
        FileKind::Board => {
            let file = binary::board::read(&mut bytes)?;
            let parts = file.parts.iter().filter(|p| board::parts::is_part(p));
            let parts = parts.map(|p| p.place.text(24));
            Some(Names::new(true, parts, file.nets.iter().map(|n| n.row.text(9))))
        }
        FileKind::Schematic => {
            let file = binary::schematic::read(&mut bytes)?;
            let parts = file.parts.iter().filter(|p| !schematic::shelf::is_sign(p)).map(|p| p.row.text(14));
            Some(Names::new(false, parts, file.nets.iter().map(|n| n.row.text(8))))
        }
        FileKind::Parts | FileKind::Patterns => None,
    }
}

/// A schematic with its board, whichever of the two is the first.
pub fn import_pair(name: &str, one: &[u8], other: &[u8]) -> Option<Import> {
    let is_schematic = |data: &[u8]| Some(kind(data)?.0 == FileKind::Schematic);
    let (schematic, board) = if is_schematic(one)? { (one, other) } else { (other, one) };
    if !is_schematic(schematic)? || is_schematic(board)? {
        return None;
    }
    let (mut out, board) = (import(name, schematic)?, import(name, board)?);
    let own = out.footprints.take();
    pair::add_board(&mut out, board, PROGRAM);
    if let (Some(own), Some(board)) = (own, &mut out.board) {
        // Those of parts that are on no board yet.
        let known: Vec<String> = board.footprints.iter().map(|f| f.name.to_lowercase()).collect();
        board.templates.extend(own.footprints.into_iter().filter(|f| !known.contains(&f.name.to_lowercase())));
    }
    Some(out)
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
        FileKind::Parts | FileKind::Patterns => None,
    }
}

/// A library of parts or of footprints. `None` if the file is something else.
pub fn import_library(data: &[u8]) -> Option<Library> {
    let (kind, at) = kind(data)?;
    let mut bytes = Bytes { data, at, wide: true };
    match kind {
        FileKind::Parts => Some(library::parts(&binary::library::parts(&mut bytes)?)),
        FileKind::Patterns => Some(library::patterns(&binary::library::patterns(&mut bytes)?)),
        FileKind::Board | FileKind::Schematic => None,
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
    let text = word!("DipTrace does not measure silkscreen against pads, other silkscreen and the board edge, so those checks of KiCad are off");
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
