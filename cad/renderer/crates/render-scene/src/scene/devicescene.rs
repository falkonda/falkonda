/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/devicescene.h` and `scene/devicescene.cpp`, and of what is needed of `device/memory.h`.

use std::ops::{Deref, DerefMut};

use render_kernel::data_arrays::PackedSphericalHarmonicsRest;
use render_kernel::globals::KernelGlobals;
use render_kernel::kernel_data_arrays;
use render_kernel::pod::{Pod, cast_slice, cast_slice_mut};
use render_kernel::types::*;
use render_kernel::types_image::*;
use render_math::*;

/// `device_vector<T>`: an array that the kernel reads. The kernel here runs on the processor and reads the same memory,
/// so there is nothing to copy; what stays are the marks that tell which arrays have to be written again.
#[derive(Clone, Debug)]
pub struct DeviceVector<T> {
    data: Vec<T>,
    modified: bool,
    need_realloc_: bool,
}

impl<T> Default for DeviceVector<T> {
    fn default() -> Self {
        DeviceVector { data: Vec::new(), modified: true, need_realloc_: true }
    }
}

impl<T: Pod> DeviceVector<T> {
    /// Host memory allocation. Old values stay only if the size is the same.
    pub fn alloc(&mut self, width: usize) -> &mut [T] {
        if width != self.data.len() {
            self.data = vec![T::zeroed(); width];
            self.modified = true;
        }
        &mut self.data
    }

    /// Host memory resize. Only use this if the original data needs to be preserved, it is faster to call `alloc()` if it
    /// can be discarded.
    pub fn resize(&mut self, width: usize) -> &mut [T] {
        self.data.resize(width, T::zeroed());
        &mut self.data
    }

    /// Take over data from an existing array.
    pub fn steal_data(&mut self, from: Vec<T>) {
        self.data = from;
    }

    pub fn give_data(&mut self) -> Vec<T> {
        std::mem::take(&mut self.data)
    }

    /// Free device and host memory.
    pub fn free(&mut self) {
        self.data = Vec::new();
        self.modified = true;
        self.need_realloc_ = true;
    }

    pub fn free_if_need_realloc(&mut self, force_free: bool) {
        if self.need_realloc_ || force_free {
            self.free();
        }
    }

    pub fn is_modified(&self) -> bool {
        self.modified
    }

    pub fn need_realloc(&self) -> bool {
        self.need_realloc_
    }

    pub fn tag_modified(&mut self) {
        self.modified = true;
    }

    pub fn tag_realloc(&mut self) {
        self.need_realloc_ = true;
        self.tag_modified();
    }

    pub fn copy_to_device_if_modified(&mut self) {}

    pub fn copy_to_device(&mut self) {}

    pub fn clear_modified(&mut self) {
        self.modified = false;
        self.need_realloc_ = false;
    }
}

impl<T> Deref for DeviceVector<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        &self.data
    }
}

impl<T> DerefMut for DeviceVector<T> {
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.data
    }
}

macro_rules! device_scene {
    ($($t:ident $name:ident;)*) => {
        /// All arrays the kernel reads (`kernel/data_arrays.h`), and its constants.
        #[derive(Clone, Default)]
        pub struct DeviceScene {
            $(pub $name: DeviceVector<$t>,)*
            pub data: KernelData,
            /// Memory of the pictures, by the number in `image_info`. In place of the pointers of the original.
            pub images: Vec<DeviceImage>,
        }

        impl DeviceScene {
            /// The scene as the kernel wants it. `images` is `self.image_bytes()`.
            pub fn kernel_globals<'a>(&'a self, images: &'a [&'a [u8]]) -> KernelGlobals<'a> {
                KernelGlobals { data: self.data, $($name: &self.$name,)* images }
            }
        }
    };
}
kernel_data_arrays! { device_scene }

impl DeviceScene {
    pub fn image_bytes(&self) -> Vec<&[u8]> {
        self.images.iter().map(DeviceImage::bytes).collect()
    }
}

/// Pixels of a picture. They begin at a multiple of 16 bytes, as the kernel wants them.
#[derive(Clone, Debug, Default)]
pub struct DeviceImage {
    memory: std::sync::Arc<Vec<Float4>>,
    size: usize,
}

impl DeviceImage {
    pub fn new<T: Pod>(pixels: &[T]) -> Self {
        let bytes: &[u8] = cast_slice(pixels);
        let mut memory = vec![zero_float4(); bytes.len().div_ceil(size_of::<Float4>())];
        cast_slice_mut::<Float4, u8>(&mut memory)[..bytes.len()].copy_from_slice(bytes);
        DeviceImage { memory: memory.into(), size: bytes.len() }
    }

    pub fn bytes(&self) -> &[u8] {
        &cast_slice(&self.memory[..])[..self.size]
    }
}
