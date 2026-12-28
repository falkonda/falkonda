/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_uint3.h`.

use crate::types_base::impl_index;

/// 12 bytes, also in the original.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Uint3 {
    pub x: u32,
    pub y: u32,
    pub z: u32,
}
impl_index!(Uint3, u32, 0 => x, 1 => y, 2 => z);

pub type PackedUint3 = Uint3;

#[inline(always)]
pub const fn make_uint3(x: u32, y: u32, z: u32) -> Uint3 {
    Uint3 { x, y, z }
}

#[inline(always)]
pub const fn make_packed_uint3(x: u32, y: u32, z: u32) -> PackedUint3 {
    make_uint3(x, y, z)
}
