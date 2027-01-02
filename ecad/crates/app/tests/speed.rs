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

/// For each step the longest time that the window stands still, the usual time for a picture and the time until
/// the answer is there, as multiples of [`known_work`]. They were measured with `SPEED_TELL=1`, and none may take
/// twice as long.
const USUAL: &[(&str, [f64; 3])] = &[
    ("open", [0.252, ANY, 4.17]),
    ("arrive", [0.181, 0.026, 13.8]),
    ("look", [0.181, 0.029, ANY]),
    ("point", [0.181, 0.031, ANY]),
    ("small", [0.181, 0.037, 1.16]),
    ("small-put", [0.422, ANY, 2.41]),
    ("small-undo", [0.423, ANY, 2.58]),
    ("large", [0.293, 0.194, 3.04]),
    ("large-put", [0.388, ANY, 2.41]),
    ("large-undo", [0.436, ANY, 2.57]),
    ("fill", [0.181, 0.038, 5.99]),
    ("space", [0.239, ANY, 6.98]),
    ("models", [0.181, ANY, 1.16]),
    ("turn", [0.181, 0.060, ANY]),
];
/// There is none, or too few pictures to tell which one is usual.
const ANY: f64 = f64::INFINITY;

/// Times under these say more about the computer than about the app, in milliseconds. An answer is only seen with
/// the next picture.
const NOTHING: [f64; 3] = [5.0, 0.5, 32.0];
const WHAT: [&str; 3] = ["the longest picture", "the usual picture", "the answer"];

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
        for _ in 0..100_000 {
            let n = next();
            names.entry(n % 25_000).or_default().push_str(&n.to_string());
        }
        let mut places: Vec<(f64, u64)> = (0..300_000).map(|_| next()).map(|n| ((n as f64).sqrt(), n)).collect();
        places.sort_by(|a, b| a.0.total_cmp(&b.0));
        let copies: Vec<_> = (0..4).map(|_| places.clone()).collect();
        names.clone().len() as u64 + copies.iter().map(|c| c[5].1).sum::<u64>()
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
struct Best(HashMap<&'static str, [f64; 3]>);

impl Best {
    fn take(&mut self, report: &Report, unit: f64) {
        for s in &report.steps {
            let now = [s.held, s.usual, s.done.unwrap_or(0.0)];
            let best = self.0.entry(s.key).or_insert([f64::INFINITY; 3]);
            for ((best, now), nothing) in best.iter_mut().zip(now).zip(NOTHING) {
                *best = best.min(now.max(nothing) / unit);
            }
        }
    }

    /// What takes at least twice as long as usual.
    fn slow(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (key, usual) in USUAL {
            let Some(now) = self.0.get(key) else {
                out.push(format!("{key} was not measured"));
                continue;
            };
            for ((now, usual), what) in now.iter().zip(usual).zip(WHAT) {
                if *now >= 2.0 * usual {
                    out.push(format!("{key}: {what} takes {:.1} times as long as usual", now / usual));
                }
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
        let unit = (0..3).map(|_| known_work()).fold(before, f64::min);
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
        all.iter().for_each(|(key, times)| eprintln!("    (\"{key}\", {times:.3?}),"));
    }
    assert!(slow.is_empty(), "{slow:#?}");
}
