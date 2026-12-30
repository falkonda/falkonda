/* SPDX-License-Identifier: Apache-2.0 */

//! Renders samples on a graphics card of NVIDIA. The kernel is the same source as the processor's, built by
//! `tools/cuda.sh`; `render-cuda-kernel` is the side of the card.

mod driver;
mod networks;
/// The side of the card, for the pretended one.
#[cfg(test)]
#[path = "../../render-cuda-kernel/src/convolve.rs"]
mod convolve;

use render_kernel::globals::KernelGlobals;
use render_kernel::kernel_data_arrays;
use render_kernel::pod::Pod;

use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

use driver::{Memory, Started};
pub use driver::{Card, Result};
pub use networks::Networks;

/// The program for the card, a gzip file. Made by `tools/cuda.sh`.
pub const PROGRAM: &[u8] = include_bytes!("../program/kernel.ptx.gz");

/// Which pixels. The same struct is in render-cuda-kernel.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Job {
    pub width: u32,
    pub height: u32,
    pub full_x: i32,
    pub full_y: i32,
    pub offset: i32,
    pub stride: i32,
    pub pass_stride: u32,
    pub sample_offset: u32,
}

/// Pixels for the card.
pub struct Band<'b> {
    /// The number of the first one, for whoever gave them.
    pub first: usize,
    pub job: Job,
    /// All pixels of the job.
    pub buffer: &'b mut [f32],
}

/// Pixels in the memory of the card.
struct OnCard<'b> {
    band: Band<'b>,
    room: Option<Room>,
    /// The tile and the sample that come next.
    next: (u32, u32),
    under_way: u32,
}

struct Room {
    pixels: Memory,
    place: Memory,
}

/// As in the kernel: 8 x 8 pixels.
const TILE: u32 = 8;

impl OnCard<'_> {
    fn tiles(&self) -> u32 {
        self.band.job.width.div_ceil(TILE) * self.band.job.height.div_ceil(TILE)
    }
    fn all_started(&self) -> bool {
        self.next.0 >= self.tiles()
    }
}

/// The bytes of numbers. `T` has no padding: all of these types are `Pod`.
fn bytes<T: Copy>(values: &[T]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(values.as_ptr().cast(), size_of_val(values)) }
}
fn pod<T: Pod>(values: &[T]) -> &[u8] {
    bytes(values)
}

/// A number for bytes: other bytes have another one, but for a chance of about one in 2^64.
fn fingerprint(bytes: &[u8]) -> u64 {
    let mix = |state: u64, word: u64| {
        let product = u128::from(state ^ word).wrapping_mul(0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c835);
        (product ^ (product >> 64)) as u64
    };
    let (words, rest) = bytes.as_chunks::<8>();
    let mut last = [0; 8];
    last[..rest.len()].copy_from_slice(rest);
    let state = words.iter().fold(0x243f_6a88_85a3_08d3, |state, word| mix(state, u64::from_le_bytes(*word)));
    mix(mix(state, u64::from_le_bytes(last)), bytes.len() as u64)
}

/// Bytes on the card.
struct Sent {
    fingerprint: u64,
    memory: Memory,
}

/// A scene in the memory of the card. What stays the same from one scene to the next is not sent again.
pub struct Scene {
    card: Arc<Card>,
    sent: Vec<Sent>,
    globals: Option<Memory>,
    /// How many samples of a tile the card does in a second, found out on the way.
    speed: Option<f64>,
    /// For the next pixels. The driver would wait for all work before it frees memory.
    rooms: Vec<Room>,
}

impl Scene {
    pub fn new(card: Arc<Card>) -> Self {
        Scene { card, sent: Vec::new(), globals: None, speed: None, rooms: Vec::new() }
    }

    /// Makes the card's scene this one.
    pub fn update(&mut self, kg: &KernelGlobals) -> Result<()> {
        let card = &self.card;
        let mut before: Vec<Option<Sent>> = self.sent.drain(..).map(Some).collect();
        let mut sent = Vec::new();
        let mut list: Vec<[u64; 2]> = Vec::new();
        /* An array may move to another place in the order: images do. */
        let mut send = |bytes: &[u8], len: usize| -> Result<[u64; 2]> {
            let fingerprint = fingerprint(bytes);
            let same = before.iter_mut().find(|s| {
                s.as_ref().is_some_and(|s| s.fingerprint == fingerprint && s.memory.len() == bytes.len())
            });
            let one = match same.and_then(Option::take) {
                Some(one) => one,
                None => {
                    let memory = card.memory(bytes.len())?;
                    memory.write(bytes)?;
                    Sent { fingerprint, memory }
                }
            };
            let entry = [one.memory.address, len as u64];
            sent.push(one);
            Ok(entry)
        };
        macro_rules! send_all {
            ($($t:ident $name:ident;)+) => { $(list.push(send(pod(kg.$name), kg.$name.len())?);)+ };
        }
        kernel_data_arrays! { send_all }
        let images: Vec<[u64; 2]> =
            kg.images.iter().map(|image| send(image, image.len())).collect::<Result<_>>()?;
        list.push(send(bytes(&images), images.len())?);
        let list = send(bytes(&list), list.len())?;
        let data = send(pod(std::slice::from_ref(&kg.data)), 1)?;

        if self.globals.is_none() {
            let size = card.memory(8)?;
            unsafe { card.run(c"globals_size", 1, 1, &[size.address])? };
            let mut count = [0; 8];
            size.read(&mut count)?;
            self.globals = Some(card.memory(u64::from_le_bytes(count) as usize)?);
        }
        let globals = self.globals.as_ref().unwrap().address;
        unsafe { card.run(c"prepare", 1, 1, &[data[0], list[0], globals])? };
        self.sent = sent;
        Ok(())
    }

    /// Adds samples to all pixels that `next` gives. It is asked before the card is done with the ones it has, and told how many
    /// those are; `done` hears how many are finished. What was not finished because of an error comes back as it was.
    pub fn render<'b>(
        &mut self,
        samples: Range<u32>,
        next: impl FnMut(usize) -> Option<Band<'b>>,
        done: impl FnMut(usize),
        go_on: impl FnMut() -> bool,
    ) -> std::result::Result<(), (String, Vec<Band<'b>>)> {
        let (mut bands, mut queue) = (VecDeque::new(), VecDeque::new());
        let result = self.work(samples, &mut bands, &mut queue, next, done, go_on);
        /* The memory is used again, so nothing may be at work in it. */
        for (step, _) in &queue {
            let _ = step.wait();
        }
        let mut back = Vec::new();
        for one in bands {
            self.rooms.extend(one.room);
            back.push(one.band);
        }
        result.map_err(|error| (error, back))
    }

    fn work<'b>(
        &mut self,
        samples: Range<u32>,
        bands: &mut VecDeque<OnCard<'b>>,
        queue: &mut VecDeque<(Started, f64)>,
        mut next: impl FnMut(usize) -> Option<Band<'b>>,
        mut done: impl FnMut(usize),
        mut go_on: impl FnMut() -> bool,
    ) -> Result<()> {
        /// For so long the card does nothing else. It also draws the window, and the user wants to stop at once.
        const STEP: f64 = 0.06;
        /// Enough to keep a large card busy.
        const MOST_TILES: u32 = 1024;
        /// So many steps wait at the card: this thread may wake up late when the processor is busy.
        const AHEAD: usize = 3;

        let globals = self.globals.as_ref().ok_or("the card has no scene yet")?.address;
        if samples.is_empty() {
            return Ok(());
        }
        let count_of = |band: &Band| (band.job.width * band.job.height) as usize;
        loop {
            while queue.len() < AHEAD && go_on() {
                if bands.back().is_none_or(OnCard::all_started) {
                    let Some(band) = next(bands.iter().map(|one| count_of(&one.band)).sum()) else { break };
                    assert!(band.buffer.len() >= count_of(&band) * band.job.pass_stride as usize);
                    bands.push_back(OnCard { band, room: None, next: (0, samples.start), under_way: 0 });
                    let one = bands.back_mut().unwrap();
                    let room = one.room.insert(match self.rooms.pop() {
                        Some(room) if room.pixels.len() >= size_of_val(one.band.buffer) => room,
                        _ => Room {
                            pixels: self.card.memory(size_of_val(one.band.buffer))?,
                            place: self.card.memory(size_of::<Job>())?,
                        },
                    });
                    room.pixels.write(bytes(one.band.buffer))?;
                    room.place.write(bytes(std::slice::from_ref(&one.band.job)))?;
                }
                let one = bands.back_mut().unwrap();
                let room = one.room.as_ref().unwrap();
                let (first_tile, sample) = one.next;
                let count = (one.tiles() - first_tile).min(MOST_TILES);
                let step = self.speed.map_or(1.0, |speed| speed * STEP / f64::from(count)) as u32;
                let step = step.clamp(1, samples.end - sample);
                let what =
                    [globals, room.place.address, room.pixels.address, first_tile.into(), sample.into(), step.into()];
                let started = unsafe { self.card.start(c"render", count, TILE * TILE, &what)? };
                queue.push_back((started, f64::from(count * step)));
                one.under_way += 1;
                one.next = if sample + step == samples.end {
                    (first_tile + count, samples.start)
                } else {
                    (first_tile, sample + step)
                };
            }

            let Some((step, amount)) = queue.front() else { break };
            let now = amount / step.wait()?.max(1e-4);
            /* Never more than twice as much as before, for parts of a picture differ. */
            self.speed = Some(self.speed.map_or(now, |before| now.min(before * 2.0)));
            queue.pop_front();
            let one = &mut bands[0];
            one.under_way -= 1;
            if one.under_way == 0 && one.all_started() {
                let buffer = &mut *one.band.buffer;
                let bytes = unsafe {
                    std::slice::from_raw_parts_mut(buffer.as_mut_ptr().cast::<u8>(), size_of_val(buffer))
                };
                one.room.as_ref().unwrap().pixels.read(bytes)?;
                let one = bands.pop_front().unwrap();
                self.rooms.extend(one.room);
                done(count_of(&one.band));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::fingerprint;

    #[test]
    fn other_bytes_have_another_fingerprint() {
        let base = [7u8; 40];
        let mut all = vec![fingerprint(&[]), fingerprint(&[0]), fingerprint(&[0; 8]), fingerprint(&[0; 16])];
        for len in 1..=base.len() {
            all.push(fingerprint(&base[..len]));
        }
        for i in 0..base.len() {
            let mut other = base;
            other[i] ^= 1;
            all.push(fingerprint(&other));
        }
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
    }

    /// All pixels get all samples, in however many bands and steps they go to the card. After an error the bands that were not
    /// finished come back untouched, and in the end no memory is held.
    #[test]
    fn every_pixel_gets_its_samples() {
        use super::*;
        use driver::pretended::{HELD, STARTS, alone, card};
        use std::sync::atomic::Ordering;
        let _one = alone();

        const WIDTH: usize = 37;
        const STRIDE: usize = 3;
        let mut scene = Scene::new(card());
        scene.globals = Some(scene.card.memory(8).unwrap());
        for (rows, samples, starts) in
            [(vec![5], 1, 99), (vec![16, 9, 40, 1, 300, 7], 13, i32::MAX), (vec![20; 30], 64, 25), (vec![8, 8], 2, 0), (vec![], 3, 9)]
        {
            STARTS.store(starts, Ordering::SeqCst);
            let mut buffer = vec![0.5f32; WIDTH * STRIDE * rows.iter().sum::<usize>()];
            let (mut rest, mut first, mut finished) = (&mut buffer[..], 0, 0);
            let mut heights = rows.iter();
            let next = |has: usize| {
                assert!(has <= WIDTH * 3 * 300);
                let height = *heights.next()?;
                let (band, after) = std::mem::take(&mut rest).split_at_mut(height * WIDTH * STRIDE);
                rest = after;
                let job = Job {
                    width: WIDTH as u32,
                    height: height as u32,
                    full_x: 0,
                    full_y: 0,
                    offset: 0,
                    stride: 0,
                    pass_stride: STRIDE as u32,
                    sample_offset: 0,
                };
                first += height * WIDTH;
                Some(Band { first: first - height * WIDTH, job, buffer: band })
            };
            let result = scene.render(5..5 + samples, next, |count| finished += count, || true);
            let mut back = 0;
            if let Err((error, bands)) = result {
                assert!(error.contains("700") && starts < i32::MAX);
                for band in bands {
                    assert!(band.buffer.iter().all(|v| *v == 0.5));
                    back += band.buffer.len() / STRIDE;
                }
            } else {
                assert_eq!(finished * STRIDE, buffer.len());
            }
            let done = 0.5 + samples as f32;
            assert_eq!(buffer.iter().filter(|v| **v == done).count(), finished * STRIDE);
            assert!(buffer.iter().all(|v| *v == done || *v == 0.5));
            assert!(starts == i32::MAX || back + finished <= buffer.len() / STRIDE);
        }
        drop(scene);
        STARTS.store(i32::MAX, Ordering::SeqCst);
        assert!(HELD.lock().unwrap().is_empty());
    }
}
