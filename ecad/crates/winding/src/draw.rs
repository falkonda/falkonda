//! The way of the copper.

use crate::{Form, Winding};
use ecad_fields::{Bar, Coil};
use ecad_geom::{Nm, Pt, pt, round};
use std::f64::consts::PI;

/// A piece of track.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Piece {
    Line([f64; 2], [f64; 2]),
    /// Half a circle from the first to the last point, through the middle one.
    Half([f64; 2], [f64; 2], [f64; 2]),
}

pub(crate) struct Way {
    /// On the front, from outside inwards.
    pub front: Vec<Piece>,
    /// On the back, from inside outwards.
    pub back: Vec<Piece>,
    /// The ends, and the pad in the middle. Of one side alone the middle is the second end.
    pub pads: [Pt; 2],
    pub middle: Option<Pt>,
}

fn at(p: [f64; 2]) -> Pt {
    pt(round(p[0]), round(p[1]))
}

/// The same seen in the line through the middle of the coil.
fn mirrored(p: [f64; 2]) -> [f64; 2] {
    [p[0], -p[1]]
}

impl Winding {
    /// Width of the pads at the outer end.
    pub(crate) fn pad(&self) -> Nm {
        self.width.max(800_000)
    }

    pub(crate) fn way(&self) -> Way {
        let halves = self.halves();
        let mut front = Vec::new();
        // The ends stand beside the coil, one above the other.
        let clear = (f64::from(self.pad()) + f64::from(self.width)) / 2.0 + f64::from(self.gap);
        let apart = (f64::from(self.pad()) + f64::from(self.gap)) / 2.0;
        let begin = [self.crossing(0), 0.0];
        let end = [begin[0] - clear, clear.max(apart)];
        front.push(Piece::Line(end, begin));
        for i in 0..halves {
            let (a, b) = (self.crossing(i), self.crossing(i + 1));
            // The first half goes above, the next one below.
            let up = if i % 2 == 0 { -1.0 } else { 1.0 };
            let high = up * (b - a).abs() / 2.0;
            match self.form {
                Form::Round => front.push(Piece::Half([a, 0.0], [(a + b) / 2.0, high], [b, 0.0])),
                Form::Square => {
                    let corners = [[a, 0.0], [a, high], [b, high], [b, 0.0]];
                    front.extend(corners.windows(2).map(|w| Piece::Line(w[0], w[1])));
                }
            }
        }
        // The pad reaches inwards only, where there is room.
        let last = self.crossing(halves);
        let inwards = (f64::from(self.via()) - f64::from(self.width)).max(0.0) / 2.0;
        let middle = [last - last.signum() * inwards, 0.0];
        if inwards > 0.0 {
            front.push(Piece::Line([last, 0.0], middle));
        }
        if !self.both {
            return Way { front, back: Vec::new(), pads: [at(end), at(middle)], middle: None };
        }
        let turned = |p: &Piece| match *p {
            Piece::Line(a, b) => Piece::Line(mirrored(b), mirrored(a)),
            Piece::Half(a, b, c) => Piece::Half(mirrored(c), mirrored(b), mirrored(a)),
        };
        let back = front.iter().rev().map(turned).collect();
        Way { front, back, pads: [at(end), at(mirrored(end))], middle: Some(at(middle)) }
    }

    /// As straight bars, in millimetres.
    pub(crate) fn as_field(&self) -> Coil {
        let way = self.way();
        let count = way.front.len() + way.back.len();
        // Few pieces for many turns, or it takes long.
        let steps = (160 / count.max(1)).clamp(6, 16);
        let width = f64::from(self.width) * 1e-6;
        let mut bars = Vec::new();
        for (pieces, height) in [(&way.front, 0.0), (&way.back, -f64::from(self.height) * 1e-6)] {
            for p in pieces {
                let points: Vec<[f64; 2]> = match *p {
                    Piece::Line(a, b) => vec![a, b],
                    Piece::Half(a, b, c) => {
                        let (x, radius) = ((a[0] + c[0]) / 2.0, (c[0] - a[0]) / 2.0);
                        let up = b[1].signum();
                        // The corners lie a little outside, so that the length is that of the circle.
                        let more = PI / steps as f64 / 2.0 / (PI / steps as f64 / 2.0).sin();
                        let corner = |i: usize| {
                            let turn = PI * i as f64 / steps as f64;
                            let far = radius * if i == 0 || i == steps { 1.0 } else { more };
                            [x - far * turn.cos(), up * far.abs() * turn.sin()]
                        };
                        (0..=steps).map(corner).collect()
                    }
                };
                let mm = |p: [f64; 2]| p.map(|v| v * 1e-6);
                bars.extend(points.windows(2).filter(|w| w[0] != w[1]).map(|w| Bar { from: mm(w[0]), to: mm(w[1]), height, width }));
            }
        }
        Coil { bars, thickness: f64::from(self.thickness) * 1e-6, near: Vec::new() }
    }
}

impl Winding {
    /// The middle of its track on the front and on the back, in millimetres, to show it.
    pub fn lines(&self) -> [Vec<[[f64; 2]; 2]>; 2] {
        let coil = self.as_field();
        let of = |is_front: bool| coil.bars.iter().filter(|b| (b.height == 0.0) == is_front).map(|b| [b.from, b.to]).collect();
        [of(true), of(false)]
    }

    /// The ends and the pad in the middle, in millimetres, with the width of each.
    pub fn pads(&self) -> Vec<([f64; 2], f64)> {
        let way = self.way();
        let mm = |p: Pt, width: Nm| ([f64::from(p.x) * 1e-6, f64::from(p.y) * 1e-6], f64::from(width) * 1e-6);
        let second = if self.both { self.pad() } else { self.via() };
        let mut all = vec![mm(way.pads[0], self.pad()), mm(way.pads[1], second)];
        all.extend(way.middle.map(|m| mm(m, self.via())));
        all
    }
}
