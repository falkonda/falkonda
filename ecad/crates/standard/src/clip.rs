//! Pairs of clips that hold a fuse of 5 x 20 or 6.3 x 32 mm. Each clip has two legs, one after the other along the
//! fuse or side by side. The name tells the holes as the makers do; read in sheets for Littelfuse 111 (holes of
//! 1.05 mm, 5 mm, 20 mm) and Eaton 1A5601 (1.70 mm, 6.76 mm, 20.8 mm). The outline has room for the widest clips,
//! 6.4 mm for the small fuse and 8.4 mm for the large one.

use crate::plug::{Pad, Plug, ring};

struct Clip {
    maker: &'static str,
    /// The outer legs along the fuse and the two of a clip, as in the name.
    apart: [&'static str; 2],
    /// The hole of the outer legs, and that of the inner ones if it is another.
    holes: [&'static str; 2],
    is_large: bool,
    /// The legs of a clip stand side by side.
    beside: bool,
}

const fn small(maker: &'static str, apart: [&'static str; 2], hole: &'static str) -> Clip {
    Clip { maker, apart, holes: [hole, hole], is_large: false, beside: false }
}

const fn beside(maker: &'static str, apart: [&'static str; 2], hole: &'static str) -> Clip {
    Clip { maker, apart, holes: [hole, hole], is_large: false, beside: true }
}

const fn large(maker: &'static str, apart: [&'static str; 2], hole: &'static str) -> Clip {
    Clip { maker, apart, holes: [hole, hole], is_large: true, beside: false }
}

const CLIPS: [Clip; 17] = [
    beside("Bel_FC-203-22", ["17.80", "5.00"], "1.17"),
    small("Eaton_1A5601-01", ["20.80", "6.76"], "1.70"),
    small("Keystone_3517", ["23.11", "6.76"], "1.70"),
    // Its outer legs are bent, to hold in the hole.
    Clip {
        maker: "Keystone_3518P",
        apart: ["23.11", "6.76"],
        holes: ["2.44", "1.70"],
        is_large: false,
        beside: false,
    },
    small("Littelfuse_100", ["20.50", "4.60"], "1.30"),
    small("Littelfuse_111", ["20.00", "5.00"], "1.05"),
    beside("Littelfuse_111", ["18.80", "5.00"], "1.17"),
    small("Littelfuse_445-030", ["20.50", "5.20"], "1.30"),
    small("Littelfuse_519", ["20.60", "5.00"], "1.00"),
    small("Littelfuse_520", ["20.50", "5.80"], "1.30"),
    beside("Littelfuse_521", ["17.00", "5.00"], "1.30"),
    small("Schurter_CQM", ["20.60", "5.00"], "1.00"),
    beside("Schurter_OG", ["15.00", "5.00"], "1.3"),
    large("Littelfuse_102071", ["34.70", "7.60"], "2.00"),
    large("Littelfuse_102_122", ["34.21", "7.62"], "1.98"),
    large("Littelfuse_102", ["34.21", "7.62"], "2.54"),
    large("Littelfuse_122", ["34.21", "7.62"], "2.54"),
];

pub(crate) fn all() -> Vec<(String, String)> {
    CLIPS.iter().map(|clip| clip.plug().file()).collect()
}

fn number(text: &str) -> f64 {
    text.parse().expect("the table above holds numbers")
}

impl Clip {
    fn plug(&self) -> Plug {
        let [long, leg] = self.apart.map(number);
        let [outer, inner] = self.holes.map(number);
        // Two legs of one clip stand 4.6 mm apart at least, so the ring has room.
        let pad = |number: &str, at, hole| Pad {
            number: number.to_owned(),
            at,
            size: (ring(hole, leg), ring(hole, leg)),
            hole: Some(hole),
        };
        let pads = match self.beside {
            true => vec![
                pad("1", (0.0, 0.0), outer),
                pad("1", (0.0, leg), outer),
                pad("2", (long, 0.0), outer),
                pad("2", (long, leg), outer),
            ],
            false => vec![
                pad("1", (0.0, 0.0), outer),
                pad("1", (leg, 0.0), inner),
                pad("2", (long - leg, 0.0), inner),
                pad("2", (long, 0.0), outer),
            ],
        };
        let (size, fuse, wide) = match self.is_large {
            true => ("6.3x32", 32.0_f64, 8.4),
            false => ("5x20", 20.0, 6.4),
        };
        // Side by side, the legs are near the middle of the clip, which is up to 5.2 mm long.
        let half = (fuse / 2.0 + 0.5).max(long / 2.0 + if self.beside { 2.6 } else { 0.5 });
        let middle = (long / 2.0, if self.beside { leg / 2.0 } else { 0.0 });
        let how = if self.beside { "Lateral" } else { "Inline" };
        let holes = match self.holes {
            [a, b] if a == b => a.to_owned(),
            [a, b] => format!("{a}x{b}"),
        };
        Plug {
            library: "Fuse",
            name: format!(
                "Fuseholder_Clip-{size}mm_{}_{how}_P{}x{}mm_D{holes}mm_Horizontal",
                self.maker, self.apart[0], self.apart[1]
            ),
            about: format!(
                "Two clips for a fuse of {size} mm, {}, legs {}",
                self.maker.replace('_', " "),
                if self.beside { "side by side" } else { "in a row" }
            ),
            tags: "fuse holder clip",
            body: [
                (middle.0 - half, middle.1 - wide / 2.0),
                (middle.0 + half, middle.1 + wide / 2.0),
            ],
            pads,
            has_model: false,
            key: 0.0,
        }
    }
}
