/* SPDX-License-Identifier: Apache-2.0 */

//! The stack of the shader machine. Not from the original, which leaves `float stack[SVM_STACK_SIZE]` uninitialised. Rust
//! knows no such array, and clearing 1020 bytes for each shader costs more than many shaders need of it: the compiler of the
//! shaders hands out the first free places, so most use the first ten or twenty of 255.
//!
//! This one behaves like an array that begins with zeros: what lies below `written` was written or cleared, everything above
//! reads as zero, and is cleared when something is written behind it.
//!
//! This needs `unsafe`. All of it is in this file, and rests on one rule: `places[..written]` were written.

#![allow(unsafe_code)]

use core::mem::MaybeUninit;

use crate::svm::types::SVM_STACK_SIZE;

pub struct SVMStack {
    /// At most `SVM_STACK_SIZE`.
    written: usize,
    places: [MaybeUninit<f32>; SVM_STACK_SIZE],
}

impl SVMStack {
    #[inline(always)]
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        SVMStack { written: 0, places: [const { MaybeUninit::uninit() }; SVM_STACK_SIZE] }
    }

    /// `N` numbers from `a` on. Stops the program if they are not all on the stack.
    #[inline(always)]
    pub fn load<const N: usize>(&self, a: u32) -> [f32; N] {
        if a as u64 + N as u64 <= self.written as u64 {
            // SAFETY: all of them lie below `written`, and MaybeUninit<f32> has the layout of f32.
            unsafe { self.places.as_ptr().add(a as usize).cast::<[f32; N]>().read() }
        } else {
            self.load_above(a as usize)
        }
    }

    #[cold]
    #[inline(never)]
    fn load_above<const N: usize>(&self, a: usize) -> [f32; N] {
        let places = &self.places[a..][..N];
        // SAFETY: only what lies below `written` is read.
        core::array::from_fn(|i| if a + i < self.written { unsafe { places[i].assume_init() } } else { 0.0 })
    }

    /// Writes `N` numbers from `a` on. Stops the program if there is no room for them.
    #[inline(always)]
    pub fn store<const N: usize>(&mut self, a: u32, values: [f32; N]) {
        let a = a as usize;
        if a > self.written {
            self.clear(a);
        }
        let places = &mut self.places[a..][..N];
        for (place, value) in places.iter_mut().zip(values) {
            place.write(value);
        }
        self.written = self.written.max(a + N);
    }

    #[cold]
    #[inline(never)]
    fn clear(&mut self, to: usize) {
        self.places[self.written..to].fill(MaybeUninit::new(0.0));
        self.written = to;
    }

    /// Everything, for tests.
    pub fn to_array(&self) -> [f32; SVM_STACK_SIZE] {
        self.load_above(0)
    }
}

impl From<[f32; SVM_STACK_SIZE]> for SVMStack {
    fn from(values: [f32; SVM_STACK_SIZE]) -> Self {
        let mut stack = SVMStack::new();
        stack.store(0, values);
        stack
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
        for round in 0..300 {
            let (mut ours, mut array) = (SVMStack::new(), [0.0; SVM_STACK_SIZE]);
            for step in 0..60 {
                let near = if round % 2 == 0 { 30 } else { SVM_STACK_SIZE - 2 };
                let a = next(near);
                let value = step as f32 + 1.0;
                match next(4) {
                    0 => {
                        ours.store(a as u32, [value]);
                        array[a] = value;
                    }
                    1 => {
                        ours.store(a as u32, [value, -value, 0.5]);
                        array[a..a + 3].copy_from_slice(&[value, -value, 0.5]);
                    }
                    2 => assert_eq!(ours.load::<1>(a as u32), array[a..a + 1]),
                    _ => assert_eq!(ours.load::<3>(a as u32), array[a..a + 3]),
                }
                ours = core::hint::black_box(ours);
            }
            assert_eq!(ours.to_array(), array);
        }
        assert_eq!(SVMStack::from([2.5; SVM_STACK_SIZE]).to_array(), [2.5; SVM_STACK_SIZE]);
    }

    #[test]
    #[should_panic]
    fn load_beyond_the_end() {
        SVMStack::from([0.0; SVM_STACK_SIZE]).load::<3>(SVM_STACK_SIZE as u32 - 2);
    }

    #[test]
    #[should_panic]
    fn store_beyond_the_end() {
        SVMStack::new().store(SVM_STACK_SIZE as u32 - 2, [1.0; 3]);
    }

    #[test]
    #[should_panic]
    fn far_away() {
        SVMStack::new().load::<3>(u32::MAX);
    }
}
