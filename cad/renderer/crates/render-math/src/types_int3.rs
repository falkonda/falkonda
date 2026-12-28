/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_int3.h`.

use crate::types_base::impl_index;

/// 16 bytes like the original's SSE type. `w` takes part in lane-wise operations but never in comparisons.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default)]
pub struct Int3 {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub w: i32,
}
impl_index!(Int3, i32, 0 => x, 1 => y, 2 => z);

#[inline(always)]
pub const fn make_int3(x: i32, y: i32, z: i32) -> Int3 {
    Int3 { x, y, z, w: 0 }
}

/// `make_int3(int)`: fills all four lanes, like the original.
#[inline(always)]
pub const fn make_int3_i(i: i32) -> Int3 {
    Int3 { x: i, y: i, z: i, w: i }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PackedInt3 {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}
impl_index!(PackedInt3, i32, 0 => x, 1 => y, 2 => z);

#[inline(always)]
pub const fn make_packed_int3(x: i32, y: i32, z: i32) -> PackedInt3 {
    PackedInt3 { x, y, z }
}

impl From<Int3> for PackedInt3 {
    #[inline(always)]
    fn from(a: Int3) -> Self {
        make_packed_int3(a.x, a.y, a.z)
    }
}

impl From<PackedInt3> for Int3 {
    #[inline(always)]
    fn from(a: PackedInt3) -> Self {
        make_int3(a.x, a.y, a.z)
    }
}
