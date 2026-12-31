//! Areas of a board that forbid something.

use ecad_board::{Board, Keepout, Layer};
use ecad_edit::values::quoted;
use ecad_geom::{Nm, Pt, format_mm};
use ecad_sexpr::NodeId;

/// Areas to keep free in the places of these drawings, with some room around their lines. A drawing on copper only
/// counts there, one beside it on all layers of copper.
pub fn areas_of(board: &Board, shapes: &[NodeId], room: Nm) -> Vec<KeepOut> {
    let copper: Vec<Layer> = board.layers.iter().map(|l| l.layer).filter(|l| l.is_copper()).collect();
    let all = board.shapes.iter().filter(|s| shapes.contains(&s.node));
    let areas = all.flat_map(|s| {
        let own: Vec<Layer> = s.layers.iter().filter(|l| l.is_copper()).collect();
        let layers = if own.is_empty() { copper.clone() } else { own };
        let rings = crate::ends::around(&s.geometry, s.fill, s.width, room);
        rings.into_iter().map(move |corners| KeepOut { corners, layers: layers.clone(), no: KeepOut::USUAL, name: String::new() })
    });
    areas.collect()
}

/// An area where some things must not be.
#[derive(Clone, Debug)]
pub struct KeepOut {
    pub corners: Vec<Pt>,
    pub layers: Vec<Layer>,
    pub no: Keepout,
    pub name: String,
}

impl KeepOut {
    /// No tracks, vias and copper areas: what most need it for. Pads and parts may be there.
    pub const USUAL: Keepout = Keepout { tracks: true, vias: true, copper: true, pads: false, footprints: false };

    /// Writes it as in a board file. The layers get the names of the file with `Edit::layer_name`.
    pub fn text(&self, layer_name: impl Fn(Layer) -> String) -> String {
        let word = |on: bool| if on { "not_allowed" } else { "allowed" };
        let points: Vec<String> =
            self.corners.iter().map(|p| format!("(xy {} {})", format_mm(p.x), format_mm(p.y))).collect();
        let layers: Vec<String> = self.layers.iter().map(|l| quoted(&layer_name(*l))).collect();
        let name = if self.name.is_empty() { String::new() } else { format!("(name {}) ", quoted(&self.name)) };
        format!(
            "(zone (layers {}) {name}(hatch edge 0.5) (connect_pads (clearance 0)) (min_thickness 0.25) \
             (filled_areas_thickness no) (keepout (tracks {}) (vias {}) (pads {}) (copperpour {}) (footprints {})) \
             (fill (thermal_gap 0.5) (thermal_bridge_width 0.5)) (polygon (pts {})))",
            layers.join(" "),
            word(self.no.tracks),
            word(self.no.vias),
            word(self.no.pads),
            word(self.no.copper),
            word(self.no.footprints),
            points.join(" "),
        )
    }
}
