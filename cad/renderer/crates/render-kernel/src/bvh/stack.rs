/* SPDX-License-Identifier: Apache-2.0 */

//! The stack of a traversal. Not from the original, which writes `traversal_stack[++stack_ptr]` into an array that begins
//! uninitialised. Rust knows no such array, and clearing 768 bytes for every ray cost instructions that no ray
//! needs (docs/STATUS.md). So this type keeps the number of entries itself and hands out only what was pushed before.
//!
//! This needs `unsafe`. All of it is in this file, and rests on one rule: `entries[..len]` were written.

#![allow(unsafe_code)]

use core::mem::MaybeUninit;

use crate::bvh::types::{BVH_STACK_SIZE, ENTRYPOINT_SENTINEL};

pub struct TraversalStack {
    /// `stack_ptr + 1` of the original.
    len: usize,
    entries: [MaybeUninit<i32>; BVH_STACK_SIZE],
}

impl TraversalStack {
    /// Holds one entry, which says that the traversal is at its end.
    #[inline(always)]
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let mut stack = TraversalStack { len: 0, entries: [const { MaybeUninit::uninit() }; BVH_STACK_SIZE] };
        stack.push(ENTRYPOINT_SENTINEL);
        stack
    }

    /// Stops the program when the stack is full.
    #[inline(always)]
    pub fn push(&mut self, node_addr: i32) {
        self.entries[self.len].write(node_addr);
        self.len += 1;
    }

    /// Stops the program when the stack is empty.
    #[inline(always)]
    pub fn pop(&mut self) -> i32 {
        /* 0 - 1 is far beyond the end of the array: one test for both ends. */
        let last = self.len.wrapping_sub(1);
        let entry = &self.entries[last];
        self.len = last;
        // SAFETY: `last` was below `len`, and all entries below `len` were written by `push`.
        unsafe { entry.assume_init() }
    }

    /// `stack_ptr < 0`
    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_a_vec() {
        let mut stack = TraversalStack::new();
        let mut vec = vec![ENTRYPOINT_SENTINEL];
        let mut seed = 1u64;
        for _ in 0..20000 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            if (seed >> 33) % 5 < 3 && vec.len() < BVH_STACK_SIZE {
                stack.push(seed as i32);
                vec.push(seed as i32);
            } else if let Some(entry) = vec.pop() {
                assert_eq!(stack.pop(), entry);
            }
            assert_eq!(stack.is_empty(), vec.is_empty());
        }
    }

    #[test]
    #[should_panic(expected = "index out of bounds")]
    fn empty() {
        let mut stack = TraversalStack::new();
        assert_eq!(stack.pop(), ENTRYPOINT_SENTINEL);
        assert!(stack.is_empty());
        stack.pop();
    }

    #[test]
    #[should_panic(expected = "index out of bounds")]
    fn full() {
        let mut stack = TraversalStack::new();
        (0..BVH_STACK_SIZE as i32).for_each(|i| stack.push(i));
    }
}
