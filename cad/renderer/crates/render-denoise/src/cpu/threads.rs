//! Threads that work through a list of independent pieces.

use std::sync::Mutex;

/// Calls `work` for every item, in up to `threads` threads, this one included. Each thread makes a `scratch` of its own.
pub fn for_each<T, S>(
    threads: usize,
    items: impl Iterator<Item = T> + Send,
    scratch: impl Fn() -> S + Sync,
    work: impl Fn(&mut S, T) + Sync,
) {
    let items = Mutex::new(items);
    let run = || {
        let mut scratch = scratch();
        loop {
            /* The lock is free again before the work begins. */
            let Some(item) = items.lock().unwrap().next() else { return };
            work(&mut scratch, item);
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..threads {
            scope.spawn(run);
        }
        run();
    });
}
