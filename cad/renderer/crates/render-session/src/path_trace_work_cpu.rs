/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `integrator/path_trace_work_cpu.cpp`: renders samples into the buffer with all threads.
//!
//! The original gives every thread the whole buffer. Here each thread borrows only the pixels it works on, so no unsafe
//! code is needed: a block of pixels is a slice, and `offset` of the kernel is shifted so that the pixels land in it.

use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use render_kernel::film::adaptive_sampling::*;
use render_kernel::film::cryptomatte_passes::film_cryptomatte_post;
use render_kernel::film::volume_guiding_denoise::*;
use render_kernel::globals::KernelGlobals;
use render_kernel::integrator::init_from_camera::integrator_init_from_camera;
use render_kernel::integrator::megakernel::integrator_megakernel;
use render_kernel::integrator::path_state::path_state_init_queues;
use render_kernel::integrator::state::IntegratorState;
use render_kernel::types::*;

use crate::buffers::{BufferParams, RenderBuffers};
use crate::render_scheduler::PathTraceSamples;

/// Asks a render that runs in another thread to stop. Clones ask the same render.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicU8>);

impl Cancel {
    /// The user has seen enough: stop, but write and show what there is. Pixels that the last batch did not reach any
    /// more have fewer samples than others and are darker, unless the buffer has a pass with the number of samples.
    pub fn finish(&self) {
        self.0.fetch_max(1, Ordering::Relaxed);
    }

    /// The picture is of no use any more, for example because the view has changed: stop at once.
    pub fn abort(&self) {
        self.0.store(2, Ordering::Relaxed);
    }

    /// Before the next render.
    pub fn clear(&self) {
        self.0.store(0, Ordering::Relaxed);
    }

    pub fn is_requested(&self) -> bool {
        self.0.load(Ordering::Relaxed) != 0
    }

    pub fn is_abort(&self) -> bool {
        self.0.load(Ordering::Relaxed) == 2
    }
}

/// Gives the pixels of a buffer to threads, block after block, never a pixel twice. The blocks become small at the end, so
/// that no thread has much left to do when the others are ready.
pub struct Pixels<'a> {
    rest: Mutex<(usize, &'a mut [f32])>,
    /// See `give_back`.
    returned: Mutex<Vec<(usize, &'a mut [f32])>>,
    pass_stride: usize,
    /// All blocks but the last are a multiple of this many pixels.
    unit: usize,
    max: usize,
    threads: usize,
}

impl<'a> Pixels<'a> {
    fn new(buffer: &'a mut [f32], pass_stride: usize, unit: usize, max: usize, threads: usize) -> Self {
        Pixels { rest: Mutex::new((0, buffer)), returned: Mutex::default(), pass_stride, unit, max, threads }
    }

    /// The number of the first pixel, and the pixels.
    fn next(&self) -> Option<(usize, &'a mut [f32])> {
        let mut rest = self.rest.lock().unwrap();
        let (start, buffer) = &mut *rest;
        let left = buffer.len() / self.pass_stride;
        if left == 0 {
            return None;
        }
        let units = (left / (self.unit * self.threads * 8)).clamp(1, (self.max / self.unit).max(1));
        let num_pixels = (units * self.unit).min(left);
        let (block, remaining) = std::mem::take(buffer).split_at_mut(num_pixels * self.pass_stride);
        *buffer = remaining;
        let first = *start;
        *start += num_pixels;
        Some((first, block))
    }

    /// For a graphics card: whole rows from the end, while others go on at the beginning. The number of the first pixel,
    /// and the pixels.
    ///
    /// About `most` pixels, and with the `has` that it still works on not more than this `share` of what is left, for the
    /// others are to be ready at the same time. A card is slow with few pixels: if there were fewer than `fewest`, it takes
    /// nothing, or all when it has nothing else and does the larger share.
    pub fn next_rows(&self, width: usize, share: f64, has: usize, fewest: usize, most: usize) -> Option<(usize, &'a mut [f32])> {
        let mut rest = self.rest.lock().unwrap();
        let (start, buffer) = &mut *rest;
        let left = buffer.len() / self.pass_stride;
        let mut wanted = most.min((((left + has) as f64 * share) as usize).saturating_sub(has));
        if wanted < fewest {
            wanted = if share < 0.5 || has > 0 { 0 } else { left };
        }
        let rows = wanted.div_ceil(width).min(left / width);
        if wanted == 0 || rows == 0 {
            return None;
        }
        let stays = left - rows * width;
        let (remaining, block) = std::mem::take(buffer).split_at_mut(stays * self.pass_stride);
        *buffer = remaining;
        Some((*start + stays, block))
    }

    /// How many pixels were given away from the beginning, so not by `next_rows`.
    pub fn given_from_start(&self) -> usize {
        self.rest.lock().unwrap().0
    }

    /// Takes back pixels that were not rendered. They have to be as they were.
    pub fn give_back(&self, first: usize, block: &'a mut [f32]) {
        self.returned.lock().unwrap().push((first, block));
    }
}

/// Runs the same work in `threads` threads, this one included, and waits for all.
fn parallel(threads: usize, work: impl Fn() + Sync) {
    std::thread::scope(|scope| {
        for _ in 1..threads {
            scope.spawn(&work);
        }
        work();
    });
}

/// A graphics card that helps the processor: it takes rows from the pixels until none are left, and adds the samples. It
/// may also take none, and is asked again next time. After an error it is not asked any more, and gives back the rows it
/// could not do.
pub type RenderSamples =
    Box<dyn FnMut(&KernelGlobals, &BufferParams, PathTraceSamples, &Pixels, &Cancel) -> Result<(), String> + Send>;

pub struct PathTraceWorkCPU {
    pub card: Option<RenderSamples>,
    /// Why the card is not used any more.
    pub card_error: Option<String>,
    pub buffers: RenderBuffers,
    /// The part of the buffer that is in use: smaller than `buffers.params` while the resolution is lower.
    pub effective_buffer_params: BufferParams,
    pub cancel: Cancel,
    threads: usize,
}

impl PathTraceWorkCPU {
    /// 0 threads: as many as the computer has.
    pub fn new(threads: usize) -> Self {
        let all = || std::thread::available_parallelism().map_or(1, |n| n.get());
        PathTraceWorkCPU {
            card: None,
            card_error: None,
            buffers: RenderBuffers::default(),
            effective_buffer_params: BufferParams::default(),
            cancel: Cancel::default(),
            threads: if threads == 0 { all() } else { threads },
        }
    }

    pub fn threads(&self) -> usize {
        self.threads
    }

    /// The pixels in use, all of them.
    fn pixels(&mut self) -> &mut [f32] {
        let params = &self.effective_buffer_params;
        let size = params.width as usize * params.height as usize * params.pass_stride as usize;
        &mut self.buffers.buffer[..size]
    }

    pub fn render_samples(&mut self, kg: &KernelGlobals, samples: PathTraceSamples) {
        let params = self.effective_buffer_params.clone();
        let (threads, cancel) = (self.threads, self.cancel.clone());
        let mut card = self.card.take();
        let pass_stride = params.pass_stride as usize;
        /* At the end the card waits for whoever is still at work, and a thread may get little time when the computer has
         * other things to do. So beside a card nobody holds more than about a millisecond of work. */
        let most = if card.is_some() { (128 / samples.num_samples.max(1) as usize).clamp(1, 64) } else { 256 };
        let pixels = Pixels::new(self.pixels(), pass_stride, 1, most, threads);

        /* `before`: how many pixels lie before the first one of these. */
        let processor = |pixels: &Pixels, before: usize| {
            /* Large, so once per thread. */
            let mut states = Box::new([IntegratorState::new(), IntegratorState::new()]);
            while !cancel.is_requested() {
                let Some((first, block)) = pixels.next() else { break };
                let first = before + first;
                for i in 0..block.len() / pass_stride {
                    if cancel.is_requested() {
                        return;
                    }

                    let work_index = (first + i) as i32;
                    let y = work_index / params.width;
                    let x = work_index - y * params.width;

                    let work_tile = KernelWorkTile {
                        x: (params.full_x + x) as u32,
                        y: (params.full_y + y) as u32,
                        w: 1,
                        h: 1,
                        start_sample: samples.start_sample as u32,
                        sample_offset: samples.sample_offset as u32,
                        num_samples: 1,
                        offset: params.offset - first as i32,
                        stride: params.stride as u32,
                        ..Default::default()
                    };

                    render_samples_full_pipeline(kg, &mut states, work_tile, samples.num_samples, block, &cancel);
                }
            }
        };

        let error = std::thread::scope(|scope| {
            let (params, pixels, cancel) = (&params, &pixels, &cancel);
            let help = card.as_mut().map(|card| scope.spawn(move || card(kg, params, samples, pixels, cancel).err()));
            parallel(threads, || processor(pixels, 0));
            help.and_then(|help| help.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
        });
        for (first, block) in pixels.returned.into_inner().unwrap() {
            let pixels = Pixels::new(block, pass_stride, 1, 256, threads);
            parallel(threads, || processor(&pixels, first));
        }
        match error {
            Some(error) => self.card_error = Some(error),
            None => self.card = card,
        }
    }

    /// Checks which pixels are good enough, wakes their neighbors, and says how many are not.
    pub fn adaptive_sampling_converge_filter_count_active(
        &mut self,
        kg: &KernelGlobals,
        threshold: f32,
        reset: bool,
    ) -> u32 {
        let BufferParams { full_x, full_y, width, height, offset, stride, .. } = self.effective_buffer_params;
        let threads = self.threads;
        let pass_stride = self.effective_buffer_params.pass_stride as usize;
        let row_stride = width as usize * pass_stride;

        let num_active_pixels = AtomicU32::new(0);

        /* Check convergency and do x-filter in a single `parallel_for`, to reduce threading overhead. */
        let rows = Pixels::new(self.pixels(), pass_stride, width as usize, 16 * width as usize, threads);
        parallel(threads, || {
            while let Some((first, block)) = rows.next() {
                let offset = offset - first as i32;
                let first_y = full_y + first as i32 / width;
                for y in first_y..first_y + (block.len() / row_stride) as i32 {
                    let mut num_row_pixels_active = 0;
                    for x in 0..width {
                        if !film_adaptive_sampling_convergence_check(
                            kg,
                            block,
                            full_x + x,
                            y,
                            threshold,
                            reset as i32,
                            offset,
                            stride,
                        ) {
                            num_row_pixels_active += 1;
                        }
                    }

                    if num_row_pixels_active != 0 {
                        num_active_pixels.fetch_add(num_row_pixels_active, Ordering::Relaxed);
                        film_adaptive_sampling_filter_x(kg, block, y, full_x, width, offset, stride);
                    }
                }
            }
        });

        let num_active_pixels = num_active_pixels.into_inner();
        if num_active_pixels != 0 {
            /* One thread is enough: a column is read once, and this is done every 16 samples. */
            let buffer = self.pixels();
            for x in full_x..full_x + width {
                film_adaptive_sampling_filter_y(kg, buffer, x, full_y, height, offset, stride);
            }
        }

        num_active_pixels
    }

    /// Sorts the objects and materials of each pixel by how much of it they cover.
    pub fn cryptomatte_postproces(&mut self, kg: &KernelGlobals) {
        let threads = self.threads;
        let pass_stride = self.effective_buffer_params.pass_stride as usize;
        let pixels = Pixels::new(self.pixels(), pass_stride, 64, 4096, threads);
        parallel(threads, || {
            while let Some((_, block)) = pixels.next() {
                for pixel_index in 0..(block.len() / pass_stride) as i32 {
                    film_cryptomatte_post(kg, block, pixel_index);
                }
            }
        });
    }

    pub fn denoise_volume_guiding_buffers(&mut self, kg: &KernelGlobals) {
        let BufferParams { full_x: min_x, full_y: min_y, width, height, offset, stride, .. } =
            self.effective_buffer_params;
        let (max_x, max_y) = (min_x + width, min_y + height);
        let threads = self.threads;
        let pass_stride = self.effective_buffer_params.pass_stride as usize;
        let row_stride = width as usize * pass_stride;

        /* Filter in x direction. */
        let rows = Pixels::new(self.pixels(), pass_stride, width as usize, 16 * width as usize, threads);
        parallel(threads, || {
            while let Some((first, block)) = rows.next() {
                let offset = offset - first as i32;
                let first_y = min_y + first as i32 / width;
                for y in first_y..first_y + (block.len() / row_stride) as i32 {
                    for x in min_x..max_x {
                        volume_guiding_filter_x(kg, block, y, x, min_x, max_x, offset, stride);
                    }
                }
            }
        });

        /* Filter in y direction. Unlike `filter_x`, the inner loop of `filter_y` is serially run inside
         * the kernel, to avoid the need of intermediate buffers. */
        let buffer = self.pixels();
        for x in min_x..max_x {
            volume_guiding_filter_y(kg, buffer, x, min_y, max_y, offset, stride);
        }
    }
}

fn render_samples_full_pipeline(
    kg: &KernelGlobals,
    integrator_states: &mut [IntegratorState; 2],
    work_tile: KernelWorkTile,
    samples_num: i32,
    render_buffer: &mut [f32],
    cancel: &Cancel,
) {
    let has_shadow_catcher = kg.data.integrator.has_shadow_catcher != 0;
    let [state, shadow_catcher_state] = integrator_states;

    if has_shadow_catcher {
        path_state_init_queues(shadow_catcher_state);
    }

    let mut sample_work_tile = work_tile;
    let film = &kg.data.film;
    let mut render_timer = (film.pass_render_time != PASS_UNUSED).then(Instant::now);

    for _ in 0..samples_num {
        if cancel.is_requested() {
            break;
        }

        let KernelWorkTile { x, y, start_sample, .. } = sample_work_tile;
        if !integrator_init_from_camera(
            kg,
            state,
            &sample_work_tile,
            render_buffer,
            x as i32,
            y as i32,
            start_sample as i32,
        ) {
            break;
        }

        if has_shadow_catcher {
            integrator_megakernel(kg, state, Some(shadow_catcher_state), render_buffer);
            integrator_megakernel(kg, shadow_catcher_state, None, render_buffer);
        } else {
            integrator_megakernel(kg, state, None, render_buffer);
        }

        if let Some(last) = &mut render_timer {
            let now = Instant::now();
            let time = now.duration_since(*last).as_nanos() as f32;
            *last = now;
            let buffer = state.path.render_pixel_index as usize * film.pass_stride as usize;
            render_buffer[buffer + film.pass_render_time as usize] += time;
        }
        sample_work_tile.start_sample += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pixel is given away once, in order, and rows are never cut.
    #[test]
    fn pixels_are_given_once() {
        for (count, unit, max, threads) in [(1, 1, 256, 8), (1000, 1, 256, 3), (77 * 31, 77, 77 * 16, 2), (5000, 64, 4096, 1)]
        {
            let mut buffer = vec![0.0f32; count * 3];
            let pixels = Pixels::new(&mut buffer, 3, unit, max, threads);
            let mut next = 0;
            while let Some((first, block)) = pixels.next() {
                assert_eq!(first, next);
                assert_eq!((first % unit, block.len() % 3), (0, 0));
                assert!(!block.is_empty() && block.len() / 3 <= max.max(unit));
                next += block.len() / 3;
                block.iter_mut().for_each(|v| *v += 1.0);
            }
            assert_eq!(next, count);
            assert!(buffer.iter().all(|&v| v == 1.0));
        }
    }

    /// From the beginning and in rows from the end, until they meet.
    #[test]
    fn rows_are_given_once() {
        for (width, height, share) in [(1, 1, 0.9), (7, 3, 0.3), (64, 40, 0.5), (500, 333, 0.8), (90, 70, 0.0)] {
            let mut buffer = vec![0.0f32; width * height * 2];
            let pixels = Pixels::new(&mut buffer, 2, 1, 256, 4);
            let mut end = width * height;
            loop {
                let block = pixels.next();
                let rows = pixels.next_rows(width, share, if end % 3 == 0 { width } else { 0 }, 3 * width, 20 * width);
                if let Some((first, rows)) = &rows {
                    assert_eq!((first % width, first + rows.len() / 2), (0, end));
                    assert!(rows.len() / 2 <= 20 * width && share > 0.0);
                    end = *first;
                }
                if block.is_none() {
                    assert!(rows.is_none());
                    break;
                }
                for (_, block) in [block, rows].into_iter().flatten() {
                    block.iter_mut().for_each(|v| *v += 1.0);
                }
            }
            assert!(buffer.iter().all(|&v| v == 1.0));
        }
    }

    #[test]
    fn abort_is_stronger_than_finish() {
        let cancel = Cancel::default();
        let other = cancel.clone();
        assert!(!cancel.is_requested());
        other.finish();
        assert!(cancel.is_requested() && !cancel.is_abort());
        other.abort();
        other.finish();
        assert!(cancel.is_abort());
        cancel.clear();
        assert!(!other.is_requested());
    }
}
