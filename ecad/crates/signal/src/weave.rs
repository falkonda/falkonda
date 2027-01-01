//! What woven glass does to the two lines of a pair.
//!
//! Glass takes twice as much charge as the resin around it. A line that runs along on a bundle is slower than
//! its partner between two bundles, so one of them comes too late although both are equally long. How much it is
//! depends on where the bundles happen to lie under the pair, which nobody knows before the board is made.
//!
//! The field is worked out on a grid with the bundles in it, for some places of the cloth against the pair. What
//! changes along the pair, as bundles go up and down, is taken in its mean, since it is far shorter than a wave.

use crate::field::{EPSILON_0, LIGHT, Section, Sheet};
use crate::material::{Bundles, Cloth};
use std::f64::consts::{PI, TAU};

/// Permittivity of the glass of nearly all cloth, and of the one that is made for fast boards.
const GLASS: [f64; 2] = [6.4, 4.6];
/// No resin takes less than this.
const RESIN: f64 = 2.2;
/// So many places of the cloth are looked at.
const PLACES: usize = 12;
/// So many waves describe what happens in between.
const WAVES: usize = 3;
/// Cloths with less of the field than this change nothing.
const WORTH: f64 = 0.02;

/// Threads that run along with the pair, all of one cloth.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Grating {
    /// From one bundle to the next, in millimetres.
    pub pitch: f64,
    /// How much later the left line comes for each millimetre, in picoseconds: cosine and sine of one, two and three
    /// turns, while the middle of the pair goes over one pitch.
    waves: [[f64; 2]; WAVES],
}

impl Grating {
    /// How much later the left line comes for each millimetre, in picoseconds. `place` is that of the middle of the
    /// pair against a bundle, in millimetres.
    pub fn lag(&self, place: f64) -> f64 {
        let turn = TAU * place / self.pitch;
        let each = self.waves.iter().zip(1..).map(|(w, k)| {
            let (sin, cos) = (f64::from(k) * turn).sin_cos();
            w[0] * cos + w[1] * sin
        });
        each.sum()
    }

    pub fn worst(&self) -> f64 {
        (0..48).map(|i| self.lag(f64::from(i) / 48.0 * self.pitch).abs()).fold(0.0, f64::max)
    }

    /// The same summed up on a way over the cloth, where the place changes steadily from one end to the other, as a
    /// number for the cosine and one for the sine of each wave. `from` and `to` are in millimetres.
    pub fn along(&self, from: f64, to: f64, length: f64) -> [[f64; 2]; WAVES] {
        std::array::from_fn(|i| {
            let k = TAU * (i + 1) as f64 / self.pitch;
            let (a, b) = (k * from, k * to);
            // The mean of cosine and sine between the two.
            let half = (b - a) / 2.0;
            let size = if half.abs() < 1e-6 { 1.0 } else { half.sin() / half };
            let (sin, cos) = ((a + b) / 2.0).sin_cos();
            let [c, s] = self.waves[i];
            let (cos, sin) = (length * size * cos, length * size * sin);
            // With the cloth moved by some angle, it is the first times its cosine and the second times its sine.
            [c * cos + s * sin, c * sin - s * cos]
        })
    }
}

/// The largest that such sums get, wherever the cloth lies, and what they are at one place of it, as a part of the
/// pitch.
pub fn at_place(sum: &[[f64; 2]; WAVES], place: f64) -> f64 {
    let each = sum.iter().zip(1..).map(|(w, k)| {
        let (sin, cos) = (TAU * f64::from(k) * place).sin_cos();
        w[0] * cos + w[1] * sin
    });
    each.sum()
}

pub fn largest(sum: &[[f64; 2]; WAVES]) -> f64 {
    (0..48).map(|i| at_place(sum, f64::from(i) / 48.0).abs()).fold(0.0, f64::max)
}

/// One cloth near a pair, as it acts on tracks along its warp and along its fill.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Woven {
    pub cloth: &'static Cloth,
    pub along_warp: Grating,
    pub along_fill: Grating,
}

/// A cloth in a cut: from where to where it goes in height, what it is, and the sheet it is in.
#[derive(Clone, Copy, Debug)]
struct Ply {
    low: f64,
    high: f64,
    cloth: &'static Cloth,
    permittivity: f64,
}

impl Ply {
    /// How much glass a bundle has, and the permittivity of glass and resin.
    fn mixture(&self) -> (f64, f64, f64, f64) {
        let height = self.high - self.low;
        // Pressed flatter if there is no room for it.
        let flat = (0.96 * height / self.cloth.height()).min(1.0);
        let area = |b: &Bundles| PI / 4.0 * b.height * b.width / b.pitch;
        let packed = (self.cloth.glass / (flat * (area(&self.cloth.warp) + area(&self.cloth.fill)))).min(0.9);
        let part = (self.cloth.glass / height).min(0.7);
        let resin = |glass: f64| (self.permittivity - part * glass) / (1.0 - part);
        let glass = if resin(GLASS[0]) >= RESIN { GLASS[0] } else { GLASS[1] };
        (flat, packed, glass, resin(glass).max(1.8))
    }
}

/// The cloths in a pile of sheets, from the bottom up.
fn plies(sheets: &[Sheet], from: f64) -> Vec<Ply> {
    let mut low = from;
    let mut out = Vec::new();
    for s in sheets {
        if let Some(cloth) = s.made.cloth {
            let count = cloth.count(s.height);
            let each = s.height / count as f64;
            let ply = |i: usize| {
                let low = low + i as f64 * each;
                Ply { low, high: low + each, cloth, permittivity: s.permittivity }
            };
            out.extend((0..count).map(ply));
        }
        low += s.height;
    }
    out
}

/// Lines through a cut in both directions, closer to each other where the field changes quickly.
struct Grid {
    x: Vec<f64>,
    y: Vec<f64>,
    /// The track at a crossing, or `None`.
    copper: Vec<Option<usize>>,
    is_covered: bool,
}

/// Steps between fixed places, small beside them and growing by a quarter each, up to a limit that depends on the place.
fn steps(fixed: &[f64], fine: f64, limit: impl Fn(f64) -> f64, is_fine: impl Fn(f64) -> bool) -> Vec<f64> {
    let mut out = vec![fixed[0]];
    for w in fixed.windows(2) {
        let (a, b) = (w[0], w[1]);
        // From each end that is fine towards the middle.
        let (mut left, mut right) = (vec![a], vec![b]);
        let start = |p: f64| if is_fine(p) { fine } else { limit(p) };
        let (mut l, mut r) = (start(a), start(b));
        loop {
            let (from, to) = (left[left.len() - 1], right[right.len() - 1]);
            let room = to - from;
            if room <= 1.5 * l.min(r) {
                break;
            }
            if l <= r {
                left.push(from + l.min(room / 2.0));
                l = (1.25 * l).min(limit(from));
            } else {
                right.push(to - r.min(room / 2.0));
                r = (1.25 * r).min(limit(to));
            }
        }
        out.extend(left.into_iter().skip(1));
        out.extend(right.into_iter().rev());
    }
    out
}

impl Grid {
    fn new(section: &Section) -> Option<Grid> {
        let tracks: Vec<_> = section.strips.iter().collect();
        let (first, last) = (tracks.first()?, tracks.last()?);
        let base: f64 = section.below.iter().map(|s| s.height).sum();
        let above: f64 = section.above.iter().map(|s| s.height).sum();
        let near = if section.is_covered { base.min(above) } else { base };
        let narrow = tracks.iter().map(|s| s.right - s.left).fold(f64::INFINITY, f64::min);
        let gap = tracks.windows(2).map(|w| w[1].left - w[0].right).fold(f64::INFINITY, f64::min);
        let fine = (near.min(narrow).min(gap) / 20.0).max(section.copper / 6.0).max(0.003);
        let wide = 5.0 * near.min(0.3) + section.copper;
        let mut x = vec![first.left - wide];
        x.extend(tracks.iter().flat_map(|s| [s.left, s.right]));
        x.push(last.right + wide);
        let top = if section.is_covered { base + above } else { base + section.copper + 5.0 * near.min(0.4) };
        let mut y = vec![0.0];
        let mut at = 0.0;
        for s in &section.below {
            at += s.height;
            y.push(at);
        }
        y.push(base + section.copper);
        let mut at = base;
        for s in &section.above {
            at += s.height;
            y.push(at);
        }
        y.push(top);
        y.sort_by(f64::total_cmp);
        y.dedup_by(|a, b| (*a - *b).abs() < 0.25 * fine);
        *y.last_mut()? = top;
        let limit = 0.035;
        let x = steps(&x, fine, |_| limit, |p| p >= first.left - 1e-9 && p <= last.right + 1e-9);
        let away = |p: f64| (p - base).abs().min((p - base - section.copper).abs());
        let y = steps(&y, fine, |p| (away(p) / 4.0).clamp(fine, 0.06), |p| away(p) < 1e-9);
        let copper = y.iter().flat_map(|&y| {
            let is_level = y > base - 1e-9 && y < base + section.copper + 1e-9;
            let tracks = &tracks;
            x.iter().map(move |&x| {
                let on = |s: &&&crate::field::Strip| x > s.left - 1e-9 && x < s.right + 1e-9;
                tracks.iter().find(on).filter(|_| is_level).and_then(|s| tracks.iter().position(|t| std::ptr::eq(*t, *s)))
            })
        });
        Some(Grid { copper: copper.collect(), x, y, is_covered: section.is_covered })
    }

    /// The charge on each track for a volt on each in turn, for the permittivity in the middle of all cells.
    fn capacitance(&self, tracks: &[usize], cells: &[f64]) -> Option<Vec<Vec<f64>>> {
        Some(self.charges(&self.volts(tracks, cells)?, cells))
    }

    /// The volts at each crossing, with one on each track in turn.
    fn volts(&self, tracks: &[usize], cells: &[f64]) -> Option<Vec<Vec<f64>>> {
        let (nx, ny) = (self.x.len(), self.y.len());
        // Unknown are the crossings that are neither in copper nor in a plane. The far sides are left open.
        let mut number = vec![usize::MAX; nx * ny];
        let mut count = 0;
        for i in 0..nx {
            for j in 1..ny - 1 {
                if self.copper[j * nx + i].is_none() {
                    number[j * nx + i] = count;
                    count += 1;
                }
            }
        }
        let band = ny;
        // The lower half of the matrix, each row with what lies up to `band` before the diagonal.
        let mut rows = vec![0.0; count * (band + 1)];
        let mut wanted = vec![vec![0.0; count]; tracks.len()];
        let volt = |k: usize, at: usize| f64::from(self.copper[at] == Some(tracks[k]));
        let mut links: Vec<(usize, usize, f64)> = Vec::new();
        let cell = |i: usize, j: usize| cells[j * (nx - 1) + i];
        for j in 0..ny {
            for i in 0..nx {
                let here = j * nx + i;
                if i + 1 < nx {
                    let up = if j + 1 < ny { cell(i, j) * (self.y[j + 1] - self.y[j]) } else { 0.0 };
                    let down = if j > 0 { cell(i, j - 1) * (self.y[j] - self.y[j - 1]) } else { 0.0 };
                    links.push((here, here + 1, (up + down) / 2.0 / (self.x[i + 1] - self.x[i])));
                }
                if j + 1 < ny {
                    let right = if i + 1 < nx { cell(i, j) * (self.x[i + 1] - self.x[i]) } else { 0.0 };
                    let left = if i > 0 { cell(i - 1, j) * (self.x[i] - self.x[i - 1]) } else { 0.0 };
                    links.push((here, here + nx, (right + left) / 2.0 / (self.y[j + 1] - self.y[j])));
                }
            }
        }
        for &(a, b, g) in &links {
            let (na, nb) = (number[a], number[b]);
            for (one, other, far) in [(na, nb, b), (nb, na, a)] {
                if one == usize::MAX {
                    continue;
                }
                rows[one * (band + 1) + band] += g;
                if other == usize::MAX {
                    (0..tracks.len()).for_each(|k| wanted[k][one] += g * volt(k, far));
                } else if other < one {
                    rows[one * (band + 1) + band - (one - other)] -= g;
                }
            }
        }
        cholesky(&mut rows, count, band)?;
        let found: Vec<Vec<f64>> = wanted.into_iter().map(|w| substitute(&rows, w, band)).collect();
        let at = |k: usize, p: usize| if number[p] == usize::MAX { volt(k, p) } else { found[k][number[p]] };
        debug_assert!(self.is_covered || ny > 2);
        Some((0..tracks.len()).map(|k| (0..nx * ny).map(|p| at(k, p)).collect()).collect())
    }

    /// How much two fields store together in each cell, for a permittivity of 1.
    fn stored(&self, a: &[f64], b: &[f64]) -> Vec<f64> {
        let nx = self.x.len();
        let mut out = Vec::with_capacity((nx - 1) * (self.y.len() - 1));
        for (j, y) in self.y.windows(2).enumerate() {
            for (i, x) in self.x.windows(2).enumerate() {
                let (p, wide, high) = (j * nx + i, x[1] - x[0], y[1] - y[0]);
                let along = |p: usize| (a[p + 1] - a[p]) * (b[p + 1] - b[p]);
                let up = |p: usize| (a[p + nx] - a[p]) * (b[p + nx] - b[p]);
                out.push((along(p) + along(p + nx)) * high / wide / 2.0 + (up(p) + up(p + 1)) * wide / high / 2.0);
            }
        }
        out
    }

    /// The energy between two such fields is the capacitance, with an error of second order only.
    fn charges(&self, volts: &[Vec<f64>], cells: &[f64]) -> Vec<Vec<f64>> {
        let one = |a: &Vec<f64>, b: &Vec<f64>| {
            let stored = self.stored(a, b);
            EPSILON_0 * stored.iter().zip(cells).map(|(s, c)| s * c).sum::<f64>()
        };
        volts.iter().map(|a| volts.iter().map(|b| one(a, b)).collect()).collect()
    }

    fn cells(&self) -> impl Iterator<Item = [f64; 4]> {
        let across = |w: &[f64]| [w[0], w[1]];
        self.y.windows(2).flat_map(move |y| self.x.windows(2).map(move |x| [across(x)[0], across(x)[1], y[0], y[1]]))
    }
}

/// Of a matrix with a band, in place. Rows hold what lies before the diagonal, and that last.
fn cholesky(rows: &mut [f64], count: usize, band: usize) -> Option<()> {
    let wide = band + 1;
    for i in 0..count {
        let (before, rest) = rows.split_at_mut(i * wide);
        let row = &mut rest[..wide];
        let first = i.saturating_sub(band);
        for j in first..i {
            let other = &before[j * wide..(j + 1) * wide];
            let from = first.max(j.saturating_sub(band));
            // Column c of row i lies at c + band - i.
            let a = &row[from + band - i..j + band - i];
            let b = &other[from + band - j..band];
            let sum: f64 = a.iter().zip(b).map(|(a, b)| a * b).sum();
            row[j + band - i] = (row[j + band - i] - sum) / other[band];
        }
        let sum: f64 = row[..band].iter().map(|v| v * v).sum();
        let left = row[band] - sum;
        if left <= 0.0 {
            return None;
        }
        row[band] = left.sqrt();
    }
    Some(())
}

fn substitute(rows: &[f64], mut b: Vec<f64>, band: usize) -> Vec<f64> {
    let wide = band + 1;
    for i in 0..b.len() {
        let first = i.saturating_sub(band);
        let row = &rows[i * wide..(i + 1) * wide];
        let sum: f64 = row[first + band - i..band].iter().zip(&b[first..i]).map(|(a, b)| a * b).sum();
        b[i] = (b[i] - sum) / row[band];
    }
    for i in (0..b.len()).rev() {
        let first = i.saturating_sub(band);
        let row = &rows[i * wide..(i + 1) * wide];
        b[i] /= row[band];
        let value = b[i];
        b[first..i].iter_mut().zip(&row[first + band - i..band]).for_each(|(b, a)| *b -= a * value);
    }
    b
}

/// A bundle in the cut across it, `aside` and `up` from its middle, as parts of its size.
fn is_inside(aside: f64, up: f64, b: &Bundles, flat: f64) -> bool {
    let (u, v) = (aside / (b.width / 2.0), up / (flat * b.height / 2.0));
    u * u + v * v < 1.0
}

/// The mean part of the glass bundles at a place in a cut across `along`, whose bundles go with the pair. `aside`
/// is from the middle of one of them, `up` from the middle of the cloth.
fn bundles_at(along: &Bundles, across: &Bundles, flat: f64, aside: f64, up: f64) -> f64 {
    const ALONG: usize = 12;
    let number = (aside / along.pitch).round();
    let near = aside - number * along.pitch;
    let inside = (0..ALONG).filter(|&i| {
        // Over two bundles of the other kind the pattern begins again.
        let s = 2.0 * (i as f64 + 0.5) / ALONG as f64;
        let height = flat * across.height / 2.0 * (PI * (s + number)).cos();
        let crossing = s.round();
        let other = -flat * along.height / 2.0 * (PI * (aside / along.pitch + crossing)).cos();
        is_inside(near, up - height, along, flat) || is_inside((s - crossing) * across.pitch, up - other, across, flat)
    });
    inside.count() as f64 / ALONG as f64
}

impl Section {
    /// What each cloth around a pair does to it. The pair is the first two tracks that are not ground. Empty if no
    /// sheet says which cloth is in it, `None` if the cut has no pair.
    pub fn woven(&self) -> Option<Vec<Woven>> {
        let tracks: Vec<usize> = (0..self.strips.len()).filter(|&i| !self.strips[i].is_ground).take(2).collect();
        let &[left, right] = &tracks[..] else { return None };
        let middle = (self.strips[left].left + self.strips[left].right + self.strips[right].left + self.strips[right].right) / 4.0;
        let base: f64 = self.below.iter().map(|s| s.height).sum();
        let mut all = plies(&self.below, 0.0);
        let mut over = plies(&self.above, base);
        // What was pressed around the copper has its cloth above it.
        if let Some(first) = over.first_mut().filter(|p| p.high > base + self.copper) {
            first.low = first.low.max(base + self.copper);
        }
        over.retain(|p| p.low >= base + self.copper - 1e-9 && p.high - p.low > 0.01);
        all.extend(over);
        if all.is_empty() {
            return Some(Vec::new());
        }
        let grid = Grid::new(self)?;
        let plain: Vec<f64> = grid.cells().map(|[a, b, c, d]| self.material([(a + b) / 2.0, (c + d) / 2.0])).collect();
        let volts = grid.volts(&tracks, &plain)?;
        let ideal = grid.charges(&volts, &plain);
        // What each cell has of the field of the left track, and of that of the right one.
        let [on_left, on_right] = [0, 1].map(|k| grid.stored(&volts[k], &volts[k]));
        let bare = grid.capacitance(&tracks, &vec![1.0; plain.len()])?;
        // What a signal on both lines sees, which is what the difference between them turns into.
        let sum = |c: &[Vec<f64>]| c.iter().flatten().sum::<f64>() / 2.0;
        let common = 1.0 / (LIGHT * (sum(&ideal) * sum(&bare)).sqrt());
        // How much later the left track is for some more in a cell, in picoseconds per millimetre. Only cells that matter.
        let weight = |i: usize| 0.5 * common * EPSILON_0 * (on_left[i] - on_right[i]) * 1e9;
        let least = (0..plain.len()).map(|i| (weight(i) * plain[i]).abs()).fold(0.0, f64::max) * 1e-3;
        let late = |ply: &Ply, along: &Bundles, across: &Bundles, place: f64| -> f64 {
            let (flat, packed, glass, resin) = ply.mixture();
            let centre = (ply.low + ply.high) / 2.0;
            let cells = grid.cells().zip(&plain).enumerate().filter(|(i, ([_, _, c, d], old))| {
                (c + d) / 2.0 > ply.low && (c + d) / 2.0 < ply.high && (weight(*i) * **old).abs() > least
            });
            let each = cells.map(|(i, ([a, b, c, d], &old))| {
                let part = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)].map(|(u, v)| {
                    let (x, y) = (a + (b - a) * u, c + (d - c) * v);
                    bundles_at(along, across, flat, x - middle + place, y - centre)
                });
                let new = resin + part.iter().sum::<f64>() / 4.0 * packed * (glass - resin);
                // With the volts as they were it would be too much, and with the charges as they were too little.
                ((new - old) + old * (new - old) / new) / 2.0 * weight(i)
            });
            each.sum()
        };
        let grating = |ply: &Ply, along: &Bundles, across: &Bundles| {
            let mut waves = [[0.0; 2]; WAVES];
            for i in 0..PLACES {
                let place = i as f64 / PLACES as f64;
                let lag = late(ply, along, across, place * along.pitch);
                for (w, k) in waves.iter_mut().zip(1..) {
                    let (sin, cos) = (TAU * f64::from(k) * place).sin_cos();
                    w[0] += lag * cos * 2.0 / PLACES as f64;
                    w[1] += lag * sin * 2.0 / PLACES as f64;
                }
            }
            Grating { pitch: along.pitch, waves }
        };
        // How much of the field goes through a cloth.
        let share = |ply: &Ply| {
            let each = grid.cells().zip(&plain).zip(&on_left);
            let its = each.filter(|(([_, _, c, d], _), _)| (c + d) / 2.0 > ply.low && (c + d) / 2.0 < ply.high);
            EPSILON_0 * its.map(|((_, v), s)| v * s).sum::<f64>() / ideal[0][0]
        };
        let mut out = Vec::new();
        for ply in all.iter().filter(|p| share(p) > WORTH) {
            let (warp, fill) = (&ply.cloth.warp, &ply.cloth.fill);
            out.push(Woven {
                cloth: ply.cloth,
                along_warp: grating(ply, warp, fill),
                along_fill: grating(ply, fill, warp),
            });
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::Strip;
    use crate::material::Made;

    fn pair(width: f64, gap: f64, below: Sheet, above: Option<Sheet>) -> Section {
        let strip = |left: f64| Strip { left, right: left + width, is_ground: false };
        Section {
            below: vec![below],
            is_covered: above.is_some(),
            above: above.into_iter().collect(),
            coat: None,
            copper: 0.018,
            strips: vec![strip(0.0), strip(width + gap)],
        }
    }

    fn of(cloth: &str, permittivity: f64, height: f64) -> Sheet {
        Sheet { made: Made { cloth: Cloth::named(cloth), ..Made::default() }, ..Sheet::new(permittivity, 0.01, height) }
    }

    /// Both ways to the same field.
    #[test]
    fn the_grid_agrees_with_the_charges() {
        for above in [None, Some(Sheet::new(4.0, 0.0, 0.25))] {
            let s = pair(0.12, 0.15, Sheet::new(4.0, 0.0, 0.1), above);
            let grid = Grid::new(&s).unwrap();
            let cells: Vec<f64> = grid.cells().map(|[a, b, c, d]| s.material([(a + b) / 2.0, (c + d) / 2.0])).collect();
            let c = grid.capacitance(&[0, 1], &cells).unwrap();
            let exact = s.capacitance(&s.reach()).unwrap();
            println!("{}x{}: {:.2} for {:.2} pF/m, {:.2} for {:.2}", grid.x.len(), grid.y.len(), c[0][0] * 1e12, exact[0][0] * 1e12, c[0][1] * 1e12, exact[0][1] * 1e12);
            assert!((c[0][0] / exact[0][0] - 1.0).abs() < 0.03);
            assert!((c[0][1] / exact[0][1] - 1.0).abs() < 0.05);
        }
    }

    #[test]
    fn as_people_measured() {
        const INCH: f64 = 25.4;
        // Tracks of 6 mil, 45 mil apart, on one cloth: 6.5 and 2.67 ps for an inch.
        for (cloth, height, permittivity, told) in [("1067", 0.071, 3.6, 6.5), ("2116", 0.12, 4.2, 2.67), ("106", 0.055, 3.5, 0.0), ("1080", 0.0764, 3.91, 0.0), ("3313", 0.1, 4.1, 0.0), ("7628", 0.21, 4.4, 0.0), ("1078", 0.076, 3.9, 0.0)] {
            let s = pair(0.1524, 1.143 - 0.1524, of(cloth, permittivity, height), None);
            let begun = std::time::Instant::now();
            let w = s.woven().unwrap();
            let [warp, fill] = [w[0].along_warp.worst(), w[0].along_fill.worst()].map(|w| w * INCH);
            println!("{cloth:5} {warp:5.2} along the warp, {fill:5.2} along the fill, for {told} ps in an inch   {:?}", begun.elapsed());
            // The most that anybody measured is 15 ps for an inch.
            assert!(warp.max(fill) > 0.5 && warp.max(fill) < 15.0, "{cloth} {warp} {fill}");
        }
    }
}
