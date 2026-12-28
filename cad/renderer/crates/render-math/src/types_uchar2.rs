/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_uchar2.h`.

use crate::types_base::impl_index;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Uchar2 {
    pub x: u8,
    pub y: u8,
}
impl_index!(Uchar2, u8, 0 => x, 1 => y);

#[inline(always)]
pub const fn make_uchar2(x: u8, y: u8) -> Uchar2 {
    Uchar2 { x, y }
}
