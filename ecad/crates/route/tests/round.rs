//! Tracks with round corners, and a thinner width where a drawn line has no room.

use ecad_board::{Board, Layer, LayerSet, NetId};
use ecad_geom::{Pt, pt};
use ecad_route::{Changes, Curved, Curves, End, Place, Pointer, Pose, Router, Settings, Sketch, Spot, Stroke, Wish};
use ecad_rules::Rules;
use ecad_shape::Places;
use std::time::Duration;

fn at(x: f64, y: f64) -> Pt {
    pt((x * 1e6) as i32, (y * 1e6) as i32)
}

fn board(more: &str) -> Board {
    let text = format!(
        r#"(kicad_pcb (version 20260710) (generator "x")
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
(gr_rect (start 0 0) (end 60 40) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
{more})"#
    );
    Board::parse(&text).unwrap()
}

/// Three tracks from the left that turn up side by side, 0.45 mm apart.
fn bus() -> Board {
    let track = |i: i32| {
        let (x, y) = (30.0 + 0.45 * f64::from(i), 20.0 + 0.45 * f64::from(i));
        format!(
            r#"(segment (start 5 {y}) (end {x} {y}) (width 0.2) (layer "F.Cu") (net "D{i}"))
(segment (start {x} {y}) (end {x} 5) (width 0.2) (layer "F.Cu") (net "D{i}"))"#
        )
    };
    board(&(0..3).map(track).collect::<String>())
}

fn with<T>(board: &Board, curves: Option<Curves>, f: impl FnOnce(&mut Router) -> T) -> T {
    let rules = Rules::load(board, &Places::new(board));
    let places = Places::with_rules(board, &rules);
    f(&mut Router::new(rules.on(board, &places), Settings { curves, ..Settings::default() }))
}

fn change(board: &mut Board, changes: &Changes) {
    board.edit("Route", |e| changes.apply(e)).unwrap();
}

fn round(board: &mut Board, radius: i32) -> Curved {
    let (done, changes) = with(board, None, |r| (r.round_off(None, Curves { radius: Some(radius) }), r.changes()));
    change(board, &changes);
    done
}

/// The radii of all arcs of a net in micrometres.
fn radii(board: &Board, net: &str) -> Vec<i64> {
    let own = board.tracks.iter().filter(|t| board.nets[t.net.0 as usize] == net);
    own.filter_map(|t| t.arc()?.circle()).map(|c| (c.radius / 1e3).round() as i64).collect()
}

fn faults(board: &Board) -> Vec<String> {
    use ecad_drc::Kind::*;
    let bad = [Clearance, ShortingItems, TracksCrossing, UnconnectedItems, CopperEdgeClearance];
    let found = ecad_drc::check(board.clone(), true).findings;
    found.iter().filter(|f| bad.contains(&f.kind)).map(|f| f.message.clone()).collect()
}

fn on(router: &Router, p: Pt) -> Spot {
    let shown = LayerSet::ALL_COPPER;
    router.spot(&Pointer { at: p, reach: 100_000, grid: None, snaps: true, layer: Layer::F_CU, shown })
}

#[test]
fn a_bus_bends_around_one_middle_and_back() {
    let mut board = bus();
    assert_eq!(round(&mut board, 2_000_000), Curved { done: 3, left: 0 });
    assert_eq!([0, 1, 2].map(|i| radii(&board, &format!("D{i}"))), [[2000], [2450], [2900]]);
    assert!(faults(&board).is_empty(), "{:?}", faults(&board));
    let (done, changes) = with(&board, None, |r| (r.square_off(None), r.changes()));
    change(&mut board, &changes);
    // A quarter of a circle becomes two corners of 45 degrees.
    assert_eq!((done.done, board.tracks.len()), (3, 9));
    assert!((0..3).all(|i| radii(&board, &format!("D{i}")).is_empty()));
}

#[test]
fn what_was_round_stays_round_when_it_is_pushed() {
    for is_round in [true, false] {
        let mut board = bus();
        if is_round {
            round(&mut board, 2_000_000);
        }
        // The innermost track goes 2 mm nearer to the others.
        let changes = with(&board, None, |r| {
            let from = on(r, at(15.0, 20.0));
            assert!(r.start_drag(from, false));
            for y in 1..=8 {
                r.go_to(at(15.0, 20.0 + 0.25 * f64::from(y)).into());
            }
            r.finish(false).unwrap()
        });
        change(&mut board, &changes);
        assert!(faults(&board).is_empty(), "{is_round}: {:?}", faults(&board));
        for i in 0..3 {
            let arcs = radii(&board, &format!("D{i}"));
            assert_eq!(!arcs.is_empty(), is_round, "D{i}: {arcs:?}");
        }
    }
}

#[test]
fn round_tracks_go_back_when_what_pushed_them_goes() {
    let mut board = bus();
    round(&mut board, 2_000_000);
    with(&board, None, |r| {
        assert!(r.start_drag(on(r, at(15.0, 20.0)), false));
        r.go_to(at(15.0, 22.0).into());
        assert!(!r.changes().is_empty());
        r.go_to(at(15.0, 20.0).into());
        let nets: Vec<NetId> = [1, 2].map(|i| board.nets.iter().position(|n| *n == format!("D{i}")).unwrap())
            .map(|n| NetId(n as u32)).into();
        let hidden: Vec<Place> = r.changes().hidden().collect();
        let is_pushed = |p: &Place| matches!(p, Place::Track(i) if nets.contains(&board.tracks[*i as usize].net));
        assert!(!hidden.iter().any(is_pushed), "{hidden:?}");
    });
}

/// A part whose track has an arc on the way.
#[test]
fn a_part_takes_a_round_track_along() {
    let part = |name: &str, x: i32, y: i32| {
        format!(
            r#"(footprint "P" (layer "F.Cu") (at {x} {y}) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
(pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "A")))"#
        )
    };
    let tracks = r#"(segment (start 10 30) (end 30 30) (width 0.3) (layer "F.Cu") (net "A"))
(segment (start 30 30) (end 30 10) (width 0.3) (layer "F.Cu") (net "A"))"#;
    let mut board = board(&(part("J1", 10, 30) + &part("R1", 30, 10) + tracks));
    round(&mut board, 3_000_000);
    let by = at(4.0, 2.0);
    let changes = with(&board, None, |r| {
        r.start_carry(&[1], &[]);
        r.carry_to(&Pose { about: at(30.0, 10.0), by, ..Pose::default() }, Duration::from_secs(20));
        assert!(r.is_ok());
        r.changes()
    });
    let node = board.footprints[1].node;
    board
        .edit("Move", |e| {
            changes.apply(e)?;
            e.translate(&[node], by)
        })
        .unwrap();
    assert!(faults(&board).is_empty(), "{:?}", faults(&board));
    assert!(!radii(&board, "A").is_empty());
}

/// Between two walls is room for five tracks of 0.2 mm, but not of 0.5 mm.
#[test]
fn a_thinner_width_is_found_where_there_is_no_room() {
    let pads: String = (0..5)
        .map(|i| format!(r#"(pad "{i}" smd rect (at 0 {i}) (size 1 0.5) (layers "F.Cu") (net "D{i}"))"#))
        .collect();
    let part = |name: &str, x: i32| {
        format!(
            r#"(footprint "S" (layer "F.Cu") (at {x} 18) (property "Reference" "{name}" (at 0 -2) (layer "F.SilkS")) {pads})"#
        )
    };
    let wall = |a: f64, b: f64| {
        format!(r#"(segment (start 30 {a}) (end 30 {b}) (width 0.5) (layer "F.Cu") (net "W") (locked yes))"#)
    };
    let board = board(&[part("U1", 10), part("U2", 50), wall(1.0, 18.2), wall(21.4, 39.0)].concat());
    let rules = Rules::load(&board, &Places::new(&board));
    let places = Places::with_rules(&board, &rules);
    let new = || Router::new(rules.on(&board, &places), Settings::default());
    let end = |part: u32, x: f64| End { at: at(x, 20.0), part: Some(part), things: Vec::new() };
    let mut router = new();
    let meant = router.meaning(&end(0, 10.0), &end(1, 50.0), &|_| false).unwrap();
    let points = vec![at(10.0, 20.0), at(30.0, 20.0), at(50.0, 20.0)];
    let strokes = vec![Stroke { layer: Layer::F_CU, points }];
    let sketch = Sketch { strokes, near: 1_000_000, may_change_layer: false };
    let patience = Duration::from_secs(20);
    let wish = |_: NetId, _: Layer| Wish { width: Some(500_000), ..Wish::default() };
    let out = router.follow_sketch(&meant.ties, &sketch, &wish, patience);
    assert!(!out.left.is_empty());
    let thinner = out.thinner(&new, &meant.ties, &sketch, &wish, patience).unwrap();
    assert!(thinner.laid == 5 && (200_000..500_000).contains(&thinner.width), "{thinner:?}");
    // With room for all there is nothing to offer.
    let thin = |_: NetId, _: Layer| Wish { width: Some(thinner.width), ..Wish::default() };
    let all = new().follow_sketch(&meant.ties, &sketch, &thin, patience);
    assert_eq!((all.laid.len(), all.thinner(&new, &meant.ties, &sketch, &thin, patience)), (5, None));
}

/// The second track lies in the way of the first one, which pushes it aside, so what it started from is not there any more.
#[test]
fn a_line_from_tracks_that_push_each_other_goes_on() {
    let tracks: String = (0..4)
        .map(|i| {
            let y = 20.0 + f64::from(i) * 0.4;
            format!(r#"(segment (start 5 {y}) (end 20 {y}) (width 0.2) (layer "F.Cu") (net "D{i}"))"#)
        })
        .collect();
    let board = board(&tracks);
    let rules = Rules::load(&board, &Places::new(&board));
    let places = Places::with_rules(&board, &rules);
    for (x, to) in [(20.0, 30.0), (12.0, 30.0), (20.0, 10.0), (12.0, 10.0), (8.0, 21.0)] {
        for near in [300_000, 3_000_000] {
            let mut router = Router::new(rules.on(&board, &places), Settings::default());
            let things = (0..4).map(|i| Place::Track(i)).collect();
            let from = End { at: at(x, 20.6), part: None, things };
            let meant = router.meaning(&from, &End { at: at(x, to), part: None, things: Vec::new() }, &|_| false).unwrap();
            let strokes = vec![Stroke { layer: Layer::F_CU, points: vec![at(x, 20.6), at(x, to)] }];
            let sketch = Sketch { strokes, near, may_change_layer: true };
            let out = router.follow_sketch(&meant.ties, &sketch, &|_, _| Wish::default(), Duration::from_secs(5));
            println!("{x} {to} {near} {} laid, {} left", out.laid.len(), out.left.len());
            assert_eq!(out.laid.len() + out.left.len(), meant.ties.len());
        }
    }
}
