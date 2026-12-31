//! Sees how a reader ends: well, with a panic, with a full stack, with too much memory, or not at all.
#![expect(unsafe_code, reason = "an allocator that counts has to hand over to the one of the system")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::backtrace::Backtrace;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// As much as a reader may take for a file of 2 MB at most.
pub const MEMORY: usize = 3 << 29;
/// A main thread on Windows has 1 MB, and nothing else in the program has less.
pub const STACK: usize = 1 << 20;
/// How a process ends that took too much memory or time.
pub const FULL: i32 = 86;
pub const SLOW: i32 = 87;

pub struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static HIGHEST: AtomicUsize = AtomicUsize::new(0);
static IS_OVER: AtomicBool = AtomicBool::new(false);

fn more(size: usize) {
    let now = LIVE.fetch_add(size, Relaxed) + size;
    HIGHEST.fetch_max(now, Relaxed);
    if now > MEMORY && !IS_OVER.swap(true, Relaxed) {
        let trace = Backtrace::force_capture().to_string();
        note(&format!("memory: over {} MB\n{trace}", MEMORY >> 20));
        std::process::exit(FULL);
    }
}

// SAFETY: everything is done by the allocator of the system. This one only counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        more(layout.size());
        // SAFETY: as the caller promised.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        more(layout.size());
        // SAFETY: as the caller promised.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        // SAFETY: as the caller promised.
        unsafe { System.dealloc(at, layout) }
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if size > layout.size() {
            more(size - layout.size());
        } else {
            LIVE.fetch_sub(layout.size() - size, Relaxed);
        }
        // SAFETY: as the caller promised.
        unsafe { System.realloc(at, layout, size) }
    }
}

/// The most memory at once since this was asked for last.
pub fn highest() -> usize {
    HIGHEST.swap(LIVE.load(Relaxed), Relaxed)
}

/// Where a process writes down why it ends.
static NOTE: OnceLock<PathBuf> = OnceLock::new();

fn note(why: &str) {
    eprintln!("{why}");
    if let Some(file) = NOTE.get() {
        let _ = std::fs::write(file, why);
    }
}

/// The first panic since this was emptied.
static PANIC: Mutex<Option<String>> = Mutex::new(None);
/// When the file that is being read has to be done, in milliseconds since the start. 0 if none is.
static DUE: AtomicU64 = AtomicU64::new(0);

/// Watches from now on. `why` is written if the process has to end.
pub fn start(why: &Path, seconds: u64) -> impl Fn(&(dyn Fn() + Sync)) -> Result<(), String> + use<> {
    let _ = NOTE.set(why.to_owned());
    std::panic::set_hook(Box::new(|p| {
        let place = p.location().map_or(String::new(), |l| format!("{}:{}", l.file(), l.line()));
        let said = p.payload_as_str().unwrap_or("").to_owned();
        if let Ok(mut first) = PANIC.lock() {
            first.get_or_insert_with(|| {
                let trace = if std::env::var_os("RUST_BACKTRACE").is_some() { Backtrace::force_capture().to_string() } else { String::new() };
                format!("panic: {place}: {said}\n{trace}")
            });
        }
    }));
    let begin = Instant::now();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(50));
            let due = DUE.load(Relaxed);
            if due != 0 && begin.elapsed().as_millis() as u64 > due {
                note(&format!("time: over {seconds} s"));
                std::process::exit(SLOW);
            }
        }
    });
    move |f| {
        PANIC.lock().map_err(|e| e.to_string())?.take();
        DUE.store(begin.elapsed().as_millis() as u64 + 1000 * seconds, Relaxed);
        let done = catch_unwind(AssertUnwindSafe(f));
        DUE.store(0, Relaxed);
        done.map_err(|_| PANIC.lock().ok().and_then(|mut p| p.take()).unwrap_or_else(|| "panic".to_owned()))
    }
}
