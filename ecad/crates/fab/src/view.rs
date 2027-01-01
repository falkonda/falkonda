//! The board as a file for programs that help with repairs, such as OpenBoardView: parts, pins and nets, no tracks.
//! The form is BRD2, as OpenBoardView reads it. Whoever holds a probe finds a pin and its net without the design.

use crate::{by_number, unescape};
use ecad_board::{Board, Footprint, Layer, LayerSet, NetId, Pad, PadKind};
use ecad_geom::{Nm, Pt, Rect, pt};
use std::collections::BTreeSet;
use std::fmt::Write;

/// The first line. Programs skip all that stands before the outline.
pub const VIEW_MARK: &str = "Falkonda board view";
/// A thousandth of an inch, the unit of these files.
const MIL: f64 = 25_400.0;

/// The outline may be off by this much where it bends.
const ERROR: Nm = 20_000;

/// The text of the file, and how many parts are in it.
pub fn board_view(board: &Board) -> (String, usize) {
    let outline = ecad_shape::closed::board_area(board, ERROR).area;
    let parts: Vec<(&Footprint, Vec<&Pad>)> = board.footprints.iter().map(|f| (f, pins(f))).filter(|p| !p.1.is_empty()).collect();
    // Without an outline it is the box round all pins.
    let largest = outline.rings().max_by_key(|r| {
        let b = Rect::of(r.iter().copied());
        i64::from(b.max.x - b.min.x) * i64::from(b.max.y - b.min.y) / 1_000_000
    });
    let mut ring: Vec<Pt> = largest.map(|r| r.to_vec()).unwrap_or_default();
    if ring.is_empty() {
        let all = Rect::of(parts.iter().flat_map(|p| &p.1).map(|p| p.position)).grown(2_000_000);
        ring = if parts.is_empty() { Vec::new() } else { vec![all.min, pt(all.max.x, all.min.y), all.max, pt(all.min.x, all.max.y)] };
    }
    ring.extend(ring.first().copied());
    let edge = if ring.is_empty() { Rect::of([Pt::default()]) } else { Rect::of(ring.iter().copied()) };
    let mil = |v: Nm| (f64::from(v) / MIL).round() as i64;
    let (w, h) = (mil(edge.max.x - edge.min.x), mil(edge.max.y - edge.min.y));
    let x = |p: Pt| mil(p.x - edge.min.x);
    // From the front upwards, and from the back downwards.
    let y = |p: Pt, is_front: bool| if is_front { h - mil(p.y - edge.min.y) } else { mil(p.y - edge.min.y) };

    let mut out = format!("{VIEW_MARK}\n\nBRDOUT: {} {w} {h}\n", ring.len());
    ring.iter().for_each(|p| _ = writeln!(out, "{} {}", x(*p).clamp(0, w), y(*p, true).clamp(0, h)));
    let nets: BTreeSet<NetId> = parts.iter().flat_map(|p| &p.1).map(|p| p.net).filter(|n| *n != NetId::NONE).collect();
    _ = writeln!(out, "\nNETS: {}", nets.len());
    nets.iter().for_each(|n| _ = writeln!(out, "{} {}", n.0, word(&unescape(&board.nets[n.0 as usize]))));
    _ = writeln!(out, "\nPARTS: {}", parts.len());
    let mut first = 0;
    for (f, pins) in &parts {
        let is_front = f.side != Layer::B_CU;
        let r = Rect::of(pins.iter().map(|p| p.position));
        let (a, b) = (pt(r.min.x, r.min.y), pt(r.max.x, r.max.y));
        _ = writeln!(out, "{} {} {} {} {} {first} {}", word(f.reference()), x(a), y(a, is_front), x(b), y(b, is_front), if is_front { 1 } else { 2 });
        first += pins.len();
    }
    _ = writeln!(out, "\nPINS: {first}");
    for p in parts.iter().flat_map(|p| &p.1) {
        let side = match (p.layers.contains(Layer::F_CU), p.layers.contains(Layer::B_CU)) {
            (true, false) => 1,
            (false, true) => 2,
            _ => 0,
        };
        let net = if p.net == NetId::NONE { 0 } else { p.net.0 };
        _ = writeln!(out, "{} {} {net} {side}", x(p.position), y(p.position, side == 1));
    }
    out.push_str("\nNAILS: 0\n");
    (out, parts.len())
}

/// In the order of their numbers, because such files only count them.
fn pins(f: &Footprint) -> Vec<&Pad> {
    let copper = |l: &LayerSet| l.contains(Layer::F_CU) || l.contains(Layer::B_CU);
    let mut all: Vec<&Pad> = f.pads.iter().filter(|p| p.kind != PadKind::Mechanical && copper(&p.layers) && !(p.number.is_empty() && p.net == NetId::NONE)).collect();
    all.sort_by(|a, b| by_number(&a.number, &b.number));
    all
}

/// A name ends at the first space there.
fn word(name: &str) -> String {
    let word: String = name.chars().map(|c| if c.is_whitespace() || c.is_control() { '_' } else { c }).collect();
    if word.is_empty() { "?".to_owned() } else { word }
}
