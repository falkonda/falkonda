//! Lengths of nets that were just routed.

use ecad_board::{Board, NetId};
use ecad_tune::{tune_new, tune_new_while};
use std::path::Path;

const RULES: &str = r#"(version 1)
(rule "even" (condition "A.inDiffPair('*')") (constraint skew (max 0.1mm)))"#;

/// Two pairs 4 mm apart with room around them. The positive line of each one goes around a corner more.
fn board(name: &str) -> Board {
    let pair = |net: &str, y: f64| {
        let pad = |line: &str, x: f64, y: f64| {
            format!(
                r#"(footprint "P" (layer "F.Cu") (uuid "{net}{line}{x}") (at {x} {y})
                (pad "1" smd rect (at 0 0) (size 0.2 0.2) (layers "F.Cu") (net "{net}_{line}") (uuid "p{net}{line}{x}")))"#
            )
        };
        let track = |line: &str, a: (f64, f64), b: (f64, f64)| {
            format!(r#"(segment (start {} {}) (end {} {}) (width 0.2) (layer "F.Cu") (net "{net}_{line}") (uuid "t{net}{line}{}{}"))"#, a.0, a.1, b.0, b.1, a.0, a.1)
        };
        [
            pad("P", 5.0, y),
            pad("N", 5.0, y + 0.4),
            pad("P", 35.0, y - 1.0),
            pad("N", 35.0, y + 0.4),
            track("P", (5.0, y), (35.0, y)),
            track("P", (35.0, y), (35.0, y - 1.0)),
            track("N", (5.0, y + 0.4), (35.0, y + 0.4)),
        ]
        .concat()
    };
    let text = format!(
        r#"(kicad_pcb (version 20260710) (generator "x")
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 40 30) (stroke (width 0.1) (type solid)) (layer "Edge.Cuts") (uuid "e"))
        {}{})"#,
        pair("OLD", 10.0),
        pair("NEW", 20.0)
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

#[test]
fn only_new_ones_get_shapes_and_one_step_takes_all_back() {
    let mut b = board("only_new");
    let new = |n: &str| NetId(b.nets.iter().position(|m| &**m == n).unwrap() as u32);
    let new = [new("NEW_P"), new("NEW_N")];
    let first = b.tracks.iter().find(|t| t.net == new[0]).unwrap().node;
    // What laid them is the step before.
    let before = b.tracks.len();
    b.edit("Route", |e| e.set_width(first, 150_000)).unwrap();
    let (right, all) = tune_new(&mut b, new.into_iter().collect()).unwrap();
    assert_eq!((right, all), (2, 2));
    assert!((long(&b, "NEW_P") - long(&b, "NEW_N")).abs() < 0.11);
    assert_eq!(long(&b, "OLD_N"), 30.0);
    b.undo().unwrap();
    assert_eq!((b.tracks.len(), long(&b, "NEW_N")), (before, 30.0));
    assert!(b.undo().is_none());
}

/// A board with one net that has to be longer than it is, and others around it.
fn single(name: &str, x: [f64; 2], least: f64, others: &[[f64; 4]]) -> Board {
    let pad = |x: f64| {
        format!(
            r#"(footprint "P" (layer "F.Cu") (uuid "f{x}") (at {x} 10)
            (pad "1" smd rect (at 0 0) (size 0.16 0.16) (layers "F.Cu") (net "A") (uuid "p{x}")))"#
        )
    };
    let track = |net: &str, [ax, ay, bx, by]: [f64; 4]| format!(r#"(segment (start {ax} {ay}) (end {bx} {by}) (width 0.15) (layer "F.Cu") (net "{net}") (uuid "t{net}{ax}{ay}"))"#);
    let text = format!(
        r#"(kicad_pcb (version 20260710) (generator "x")
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 40 30) (stroke (width 0.1) (type solid)) (layer "Edge.Cuts") (uuid "e"))
        {}{}{}{})"#,
        pad(x[0]),
        pad(x[1]),
        track("A", [x[0], 10.0, x[1], 10.0]),
        others.iter().map(|o| track("X", *o)).collect::<String>()
    );
    let rules = format!(r#"(version 1) (rule "long" (condition "A.NetName == 'A'") (constraint length (min {least}mm) (max {}mm)))"#, least + 1.0);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("b.kicad_pcb"), text).unwrap();
    std::fs::write(dir.join("b.kicad_dru"), rules).unwrap();
    std::fs::write(dir.join("b.kicad_pro"), "{}").unwrap();
    Board::open(&dir.join("b.kicad_pcb")).unwrap()
}

fn tuned(b: &mut Board) -> (usize, usize) {
    let net = NetId(b.nets.iter().position(|m| &**m == "A").unwrap() as u32);
    tune_new(b, [net].into()).unwrap()
}

#[test]
fn a_track_without_room_beside_it_gets_another_way() {
    // Others run along both sides, so that no shape fits.
    let mut b = single("no_room", [5.0, 35.0], 40.0, &[[6.0, 9.6, 34.0, 9.6], [6.0, 10.4, 34.0, 10.4]]);
    let others = |b: &Board| b.tracks.iter().filter(|t| &*b.nets[t.net.0 as usize] == "X").map(|t| (t.start, t.end)).collect::<Vec<_>>();
    let before = others(&b);
    assert_eq!(tuned(&mut b), (1, 1));
    assert_eq!(others(&b), before);
    // The room is for the shapes, the track itself is no wider than others.
    assert!(b.tracks.iter().all(|t| t.width <= 200_000));
}

#[test]
fn a_tiny_miss_needs_no_shape() {
    let mut b = single("tiny", [5.0, 7.4], 2.47, &[[4.0, 9.51, 9.0, 9.51], [4.0, 10.49, 9.0, 10.49]]);
    assert_eq!(tuned(&mut b), (1, 1));
    assert!((2.47..3.47).contains(&long(&b, "A")));
    assert_eq!(ecad_route::SavedShape::all(&b).len(), 0);
}

#[test]
fn once_stopped_no_track_gets_another_way() {
    let stopped = ecad_compute::Watch::default();
    stopped.stop();
    let tracks = |b: &Board| b.tracks.iter().map(|t| (t.start, t.end)).collect::<Vec<_>>();
    // The others reach past both ends, so that no shape fits there either.
    let tight = || single("stopped", [5.0, 35.0], 40.0, &[[4.0, 9.6, 36.0, 9.6], [4.0, 10.4, 36.0, 10.4]]);
    let mut b = tight();
    let (net, before) = (NetId(b.nets.iter().position(|m| &**m == "A").unwrap() as u32), tracks(&b));
    assert_eq!(tune_new_while(&mut b, [net].into(), &stopped).unwrap(), (0, 1));
    assert_eq!(tracks(&b), before);
    assert_eq!(tuned(&mut tight()), (1, 1));
    // Shapes where there is room are quick, and still come.
    let mut b = single("stopped_with_room", [5.0, 35.0], 40.0, &[]);
    assert_eq!(tune_new_while(&mut b, [net].into(), &stopped).unwrap(), (1, 1));
}
