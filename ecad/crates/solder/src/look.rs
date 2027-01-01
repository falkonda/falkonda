//! Which small parts would not stay where they are, why, and how fast the oven may be for them.

use ecad_say::{Said, say, word};
use crate::oven::{Bed, Ends, Grain, Oven};
use crate::small::{Size, Small, mm};
use ecad_board::{Board, Footprint, Pad};
use ecad_geom::Pt;
use ecad_poly::{Fit, PolySet};
use ecad_rules::Item;
use ecad_shape::item::Outlines;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::Mutex;

/// Paste on the two pads that differs by more than this part of the larger one pulls unevenly
/// (<https://www.atlaspcb.com/blog/pcb-tombstoning-prevention-smt/>).
const UNEVEN: f64 = 0.15;
/// Vias so near to a pad take heat from it as if they were in it (the same source), in nanometres.
const NEAR: f64 = 500_000.0;
/// How far outside of the pad its connections are looked at, in nanometres.
const RIM: i32 = 60_000;
/// A first, quick look is good enough for parts that are this much below their limit.
const CLEAR: f64 = 0.33;
/// Boards are hardly ever thicker, in millimetres. Files that say so are often wrong.
const THICK: f64 = 3.3;
/// Smaller holes are made by a laser and plated shut, or hold hardly any solder. In millimetres.
const OPEN: f64 = 0.15;

/// So often the speed at which a part would hold is worked out again.
const CLOSER: usize = 2;

/// What goes wrong with a part.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    /// One end melts first and pulls the part upright, or askew.
    Stands,
    /// More paste on one pad than on the other.
    Paste,
    /// An open hole in one pad only, into which solder runs.
    Hole,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Stands, Kind::Paste, Kind::Hole];

    /// Its name in files. It stays the same over versions.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Stands => "solder_stands",
            Kind::Paste => "solder_paste",
            Kind::Hole => "solder_hole",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Kind::Stands => word!("Part may stand up in the oven"),
            Kind::Paste => word!("Uneven solder paste"),
            Kind::Hole => word!("Hole in one pad of a small part"),
        }
    }
}

/// What takes heat from a pad on its own layer.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Hangs {
    /// The part of its rim that copper areas touch.
    pub area: f64,
    /// Bridges to them, in millimetres.
    pub spokes: Vec<f64>,
    /// The tracks that end on it, in millimetres, the widest first.
    pub tracks: Vec<f64>,
    /// Vias in it or right beside it.
    pub vias: usize,
    /// Those that are in it.
    pub holes: usize,
}

/// A part that would not stay where it is.
#[derive(Clone, PartialEq, Debug)]
pub struct Fault {
    pub kind: Kind,
    pub small: Small,
    /// Which of its two pads it is about: the one that warms up last, or has more paste or the hole.
    pub pad: usize,
    /// How far the ends are apart when solder melts, in degrees.
    pub apart: f64,
    /// The fastest that the oven may warm up for this part, in degrees a second.
    pub fastest: f64,
    /// What is wrong, with its numbers.
    pub text: Said,
}

/// How a part does in the oven.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Seen {
    pub small: Small,
    pub ends: Ends,
    /// As in [`Fault`].
    pub fastest: f64,
}

/// What is known about the small parts of a board.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Look {
    /// All of them, the most endangered first.
    pub parts: Vec<Seen>,
    pub faults: Vec<Fault>,
    /// Those of kind [`Kind::Hole`]. Many files don't say that the factory closes the holes in pads, so
    /// this is something to order, and no mistake on the board.
    pub holes: Vec<Fault>,
}

/// Remembers parts around which nothing has changed since the last look.
#[derive(Default)]
pub struct Memory(Mutex<HashMap<u64, Ends>>);

impl Look {
    /// Looks at all small parts of a board. Its copper areas should be up to date.
    pub fn of(board: &Board, oven: &Oven, memory: &Memory) -> Look {
        let small = Small::all(board);
        if small.is_empty() {
            return Look::default();
        }
        let Some(bed) = Bed::new(board) else { return Look::default() };
        let known = std::mem::take(&mut *memory.0.lock().unwrap());
        let all: Vec<(Vec<(u64, Ends)>, Seen)> = small
            .par_iter()
            .map(|s| {
                let mut marks = Vec::new();
                let mut warm = |oven: &Oven| {
                    let mark = bed.mark(s, oven);
                    let ends = known.get(&mark).copied().unwrap_or_else(|| ends(&bed, s, oven));
                    marks.push((mark, ends));
                    ends
                };
                let mut seen = Seen::new(*s, warm(oven), oven);
                if seen.is_over(oven) {
                    // Slower also means that the heat has more time to get apart, so what was worked out for
                    // one speed is too much for a slower one.
                    for _ in 0..CLOSER {
                        let slow = Oven { ramp: seen.fastest, ..*oven };
                        seen.fastest = Seen::new(*s, warm(&slow), &slow).fastest;
                    }
                }
                (marks, seen)
            })
            .collect();
        *memory.0.lock().unwrap() = all.iter().flat_map(|a| a.0.iter().copied()).collect();
        let mut parts: Vec<Seen> = all.into_iter().map(|a| a.1).collect();
        parts.sort_by(|a, b| a.fastest.total_cmp(&b.fastest));
        let stands = parts.iter().filter(|s| s.is_over(oven)).map(|s| stands(&bed, s));
        let faults = stands.chain(small.iter().filter_map(|s| uneven(board, s))).collect();
        let holes = small.iter().filter_map(|s| hole(&bed, s)).collect();
        Look { parts, faults, holes }
    }

    /// That no part should stand up, if so, and how fast the oven may warm up for that.
    pub fn all_well(&self) -> Option<Said> {
        let fastest = self.fastest().filter(|_| self.faults.is_empty())?;
        let count = self.parts.len();
        let fast = match fastest >= 10.0 {
            true => say!("even 10"),
            false => Said::measure(format!("{:.1}", (fastest * 10.0).floor() / 10.0)),
        };
        Some(match count {
            1 => say!(
                "The 1 small part should stay where it is in the oven, if it warms the board by up to {fast} °C a \
                 second. Factories use 1 to 3."
            ),
            2 => say!(
                "Both small parts should stay where they are in the oven, if it warms the board by up to {fast} °C \
                 a second. Factories use 1 to 3."
            ),
            n => say!(
                "All {n} small parts should stay where they are in the oven, if it warms the board by up to {fast} \
                 °C a second. Factories use 1 to 3."
            ),
        })
    }

    /// What to order for the parts with a hole in only one of their pads, if there are any.
    pub fn order(&self, board: &Board) -> Option<Said> {
        let name = |f: &Fault| board.footprints[f.small.part as usize].reference().to_owned();
        let some: Vec<String> = self.holes.iter().take(3).map(name).collect();
        let who = match (&some[..], self.holes.len()) {
            ([], _) => return None,
            ([a], _) => say!("{a} has a via in only one of its pads."),
            ([a, b], _) => say!("{a} and {b} have a via in only one of their pads."),
            (_, 3) => say!("{}, {} and {} have a via in only one of their pads.", some[0], some[1], some[2]),
            (_, n) => {
                say!("{n} small parts, such as {}, have a via in only one of their pads.", some.join(", "))
            },
        };
        Some(who.then(say!("Order these vias filled and capped, or solder runs into them and the part can stand up."), " "))
    }

    /// The fastest that the oven may warm up for all parts, in degrees a second.
    pub fn fastest(&self) -> Option<f64> {
        self.parts.first().map(|p| p.fastest)
    }
}

/// How warm the ends are, looked at closely where it matters.
pub fn ends(bed: &Bed, small: &Small, oven: &Oven) -> Ends {
    let quick = bed.ends(small, oven, Grain::COARSE);
    if quick.apart() < CLEAR * small.size.limit() {
        return quick;
    }
    bed.ends(small, oven, Grain::FINE)
}

impl Seen {
    pub fn new(small: Small, ends: Ends, oven: &Oven) -> Seen {
        // Twice as fast leaves the ends at most twice as far apart.
        let fastest = oven.ramp * small.size.limit() / ends.apart().max(1e-3);
        Seen { small, ends, fastest }
    }

    pub fn is_over(&self, oven: &Oven) -> bool {
        self.fastest < oven.ramp
    }
}

/// How a person calls a pad: by its number, and by its net if that has a name.
fn name(board: &Board, p: &Pad) -> Said {
    let net = board.nets.get(p.net.0 as usize).map_or("", String::as_str);
    let short = net.rsplit('/').next().unwrap_or("");
    match short.is_empty() || net.starts_with("Net-(") || net.starts_with("unconnected-(") {
        true => say!("Pad {}", p.number),
        false => say!("Pad {} ({short})", p.number),
    }
}

/// As people write it: 0.25 or 1, never 0.250.
fn short(v: f64) -> String {
    let v = (v * 100.0).round() / 100.0;
    format!("{v}")
}

impl Hangs {
    /// From this part of the rim on, copper all around a pad counts as solid.
    pub const SOLID: f64 = 0.6;

    pub fn of(outlines: &Outlines, f: &Footprint, p: &Pad) -> Hangs {
        let own = outlines.polygons(Item::Pad(f, p), f.side, 0, Fit::Inside);
        let rim = outlines.polygons(Item::Pad(f, p), f.side, RIM, Fit::Inside);
        let zones = outlines.board.zones.iter().filter(|z| z.net == p.net && z.keepout.is_none());
        let fills: Vec<&ecad_board::ZoneFill> = zones
            .flat_map(|z| &z.fills)
            .filter(|fill| fill.layer == f.side)
            .filter(|fill| ecad_geom::Rect::of(fill.outline.points().iter().copied()).touches(&rim.bounds()))
            .collect();
        let is_in = |at: Pt| fills.iter().any(|fill| ecad_poly::ring_contains(fill.outline.points(), at));
        let (area, spokes) = joints(&rim, is_in);
        let ends_here = |t: &&ecad_board::Track| {
            t.layer == f.side && t.net == p.net && (own.contains(t.start) || own.contains(t.end))
        };
        let mut tracks: Vec<f64> = outlines.board.tracks.iter().filter(ends_here).map(|t| mm(t.width)).collect();
        tracks.sort_by(|a, b| b.total_cmp(a));
        let vias = outlines.board.vias.iter().filter(|v| v.net == p.net && v.layers().contains(f.side));
        let edge = |v: &ecad_board::Via| {
            far(&own, v.position)
        };
        let near: Vec<f64> = vias.map(edge).filter(|&d| d < NEAR).collect();
        let holes = near.iter().filter(|d| **d == 0.0).count();
        Hangs { area, spokes, tracks, vias: near.len(), holes }
    }

    /// What there is, such as "lies solid in a copper area, with 2 vias beside it".
    fn words(&self) -> Said {
        let area = match self.spokes.len() {
            _ if self.area >= Hangs::SOLID => Some(say!("lies solid in a copper area")),
            0 => None,
            1 => Some(say!("hangs on a copper area by a bridge of {} mm", short(self.spokes[0]))),
            n => {
                let wide = self.spokes.iter().sum::<f64>() / n as f64;
                Some(say!("hangs on a copper area by {n} bridges of {} mm", short(wide)))
            }
        };
        let track = self.tracks.first().map(|w| match self.tracks.len() {
            1 => say!("a track of {} mm", short(*w)),
            n => say!("{n} tracks of up to {} mm", short(*w)),
        });
        let vias = match (self.holes, self.vias - self.holes) {
            (0, 0) => None,
            (0, n) => Some(say!("{n} via beside it|{n} vias beside it")),
            (n, 0) => Some(say!("{n} via in it|{n} vias in it")),
            (n, m) => Some(say!("{n} via in it and {m} beside it|{n} vias in it and {m} beside it")),
        };
        match (area, track, vias) {
            (None, None, None) => say!("has almost no copper"),
            (None, None, Some(vias)) => say!("has {vias}"),
            (None, Some(track), None) => say!("has only {track}"),
            (None, Some(track), Some(vias)) => say!("has {track}, with {vias}"),
            (Some(area), None, None) => area,
            (Some(area), Some(more), None) | (Some(area), None, Some(more)) => say!("{area}, with {more}"),
            (Some(area), Some(track), Some(vias)) => say!("{area}, with {track} and {vias}"),
        }
    }
}

/// The distance from a place to the edge of a shape.
fn far(shape: &PolySet, at: Pt) -> f64 {
    (shape.distance_sq(&ecad_poly::Segment { a: at, b: at }) as f64).sqrt()
}

/// Goes around a rim: the part of it that is in copper, and the widths of the bridges.
fn joints(rim: &PolySet, is_in: impl Fn(Pt) -> bool) -> (f64, Vec<f64>) {
    const STEP: f64 = 25_000.0;
    let Some(outer) = rim.polygons.first() else { return (0.0, Vec::new()) };
    let mut on = Vec::new();
    let mut left = 0.0;
    for side in ecad_poly::edges(&outer.outline) {
        let long = side.a.distance(side.b);
        while left < long {
            on.push(is_in((side.a.vec() + (side.b - side.a).vec().scaled(left / long)).round()));
            left += STEP;
        }
        left -= long;
    }
    let count = on.iter().filter(|o| **o).count();
    let part = count as f64 / on.len().max(1) as f64;
    let Some(start) = on.iter().position(|o| !*o) else { return (part, Vec::new()) };
    on.rotate_left(start);
    let runs = on.chunk_by(|a, b| a == b).filter(|r| r[0]);
    // Less than that is only an edge that is grazed.
    (part, runs.map(|r| r.len() as f64 * STEP / 1e6).filter(|w| *w > 0.06).collect())
}

fn stands(bed: &Bed, seen: &Seen) -> Fault {
    let small = seen.small;
    let f = &bed.board.footprints[small.part as usize];
    let ends = small.ends(bed.board);
    let late = seen.ends.late();
    let [slow, quick] = [ends[late], ends[1 - late]];
    let [on_slow, on_quick] = [slow, quick].map(|p| Hangs::of(&bed.outlines, f, p).words());
    let apart = seen.ends.apart();
    let high = bed.high();
    let thick = match high > THICK {
        true => say!("The file says that the board is {} mm thick, which makes it worse. Is that right?", short(high)),
        false => Said::default(),
    };
    let text = say!(
        "{} warms up last: it {on_slow}. {} {on_quick}. The ends are about {} °C apart when the solder melts, and \
         parts of size {} begin to stand up at {}. This one holds if the oven warms up by no more than {} °C a \
         second. Factories use 1 to 3.",
        name(bed.board, slow),
        name(bed.board, quick),
        three(apart),
        small.size.name(),
        small.size.limit(),
        // Never more than what holds.
        short((seen.fastest * 10.0).floor() / 10.0),
    )
    .then(thick, " ");
    Fault { kind: Kind::Stands, small, pad: late, apart, fastest: seen.fastest, text }
}

fn three(v: f64) -> String {
    if v < 10.0 { format!("{v:.1}") } else { format!("{v:.0}") }
}

/// Whether one pad gets much more paste than the other.
fn uneven(board: &Board, small: &Small) -> Option<Fault> {
    let ends = small.ends(board);
    let [a, b] = small.pastes(board);
    let pad = usize::from(b > a);
    let (more, less) = (a.max(b), a.min(b));
    // Large parts stay down by their own weight.
    if small.size >= Size::I0805 || !crate::paste::is_plain(small, board) || less >= (1.0 - UNEVEN) * more {
        return None;
    }
    let text = say!(
        "{} gets {:.0} % more solder paste than pad {}: {} instead of {} mm². The end with more solder pulls harder, \
         so the part can sit crooked or stand up.",
        name(board, ends[pad]),
        100.0 * (more / less - 1.0),
        ends[1 - pad].number,
        short(more),
        short(less),
    );
    Some(Fault { kind: Kind::Paste, small: *small, pad, apart: 0.0, fastest: f64::INFINITY, text })
}

/// Whether there is an open hole in one pad, but not in the other.
fn hole(bed: &Bed, small: &Small) -> Option<Fault> {
    let f = &bed.board.footprints[small.part as usize];
    let ends = small.ends(bed.board);
    let holes = ends.map(|p| {
        let own = bed.outlines.polygons(Item::Pad(f, p), f.side, 0, Fit::Inside);
        let open = bed.board.vias.iter().filter(|v| {
            mm(v.drill) > OPEN && v.layers().contains(f.side) && own.contains(v.position) && !is_closed(bed.board, v)
        });
        open.map(|v| mm(v.drill)).fold(0.0, f64::max)
    });
    let pad = usize::from(holes[1] > holes[0]);
    if holes[pad] == 0.0 || holes[1 - pad] > 0.0 {
        return None;
    }
    let text = say!(
        "{} has a via with an open hole of {} mm in it, pad {} has none. Solder runs into the hole, and the other end \
         pulls the part up. Move the via beside the pad, or have the factory fill and cap it, which costs more.",
        name(bed.board, ends[pad]),
        short(holes[pad]),
        ends[1 - pad].number,
    );
    Some(Fault { kind: Kind::Hole, small: *small, pad, apart: 0.0, fastest: f64::INFINITY, text })
}

/// Whether the file says that the factory closes the hole, of the via itself or of all.
fn is_closed(board: &Board, v: &ecad_board::Via) -> bool {
    let doc = &board.doc;
    let all = doc.find(doc.root(), "setup");
    ["filling", "capping"].into_iter().any(|name| {
        let says = |node| {
            let value = doc.arg(doc.find(node, name)?, 0)?;
            let text = doc.text(value);
            (text != "none").then(|| text == "yes")
        };
        says(v.node).or_else(|| says(all?)) == Some(true)
    })
}
