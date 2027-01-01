//! A board with four times the parts may take four times as long, and not sixteen times.

#[path = "../../app/examples/hands/huge.rs"]
mod huge;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const COMMANDS: [&str; 16] =
    ["drc", "advice", "names", "judge", "live", "shocks", "probes", "balance", "ages", "cracks", "first", "simulate", "heights", "fill", "roles", "misuse"];
/// Four times the parts, and some more for what grows a little faster. Looking at all parts for each part would be 16.
const MOST: f64 = 8.0;

fn takes(command: &str, folder: &Path, parts: usize) -> Duration {
    let file = folder.join(format!("{command}-{parts}.kicad_pcb"));
    huge::write(parts, &file).unwrap();
    let begin = Instant::now();
    let mut c = Command::new(env!("CARGO_BIN_EXE_ecad"));
    c.arg(command).arg(&file).envs(["HOME", "XDG_STATE_HOME", "XDG_DATA_HOME"].map(|k| (k, folder)));
    let end = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap();
    assert!(end.code().is_some_and(|c| c < 2), "{command} on {parts} parts: {end}");
    begin.elapsed()
}

#[test]
fn large_boards_take_no_more_than_their_share() {
    let folder = std::env::temp_dir().join(format!("ecad-large-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut slow = Vec::new();
    for c in COMMANDS {
        // Something else may run beside it, so the best of three counts.
        let times = |_| {
            let (few, many) = (takes(c, &folder, 1000), takes(c, &folder, 4000));
            (many.as_secs_f64() / few.as_secs_f64(), few, many)
        };
        let mut best = times(0);
        for i in 1..3 {
            if best.0 < MOST {
                break;
            }
            let next = times(i);
            best = if next.0 < best.0 { next } else { best };
        }
        println!("{c}: {:.2?} and {:.2?}, {:.1} times", best.1, best.2, best.0);
        if best.0 >= MOST {
            slow.push(format!("{c}: {:.2?} with 1,000 parts, {:.2?} with 4,000", best.1, best.2));
        }
    }
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(slow.is_empty(), "{slow:#?}");
}
