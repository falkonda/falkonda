//! Copper as a picture of black and white points, 0.1 mm apart. How much of a layer is covered, and what is close to
//! what, takes milliseconds in it.

use ecad_geom::{Nm, Pt, Rect, pt};
use ecad_poly::PolySet;

/// Where the points are.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Field {
    pub origin: Pt,
    pub step: Nm,
    pub w: usize,
    pub h: usize,
}

impl Field {
    /// Around a board, with `tile` points for each tile. Larger boards get coarser ones.
    pub fn new(around: Rect, tile: usize) -> Field {
        const MOST: f64 = 2.5e7;
        let (w, h) = around.size();
        let step = 100_000.0 * (w as f64 * h as f64 / 1e10 / MOST).sqrt().max(1.0);
        let step = step.ceil() as Nm;
        let count = |l: i64| (l as usize).div_ceil(step as usize * tile) * tile;
        Field { origin: around.min, step, w: count(w), h: count(h) }
    }

    /// The middle of a point.
    pub fn at(&self, x: usize, y: usize) -> Pt {
        let at = |from: Nm, n: usize| (i64::from(from) + n as i64 * i64::from(self.step) + i64::from(self.step) / 2).min(i64::from(Nm::MAX)) as Nm;
        pt(at(self.origin.x, x), at(self.origin.y, y))
    }

    pub fn point(&self, p: Pt) -> Option<(usize, usize)> {
        let x = usize::try_from((i64::from(p.x) - i64::from(self.origin.x)).div_euclid(i64::from(self.step))).ok()?;
        let y = usize::try_from((i64::from(p.y) - i64::from(self.origin.y)).div_euclid(i64::from(self.step))).ok()?;
        (x < self.w && y < self.h).then_some((x, y))
    }
}

#[derive(Clone)]
pub(crate) struct Bits {
    pub field: Field,
    /// Words in a row.
    row: usize,
    words: Vec<u64>,
}

impl Bits {
    pub fn new(field: Field) -> Bits {
        let row = field.w.div_ceil(64);
        Bits { field, row, words: vec![0; row * field.h] }
    }

    pub fn has(&self, x: usize, y: usize) -> bool {
        self.words[y * self.row + x / 64] >> (x % 64) & 1 == 1
    }

    /// Blackens a stretch of a row.
    fn span(&mut self, y: usize, from: usize, to: usize) {
        let row = &mut self.words[y * self.row..(y + 1) * self.row];
        for x in (from / 64)..=(to.saturating_sub(1) / 64) {
            let low = if x == from / 64 { from % 64 } else { 0 };
            let high = if x == (to - 1) / 64 { (to - 1) % 64 } else { 63 };
            row[x] |= (u64::MAX >> (63 - high)) & (u64::MAX << low);
        }
    }

    /// All points whose middle is in one of the polygons. Their holes stay white.
    pub fn draw(&mut self, set: &PolySet) {
        let f = self.field;
        let step = f64::from(f.step);
        let mut cuts: Vec<Vec<f64>> = Vec::new();
        for p in &set.polygons {
            let around = Rect::of(p.outline.iter().copied());
            let row = |y: Nm| ((f64::from(y) - f64::from(f.origin.y)) / step - 0.5).ceil().clamp(0.0, f.h as f64) as usize;
            let (first, last) = (row(around.min.y), row(around.max.y));
            if first >= last {
                continue;
            }
            cuts.iter_mut().for_each(Vec::clear);
            cuts.resize_with(cuts.len().max(last - first), Vec::new);
            for ring in p.rings() {
                for (i, a) in ring.iter().enumerate() {
                    let b = ring[(i + 1) % ring.len()];
                    let (a, b) = if a.y < b.y { (*a, b) } else { (b, *a) };
                    let slope = (f64::from(b.x) - f64::from(a.x)) / (f64::from(b.y) - f64::from(a.y)).max(1.0);
                    for y in row(a.y)..row(b.y) {
                        let at = (f64::from(f.origin.y) - f64::from(a.y)) + (y as f64 + 0.5) * step;
                        cuts[y - first].push((f64::from(a.x) - f64::from(f.origin.x)) + at * slope);
                    }
                }
            }
            for (y, cuts) in (first..last).zip(&mut cuts) {
                cuts.sort_by(f64::total_cmp);
                for pair in cuts.chunks_exact(2) {
                    let point = |x: f64| (x / step - 0.5).ceil().clamp(0.0, f.w as f64) as usize;
                    let (from, to) = (point(pair[0]), point(pair[1]));
                    if from < to {
                        self.span(y, from, to);
                    }
                }
            }
        }
    }

    pub fn add(&mut self, other: &Bits) {
        self.words.iter_mut().zip(&other.words).for_each(|(a, b)| *a |= b);
    }

    pub fn only(&mut self, other: &Bits) {
        self.words.iter_mut().zip(&other.words).for_each(|(a, b)| *a &= b);
    }

    /// Black where it was white. Points beyond the right edge stay white.
    pub fn turned(&self) -> Bits {
        let mut out = self.clone();
        out.words.iter_mut().for_each(|w| *w = !*w);
        let left = self.field.w % 64;
        if left > 0 {
            out.words.chunks_exact_mut(self.row).for_each(|r| r[self.row - 1] &= u64::MAX >> (64 - left));
        }
        out
    }

    /// Everything that is at most so far from something black.
    pub fn grown(&self, by: Nm) -> Bits {
        let reach = f64::from(by) / f64::from(self.field.step);
        let most = reach.floor() as usize;
        let mut out = Bits::new(self.field);
        // Rows that are the same distance up and down are needed as wide.
        for d in 0..=most {
            let half = (reach * reach - (d * d) as f64).sqrt() as usize;
            let wide = self.widened(half);
            for y in 0..self.field.h {
                let from = &wide[y * self.row..(y + 1) * self.row];
                for to in [y.checked_sub(d), Some(y + d).filter(|y| *y < self.field.h && d > 0)].into_iter().flatten() {
                    out.words[to * self.row..(to + 1) * self.row].iter_mut().zip(from).for_each(|(a, b)| *a |= b);
                }
            }
        }
        out
    }

    /// Each row made wider to both sides.
    fn widened(&self, by: usize) -> Vec<u64> {
        let mut out = self.words.clone();
        let mut done = 0;
        while done < by {
            // Twice as far each time.
            let more = (done + 1).min(by - done);
            for row in out.chunks_exact_mut(self.row) {
                shift_both(row, more);
            }
            done += more;
        }
        out
    }

    /// How many are black in each square of `tile` points, row by row.
    pub fn count(&self, tile: usize) -> Vec<u32> {
        let (w, h) = (self.field.w / tile, self.field.h / tile);
        let mut out = vec![0; w * h];
        for y in 0..h * tile {
            for (i, mut word) in self.words[y * self.row..(y + 1) * self.row].iter().copied().enumerate() {
                while word != 0 {
                    let from = word.trailing_zeros() as usize;
                    let run = (word >> from).trailing_ones() as usize;
                    for x in (i * 64 + from)..(i * 64 + from + run) {
                        out[y / tile * w + x / tile] += 1;
                    }
                    word &= if from + run >= 64 { 0 } else { u64::MAX << (from + run) };
                }
            }
        }
        out
    }

    pub fn total(&self) -> u64 {
        self.words.iter().map(|w| u64::from(w.count_ones())).sum()
    }
}

/// A row together with itself, moved to the left and to the right.
fn shift_both(row: &mut [u64], by: usize) {
    let (words, bits) = (by / 64, by % 64);
    let old = row.to_vec();
    let get = |i: Option<usize>| i.and_then(|i| old.get(i)).copied().unwrap_or(0);
    for (i, out) in row.iter_mut().enumerate() {
        let (a, b) = (get(i.checked_sub(words)), get(i.checked_sub(words + 1)));
        let (c, d) = (get(Some(i + words)), get(Some(i + words + 1)));
        *out |= if bits == 0 { a | c } else { a << bits | b >> (64 - bits) | c >> bits | d << (64 - bits) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_is_as_large_as_drawn_and_grows_round() {
        let mm = |v: f64| (v * 1e6) as Nm;
        let field = Field::new(Rect { min: pt(0, 0), max: pt(mm(20.0), mm(10.0)) }, 10);
        assert_eq!((field.w, field.h, field.step), (200, 100, 100_000));
        let mut bits = Bits::new(field);
        let square = |a: f64, b: f64| vec![pt(mm(a), mm(a)), pt(mm(b), mm(a)), pt(mm(b), mm(b)), pt(mm(a), mm(b))];
        bits.draw(&PolySet::from(square(4.0, 8.0)));
        assert_eq!(bits.total(), 1600);
        assert_eq!(bits.turned().total(), 20_000 - 1600);
        let count = bits.count(10);
        assert_eq!((count[4 * 20 + 4], count[4 * 20 + 3], count.iter().sum::<u32>()), (100, 0, 1600));
        // Four sides, and four quarters of a circle: 69 points of a grid lie in one, without its straight edges.
        assert_eq!(bits.grown(mm(1.0)).total(), 1600 + 4 * 400 + 4 * 69);
        assert!(bits.grown(mm(7.0)).has(119, 60) && !bits.grown(mm(7.0)).has(151, 60));
    }
}
