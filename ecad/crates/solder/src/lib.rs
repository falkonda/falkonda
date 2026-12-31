//! Finds small parts that would stand up or sit crooked in the oven.
//!
//! A chip resistor or capacitor stands up when the solder melts at one end first and pulls. That
//! happens where one pad hangs on much more copper than the other, as that pad stays behind while
//! the board heats up.

mod dots;
mod look;
mod oven;
mod small;

pub use look::{Fault, Hangs, Kind, Look, Memory, Seen, ends};
pub use oven::{Bed, Ends, Grain, Oven};
pub use small::{Made, Size, Small};

use ecad_board::{Board, Footprint, Pad, PadShape};
use ecad_geom::Pt;

/// The opening for solder paste over a pad, in square millimetres.
pub(crate) fn paste(board: &Board, f: &Footprint, p: &Pad) -> f64 {
    let layer = small::paste_of(f.side);
    let one = |o: &Pad| {
        let copper = o.stack.on(f.side);
        let margins = o.margins.or(f.margins).or(board.margins);
        let grow = ecad_scene::paste_growth(o, &margins, copper);
        let size: Pt = copper.size + grow + grow;
        let [w, h] = [size.x, size.y].map(|v| small::mm(v).max(0.0));
        w * h * if matches!(copper.shape, PadShape::Circle) { std::f64::consts::FRAC_PI_4 } else { 1.0 }
    };
    if p.layers.contains(layer) {
        return one(p);
    }
    let reach = p.stack.on(f.side).size;
    let near = |o: &&Pad| o.position.distance(p.position) < f64::from(reach.x.max(reach.y)) / 2.0;
    f.pads.iter().filter(|o| o.layers.contains(layer)).filter(near).map(one).sum()
}
