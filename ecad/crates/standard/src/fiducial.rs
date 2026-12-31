//! Marks for machines: bare copper, and around it a place without mask and without other copper.
//!
//! IPC-7351 wants a round mark of 1 mm (at most 3 mm) and a free place at least twice as wide, better
//! three times.

use crate::draw::{Page, ROOM, mm};

const ROUND: [(f64, f64); 9] = [
    (0.5, 1.0),
    (0.5, 1.5),
    (0.5, 2.0),
    (0.75, 1.5),
    (0.75, 2.25),
    (1.0, 2.0),
    (1.0, 3.0),
    (1.5, 3.0),
    (1.5, 4.5),
];

/// Other copper stays this far away from the opening in the mask.
const BEYOND: f64 = 0.1;

fn page(name: &str, about: &str, opening: f64) -> Page {
    let edge = opening / 2.0 + ROOM;
    let mut page = Page::new(name, about, "fiducial", 0.0, [-edge, edge]);
    page.round(opening / 2.0, 0.0, "F.Fab", 0.1);
    page.round(edge, 0.0, "F.CrtYd", 0.05);
    page
}

fn pad(shape: &str, copper: f64, opening: f64, more: &str) -> String {
    let (size, margin) = (mm(copper), (opening - copper) / 2.0);
    format!(
        "(pad \"\" smd {shape} (at 0 0) (size {size} {size}) (property pad_prop_fiducial_glob) \
         (layers \"F.Cu\" \"F.Mask\") (solder_mask_margin {}) (clearance {}){more})",
        mm(margin),
        mm(margin + BEYOND)
    )
}

pub(crate) fn all() -> Vec<(String, String)> {
    let round = |(copper, opening): (f64, f64)| {
        let name = format!("Fiducial_{}mm_Mask{}mm", mm(copper), mm(opening));
        let about = format!(
            "Fiducial, a dot of {} mm bare copper in an opening of {} mm",
            mm(copper),
            mm(opening)
        );
        let mut page = page(&name, &about, opening);
        page.add(&pad("circle", copper, opening, ""));
        (name, page.write())
    };
    let mut out: Vec<_> = ROUND.into_iter().map(round).collect();
    let name = "Fiducial_Cross_1.5mm_Mask2mm";
    let about = "Fiducial, a cross of 1.5 mm bare copper in an opening of 2 mm";
    let mut cross = page(name, about, 2.0);
    // The opening goes by the dot in the middle, the lines are only copper.
    cross.add(&pad("circle", 0.25, 2.0, ""));
    cross.add(
        "(pad \"\" smd custom (at 0 0) (size 0.25 0.25) (property pad_prop_fiducial_glob) \
         (layers \"F.Cu\" \"F.Mask\") (options (clearance outline) (anchor circle)) (primitives \
         (gr_poly (pts (xy -0.75 -0.125) (xy 0.75 -0.125) (xy 0.75 0.125) (xy -0.75 0.125)) (width 0) (fill yes)) \
         (gr_poly (pts (xy -0.125 -0.75) (xy 0.125 -0.75) (xy 0.125 0.75) (xy -0.125 0.75)) (width 0) (fill yes))))",
    );
    out.push((name.to_owned(), cross.write()));
    out
}
