/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_int4.h`.

use crate::types_base::impl_index;

#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Int4 {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub w: i32,
}
impl_index!(Int4, i32, 0 => x, 1 => y, 2 => z, 3 => w);

#[inline(always)]
pub const fn make_int4(x: i32, y: i32, z: i32, w: i32) -> Int4 {
    Int4 { x, y, z, w }
}

/// `make_int4(int)`
#[inline(always)]
pub const fn make_int4_i(i: i32) -> Int4 {
    Int4 { x: i, y: i, z: i, w: i }
}

#[inline(always)]
pub const fn zero_int4() -> Int4 {
    make_int4_i(0)
}
