//! Boards on a sheet of aluminium: one layer of copper, a thin insulation that passes heat on, and metal behind it.
//!
//! The list of materials of a board says that it is one, so nothing else has to be kept, and KiCad reads it too.
//! [`Metal::of`] reads it, [`make`] writes it. What must not be there is held back in two ways that KiCad knows as
//! well: [`settle`] puts an area over the back that forbids copper and vias, and [`keep`] writes rules for holes and
//! edges next to the board. [`check`] looks for all of it by itself, also where nobody wrote these.
//!
//! It never says that such a board is safe. Only a tenth of a millimetre lies between the copper and the metal.

mod check;
mod make;
mod rules;

pub use ecad_board::is_aluminium;
pub use check::{Fault, Kind, check, warnings};
pub use make::{make, unmake};
pub use rules::{AREA, HOLE, METAL_GAP, keep, settle, try_on};

pub use ecad_board::conducts;
use ecad_board::{Board, Layer};

/// What a board on metal is made of. Lengths are in millimetres.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Metal {
    /// Of the whole board, as it is ordered.
    pub thickness: f64,
    /// The copper on the front.
    pub copper: f64,
    /// Between the copper and the metal.
    pub insulation: f64,
    /// How well the insulation passes heat on, in watts for each metre and degree.
    pub conducts: f64,
}

impl Default for Metal {
    /// What JLCPCB and PCBWay both make. JLCPCB does not say how thick its insulation is; 0.1 mm is usual.
    fn default() -> Metal {
        Metal { thickness: 1.6, copper: 0.035, insulation: 0.1, conducts: 1.0 }
    }
}

/// How thick such boards are to be had, in millimetres: jlcpcb.com/pcb-fabrication/metal-core-pcb, December 2026.
pub const THICKNESSES: [f64; 4] = [0.8, 1.0, 1.2, 1.6];
/// The insulation: pcbway.com/aluminum-pcb.html, December 2026.
pub const INSULATIONS: [f64; 4] = [0.06, 0.075, 0.1, 0.125];
/// What it passes on, from the same page. JLCPCB has the first one only.
pub const CONDUCTS: [f64; 4] = [1.0, 1.5, 2.0, 3.0];
/// Copper of one to four ounces for each square foot.
pub const COPPERS: [f64; 4] = [0.035, 0.07, 0.105, 0.14];

pub(crate) const MASK: f64 = 0.02;

impl Metal {
    /// What a board says about itself. `None` if there is no metal in it.
    pub fn of(board: &Board) -> Option<Metal> {
        let doc = &board.doc;
        let list = doc.find(doc.find(doc.root(), "setup")?, "stackup")?;
        let mut out = Metal { insulation: 0.0, conducts: 0.0, ..Metal::default() };
        let (mut is_metal, mut is_below) = (false, false);
        for layer in doc.find_all(list, "layer") {
            let name = doc.text(doc.arg(layer, 0)?).into_owned();
            let number = |n| doc.arg(n, 0).and_then(|a| doc.text(a).parse::<f64>().ok());
            let own = doc.find(layer, "thickness").and_then(number);
            if name == Layer::F_CU.name() {
                (is_below, out.copper) = (true, own.unwrap_or(out.copper));
            } else if is_below && Layer::from_name(&name).is_none_or(|l| l.name() != name) {
                let words: Vec<(f64, String)> = ecad_board::sheets(doc, layer);
                for (height, material) in words {
                    if is_metal {
                        continue;
                    }
                    if is_aluminium(&material) {
                        is_metal = true;
                    } else {
                        out.insulation += height;
                        out.conducts = conducts(&material).unwrap_or(USUAL_GLASS).max(out.conducts);
                    }
                }
            } else if is_below {
                break;
            }
        }
        out.thickness = (f64::from(board.thickness) / 1e6 * 100.0).round() / 100.0;
        is_metal.then_some(out)
    }

    /// Degrees that each watt for each square millimetre costs from the copper to the metal, straight down.
    pub fn resistance(&self) -> f64 {
        self.insulation / (self.conducts * 1e-3)
    }
}

/// Glass and epoxy, where the material does not say it.
const USUAL_GLASS: f64 = 0.3;



/// The colour of the solder mask on the front, if the board says it.
pub fn mask(board: &Board) -> Option<String> {
    let doc = &board.doc;
    let list = doc.find(doc.find(doc.root(), "setup")?, "stackup")?;
    let is_mask = |l: &ecad_sexpr::NodeId| doc.arg(*l, 0).is_some_and(|a| doc.text(a) == Layer::F_MASK.name());
    let own = doc.find_all(list, "layer").find(is_mask)?;
    doc.find(own, "color").and_then(|c| doc.arg(c, 0)).map(|a| doc.text(a).into_owned())
}
