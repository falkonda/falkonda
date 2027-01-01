//! The coil as a footprint.

use crate::draw::Piece;
use crate::{DRILL, Winding};
use ecad_board::{Edit, EditError};
use ecad_geom::{Nm, Pt, format_mm, round};
use ecad_sexpr::{Doc, NodeId};
use std::fmt::Write;

impl Winding {
    /// A name that says what it is, such as `Coil_Round_D20mm_N8x2_W0.2mm_G0.2mm`.
    pub fn name(&self) -> String {
        let sides = if self.both { "x2" } else { "" };
        let [outer, width, gap] = [self.outer, self.width, self.gap].map(format_mm);
        format!("Coil_{:?}_D{outer}mm_N{}{sides}_W{width}mm_G{gap}mm", self.form, self.halves() as f64 / 2.0)
    }

    /// From edge to edge with its ends: left, upper, right and lower edge.
    fn room(&self) -> [Nm; 4] {
        let half = self.outer / 2;
        let end = self.way().pads[0];
        let pad = self.pad() / 2;
        let low = half.max(end.y + pad);
        [(end.x - pad).min(-half), if self.both { -low } else { -half }, half, low]
    }

    /// A footprint file. `value` is printed nowhere and only kept, such as `1.5uH`.
    pub fn footprint(&self, value: &str) -> String {
        self.file(value, false)
    }

    /// `is_extra` if no schematic knows of it.
    fn file(&self, value: &str, is_extra: bool) -> String {
        let way = self.way();
        let point = |p: [f64; 2]| format!("{} {}", format_mm(round(p[0])), format_mm(round(p[1])));
        let [l, t, r, b] = self.room();
        let mut out = format!("(footprint \"{}\"\n\t(version 20241229)\n\t(generator \"falkonda\")\n\t(layer \"F.Cu\")\n", self.name());
        out += "\t(descr \"Coil of tracks\")\n\t(tags \"coil inductor winding\")\n";
        let font = "(effects (font (size 1 1) (thickness 0.15)))";
        let value: String = value.chars().filter(|c| !matches!(c, '"' | '\\') && !c.is_control()).collect();
        _ = writeln!(out, "\t(property \"Reference\" \"L**\" (at 0 {} 0) (layer \"F.SilkS\") {font})", format_mm(t - 1_200_000));
        _ = writeln!(out, "\t(property \"Value\" \"{value}\" (at 0 {} 0) (layer \"F.Fab\") {font})", format_mm(b + 1_500_000));
        out += if is_extra { "\t(attr board_only exclude_from_pos_files exclude_from_bom)\n" } else { "\t(attr exclude_from_pos_files exclude_from_bom)\n" };
        // Its copper joins the pads, which are different nets.
        out += if self.both { "\t(net_tie_pad_groups \"1, 2, 3\")\n" } else { "\t(net_tie_pad_groups \"1, 2\")\n" };
        for (pieces, layer) in [(&way.front, "F.Cu"), (&way.back, "B.Cu")] {
            for p in pieces {
                let ends = match *p {
                    Piece::Line(a, b) => format!("fp_line (start {}) (end {})", point(a), point(b)),
                    Piece::Half(a, m, b) => format!("fp_arc (start {}) (mid {}) (end {})", point(a), point(m), point(b)),
                };
                _ = writeln!(out, "\t({ends} (stroke (width {}) (type solid)) (layer \"{layer}\"))", format_mm(self.width));
            }
        }
        let sides: &[&str] = if self.both { &["F.CrtYd", "B.CrtYd"] } else { &["F.CrtYd"] };
        let [cl, ct, cr, cb] = [l - 250_000, t - 250_000, r + 250_000, b + 250_000].map(format_mm);
        for layer in sides {
            _ = writeln!(out, "\t(fp_rect (start {cl} {ct}) (end {cr} {cb}) (stroke (width 0.05) (type solid)) (fill no) (layer \"{layer}\"))");
        }
        let (pad, via) = (format_mm(self.pad()), format_mm(self.via()));
        let flat = |number: u32, at: Pt, layer: &str| {
            format!("\t(pad \"{number}\" smd roundrect (at {} {}) (size {pad} {pad}) (layers \"{layer}\") (roundrect_rratio 0.25))\n", format_mm(at.x), format_mm(at.y))
        };
        let through = |number: u32, at: Pt| {
            let place = format!("(at {} {}) (size {via} {via}) (drill {})", format_mm(at.x), format_mm(at.y), format_mm(DRILL));
            format!("\t(pad \"{number}\" thru_hole circle {place} (layers \"*.Cu\") (remove_unused_layers no))\n")
        };
        out += &flat(1, way.pads[0], "F.Cu");
        match way.middle {
            Some(middle) => {
                out += &flat(2, way.pads[1], "B.Cu");
                out += &through(3, middle);
            }
            None => out += &through(2, way.pads[1]),
        }
        // Ground below a coil takes its field away, so copper areas keep out of it.
        let edge = self.outer / 2 + self.gap.max(500_000);
        let e = format_mm(edge);
        out += "\t(zone\n\t\t(layers \"*.Cu\")\n\t\t(name \"Coil\")\n\t\t(hatch edge 0.5)\n\t\t(connect_pads (clearance 0))\n\t\t(min_thickness 0.25)\n";
        out += "\t\t(keepout (tracks allowed) (vias allowed) (pads allowed) (copperpour not_allowed) (footprints allowed))\n";
        out += "\t\t(placement (enabled no) (sheetname \"\"))\n\t\t(fill (thermal_gap 0.5) (thermal_bridge_width 0.5))\n";
        _ = writeln!(out, "\t\t(polygon (pts (xy -{e} -{e}) (xy {e} -{e}) (xy {e} {e}) (xy -{e} {e})))\n\t)\n)");
        out
    }
}

/// Puts the coil on the board, with its middle at `at`. In the place of `old`, if there is one, it takes over its name and
/// its nets.
pub fn add(e: &mut Edit, coil: &Winding, value: &str, at: Pt, old: Option<NodeId>) -> Result<NodeId, EditError> {
    let doc = Doc::parse(coil.file(value, old.is_none())).map_err(EditError::Syntax)?;
    if let Some(old) = old {
        return e.replace_footprint(old, &doc, &coil.name());
    }
    let node = e.add_footprint(&doc, &coil.name())?;
    e.translate(&[node], at)?;
    Ok(node)
}
