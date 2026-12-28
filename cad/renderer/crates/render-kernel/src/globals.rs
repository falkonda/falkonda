/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/device/cpu/globals.h`.
//!
//! `kernel_data` of the original is `kg.data`, `kernel_data_fetch(name, index)` is `kernel_data_fetch!(kg, name, index)`.
//! The profiler and the counter of missing image tiles have no place here (docs/KERNEL.md).

use render_math::*;

use crate::data_arrays::*;
use crate::kernel_data_arrays;
use crate::pod::Pod;
use crate::types::*;
use crate::types_image::*;

macro_rules! globals {
    ($($t:ident $name:ident;)+) => {
        /// Everything the kernel reads: the same for all threads, never written.
        #[derive(Clone, Copy)]
        pub struct KernelGlobals<'a> {
            pub data: KernelData,
            $(pub $name: &'a [$t],)+
            /// The pixels of each entry of `image_info`, where the original has the address `KernelImageInfo::data`.
            pub images: &'a [&'a [u8]],
        }

        impl KernelGlobals<'_> {
            /// No scene: all arrays are empty.
            pub fn new() -> Self {
                KernelGlobals { data: KernelData::zeroed(), $($name: &[],)+ images: &[] }
            }
        }
    };
}
kernel_data_arrays! { globals }

impl Default for KernelGlobals<'_> {
    fn default() -> Self {
        Self::new()
    }
}

/// `kernel_data_fetch(name, index)`: an entry of a scene array, as a place (`&kernel_data_fetch!(..)` borrows it).
#[macro_export]
macro_rules! kernel_data_fetch {
    ($kg:expr, $name:ident, $index:expr) => {
        $kg.$name[($index) as usize]
    };
}
