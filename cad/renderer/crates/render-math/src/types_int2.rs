/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_int2.h`.

use crate::types_base::impl_index;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Int2 {
    pub x: i32,
    pub y: i32,
}
impl_index!(Int2, i32, 0 => x, 1 => y);

#[inline(always)]
pub const fn make_int2(x: i32, y: i32) -> Int2 {
    Int2 { x, y }
}

/// `make_int2(int)`
#[inline(always)]
pub const fn make_int2_i(i: i32) -> Int2 {
    Int2 { x: i, y: i }
}
