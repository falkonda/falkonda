//! Dots on a small board: a few tracks on the front, a fast pair among them, and nothing on the back.

use ecad_balance::{Need, Plan, Way, Wish, clear, look, plan, put};
use ecad_board::{Board, Edit, EditError, Layer, NetId};
use ecad_geom::{Nm, Pt};
use ecad_poly::Segment;

const SMALL: &str = include_str!("../../probes/tests/small/small.kicad_pcb");

fn board() -> Board {
    Board::parse(SMALL.to_owned()).unwrap()
}

/// The same as KiCad 11 writes it.
fn new_board() -> Board {
    Board::parse(SMALL.replace("(version 20241229)", "(version 20261217)")).unwrap()
}

fn change(b: &mut Board, f: impl FnOnce(&mut Edit) -> Result<(), EditError>) {
    b.edit("test", f).unwrap();
    // As it is after it was saved and opened again.
    *b = Board::parse(b.doc.write(Default::default())).unwrap();
}

/// From the middle of the nearest dot to the middle of a track of this net.
fn nearest(b: &Board, p: &Plan, layer: Layer, net: &str) -> Nm {
    let net = NetId(b.nets.iter().position(|n| n == net).unwrap() as u32);
    let dots = || p.added.iter().filter(|a| a.layer == layer).flat_map(|a| a.dots.iter().copied());
    let tracks = b.tracks.iter().filter(|t| t.net == net).map(|t| Segment { a: t.start, b: t.end });
    tracks.flat_map(|s| dots().map(move |d: Pt| s.distance_to(d))).min().unwrap()
}

#[test]
fn a_bare_layer_is_found() {
    let l = look(&board());
    let [front, back] = [Layer::F_CU, Layer::B_CU].map(|x| l.sheet(x).unwrap());
    // Counted by hand: 1500 mm² of board. The pins of the plug, 4 to 6 mm², are all there is on the back.
    assert!((0.003..0.005).contains(&back.share), "{}", back.share);
    // 110 mm of track and the pads are 37 mm². Seen as points of 0.1 mm, a track of a quarter of a millimetre may be
    // two of them wide or three.
    assert!((0.021..0.028).contains(&front.share), "{}", front.share);
    assert_eq!((front.need, back.need), (Some(Need::Little), Some(Need::Little)));
    assert_eq!(back.other, Some(Layer::F_CU));
    assert_eq!(front.says(|l| l.name().into()).unwrap(), "which is little");
}

#[test]
fn dots_come_near_the_goal_and_keep_away() {
    let b = board();
    let p = plan(&b, &Wish::default()).unwrap();
    assert_eq!((p.way, p.added.len(), p.now.is_none()), (Way::Drawn, 2, true));
    let back = p.added.iter().find(|a| a.layer == Layer::B_CU).unwrap();
    assert!(back.after > 0.25 && back.after < 0.45, "{}", back.after);
    // Half a millimetre from a track, and more from a fast pair, also on the other side of the board.
    let reach = |a: Layer| p.added.iter().find(|x| x.layer == a).unwrap().size / 2;
    assert!(nearest(&b, &p, Layer::F_CU, "/IN") >= reach(Layer::F_CU) + 125_000 + 500_000);
    for layer in [Layer::F_CU, Layer::B_CU] {
        assert!(nearest(&b, &p, layer, "/USB_D+") >= reach(layer) + 125_000 + 750_000);
    }
    // A millimetre from the edge.
    let edge = 1_000_000 + back.size / 2;
    for d in p.added.iter().flat_map(|a| &a.dots) {
        assert!((100_000_000 + edge..=150_000_000 - edge).contains(&d.x), "{d:?}");
        assert!((100_000_000 + edge..=130_000_000 - edge).contains(&d.y), "{d:?}");
    }
    // Less is wanted, so they stand farther apart.
    let few = plan(&b, &Wish { goal: Some(0.15), layers: Some(vec![Layer::B_CU]), ..Wish::default() }).unwrap();
    assert_eq!(few.added.len(), 1);
    assert!(few.added[0].gap > back.gap && few.dots() < back.dots.len());
}

#[test]
fn drawn_dots_come_once_and_go() {
    let mut b = board();
    let before = look(&b);
    let p = plan(&b, &Wish::default()).unwrap();
    change(&mut b, |e| put(e, &p));
    let after = look(&b);
    for a in &p.added {
        assert!((after.sheet(a.layer).unwrap().share - a.after).abs() < 0.01);
    }
    // Again: the same dots instead of the old ones, not more.
    let again = plan(&b, &Wish::default()).unwrap();
    assert_eq!((again.dots(), again.now.is_some()), (p.dots(), true));
    let parts = b.footprints.len();
    change(&mut b, |e| put(e, &again));
    assert_eq!(b.footprints.len(), parts);
    change(&mut b, |e| clear(e).map(|_| ()));
    assert_eq!(look(&b), before);
}

#[test]
fn new_files_get_areas_that_go_around_things() {
    let mut b = new_board();
    let p = plan(&b, &Wish::default()).unwrap();
    assert_eq!(p.way, Way::Areas);
    change(&mut b, |e| put(e, &p));
    assert!(b.zones.iter().all(|z| z.name == ecad_balance::NAME && z.net == NetId::NONE));
    let poured = ecad_fill::refill(b.clone());
    change(&mut b, |e| poured.store(e));
    let after = look(&b);
    for a in &p.added {
        let share = after.sheet(a.layer).unwrap().share;
        assert!((share - a.after).abs() < 0.08, "{} instead of {}", share, a.after);
    }
    change(&mut b, |e| clear(e).map(|_| ()));
    assert!(b.zones.is_empty());
}
