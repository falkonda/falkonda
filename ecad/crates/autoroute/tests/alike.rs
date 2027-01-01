//! Circuits that stand alike get the same tracks.

use ecad_autoroute::alike::{Alike, of_routed, told};
use ecad_autoroute::wishes::Wishes;
use ecad_autoroute::{NewTrack, NewVia, Outcome, route_as_wished};
use ecad_board::Board;
use ecad_compute::{Compute, Watch};
use ecad_rules::Rules;
use ecad_shape::Places;
use std::collections::HashSet;

/// Where a channel stands, how much it is turned, and whether it is on the back, mirrored from left to right.
#[derive(Clone, Copy)]
struct Stand {
    at: (f64, f64),
    turn: f64,
    is_back: bool,
}

const fn stand(x: f64, y: f64, turn: f64, is_back: bool) -> Stand {
    Stand { at: (x, y), turn, is_back }
}

impl Stand {
    /// Angles count against the clock, and y goes down.
    fn place(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let (sin, cos) = self.turn.to_radians().sin_cos();
        let x = if self.is_back { -x } else { x };
        (self.at.0 + x * cos + y * sin, self.at.1 - x * sin + y * cos)
    }
}

/// Channels with a chip, two resistors and a capacitor each, on sheets of their own. The resistors are crossed, so that not
/// all can stay on one layer.
fn board(channels: &[Stand], more: &str) -> Board {
    board_with(channels, more, None)
}

/// Also with a net that only the channel `with_e` has: the pads for it are free in all others.
fn board_with(channels: &[Stand], more: &str, with_e: Option<usize>) -> Board {
    type Pads<'a> = &'a [(f64, f64, &'a str)];
    let mut text = String::new();
    for (i, c) in channels.iter().enumerate() {
        let n = i + 1;
        let own = |name: &str| format!("/CH{n}/{name}");
        let (a, b, d, input) = (own("A"), own("B"), own("D"), format!("IN{n}"));
        let free = |pad: &str| if with_e == Some(n) { own("E") } else { format!("unconnected-({pad}{n}-Pad)") };
        let (e, f) = (free("U"), free("C"));
        let layer = if c.is_back { "B" } else { "F" };
        let mut part = |k: usize, name: &str, kind: &str, at: (f64, f64), pads: Pads| {
            let ((x, y), turn) = (c.place(at), c.turn);
            let pads: String = pads.iter().enumerate().map(|(i, &(px, py, net))| {
                let px = if c.is_back { -px } else { px };
                format!(r#"(pad "{}" smd rect (at {px} {py} {turn}) (size 0.8 0.8) (layers "{layer}.Cu") (net "{net}"))"#, i + 1)
            }).collect();
            text += &format!(
                r#"(footprint "Test:{kind}" (layer "{layer}.Cu") (at {x} {y} {turn}) (path "/{n:08}-0000-0000-0000-000000000000/aaaaaaaa-0000-0000-0000-{k:012}")
                (sheetname "/CH{n}/") (property "Reference" "{name}{n}" (at 0 -2 {turn}) (layer "{layer}.SilkS"))
                (property "Value" "{kind}" (at 0 0 {turn}) (layer "{layer}.Fab")) {pads})"#
            );
        };
        let count = |all: usize| if with_e.is_some() { all + 1 } else { all };
        part(1, "U", "Chip", (0.0, 0.0), &[(-2.0, -1.0, &a[..]), (2.0, -1.0, &b), (-2.0, 1.0, &d), (2.0, 1.0, "GND"), (0.0, -1.0, &e)][..count(4)]);
        part(2, "R", "R", (-6.0, 1.0), &[(-1.0, 0.0, &input), (1.0, 0.0, &a)]);
        part(3, "Q", "R", (-6.0, -1.0), &[(-1.0, 0.0, "GND"), (1.0, 0.0, &d)]);
        part(4, "C", "C", (6.0, 0.0), &[(-1.0, 0.0, &b[..]), (1.0, 0.0, "GND"), (-1.0, -3.0, &f)][..count(2)]);
    }
    let last = channels.len() + 1;
    let inputs: String = (1..last).map(|n| format!(r#"(pad "{n}" smd rect (at {} 0) (size 1 1) (layers "F.Cu") (net "IN{n}"))"#, 3 * n)).collect();
    Board::parse(format!(
        r#"(kicad_pcb (version 20260206) (generator "x") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 60 60) (stroke (width 0.05) (type solid)) (fill no) (layer "Edge.Cuts"))
        (footprint "Test:Plug" (layer "F.Cu") (at 20 57) (property "Reference" "J1" (at 0 0) (layer "F.SilkS")) {inputs}){more}{text})"#
    )).unwrap()
}

/// Moved, turned and on the other side.
const FOUR: [Stand; 4] = [stand(15.0, 12.0, 0.0, false), stand(15.0, 28.0, 0.0, false), stand(42.0, 14.0, 90.0, false), stand(42.0, 38.0, 0.0, true)];

fn routed(b: &Board, wishes: &Wishes) -> Outcome {
    let rules = Rules::load(b, &Places::new(b));
    route_as_wished(b, &rules, wishes, &Compute::new(Default::default()), &Watch::default())
}

/// The length of the tracks of a net in thousandths of a millimetre, and its vias.
fn laid(b: &Board, net: &str) -> (i64, usize) {
    let is_it = |n: ecad_board::NetId| b.nets[n.0 as usize] == net;
    let long: f64 = b.tracks.iter().filter(|t| is_it(t.net)).map(|t| t.start.distance(t.end)).sum();
    ((long / 1e3).round() as i64, b.vias.iter().filter(|v| is_it(v.net)).count())
}

fn with(b: &Board, found: &Outcome) -> Board {
    let mut out = b.clone();
    found.copper.add_to(&mut out).unwrap();
    out
}

/// Copper that touches or comes too near, and what is open.
fn faults(b: &Board) -> usize {
    let kinds = [ecad_drc::Kind::Clearance, ecad_drc::Kind::ShortingItems, ecad_drc::Kind::TracksCrossing, ecad_drc::Kind::UnconnectedItems];
    ecad_drc::check(b.clone(), true).findings.iter().filter(|f| kinds.contains(&f.kind)).count()
}

fn is_alike(b: &Board, one: usize, other: usize) -> bool {
    ["A", "B", "D"].iter().all(|n| laid(b, &format!("/CH{one}/{n}")) == laid(b, &format!("/CH{other}/{n}")))
}

fn ways(all: &[Alike]) -> Vec<&str> {
    all.iter().flat_map(|a| &a.copies).map(|c| &c.way[..]).collect()
}

#[test]
fn channels_get_the_same_tracks_however_they_stand() {
    let b = board(&FOUR, "");
    let found = routed(&b, &Wishes::default());
    assert_eq!(found.open.len(), 0);
    let after = with(&b, &found);
    assert_eq!(faults(&after), 0);
    assert!((2..5).all(|n| is_alike(&after, 1, n)), "{:?}", (1..5).map(|n| laid(&after, &format!("/CH{n}/A"))).collect::<Vec<_>>());
    let [all] = &found.alike[..] else { panic!("{:?}", found.alike) };
    assert_eq!(all.copies.len(), 3);
    assert_eq!(ways(&found.alike).iter().filter(|w| w.contains("on the other side")).count() % 2, 1);
    // What is not the same leads to the other parts of the board.
    for c in &all.copies {
        assert!(c.share() > 0.9 && c.why.iter().all(|w| w.starts_with("GND") || w.starts_with("IN")), "{c:?}");
    }
    let told = told(&found.alike).unwrap();
    assert!(told.starts_with("Equal circuits: ") && told.ends_with(&all.name), "{told}");
}

#[test]
fn who_does_not_want_it_does_not_get_it() {
    let b = board(&FOUR, "");
    assert_eq!(routed(&b, &Wishes { no_alike: true, ..Wishes::default() }).alike, []);
    // Nor who asks for something else only.
    assert_eq!(routed(&b, &Wishes { only: vec!["/CH1/A".into()], ..Wishes::default() }).alike, []);
}

#[test]
fn others_follow_the_one_that_was_routed_by_hand() {
    // A way around that no router takes.
    let line = |a: (f64, f64), b: (f64, f64), net: &str| {
        let ((x, y), (u, v)) = (FOUR[1].place(a), FOUR[1].place(b));
        format!(r#"(segment (start {x} {y}) (end {u} {v}) (width 0.25) (layer "F.Cu") (net "{net}"))"#)
    };
    let by_hand = [((2.0, -1.0), (2.0, -4.0)), ((2.0, -4.0), (5.0, -4.0)), ((5.0, -4.0), (5.0, 0.0))].map(|(a, b)| line(a, b, "/CH2/B")).concat();
    let b = board(&FOUR[..3], &by_hand);
    let found = routed(&b, &Wishes::default());
    assert_eq!(found.open.len(), 0);
    let after = with(&b, &found);
    assert_eq!(faults(&after), 0);
    assert_eq!([1, 2, 3].map(|n| laid(&after, &format!("/CH{n}/B"))), [(10_000, 0); 3]);
    assert_eq!(found.alike[0].name, "CH2");
}

#[test]
fn a_copy_without_room_goes_another_way_and_says_why() {
    // A hole between the chip of the second one and its capacitor.
    let (x, y) = FOUR[1].place((3.5, -0.5));
    let hole = format!(r#"(footprint "Test:Hole" (layer "F.Cu") (at {x} {y}) (property "Reference" "H1" (at 0 0) (layer "F.SilkS")) (pad "" np_thru_hole circle (at 0 0) (size 1 1) (drill 1) (layers "*.Cu" "*.Mask")))"#);
    let b = board(&FOUR[..2], &hole);
    let found = routed(&b, &Wishes::default());
    assert_eq!(found.open.len(), 0);
    let after = with(&b, &found);
    assert_eq!(faults(&after), 0);
    let copy = &found.alike[0].copies[0];
    let is_same = laid(&after, "/CH1/B") == laid(&after, "/CH2/B");
    assert!(is_same || copy.why.iter().any(|w| w.contains("/B")), "{copy:?}");
}

#[test]
fn what_only_a_copy_has_stays_as_it_was() {
    let b = board_with(&FOUR[..2], "", Some(2));
    let mut found = routed(&b, &Wishes { no_alike: true, ..Wishes::default() });
    // A way around that no router takes, as it must not be laid anew.
    let net = ecad_board::NetId(b.nets.iter().position(|n| n == "/CH2/E").unwrap() as u32);
    let of_net = found.copper.tracks.iter().find(|t| t.net == net).unwrap().clone();
    found.copper.tracks.retain(|t| t.net != net);
    found.copper.vias.retain(|v| v.net != net);
    let at = |x, y| { let (x, y) = FOUR[1].place((x, y)); ecad_geom::Pt { x: (x * 1e6) as i32, y: (y * 1e6) as i32 } };
    let way = [at(0.0, -1.0), at(0.6, -1.6), at(0.6, -3.0), at(5.0, -3.0)];
    found.copper.tracks.extend(way.windows(2).map(|w| NewTrack { a: w[0], b: w[1], layer: ecad_board::Layer::F_CU, ..of_net.clone() }));
    let mut after = with(&b, &found);
    assert_eq!(faults(&after), 0);
    let all = of_routed(&mut after, &HashSet::new(), &Compute::new(Default::default()), &Watch::default()).unwrap();
    assert_eq!((all.len(), &all[0].name[..], faults(&after)), (1, "CH1", 0));
    assert!(is_alike(&after, 1, 2));
    assert_eq!(laid(&after, "/CH2/E"), (6_649, 0));
}

#[test]
fn what_was_too_close_before_stays() {
    let part = |name: &str, x: f64, net: &str| format!(
        r#"(footprint "Test:One" (layer "F.Cu") (at {x} 5) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS")) (pad "1" smd rect (at 0 0) (size 0.8 0.8) (layers "F.Cu") (net "{net}")))"#
    );
    let b = board(&FOUR[..2], &[part("X1", 36.0, "X"), part("X2", 50.0, "X"), part("Y1", 43.0, "Y"), part("Y2", 43.0 + 12.0, "Y")].concat());
    let mut found = routed(&b, &Wishes { no_alike: true, ..Wishes::default() });
    let net = ecad_board::NetId(b.nets.iter().position(|n| n == "X").unwrap() as u32);
    let of_net = found.copper.tracks.iter().find(|t| t.net == net).unwrap().clone();
    found.copper.tracks.retain(|t| t.net != net);
    found.copper.vias.retain(|v| v.net != net);
    // Much closer to the pad between them than it may be, and nowhere near the channels.
    let at = |x: f64, y: f64| ecad_geom::Pt { x: (x * 1e6) as i32, y: (y * 1e6) as i32 };
    let side = 5.0 + 0.4 + of_net.width as f64 / 2e6 + 0.05;
    let way = [at(36.0, 5.0), at(36.0, side), at(50.0, side), at(50.0, 5.0)];
    found.copper.tracks.extend(way.windows(2).map(|w| NewTrack { a: w[0], b: w[1], layer: ecad_board::Layer::F_CU, ..of_net.clone() }));
    let mut after = with(&b, &found);
    let before = (laid(&after, "X"), faults(&after));
    assert!(before.1 > 0);
    let all = of_routed(&mut after, &HashSet::new(), &Compute::new(Default::default()), &Watch::default()).unwrap();
    assert!(is_alike(&after, 1, 2), "{all:?}");
    assert_eq!((laid(&after, "X"), faults(&after)), before);
}

#[test]
fn vias_between_areas_are_the_same_too() {
    let area = r#"(zone (net "GND") (layers "F&B.Cu") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.2)
        (fill yes (thermal_gap 0.3) (thermal_bridge_width 0.3)) (polygon (pts (xy 1 1) (xy 59 1) (xy 59 59) (xy 1 59))))"#;
    let b = board(&FOUR[..2], area);
    let mut found = routed(&b, &Wishes { no_alike: true, ..Wishes::default() });
    // One that leads to no pad, in the second channel only.
    let (x, y) = FOUR[1].place((3.5, 0.7));
    let at = ecad_geom::Pt { x: (x * 1e6) as i32, y: (y * 1e6) as i32 };
    let one = NewVia { at, in_pad: None, short: None, ..found.copper.vias[0].clone() };
    assert_eq!(b.nets[one.net.0 as usize], "GND");
    found.copper.vias.push(one);
    let mut after = with(&b, &found);
    let all = of_routed(&mut after, &HashSet::new(), &Compute::new(Default::default()), &Watch::default()).unwrap();
    let same = all[0].copies[0].same;
    assert!(same.vias > 0 && same.same_vias == same.vias, "{same:?}");
    assert!(after.vias.iter().all(|v| v.position != at));
}

#[test]
fn a_routed_board_gets_it_later() {
    let b = board(&FOUR, "");
    let mut after = with(&b, &routed(&b, &Wishes { no_alike: true, ..Wishes::default() }));
    let compute = Compute::new(Default::default());
    let all = of_routed(&mut after, &HashSet::new(), &compute, &Watch::default()).unwrap();
    assert_eq!((all.len(), faults(&after)), (1, 0));
    assert!((2..5).all(|n| is_alike(&after, 1, n)));
    // Tracks that were there before stay.
    let mut whole = with(&b, &routed(&b, &Wishes { no_alike: true, ..Wishes::default() }));
    let old = whole.tracks.iter().map(|t| t.node).chain(whole.vias.iter().map(|v| v.node)).collect();
    let before = whole.doc.write(Default::default());
    of_routed(&mut whole, &old, &compute, &Watch::default()).unwrap();
    assert_eq!(whole.doc.write(Default::default()), before);
}
