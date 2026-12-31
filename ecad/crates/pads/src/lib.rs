//! Reads designs of PADS: boards and schematics.

pub mod binary;
pub mod board;
pub mod design;
pub mod logic;
pub mod text;
mod tree;

use ecad_import::{Import, Level, Severity};

pub const PROGRAM: &str = "PADS";

/// Whether a file that begins like this is one that can be read.
pub fn is_one(head: &[u8]) -> bool {
    text::is_board(head) || binary::is_board(head) || logic::is_one(head)
}

/// A board or a schematic. `None` if the file is something else.
pub fn import(name: &str, data: &[u8]) -> Option<Import> {
    if logic::is_one(data) {
        return Some(logic::convert(name, &logic::read(data)?));
    }
    let design = text::read(data).or_else(|| binary::read(data))?;
    let mut c = board::convert(&design);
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
    let text = "PADS does not measure silkscreen against pads, other silkscreen and the board edge, so those checks of KiCad are off";
    c.report.add(Level::Info, text);
    for kind in ["silk_over_copper", "silk_overlap", "silk_edge_clearance"] {
        out.severities.push((kind.to_owned(), Severity::Ignore));
    }
    out.rules = c.rules;
    out.rules.minimum.allow_present(&c.board);
    out.board = Some(c.board);
    out.models = c.models.into_files();
    out.report.append(c.report);
    Some(out)
}
