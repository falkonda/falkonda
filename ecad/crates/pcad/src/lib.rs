//! Reads the text files of P-CAD: boards (`.pcb`), schematics (`.sch`) and libraries (`.lia`).

pub mod board;
pub mod letters;
pub mod names;
pub mod shape;
pub mod text;
pub mod tree;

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
    programs.iter().any(|p| start.starts_with(p)) || (start.starts_with("(asciiheader") && start.contains("(asciiversion"))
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

/// A board or a schematic. `None` if the file is something else or damaged.
pub fn import(name: &str, data: &[u8]) -> Option<Import> {
    let root = read(data)?;
    match kind_of(&root)? {
        FileKind::Board => Some(import_board(name, board::convert(&root))),
        FileKind::Schematic | FileKind::Library => None,
    }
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
        let text = "This board has no rule for silkscreen, so those checks of KiCad are off";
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
