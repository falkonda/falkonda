/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_uchar4.h`.

use crate::types_base::impl_index;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Uchar4 {
    pub x: u8,
    pub y: u8,
    pub z: u8,
    pub w: u8,
}
impl_index!(Uchar4, u8, 0 => x, 1 => y, 2 => z, 3 => w);

#[inline(always)]
pub const fn make_uchar4(x: u8, y: u8, z: u8, w: u8) -> Uchar4 {
    Uchar4 { x, y, z, w }
}
