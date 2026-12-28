/* SPDX-License-Identifier: Apache-2.0 */

//! The closures of a `ShaderData`.
//!
//! The original leaves its `closure[MAX_CLOSURE]` uninitialised, and most shaders use one to five of the 64. Clearing all of
//! them (5 KB) for each hit, each lamp and each shadow took 4 to 5 % of the time of a picture. So a place is cleared when
//! it is first written, and a place that was never written reads as zero: the same as if all had been cleared.
//!
//! This needs `unsafe`, because Rust knows no array with holes. All of it is in this file, and rests on one rule: the bit
//! `i` of `written` is set only after `places[i]` was written.

#![allow(unsafe_code)]

use core::mem::MaybeUninit;
use core::ops::{Index, IndexMut, RangeTo};

use render_math::zero_float3;

use crate::types::{MAX_CLOSURE, ShaderClosure};

const _: () = assert!(MAX_CLOSURE == u64::BITS as usize);

const ZERO: ShaderClosure = ShaderClosure {
    weight: zero_float3(),
    type_: 0,
    sample_weight: 0.0,
    _pad: [0; 2],
    N: zero_float3(),
    data: [0.0; 12],
};
static NEVER_WRITTEN: ShaderClosure = ZERO;

/// Behaves like `[ShaderClosure; MAX_CLOSURE + 1]` that begins with zeros.
///
/// The last place is for `bsdf_alloc_maybe_emission`: a closure that only has to exist until the function ends (a local
/// variable in the original).
#[derive(Clone, Copy)]
pub struct ShaderClosures {
    written: u64,
    places: [MaybeUninit<ShaderClosure>; MAX_CLOSURE],
    last: ShaderClosure,
}

/// The bits of the first `n` places.
#[inline(always)]
fn first(n: usize) -> u64 {
    assert!(n <= MAX_CLOSURE, "closure {n} of {MAX_CLOSURE}");
    if n == 0 { 0 } else { u64::MAX >> (MAX_CLOSURE - n) }
}

impl ShaderClosures {
    #[inline(always)]
    pub const fn new() -> Self {
        ShaderClosures { written: 0, places: [const { MaybeUninit::uninit() }; MAX_CLOSURE], last: ZERO }
    }

    #[cold]
    #[inline(never)]
    fn clear(&mut self, mut missing: u64) {
        while missing != 0 {
            let index = missing.trailing_zeros() as usize;
            self.places[index].write(ZERO);
            self.written |= 1 << index;
            missing &= missing - 1;
        }
    }
}

impl Default for ShaderClosures {
    fn default() -> Self {
        Self::new()
    }
}

impl Index<usize> for ShaderClosures {
    type Output = ShaderClosure;

    #[inline(always)]
    fn index(&self, index: usize) -> &ShaderClosure {
        if index == MAX_CLOSURE {
            return &self.last;
        }
        let place = &self.places[index];
        if (self.written >> index) & 1 != 0 {
            // SAFETY: the bit says that this place was written.
            unsafe { place.assume_init_ref() }
        } else {
            &NEVER_WRITTEN
        }
    }
}

impl IndexMut<usize> for ShaderClosures {
    #[inline(always)]
    fn index_mut(&mut self, index: usize) -> &mut ShaderClosure {
        if index == MAX_CLOSURE {
            return &mut self.last;
        }
        let place = &mut self.places[index];
        if (self.written >> index) & 1 == 0 {
            place.write(ZERO);
            self.written |= 1 << index;
        }
        // SAFETY: written just now, or before as the bit says.
        unsafe { place.assume_init_mut() }
    }
}

/// The first closures. Stops the program if one of them was never written.
impl Index<RangeTo<usize>> for ShaderClosures {
    type Output = [ShaderClosure];

    #[inline(always)]
    fn index(&self, range: RangeTo<usize>) -> &[ShaderClosure] {
        let bits = first(range.end);
        assert!(self.written & bits == bits, "a closure in the list was never written");
        // SAFETY: the bits of all these places are set, and MaybeUninit<T> has the layout of T.
        unsafe { core::slice::from_raw_parts(self.places.as_ptr().cast::<ShaderClosure>(), range.end) }
    }
}

impl IndexMut<RangeTo<usize>> for ShaderClosures {
    #[inline(always)]
    fn index_mut(&mut self, range: RangeTo<usize>) -> &mut [ShaderClosure] {
        let missing = first(range.end) & !self.written;
        if missing != 0 {
            self.clear(missing);
        }
        // SAFETY: all these places are written now, and MaybeUninit<T> has the layout of T.
        unsafe { core::slice::from_raw_parts_mut(self.places.as_mut_ptr().cast::<ShaderClosure>(), range.end) }
    }
}

impl core::fmt::Debug for ShaderClosures {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let written = (0..MAX_CLOSURE).filter(|i| (self.written >> i) & 1 != 0);
        f.debug_map().entries(written.map(|i| (i, &self[i]))).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Any order of reading and writing gives what an array of zeros gives.
    #[test]
    fn like_an_array_of_zeros() {
        let mut seed = 1u64;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let same = |a: &ShaderClosure, b: &ShaderClosure| {
            (a.type_, a.data, a.sample_weight) == (b.type_, b.data, b.sample_weight)
        };
        for _ in 0..200 {
            let mut ours = ShaderClosures::new();
            let mut array = [ZERO; MAX_CLOSURE + 1];
            for step in 0..60 {
                let i = next(MAX_CLOSURE + 1);
                match next(4) {
                    0 => (ours[i].data[step % 12], array[i].data[step % 12]) = (step as f32, step as f32),
                    1 => assert!(same(&ours[i], &array[i])),
                    2 => {
                        let n = next(6);
                        ours[..n].iter_mut().for_each(|sc| sc.sample_weight += 1.0);
                        array[..n].iter_mut().for_each(|sc| sc.sample_weight += 1.0);
                        assert!(ours[..n].iter().zip(&array[..n]).all(|(a, b)| same(a, b)));
                    }
                    _ => ours = core::hint::black_box(ours),
                }
            }
            assert!((0..=MAX_CLOSURE).all(|i| same(&ours[i], &array[i])));
            assert_eq!((&mut ours[..MAX_CLOSURE]).len(), MAX_CLOSURE);
            assert!(ours[..MAX_CLOSURE].iter().zip(&array).all(|(a, b)| same(a, b)));
        }
    }

    #[test]
    #[should_panic(expected = "never written")]
    fn list_with_a_hole() {
        let mut closures = ShaderClosures::new();
        closures[0].type_ = 1;
        closures[2].type_ = 1;
        let _ = &closures[..3];
    }

    #[test]
    #[should_panic]
    fn outside() {
        let _ = &ShaderClosures::new()[MAX_CLOSURE + 1];
    }
}
