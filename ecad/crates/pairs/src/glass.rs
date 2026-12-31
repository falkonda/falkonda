//! How far the glass in the board can throw the two lines of a pair apart.
//!
//! Nobody knows where the threads will lie under a pair until the board is made. So a pair is laid over many boards
//! at random, turned a little against the cloth as real boards are, and what 19 of 20 of them stay below is told.

use crate::along::Along;
use ecad_advice::Advisor;
use ecad_board::Layer;
use ecad_geom::Pt;
use ecad_signal::material::Cloth;
use ecad_signal::weave::{Woven, at_place, largest};
use ecad_signal::{Lines, Place, Stack};
use rayon::prelude::*;
use std::collections::HashMap;
use std::f64::consts::TAU;

/// Boards lie this far off the direction of the cloth, in degrees, as one standard deviation. Measured on many boards:
/// about 1, and 3 at the most.
const TILT: f64 = 1.0;
/// So many boards are tried.
const BOARDS: usize = 400;
/// This part of them stays below what is told.
const MOST: f64 = 0.95;
/// The glass may take this part of a bit.
pub const BEARABLE: f64 = 0.10;

/// Which glass is in the board.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Known {
    /// The board names it.
    Board,
    /// Somebody said it just now.
    Told,
    /// It is what factories mostly take for sheets of such a height.
    Guess,
}

type Cut = (Place, [i32; 3]);

/// Sizes that are the same within three of a hundred count as one, as no factory makes them more exactly.
fn about(size: i32) -> i32 {
    const STEP: f64 = 0.03;
    if size <= 0 { size } else { ((f64::from(size).ln() / STEP).round() * STEP).exp().round() as i32 }
}

fn cut(place: Place, sizes: [i32; 3]) -> Cut {
    // Ground far beside a pair changes nothing about the glass below it.
    let far = 3 * sizes[1].max(sizes[0]);
    (Place { beside: place.beside.filter(|&b| b < far).map(about), ..place }, sizes.map(about))
}

/// The cloths of a board, and what each does to pairs.
pub struct Glass {
    lines: Lines,
    pub known: Known,
    /// The cloths beside each layer, by what they do to the tracks of a cut.
    cuts: HashMap<Cut, Option<Vec<Woven>>>,
}

/// What the glass does to one pair, in picoseconds.
#[derive(Clone, PartialEq, Debug)]
pub struct Weave {
    /// 19 of 20 boards stay below this.
    pub usual: f64,
    /// The worst that can happen: the board lies exactly along the cloth, and that at the worst place.
    pub worst: f64,
    /// Where the most of it comes from: a layer, its cloth, and how far the pair runs along the threads there, in
    /// millimetres.
    pub most: Option<(Layer, &'static Cloth, f64)>,
}

impl Weave {
    /// How large a part of a bit it is.
    pub fn part(&self, bit: Option<f64>) -> Option<f64> {
        Some(self.usual / bit?)
    }

    pub fn is_good(&self, bit: Option<f64>) -> bool {
        self.part(bit).is_none_or(|p| p <= BEARABLE)
    }
}

/// The same numbers each time, spread evenly over 0 to 1.
fn spread(i: usize, k: usize) -> f64 {
    let mut x = (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (k as u64 + 1).wrapping_mul(0xD1B5_4A32_D192_ED03);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// One of them spread as errors are.
fn chance(i: usize) -> f64 {
    let (u, v) = (spread(i, 1000).max(1e-12), spread(i, 1001));
    (-2.0 * u.ln()).sqrt() * (TAU * v).cos()
}

/// A piece of a pair, in millimetres.
struct Piece {
    cut: Cut,
    from: [f64; 2],
    to: [f64; 2],
    /// From the first line to the second.
    aside: [f64; 2],
}

fn middle(a: Pt, b: Pt) -> [f64; 2] {
    [(f64::from(a.x) + f64::from(b.x)) * 0.5e-6, (f64::from(a.y) + f64::from(b.y)) * 0.5e-6]
}

fn pieces(along: &Along) -> impl Iterator<Item = Piece> + '_ {
    along.marks.iter().map(|m| {
        let [p, n] = m.points;
        let aside = [f64::from(n[0].x - p[0].x) * 1e-6, f64::from(n[0].y - p[0].y) * 1e-6];
        Piece { cut: cut(m.place, m.sizes), from: middle(p[0], n[0]), to: middle(p[1], n[1]), aside }
    })
}

/// Waves for each cloth beside a layer, along its warp or its fill.
type Sums = HashMap<(Layer, usize, bool), [[f64; 2]; 3]>;

impl Glass {
    /// The glass that the stack of a board names, or `told`, or what is usual for the height of its sheets.
    pub fn new(advisor: &Advisor, told: Option<&'static Cloth>, all: &[Along]) -> Glass {
        let mut stack: Stack = advisor.lines.stack.clone();
        let mut known = if told.is_some() { Known::Told } else { Known::Board };
        // Nobody names the glass in a thick core, and it matters only to tracks beside it.
        let layers: Vec<Layer> = all.iter().flat_map(|a| a.marks.iter().map(|m| m.place.layer)).collect();
        let is_beside: Vec<bool> = stack.copper.windows(2).map(|c| c.iter().any(|c| layers.contains(&c.layer))).collect();
        let sheets = stack.between.iter_mut().enumerate().flat_map(|(i, b)| b.sheets.iter_mut().map(move |s| (i, s)));
        for (i, sheet) in sheets.filter(|s| s.1.height > 0.02) {
            if let Some(cloth) = told {
                sheet.made.cloth = Some(cloth);
            } else if sheet.made.cloth.is_none() {
                if is_beside.get(i) == Some(&true) {
                    known = Known::Guess;
                }
                sheet.made.cloth = Some(Cloth::usual(sheet.height).0);
            }
        }
        let lines = Lines::new(stack);
        let mut wanted: Vec<Cut> = all.iter().flat_map(|a| a.marks.iter().map(|m| cut(m.place, m.sizes))).collect();
        wanted.sort_by_key(|c| (c.0.layer, c.1, c.0.front, c.0.back, c.0.beside));
        wanted.dedup();
        let cuts = wanted.into_par_iter().map(|c| (c, lines.section(&c.0, &c.1).and_then(|s| s.woven()))).collect();
        Glass { lines, known, cuts }
    }

    /// Of the sheets around a layer, from the front to the back.
    pub fn cloths(&self, layer: Layer) -> Vec<&'static Cloth> {
        let found = self.cuts.iter().find(|c| c.0.0.layer == layer && c.1.is_some());
        found.and_then(|c| c.1.as_ref()).map_or(Vec::new(), |w| w.iter().map(|w| w.cloth).collect())
    }

    /// The stack with the cloths in it.
    pub fn stack(&self) -> &Stack {
        &self.lines.stack
    }

    /// The waves of a pair on a board that lies `tilt` degrees off the cloth.
    fn sums(&self, along: &Along, tilt: f64, is_turned: bool) -> Sums {
        let (sin, cos) = tilt.to_radians().sin_cos();
        let mut all = Sums::new();
        for p in pieces(along) {
            let Some(Some(woven)) = self.cuts.get(&p.cut) else { continue };
            let turn = |[x, y]: [f64; 2]| [x * cos - y * sin, x * sin + y * cos];
            let (from, to, aside) = (turn(p.from), turn(p.to), turn(p.aside));
            let length = (to[0] - from[0]).hypot(to[1] - from[1]);
            for (i, w) in woven.iter().enumerate() {
                for is_warp in [true, false] {
                    // The warp goes along x, unless the cloth lies the other way.
                    let across = usize::from(is_warp != is_turned);
                    let threads = if is_warp { &w.along_warp } else { &w.along_fill };
                    // The nearer two lines are to being across the threads, the less they are beside each other on
                    // different ones.
                    let facing = aside[across] / aside[0].hypot(aside[1]).max(1e-9);
                    let found = threads.along(from[across], to[across], length * facing.abs());
                    // The line on the side of larger coordinates is the right one there.
                    let sign = -facing.signum();
                    let sum = all.entry((p.cut.0.layer, i, is_warp)).or_default();
                    for (sum, f) in sum.iter_mut().zip(found) {
                        sum[0] += sign * f[0];
                        sum[1] += sign * f[1];
                    }
                }
            }
        }
        all
    }

    /// What the glass does to a pair if the whole board is turned by `turn` degrees against the cloth.
    pub fn weave(&self, along: &Along, turn: f64) -> Weave {
        let mut lags: Vec<f64> = (0..BOARDS)
            .into_par_iter()
            .map(|b| {
                let mut sums: Vec<_> = self.sums(along, turn + TILT * chance(b), b % 2 == 1).into_iter().collect();
                sums.sort_by_key(|s| s.0);
                let each = sums.iter().enumerate().map(|(k, (_, sum))| at_place(sum, spread(b, k)));
                each.sum::<f64>().abs()
            })
            .collect();
        lags.sort_by(f64::total_cmp);
        let usual = lags[((BOARDS as f64 * MOST) as usize).min(BOARDS - 1)];
        let either = [false, true].map(|is_turned| self.sums(along, turn, is_turned));
        let whole = |sums: &Sums| sums.values().map(largest).sum::<f64>();
        let worst = if whole(&either[0]) > whole(&either[1]) { &either[0] } else { &either[1] };
        let most = worst.iter().max_by(|a, b| largest(a.1).total_cmp(&largest(b.1)).then(b.0.cmp(a.0)));
        let most = most.and_then(|((layer, i, _), _)| {
            let cut = pieces(along).find(|p| p.cut.0.layer == *layer)?.cut;
            let cloth = self.cuts.get(&cut)?.as_ref()?.get(*i)?.cloth;
            Some((*layer, cloth, self.straight(along, *layer)))
        });
        Weave { usual, worst: whole(worst), most }
    }

    /// How far a pair runs along the threads on a layer, in millimetres.
    fn straight(&self, along: &Along, layer: Layer) -> f64 {
        let is_along = |p: &Piece| {
            let (x, y) = ((p.to[0] - p.from[0]).abs(), (p.to[1] - p.from[1]).abs());
            x.min(y) < 0.05 * x.max(y)
        };
        let those = pieces(along).filter(|p| p.cut.0.layer == layer && is_along(p));
        those.map(|p| (p.to[0] - p.from[0]).hypot(p.to[1] - p.from[1])).sum()
    }
}
