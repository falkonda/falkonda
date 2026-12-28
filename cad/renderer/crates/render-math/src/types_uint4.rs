/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_uint4.h`.

use crate::types_base::impl_index;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Uint4 {
    pub x: u32,
    pub y: u32,
    pub z: u32,
    pub w: u32,
}
impl_index!(Uint4, u32, 0 => x, 1 => y, 2 => z, 3 => w);

#[inline(always)]
pub const fn make_uint4(x: u32, y: u32, z: u32, w: u32) -> Uint4 {
    Uint4 { x, y, z, w }
}
