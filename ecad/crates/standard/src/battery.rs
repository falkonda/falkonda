//! Holders for button cells, by Keystone's tables. The clip is plus and holds the cell from above; the
//! cell's other side lies on a bare pad of the board, which is minus.

use crate::draw::mm;
use crate::plug::{Pad, Plug};

const INCH: f64 = 25.4;

struct Clip {
    name: &'static str,
    cells: &'static str,
    /// The cell, and the pad under it.
    cell: f64,
    under: f64,
    /// Where the clip begins and ends, down from the middle of the cell.
    down: [f64; 2],
    /// From the middle to the feet, their size, and the hole of those with pins.
    foot: f64,
    size: [f64; 2],
    hole: Option<f64>,
    /// Half of the clip's width.
    half: f64,
    has_model: bool,
}

/// Feet that lie on the board end where the clip does: W of the table is the whole width, G how far the
/// foot goes, F how wide it is, B from the middle to the far end and L the whole length.
const fn flat(name: &'static str, cells: &'static str, cell: f64, table: [f64; 6]) -> Clip {
    let [a, b, f, g, l, w] = table;
    Clip {
        name,
        cells,
        cell,
        under: cell - 2.5,
        down: [-b * INCH, (l - b) * INCH],
        foot: (w - g) * INCH / 2.0,
        size: [g * INCH, f * INCH],
        hole: None,
        half: a * INCH / 2.0,
        has_model: true,
    }
}

/// Pins go through holes at the sides of the clip, A of the table apart.
const fn pins(name: &'static str, cells: &'static str, cell: f64, [a, b, l]: [f64; 3]) -> Clip {
    Clip {
        name,
        cells,
        cell,
        under: cell - 3.5,
        down: [-b * INCH, (l - b) * INCH],
        foot: a * INCH / 2.0,
        size: [3.0, 3.0],
        // The sheet wants 1.85 mm.
        hole: Some(1.85),
        half: a * INCH / 2.0,
        has_model: true,
    }
}

const CLIPS: &[Clip] = &[
    flat("3000_1x12mm", "12 mm, CR1216, BR1220", 12.5, [0.52, 0.265, 0.125, 0.125, 0.475, 0.745]),
    pins("3001_1x12mm", "12 mm, CR1216, BR1220", 12.5, [0.52, 0.265, 0.475]),
    // Opens to the other side than the rest.
    Clip {
        down: [(0.416 - 0.782) * INCH, 0.416 * INCH],
        has_model: false,
        ..flat("3002_1x2032", "20 mm, CR2032", 20.0, [0.831, 0.416, 0.2, 0.2, 0.782, 1.21])
    },
    flat("3008_1x2450", "24 mm, CR2450", 24.5, [1.0, 0.506, 0.2, 0.2, 0.89, 1.4]),
    pins("3009_1x2450", "24 mm, CR2450", 24.5, [1.0, 0.506, 0.89]),
    flat("3034_1x20mm", "20 mm, CR2032", 20.0, [0.835, 0.291, 0.2, 0.05, 0.635, 0.915]),
];

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out: Vec<_> = CLIPS.iter().map(Clip::file).collect();
    // In a frame of plastic, with both poles at the feet.
    out.push(frame("1058_1x2032", 22.4));
    out.push(frame("1060_1x2032", 22.0));
    out
}

impl Clip {
    fn file(&self) -> (String, String) {
        let (name, text) = self.plug().file();
        // The cell touches the copper itself: a round pad, and no solder on it.
        let from = text.find("(pad \"2\"").expect("the pad under the cell");
        let to = from + text[from..].find("(roundrect_rratio").expect("its corners");
        let to = to + text[to..].find(')').expect("its end") + 2;
        let size = mm(self.under);
        let bare = format!(
            "(pad \"2\" smd circle (at 0 0) (size {size} {size}) (layers \"F.Cu\" \"F.Mask\"))"
        );
        (name, format!("{}{bare}{}", &text[..from], &text[to..]))
    }

    fn plug(&self) -> Plug {
        let foot = |side: f64| Pad {
            number: "1".into(),
            at: (side * self.foot, 0.0),
            size: (self.size[0], self.size[1]),
            hole: self.hole,
        };
        let under =
            Pad { number: "2".into(), at: (0.0, 0.0), size: (self.under, self.under), hole: None };
        let radius = self.cell / 2.0;
        let wide = self.half.max(radius);
        Plug {
            library: "Battery",
            name: format!("BatteryHolder_Keystone_{}", self.name),
            about: format!(
                "Holder for a button cell of {}, Keystone {}",
                self.cells,
                &self.name[..4]
            ),
            tags: "battery holder coin cell",
            // The cell may stand out of the clip.
            body: [(-wide, self.down[0].min(-radius)), (wide, self.down[1].max(radius))],
            pads: vec![foot(-1.0), foot(1.0), under],
            has_model: self.has_model,
            key: 0.0,
        }
    }
}

/// The pads reach 31.9 mm from end to end, and the round part is wider than the frame of 28.4 by 16 mm.
fn frame(name: &str, round: f64) -> (String, String) {
    let pad = |number: &str, side: f64| Pad {
        number: number.into(),
        at: (side * (31.9 - 2.54) / 2.0, 0.0),
        size: (2.54, 3.5),
        hole: None,
    };
    let plug = Plug {
        library: "Battery",
        name: format!("BatteryHolder_Keystone_{name}"),
        about: format!("Holder for a button cell of 20 mm, CR2032, Keystone {}", &name[..4]),
        tags: "battery holder coin cell",
        body: [(-14.2, -round / 2.0), (14.2, round / 2.0)],
        pads: vec![pad("1", -1.0), pad("2", 1.0)],
        has_model: true,
        key: 0.0,
    };
    plug.file()
}
