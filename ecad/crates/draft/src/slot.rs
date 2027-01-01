//! Slots: long holes through the board, milled by the factory. They are holes of a small part of their own, as only
//! those reach the drill files, the drill map and the drawing.

use ecad_say::word;
use ecad_board::{Board, Edit, EditError, Footprint, Layer, PadKind};
use ecad_edit::values::quoted;
use ecad_geom::{Nm, Pt, Vec2, format_mm};
use ecad_sexpr::NodeId;

/// Mills narrower than this are rare and break.
pub const NARROW: Nm = 800_000;
/// What factories need of copper around a slot with metal inside.
pub const COLLAR: Nm = 300_000;

const NAME: &str = "Slot_";

/// A long hole through the board.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Slot {
    /// The middle of the mill where it goes in and where it comes out.
    pub ends: [Pt; 2],
    pub width: Nm,
    /// Metal inside, joined to this net.
    pub plated: Option<String>,
}

impl Slot {
    /// Puts it on the board.
    pub fn add(&self, e: &mut Edit) -> Result<NodeId, EditError> {
        let text = self.text(|l| e.layer_name(l));
        let node = e.add(&text)?;
        if let Some(net) = &self.plated {
            let pad = e.refresh().footprints.iter().find(|f| f.node == node).map(|f| f.pads[0].node);
            e.set_net(pad.ok_or(EditError::NotAnItem(node))?, net)?;
        }
        Ok(node)
    }

    /// The slot that a part of a board is, if it is nothing else.
    pub fn of(board: &Board, f: &Footprint) -> Option<Slot> {
        let [pad] = f.pads.as_slice() else { return None };
        let hole = pad.drill.as_ref().filter(|d| d.slot)?;
        if !f.has_attribute("board_only") || !f.lib_id.starts_with(NAME) {
            return None;
        }
        let half = Vec2::new(f64::from(hole.size.x - hole.size.y) / 2.0, 0.0);
        let (s, c) = pad.angle.0.to_radians().sin_cos();
        // Angles of a file turn to the left while y goes down.
        let way = Vec2::new(half.x * c, -half.x * s);
        let at = pad.position.vec();
        let net = (pad.kind == PadKind::ThroughHole).then(|| board.nets[pad.net.0 as usize].clone());
        Some(Slot { ends: [(at - way).round(), (at + way).round()], width: hole.size.y, plated: net })
    }

    /// As in a board file, but without its net. The layers get the names of the file with `Edit::layer_name`.
    pub fn text(&self, layer_name: impl Fn(Layer) -> String) -> String {
        let [a, b] = self.ends.map(Pt::vec);
        let middle = (a + b).scaled(0.5).round();
        let way = b - a;
        let long = format_mm(((way.length() + f64::from(self.width)) / 1e3).round() as Nm * 1_000);
        let wide = format_mm(self.width);
        let angle = (-way.y).atan2(way.x).to_degrees().rem_euclid(180.0);
        let (about, pad) = match &self.plated {
            None => {
                let size = format!("(size {long} {wide})");
                (word!("Slot"), format!("(pad \"\" np_thru_hole oval (at 0 0 {angle:.4}) {size} (drill oval {long} {wide}) (layers \"*.Cu\" \"*.Mask\"))"))
            }
            Some(_) => {
                let more = |v: f64| format_mm(((v + 2.0 * f64::from(COLLAR)) / 1e3).round() as Nm * 1_000);
                let size = format!("(size {} {})", more(way.length() + f64::from(self.width)), more(f64::from(self.width)));
                (word!("Plated slot"), format!(
                    "(pad \"1\" thru_hole oval (at 0 0 {angle:.4}) {size} (drill oval {long} {wide}) (layers \"*.Cu\" \"*.Mask\") \
                     (remove_unused_layers no))"
                ))
            }
        };
        let fab = quoted(&layer_name(Layer::F_FAB));
        let words = format!("(at 0 0 0) (layer {fab}) (hide yes) (effects (font (size 1 1) (thickness 0.15)))");
        format!(
            "(footprint \"{NAME}{long}x{wide}mm\" (layer {}) (at {} {}) (descr \"{about} of {long} x {wide} mm\") \
             (property \"Reference\" \"\" {words}) (property \"Value\" \"{about}\" {words}) \
             (attr board_only exclude_from_pos_files exclude_from_bom allow_missing_courtyard) {pad})",
            quoted(&layer_name(Layer::F_CU)),
            format_mm(middle.x),
            format_mm(middle.y),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_geom::pt;

    #[test]
    fn a_slot_is_a_hole_of_its_length_and_may_carry_a_net() {
        let text = "(kicad_pcb (version 20241229) (generator \"t\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (35 \"F.Fab\" user)) (net 0 \"\") (net 1 \"GND\"))";
        let mut b = Board::parse(text).unwrap();
        for plated in [None, Some("GND".to_owned())] {
            let slot = Slot { ends: [pt(10_000_000, 10_000_000), pt(13_000_000, 14_000_000)], width: 1_000_000, plated };
            b.edit("Slot", |e| slot.add(e)).unwrap();
        }
        for (f, plated) in b.footprints.iter().zip([None, Some("GND".to_owned())]) {
            let slot = Slot::of(&b, f).unwrap();
            // The file has four digits for the angle.
            let there = |p: Pt| slot.ends.iter().any(|e| (e.x - p.x).abs() < 9 && (e.y - p.y).abs() < 9);
            assert!(there(pt(10_000_000, 10_000_000)) && there(pt(13_000_000, 14_000_000)), "{slot:?}");
            assert_eq!((slot.width, slot.plated), (1_000_000, plated));
        }
        let [free, plated] = [&b.footprints[0], &b.footprints[1]];
        assert!(free.has_attribute("board_only") && free.pads[0].kind == PadKind::Mechanical);
        assert_eq!(free.pads[0].drill.as_ref().unwrap().size, pt(6_000_000, 1_000_000));
        assert_eq!(free.transform.translate, pt(11_500_000, 12_000_000));
        assert!((free.pads[0].angle.0 - 126.8699).abs() < 0.001, "{:?}", free.pads[0].angle);
        assert_eq!(b.nets[plated.pads[0].net.0 as usize], "GND");
        assert_eq!(plated.pads[0].kind, PadKind::ThroughHole);
    }
}
