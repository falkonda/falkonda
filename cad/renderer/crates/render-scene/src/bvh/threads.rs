/* SPDX-License-Identifier: Apache-2.0 */

//! Stands for the original's `TaskPool`, as far as the builder uses it.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicIsize, Ordering};

/// How many threads more may start: as many as the processor runs at once, for all trees that are built together.
fn free_threads() -> &'static AtomicIsize {
    static FREE: OnceLock<AtomicIsize> = OnceLock::new();
    FREE.get_or_init(|| {
        AtomicIsize::new(std::thread::available_parallelism().map_or(1, |n| n.get()) as isize - 1)
    })
}

/// Runs both, at the same time if a processor is free. The results do not depend on that.
pub fn join<A: Send, B: Send>(a: impl FnOnce() -> A + Send, b: impl FnOnce() -> B + Send) -> (A, B) {
    let free = free_threads();
    if free.fetch_sub(1, Ordering::Relaxed) <= 0 {
        free.fetch_add(1, Ordering::Relaxed);
        return (a(), b());
    }
    std::thread::scope(|scope| {
        let b = scope.spawn(|| {
            let b = b();
            free.fetch_add(1, Ordering::Relaxed);
            b
        });
        (a(), b.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
    })
}
