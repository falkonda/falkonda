//! Long work in small bites.

use std::time::{Duration, Instant};

/// Does one bite after the other until the time is up or `bite` says that nothing is left. At least one.
pub fn bites(time: Duration, mut bite: impl FnMut() -> bool) {
    let start = Instant::now();
    while bite() && start.elapsed() < time {}
}
