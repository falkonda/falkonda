/* SPDX-License-Identifier: Apache-2.0 */

//! Takes the noise out of a picture, with the colours and directions of the surfaces as a guide.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use render_denoise::{Filter, Image, Images, Main, Quality};

use crate::card::{CardState, card_cleaned, card_state};
use crate::error::{Error, Result};
use crate::run::{Drawn, Guides};

/// The tensors of one tile get at most this many bytes. The result does not depend on it.
const MEMORY: usize = 1 << 30;

/// Alpha between nothing and a solid part: an edge or a shadow.
const HALF_CLEAR: std::ops::Range<f32> = 1e-4..0.9999;

/// With this much alpha in the clean picture, a pixel that had all of it in every sample is one of a solid part.
const SOLID: f32 = 0.9;

/// Less alpha than this cannot be seen, and is nothing.
const VEIL: f32 = 1.0 / 256.0;

/// So many pixels are put around the picture, mirrored from its inside. For beyond the edge the networks see nothing at all, and
/// left noise in the corners. A multiple of 16, for the networks work in blocks of that size.
const RIM: usize = 16;

/// Which pixel of a side stands `i` pixels from the beginning of the side with its rim.
fn mirrored(i: usize, side: usize) -> usize {
    let turn = 2 * side;
    let at = (i + turn * RIM - RIM) % turn;
    at.min(turn - 1 - at)
}

/// The picture with its rim.
fn with_rim(drawn: &Drawn, guides: &Guides) -> Drawn {
    let (width, height) = (drawn.width + 2 * RIM, drawn.height + 2 * RIM);
    let columns: Vec<usize> = (0..width).map(|x| mirrored(x, drawn.width)).collect();
    let all = || (0..height).flat_map(|y| {
        let row = mirrored(y, drawn.height) * drawn.width;
        columns.iter().map(move |x| row + x)
    });
    let three = |from: &[f32]| all().flat_map(|i| [from[3 * i], from[3 * i + 1], from[3 * i + 2]]).collect();
    Drawn {
        coarse: drawn.coarse,
        width,
        height,
        samples: drawn.samples,
        linear: std::sync::Arc::new(all().map(|i| drawn.linear[i]).collect()),
        guides: Some(Guides { albedo: three(&guides.albedo), normal: three(&guides.normal) }),
        places: None,
    }
}

/// With fewer samples shadows are made soft without a network.
const FEW: u32 = 8;

/// Alpha of the pixels that show nothing but a shadow on a clear backdrop, evened out among them. `None` for those of parts.
/// Nothing at all if one can see the floor through a part, for then nobody knows which is which.
fn soft_shadow(drawn: &Drawn, guides: &Guides) -> Option<Vec<Option<f32>>> {
    let (width, height) = (drawn.width, drawn.height);
    let pixels = &drawn.linear;
    let dark = |pixel: &[f32; 4]| pixel[..3] == [0.0; 3];
    let normal = |i: usize| -> [f32; 3] { guides.normal[3 * i..][..3].try_into().expect("three") };
    /* Surely the floor: dark, and something can be seen through it. A part may be black too, but is all there. */
    let sure = |i: usize| dark(&pixels[i]) && pixels[i][3] < 1.0;
    let up = normal((0..pixels.len()).find(|i| sure(*i))?);
    let like = |i: usize| normal(i).iter().zip(&up).all(|(a, b)| (a - b).abs() < 0.02);
    let near = |i: usize, far: usize| {
        let (x, y) = (i % width, i / width);
        (y.saturating_sub(far)..(y + far + 1).min(height))
            .flat_map(move |y| (x.saturating_sub(far)..(x + far + 1).min(width)).map(move |x| y * width + x))
    };
    /* Between lit places, or on the side of something: then it is glass that something can be seen through. */
    let glass = |i: usize| match dark(&pixels[i]) {
        true => sure(i) && (!like(i) || near(i, 1).filter(|i| !dark(&pixels[*i])).count() > 5),
        false => pixels[i][3] < 1.0,
    };
    if (0..pixels.len()).filter(|i| glass(*i)).count() * 50 > pixels.len() {
        return None;
    }
    let floor: Vec<bool> = (0..pixels.len())
        .map(|i| {
            if sure(i) || !dark(&pixels[i]) || !like(i) {
                return sure(i);
            }
            /* All shadow, or a black place on a part that lies flat: what there is more of around it. */
            near(i, 2).map(|i| if sure(i) { 1 } else if dark(&pixels[i]) { 0 } else { -1 }).sum::<i32>() > 0
        })
        .collect();

    let mut wide = 4;
    while wide < (width as f32 / 64.0 / (drawn.samples.max(1) as f32).sqrt()) as usize {
        wide *= 2;
    }
    let even = evened(width, height, wide, |i| floor[i].then(|| [0.0, 0.0, 0.0, pixels[i][3]]));
    Some(floor.iter().zip(&even).map(|(f, even)| f.then_some(even[3])).collect())
}

/// Means over the pixels that have something, with a wide bell curve made of narrow ones with holes, the last of them `wide`
/// apart. Pixels that have nothing get something from their neighbours.
fn evened(width: usize, height: usize, wide: usize, of: impl Fn(usize) -> Option<[f32; 4]>) -> Vec<[f32; 4]> {
    let mut now: Vec<[f32; 5]> = (0..width * height).map(|i| of(i).map_or([0.0; 5], |[r, g, b, a]| [r, g, b, a, 1.0])).collect();
    let mut next = now.clone();
    let mut apart = 1;
    while apart <= wide {
        for (step, side, across) in [(1, width, false), (width, height, true)] {
            for (i, to) in next.iter_mut().enumerate() {
                let at = if across { i / width } else { i % width };
                let first = i - at * step;
                let pixel = |at: usize| &now[first + at * step];
                let ends = [at.saturating_sub(2 * apart), at.saturating_sub(apart), at, at + apart, at + 2 * apart];
                let [a, b, c, d, e] = ends.map(|at| pixel(at.min(side - 1)));
                *to = std::array::from_fn(|k| (a[k] + e[k] + 4.0 * (b[k] + d[k]) + 6.0 * c[k]) / 16.0);
            }
            std::mem::swap(&mut now, &mut next);
        }
        apart *= 2;
    }
    now.iter().map(|[r, g, b, a, weight]| [r, g, b, a].map(|v| v / weight.max(1e-6))).collect()
}

/// Seconds for a million pixels, of the last picture that was cleaned: quickly, and as well as possible.
static TOOK: Mutex<[Option<f64>; 2]> = Mutex::new([None; 2]);

/// How long it will take to take the noise out of a final picture, as long as the computer does as well as the last time.
/// `None` before anything was cleaned, but for a graphics card there is a guess.
pub fn cleaning_time(width: u32, height: u32) -> Option<Duration> {
    /// So much longer it takes as well as possible: the guides are cleaned as well, with larger networks. Measured on four
    /// cores: 7.5 with a shadow on nothing, 10 without.
    const THOROUGH: f64 = 8.0;
    /// Seconds for a million pixels on a small card, an RTX 3050 for laptops.
    const CARD: f64 = 3.0;
    let [quick, thorough] = *TOOK.lock().unwrap_or_else(PoisonError::into_inner);
    let pixels = (width as usize + 2 * RIM) as f64 * (height as usize + 2 * RIM) as f64;
    let card = matches!(card_state(), CardState::Ready(_)).then_some(CARD);
    thorough.or(card).or(quick.map(|t| t * THOROUGH)).map(|t| Duration::from_secs_f64((t * pixels * 1e-6).min(1e9)))
}

/// The networks for one purpose, made when they are needed first.
pub(crate) struct Cleaner {
    last: bool,
    /// Smaller networks for all but the light.
    film: bool,
    threads: usize,
    filters: Option<Filters>,
}

struct Filters {
    color: Filter,
    /// For the shadows on a clear backdrop, if it is another one.
    shadow: Option<Filter>,
    /// Clean the guides first. Only for the last picture: it takes twice as long again.
    guides: Option<(Filter, Filter)>,
}

fn fault(error: render_denoise::Error) -> Error {
    Error::Internal(format!("noise removal: {error}"))
}

impl Cleaner {
    /// `last`: as good as can be, for a picture that is finished; otherwise quick. 0 threads: all.
    pub fn new(last: bool, threads: usize) -> Self {
        let threads = if threads == 0 { std::thread::available_parallelism().map_or(1, |n| n.get()) } else { threads };
        Cleaner { last, film: false, threads, filters: None }
    }

    /// For the pictures of a film: with smaller networks for the guides and for shadows on a clear backdrop, which takes about 0.6
    /// times as long. The difference is smaller than the noise that is left.
    pub fn film(threads: usize) -> Self {
        Cleaner { film: true, ..Cleaner::new(true, threads) }
    }

    fn filter(&self, main: Main, guides: bool, clean_guides: bool) -> Result<Filter> {
        let quality = match main {
            _ if !self.last => Quality::Fast,
            Main::Albedo | Main::Normal if self.film => Quality::Balanced,
            _ => Quality::High,
        };
        self.filter_of(quality, main, guides, clean_guides)
    }

    fn filter_of(&self, quality: Quality, main: Main, guides: bool, clean_guides: bool) -> Result<Filter> {
        let mut filter = Filter::new(main, guides, guides, clean_guides, quality).map_err(fault)?;
        filter.threads = self.threads;
        filter.max_memory = Some(MEMORY);
        filter.engine = Some(std::sync::Arc::new(crate::card::Cleaning));
        Ok(filter)
    }

    /// The whole picture without noise, multiplied with alpha like the one that goes in. `None` when `go_on` said no.
    pub fn clean(&mut self, drawn: &Drawn, go_on: &(dyn Fn() -> bool + Sync)) -> Result<Option<Vec<[f32; 4]>>> {
        let missing = || Error::Internal("noise removal: the picture has no guides".into());
        let large = with_rim(drawn, drawn.guides.as_ref().ok_or_else(missing)?);
        let begin = Instant::now();
        let clean = self.clean_all(&large, large.guides.as_ref().ok_or_else(missing)?, go_on)?;
        /* While the card draws, the processor takes the noise out. That says nothing about a final picture, where the card does. */
        let instead = matches!(card_state(), CardState::Ready(_)) && !matches!(card_cleaned(), Some(Ok(())));
        /* Small pictures take longer for each pixel, and are made while other work goes on. */
        if clean.is_some() && !instead && !drawn.coarse {
            let time = begin.elapsed().as_secs_f64() / (large.width * large.height) as f64 * 1e6;
            TOOK.lock().unwrap_or_else(PoisonError::into_inner)[self.last as usize] = Some(time);
        }
        Ok(clean.map(|clean| {
            let rows = clean.chunks_exact(large.width).skip(RIM).take(drawn.height);
            rows.flat_map(|row| &row[RIM..RIM + drawn.width]).copied().collect()
        }))
    }

    fn clean_all(&mut self, drawn: &Drawn, guides: &Guides, go_on: &(dyn Fn() -> bool + Sync)) -> Result<Option<Vec<[f32; 4]>>> {
        let (width, height) = (drawn.width, drawn.height);
        if self.filters.is_none() {
            let guides = match self.last {
                true => Some((self.filter(Main::Albedo, false, false)?, self.filter(Main::Normal, false, false)?)),
                false => None,
            };
            let color = self.filter(Main::Color, true, self.last)?;
            let shadow = match self.film {
                true => Some(self.filter_of(Quality::Balanced, Main::Color, true, true)?),
                false => None,
            };
            self.filters = Some(Filters { color, shadow, guides });
        }
        let filters = self.filters.as_ref().expect("made above");
        let run = |filter: &Filter, images: &Images| -> Result<Option<Vec<f32>>> {
            let mut output = vec![0.0f32; 3 * width * height];
            match filter.execute(images, &mut output, &|_| go_on()) {
                Ok(()) => Ok(Some(output)),
                Err(render_denoise::Error::Cancelled) => Ok(None),
                Err(error) => Err(fault(error)),
            }
        };

        let (albedo, normal) = match &filters.guides {
            Some((albedo, normal)) => {
                let Some(a) = run(albedo, &Images::alone(Image::new(&guides.albedo, width, height)))? else { return Ok(None) };
                let Some(n) = run(normal, &Images::alone(Image::new(&guides.normal, width, height)))? else { return Ok(None) };
                (a, n)
            }
            None => (guides.albedo.clone(), guides.normal.clone()),
        };
        /* A shadow on a clear backdrop is all in alpha. The networks know light, so they get what is left of it on the floor.
         * Of very few samples they make blotches on white paper; a shadow is soft enough for something simpler. */
        let floor = if !self.last && drawn.samples < FEW { soft_shadow(drawn, guides) } else { None };
        /* And they would mix the black of the clear backdrop into the edges of the parts, so these go on for a bit. */
        let light = match &floor {
            Some(floor) => {
                let on = evened(width, height, 2, |i| floor[i].is_none().then(|| drawn.linear[i]));
                &floor.iter().zip(on).zip(drawn.linear.iter()).map(|((f, on), old)| if f.is_some() { on } else { *old }).collect()
            }
            None => &*drawn.linear,
        };
        let color = Image { pixel_stride: 4, row_stride: 4 * width, ..Image::new(light.as_flattened(), width, height) };
        let images = Images {
            main: color,
            albedo: Some(Image::new(&albedo, width, height)),
            normal: Some(Image::new(&normal, width, height)),
        };
        let Some(color) = run(&filters.color, &images)? else { return Ok(None) };

        let alpha = if floor.is_some() {
            None
        } else if drawn.linear.iter().any(|pixel| HALF_CLEAR.contains(&pixel[3])) {
            let input: Vec<f32> = drawn.linear.iter().flat_map(|pixel| [1.0 - pixel[3]; 3]).collect();
            let Some(light) = run(filters.shadow.as_ref().unwrap_or(&filters.color), &Images { main: Image::new(&input, width, height), ..images })? else {
                return Ok(None);
            };
            Some(light)
        } else {
            None
        };

        let glass = alpha.as_ref().map(|light| glass(width, height, |i| drawn.linear[i][3], |i| 1.0 - light[3 * i]));
        let pixels = color.as_chunks::<3>().0.iter().zip(drawn.linear.iter()).enumerate();
        let clean = pixels.map(|(i, ([r, g, b], old))| {
            if let Some(alpha) = floor.as_ref().and_then(|floor| floor[i]) {
                return if alpha > VEIL { [0.0, 0.0, 0.0, alpha] } else { [0.0; 4] };
            }
            let alpha = match &alpha {
                None => old[3],
                Some(light) => {
                    let alpha = 1.0 - light[3 * i];
                    /* All of a part is there. In a shadow and in glass a pixel can have all or nothing by chance. */
                    let solid = old[3] >= HALF_CLEAR.end && alpha > SOLID && !glass.as_ref().is_some_and(|glass| glass[i]);
                    if solid { old[3] } else { alpha.min(1.0) }
                }
            };
            /* No light from the edge of a part beside it, and no veil over the whole backdrop. */
            if alpha > VEIL { [*r, *g, *b, alpha] } else { [0.0; 4] }
        });
        Ok(Some(clean.collect()))
    }
}

/// Where the backdrop shines through a part. There some samples hit it and others do not, so that pixels in the middle of the part
/// lack some alpha, and those beside them have all of it only by chance. `old` and `clean` are the alpha with and without noise.
fn glass(width: usize, height: usize, old: impl Fn(usize) -> f32, clean: impl Fn(usize) -> f32) -> Vec<bool> {
    let around = |i: usize, far: usize| {
        let (x, y) = (i % width, i / width);
        let columns = x.saturating_sub(far)..(x + far + 1).min(width);
        (y.saturating_sub(far)..(y + far + 1).min(height)).flat_map(move |y| columns.clone().map(move |x| y * width + x))
    };
    let mut glass = vec![false; width * height];
    for i in 0..width * height {
        /* At the edge of a solid part a pixel lacks some as well, but there it ends. */
        if HALF_CLEAR.contains(&old(i)) && clean(i) > SOLID && around(i, 1).all(|i| clean(i) > 0.8) {
            around(i, 3).for_each(|i| glass[i] = true);
        }
    }
    glass
}

/// `strength` of the clean picture and the rest of the one with noise.
pub(crate) fn mix(noisy: &[[f32; 4]], clean: &[[f32; 4]], strength: f64) -> Vec<[f32; 4]> {
    let part = strength as f32;
    let mix = |a: f32, b: f32| if a.is_finite() { a + (b - a) * part } else { b };
    noisy.iter().zip(clean).map(|(a, b)| std::array::from_fn(|i| mix(a[i], b[i]))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Left a solid part, right one that lets a twentieth of the backdrop through, and nothing around them.
    #[test]
    fn glass_is_told_from_solid_parts() {
        let (width, height) = (60, 30);
        let part = |i: usize| match (i % width, i / width) {
            (_, 0..5 | 25..) | (0..5 | 55.., _) => 0.0,
            (5, _) => 0.93,
            (6..30, _) => 1.0,
            _ => 0.95,
        };
        /* Two of five pixels got all by chance. */
        let old = |i: usize| if part(i) == 0.95 { [1.0, 0.9, 0.93, 1.0, 0.92][(i % width + 2 * (i / width)) % 5] } else { part(i) };
        let glass = glass(width, height, old, part);
        for i in 0..width * height {
            match (i % width, i / width) {
                (6..27, 5..25) => assert!(!glass[i], "solid at {i}"),
                (31..54, 6..24) => assert!(glass[i], "glass at {i}"),
                _ => {}
            }
        }
    }

    #[test]
    fn the_rim_is_a_mirror() {
        let side: Vec<usize> = (RIM - 3..RIM + 8).map(|i| mirrored(i, 5)).collect();
        assert_eq!(side, [2, 1, 0, 0, 1, 2, 3, 4, 4, 3, 2]);
        /* Also when the picture is smaller than the rim. */
        assert!((0..3 + 2 * RIM).all(|i| mirrored(i, 3) < 3));
        assert!((0..1 + 2 * RIM).all(|i| mirrored(i, 1) == 0));
    }

    /// A grey floor with noise gets as even at the edges and in the corners as in the middle.
    #[test]
    fn corners_get_clean() {
        let (width, height) = (120, 88);
        let mut state = 1u64;
        let mut chance = || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 40) as f32 / (1u64 << 24) as f32
        };
        let mut worst = [0.0f32; 2];
        for _ in 0..3 {
            let linear = (0..width * height).map(|_| [0.2 + 0.4 * chance(); 3]).map(|[r, g, b]| [r, g, b, 1.0]).collect();
            let guides = Guides { albedo: vec![0.5; 3 * width * height], normal: [0.0, 0.0, 1.0].repeat(width * height) };
            let drawn = Drawn { width, height, samples: 4, coarse: false, linear: std::sync::Arc::new(linear), guides: Some(guides), places: None };
            let clean = Cleaner::new(true, 0).clean(&drawn, &|| true).unwrap().unwrap();
            assert_eq!(clean.len(), width * height);
            for (i, pixel) in clean.iter().enumerate() {
                let (x, y) = (i % width, i / width);
                let edge = x < 2 || y < 2 || x >= width - 2 || y >= height - 2;
                let off = (pixel[0] - 0.4).abs();
                worst[edge as usize] = worst[edge as usize].max(off);
            }
        }
        println!("off at most {worst:?}");
        let [one, four] = [(100, 100), (232, 232)].map(|(w, h)| cleaning_time(w, h).unwrap().as_secs_f64());
        assert!(one > 0.0 && four > 3.0 * one);
        assert!(worst[1] < 1.5 * worst[0].max(0.01), "{worst:?}");
    }
}
