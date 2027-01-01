//! The areas as one footprint, so that they move as one and nothing takes them for a part.

use crate::Shapes;
use ecad_barcode::{Correction, Kind};
use ecad_board::{Board, Edit, EditError};
use ecad_geom::{Nm, Pt, format_mm, pt};
use ecad_poly::PolySet;
use ecad_sexpr::{Doc, NodeId};
use std::fmt::Write;

/// As a footprint file, on the front around zero. It is neither bought nor put on.
pub fn footprint(shapes: &Shapes, name: &str) -> String {
    let name = plain(name);
    let bottom = shapes.all().iter().filter(|s| !s.is_empty()).map(|s| s.bounds().max.y).max().unwrap_or(0);
    let field = |key: &str, value: &str, y: i32| {
        format!(
            "\t(property \"{key}\" \"{value}\"\n\t\t(at 0 {} 0)\n\t\t(layer \"F.Fab\")\n\t\t(hide yes)\n\t\t(effects\n\t\t\t(font\n\t\t\t\t(size 1 1)\n\t\t\t\t(thickness 0.15)\n\t\t\t)\n\t\t)\n\t)\n",
            format_mm(y)
        )
    };
    let mut out = format!("(footprint \"{name}\"\n\t(version 20241229)\n\t(generator \"falkonda\")\n\t(layer \"F.Cu\")\n");
    out += &field("Reference", "G***", bottom + 1_000_000);
    out += &field("Value", &name, bottom + 2_500_000);
    out += "\t(attr board_only exclude_from_pos_files exclude_from_bom allow_missing_courtyard)\n";
    for (set, layer) in shapes.all().into_iter().zip(["F.SilkS", "F.Cu", "F.Mask", "Edge.Cuts"]) {
        let is_edge = layer == "Edge.Cuts";
        let mut set: PolySet = set.clone();
        if !is_edge {
            // A polygon of a footprint has no holes, so they are cut open.
            set.fracture();
        }
        for p in &set.polygons {
            for ring in p.rings() {
                out += "\t(fp_poly\n\t\t(pts\n";
                for some in ring.chunks(6) {
                    out += "\t\t\t";
                    let words: Vec<String> = some.iter().map(|p| format!("(xy {} {})", format_mm(p.x), format_mm(p.y))).collect();
                    out += &words.join(" ");
                    out += "\n";
                }
                let (width, fill) = if is_edge { ("0.1", "no") } else { ("0", "yes") };
                _ = write!(out, "\t\t)\n\t\t(stroke\n\t\t\t(width {width})\n\t\t\t(type solid)\n\t\t)\n\t\t(fill {fill})\n\t\t(layer \"{layer}\")\n\t)\n");
            }
        }
    }
    out + ")\n"
}

/// Puts it on the board, on the front or as seen from the back.
pub fn add(e: &mut Edit, shapes: &Shapes, name: &str, at: Pt, is_back: bool) -> Result<NodeId, EditError> {
    let doc = Doc::parse(footprint(shapes, name)).map_err(EditError::Syntax)?;
    let node = e.add_footprint(&doc, &plain(name))?;
    if is_back {
        e.flip(&[node], Pt::default())?;
    }
    e.translate(&[node], at)?;
    Ok(node)
}

/// A code as KiCad has it since version 10: it keeps its text, so it can be changed later.
#[derive(Clone, PartialEq, Debug)]
pub struct Code {
    pub kind: Kind,
    pub text: String,
    /// With the light frame around it.
    pub width: Nm,
    /// The light cells are printed, as white print on a dark board needs it.
    pub on_dark: bool,
}

impl Code {
    /// Its areas, or `None` if this kind can't hold the text.
    pub fn shapes(&self) -> Option<Shapes> {
        crate::code(self.kind, &self.text, self.width, self.on_dark)
    }

    pub fn add(&self, e: &mut Edit, at: Pt, is_back: bool) -> Result<NodeId, EditError> {
        let frame = crate::label::Cells::of(self.kind, &self.text).ok_or_else(|| EditError::Stopped)?;
        let cell = f64::from(self.width) / frame.whole()[0];
        let [w, h] = [frame.wide as f64, frame.high as f64].map(|v| format_mm(ecad_geom::round(v * cell)));
        let [x, y] = frame.quiet.map(|v| format_mm(ecad_geom::round(v as f64 * cell)));
        let level = match self.kind {
            Kind::Qr(l) | Kind::MicroQr(l) => match l {
                Correction::Low => "L",
                Correction::Medium => "M",
                Correction::Quartile => "Q",
                Correction::High => "H",
            },
            _ => "L",
        };
        let kind = match self.kind {
            Kind::Qr(_) => "qr",
            Kind::MicroQr(_) => "microqr",
            Kind::DataMatrix => "datamatrix",
            Kind::Code128 => "code128",
            Kind::Code39 => "code39",
        };
        let layer = if is_back { "B.SilkS" } else { "F.SilkS" };
        let is_light = if self.on_dark { "yes" } else { "no" };
        let text: String = self.text.chars().filter(|c| !c.is_control()).collect::<String>().replace('\\', "\\\\").replace('"', "\\\"");
        e.add(&format!(
            "(barcode (at {} {} 0) (layer \"{layer}\") (size {w} {h}) (text \"{text}\") (text_height 1) (type {kind}) (ecc_level {level}) (hide yes) (knockout {is_light}) (margins {x} {y}))",
            format_mm(at.x),
            format_mm(at.y)
        ))
    }
}

/// The middle of the board.
pub fn middle_of(board: &Board) -> Pt {
    let edge = ecad_draft::board_edge(board);
    if edge.is_empty() { pt(100_000_000, 100_000_000) } else { pt(edge.min.x / 2 + edge.max.x / 2, edge.min.y / 2 + edge.max.y / 2) }
}

/// A name that KiCad takes. It says nothing about a library, so nobody misses one.
fn plain(name: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_control() || "\"\\:/{}".contains(c) { '_' } else { c }).collect();
    if name.trim().is_empty() { "Logo".to_owned() } else { name }
}
