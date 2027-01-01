//! Places on the board that a drop of solder joins, or that a strip of copper joins until a knife cuts
//! it. Pads of 1.0 by 1.5 mm, 0.3 mm from each other. The names say everything else.

use crate::draw::{Page, Point, ROOM, mm};
use std::f64::consts::FRAC_PI_2;
use std::fmt::Write;

const PAD: Point = (1.0, 1.5);
const GAP: f64 = 0.3;

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Square,
    /// Round at the ends of the row.
    Round,
    /// An arrow that points into the next pad, so that the gap is longer and solder joins it more easily.
    Arrow,
}

/// Which pads copper joins.
#[derive(Clone, Copy, PartialEq)]
enum Joined {
    None,
    First,
    All,
}

struct Jumper {
    pads: usize,
    shape: Shape,
    joined: Joined,
    /// Two thin strips instead of a wide one. They are easier to cut, one after the other.
    is_double: bool,
    has_numbers: bool,
}

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for pads in [2, 3] {
        for shape in [Shape::Square, Shape::Round, Shape::Arrow] {
            for joined in [Joined::None, Joined::First, Joined::All] {
                for is_double in [false, true] {
                    // Two pads are joined or not, and only wide strips cut an arrow in half.
                    let is_there = !(pads == 2 && joined == Joined::First)
                        && !(joined == Joined::None && is_double)
                        && !(joined != Joined::None && shape == Shape::Arrow);
                    if !is_there {
                        continue;
                    }
                    let labels = if pads == 2 { &[false][..] } else { &[false, true] };
                    for &has_numbers in labels {
                        out.push(Jumper { pads, shape, joined, is_double, has_numbers }.file());
                    }
                }
            }
        }
    }
    out
}

impl Jumper {
    fn name(&self) -> String {
        // The middle pad between two arrows is wider.
        let pitch = if self.pads == 3 && self.shape == Shape::Arrow { 2.0 } else { 1.3 };
        let strips = if self.is_double { "2Bar" } else { "" };
        let joined = match (self.joined, self.pads) {
            (Joined::None, _) => "Open".to_owned(),
            (_, 2) => format!("Bridged{strips}"),
            (Joined::First, _) => format!("Bridged{strips}12"),
            (Joined::All, _) => format!("Bridged{strips}123"),
        };
        let shape = match self.shape {
            Shape::Square => "",
            Shape::Round => "Rounded",
            Shape::Arrow => "Triangle",
        };
        let numbers = if self.has_numbers { "_NumberLabels" } else { "" };
        format!("SolderJumper-{}_P{pitch:.1}mm_{joined}_{shape}Pad1.0x1.5mm{numbers}", self.pads)
    }

    /// Middles of the pads, and the corners of each around its middle.
    fn pads(&self) -> Vec<(f64, Vec<Point>)> {
        let (x, y) = (PAD.0 / 2.0, PAD.1 / 2.0);
        let pitch = PAD.0 + GAP;
        let mirror = |corners: &[Point]| corners.iter().map(|c| (-c.0, c.1)).collect::<Vec<_>>();
        let square = vec![(-x, -y), (x, -y), (x, y), (-x, y)];
        // A quarter circle at each of the two outer corners.
        let mut round = vec![(x, -y), (x, y)];
        for (middle, from) in [((0.0, y - x), FRAC_PI_2), ((0.0, x - y), 2.0 * FRAC_PI_2)] {
            for i in 0..=8 {
                let turn = from + i as f64 / 8.0 * FRAC_PI_2;
                round.push((middle.0 + x * turn.cos(), middle.1 + x * turn.sin()));
            }
        }
        let arrow = vec![(-x, -y), (x, -y), (2.0 * x, 0.0), (x, y), (-x, y)];
        match (self.shape, self.pads) {
            (Shape::Square, count) => {
                let first = -(count as f64 - 1.0) / 2.0 * pitch;
                (0..count).map(|i| (first + i as f64 * pitch, square.clone())).collect()
            }
            (Shape::Round, 2) => {
                vec![(-pitch / 2.0, round.clone()), (pitch / 2.0, mirror(&round))]
            }
            (Shape::Round, _) => {
                vec![(-pitch, round.clone()), (0.0, square), (pitch, mirror(&round))]
            }
            (Shape::Arrow, 2) => {
                // Pad 2 takes the arrow in: its edge is as far from it everywhere.
                let half = 0.725;
                let edge = |x: f64| x - half + GAP - half;
                let into = vec![(x, -y), (x, y), (edge(x), y), (edge(2.0 * x), 0.0), (edge(x), -y)];
                vec![(-half, arrow), (half, into)]
            }
            (Shape::Arrow, _) => {
                let (outer, tip) = (2.0 - x - GAP, 2.0 - 2.0 * x - GAP);
                let middle =
                    [(-outer, -y), (outer, -y), (tip, 0.0), (outer, y), (-outer, y), (-tip, 0.0)];
                vec![(-2.0, arrow.clone()), (0.0, middle.to_vec()), (2.0, mirror(&arrow))]
            }
        }
    }

    fn file(&self) -> (String, String) {
        let name = self.name();
        let pads = self.pads();
        let joined = match (self.joined, self.pads) {
            (Joined::None, _) => "open".to_owned(),
            (Joined::First, _) => "pads 1 and 2 joined by copper that can be cut".to_owned(),
            (Joined::All, _) => "joined by copper that can be cut".to_owned(),
        };
        let about = format!(
            "Solder jumper, {} pads of 1.0 x 1.5 mm, {GAP} mm between them, {joined}",
            self.pads
        );
        let across = pads.iter().flat_map(|(at, c)| c.iter().map(move |c| at + c.0));
        let end = (across.fold(0.0, f64::max), PAD.1 / 2.0);
        let room = (end.0 + ROOM + 0.25, end.1 + ROOM + 0.25);
        let mut page = Page::bridge(&name, &about, "solder jumper", [-room.1, room.1]);
        let mut text = String::new();
        let tied = match (self.joined, self.pads) {
            (Joined::None, _) => 1,
            (Joined::First, _) => 2,
            (Joined::All, count) => count,
        };
        if tied > 1 {
            let names: Vec<_> = (1..=tied).map(|n| n.to_string()).collect();
            let _ = write!(text, "(net_tie_pad_groups \"{}\")", names.join(", "));
        }
        let mut area = |[left, right]: [f64; 2], [top, bottom]: [f64; 2], layer: &str| {
            let _ = write!(text, "(fp_poly (pts");
            for (x, y) in [(left, top), (right, top), (right, bottom), (left, bottom)] {
                let _ = write!(text, " (xy {} {})", mm(x), mm(y));
            }
            let _ =
                write!(text, ") (stroke (width 0) (type solid)) (fill solid) (layer \"{layer}\"))");
        };
        // No mask between the pads, or solder would not flow from one to the other.
        let last = pads[pads.len() - 1].0;
        let inner = if self.shape == Shape::Arrow { last + 0.5 } else { last - 0.5 };
        area([-inner, inner], [-PAD.1 / 2.0, PAD.1 / 2.0], "F.Mask");
        // The strips reach 0.1 mm into both pads.
        for pair in pads.windows(2).take(tied - 1) {
            let across = [pair[0].0 + PAD.0 / 2.0 - 0.1, pair[1].0 - PAD.0 / 2.0 + 0.1];
            let strips =
                if self.is_double { &[[-0.6, -0.2], [0.2, 0.6]][..] } else { &[[-0.3, 0.3]] };
            for &strip in strips {
                area(across, strip, "F.Cu");
            }
        }
        for (i, (at, corners)) in pads.iter().enumerate() {
            let number = i + 1;
            if corners.len() == 4 {
                let _ = write!(
                    text,
                    "(pad \"{number}\" smd rect (at {} 0) (size {} {}) (layers \"F.Cu\" \"F.Mask\"))",
                    mm(*at),
                    mm(PAD.0),
                    mm(PAD.1)
                );
                continue;
            }
            let (w, h) = if self.shape == Shape::Round { (1.0, 0.5) } else { (0.3, 0.3) };
            // The opening in the mask from arrow to arrow is over the middle one already.
            let mask = if self.pads == 3 && number == 2 { "" } else { " \"F.Mask\"" };
            let _ = write!(
                text,
                "(pad \"{number}\" smd custom (at {} 0) (size {w} {h}) (layers \"F.Cu\"{mask}) \
                 (zone_connect 2) (options (clearance outline) (anchor rect)) \
                 (primitives (gr_poly (pts",
                mm(*at)
            );
            for (x, y) in corners {
                let _ = write!(text, " (xy {} {})", mm(*x), mm(*y));
            }
            text.push_str(") (width 0) (fill yes))))");
        }
        page.add(&text);
        let (x, y) = room;
        page.shape(&[(-x, -y), (x, -y), (x, y), (-x, y)], 0.05, "F.CrtYd");
        let (x, y) = (end.0 + 0.25, end.1 + 0.25);
        page.shape(&[(-x, -y), (x, -y), (x, y), (-x, y)], 0.12, "F.SilkS");
        if self.has_numbers {
            for (number, side) in [("1", -1.0), ("3", 1.0)] {
                page.add(&format!(
                    "(fp_text user \"{number}\" (at {} 0 0) (layer \"F.SilkS\") \
                     (effects (font (size 1 1) (thickness 0.15))))",
                    mm(side * (x + 0.8))
                ));
            }
        } else if self.pads == 3 {
            // An arrow to number 1.
            let tip = -x - 0.2;
            page.fill(&[(tip, 0.0), (tip - 0.4, -0.3), (tip - 0.4, 0.3)], "F.SilkS");
        }
        (name, page.write())
    }
}
