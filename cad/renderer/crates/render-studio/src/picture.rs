/* SPDX-License-Identifier: Apache-2.0 */

//! A finished picture, or one that still gets better.

use std::path::Path;
use std::sync::Arc;

use crate::error::{Error, Result, within};
use crate::look::{Developer, Look};
use crate::steady::Seen;

/// A picture, rows from the top. A copy of it is free.
#[derive(Clone)]
pub struct Picture {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) samples: u32,
    pub(crate) scene: u64,
    pub(crate) clear: bool,
    pub(crate) look: Look,
    /// As it is shown: a mixture of the next two.
    pub(crate) linear: Arc<Vec<[f32; 4]>>,
    pub(crate) noisy: Arc<Vec<[f32; 4]>>,
    pub(crate) clean: Option<Arc<Vec<[f32; 4]>>>,
    pub(crate) strength: f64,
    pub(crate) srgb: Arc<Vec<u8>>,
    /// Only for a film.
    pub(crate) seen: Option<Arc<Seen>>,
}

/// What a picture is made of.
pub(crate) struct Light {
    pub noisy: Arc<Vec<[f32; 4]>>,
    pub clean: Option<Arc<Vec<[f32; 4]>>>,
    pub strength: f64,
}

impl Picture {
    /// While a [`View`](crate::View) begins, this is less than what was asked for: draw it larger then.
    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// How many paths of light went through each pixel; with a noise threshold, how many at most.
    pub fn samples(&self) -> u32 {
        self.samples
    }

    /// What [`View::show`](crate::View::show) gave back for the scene that this is a picture of. 0 for [`render`](crate::render).
    pub fn scene(&self) -> u64 {
        self.scene
    }

    pub fn look(&self) -> &Look {
        &self.look
    }

    /// For the screen: red, green, blue, alpha for each pixel, sRGB, the colours not multiplied with alpha.
    pub fn srgb(&self) -> &[u8] {
        &self.srgb
    }

    /// The light itself, before exposure and curve: linear red, green and blue (of sRGB), multiplied with alpha, and alpha.
    pub fn linear(&self) -> &[[f32; 4]] {
        &self.linear
    }

    /// The same light with another look.
    pub fn with_look(&self, look: Look) -> Result<Picture> {
        look.check()?;
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let srgb = Arc::new(Developer::new(&look).to_srgb8(&self.linear, self.width, threads));
        Ok(Picture { look, srgb, ..self.clone() })
    }

    /// How much of the noise was taken out, 0 to 1. 0 also for a picture that has not been cleaned yet.
    pub fn cleaned(&self) -> f64 {
        if self.clean.is_some() { self.strength } else { 0.0 }
    }

    /// The same picture with more or less of the noise taken out, 0 to 1; 0 is what the renderer itself made. Nothing is
    /// rendered again. An error if noise removal was switched off when the picture was made.
    pub fn with_clean(&self, strength: f64) -> Result<Picture> {
        within("the strength of noise removal", strength, 0.0, 1.0)?;
        if self.clean.is_none() && strength > 0.0 {
            return Err(Error::Unknown("clean version of the picture"));
        }
        let light = Light { noisy: self.noisy.clone(), clean: self.clean.clone(), strength };
        let picture = self.clone();
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        Ok(picture.lit(light, &Developer::new(&self.look), threads))
    }

    /// With other light.
    pub(crate) fn lit(self, light: Light, developer: &Developer, threads: usize) -> Picture {
        let Light { noisy, clean, strength } = light;
        let linear = match &clean {
            Some(clean) if strength >= 1.0 => clean.clone(),
            Some(clean) if strength > 0.0 => Arc::new(crate::clean::mix(&noisy, clean, strength)),
            _ => noisy.clone(),
        };
        let srgb = Arc::new(developer.to_srgb8(&linear, self.width, threads));
        Picture { linear, noisy, clean, strength, srgb, ..self }
    }

    /// As on the screen. With alpha if the backdrop is clear.
    pub fn to_png(&self) -> Vec<u8> {
        if self.clear {
            return crate::png::write(self.width, self.height, 4, 8, &self.srgb);
        }
        let colors: Vec<u8> = self.srgb.as_chunks::<4>().0.iter().flat_map(|[r, g, b, _]| [*r, *g, *b]).collect();
        crate::png::write(self.width, self.height, 3, 8, &colors)
    }

    /// The same with 16 bits for each colour, for work in another program.
    pub fn to_png16(&self) -> Vec<u8> {
        let developer = Developer::new(&self.look);
        let channels = if self.clear { 4 } else { 3 };
        let mut data = Vec::with_capacity(self.linear.len() * channels * 2);
        for (i, pixel) in self.linear.iter().enumerate() {
            let edge = developer.edge(&self.linear, self.width, i);
            let ([r, g, b], alpha) = edge.unwrap_or_else(|| developer.screen(pixel));
            let values = [r, g, b, alpha].map(|v| (v * 65535.0 + 0.5) as u16);
            data.extend(values[..channels].iter().flat_map(|v| v.to_be_bytes()));
        }
        crate::png::write(self.width, self.height, channels, 16, &data)
    }

    /// The light itself, without exposure and curve, as 32-bit numbers.
    pub fn to_exr(&self) -> Vec<u8> {
        crate::exr::write(self.width, self.height, &self.linear, self.clear)
    }

    /// `.png`, or `.exr` for the light itself. A file that is there already is only replaced by a whole one.
    pub fn save(&self, file: impl AsRef<Path>) -> Result<()> {
        let file = file.as_ref();
        let ending = file.extension().map(|ending| ending.to_string_lossy().to_ascii_lowercase());
        let data = match ending.as_deref() {
            Some("png") => self.to_png(),
            Some("exr") => self.to_exr(),
            _ => return Err(Error::File(format!("{}: the name has to end in .png or .exr", file.display()))),
        };
        save(file, &data)
    }
}

pub(crate) fn save(file: &Path, data: &[u8]) -> Result<()> {
    let wrong = |error: std::io::Error| Error::File(format!("{}: {error}", file.display()));
    let mut part = file.as_os_str().to_owned();
    part.push(format!(".{}.part", std::process::id()));
    let part = Path::new(&part);
    let done = std::fs::write(part, data).and_then(|()| std::fs::rename(part, file));
    done.map_err(|error| {
        let _ = std::fs::remove_file(part);
        wrong(error)
    })
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({}x{}, {} samples)", self.width, self.height, self.samples)
    }
}

/// Largest width and height, and most pixels: 16 bytes for the light and about 30 for the work on it are needed for each.
const MOST: u32 = 32768;
const MOST_PIXELS: u64 = 1 << 28;

pub(crate) fn check_size(width: u32, height: u32) -> Result<()> {
    within("the width of the picture", width.into(), 1.0, MOST.into())?;
    within("the height of the picture", height.into(), 1.0, MOST.into())?;
    if u64::from(width) * u64::from(height) > MOST_PIXELS {
        return Err(Error::Number(format!("a picture of {width} x {height} pixels is too large")));
    }
    Ok(())
}
