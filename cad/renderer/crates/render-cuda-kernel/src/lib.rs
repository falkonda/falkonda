/* SPDX-License-Identifier: Apache-2.0 */

//! The kernel on a graphics card of NVIDIA: a thread of the card for each pixel, which does what a thread of the processor
//! does (`render_samples_full_pipeline` in render-session). The host is `render-cuda`.

#![no_std]
#![feature(abi_ptx, stdarch_nvptx)]

mod convolve;

use core::arch::nvptx::*;
use core::slice::{from_raw_parts, from_raw_parts_mut};

use render_kernel::data_arrays::*;
use render_kernel::globals::KernelGlobals;
use render_kernel::integrator::init_from_camera::integrator_init_from_camera;
use render_kernel::integrator::megakernel::integrator_megakernel_pass;
use render_kernel::integrator::path_state::path_state_init_queues;
use render_kernel::integrator::state::IntegratorState;
use render_kernel::kernel_data_arrays;
use render_kernel::types::*;
use render_kernel::types_image::*;
use render_math::*;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { trap() }
}

/// An array in the memory of the card.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Array {
    at: *const u8,
    len: u64,
}

macro_rules! arrays {
    ($($t:ident $name:ident;)+) => {
        /// What the host sends: the same order as in `kernel_data_arrays!`, then the images, an array of arrays.
        #[repr(C)]
        pub struct SceneArrays {
            $($name: Array,)+
            images: Array,
        }

        /// Puts together what the kernel reads. One thread does it, once for a scene.
        ///
        /// # Safety
        /// The arrays are whole and of these types, and `globals` has room (see `globals_size`).
        #[unsafe(no_mangle)]
        pub unsafe extern "ptx-kernel" fn prepare(
            data: *const KernelData,
            arrays: *const SceneArrays,
            globals: *mut KernelGlobals<'static>,
        ) {
            unsafe {
                let arrays = &*arrays;
                globals.write(KernelGlobals {
                    data: *data,
                    $($name: from_raw_parts(arrays.$name.at.cast::<$t>(), arrays.$name.len as usize),)+
                    images: from_raw_parts(arrays.images.at.cast::<&[u8]>(), arrays.images.len as usize),
                });
            }
        }
    };
}
kernel_data_arrays! { arrays }

/// # Safety
/// `size` is a place for one number.
#[unsafe(no_mangle)]
pub unsafe extern "ptx-kernel" fn globals_size(size: *mut u64) {
    unsafe { *size = size_of::<KernelGlobals>() as u64 }
}

/// Which pixels. The same struct is in render-cuda.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Job {
    width: u32,
    height: u32,
    full_x: i32,
    full_y: i32,
    offset: i32,
    stride: i32,
    pass_stride: u32,
    sample_offset: u32,
}

/// Edge of a tile. Its pixels are the threads of a block: neighbours do similar things, and those that do run together.
const TILE: u32 = 8;

/// # Safety
/// `globals` was written by `prepare`, and the buffer has all pixels of the job.
#[unsafe(no_mangle)]
pub unsafe extern "ptx-kernel" fn render(
    globals: *const KernelGlobals<'static>,
    job: *const Job,
    buffer: *mut f32,
    first_tile: u64,
    start_sample: u64,
    num_samples: u64,
) {
    unsafe {
        let (kg, job) = (&*globals, *job);
        let (start_sample, num_samples) = (start_sample as u32, num_samples as u32);
        let tile = first_tile as u32 + _block_idx_x() as u32;
        let tiles_wide = job.width.div_ceil(TILE);
        /* Each 32 threads run together, so they are to be a compact piece: 8 x 4 pixels. */
        let thread = _thread_idx_x() as u32;
        let x = tile % tiles_wide * TILE + thread % TILE;
        let y = tile / tiles_wide * TILE + thread / TILE;
        if x >= job.width || y >= job.height {
            return;
        }
        let pixel = y * job.width + x;
        let size = job.pass_stride as usize;
        let render_buffer = from_raw_parts_mut(buffer.add(pixel as usize * size), size);
        let (x, y) = (job.full_x + x as i32, job.full_y + y as i32);
        let mut work_tile = KernelWorkTile {
            x: x as u32,
            y: y as u32,
            w: 1,
            h: 1,
            start_sample,
            sample_offset: job.sample_offset,
            num_samples: 1,
            offset: job.offset - pixel as i32,
            stride: job.stride as u32,
            ..Default::default()
        };

        let has_shadow_catcher = kg.data.integrator.has_shadow_catcher != 0;
        let mut state = IntegratorState::new();
        let mut split = IntegratorState::new();
        path_state_init_queues(&mut split);
        let end = start_sample + num_samples;
        /* A path that is done makes room for the next sample at once, and does not wait for its neighbours. */
        let mut busy = false;
        loop {
            if !busy {
                let sample = work_tile.start_sample;
                if sample >= end
                    || !integrator_init_from_camera(kg, &mut state, &work_tile, render_buffer, x, y, sample as i32)
                {
                    break;
                }
                work_tile.start_sample += 1;
            }
            let split = if has_shadow_catcher { Some(&mut split) } else { None };
            busy = integrator_megakernel_pass(kg, &mut state, split, render_buffer);
        }
    }
}

/// Threads of a block that does a step of a network.
const CROWD: usize = 128;

/// Does a part of a step of a network, see `convolve`. `first`: how many threads did the parts before.
///
/// # Safety
/// Everything is there and as large as `sizes` says.
#[unsafe(no_mangle)]
pub unsafe extern "ptx-kernel" fn convolve_step(
    sizes: *const convolve::Sizes,
    one: *const convolve::Four,
    other: *const convolve::Four,
    weights: *const convolve::Four,
    bias: *const convolve::Four,
    result: *mut convolve::Four,
    first: u64,
) {
    unsafe {
        let index = first as usize + _block_idx_x() as usize * CROWD + _thread_idx_x() as usize;
        convolve::convolve(&*sizes, [one, other], weights, bias, result, index);
    }
}
