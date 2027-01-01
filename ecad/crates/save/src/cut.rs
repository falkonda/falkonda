//! Switches the power off, for tests.
//!
//! After some steps no more step is done on this thread, not even one that would clean up. Files that were not
//! brought to the disk by then keep only the first half of what was written, as on a real disk.

use std::cell::{Cell, RefCell};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

thread_local! {
    static LEFT: Cell<Option<usize>> = const { Cell::new(None) };
    static OPEN: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// Does `f` with the power off after so many steps. True if there were more steps to do.
pub fn after(steps: usize, f: impl FnOnce()) -> bool {
    LEFT.set(Some(steps + 1));
    OPEN.with_borrow_mut(Vec::clear);
    f();
    let was_cut = LEFT.replace(None) == Some(0);
    for path in OPEN.take().into_iter().filter(|_| was_cut) {
        let Ok(length) = fs::metadata(&path).map(|m| m.len()) else { continue };
        if let Ok(file) = File::options().write(true).open(&path) {
            let _ = file.set_len(length / 2);
        }
    }
    was_cut
}

/// Does `f` again and again, each time cut off one step later, until it is done to its end.
/// `prepare` comes before and `check` after each time. Gives back how many cuts that were.
pub fn everywhere(mut prepare: impl FnMut(), mut f: impl FnMut(), mut check: impl FnMut(usize)) -> usize {
    for steps in 0.. {
        prepare();
        let was_cut = after(steps, &mut f);
        check(steps);
        if !was_cut {
            return steps;
        }
    }
    unreachable!("each file has an end")
}

pub(crate) fn step() -> io::Result<()> {
    match LEFT.get() {
        None => Ok(()),
        Some(n) => {
            let n = n.saturating_sub(1);
            LEFT.set(Some(n));
            if n == 0 { Err(io::Error::other("the power is off")) } else { Ok(()) }
        }
    }
}

pub(crate) fn begin(path: &Path) {
    if LEFT.get().is_some() {
        OPEN.with_borrow_mut(|open| open.push(path.to_owned()));
    }
}

pub(crate) fn is_safe(path: &Path) {
    OPEN.with_borrow_mut(|open| open.retain(|p| p != path));
}

pub(crate) fn has_moved(from: &Path, to: &Path) {
    OPEN.with_borrow_mut(|open| {
        open.retain(|p| p != to);
        open.iter_mut().filter(|p| *p == from).for_each(|p| *p = to.to_owned());
    });
}
