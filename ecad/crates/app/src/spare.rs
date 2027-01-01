//! Memory that is free again goes back to the system once the hands rest. The C library of Linux keeps it otherwise:
//! after many changes of a large board it held four times what was in use.
#![allow(unsafe_code)]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

/// Giving back takes a moment for a large board, so not between two changes.
const REST: Duration = Duration::from_secs(3);

static FREED: AtomicU64 = AtomicU64::new(0);
static WAITS: AtomicBool = AtomicBool::new(false);

/// Much was freed just now.
pub(crate) fn freed() {
    FREED.fetch_add(1, Relaxed);
    if !cfg!(all(target_os = "linux", target_env = "gnu")) || WAITS.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(|| {
        let mut before = None;
        while before != Some(FREED.load(Relaxed)) {
            before = Some(FREED.load(Relaxed));
            std::thread::sleep(REST);
        }
        WAITS.store(false, Relaxed);
        give_back();
    });
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn give_back() {
    unsafe extern "C" {
        fn malloc_trim(pad: usize) -> i32;
    }
    // SAFETY: this function of glibc takes a number, may be called from every thread, and changes nothing in use.
    unsafe { malloc_trim(0) };
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn give_back() {}
