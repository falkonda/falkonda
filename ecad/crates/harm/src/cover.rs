//! Which places of the program a file has reached. With that, damaged files that get somewhere new are damaged again.
//!
//! The compiler counts if it is asked to: `.cargo/config.toml` can't do that for one program only, so the note
//! `docs/notes/damaged-files.md` has the command. Without it nothing is counted, and all else works.
#![expect(unsafe_code, reason = "the compiler hands over its counters as two pointers")]

use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

/// The counters of each part of the program.
static PARTS: Mutex<Vec<&'static [AtomicU8]>> = Mutex::new(Vec::new());

/// Called by the start code of each part that counts.
///
/// # Safety
/// `start` and `stop` are the ends of one array that lives as long as the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __sanitizer_cov_8bit_counters_init(start: *const u8, stop: *const u8) {
    let size = (stop as usize).saturating_sub(start as usize);
    // SAFETY: the array is never moved or freed, and an `AtomicU8` lies like a `u8`.
    let part = unsafe { std::slice::from_raw_parts(start.cast::<AtomicU8>(), size) };
    let Ok(mut parts) = PARTS.lock() else { return };
    if !parts.iter().any(|p| p.as_ptr() == part.as_ptr()) {
        parts.push(part);
    }
}

/// Also called by that code. We don't need it.
#[unsafe(no_mangle)]
pub extern "C" fn __sanitizer_cov_pcs_init(_: *const usize, _: *const usize) {}

/// What was reached so far, and how often at least.
#[derive(Default)]
pub struct Seen {
    parts: Vec<&'static [AtomicU8]>,
    known: Vec<Vec<u8>>,
}

impl Seen {
    pub fn new() -> Seen {
        let parts = PARTS.lock().map(|p| p.clone()).unwrap_or_default();
        Seen { known: parts.iter().map(|p| vec![0; p.len()]).collect(), parts }
    }

    pub fn is_counting(&self) -> bool {
        !self.parts.is_empty()
    }

    /// Before a file is read.
    pub fn clear(&self) {
        self.parts.iter().flat_map(|p| p.iter()).for_each(|c| c.store(0, Relaxed));
    }

    /// After it: how many places were reached that were not before, or many more times.
    pub fn take(&mut self) -> usize {
        let mut new = 0;
        for (part, known) in self.parts.iter().zip(&mut self.known) {
            for (c, k) in part.iter().zip(known) {
                let bit = match c.load(Relaxed) {
                    0 => continue,
                    1 => 1,
                    2..=15 => 2,
                    _ => 4,
                };
                if *k & bit == 0 {
                    *k |= bit;
                    new += 1;
                }
            }
        }
        new
    }

    /// Places that were reached at all, and all that there are.
    pub fn count(&self) -> (usize, usize) {
        let all = self.known.iter().flatten();
        (all.clone().filter(|k| **k != 0).count(), all.count())
    }
}
