//! Needles on a small board: a plug whose pins stick out at the back, two resistors on the front, and a fast pair.

use ecad_board::{Board, Layer, NetId};
use ecad_connect::Network;
use ecad_geom::pt;
use ecad_probes::{Machine, On, Plan, Sides, Why, Wish, add, list, plan};
use ecad_shape::item::Outlines;

fn board() -> Board {
    Board::parse(include_str!("small/small.kicad_pcb").to_owned()).unwrap()
}

fn net(b: &Board, name: &str) -> NetId {
    NetId(b.nets.iter().position(|n| n == name).unwrap() as u32)
}

fn why(b: &Board, p: &Plan, name: &str) -> Option<Why> {
    let net = net(b, name);
    p.missed.iter().find(|m| m.0 == net).map(|m| m.1.clone())
}

#[test]
fn needles_touch_pins_from_the_back() {
    let b = board();
    let p = plan(&b, &Wish { add: None, ..Wish::new(Machine::Bed) });
    assert_eq!((p.nets, p.reached()), (5, 2));
    let input = p.probes.iter().find(|p| p.net == net(&b, "/IN")).unwrap();
    assert_eq!((input.at, input.side, &input.on), (pt(108_000_000, 110_000_000), Layer::B_CU, &On::Pin("J1.1".to_owned())));
    // A pad on the front can't be touched from the back, and one of 0.6 mm is too small.
    assert_eq!(why(&b, &p, "/MID"), Some(Why::Inside));
    assert_eq!(why(&b, &p, "/USB_D+"), Some(Why::Small(600)));
    // The ground has one pin, but carries the current of all.
    assert_eq!(p.few, [(net(&b, "GND"), 1, 4)]);
    assert_eq!(p.holes, 0);
}

#[test]
fn new_spots_reach_what_is_on_the_front() {
    let mut b = board();
    let wish = Wish::new(Machine::Bed);
    let p = plan(&b, &wish);
    // The fast pair stays as it is.
    assert_eq!(p.missed.iter().map(|m| &m.1).collect::<Vec<_>>(), [&Why::Fast, &Why::Fast]);
    assert_eq!(why(&b, &p, "/MID"), None);
    let mid = p.probes.iter().find(|p| p.net == net(&b, "/MID")).unwrap();
    let On::New(new) = &mid.on else { panic!("{mid:?}") };
    assert!(new.via.is_some());
    assert!(p.few.is_empty());

    let (parts, count) = (b.footprints.len(), p.new_spots());
    let table = list(&b, &p, pt(100_000_000, 130_000_000));
    assert_eq!(add(&mut b, &p).unwrap(), count);
    assert_eq!(b.footprints.len(), parts + count);
    assert!(Network::new(&Outlines::without_rules(&b, 5_000)).gaps().is_empty());
    // They are there now, under the names in the list.
    let again = plan(&b, &wish);
    assert_eq!((again.new_spots(), again.reached()), (0, p.reached()));
    let spot = again.probes.iter().find(|p| p.net == net(&b, "/MID")).unwrap();
    let On::Spot(name) = &spot.on else { panic!("{spot:?}") };
    let line = table.lines().find(|l| l.starts_with("/MID,")).unwrap();
    assert!(line.contains(&format!(",back,{name},1,")), "{line}");
    assert!(table.contains("/IN,8,20,back,J1.1,1.7,"), "{table}");
}

#[test]
fn needles_that_fly_need_less_room() {
    let b = board();
    let p = plan(&b, &Wish::new(Machine::Flying));
    // The pins of the plug are wide enough now, those of the fast pair too.
    assert_eq!((p.reached(), p.probes.len(), p.new_spots()), (5, 5, 1), "{:?}", p.probes);
    assert!(p.probes.iter().all(|p| p.needle.is_none()));
}

#[test]
fn what_somebody_leaves_out_and_the_side_count() {
    let b = board();
    let mut wish = Wish { sides: Sides::Front, ..Wish::new(Machine::Bed) };
    wish.without.insert("MID".to_owned());
    let p = plan(&b, &wish);
    assert_eq!(why(&b, &p, "/MID"), Some(Why::Left));
    assert!(p.probes.iter().all(|p| p.side == Layer::F_CU));
}
