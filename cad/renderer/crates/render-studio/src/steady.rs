/* SPDX-License-Identifier: Apache-2.0 */

//! Takes the flicker out of a film. What is left of the noise is a little different in each picture, and between pictures
//! one sees that sooner than in one of them. So each picture gets some of the one before and the one after it: from where the
//! same point of a part was there, or from the same place of the picture, whichever looks alike.

use std::sync::Arc;

use crate::error::{Error, Result};
use crate::picture::Picture;
use crate::plan::CameraPlan;

/// Where the points are that a picture shows, and from where it was seen.
#[derive(Debug)]
pub(crate) struct Seen {
    /// For each pixel, in the scene of the kernel. Zero where nothing is.
    pub places: Vec<[f32; 3]>,
    pub camera: CameraPlan,
}

/// Differences this large, of 255, are more likely a difference than noise.
const ALIKE: f32 = 4.0;

/// Colours are compared as means over so many pixels to each side.
const AROUND: usize = 2;

/// Rows of a picture that one thread does at least.
const ROWS: usize = 16;

struct Shot {
    /// Red, green and blue as they are shown.
    colors: Vec<[f32; 3]>,
    /// Means over some pixels.
    around: Vec<[f32; 3]>,
    seen: Option<Arc<Seen>>,
}

/// From points to pixels.
struct Lens<'a> {
    camera: &'a CameraPlan,
    /// Half of the shorter side in pixels, for what the camera sees at 1.
    half: f32,
    /// One divided by the squared length of the first two axes.
    scale: f32,
}

impl Lens<'_> {
    fn new(camera: &CameraPlan, width: usize, height: usize) -> Lens<'_> {
        let half = width.min(height) as f32 * 0.5;
        let long: f32 = camera.matrix.iter().map(|row| row[0] * row[0]).sum();
        let half = if camera.orthographic { half } else { half / (camera.fov * 0.5).tan() };
        Lens { camera, half, scale: 1.0 / long }
    }

    /// Pixels from the middle to the right and down, and how large a pixel is there. `None` behind the camera.
    fn pixel(&self, place: [f32; 3]) -> Option<([f32; 2], f32)> {
        let matrix = &self.camera.matrix;
        let [x, y, z]: [f32; 3] = std::array::from_fn(|k| (0..3).map(|i| (place[i] - matrix[i][3]) * matrix[i][k]).sum());
        let far = if self.camera.orthographic { 1.0 } else { z };
        let size = if self.camera.orthographic { 1.0 / (self.scale.sqrt() * self.half) } else { z / self.half };
        let pixel = [x, -y].map(|v| v * self.scale / far * self.half);
        (z > 0.0).then_some((pixel, size))
    }
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// Fills a picture row by row on all threads.
fn by_rows<T: Send + Clone + Default>(width: usize, height: usize, row: impl Fn(usize, &mut [T]) + Sync) -> Vec<T> {
    let mut out = vec![T::default(); width * height];
    let part = height.div_ceil(threads()).max(ROWS);
    std::thread::scope(|scope| {
        for (k, rows) in out.chunks_mut(part * width).enumerate() {
            let row = &row;
            scope.spawn(move || rows.chunks_mut(width).enumerate().for_each(|(y, to)| row(k * part + y, to)));
        }
    });
    out
}

/// Means over a square; at the edges the last pixel goes on.
fn around(colors: &[[f32; 3]], width: usize, height: usize) -> Vec<[f32; 3]> {
    let mean = |at: usize, side: usize, of: &dyn Fn(usize) -> [f32; 3]| {
        let mut sum = [0.0f32; 3];
        for k in 0..=2 * AROUND {
            let color = of((at + k).saturating_sub(AROUND).min(side - 1));
            (0..3).for_each(|c| sum[c] += color[c]);
        }
        sum.map(|v| v / (2 * AROUND + 1) as f32)
    };
    let across = by_rows(width, height, |y, to: &mut [[f32; 3]]| {
        let from = &colors[y * width..][..width];
        to.iter_mut().enumerate().for_each(|(x, to)| *to = mean(x, width, &|x| from[x]));
    });
    by_rows(width, height, |y, to| {
        to.iter_mut().enumerate().for_each(|(x, to)| *to = mean(y, height, &|y| across[y * width + x]));
    })
}

/// Between four pixels.
fn between(from: &[[f32; 3]], width: usize, height: usize, x: f32, y: f32) -> [f32; 3] {
    let (left, up) = ((x as usize).min(width - 1), (y as usize).min(height - 1));
    let (right, down) = ((left + 1).min(width - 1), (up + 1).min(height - 1));
    let (u, v) = (x - left as f32, y - up as f32);
    let [a, b, c, d] = [(left, up), (right, up), (left, down), (right, down)].map(|(x, y)| from[y * width + x]);
    std::array::from_fn(|k| (a[k] * (1.0 - u) + b[k] * u) * (1.0 - v) + (c[k] * (1.0 - u) + d[k] * u) * v)
}

fn off(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f32::max)
}

impl Shot {
    /// What `other` has for each pixel of this one, and how much that counts.
    fn from(&self, other: &Shot, width: usize, height: usize) -> Vec<([f32; 3], f32)> {
        let both = self.seen.as_ref().zip(other.seen.as_ref());
        let lenses = both.map(|(a, b)| (Lens::new(&a.camera, width, height), Lens::new(&b.camera, width, height)));
        /* Where the point of this pixel is in the other picture, if it can be seen there. */
        let moved = |x: usize, y: usize| -> Option<(f32, f32)> {
            let ((mine, theirs), (from, to)) = (both?, lenses.as_ref()?);
            let place = mine.places[y * width + x];
            if place == [0.0; 3] {
                return None;
            }
            let ((was, size), (is, _)) = (from.pixel(place)?, to.pixel(place)?);
            let (u, v) = (x as f32 + is[0] - was[0], y as f32 + is[1] - was[1]);
            if !(u >= 0.0 && v >= 0.0 && u <= (width - 1) as f32 && v <= (height - 1) as f32) {
                return None;
            }
            let there = theirs.places[v.round() as usize * width + u.round() as usize];
            let apart: f32 = (0..3).map(|k| (there[k] - place[k]).powi(2)).sum();
            /* Neighbours on a slope are some pixels apart. */
            (there != [0.0; 3] && apart < (4.5 * size).powi(2)).then_some((u, v))
        };
        let alike = |off: f32| (-(off / ALIKE).powi(2)).exp();
        by_rows(width, height, |y, to| {
            for (x, to) in to.iter_mut().enumerate() {
                let i = y * width + x;
                let still = off(other.around[i], self.around[i]);
                *to = (other.colors[i], alike(still));
                let Some((u, v)) = moved(x, y) else { continue };
                let moved = off(between(&other.around, width, height, u, v), self.around[i]);
                /* The better one counts more; where both fit, both are of use. */
                let [a, b] = [still, moved].map(|off| alike(off) / (off * off + 0.2) + 1e-20);
                let color = between(&other.colors, width, height, u, v);
                let mixed = std::array::from_fn(|k| (to.0[k] * a + color[k] * b) / (a + b));
                *to = (mixed, alike(still.min(moved)));
            }
        })
    }
}

/// Goes through the pictures of a film one after the other and takes the flicker out. Pictures made with
/// [`Settings::film`](crate::Settings::film) know where the points of the parts are, so it can follow them.
///
/// With half as many samples a film then flickers on the whole as little as with all of them and without this; in the worst
/// places, small reflections in metal, still a little more.
#[derive(Default)]
pub struct Steady {
    width: usize,
    height: usize,
    /// The one before the last, and the last. Both as they came.
    before: Option<Shot>,
    last: Option<Shot>,
}

impl Steady {
    /// The next picture. `rgba` is how it is to be shown, four bytes for each pixel, all of it opaque: what `picture` gives
    /// with [`Picture::srgb`], or something made of that. Gives back the picture before it, finished, and `None` at the first.
    pub fn add(&mut self, picture: &Picture, rgba: &[u8]) -> Result<Option<Vec<u8>>> {
        let (width, height) = (picture.width(), picture.height());
        if rgba.len() != 4 * width * height {
            return Err(Error::Number(format!("{} bytes are not a picture of {width} x {height}", rgba.len())));
        }
        if self.last.is_some() && (self.width, self.height) != (width, height) {
            return Err(Error::Number("all pictures of a film have the same size".into()));
        }
        (self.width, self.height) = (width, height);
        let colors: Vec<[f32; 3]> = rgba.as_chunks::<4>().0.iter().map(|[r, g, b, _]| [*r, *g, *b].map(f32::from)).collect();
        let next = Shot { around: around(&colors, width, height), colors, seen: picture.seen.clone() };
        let done = self.last.as_ref().map(|last| self.finished(last, Some(&next)));
        self.before = self.last.replace(next);
        Ok(done)
    }

    /// The last picture, after all others. `None` if there was none.
    pub fn end(mut self) -> Option<Vec<u8>> {
        let last = self.last.take()?;
        Some(self.finished(&last, None))
    }

    fn finished(&self, shot: &Shot, next: Option<&Shot>) -> Vec<u8> {
        let mut sum: Vec<([f32; 3], f32)> = shot.colors.iter().map(|color| (*color, 1.0)).collect();
        for other in self.before.as_ref().into_iter().chain(next) {
            for ((sum, all), (color, weight)) in sum.iter_mut().zip(shot.from(other, self.width, self.height)) {
                (0..3).for_each(|k| sum[k] += color[k] * weight);
                *all += weight;
            }
        }
        let bytes = sum.iter().flat_map(|([r, g, b], all)| [r / all, g / all, b / all, 255.0].map(|v| (v + 0.5) as u8));
        bytes.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (usize, usize) = (90, 60);

    /// A camera over a plate that is seen from straight above, `x` to the right.
    fn camera(x: f32, orthographic: bool) -> CameraPlan {
        let half = if orthographic { 0.3 } else { 1.0 };
        let matrix = [[half, 0.0, 0.0, x], [0.0, half, 0.0, 0.0], [0.0, 0.0, -1.0, 1.0]];
        CameraPlan { matrix, orthographic, fov: 2.0 * 0.3f32.atan(), aperture: 0.0, focus: 1.0, far: 10.0 }
    }

    /// The plate has stripes, and each picture other noise on them.
    fn shot(x: f32, orthographic: bool, seed: u64, seen: bool) -> Shot {
        let (width, height) = SIZE;
        let mut state = seed;
        let mut chance = || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 40) as f32 / (1u64 << 24) as f32 - 0.5
        };
        let places: Vec<[f32; 3]> = (0..width * height)
            .map(|i| {
                let [u, v] = [(i % width) as f32 + 0.5 - 45.0, (i / width) as f32 + 0.5 - 30.0].map(|v| v * 0.01);
                [x + u, -v, 1e-9]
            })
            .collect();
        let colors: Vec<[f32; 3]> = places.iter().map(|p| [stripes(p[0]) + 6.0 * chance(); 3]).collect();
        let seen = seen.then(|| Arc::new(Seen { places, camera: camera(x, orthographic) }));
        Shot { around: around(&colors, width, height), colors, seen }
    }

    fn stripes(x: f32) -> f32 {
        120.0 + 80.0 * (x * 40.0).sin()
    }

    fn error(done: &[u8], x: f32) -> f32 {
        let sum: f32 = done.chunks(4).enumerate().map(|(i, p)| (f32::from(p[0]) - stripes(x + ((i % 90) as f32 - 44.5) * 0.01)).abs()).sum();
        sum / (SIZE.0 * SIZE.1) as f32
    }

    fn film(step: f32, orthographic: bool, seen: bool) -> f32 {
        let [a, b, c] = [0u64, 1, 2].map(|i| shot(i as f32 * step, orthographic, i + 5, seen));
        let steady = Steady { width: SIZE.0, height: SIZE.1, before: Some(a), last: None };
        error(&steady.finished(&b, Some(&c)), step)
    }

    #[test]
    fn a_moving_part_gets_calm() {
        let (width, height) = SIZE;
        let alone = Steady { width, height, ..Default::default() }.finished(&shot(0.0, false, 5, true), None);
        let alone = error(&alone, 0.0);
        for orthographic in [false, true] {
            let still = film(0.0, orthographic, true);
            let moved = film(0.0437, orthographic, true);
            let blind = film(0.0437, orthographic, false);
            println!("alone {alone}, still {still}, moved {moved}, without places {blind}");
            assert!(still < 0.7 * alone && moved < 0.75 * alone, "{alone} {still} {moved}");
            /* And nothing is smeared where nobody knows how it moved. */
            assert!(blind < 1.1 * alone, "{alone} {blind}");
        }
    }
}
