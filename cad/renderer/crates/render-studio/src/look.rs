/* SPDX-License-Identifier: Apache-2.0 */

//! From light to the screen.
//!
//! `Curve::Film` works as AgX does, the way from light to screen that Blender uses, but calculates the steps itself:
//! 1. Every colour is mixed with a little of the others ([`INSET`]). Without that a bright red would stay pure red until it
//!    is suddenly white; with it, it slowly becomes lighter, as on film.
//! 2. Brightness is counted in stops (doublings) from [`DARKEST`] to [`BRIGHTEST`], relative to a grey of 0.18.
//! 3. An S-shaped curve gives how bright the screen is: straight around the grey with the slope [`SLOPE`], and gently bent
//!    towards black and white (`x / (1 + x^p)^(1/p)` with p = [`BEND`]). Nothing is cut off up to 6.5 stops above the grey.
//! 4. The mixing of the first step is taken back, all but a little, and saturation is set.

use crate::error::{Result, within};

/// How light becomes a picture for the screen. Changing it does not render anything again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// In stops: 1 is twice as bright, -1 half.
    pub exposure: f64,
    pub curve: Curve,
    /// 1 as it is meant. Only for `Curve::Film`.
    pub contrast: f64,
    /// 1 as it is meant, 0 is black and white. Only for `Curve::Film`.
    pub saturation: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    /// Like a photograph: bright places keep their colour and their detail. A colour of 1 is not quite white then.
    Film,
    /// Every number is shown as it is, and what is brighter than 1 is cut off. For exact colours.
    Plain,
}

impl Default for Look {
    fn default() -> Self {
        Look { exposure: 0.0, curve: Curve::Film, contrast: 1.0, saturation: 1.0 }
    }
}

impl Look {
    pub fn plain() -> Self {
        Look { curve: Curve::Plain, ..Default::default() }
    }

    pub(crate) fn check(&self) -> Result<()> {
        within("the exposure", self.exposure, -30.0, 30.0)?;
        within("the contrast", self.contrast, 0.4, 3.0)?;
        within("the saturation", self.saturation, 0.0, 3.0)
    }
}

/// How much of the linear sRGB red, green and blue comes into each colour. Together 0.2.
const INSET: [f32; 3] = [0.0424, 0.0784, 0.0792];
const DARKEST: f64 = -10.0;
const BRIGHTEST: f64 = 6.5;
const GREY: f64 = 0.18;
const SLOPE: f64 = 2.35;
const BEND: f64 = 1.5;
/// How much of the mixing is taken back.
const OUTSET: f32 = 0.92;
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

const STEPS: usize = 4096;

/// A [`Look`] worked out for many pixels.
pub(crate) struct Developer {
    gain: f32,
    curve: Curve,
    saturation: f32,
    /// Light on the screen for the stops from `DARKEST` to `BRIGHTEST`.
    film: Vec<f32>,
}

fn s_curve(x: f64, contrast: f64) -> f64 {
    let (px, py) = (-DARKEST / (BRIGHTEST - DARKEST), GREY.powf(1.0 / 2.2));
    let slope = (SLOPE * contrast).max(1.02 * (py / px).max((1.0 - py) / (1.0 - px)));
    /* How far the bent line may go so that it ends exactly in the corner. */
    let reach = |run: f64, rise: f64| rise / (1.0 - (rise / (slope * run)).powf(BEND)).powf(1.0 / BEND);
    let bent = |x: f64| x / (1.0 + x.powf(BEND)).powf(1.0 / BEND);
    if x < px {
        let reach = reach(px, py);
        py - reach * bent(slope * (px - x) / reach)
    } else {
        let reach = reach(1.0 - px, 1.0 - py);
        py + reach * bent(slope * (x - px) / reach)
    }
}

pub(crate) fn encode_srgb(v: f32) -> f32 {
    if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

impl Developer {
    pub fn new(look: &Look) -> Self {
        let film = |i: usize| s_curve(i as f64 / STEPS as f64, look.contrast).clamp(0.0, 1.0).powf(2.2) as f32;
        Developer {
            gain: 2.0f64.powf(look.exposure) as f32,
            curve: look.curve,
            saturation: look.saturation as f32,
            film: if look.curve == Curve::Film { (0..=STEPS).map(film).collect() } else { Vec::new() },
        }
    }

    fn film(&self, light: f32) -> f32 {
        let stops = (light / GREY as f32).max(1e-12).log2();
        let x = ((stops - DARKEST as f32) / (BRIGHTEST - DARKEST) as f32).clamp(0.0, 1.0) * STEPS as f32;
        let i = (x as usize).min(STEPS - 1);
        self.film[i] + (self.film[i + 1] - self.film[i]) * (x - i as f32)
    }

    /// Light of the scene to light of the screen, 0 to 1.
    pub fn develop(&self, color: [f32; 3]) -> [f32; 3] {
        /* `max` also makes 0 of what is no number. */
        let color = color.map(|v| (v * self.gain).max(0.0).min(1e12));
        match self.curve {
            Curve::Plain => color.map(|v| v.min(1.0)),
            Curve::Film => {
                let inset: f32 = INSET.iter().sum();
                let mixed: f32 = (0..3).map(|k| INSET[k] * color[k]).sum();
                let color = color.map(|v| self.film(v * (1.0 - inset) + mixed));
                /* The other way round: `v = (w - mixed) / (1 - inset)`, where `mixed` is the same for `w` as for `v`. */
                let inset = inset * OUTSET;
                let mixed: f32 = (0..3).map(|k| INSET[k] * OUTSET * color[k]).sum();
                let color = color.map(|v| (v - mixed) / (1.0 - inset));
                let grey: f32 = (0..3).map(|k| LUMA[k] * color[k]).sum();
                color.map(|v| (grey + (v - grey) * self.saturation).clamp(0.0, 1.0))
            }
        }
    }

    /// `pixels` red, green, blue and what is not clear, the colours multiplied with it already. The result is for files and
    /// windows: sRGB, colours not multiplied.
    pub fn to_srgb8(&self, pixels: &[[f32; 4]], width: usize, threads: usize) -> Vec<u8> {
        let mut out = vec![0u8; pixels.len() * 4];
        if pixels.is_empty() {
            return out;
        }
        let rows = pixels.len() / width;
        let part = rows.div_ceil(threads.max(1)).max(16) * width;
        std::thread::scope(|scope| {
            for (k, (from, to)) in pixels.chunks(part).zip(out.chunks_mut(part * 4)).enumerate() {
                let mut work = move || {
                    for (i, (pixel, bytes)) in from.iter().zip(to.as_chunks_mut::<4>().0).enumerate() {
                        let i = k * part + i;
                        let (color, alpha) = self.edge(pixels, width, i).unwrap_or_else(|| self.screen(pixel));
                        let half = if self.curve == Curve::Film { dither(i % width, i / width) } else { 0.5 };
                        let color = color.map(|v| (v * 255.0 + half) as u8);
                        *bytes = [color[0], color[1], color[2], (alpha * 255.0 + 0.5) as u8];
                    }
                };
                if part >= pixels.len() { work() } else { std::mem::drop(scope.spawn(work)) }
            }
        });
        out
    }

    /// Where a part covers half a pixel and its shadow the rest. Pages lay such a pixel over their own colour in sRGB and not in
    /// light, and there half of the light is much more than half as bright: a bright line around the part. So the pixel gets
    /// as much of the part's colour in sRGB as the part covers of it. How much that is says alpha, for the shadow beside it is
    /// known. `None` for all other pixels, also at edges without a shadow: there alpha is what the part covers.
    pub fn edge(&self, pixels: &[[f32; 4]], width: usize, i: usize) -> Option<([f32; 3], f32)> {
        const SOLID: f32 = 0.9999;
        let bright = |p: &[f32; 4]| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
        let (alpha, light) = (pixels[i][3], bright(&pixels[i]));
        if alpha.is_nan() || alpha >= SOLID || light.is_nan() {
            return None;
        }
        let (x, y) = (i % width, i / width);
        let near = || {
            let columns = x.saturating_sub(2)..(x + 3).min(width);
            (y.saturating_sub(2)..(y + 3).min(pixels.len() / width)).flat_map(move |v| &pixels[v * width..][columns.clone()])
        };
        let most = near().map(bright).fold(0.0, f32::max);
        if most <= 1e-4 {
            return None;
        }
        /* The shadow is what most of the pixels without a part say. For noise removal leaves pits in it along the edge. */
        let (mut shadows, mut count) = ([0.0f32; 25], 0);
        for pixel in near().filter(|pixel| bright(pixel) < 0.02 * most && pixel[3] < SOLID) {
            shadows[count] = pixel[3].max(0.0);
            count += 1;
        }
        let shadows = &mut shadows[..count];
        shadows.sort_unstable_by(f32::total_cmp);
        let shadow = *shadows.get(count / 2)?;
        if shadow < 0.01 {
            return None;
        }
        let covers = ((alpha - shadow) / (1.0 - shadow)).max(1e-3);
        let alpha = alpha.max(shadow);
        if light <= 1e-4 {
            return Some(([0.0; 3], alpha));
        }
        /* Colour and alpha got their noise removed one by one, and do not fit each other to the last bit. So the part is not
           brighter or darker here than where there is nothing else. */
        let solid = || near().filter(|pixel| pixel[3] >= SOLID).map(bright);
        let (low, high) = (solid().fold(f32::MAX, f32::min), solid().fold(0.0, f32::max));
        let part = if high > 0.0 { (light / covers).clamp(low, high) } else { light / covers.max(0.05) };
        /* Far too little light for that: the shadow is darker here than around, as where the part touches the ground. Then the
           part covers less than it seemed. */
        const FITS: f32 = 0.75;
        let covers = covers * (light / (covers * part * FITS)).min(1.0);
        let [r, g, b, _] = pixels[i].map(|v| v / light * part);
        let color = self.screen(&[r, g, b, 1.0]).0;
        Some((color.map(|v| v * covers / alpha), alpha))
    }

    /// sRGB from 0 to 1, not multiplied, and how opaque.
    pub fn screen(&self, pixel: &[f32; 4]) -> ([f32; 3], f32) {
        let alpha = if pixel[3] >= 0.0 { pixel[3].min(1.0) } else { 0.0 };
        if alpha <= 0.0 {
            return ([0.0; 3], 0.0);
        }
        let color = [pixel[0], pixel[1], pixel[2]].map(|v| v / alpha);
        (self.develop(color).map(encode_srgb), alpha)
    }
}

/// From 0 to 1, different for neighbours: turns the steps between two shades of a soft gradient into a fine grain that
/// nobody sees. (Interleaved gradient noise.)
fn dither(x: usize, y: usize) -> f32 {
    let v = 0.06711056 * x as f64 + 0.00583715 * y as f64;
    ((52.9829189 * v.fract()).fract()) as f32 * 0.998 + 0.001
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_is_an_s_through_grey() {
        for contrast in [0.4, 1.0, 1.4, 3.0] {
            assert!(s_curve(0.0, contrast).abs() < 1e-9 && (s_curve(1.0, contrast) - 1.0).abs() < 1e-9, "{contrast}");
            let px = -DARKEST / (BRIGHTEST - DARKEST);
            assert!((s_curve(px, contrast).powf(2.2) - GREY).abs() < 1e-9);
            let values: Vec<f64> = (0..=1000).map(|i| s_curve(i as f64 / 1000.0, contrast)).collect();
            assert!(values.windows(2).all(|v| v[0] < v[1]), "always brighter");
        }
        /* The slope around the grey is what it says. */
        let px = -DARKEST / (BRIGHTEST - DARKEST);
        assert!(((s_curve(px + 1e-5, 1.0) - s_curve(px - 1e-5, 1.0)) / 2e-5 - SLOPE).abs() < 1e-2);
    }

    /// Laid on white in sRGB, nothing is brighter than both.
    #[test]
    fn the_edge_of_a_part_before_its_shadow_has_no_bright_line() {
        let (part, shadow) = (0.5f32, 0.6f32);
        let pixel = |k: f32| [k * part, k * part, k * part, k + (1.0 - k) * shadow];
        for k in [0.1f32, 0.25, 0.5, 0.75, 0.9] {
            let pixels = [pixel(0.0), pixel(k), pixel(1.0)];
            let shown = Developer::new(&Look::default()).to_srgb8(&pixels, 3, 1);
            let on_paper = |p: &[u8; 4]| (p[0] as f32 * p[3] as f32 + 255.0 * (255.0 - p[3] as f32)) / 255.0;
            let paper: Vec<f32> = shown.as_chunks::<4>().0.iter().map(on_paper).collect();
            let expected = paper[0] + (paper[2] - paper[0]) * k;
            assert!((paper[1] - expected).abs() < 2.0, "{k}: {paper:?}, not {expected}");
        }
    }

    /// Without a shadow beside it an edge is what it always was, and a pit in a shadow is only filled beside a part.
    #[test]
    fn edges_without_a_shadow_stay_as_they_are() {
        let film = Developer::new(&Look::default());
        let part = |k: f32| [0.5 * k, 0.4 * k, 0.3 * k, k];
        let clear = [0.0f32; 4];
        assert!(film.edge(&[clear, part(0.4), part(1.0)], 3, 1).is_none());
        let (dark, pit) = ([0.0, 0.0, 0.0, 0.3], [0.0, 0.0, 0.0, 0.01]);
        assert_eq!(film.edge(&[dark, dark, dark, pit, part(1.0)], 5, 3), Some(([0.0; 3], 0.3)));
        assert!(film.edge(&[dark, dark, pit, dark, dark], 5, 2).is_none());
        /* What is no number does no harm. */
        assert!(film.edge(&[dark, [f32::NAN; 4], part(1.0)], 3, 1).is_none());
        assert!(film.edge(&[[f32::NAN; 4], part(0.5), dark], 3, 1).is_some_and(|(c, a)| a.is_finite() && c.iter().all(|v| v.is_finite())));
    }

    /// A thin dark line where a part touches the ground, darker than the shadow around it, stays one.
    #[test]
    fn the_line_below_a_part_stays_dark() {
        let film = Developer::new(&Look::default());
        let (shadow, part) = ([0.0, 0.0, 0.0, 0.3], [0.4, 0.4, 0.4, 1.0]);
        for covers in [0.1f32, 0.3, 0.5] {
            let line = [0.4 * covers, 0.4 * covers, 0.4 * covers, 0.98];
            let (color, alpha) = film.edge(&[shadow, shadow, line, part, part], 5, 2).unwrap();
            let whole = film.screen(&part).0[0];
            assert!(alpha == 0.98 && color[0] * alpha < whole * covers * 1.4, "{covers}: {color:?} of {whole}");
        }
    }

    #[test]
    fn grey_stays_grey_and_bright_colours_become_light() {
        let film = Developer::new(&Look::default());
        for v in [0.001, 0.18, 1.0, 5.0, 1e6] {
            let [r, g, b] = film.develop([v; 3]);
            assert!((r - g).abs() < 1e-5 && (g - b).abs() < 1e-5);
        }
        assert!((film.develop([0.18; 3])[0] - 0.18).abs() < 1e-3);
        let red = film.develop([40.0, 0.4, 0.4]);
        let dark = film.develop([0.2, 0.002, 0.002]);
        assert!(red[1] > 0.1 && dark[1] < 0.01, "{red:?} {dark:?}");
        for bad in [f32::NAN, f32::INFINITY, -1.0] {
            assert!(film.develop([bad, 0.5, 0.5]).iter().all(|v| (0.0..=1.0).contains(v)));
        }
    }

    #[test]
    fn plain_is_srgb() {
        let plain = Developer::new(&Look::plain());
        let bytes = plain.to_srgb8(&[[0.0, 1.0, 7.0, 1.0], [0.5029, 0.0, 0.0, 1.0], [0.25, 0.0, 0.0, 0.5], [0.0; 4]], 2, 3);
        assert_eq!(bytes, [0, 255, 255, 255, 188, 0, 0, 255, 188, 0, 0, 128, 0, 0, 0, 0]);
        let brighter = Developer::new(&Look { exposure: 1.0, ..Look::plain() });
        assert!((brighter.develop([0.25; 3])[0] - 0.5).abs() < 1e-7);
    }

    #[test]
    fn threads_do_not_change_anything() {
        let pixels: Vec<[f32; 4]> = (0..64 * 100).map(|i| [i as f32 * 1e-4, 0.3, 0.1, 1.0]).collect();
        let film = Developer::new(&Look::default());
        let one = film.to_srgb8(&pixels, 64, 1);
        assert!([2, 3, 7].iter().all(|threads| film.to_srgb8(&pixels, 64, *threads) == one));
    }
}
