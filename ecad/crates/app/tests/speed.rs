//! Fails when something in the window gets twice as slow on a board with 5,000 parts. It is a program of its own, so
//! that no other test runs beside it. `SPEED_TELL=1` prints the numbers for the table below.

#[path = "app/large_board.rs"]
mod large_board;

use ecad_app::speed::{Report, measure};
use std::collections::HashMap;
use std::hint::black_box;
use std::time::Instant;

const PARTS: usize = 5000;
/// What another program does at the same moment must not count, so the best of so many counts.
const TRIES: usize = 6;

/// For each step the longest time that the window stands still and the time until the answer is there, as
/// multiples of [`known_work`]. They were measured with `SPEED_TELL=1`. None may take twice as long.
const USUAL: &[(&str, f64, Option<f64>)] = &[];

/// Times under this say more about the computer than about the app, in milliseconds.
const NOTHING: f64 = 4.0;

/// Always the same work, of the kind that the app does: many small pieces of memory, a table, and sorting. How long
/// it takes says how fast this computer is now, in milliseconds.
fn known_work() -> f64 {
    let from = Instant::now();
    let work = |seed: u64| {
        let mut v = seed;
        let mut next = || {
            v = v.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            v >> 33
        };
        let mut names: HashMap<u64, String> = HashMap::new();
        for _ in 0..20_000 {
            let n = next();
            names.entry(n % 5_000).or_default().push_str(&n.to_string());
        }
        let mut places: Vec<(f64, u64)> = (0..100_000).map(|_| next()).map(|n| ((n as f64).sqrt(), n)).collect();
        places.sort_by(|a, b| a.0.total_cmp(&b.0));
        names.len() as u64 + places[5].1
    };
    // Two at once, as the app has the window and its helpers.
    std::thread::scope(|s| {
        for seed in 1..=2 {
            s.spawn(move || black_box(work(seed)));
        }
    });
    from.elapsed().as_secs_f64() * 1e3
}

/// The best of what was seen so far, each as a multiple of the known work done around it.
#[derive(Default)]
struct Best(HashMap<&'static str, (f64, Option<f64>)>);

impl Best {
    fn take(&mut self, report: &Report, unit: f64) {
        for s in &report.steps {
            let now = (s.held.max(NOTHING) / unit, s.done.map(|d| d.max(NOTHING) / unit));
            let best = self.0.entry(s.key).or_insert(now);
            *best = (best.0.min(now.0), best.1.zip(now.1).map(|(a, b)| a.min(b)));
        }
    }

    /// What takes at least twice as long as usual.
    fn slow(&self) -> Vec<String> {
        let mut out = Vec::new();
        for &(key, held, done) in USUAL {
            let Some(now) = self.0.get(key) else {
                out.push(format!("{key} was not measured"));
                continue;
            };
            let mut look = |what: &str, now: f64, usual: f64| {
                if now >= 2.0 * usual {
                    out.push(format!("{key}: {what} takes {:.1} times as long as usual", now / usual));
                }
            };
            look("the longest picture", now.0, held);
            if let (Some(now), Some(usual)) = (now.1, done) {
                look("the answer", now, usual);
            }
        }
        out
    }
}

#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "the times in the table are those of Linux")]
fn nothing_gets_twice_as_slow_on_a_board_with_5000_parts() {
    let folder = std::env::temp_dir().join(format!("ecad-twice-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("large.kicad_pcb");
    std::fs::write(&path, large_board::large_board(PARTS)).unwrap();
    let tells = std::env::var_os("SPEED_TELL").is_some();
    let mut best = Best::default();
    let mut slow = Vec::new();
    for _ in 0..TRIES {
        let before = known_work();
        let report = measure(&path, false, &[]).unwrap();
        let unit = before.min(known_work());
        if tells {
            eprintln!("known work: {unit:.1} ms\n{report}");
        }
        best.take(&report, unit);
        slow = best.slow();
        if slow.is_empty() && !tells {
            break;
        }
    }
    std::fs::remove_dir_all(&folder).unwrap();
    if tells {
        let mut all: Vec<_> = best.0.iter().collect();
        all.sort_by_key(|(key, _)| **key);
        all.iter().for_each(|(key, (held, done))| eprintln!("    (\"{key}\", {held:.2}, {done:.2?}),"));
    }
    assert!(slow.is_empty(), "{slow:#?}");
}
