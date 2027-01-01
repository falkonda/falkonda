//! 3D models that belong to no part: a screw, a cable, a display, a finger. In the file each is a footprint without
//! pads that holds its own model, so that every KiCad since 9 shows it, and no list of parts and no machine sees it.

use ecad_say::{Said, say};
use crate::Place;
use ecad_board::{Board, Edit, EditError, Footprint, Layer};
use ecad_edit::values::{quoted, set_value};
use ecad_geom::{Pt, format_mm};
use ecad_sexpr::{Doc, NodeId};
use ecad_solid::{Fineness, Solid};

const NAME: &str = "Model_";
/// The field that holds the box of the model as its file has it, in millimetres.
const BOX: &str = "Model box";

/// Whether a file has the ending of a 3D model that KiCad reads too.
pub fn is_model(path: &std::path::Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    ["step", "stp", "stpz", "step.gz", "stp.gz", "wrl", "wrz"].iter().any(|e| name.ends_with(&format!(".{e}")))
}

/// Where the model of such a footprint stands, seen from the board side that it is on.
#[derive(Clone, PartialEq, Debug)]
pub struct Loose {
    /// How far its lowest point is above the board, in millimetres. Below zero it goes into the board.
    pub rise: f64,
    /// Turned around x and y, in degrees. Around z the footprint itself is turned.
    pub turn: [f64; 2],
    /// The box around the model in its own file.
    around: [[f32; 3]; 2],
}

impl Loose {
    /// Reads a file such as a STEP to know how large it is. This can take seconds.
    pub fn read(name: &str, bytes: &[u8]) -> Result<Loose, Said> {
        let solid: Solid = ecad_solid::read(name, bytes, Fineness::default()).map_err(|e| Said::known(e.to_string()))?;
        let around = solid.bounds().ok_or_else(|| say!("there is no body in it"))?;
        Ok(Loose { rise: 0.0, turn: [0.0; 2], around })
    }

    /// Length, width and height as it stands now, in millimetres.
    pub fn size(&self) -> [f64; 3] {
        let [a, b] = self.turned();
        std::array::from_fn(|i| f64::from(b[i] - a[i]))
    }

    /// The box around it once it is turned, before it is moved into its place.
    fn turned(&self) -> [[f32; 3]; 2] {
        // KiCad counts these angles the other way round.
        let place = Place::turn(1, -self.turn[1]).after(&Place::turn(0, -self.turn[0]));
        let mut out = [[f32::MAX; 3], [f32::MIN; 3]];
        for corner in 0..8 {
            let p = place.point(std::array::from_fn(|i| self.around[corner >> i & 1][i]));
            for (i, v) in p.into_iter().enumerate() {
                out[0][i] = out[0][i].min(v);
                out[1][i] = out[1][i].max(v);
            }
        }
        out
    }

    /// What moves its middle to the place of the footprint and its lowest point to its height.
    fn offset(&self) -> [f64; 3] {
        let [a, b] = self.turned().map(|p| p.map(f64::from));
        [-(a[0] + b[0]) / 2.0, -(a[1] + b[1]) / 2.0, self.rise - a[2]]
    }

    /// Puts it on the board with everything it needs in the file.
    pub fn add(&self, e: &mut Edit, name: &str, bytes: &[u8], at: Pt, side: Layer) -> Result<NodeId, EditError> {
        let is_front = side != Layer::B_CU;
        let fab = quoted(&e.layer_name(if is_front { Layer::F_FAB } else { Layer::B_FAB }));
        let name = name.replace(['"', '\\', ':', '/'], "_");
        let plain = name.rsplit_once('.').map_or(name.as_str(), |n| n.0);
        let mirror = if is_front { "" } else { " (justify mirror)" };
        let words = format!("(at 0 0 0) (layer {fab}) (hide yes) (effects (font (size 1 1) (thickness 0.15)){mirror})");
        let field = |k: &str, v: &str| format!("(property {} {} {words})", quoted(k), quoted(v));
        let number = |v: f32| format!("{}", (f64::from(v) * 1e4).round() / 1e4);
        let around: Vec<String> = self.around.iter().flatten().map(|v| number(*v)).collect();
        let text = format!(
            "(footprint {} (layer {}) (at {} {}) (descr {}) {} {} {} \
             (attr board_only exclude_from_pos_files exclude_from_bom allow_missing_courtyard) \
             (fp_rect (start {}) (end {}) (stroke (width 0.1) (type dash)) (fill no) (layer {fab})) \
             (embedded_files {}) (model {} (offset (xyz {})) (scale (xyz 1 1 1)) (rotate (xyz {}))))",
            quoted(&format!("{NAME}{plain}")),
            quoted(&e.layer_name(side)),
            format_mm(at.x),
            format_mm(at.y),
            quoted(&format!("3D model {name}, no part of the circuit")),
            field("Reference", ""),
            field("Value", plain),
            field(BOX, &around.join(" ")),
            self.corner(-0.5),
            self.corner(0.5),
            ecad_project::embed_model(&name, bytes),
            quoted(&format!("kicad-embed://{name}")),
            three(self.offset()),
            self.angles(),
        );
        e.add(&text)
    }

    fn corner(&self, k: f64) -> String {
        let [x, y, _] = self.size();
        // A flat sheet still has to be seen and clicked.
        let mm = |v: f64| format!("{:.3}", v.max(0.2) * k);
        format!("{} {}", mm(x), mm(y))
    }

    fn angles(&self) -> String {
        three([self.turn[0], self.turn[1], 0.0])
    }

    /// The model that a footprint is, if it is nothing else.
    pub fn of(board: &Board, f: &Footprint) -> Option<Loose> {
        if !f.pads.is_empty() || !f.lib_id.starts_with(NAME) || !f.has_attribute("board_only") {
            return None;
        }
        let numbers = |text: &str| -> Option<Vec<f64>> { text.split(' ').map(|v| v.parse().ok()).collect() };
        let around = numbers(f.field(BOX)?)?;
        let [a, b, c, d, e, g] = around[..] else { return None };
        let around = [[a, b, c], [d, e, g]].map(|p| p.map(|v| v as f32));
        let doc = &board.doc;
        let model = doc.find(f.node, "model")?;
        let vector = |name| -> Option<[f64; 3]> {
            let xyz = doc.find(doc.find(model, name)?, "xyz")?;
            let one = |i| doc.raw(doc.arg(xyz, i)?).parse().ok();
            Some([one(0)?, one(1)?, one(2)?])
        };
        let [x, y, _] = vector("rotate")?;
        let mut out = Loose { rise: 0.0, turn: [x, y], around };
        let rise = vector("offset")?[2] - out.offset()[2];
        // The file has four digits.
        out.rise = (rise * 1e3).round() / 1e3 + 0.0;
        Some(out)
    }

    /// Makes this footprint stand like this.
    pub fn apply(&self, e: &mut Edit, node: NodeId) -> Result<(), EditError> {
        e.change(node, |doc: &mut Doc| {
            if let Some(model) = doc.find(node, "model") {
                set_value(doc, model, "offset", &format!("(xyz {})", three(self.offset())))?;
                set_value(doc, model, "rotate", &format!("(xyz {})", self.angles()))?;
            }
            if let Some(edge) = doc.find(node, "fp_rect") {
                set_value(doc, edge, "start", &self.corner(-0.5))?;
                set_value(doc, edge, "end", &self.corner(0.5))?;
            }
            Ok(())
        })?
    }
}

fn three(v: [f64; 3]) -> String {
    v.map(|v| format!("{}", (v * 1e4).round() / 1e4 + 0.0)).join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Finder, Space};
    use ecad_geom::pt;

    /// A tetrahedron in a file whose zero point lies far away.
    const STL: &str = "solid t\nfacet normal 0 0 -1\nouter loop\nvertex 10 0 5\nvertex 10 4 5\nvertex 12 0 5\nendloop\nendfacet\n\
        facet normal 0 0 1\nouter loop\nvertex 10 0 5\nvertex 12 0 5\nvertex 10 0 8\nendloop\nendfacet\nendsolid t\n";

    #[test]
    fn a_model_stands_on_the_board_whatever_its_file_says() {
        let around = [[10.0, 0.0, 5.0], [12.0, 4.0, 8.0]];
        let mut loose = Loose { rise: 0.0, turn: [0.0; 2], around };
        assert_eq!((loose.size(), loose.offset()), ([2.0, 4.0, 3.0], [-11.0, -2.0, -5.0]));
        let text = "(kicad_pcb (version 20250114) (generator \"t\") (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) \
            (35 \"F.Fab\" user)) (net 0 \"\") (gr_rect (start 0 0) (end 20 20) (stroke (width 0.1) (type solid)) (layer \"Edge.Cuts\")))";
        let mut b = Board::parse(text).unwrap();
        b.edit("Model", |e| loose.add(e, "a \"b\".step", STL.as_bytes(), pt(5_000_000, 5_000_000), Layer::F_CU)).unwrap();
        assert_eq!(Loose::of(&b, &b.footprints[0]), Some(loose.clone()));
        (loose.rise, loose.turn) = (1.5, [90.0, 0.0]);
        let node = b.footprints[0].node;
        b.edit("Turn", |e| loose.apply(e, node)).unwrap();
        assert_eq!(Loose::of(&b, &b.footprints[0]), Some(loose.clone()));
        assert!(loose.size().iter().zip([2.0, 3.0, 4.0]).all(|(a, b)| (a - b).abs() < 1e-5), "{:?}", loose.size());
        // In space its middle is over the place of the footprint, and its lowest corner 1.5 mm over the board.
        let space = Space::new(&b, &mut Finder::default());
        let place = space.parts[0].place;
        let all: Vec<[f32; 3]> = (0..8).map(|c| place.point(std::array::from_fn(|i| around[c >> i & 1][i]))).collect();
        let range = |i: usize| all.iter().fold((f32::MAX, f32::MIN), |r, p| (r.0.min(p[i]), r.1.max(p[i])));
        let near = |(a, b): (f32, f32), c: f32, d: f32| assert!((a - c).abs() < 1e-3 && (b - d).abs() < 1e-3, "{a} {b}");
        near(range(0), -6.0, -4.0);
        near(range(1), 3.5, 6.5);
        near(range(2), 0.8 + 1.5, 0.8 + 5.5);
        assert!(!space.parts[0].source.is_none());
    }
}
