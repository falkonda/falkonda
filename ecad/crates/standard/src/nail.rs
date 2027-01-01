//! Pins to solder a wire or a clip to. The name tells the hole, and how long and wide the pin is.

use crate::draw::{Page, ROOM, mm};

/// The hole, the length, and the width of the flat ones, with a fork at the end or without.
const PINS: [(&str, &str, Option<(&str, bool)>); 11] = [
    ("0.7", "6.5", Some(("1.8", true))),
    ("0.9", "10.0", Some(("2.4", true))),
    ("1.0", "10.0", None),
    ("1.1", "10.2", Some(("3.5", false))),
    ("1.1", "8.5", Some(("2.5", true))),
    ("1.2", "10.2", Some(("2.9", true))),
    ("1.2", "11.3", Some(("3.0", false))),
    ("1.3", "10.0", Some(("3.5", false))),
    ("1.3", "11.0", None),
    ("1.3", "11.3", Some(("2.8", false))),
    ("1.4", "8.5", Some(("2.8", true))),
];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (hole, long, flat) in PINS {
        let wide = hole.parse().expect("a number");
        match flat {
            Some((width, has_fork)) => {
                let fork = if has_fork { "FlatFork" } else { "Flat" };
                let name = format!("Pin_D{hole}mm_L{long}mm_W{width}mm_{fork}");
                let shape = if has_fork { "flat with a fork" } else { "flat" };
                let about = format!("Pin to solder to, {shape}, {width} mm wide, {long} mm long");
                out.push(draw(&name, &about, wide, width.parse().expect("a number"), &name));
            }
            None => {
                let name = format!("Pin_D{hole}mm_L{long}mm");
                let about = format!("Pin to solder to, {hole} mm thick, {long} mm long");
                out.push(draw(&name, &format!("{about}, pressed in"), wide, wide, &name));
                let loose = format!("{name}_LooseFit");
                out.push(draw(&loose, &format!("{about}, with room"), wide + 0.2, wide, &name));
            }
        }
    }
    out
}

/// `wide` is the pin above the board.
fn draw(name: &str, about: &str, hole: f64, wide: f64, model: &str) -> (String, String) {
    let ring = hole;
    let (x, y) = ((wide / 2.0).max(ring), ring);
    let mut page = Page::part(name, about, "solder pin terminal", 0.0, [-y - ROOM, y + ROOM]);
    let corners = |x: f64, y: f64| [(-x, -y), (x, -y), (x, y), (-x, y)];
    page.shape(&corners(x + ROOM, y + ROOM), 0.05, "F.CrtYd");
    if wide > hole {
        page.shape(&corners(wide / 2.0, 0.25), 0.1, "F.Fab");
    } else {
        page.round(wide / 2.0, 0.0, "F.Fab", 0.1);
    }
    for side in [-1.0, 1.0] {
        let (x, y) = (x.max(ring + 0.26), side * (ring + 0.26));
        page.line((-x, y), (x, y), 0.12, "F.SilkS");
    }
    page.add(&format!(
        "(pad \"1\" thru_hole circle (at 0 0) (size {0} {0}) (drill {1}) (layers \"*.Cu\" \"*.Mask\"))",
        mm(2.0 * ring),
        mm(hole)
    ));
    page.add(&format!(
        "(model \"${{KICAD10_3DMODEL_DIR}}/Connector_Pin.3dshapes/{model}.step\" \
         (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"
    ));
    (name.to_owned(), page.write())
}
