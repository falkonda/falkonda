//! Puts new spots on the board, and lists all needles for whoever builds the frame.

use ecad_say::word;
use crate::{On, Plan};
use ecad_board::{Board, Edit, EditError, Layer};
use ecad_geom::{Pt, format_mm};
use std::collections::HashSet;
use std::fmt::Write;

/// What the undo list calls it.
pub const LABEL: &str = word!("Add places for test probes");

/// Names for new spots, `TP1` and on, that are not taken.
fn names(board: &Board) -> impl Iterator<Item = String> + use<> {
    let taken: HashSet<String> = board.footprints.iter().map(|f| f.reference().to_owned()).collect();
    (1..).map(|i| format!("TP{i}")).filter(move |n| !taken.contains(n))
}

/// Puts the new spots of a plan on the board, as one step that can be undone. They are parts of the board alone: no
/// symbol stands for them, nobody buys them and no machine places them. Areas have to be poured again.
pub fn add(board: &mut Board, plan: &Plan) -> Result<usize, EditError> {
    board.edit(LABEL, |e| put(e, plan))
}

/// The same as a part of a step. Gives how many there are.
pub fn put(e: &mut Edit, plan: &Plan) -> Result<usize, EditError> {
    let mut names = names(e.board());
    let new: Vec<_> = plan.probes.iter().filter_map(|p| if let On::New(n) = &p.on { Some((p, *n)) } else { None }).collect();
    if new.is_empty() {
        return Ok(0);
    }
    for (p, new) in &new {
        let net = e.board().nets[p.net.0 as usize].clone();
        let side = if p.side == Layer::B_CU { 'B' } else { 'F' };
        let (d, x, y) = (format_mm(p.wide), format_mm(p.at.x), format_mm(p.at.y));
        let name = names.next().unwrap_or_default();
        let mirror = if side == 'B' { " (justify mirror)" } else { "" };
        let font = format!("(effects (font (size 1 1) (thickness 0.15)){mirror})");
        let node = e.add(&format!(
            "(footprint \"TestPoint_Pad_D{d}mm\" (layer \"{side}.Cu\") (at {x} {y}) \
             (attr board_only exclude_from_pos_files exclude_from_bom allow_missing_courtyard) \
             (property \"Reference\" \"{name}\" (at 0 0 0) (layer \"{side}.Fab\") (hide yes) {font}) \
             (property \"Value\" \"Test probe\" (at 0 0 0) (layer \"{side}.Fab\") (hide yes) {font}) \
             (pad \"1\" smd circle (at 0 0) (size {d} {d}) (property pad_prop_testpoint) (layers \"{side}.Cu\" \"{side}.Mask\")))"
        ))?;
        let pad = e.refresh().footprints.iter().find(|f| f.node == node).and_then(|f| f.pads.first()).map(|p| p.node);
        e.set_net(pad.ok_or(EditError::NotAnItem(node))?, &net)?;
        if let Some((wide, drill)) = new.via {
            let [wide, drill] = [wide, drill].map(format_mm);
            let (front, back) = (e.layer_name(Layer::F_CU), e.layer_name(Layer::B_CU));
            let node = e.add(&format!("(via (at {x} {y}) (size {wide}) (drill {drill}) (layers \"{front}\" \"{back}\"))"))?;
            e.set_net(node, &net)?;
        }
        if let Some(([a, b], wide, layer)) = new.track {
            let [ax, ay, bx, by, w] = [a.x, a.y, b.x, b.y, wide].map(format_mm);
            let node = e.add(&format!(
                "(segment (start {ax} {ay}) (end {bx} {by}) (width {w}) (layer \"{}\"))",
                e.layer_name(layer)
            ))?;
            e.set_net(node, &net)?;
        }
    }
    Ok(new.len())
}

/// All needles as a table (CSV), measured from the same origin as the other files of the factory, y going up.
pub fn list(board: &Board, plan: &Plan, origin: Pt) -> String {
    let mut out = "Net,X (mm),Y (mm),Side,On,Width (mm),Needle\n".to_owned();
    let quoted = |s: &str| match s.contains([',', '"', '\n']) {
        true => format!("\"{}\"", s.replace('"', "\"\"")),
        false => s.to_owned(),
    };
    let mut names = names(board);
    for p in &plan.probes {
        let on = match &p.on {
            On::Spot(part) | On::Pin(part) => part.clone(),
            On::Via => "via".to_owned(),
            On::New(_) => names.next().unwrap_or_default(),
        };
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{}",
            quoted(&board.nets[p.net.0 as usize]),
            format_mm(p.at.x - origin.x),
            format_mm(origin.y - p.at.y),
            if p.side == Layer::B_CU { "back" } else { "front" },
            quoted(&on),
            format_mm(p.wide),
            p.needle.map_or("", |n| n.word()),
        );
    }
    out
}
