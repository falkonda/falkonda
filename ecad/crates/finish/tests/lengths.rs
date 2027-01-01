//! Lengths are matched at the end, also if not everything found its way.

use ecad_board::Board;
use ecad_compute::{Choice, Compute, Watch};
use ecad_finish::complete;
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

const RULES: &str = r#"(version 1)
(rule "long" (condition "A.NetName == 'A' || A.NetName == 'OLD'") (constraint length (min 24mm) (max 25mm)))"#;

/// `A` and `OLD` go 20 mm straight, but should be longer. One pad of `Z` is walled in by another net.
fn board(name: &str, tracks: &[&str]) -> Board {
    let pad = |net: &str, x: f64, y: f64| {
        format!(
            r#"(footprint "P" (layer "F.Cu") (uuid "f{net}{x}") (at {x} {y})
            (pad "1" smd rect (at 0 0) (size 0.2 0.2) (layers "F.Cu") (net "{net}") (uuid "p{net}{x}")))"#
        )
    };
    let track = |net: &str, [ax, ay, bx, by]: [f64; 4]| {
        format!(r#"(segment (start {ax} {ay}) (end {bx} {by}) (width 0.2) (layer "F.Cu") (net "{net}") (uuid "t{net}{ax}{ay}"))"#)
    };
    let wall = [[9.5, 24.5, 10.5, 24.5], [10.5, 24.5, 10.5, 25.5], [10.5, 25.5, 9.5, 25.5], [9.5, 25.5, 9.5, 24.5]];
    let pads = [("A", 7.0), ("OLD", 15.0)].map(|(n, y)| pad(n, 10.0, y) + &pad(n, 30.0, y)).concat();
    let laid: String = [("A", 7.0), ("OLD", 15.0)].iter().filter(|t| tracks.contains(&t.0)).map(|&(n, y)| track(n, [10.0, y, 30.0, y])).collect();
    let text = format!(
        r#"(kicad_pcb (version 20260710) (generator "x")
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 40 30) (stroke (width 0.1) (type solid)) (layer "Edge.Cuts") (uuid "e"))
        {pads}{laid}{}{}{})"#,
        pad("Z", 10.0, 25.0),
        pad("Z", 30.0, 25.0),
        wall.map(|w| track("X", w)).concat(),
    );
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("b.kicad_pcb"), text).unwrap();
    std::fs::write(dir.join("b.kicad_dru"), RULES).unwrap();
    std::fs::write(dir.join("b.kicad_pro"), "{}").unwrap();
    Board::open(&dir.join("b.kicad_pcb")).unwrap()
}

fn long(b: &Board, net: &str) -> f64 {
    b.tracks.iter().filter(|t| &*b.nets[t.net.0 as usize] == net).map(|t| t.start.distance(t.end)).sum::<f64>() / 1e6
}

/// The lengths of `A` and `OLD` at the end, if only `A` is new.
fn finished(name: &str, watch: &Watch) -> [f64; 2] {
    let (before, now) = (board(&format!("{name}_before"), &["OLD"]), board(name, &["OLD", "A"]));
    let compute = Compute::new(Choice::default());
    let (done, _) = complete(now, &before, &HashSet::new(), false, &compute, watch).unwrap();
    assert_eq!(long(&done, "Z"), 0.0, "it is walled in");
    ["A", "OLD"].map(|n| long(&done, n))
}

#[test]
fn an_open_connection_or_too_little_time_does_not_keep_others_from_their_length() {
    let [new, old] = finished("open", &Watch::default());
    assert!(new > 21.0, "{new} mm is as straight as before");
    assert_eq!(old, 20.0, "nobody asked for a change of what was there");
    let late = Watch::default();
    late.end_in(Duration::ZERO);
    let [new, old] = finished("late", &late);
    assert!(new > 21.0 && old == 20.0, "{new} {old}");
    // Who stops it does not want to wait.
    let stopped = Watch::default();
    stopped.stop();
    assert_eq!(finished("stopped", &stopped), [20.0; 2]);
}
