//! Which parts are small enough to stand up, and how large their bodies are.

use ecad_board::{Board, Footprint, Geometry, Layer, Pad, PadKind};
use ecad_geom::{MM, Nm, Pt, Rect};

/// Sizes of small parts with an end at each side, by their usual names in inches.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Size {
    I01005,
    I0201,
    I0402,
    I0603,
    I0805,
}

/// What a body is made of, for how well it passes heat from one end to the other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Made {
    /// Resistors: alumina.
    Alumina,
    /// Capacitors, beads and coils.
    Ceramic,
    /// Lights and diodes.
    Plastic,
}

impl Size {
    pub const ALL: [Size; 5] = [Size::I01005, Size::I0201, Size::I0402, Size::I0603, Size::I0805];

    pub fn name(self) -> &'static str {
        match self {
            Size::I01005 => "01005",
            Size::I0201 => "0201",
            Size::I0402 => "0402",
            Size::I0603 => "0603",
            Size::I0805 => "0805",
        }
    }

    /// Length, width, and the length of the metal at each end, in millimetres. (Raravikar, Panat and
    /// Jadhav, IEEE Trans. CPMT 2 (2012) 1486, table I; 01005 to 0805.)
    pub fn sides(self) -> [f64; 3] {
        match self {
            Size::I01005 => [0.4, 0.2, 0.1],
            Size::I0201 => [0.6, 0.3, 0.15],
            Size::I0402 => [1.0, 0.5, 0.25],
            Size::I0603 => [1.6, 0.8, 0.25],
            Size::I0805 => [2.0, 1.25, 0.25],
        }
    }

    /// Usual heights, in millimetres.
    pub fn height(self, made: Made) -> f64 {
        let flat = made == Made::Alumina;
        match self {
            Size::I01005 => if flat { 0.13 } else { 0.2 },
            Size::I0201 => if flat { 0.23 } else { 0.3 },
            Size::I0402 => if flat { 0.35 } else { 0.5 },
            Size::I0603 => if flat { 0.45 } else { 0.8 },
            Size::I0805 => if flat { 0.5 } else { 1.0 },
        }
    }

    /// The difference between the two ends, in degrees, from which on a part of this size begins to
    /// stand up: the lower end of what an assembly house tells
    /// (<https://www.atlaspcb.com/blog/pcb-tombstoning-prevention-smt/>). For the smallest it is the
    /// range in which usual solder melts, 217 to 219 °C (Nordson EFD, Tombstone Troubleshooting):
    /// within it both ends are soft at the same time.
    pub fn limit(self) -> f64 {
        match self {
            Size::I01005 => 2.0,
            Size::I0201 => 3.0,
            Size::I0402 => 5.0,
            Size::I0603 => 10.0,
            Size::I0805 => 25.0,
        }
    }

    /// By the distance between the middles of the pads, in millimetres.
    fn by_pads(distance: f64) -> Option<Size> {
        match distance {
            d if d < 0.3 => None,
            d if d < 0.52 => Some(Size::I01005),
            d if d < 0.8 => Some(Size::I0201),
            d if d < 1.3 => Some(Size::I0402),
            d if d < 1.78 => Some(Size::I0603),
            d if d < 2.4 => Some(Size::I0805),
            _ => None,
        }
    }

    /// The size that the name of a footprint has, such as `C_0402_1005Metric` or `R0603`.
    fn by_name(name: &str) -> Option<Size> {
        let is_digit = |b: Option<u8>| b.is_some_and(|b| b.is_ascii_digit());
        Size::ALL.into_iter().find(|s| {
            name.match_indices(s.name()).any(|(at, own)| {
                let bytes = name.as_bytes();
                !is_digit(at.checked_sub(1).map(|i| bytes[i])) && !is_digit(bytes.get(at + own.len()).copied())
            })
        })
    }
}

/// A small part with one pad at each end, which is soldered in the oven.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Small {
    /// Its place among the footprints of the board.
    pub part: u32,
    pub size: Size,
    pub made: Made,
    /// The places of its two pads.
    pub pads: [usize; 2],
}

pub fn mm(v: Nm) -> f64 {
    f64::from(v) / f64::from(MM)
}

/// The layer of the solder paste for this side.
pub fn paste_of(side: Layer) -> Layer {
    if side == Layer::B_CU { Layer::B_PASTE } else { Layer::F_PASTE }
}

pub fn is_fitted(f: &Footprint) -> bool {
    !f.attributes.iter().any(|a| a == "dnp")
}

fn is_soldered(f: &Footprint, p: &Pad) -> bool {
    p.kind == PadKind::Smd && p.layers.contains(f.side)
}

/// Whether there is paste for a pad: on the pad itself, or as an opening of its own over it.
fn has_paste(f: &Footprint, p: &Pad) -> bool {
    let paste = paste_of(f.side);
    let copper = p.stack.on(f.side).size;
    let near = |o: &Pad| o.position.distance(p.position) < f64::from(copper.x.max(copper.y)) / 2.0;
    f.pads.iter().any(|o| o.layers.contains(paste) && (o.node == p.node || near(o)))
}

impl Small {
    pub fn of(board: &Board, part: u32) -> Option<Small> {
        let f = &board.footprints[part as usize];
        if !is_fitted(f) {
            return None;
        }
        let own = f.pads.iter().enumerate().filter(|(_, p)| p.layers.iter().any(|l| l.is_copper()));
        let own: Vec<(usize, &Pad)> = own.collect();
        let &[(a, first), (b, second)] = &own[..] else { return None };
        let is_good = |p: &Pad| is_soldered(f, p) && has_paste(f, p);
        if first.number == second.number || !is_good(first) || !is_good(second) {
            return None;
        }
        let name = f.lib_id.rsplit(':').next().unwrap_or("").to_uppercase();
        let by_pads = Size::by_pads(first.position.distance(second.position) / f64::from(MM))?;
        let kind: String = f.reference().chars().take_while(char::is_ascii_alphabetic).collect();
        let by_name = Size::by_name(&name);
        let is_plain = matches!(kind.to_uppercase().as_str(), "R" | "C" | "L" | "FB");
        // `0603` can be the metric name of a 0201: then the pads tell.
        let size = match by_name {
            Some(named) if (named as i32 - by_pads as i32).abs() <= 1 => named,
            _ if is_plain || by_name.is_some() => by_pads,
            _ => return None,
        };
        let begins = |all: &[&str]| all.iter().any(|a| name.starts_with(a));
        let made = match kind.to_uppercase().as_str() {
            _ if begins(&["R_", "R0"]) => Made::Alumina,
            _ if begins(&["LED", "D_"]) => Made::Plastic,
            "R" | "JP" | "RT" => Made::Alumina,
            "D" | "LED" => Made::Plastic,
            _ => Made::Ceramic,
        };
        Some(Small { part, size, made, pads: [a, b] })
    }

    pub fn all(board: &Board) -> Vec<Small> {
        (0..board.footprints.len() as u32).filter_map(|i| Small::of(board, i)).collect()
    }

    pub fn ends<'a>(&self, board: &'a Board) -> [&'a Pad; 2] {
        let f = &board.footprints[self.part as usize];
        self.pads.map(|i| &f.pads[i])
    }
}

/// The body of any part on the surface, as far as it takes heat from the air and from the board.
pub struct Bulk {
    /// Its corners on the board.
    pub corners: [Pt; 4],
    /// Seen from above, in square millimetres.
    pub area: f64,
    /// That and its sides, which is what the air reaches.
    pub open: f64,
    /// Joules for each degree.
    pub capacity: f64,
}

/// Joules for each cubic millimetre and degree.
const CERAMIC: f64 = 3.0e-3;
const FERRITE: f64 = 3.6e-3;
const PLASTIC: f64 = 2.0e-3;
/// Connectors and the like are mostly air.
const HOLLOW: f64 = 1.0e-3;

/// Points that a drawing reaches.
fn ends(g: &Geometry) -> Vec<Pt> {
    match g {
        Geometry::Line(a, b) | Geometry::Rect { a, b, .. } => vec![*a, *b],
        Geometry::Polygon(chain) => chain.points().to_vec(),
        Geometry::Arc(arc) => vec![arc.start, arc.mid, arc.end],
        Geometry::Bezier(all) => all.to_vec(),
        Geometry::Circle { center, radius } => {
            [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(x, y)| *center + Pt { x: x * radius, y: y * radius }).to_vec()
        }
        Geometry::Ellipse { center, .. } => vec![*center],
    }
}

impl Bulk {
    /// `None` for what is only soldered after the oven, or not at all.
    pub fn of(f: &Footprint) -> Option<Bulk> {
        let is_flat = f.pads.iter().any(|p| is_soldered(f, p) && has_paste(f, p));
        if !is_flat || !is_fitted(f) {
            return None;
        }
        let fab = if f.side == Layer::B_CU { Layer::B_FAB } else { Layer::F_FAB };
        let own = f.shapes.iter().filter(|s| s.layers.contains(fab));
        let mut room = Rect::of(own.flat_map(|s| ends(&s.geometry)).map(|p| f.transform.invert(p)));
        if room.is_empty() {
            room = Rect::of(f.pads.iter().map(|p| f.transform.invert(p.position)));
        }
        let (w, h) = room.size();
        let [w, h] = [w, h].map(|v| (v as f64 / f64::from(MM)).max(0.2));
        let least = w.min(h);
        let name = f.lib_id.rsplit(':').next().unwrap_or("").to_uppercase();
        let has = |all: &[&str]| all.iter().any(|a| name.contains(a));
        let kind: String = f.reference().chars().take_while(char::is_ascii_alphabetic).collect();
        let (high, each) = match kind.as_str() {
            "R" => (0.3 * least + 0.15, CERAMIC),
            "C" if has(&["ELEC"]) => (1.0 * least, PLASTIC),
            "C" => (least.min(2.5), CERAMIC),
            "FB" => (least.min(1.5), CERAMIC),
            "L" | "T" => ((0.5 * least).clamp(0.5, 6.0), FERRITE),
            "J" | "P" | "X" | "SW" | "BT" | "CN" => (least.min(4.0), HOLLOW),
            _ if has(&["QFN", "DFN", "SON"]) => (0.9, PLASTIC),
            _ => ((0.4 * least).clamp(0.5, 1.6), PLASTIC),
        };
        let Rect { min: a, max: b } = room;
        let corners = [a, Pt { x: b.x, y: a.y }, b, Pt { x: a.x, y: b.y }].map(|p| f.transform.apply(p));
        Some(Bulk { corners, area: w * h, open: w * h + 2.0 * high * (w + h), capacity: each * w * h * high })
    }
}
