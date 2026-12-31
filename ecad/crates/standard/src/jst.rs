//! Headers of JST for cables: XH, PH, EH, ZH, VH, XA, ZE, PHD, PUD, GH, SH, SUR, SHL.
//!
//! All sizes are those that JST prints in the sheet of the series (eXH, ePH, ...): the tables with A, from
//! the first contact to the last, and B, the length of the body, the drawings for its depth, and the
//! layout for the board. A hole is as large as JST allows it to be, or half of that more than the least.

use crate::draw::mm;
use crate::plug::{Pad, Plug, ring};
use std::ops::RangeInclusive;

/// Contacts through the board. Contact 1 is at 0, 0 and the others follow to the right.
struct Through {
    series: &'static str,
    /// What stands before and after the number of contacts.
    part: [&'static str; 2],
    /// How many digits the number has.
    digits: usize,
    places: RangeInclusive<usize>,
    /// Some more, and those that JST does not make.
    more: &'static [usize],
    pitch: f64,
    /// How much longer than from the first to the last contact the body is.
    longer: f64,
    /// Where the body begins and ends in y.
    depth: [f64; 2],
    hole: f64,
    /// Where contact 2 is in y, and if the contacts are in columns of two.
    second: Second,
    boss: Boss,
    is_flat: bool,
    has_model: bool,
}

enum Second {
    /// In line with the first.
    Beside,
    /// Every other one is this far away.
    Zigzag(f64),
    /// Two rows: 1 and 2 are in the first column.
    Below(f64),
}

/// Holes for pegs of plastic: how far beside the first contact, where in y, and how wide.
#[derive(Clone, Copy)]
enum Boss {
    None,
    Left(f64, f64, f64),
    Both(f64, f64, f64),
}

const XH: Through = Through {
    series: "XH",
    part: ["B", "B-XH-A"],
    digits: 1,
    places: 2..=16,
    more: &[20],
    pitch: 2.5,
    longer: 4.9,
    depth: [-2.35, 3.4],
    hole: 0.95,
    second: Second::Beside,
    boss: Boss::None,
    is_flat: false,
    has_model: true,
};

const PH: Through = Through {
    series: "PH",
    part: ["B", "B-PH-K"],
    more: &[],
    pitch: 2.0,
    longer: 3.9,
    depth: [-1.7, 2.8],
    hole: 0.75,
    ..XH
};

const EH: Through = Through {
    series: "EH",
    part: ["B", "B-EH-A"],
    places: 2..=15,
    more: &[],
    longer: 5.0,
    depth: [-1.6, 2.2],
    ..XH
};

const VH: Through = Through {
    series: "VH",
    part: ["B", "P-VH"],
    places: 2..=10,
    more: &[],
    pitch: 3.96,
    longer: 3.9,
    depth: [-3.7, 4.8],
    hole: 1.7,
    has_model: false,
    ..XH
};

const XA: Through = Through {
    series: "XA",
    part: ["B", "B-XASK-1"],
    digits: 2,
    places: 2..=15,
    more: &[18, 20],
    longer: 5.0,
    depth: [-3.2, 3.2],
    has_model: false,
    ..XH
};

const ZE: Through = Through {
    series: "ZE",
    part: ["B", "B-ZESK-1D"],
    digits: 2,
    places: 2..=16,
    more: &[],
    pitch: 1.5,
    longer: 4.5,
    depth: [-5.1, 0.65],
    hole: 0.75,
    second: Second::Zigzag(-2.0),
    boss: Boss::Left(1.65, -3.8, 0.85),
    is_flat: false,
    has_model: false,
};

/// Here the number of contacts is twice that of the places.
const PHD: Through = Through {
    series: "PHD",
    part: ["B", "B-PHDSS"],
    digits: 1,
    places: 4..=17,
    more: &[],
    pitch: 2.0,
    longer: 3.9,
    depth: [-1.5, 3.5],
    hole: 0.75,
    second: Second::Below(2.0),
    boss: Boss::None,
    is_flat: false,
    has_model: false,
};

const THROUGH: [Through; 22] = [
    XH,
    Through {
        part: ["B", "B-XH-AM"],
        places: 1..=10,
        more: &[12],
        boss: Boss::Left(1.6, 2.0, 1.2),
        has_model: false,
        ..XH
    },
    Through { part: ["S", "B-XH-A"], more: &[], depth: [-2.3, 9.2], is_flat: true, ..XH },
    Through {
        part: ["S", "B-XH-A-1"],
        places: 2..=15,
        more: &[],
        depth: [-3.9, 7.6],
        is_flat: true,
        ..XH
    },
    PH,
    Through { part: ["S", "B-PH-K"], depth: [-1.35, 6.25], is_flat: true, ..PH },
    EH,
    Through { part: ["S", "B-EH"], depth: [-6.7, 1.5], is_flat: true, ..EH },
    Through {
        series: "ZH",
        part: ["B", "B-ZR"],
        places: 2..=12,
        more: &[],
        pitch: 1.5,
        longer: 3.0,
        depth: [-1.3, 2.2],
        // Round posts of 0.5 mm. JST wants 0.7 mm, and 0.03 mm more at most.
        hole: 0.73,
        has_model: false,
        ..XH
    },
    VH,
    Through { part: ["B", "P-VH-B"], places: 2..=11, ..VH },
    Through {
        part: ["B", "P-VH-FB-B"],
        longer: 5.84,
        depth: [-4.5, 5.2],
        boss: Boss::Left(1.5, -3.4, 1.45),
        ..VH
    },
    Through { part: ["B", "PS-VH"], depth: [0.0, 14.9], is_flat: true, ..VH },
    Through { part: ["S", "P-VH"], places: 2..=7, depth: [-2.0, 13.4], is_flat: true, ..VH },
    XA,
    Through { part: ["B", "B-XASK-1-A"], more: &[20], boss: Boss::Left(1.6, 1.6, 1.25), ..XA },
    Through {
        part: ["S", "B-XASK-1N-BN"],
        places: 2..=14,
        more: &[],
        depth: [-3.4, 9.2],
        is_flat: true,
        ..XA
    },
    ZE,
    Through { part: ["B", "B-ZESK-D"], places: 3..=16, boss: Boss::None, ..ZE },
    Through {
        part: ["S", "B-ZESK-2D"],
        depth: [-0.45, 7.35],
        second: Second::Zigzag(3.7),
        boss: Boss::Both(1.55, 1.85, 1.15),
        is_flat: true,
        ..ZE
    },
    PHD,
    Through { part: ["S", "B-PHDSS"], depth: [-0.5, 9.0], is_flat: true, ..PHD },
];

const PUD: [Through; 2] = [
    Through {
        series: "PUD",
        part: ["B", "B-PUDSS"],
        digits: 2,
        places: 4..=20,
        longer: 4.0,
        depth: [-3.9, 4.4],
        ..PHD
    },
    Through {
        series: "PUD",
        part: ["S", "B-PUDSS-1"],
        digits: 2,
        places: 4..=20,
        longer: 4.0,
        depth: [-0.6, 12.1],
        boss: Boss::Both(0.9, 9.7, 1.65),
        is_flat: true,
        ..PHD
    },
];

impl Through {
    fn plug(&self, places: usize) -> Plug {
        let &Through { series, part, digits, pitch, longer, depth, boss, .. } = self;
        let rows = if let Second::Below(_) = self.second { 2 } else { 1 };
        let count = places * rows;
        let part = format!("{}{count:0digits$}{}", part[0], part[1]);
        let side = if self.is_flat { "Horizontal" } else { "Vertical" };
        let name = format!("JST_{series}_{part}_{rows}x{places:02}_P{pitch:.2}mm_{side}");
        let long = (places - 1) as f64 * pitch;
        // JST wants a wider one where only two posts hold the header (eXH), and allows it for EH.
        let hole = if places == 2 && ["XH", "EH"].contains(&series) { 1.0 } else { self.hole };
        let wide = match self.second {
            // The next contact in the row is two away.
            Second::Zigzag(_) => ring(hole, 2.0 * pitch).min(1.4),
            _ => ring(hole, pitch),
        };
        let high = if rows == 2 { wide } else { hole + 1.0 };
        let mut pads = Vec::new();
        for i in 0..count {
            let (column, y) = match self.second {
                Second::Beside => (i, 0.0),
                Second::Zigzag(far) => (i, if i % 2 == 0 { 0.0 } else { far }),
                Second::Below(far) => (i / 2, (i % 2) as f64 * far),
            };
            let at = (column as f64 * pitch, y);
            pads.push(Pad {
                number: (i + 1).to_string(),
                at,
                size: (wide, high),
                hole: Some(hole),
            });
        }
        match boss {
            Boss::None => {}
            // With one contact the peg is in front of it, and thicker.
            Boss::Left(..) if series == "XH" && places == 1 => {
                pads.push(Pad::boss((0.0, 4.35), 1.75));
            }
            Boss::Left(x, y, hole) => pads.push(Pad::boss((-x, y), hole)),
            Boss::Both(x, y, hole) => {
                pads.push(Pad::boss((-x, y), hole));
                pads.push(Pad::boss((long + x, y), hole));
            }
        }
        let about = format!(
            "Header of JST, series {series}, {part}, {count} contacts, pitch {} mm, {}, sizes by JST",
            mm(pitch),
            if self.is_flat { "the cable leaves along the board" } else { "the cable goes up" }
        );
        Plug {
            library: "Connector_JST",
            name,
            about,
            tags: "connector JST header",
            body: [(-longer / 2.0, depth[0]), (long + longer / 2.0, depth[1])],
            pads,
            has_model: self.has_model,
            key: 0.0,
        }
    }
}

/// Contacts on the board and a tab at each end that holds it. Its middle is at 0, 0.
struct Flat {
    series: &'static str,
    part: [&'static str; 2],
    digits: usize,
    places: RangeInclusive<usize>,
    more: &'static [usize],
    pitch: f64,
    longer: f64,
    /// From the end of the tabs to that of the contacts, how long the pads for contacts and tabs are.
    layout: [f64; 3],
    /// How wide these are, and from the middle of the last contact to the tab.
    wide: [f64; 3],
    /// How deep the body is, and how far the tabs stand out of it (less than nothing if they lie within).
    body: [f64; 2],
    is_flat: bool,
    /// Up to how many contacts there is a 3D body.
    models: usize,
}

const GH: Flat = Flat {
    series: "GH",
    part: ["BM", "B-GHS-TBT"],
    digits: 2,
    places: 2..=15,
    more: &[],
    pitch: 1.25,
    longer: 4.5,
    layout: [5.6, 1.7, 2.8],
    wide: [0.6, 1.0, 1.35],
    body: [4.25, 0.3],
    is_flat: false,
    models: 14,
};

const SH: Flat = Flat {
    series: "SH",
    part: ["BM", "B-SRSS-TB"],
    pitch: 1.0,
    longer: 3.0,
    layout: [4.2, 1.55, 1.8],
    wide: [0.6, 1.2, 0.7],
    body: [2.9, 0.2],
    models: 20,
    ..GH
};

/// The next ones have no 3D body.
const ZE_FLAT: Flat = Flat {
    series: "ZE",
    part: ["BM", "B-ZESS-TBT"],
    places: 2..=16,
    pitch: 1.5,
    longer: 6.0,
    layout: [7.9, 2.4, 3.3],
    wide: [0.8, 1.8, 1.7],
    body: [5.8, 0.4],
    models: 0,
    ..GH
};

/// The sheet leaves out some counts that others name, for the upright ones above all.
const SUR: Flat = Flat {
    series: "SUR",
    part: ["BM", "B-SURS-TF"],
    places: 2..=6,
    more: &[8, 10, 12, 14, 15, 16, 17, 20],
    pitch: 0.8,
    longer: 3.0,
    layout: [2.8, 1.1, 1.7],
    wide: [0.5, 1.2, 0.7],
    body: [2.0, 0.3],
    models: 0,
    ..GH
};

/// JST measures these from the edge of the header: the pads end 7.5 and 9 mm behind it.
const PH_FLAT: Flat = Flat {
    series: "PH",
    part: ["B", "B-PH-SM4-TB"],
    digits: 1,
    places: 2..=16,
    pitch: 2.0,
    longer: 5.95,
    layout: [6.5, 5.5, 3.0],
    wide: [1.0, 1.6, 1.6],
    body: [5.0, -1.0],
    models: 0,
    ..GH
};

const FLAT: [Flat; 12] = [
    ZE_FLAT,
    Flat {
        part: ["SM", "B-ZESS-TB"],
        layout: [8.05, 2.9, 3.8],
        body: [7.5, -1.45],
        is_flat: true,
        ..ZE_FLAT
    },
    SUR,
    Flat {
        part: ["SM", "B-SURS-TF"],
        more: &[8, 10, 12, 14, 15, 16, 17, 20, 22],
        layout: [3.3, 1.0, 1.7],
        body: [2.7, 0.35],
        is_flat: true,
        ..SUR
    },
    Flat {
        series: "SHL",
        part: ["SM", "B-SHLS-TF"],
        places: 5..=8,
        more: &[2, 10, 11, 12, 14, 16, 20, 22, 26, 30],
        pitch: 1.0,
        longer: 3.8,
        layout: [4.6, 1.25, 1.7],
        wide: [0.6, 0.9, 1.0],
        body: [4.1, -0.7],
        is_flat: true,
        models: 0,
        ..GH
    },
    PH_FLAT,
    Flat {
        part: ["S", "B-PH-SM4-TB"],
        places: 2..=15,
        longer: 5.9,
        layout: [9.2, 3.5, 3.4],
        wide: [1.0, 1.5, 1.6],
        body: [7.6, 0.2],
        is_flat: true,
        ..PH_FLAT
    },
    Flat {
        series: "ZH",
        part: ["B", "B-ZR-SM4-TF"],
        digits: 1,
        places: 2..=13,
        pitch: 1.5,
        longer: 4.5,
        layout: [5.1, 3.7, 2.3],
        wide: [0.7, 1.5, 1.3],
        body: [3.7, -0.6],
        models: 0,
        ..GH
    },
    GH,
    Flat {
        part: ["SM", "B-GHS-TB"],
        layout: [5.4, 1.7, 2.7],
        body: [4.05, 0.25],
        is_flat: true,
        ..GH
    },
    SH,
    Flat {
        part: ["SM", "B-SRSS-TB"],
        more: &[20],
        layout: [5.55, 1.55, 1.8],
        body: [4.25, 0.2],
        is_flat: true,
        ..SH
    },
];

impl Flat {
    fn plug(&self, count: usize) -> Plug {
        let &Flat { series, part, pitch, longer, layout, wide, body, is_flat, .. } = self;
        let digits = self.digits;
        let part = format!("{}{count:0digits$}{}", part[0], part[1]);
        let side = if is_flat { "Horizontal" } else { "Vertical" };
        let name = format!("JST_{series}_{part}_1x{count:02}-1MP_P{pitch:.2}mm_{side}");
        let long = (count - 1) as f64 * pitch;
        let [all, contact, tab] = layout;
        // Upright ones have their contacts at the front, the others behind.
        let sign = if is_flat { -1.0 } else { 1.0 };
        let mut pads: Vec<Pad> = (0..count)
            .map(|i| Pad {
                number: (i + 1).to_string(),
                at: (i as f64 * pitch - long / 2.0, sign * (all - contact) / 2.0),
                size: (wide[0], contact),
                hole: None,
            })
            .collect();
        let x = long / 2.0 + wide[2] + wide[1] / 2.0;
        for x in [-x, x] {
            let at = (x, -sign * (all - tab) / 2.0);
            pads.push(Pad { number: "MP".to_owned(), at, size: (wide[1], tab), hole: None });
        }
        let end = -sign * (all / 2.0 - body[1]);
        let other = end + sign * body[0];
        let half = (long + longer) / 2.0;
        let about = format!(
            "Header of JST, series {series}, {part}, {count} contacts and two tabs that hold it, pitch {} mm, {}, sizes by JST",
            mm(pitch),
            if is_flat { "the cable leaves along the board" } else { "the cable goes up" }
        );
        Plug {
            library: "Connector_JST",
            name,
            about,
            tags: "connector JST header",
            body: [(-half, end.min(other)), (half, end.max(other))],
            pads,
            has_model: count <= self.models,
            key: 0.0,
        }
    }
}

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for t in THROUGH.iter().chain(&PUD) {
        out.extend(t.places.clone().chain(t.more.iter().copied()).map(|n| t.plug(n).file()));
    }
    for f in &FLAT {
        out.extend(f.places.clone().chain(f.more.iter().copied()).map(|n| f.plug(n).file()));
    }
    out
}
