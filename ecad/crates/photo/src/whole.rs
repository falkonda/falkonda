//! The whole way from photos to what hangs together.

use crate::find::{self, Found};
use crate::fit::{self, Match};
use crate::flat;
use crate::holes::{self, Dot};
use crate::nets::{self, Joint, Nets};
use crate::pic::{Gray, Mask, Pic};
use crate::questions::{self, Answer, What};
use crate::plane::{Plane, Spot, aspect};
use rayon::prelude::*;
use crate::see::{self, Seen};

/// What people can say about the photos.
#[derive(Clone, Debug, Default)]
pub struct Said {
    /// Width of the board on the photo of the front, in millimetres.
    pub width: Option<f64>,
    /// Where the corners are, for the front and the back, going round from the top left.
    pub corners: [Option<[Spot; 4]>; 2],
}

pub struct Side {
    /// What of the picture is board.
    pub board: Mask,
    pub pic: Pic,
    pub seen: Seen,
    pub dots: Vec<Dot>,
}

pub struct Whole {
    pub w: usize,
    pub h: usize,
    pub per_mm: f64,
    /// Nobody said the size; it comes from rows of pins, or from nothing.
    pub size_from: SizeFrom,
    pub sides: Vec<Side>,
    pub laid: Option<Match>,
    pub joints: Vec<Joint>,
    pub nets: Nets,
    pub corners: Vec<[Spot; 4]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SizeFrom {
    Said,
    /// So many neighbours in rows, taken as 2.54 mm apart.
    Rows(usize),
    Nothing,
}

const FINEST: f64 = 40.0;
const COARSEST: f64 = 10.0;

fn middle(p: &Pic) -> Spot {
    (p.w as f64 / 2.0, p.h as f64 / 2.0)
}

fn box_of(w: usize, h: usize) -> [Spot; 4] {
    let (w, h) = (w as f64, h as f64);
    [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]
}

impl Whole {
    /// Takes what people say about the copper, and looks again what hangs together.
    pub fn answer(&mut self, answers: &[Answer]) {
        let place = |(back, at): (bool, (f64, f64))| {
            let (x, y) = ((at.0 * self.per_mm).clamp(0.0, self.w as f64 - 1.0), (at.1 * self.per_mm).clamp(0.0, self.h as f64 - 1.0));
            let layer = usize::from(back).min(self.sides.len() - 1);
            (layer * self.w * self.h + y as usize * self.w + x as usize) as u32
        };
        let facts: Vec<([u32; 2], bool)> = answers.iter().filter_map(|a| match a.what {
            What::Joined { to, is } => Some(([place((a.back, a.at)), place(to)], is)),
            _ => None,
        }).collect();
        if facts.is_empty() {
            return;
        }
        let pairs = |want: bool| facts.iter().filter(|f| f.1 == want).map(|f| f.0).collect::<Vec<_>>();
        let (ties, apart) = (pairs(true), pairs(false));
        // What is apart has to be cut where it is joined most weakly, until no way is left.
        let (size, off) = (self.w * self.h, (self.per_mm * 0.6) as usize);
        let mut made: Vec<(u32, [u32; 2])> = Vec::new();
        for _ in 0..24 {
            self.nets = join(&self.sides, &self.joints, &apart);
            self.nets.tie(&ties);
            let cuts: Vec<(u32, f32, [u32; 2])> = {
                let layers = self.copper();
                apart.par_iter().filter(|p| self.nets.of(p[0]) == self.nets.of(p[1])).filter_map(|p| Nets::weakest(&layers, &self.joints, &ties, *p, off)).filter(|c| c.1 < 0.97).collect()
            };
            if cuts.is_empty() {
                break;
            }
            for (i, level, beside) in cuts {
                made.push((i, beside));
                let (layer, i) = (i as usize / size, i as usize % size);
                questions::cut(&mut self.sides[layer].seen.copper, ((i % self.w) as f64 + 0.5, (i / self.w) as f64 + 0.5), level, self.per_mm);
            }
        }
        // The weakest spot isn't always the wrong one. So what came apart there is asked about too.
        let ends = ends(&self.sides);
        for (i, beside) in made {
            let (layer, p) = (i as usize / size, i as usize % size);
            let at = (p % self.w, p / self.w);
            let pads = beside.map(|b| {
                let net = self.nets.of(b);
                let far = |e: &(usize, f64, f64)| (e.1 - at.0 as f64).hypot(e.2 - at.1 as f64);
                let places = ends.iter().map(|e| (far(e), (e.0 * size + e.2 as usize * self.w + e.1 as usize) as u32));
                places.filter(|e| self.nets.of(e.1) == net).min_by(|a, b| a.0.total_cmp(&b.0)).map(|e| e.1)
            });
            let [Some(a), Some(b)] = pads else { continue };
            let is_new = !self.nets.doubts.iter().any(|d| d.pads == [a, b] || d.pads == [b, a]);
            if self.nets.of(a) != self.nets.of(b) && is_new {
                self.nets.doubts.push(nets::Doubt { layer, x: at.0 as f64 + 0.5, y: at.1 as f64 + 0.5, level: 0.5, between: beside, pads: [a, b], is_weak: false });
            }
        }
    }

    pub fn copper(&self) -> Vec<&Gray> {
        self.sides.iter().map(|s| &s.seen.copper).collect()
    }
}

/// The corners of the back as its mirrored photo has them.
fn mirrored(c: [Spot; 4], w: usize) -> [Spot; 4] {
    let m = |p: Spot| (w as f64 - p.0, p.1);
    [m(c[1]), m(c[0]), m(c[3]), m(c[2])]
}

pub fn read(front: &Pic, back: Option<&Pic>, said: &Said) -> Result<Whole, String> {
    let corners = |p: &Pic, n: usize| match (said.corners[n], find::find(p)) {
        (Some(c), f) => Ok((c, f)),
        (None, f) => f.map(|f| (f.corners, Some(f))).ok_or_else(|| format!("no board was found on the photo of the {}; say where its corners are", ["front", "back"][n])),
    };
    let (c, shape) = corners(front, 0)?;
    let ratio = aspect(c, middle(front));
    let back = back.map(|b| corners(b, 1).map(|(c, f)| (b.clone().mirrored(), mirrored(c, b.w), c, f.map(|f| f.mirrored())))).transpose()?;
    let natural = flat::sides(&c).0;

    // ---- A first look, to learn how large it is
    let guess = said.width.unwrap_or(if ratio > 1.0 { 90.0 } else { 90.0 * ratio });
    let flat_of = |p: &Pic, c: [Spot; 4], w: usize, h: usize| Plane::corners(box_of(w, h), c).map(|plane| flat::through(p, &plane, w, h));
    let bad = || "the corners of the board don't make a rectangle".to_owned();
    let mut size_from = SizeFrom::Said;
    let wide = if let Some(w) = said.width {
        w
    } else {
        let per_mm = (natural / guess).clamp(COARSEST, 24.0);
        let (w, h) = ((guess * per_mm) as usize, (guess / ratio * per_mm) as usize);
        let pic = flat_of(front, c, w, h).ok_or_else(bad)?;
        let seen = see::see(&pic, &flat::all(w, h), per_mm);
        match fit::pitch(&holes::dots(&pic, &seen)) {
            Some((p, n)) => {
                size_from = SizeFrom::Rows(n);
                w as f64 / p * 2.54
            }
            None => {
                size_from = SizeFrom::Nothing;
                guess
            }
        }
    };
    let per_mm = (natural / wide).clamp(COARSEST, FINEST).min((60e6 / (wide * wide / ratio)).sqrt());
    let (w, h) = ((wide * per_mm).round() as usize, (wide / ratio * per_mm).round() as usize);
    let look = |pic: Pic, board: Mask| {
        let seen = see::see(&pic, &board, per_mm);
        let dots = holes::dots(&pic, &seen);
        Side { board, pic, seen, dots }
    };
    let plane = Plane::corners(box_of(w, h), c).ok_or_else(bad)?;
    let board_of = |f: &Option<Found>, plane: &Plane| f.as_ref().map_or_else(|| flat::all(w, h), |f| f.board(plane, w, h, per_mm));
    let mut sides = vec![look(flat::through(front, &plane, w, h), board_of(&shape, &plane))];
    let mut all = vec![c];
    let mut laid = None;
    if let Some((pic, c, own, shape)) = back {
        all.push(own);
        let (bw, bh) = (w, (w as f64 / aspect(c, middle(&pic))).round() as usize);
        let (bw, bh) = if (bw as f64 / bh as f64 - ratio).abs() > (bh as f64 / bw as f64 - ratio).abs() { (h, w) } else { (bw, bh) };
        let first = flat_of(&pic, c, bw, bh).ok_or_else(bad)?;
        let seen = see::see(&first, &flat::all(bw, bh), per_mm);
        let dots = holes::dots(&first, &seen);
        laid = fit::sides(&sides[0].dots, &dots, (w as f64, h as f64), (bw as f64, bh as f64), per_mm);
        // Once more right from the photo, so that nothing is blurred twice.
        let onto = laid.as_ref().map_or_else(|| Plane::corners(box_of(bw, bh), box_of(w, h)), |m| Some(m.plane)).and_then(|p| p.back()).ok_or_else(bad)?;
        let plane = onto.then(&Plane::corners(box_of(bw, bh), c).ok_or_else(bad)?);
        sides.push(look(flat::through(&pic, &plane, w, h), board_of(&shape, &plane)));
    }

    let joints = joints(&sides, per_mm);
    sides.iter_mut().for_each(|s| joints.iter().for_each(|j| plug(s, j)));
    let nets = join(&sides, &joints, &[]);
    Ok(Whole { w, h, per_mm, size_from, sides, laid, joints, nets, corners: all })
}

fn join(sides: &[Side], joints: &[Joint], apart: &[[u32; 2]]) -> Nets {
    let layers: Vec<&Gray> = sides.iter().map(|s| &s.seen.copper).collect();
    nets::join(&layers, joints, &ends(sides), apart)
}

/// The middles of all pads.
fn ends(sides: &[Side]) -> Vec<(usize, f64, f64)> {
    sides.iter().enumerate().flat_map(|(l, s)| s.seen.metal.spots(true).all.into_iter().map(move |p| (l, p.middle.0, p.middle.1))).collect()
}

/// Holes, by what both sides say.
fn joints(sides: &[Side], per_mm: f64) -> Vec<Joint> {
    let mut out: Vec<Joint> = Vec::new();
    let Some(back) = sides.get(1) else {
        return sides[0].dots.iter().map(|d| Joint { x: d.x, y: d.y, r: d.r, sure: d.sure * 0.9 }).collect();
    };
    let mut used = vec![false; back.dots.len()];
    for a in &sides[0].dots {
        let near = back.dots.iter().enumerate().filter(|(i, _)| !used[*i]).map(|(i, b)| (i, b, (a.x - b.x).hypot(a.y - b.y)));
        let best = near.filter(|n| n.2 < per_mm * 0.25 + a.r.min(n.1.r) * 0.3).min_by(|x, y| x.2.total_cmp(&y.2));
        match best {
            Some((i, b, _)) => {
                used[i] = true;
                out.push(Joint { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0, r: (a.r + b.r) / 2.0, sure: 1.0 - (1.0 - a.sure) * (1.0 - b.sure) * 0.5 });
            }
            None => out.extend(alone(back, a)),
        }
    }
    out.extend(back.dots.iter().zip(&used).filter(|(_, u)| !**u).filter_map(|(b, _)| alone(&sides[0], b)));
    out
}

/// A hole seen on one side only: it is one if the other side can't show it.
fn alone(other: &Side, d: &Dot) -> Option<Joint> {
    let joint = |sure| Some(Joint { x: d.x, y: d.y, r: d.r, sure });
    if ring(other, d) > 0.6 && (d.in_pad || d.sure > 0.6) {
        return joint(0.7);
    }
    let s = &other.seen;
    let mut all = 0.0;
    let mut hidden = 0.0;
    let r = d.r + s.per_mm * 0.05;
    for y in (d.y - r) as isize..=(d.y + r) as isize {
        for x in (d.x - r) as isize..=(d.x + r) as isize {
            if (x as f64 + 0.5 - d.x).hypot(y as f64 + 0.5 - d.y) <= r {
                all += 1.0;
                hidden += f64::from(u8::from(s.print.is(x, y) || s.dark.is(x, y)));
            }
        }
    }
    if d.sure > 0.5 && hidden / all > 0.3 { joint(0.62) } else { None }
}

/// How much bare metal is on a ring around a hole.
fn ring(s: &Side, d: &Dot) -> f64 {
    let r = d.r + s.seen.per_mm * 0.12;
    let hits = (0..24).filter(|i| {
        let (sin, cos) = (f64::from(*i) * std::f64::consts::TAU / 24.0).sin_cos();
        s.seen.metal.is((d.x + r * cos) as isize, (d.y + r * sin) as isize)
    });
    hits.count() as f64 / 24.0
}

/// A hole with copper around it is as good as copper.
fn plug(s: &mut Side, j: &Joint) {
    let c = &mut s.seen.copper;
    let around = |d: f64| {
        (0..24).map(|i| {
            let (sin, cos) = (f64::from(i) * std::f64::consts::TAU / 24.0).sin_cos();
            c.at((j.x + (j.r + d) * cos).floor() as isize, (j.y + (j.r + d) * sin).floor() as isize)
        }).filter(|v| *v > 0.5).count()
    };
    if [1.5, 2.5, s.seen.per_mm * 0.08].into_iter().map(around).max().unwrap_or(0) < 9 {
        return;
    }
    let r = j.r + 1.0;
    for y in (j.y - r).max(0.0) as usize..((j.y + r) as usize + 1).min(c.h) {
        for x in (j.x - r).max(0.0) as usize..((j.x + r) as usize + 1).min(c.w) {
            if (x as f64 + 0.5 - j.x).hypot(y as f64 + 0.5 - j.y) <= r {
                c.v[y * c.w + x] = 1.0;
            }
        }
    }
}
