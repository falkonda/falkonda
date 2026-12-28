/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_uint2.h`.

use crate::types_base::impl_index;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Uint2 {
    pub x: u32,
    pub y: u32,
}
impl_index!(Uint2, u32, 0 => x, 1 => y);

#[inline(always)]
pub const fn make_uint2(x: u32, y: u32) -> Uint2 {
    Uint2 { x, y }
}
