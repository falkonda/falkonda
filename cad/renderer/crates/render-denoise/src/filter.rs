//! The way in: a filter is made for a kind of input and can then clean any number of pictures.

use std::sync::{Arc, Mutex};

use crate::cpu::{Eight, Memory, Runner};
use crate::engine::Engine;
use crate::exposure;
use crate::lanes::{Lanes, Machine, run};
use crate::network::{ALIGNMENT, Network};
use crate::transfer;
use crate::tza::Damaged;
use crate::weights::Weights;

/// Why a picture cannot be cleaned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// There is no network for these pictures together, such as a normal without an albedo.
    Combination,
    /// The size of a picture does not fit to its numbers or to the other pictures.
    Size(&'static str),
    Weights(Damaged),
    /// `monitor` said that it should stop.
    Cancelled,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Combination => write!(f, "invalid combination of input features"),
            Error::Size(what) => write!(f, "the size of the {what} is wrong"),
            Error::Weights(damaged) => damaged.fmt(f),
            Error::Cancelled => write!(f, "noise removal was cancelled"),
        }
    }
}

impl std::error::Error for Error {}

impl From<Damaged> for Error {
    fn from(damaged: Damaged) -> Error {
        Error::Weights(damaged)
    }
}

/// What the picture to be cleaned shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Main {
    /// Light of any brightness.
    Color,
    /// Colours of surfaces, 0 to 1.
    Albedo,
    /// Directions, -1 to 1.
    Normal,
}

/// How large the network is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Quality {
    Fast,
    Balanced,
    #[default]
    High,
}

/// A picture that lies somewhere in a list of numbers, three for each pixel.
#[derive(Clone, Copy, Debug)]
pub struct Image<'a> {
    pub data: &'a [f32],
    /// Where the first pixel is.
    pub offset: usize,
    /// Numbers from a pixel to the next, and from a row to the next.
    pub pixel_stride: usize,
    pub row_stride: usize,
    pub width: usize,
    pub height: usize,
}

impl<'a> Image<'a> {
    /// A picture whose pixels lie one after the other.
    pub fn new(data: &'a [f32], width: usize, height: usize) -> Image<'a> {
        Image { data, offset: 0, pixel_stride: 3, row_stride: 3 * width, width, height }
    }

    #[inline(always)]
    pub fn pixel(&self, x: usize, y: usize) -> [f32; 3] {
        let at = self.offset + y * self.row_stride + x * self.pixel_stride;
        [self.data[at], self.data[at + 1], self.data[at + 2]]
    }

    /// Whether all pixels are there.
    fn is_whole(&self) -> bool {
        if self.width == 0 || self.height == 0 {
            return true;
        }
        let last = (self.height - 1)
            .checked_mul(self.row_stride)
            .and_then(|at| at.checked_add((self.width - 1).checked_mul(self.pixel_stride)?))
            .and_then(|at| at.checked_add(self.offset)?.checked_add(3));
        last.is_some_and(|last| last <= self.data.len())
    }
}

/// The pictures that go in together, all of the same size.
#[derive(Clone, Copy, Debug)]
pub struct Images<'a> {
    pub main: Image<'a>,
    pub albedo: Option<Image<'a>>,
    pub normal: Option<Image<'a>>,
}

impl<'a> Images<'a> {
    pub fn alone(main: Image<'a>) -> Images<'a> {
        Images { main, albedo: None, normal: None }
    }
}

/// Pixels of a tile, at most, if nothing else is asked for: the limit of the library.
const TILE_PIXELS: usize = 2160 * 2160;

pub struct Filter {
    main: Main,
    albedo: bool,
    normal: bool,
    runner: Runner,
    /// Factor for the main picture before it goes in; the result is divided by it. `None` finds it from the brightness of
    /// colour, and is 1 for albedo and normal.
    pub input_scale: Option<f32>,
    /// Threads, this one included.
    pub threads: usize,
    /// Bytes for the tensors, about. Small tiles need less memory and more time; the result has the same bits.
    pub max_memory: Option<usize>,
    /// Does the work if it can. The results then differ in the last bits.
    pub engine: Option<Arc<dyn Engine>>,
    weights: Weights,
}

impl Filter {
    /// `albedo`, `normal`: which other pictures come with it. `clean_guides`: they have no noise.
    pub fn new(main: Main, albedo: bool, normal: bool, clean_guides: bool, quality: Quality) -> Result<Filter, Error> {
        Filter::with_machine(Machine::detect(), main, albedo, normal, clean_guides, quality)
    }

    pub fn with_machine(
        machine: Machine,
        main: Main,
        albedo: bool,
        normal: bool,
        clean_guides: bool,
        quality: Quality,
    ) -> Result<Filter, Error> {
        let weights = Weights::choose(main, albedo, normal, clean_guides, quality)?;
        let network = Network::new(weights.archive())?;
        assert_eq!(network.tensors[network.input].channels, 3 * (1 + albedo as usize + normal as usize));
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let runner = Runner::new(machine, network);
        Ok(Filter { main, albedo, normal, runner, input_scale: None, threads, max_memory: None, engine: None, weights })
    }

    /// Bytes that the tensors of a picture need, when it is not cut into tiles, for each pixel.
    pub fn bytes_per_pixel(&self) -> f64 {
        self.runner.bytes_per_pixel()
    }

    /// Cleans a picture. `output` has three numbers for each pixel. `monitor` hears from time to time which part is done,
    /// 0 to 1, from any thread, and says whether to go on. After an error `output` may be half written.
    pub fn execute(
        &self,
        images: &Images,
        output: &mut [f32],
        monitor: &(dyn Fn(f64) -> bool + Sync),
    ) -> Result<(), Error> {
        let (width, height) = (images.main.width, images.main.height);
        if (images.albedo.is_some(), images.normal.is_some()) != (self.albedo, self.normal) {
            return Err(Error::Combination);
        }
        let all = [Some(("picture", &images.main)), images.albedo.as_ref().map(|i| ("albedo", i)), images.normal.as_ref().map(|i| ("normal", i))];
        for (what, image) in all.into_iter().flatten() {
            if !image.is_whole() || (image.width, image.height) != (width, height) {
                return Err(Error::Size(what));
            }
        }
        if width.checked_mul(height).and_then(|n| n.checked_mul(3)) != Some(output.len()) {
            return Err(Error::Size("result"));
        }
        if output.is_empty() {
            return Ok(());
        }
        let machine = self.runner.machine();
        let threads = self.threads.max(1);
        let scale = match (self.main, self.input_scale) {
            (Main::Color, None) => exposure::automatic(machine, &images.main, threads),
            (_, Some(scale)) => scale,
            _ => 1.0,
        };

        let max_pixels = match self.max_memory {
            Some(bytes) => (bytes as f64 / self.runner.bytes_per_pixel()) as usize,
            None => TILE_PIXELS,
        };
        let tiles = tiles(width, height, self.runner.network().overlap, max_pixels);
        let pixels: usize = tiles.iter().map(Tile::pixels).sum();
        let progress = Mutex::new(0.0);
        let mut memory = Memory::default();
        for tile in tiles {
            let share = tile.pixels() as f64 / pixels as f64;
            let done = |part: f64| {
                let now = {
                    let mut progress = progress.lock().unwrap();
                    *progress += part * share;
                    *progress
                };
                monitor(now.min(1.0))
            };
            let input = InputRow { images, main: self.main, scale, tile: &tile };
            let fill = |y: usize, target: &mut [&mut [Eight]]| {
                run!(machine, fill_row(input: &InputRow<'_, '_> = &input, y: usize = y, target: &mut [&mut [Eight]] = target))
            };
            let engine = self.engine.as_deref().map(|engine| (engine, self.weights));
            self.runner.run(tile.size(), threads, &mut memory, engine, fill, &done, |result| {
                let rows = output.chunks_exact_mut(3 * width).enumerate().take(tile.core_y.end).skip(tile.core_y.start);
                crate::cpu::threads::for_each(threads, rows, || (), |_, (y, row)| {
                    let from = &result.row(0, y - tile.y.start)[tile.core_x.start - tile.x.start..][..tile.core_x.len()];
                    let to = &mut row[3 * tile.core_x.start..3 * tile.core_x.end];
                    run!(machine, read_row(from: &[Eight] = from, main: Main = self.main, scale: f32 = scale, to: &mut [f32] = to));
                });
            })?;
        }
        Ok(())
    }
}

/// A part of the picture that goes through the network at one time.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Tile {
    /// What the network sees.
    x: std::ops::Range<usize>,
    y: std::ops::Range<usize>,
    /// What is taken from its result.
    core_x: std::ops::Range<usize>,
    core_y: std::ops::Range<usize>,
}

impl Tile {
    /// Size of the tensors: what goes beyond the picture is 0.
    fn size(&self) -> (usize, usize) {
        (self.x.len().next_multiple_of(ALIGNMENT), self.y.len().next_multiple_of(ALIGNMENT))
    }

    fn pixels(&self) -> usize {
        self.size().0 * self.size().1
    }
}

/// Cuts a side into parts: what the network sees and what is taken. All begin at multiples of the alignment.
fn cuts(length: usize, count: usize, overlap: usize) -> Vec<(std::ops::Range<usize>, std::ops::Range<usize>)> {
    let units = length.div_ceil(ALIGNMENT);
    (0..count)
        .map(|i| (i * units / count * ALIGNMENT, (((i + 1) * units / count) * ALIGNMENT).min(length)))
        .map(|(start, end)| (start.saturating_sub(overlap)..(end + overlap).min(length), start..end))
        .collect()
}

/// The tiles of a picture, none larger than `max_pixels` if that is possible, and as little as possible computed twice.
fn tiles(width: usize, height: usize, overlap: usize, max_pixels: usize) -> Vec<Tile> {
    /* Smaller tiles would be mostly overlap. */
    let most = |length: usize| (length / (4 * overlap)).max(1);
    let grid = |columns: usize, rows: usize| -> Vec<Tile> {
        let xs = cuts(width, columns, overlap);
        cuts(height, rows, overlap)
            .into_iter()
            .flat_map(|(y, core_y)| {
                xs.iter().map(move |(x, core_x)| Tile { x: x.clone(), y: y.clone(), core_x: core_x.clone(), core_y: core_y.clone() })
            })
            .collect()
    };
    let largest = |tiles: &[Tile]| tiles.iter().map(Tile::pixels).max().unwrap_or(0);
    let mut best: Option<(usize, Vec<Tile>)> = None;
    for columns in 1..=most(width) {
        /* The fewest rows that are enough. */
        let (mut low, mut high) = (1, most(height));
        if largest(&grid(columns, high)) > max_pixels {
            continue;
        }
        while low < high {
            let middle = (low + high) / 2;
            if largest(&grid(columns, middle)) <= max_pixels { high = middle } else { low = middle + 1 }
        }
        let tiles = grid(columns, low);
        let pixels = tiles.iter().map(Tile::pixels).sum();
        if best.as_ref().is_none_or(|(least, _)| pixels < *least) {
            best = Some((pixels, tiles));
        }
    }
    best.map_or_else(|| grid(most(width), most(height)), |(_, tiles)| tiles)
}

struct InputRow<'a, 'b> {
    images: &'a Images<'b>,
    main: Main,
    scale: f32,
    tile: &'a Tile,
}

/// Writes a row of the network's input: the main picture, then albedo and normal.
#[inline(always)]
fn fill_row<L: Lanes>(l: L, input: &InputRow, y: usize, target: &mut [&mut [Eight]]) {
    for row in target.iter_mut() {
        row.fill(Eight::ZERO);
    }
    let tile = input.tile;
    if y >= tile.y.len() {
        return;
    }
    let (zero, half, one) = (l.splat(0.0), l.splat(0.5), l.splat(1.0));
    let clean = |x: L::V, low, high| {
        let x = l.select(l.less_equal(x, x), x, zero);
        l.min(l.max(x, low), high)
    };
    let direction = |x| l.mul_add(clean(x, l.splat(-1.0), one), half, half);
    let scale = l.splat(input.scale);
    let mut put = |image: &Image, first: usize, change: &dyn Fn(L::V) -> L::V| {
        for start in (0..tile.x.len()).step_by(8) {
            let count = (tile.x.len() - start).min(8);
            let mut colors = [[0.0; 8]; 3];
            for lane in 0..count {
                let pixel = image.pixel(tile.x.start + start + lane, tile.y.start + y);
                for c in 0..3 {
                    colors[c][lane] = pixel[c];
                }
            }
            for (c, color) in colors.iter_mut().enumerate() {
                l.store(change(l.load(color)), color);
                let channel = first + c;
                for (lane, &value) in color[..count].iter().enumerate() {
                    target[channel / 8][start + lane].0[channel % 8] = value;
                }
            }
        }
    };
    match input.main {
        Main::Color => put(&input.images.main, 0, &|x| {
            transfer::forward(l, clean(l.mul(x, scale), zero, l.splat(f32::MAX)))
        }),
        Main::Albedo => put(&input.images.main, 0, &|x| transfer::srgb_forward(l, clean(l.mul(x, scale), zero, one))),
        Main::Normal => put(&input.images.main, 0, &|x| direction(l.mul(x, scale))),
    }
    if let Some(albedo) = &input.images.albedo {
        put(albedo, 3, &|x| clean(x, zero, one));
    }
    if let Some(normal) = &input.images.normal {
        put(normal, 6, &direction);
    }
}

/// Writes a row of the result.
#[inline(always)]
fn read_row<L: Lanes>(l: L, from: &[Eight], main: Main, scale: f32, to: &mut [f32]) {
    let (zero, one) = (l.splat(0.0), l.splat(1.0));
    let scale = l.splat(if scale != 0.0 { 1.0 / scale } else { 0.0 });
    for (from, to) in from.chunks(8).zip(to.chunks_mut(24)) {
        for c in 0..3 {
            let mut values = [0.0; 8];
            for (value, from) in values.iter_mut().zip(from) {
                *value = from.0[c];
            }
            let x = l.min(l.max(l.load(&values), zero), l.splat(f32::MAX));
            let x = match main {
                Main::Color => transfer::inverse(l, x),
                Main::Albedo => l.min(transfer::srgb_inverse(l, x), one),
                Main::Normal => {
                    let minus = l.splat(-1.0);
                    l.min(l.max(l.mul_add(x, l.splat(2.0), minus), minus), one)
                }
            };
            l.store(l.mul(x, scale), &mut values);
            for (to, value) in to.iter_mut().skip(c).step_by(3).zip(values) {
                *to = value;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_cover_the_picture() {
        for (width, height) in [(1, 1), (16, 17), (399, 401), (4000, 3000), (30, 9000)] {
            for overlap in [96, 112] {
                for max_pixels in [0, 200_000, 1_000_000, usize::MAX] {
                    let tiles = tiles(width, height, overlap, max_pixels);
                    let mut area = 0;
                    for tile in &tiles {
                        area += tile.core_x.len() * tile.core_y.len();
                        for (seen, taken, length) in [(&tile.x, &tile.core_x, width), (&tile.y, &tile.core_y, height)] {
                            assert!(!taken.is_empty() && seen.start % ALIGNMENT == 0);
                            assert!(seen.start == 0 || seen.start + overlap <= taken.start);
                            assert!(seen.end == length || seen.end >= taken.end + overlap);
                        }
                        if max_pixels >= 1_000_000 {
                            assert!(tile.pixels() <= max_pixels);
                        }
                    }
                    assert_eq!(area, width * height);
                }
            }
        }
        assert_eq!(tiles(2160, 2160, 112, TILE_PIXELS).len(), 1);
    }
}
