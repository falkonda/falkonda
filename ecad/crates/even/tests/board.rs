//! Parts that line up on a board take their tracks along.

use ecad_board::Board;
use ecad_even::{FINE, Move, Way, bumps, move_all, offsets, order, place_of};
use ecad_route::Settings;
use ecad_sexpr::NodeId;
use std::time::Duration;

fn board() -> Board {
    let pad = |name: &str, x: i32, y: i32, net: &str| {
        format!(
            r#"(footprint "P" (layer "F.Cu") (uuid "f{name}") (at {x} {y})
  (property "Reference" "{name}" (at 0 0) (layer "F.SilkS") (uuid "r{name}"))
  (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "{net}") (uuid "p{name}")))"#
        )
    };
    let track = |x1: i32, y1: i32, x2: i32, y2: i32, net: &str| {
        format!(
            r#"(segment (start {x1} {y1}) (end {x2} {y2}) (width 0.3) (layer "F.Cu") (net "{net}") (uuid "s{net}"))"#
        )
    };
    let all = [
        pad("R1", 20, 10, "A"),
        pad("R2", 23, 15, "B"),
        pad("R3", 21, 24, "C"),
        pad("J1", 5, 10, "A"),
        pad("J2", 5, 15, "B"),
        pad("J3", 5, 24, "C"),
        track(5, 10, 20, 10, "A"),
        track(5, 15, 23, 15, "B"),
        track(5, 24, 21, 24, "C"),
    ];
    let text = format!(
        r#"(kicad_pcb (version 20260710) (generator "x")
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user) (5 "F.SilkS" user))
(gr_rect (start 0 0) (end 60 40) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts") (uuid "d"))
{})"#,
        all.join("\n")
    );
    Board::parse(&text).unwrap()
}

fn go(board: &Board, way: Way) -> (Board, usize, Vec<NodeId>) {
    let parts = &board.footprints[..3];
    let things: Vec<_> = parts.iter().map(place_of).collect();
    let by = offsets(&things, way, FINE).unwrap();
    let moves: Vec<Move> = order(&things, &by).into_iter().map(|i| Move::to(parts[i].node, by[i])).collect();
    let nodes = moves.iter().map(|m| m.node).collect();
    let done = move_all(board, &moves, "Line up", Some(&Settings::default()), Duration::from_secs(20), false).unwrap();
    (done.board, done.open.len(), nodes)
}

#[test]
fn tracks_go_along_and_one_undo_takes_all_back() {
    let old = board();
    for way in [Way::Middle, Way::Down] {
        let (mut new, open, nodes) = go(&old, way);
        assert_eq!(open, 0);
        assert!(ecad_route::torn(&old, &new).is_empty(), "{way:?}");
        assert_eq!(bumps(&old, &new, &nodes), []);
        let at: Vec<_> = new.footprints[..3].iter().map(|f| f.transform.translate).collect();
        match way {
            Way::Middle => assert!(at.iter().all(|p| p.x == at[0].x), "{at:?}"),
            _ => assert_eq!(at[1].y - at[0].y, at[2].y - at[1].y),
        }
        assert_eq!(new.undo().as_deref(), Some("Line up"));
        assert_eq!(new.doc.write(Default::default()).to_string(), old.doc.write(Default::default()).to_string());
    }
}

#[test]
fn lying_on_another_part_is_told() {
    let old = board();
    let node = old.footprints[0].node;
    let by = old.footprints[1].transform.translate - old.footprints[0].transform.translate;
    let new = move_all(&old, &[Move::to(node, by)], "Line up", None, Duration::ZERO, false).unwrap().board;
    assert_eq!(bumps(&old, &new, &[node]), [("R1".to_owned(), "R2".to_owned())]);
}

#[test]
fn parts_stand_on_a_circle_and_in_rows() {
    use ecad_even::array::{Pattern, moves, usual_circle, usual_grid};
    let mut old = board();
    // One that is turned already, and whose middle is not its own point.
    let off = old.footprints[1].node;
    let pad = old.footprints[1].pads[0].node;
    old.edit("Off", |e| e.translate(&[pad], ecad_geom::pt(2_000_000, 0))).unwrap();
    old.edit("Turned", |e| e.rotate(&[off], ecad_geom::pt(0, 0), ecad_geom::Angle(90.0))).unwrap();
    let middle = |b: &Board, i: usize| {
        let f = place_of(&b.footprints[i]).face;
        [f64::from(f.min.x / 2 + f.max.x / 2) / 1e6, f64::from(f.min.y / 2 + f.max.y / 2) / 1e6]
    };
    let parts: Vec<_> = old.footprints.iter().take(4).collect();
    let circle = Pattern::Circle { center: ecad_geom::pt(30_000_000, 20_000_000), radius: 10_000_000, first: 0.0, whole: 360.0, turns: true };
    let new = move_all(&old, &moves(&parts, &circle), "Array", None, Duration::ZERO, false).unwrap().board;
    for (i, want) in [[30.0, 10.0], [40.0, 20.0], [30.0, 30.0], [20.0, 20.0]].into_iter().enumerate() {
        let is = middle(&new, i);
        assert!((is[0] - want[0]).hypot(is[1] - want[1]) < 0.01, "{i}: {is:?}");
        let angle = (new.footprints[i].transform.rotate.0 + 90.0 * i as f64).rem_euclid(360.0);
        assert!(angle < 0.01 || angle > 359.99, "{i}: {angle}");
    }
    // Over a quarter of it, the last one stands at its end.
    let quarter = Pattern::Circle { center: ecad_geom::pt(30_000_000, 20_000_000), radius: 10_000_000, first: 90.0, whole: 90.0, turns: false };
    let new = move_all(&old, &moves(&parts, &quarter), "Array", None, Duration::ZERO, false).unwrap().board;
    assert!((middle(&new, 0)[0] - 40.0).abs() < 0.01 && (middle(&new, 3)[1] - 30.0).abs() < 0.01);
    // In rows the first one stays, and tracks go along.
    let grid = Pattern::Grid { columns: 2, step: [6_000_000, 4_000_000] };
    let straight = board();
    let parts: Vec<_> = straight.footprints.iter().take(3).collect();
    let done = move_all(&straight, &moves(&parts, &grid), "Array", Some(&Settings::default()), Duration::from_secs(20), false).unwrap();
    assert_eq!((done.open.len(), middle(&done.board, 0), middle(&done.board, 1), middle(&done.board, 2)), (0, [20.0, 10.0], [26.0, 10.0], [20.0, 14.0]));
    // What is taken without a wish has room for all of them.
    for usual in [usual_circle(&parts), usual_grid(&parts)] {
        let m = moves(&parts, &usual);
        let nodes: Vec<NodeId> = m.iter().map(|m| m.node).collect();
        let new = move_all(&straight, &m, "Array", None, Duration::ZERO, false).unwrap().board;
        assert!(bumps(&straight, &new, &nodes).is_empty(), "{usual:?}");
    }
}
