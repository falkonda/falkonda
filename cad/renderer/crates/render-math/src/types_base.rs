/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_base.h`.

#![allow(non_camel_case_types)]

pub type uchar = u8;
pub type ushort = u16;
pub type uint = u32;

/// Make offset a multiple of alignment, rounding up. Alignment must be a power of two.
#[inline(always)]
pub const fn align_up(offset: usize, alignment: usize) -> usize {
    (offset + alignment - 1) & !(alignment - 1)
}

/// Divide x by y, rounding up.
#[inline(always)]
pub const fn divide_up(x: usize, y: usize) -> usize {
    x.div_ceil(y)
}

/// Divide x by (1 << y), rounding up.
#[inline(always)]
pub const fn divide_up_by_shift(x: usize, y: usize) -> usize {
    (x + ((1 << y) - 1)) >> y
}

/// Make x a multiple of another number, rounding up.
#[inline(always)]
pub const fn round_up(x: usize, multiple: usize) -> usize {
    x.div_ceil(multiple) * multiple
}

/// Make x a multiple of another number, rounding down.
#[inline(always)]
pub const fn round_down(x: usize, multiple: usize) -> usize {
    (x / multiple) * multiple
}

/// Test if x is a power of two. As in the original, zero counts as one.
#[inline(always)]
pub const fn is_power_of_two(x: usize) -> bool {
    x & x.wrapping_sub(1) == 0
}

/// Implements `a[i]` for a vector type with named fields.
macro_rules! impl_index {
    ($t:ty, $e:ty, $($i:literal => $f:ident),+) => {
        impl core::ops::Index<usize> for $t {
            type Output = $e;
            #[inline(always)]
            fn index(&self, i: usize) -> &$e {
                match i {
                    $($i => &self.$f,)+
                    _ => panic!("vector index out of range"),
                }
            }
        }
        impl core::ops::IndexMut<usize> for $t {
            #[inline(always)]
            fn index_mut(&mut self, i: usize) -> &mut $e {
                match i {
                    $($i => &mut self.$f,)+
                    _ => panic!("vector index out of range"),
                }
            }
        }
    };
}
pub(crate) use impl_index;
