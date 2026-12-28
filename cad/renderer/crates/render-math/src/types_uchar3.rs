/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_uchar3.h`.

use crate::types_base::impl_index;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Uchar3 {
    pub x: u8,
    pub y: u8,
    pub z: u8,
}
impl_index!(Uchar3, u8, 0 => x, 1 => y, 2 => z);

#[inline(always)]
pub const fn make_uchar3(x: u8, y: u8, z: u8) -> Uchar3 {
    Uchar3 { x, y, z }
}
