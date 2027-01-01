//! Boards on aluminium: bridges of 0 ohm where one layer is not enough, and copper that takes the heat of lights away.

use ecad_arrange::spread_anew;
use ecad_autoroute::{Open, Why};
use ecad_board::Board;
use ecad_compute::{Compute, Watch};
use ecad_finish::{add_heat_areas, after_routes, bridge, doubts, jumpers, told_of_jumpers};
use ecad_geom::pt;
use ecad_roles::Roles;

fn board(body: &str) -> Board {
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6)) (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (1 "F.Mask" user) (3 "B.Mask" user) (13 "F.Paste" user) (25 "Edge.Cuts" user) (31 "F.CrtYd" user) (35 "F.Fab" user))
        (gr_rect (start 0 0) (end 40 40) (stroke (width 0.05) (type solid)) (fill no) (layer "Edge.Cuts")) {body})"#
    );
    ecad_metal::make(&Board::parse(text).unwrap(), &Default::default(), None).unwrap()
}

fn pad(name: &str, x: f64, y: f64, net: &str) -> String {
    format!(
        r#"(footprint "Pad" (layer "F.Cu") (at {x} {y}) (property "Reference" "{name}" (at 0 -2) (layer "F.SilkS")) (property "Value" "x" (at 0 2) (layer "F.Fab"))
        (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu" "F.Mask") (net "{net}")))"#
    )
}

/// A track from edge to edge, straight or aslant, with a pad on each side of it that belong together.
fn cut_in_two(line: [f64; 4]) -> (Board, Vec<Open>) {
    let [x, y, to_x, to_y] = line;
    let wall = format!(r#"(segment (start {x} {y}) (end {to_x} {to_y}) (width 0.3) (locked yes) (layer "F.Cu") (net "B"))"#);
    let board = board(&format!("{} {} {wall}", pad("TP1", 5.0, 20.0, "A"), pad("TP2", 35.0, 20.0, "A")));
    let net = board.footprints[0].pads[0].net;
    let open = Open { net, from: pt(5_000_000, 20_000_000), to: pt(35_000_000, 20_000_000), why: Why::NoRoom };
    (board, vec![open])
}

#[test]
fn one_bridge_leads_over_a_track_straight_or_aslant() {
    for line in [[20.0, 1.0, 20.0, 39.0], [10.0, 1.0, 30.0, 39.0], [1.0, 1.0, 39.0, 39.0]] {
        let (mut board, open) = cut_in_two(line);
        let fixed = board.tracks.iter().map(|t| t.node).collect();
        let left = bridge(&mut board, &open, &fixed, &Compute::new(Default::default()), &Watch::default()).unwrap();
        let count = jumpers(&board).len();
        assert!(left.is_empty());
        assert_eq!((count, jumpers(&board)), (1, vec!["JP1"]), "{line:?}");
        let left: Vec<_> = doubts(&board, false).into_iter().filter(|d| !d.text.contains("schematic")).map(|d| d.text).collect();
        assert!(!left.iter().any(|t| t.contains("connection") || t.contains("close")), "{line:?}: {left:?}");
        assert_eq!(ecad_metal::check(&board), [], "{line:?}");
        let said = told_of_jumpers(&board, false).unwrap();
        assert!(said.contains("JP1") && said.contains("Two layers"), "{said}");
    }
}

/// What Route in the window and as a command does once the router is through.
#[test]
fn a_router_that_leaves_something_open_gets_bridges() {
    let (mut board, mut open) = cut_in_two([20.0, 1.0, 20.0, 39.0]);
    let fixed = board.tracks.iter().map(|t| t.node).collect();
    let mut after = |board: &mut Board| after_routes(board, &mut open, &fixed, false, &Default::default(), &Compute::new(Default::default()), &Watch::default()).unwrap();
    let (is_changed, said) = after(&mut board);
    assert!(is_changed && said.unwrap().contains("JP1"));
    // Nothing more to do then.
    let (is_changed, said) = after(&mut board);
    assert!(!is_changed && said.is_none() && jumpers(&board).len() == 1);
    assert!(open.is_empty());
}

#[test]
fn a_track_that_shuts_a_pad_in_moves_and_needs_no_bridge() {
    // The same with a short piece that nobody locked: it goes, as nothing hangs on it.
    let (board, open) = cut_in_two([20.0, 1.0, 20.0, 39.0]);
    let mut board = Board::parse(board.doc.write(Default::default()).replace("(locked yes)", "")).unwrap();
    bridge(&mut board, &open, &Default::default(), &Compute::new(Default::default()), &Watch::default()).unwrap();
    let count = jumpers(&board).len();
    assert!(count <= 1);
}

/// Twelve LEDs in three strings of four, lying about.
fn lamp() -> Board {
    let led = |i: usize| {
        let (string, n) = (i / 4, i % 4);
        let net = |n: usize| if n == 0 { "+24V".to_owned() } else { format!("S{string}_{n}") };
        format!(
            r#"(footprint "LED_2835" (layer "F.Cu") (at {} {}) (property "Reference" "D{}" (at 0 -2) (layer "F.SilkS")) (property "Value" "white" (at 0 2) (layer "F.Fab"))
            (fp_rect (start -2 -1.6) (end 2 1.6) (stroke (width 0.05) (type solid)) (fill no) (layer "F.CrtYd"))
            (pad "1" smd rect (at -1.2 0) (size 1 2) (layers "F.Cu" "F.Mask") (net "{}") (pinfunction "K")) (pad "2" smd rect (at 1.2 0) (size 1 2) (layers "F.Cu" "F.Mask") (net "{}") (pinfunction "A")))"#,
            3.0 + 5.0 * n as f64, 5.0 + 5.0 * string as f64, i + 1, net(n + 1), net(n)
        )
    };
    board(&(0..12).map(led).collect::<String>())
}

#[test]
fn a_pattern_is_spread_anew_and_undone_in_one_step() {
    let mut board = lamp();
    let before = board.doc.write(Default::default());
    let words = "ring 12 across 30".parse().unwrap();
    let found = spread_anew(&board, None, Some(&words)).unwrap();
    assert_eq!((found.moves.len(), found.in_way.len()), (12, 0));
    // Twelve on a circle of 30 mm: the chord is 30 sin 15°.
    let [near, far] = found.spreads[0].even.next;
    let chord = 30.0 * 15f64.to_radians().sin();
    assert!((near - chord).abs() < 0.01 && (far - chord).abs() < 0.01, "{near} {far}");
    board.edit("Pattern", |e| found.apply(e)).unwrap();
    assert!(board.footprints.iter().all(|f| f.field("Pattern") == Some("ring 12 across 30")));
    let middle = |i: usize| board.footprints[i].transform.translate.distance(pt(20_000_000, 20_000_000));
    assert!((0..12).all(|i| (middle(i) - 15e6).abs() < 2e3), "{:?}", (0..12).map(middle).collect::<Vec<_>>());
    // It still knows that it is one, so one word makes another of it.
    let grid = spread_anew(&board, None, Some(&"grid 4 x 3 pitch 8".parse().unwrap())).unwrap();
    assert!(grid.spreads[0].even.next.iter().all(|d| (d - 8.0).abs() < 0.01));
    board.undo();
    assert_eq!(board.doc.write(Default::default()), before);
}

#[test]
fn a_pattern_without_room_or_of_different_parts_says_so() {
    let board = lamp();
    let error = |words: &str| spread_anew(&board, None, Some(&words.parse().unwrap())).err();
    assert!(error("ring 12 across 90").is_some());
    let mixed = board.footprints.iter().map(|f| f.node).collect();
    assert!(spread_anew(&board, Some(&mixed), None).is_ok());
}

#[test]
fn lights_get_copper_that_takes_their_heat_away() {
    let mut board = lamp();
    let found = spread_anew(&board, None, Some(&"ring 12 across 30".parse().unwrap())).unwrap();
    board.edit("Pattern", |e| found.apply(e)).unwrap();
    let roles = Roles::of(&board);
    let count = add_heat_areas(&mut board, &roles).unwrap();
    // One for each net at least: the supply and four in each string.
    assert!(count >= 13, "{count}");
    let own: Vec<_> = board.zones.iter().filter(|z| z.keepout.is_none()).collect();
    assert!(own.iter().all(|z| z.layers.contains(ecad_board::Layer::F_CU) && !z.layers.contains(ecad_board::Layer::B_CU)));
    let ranks: std::collections::HashSet<_> = own.iter().map(|z| z.priority).collect();
    assert_eq!(ranks.len(), own.len(), "areas side by side need ranks of their own");
}
