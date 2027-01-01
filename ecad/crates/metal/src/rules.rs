//! What keeps copper and holes away from the metal, in words that KiCad reads too.

use crate::Metal;
use ecad_board::{Beside, Board, Edit, EditError, Keepout, Layer};
use ecad_draft::KeepOut;
use ecad_geom::{MM, Nm, pt};
use ecad_shape::closed::board_area;
use std::io;
use std::path::Path;

/// The name of the area over the back. KiCad shows it with what it finds there.
pub const AREA: &str = "Aluminium: no copper and no vias here";
/// So far copper stays from holes, in nanometres, as the metal lies bare there. Factories ask for less: 0.3 mm at a
/// milled edge, 0.5 at a cut one and 0.2 at holes (leiton.de/technology-alu-printed-circuits.html, read in December
/// 2026). But a burr or a drop of solder has to have no way over.
pub const METAL_GAP: Nm = 500_000;
/// And so far from the edge, where a case or a screwed ring may touch it. Lamps that are sold keep 0.8 to 1.6 mm.
pub const EDGE_GAP: Nm = 800_000;
/// A screw presses its head on the mask, which is thin and gets scratched. So a hole of at least the first size, in
/// millimetres, gets so much room around it: for M2.5, M3 and M4 with a washer (DIN 125).
pub const HEADS: [(f64, f64); 3] = [(2.6, 1.7), (3.1, 1.9), (4.2, 2.4)];
/// The smallest hole of PCBWay, 0.8 mm; JLCPCB drills from 0.65.
pub const HOLE: Nm = 800_000;

const MARKS: [&str; 2] =
    ["# Falkonda: rules for the board on aluminium, written anew each time", "# Falkonda: end of the rules for aluminium"];
/// All our rules begin with this.
pub(crate) const OWN: &str = "Aluminium: ";

fn mm(v: Nm) -> f64 {
    f64::from(v) / f64::from(MM)
}

pub(crate) fn rules() -> String {
    let heads = HEADS.map(|(hole, room)| {
        let is = format!("A.Pad_Type == 'NPTH, mechanical' && A.Hole_Size_X >= {hole}mm");
        format!("(rule \"{OWN}room for the head of a screw from {hole} mm\"\n  (condition \"{is}\")\n  (constraint hole_clearance (min {room}mm)))\n")
    });
    format!(
        "# The metal lies bare in every hole and at the edge\n\
         (rule \"{OWN}no legs and no plated holes\"\n  (condition \"A.Pad_Type == 'Through-hole'\")\n  (constraint disallow pad))\n\
         (rule \"{OWN}copper away from the edge\"\n  (constraint edge_clearance (min {edge}mm)))\n\
         (rule \"{OWN}copper away from holes\"\n  (constraint hole_clearance (min {gap}mm)))\n\
         {heads}\
         (rule \"{OWN}holes that can be drilled\"\n  (constraint hole_size (min {hole}mm)))\n",
        gap = mm(METAL_GAP),
        edge = mm(EDGE_GAP),
        heads = heads.concat(),
        hole = mm(HOLE),
    )
}

fn block(board: &Board, old: Option<&str>) -> Option<String> {
    let own = if Metal::of(board).is_some() { rules() } else { String::new() };
    ecad_classes::set_block(old, MARKS, &own)
}

/// Lets a board go by these rules without writing any file, until [`keep`] writes them.
pub fn try_on(board: &mut Board) {
    let old = match &board.beside.rules {
        Some(text) => Some(text.to_string()),
        None if board.path.as_os_str().is_empty() => None,
        None => std::fs::read_to_string(board.path.with_extension("kicad_dru")).ok(),
    };
    let rules = block(board, old.as_deref()).or(old);
    board.beside = Beside { rules: rules.map(Into::into), ..board.beside.clone() };
}

/// Writes the rules to the file next to a board, which is to be that of `path`, or takes them out if there is no
/// metal any more.
pub fn keep(board: &Board, path: &Path) -> io::Result<()> {
    let file = path.with_extension("kicad_dru");
    let old = match std::fs::read_to_string(&file) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let new = block(board, old.as_deref()).filter(|new| Some(new) != old.as_ref());
    new.map_or(Ok(()), |new| std::fs::write(file, new))
}

/// Puts the area over the back, as large as the board is now, or takes it away if there is no metal any more. Says
/// whether anything changed. To be called once the board has its outline, and after that has changed.
pub fn settle(e: &mut Edit) -> Result<bool, EditError> {
    let board = e.refresh();
    let old: Vec<_> = board.zones.iter().filter(|z| z.keepout.is_some() && z.name == AREA).collect();
    let bounds = board_area(board, 10_000).area.bounds();
    let is_metal = Metal::of(board).is_some() && !bounds.is_empty();
    let r = if is_metal { bounds.grown(MM) } else { bounds };
    let corners = vec![r.min, pt(r.max.x, r.min.y), r.max, pt(r.min.x, r.max.y)];
    let is_right = |z: &&ecad_board::Zone| ecad_geom::Rect::of(z.outline.iter().flat_map(|c| c.flat(5_000.0))) == r;
    match &old[..] {
        [] if !is_metal => return Ok(false),
        [z] if is_metal && is_right(z) => return Ok(false),
        _ => {}
    }
    let gone: Vec<_> = old.iter().map(|z| z.node).collect();
    if !gone.is_empty() {
        e.delete(&gone)?;
    }
    if is_metal {
        let no = Keepout { tracks: true, vias: true, copper: true, pads: false, footprints: false };
        let area = KeepOut { corners, layers: vec![Layer::B_CU], no, name: AREA.to_owned() };
        let text = area.text(|l| e.layer_name(l));
        e.add(&text)?;
    }
    Ok(true)
}
