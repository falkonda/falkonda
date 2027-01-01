//! Reads the text files of P-CAD: boards (`.pcb`), schematics (`.sch`) and libraries (`.lia`).

pub mod board;
pub mod letters;
pub mod library;
pub mod names;
pub mod schematic;
pub mod shape;
pub mod text;
pub mod tree;

use ecad_say::{Said, say, word};
use ecad_import::pair::{self, Names};
use ecad_import::{Import, Level, Severity};
use tree::Node;

pub const PROGRAM: &str = "P-CAD";

/// What a file holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileKind {
    Board,
    Schematic,
    Library,
}

/// Whether a file that begins like this is one of P-CAD, as text.
pub fn is_one(head: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&head[..head.len().min(400)]).to_ascii_lowercase();
    let start = head.trim_start_matches(|c: char| c == '\u{feff}' || c.is_whitespace());
    let programs = ["accel_ascii", "pcad_ascii", "tangopro_ascii"];
    programs.iter().any(|p| start.starts_with(p)) || start.starts_with("(asciiheader")
}


fn read(data: &[u8]) -> Option<Node> {
    is_one(data).then(|| tree::read(&letters::text(data)))?
}

fn kind_of(root: &Node) -> Option<FileKind> {
    if root.has("pcbdesign") {
        Some(FileKind::Board)
    } else if root.has("schematicdesign") {
        Some(FileKind::Schematic)
    } else {
        root.has("library").then_some(FileKind::Library)
    }
}

#[cfg(test)]
mod tests;

/// A board or a schematic. `None` if the file is something else or damaged.
pub fn import(name: &str, data: &[u8]) -> Option<Import> {
    let root = read(data)?;
    match kind_of(&root)? {
        FileKind::Board => Some(import_board(name, board::convert(&root))),
        FileKind::Schematic => Some(schematic::convert(name, &root)),
        FileKind::Library => None,
    }
}

pub fn import_library(data: &[u8]) -> Option<ecad_import::Library> {
    library::import(data)
}

/// Why a file of P-CAD can't be read, in words for its owner. `None` if it can, or if it is not one
/// of P-CAD.
pub fn trouble(data: &[u8]) -> Option<Said> {
    let head = &data[..data.len().min(400)];
    if is_one(head) {
        return match read(data).as_ref().and_then(kind_of) {
            Some(FileKind::Library) => Some(say!("This is a library of P-CAD. Drop it on the window while a project is open, or add it with: ecad parts add FILE")),
            Some(_) => None,
            None => Some(say!("This file of P-CAD is damaged, or ends too early. Save it again: File, Save As, with ASCII Files as the type")),
        };
    }
    if head.starts_with(b"Personal CAD Systems") {
        return Some(say!("This file is from P-CAD for DOS. Later versions of P-CAD open it and save it as ASCII, which can be read here"));
    }
    let has = |word: &[u8]| head.windows(word.len()).any(|w| w == word);
    let is_binary = head.starts_with(b"II") && (has(b"P-CAD") || has(b"ACCEL"));
    is_binary.then(|| {
        say!("This file of P-CAD is not a text. Open it in P-CAD and save it as one: File, Save As, with ASCII Files as the type. Libraries: Library Manager, Library, Save As, ASCII")
    })
}

/// What the parts and nets are called, for finding the board of a schematic. `None` if it is
/// neither.
pub fn names(data: &[u8]) -> Option<Names> {
    let root = read(data)?;
    let is_board = match kind_of(&root)? {
        FileKind::Board => true,
        FileKind::Schematic => false,
        FileKind::Library => return None,
    };
    let lists = || root.all("netlist").flat_map(|l| &l.nodes);
    // Signs are only in the schematic.
    let shop = schematic::shelf::Shop::new(&root);
    let is_part = |c: &&Node| !schematic::shelf::is_power(shop.component(c.word("compref")));
    let parts: Vec<&str> = lists().filter(|n| n.name == "compinst").filter(is_part).map(|c| c.text(0)).collect();
    let nets: Vec<String> = lists().filter(|n| n.name == "net").map(|n| names::net(n.text(0))).collect();
    Some(Names::new(is_board, parts, nets.iter().map(String::as_str)))
}

/// A schematic with its board, whichever of the two is the first.
pub fn import_pair(name: &str, one: &[u8], other: &[u8]) -> Option<Import> {
    let (one, other) = (import(name, one)?, import(name, other)?);
    let (mut out, board) = match (one.schematic.is_some(), other.schematic.is_some()) {
        (true, false) => (one, other),
        (false, true) => (other, one),
        _ => return None,
    };
    pair::add_board(&mut out, board, PROGRAM);
    Some(out)
}

fn import_board(name: &str, mut c: board::Converted) -> Import {
    let mut out = Import { name: name.to_owned(), source: PROGRAM.to_owned(), ..Import::default() };
    c.board.repair_edge().tell(&mut c.report);
    c.board.name_parts(&mut c.report);
    c.board.footprints.iter_mut().for_each(|f| f.library.clone_from(&out.name));
    c.board.name_variants();
    c.board.allow_mask_bridges();
    c.board.center_on_page();
    out.rules = c.rules;
    if out.rules.minimum.silk_clearance.is_none() {
        let text = word!("This board has no rule for silkscreen, so those checks of KiCad are off");
        c.report.add(Level::Info, text);
        for kind in ["silk_over_copper", "silk_overlap", "silk_edge_clearance"] {
            out.severities.push((kind.to_owned(), Severity::Ignore));
        }
    }
    // It does not measure how much solder mask is left between openings.
    out.severities.push(("solder_mask_bridge".to_owned(), Severity::Warning));
    out.rules.minimum.allow_present(&c.board);
    out.rules.minimum.track_width = c.board.tracks.iter().map(|t| t.width).min().filter(|w| *w < 200_000);

    out.board = Some(c.board);
    out.report.append(c.report);
    out
}
