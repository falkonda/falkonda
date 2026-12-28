/* SPDX-License-Identifier: Apache-2.0 */

//! Writing passes to the render buffer and reading them back (`kernel/film`).
//!
//! `render_buffer` is the whole buffer as a slice. Where the original has a pointer to the pixel, the slice begins at
//! the pixel; where it adds an offset to that pointer, `&mut buffer[offset..]` is passed on. A null pointer is an empty
//! slice.

pub mod adaptive_sampling;
pub mod aov_passes;
pub mod cryptomatte_passes;
pub mod data_passes;
pub mod denoising_passes;
pub mod light_passes;
pub mod read;
pub mod volume_guiding_denoise;
pub mod write;
