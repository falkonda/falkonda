//! Where there is room, tracks go around others and not below them.

use ecad_autoroute::route_as_wished;
use ecad_autoroute::wishes::Wishes;
use ecad_board::Board;
use ecad_compute::{Compute, Watch};
use ecad_rules::Rules;
use ecad_shape::Places;

/// A track from top to bottom, and one that has to get past it: two vias, or 8 mm more around the end of one of them.
fn vias(via_price: Option<f64>, room: f64) -> usize {
    let pads = [(10.0, 2.0, "A"), (10.0, 18.0, "A"), (2.0, 10.0, "B"), (18.0, 10.0, "B")];
    let pad = |(i, (x, y, net)): (usize, (f64, f64, &str))| {
        format!(r#"(footprint "P" (layer "F.Cu") (uuid "f{i}") (at {x} {y}) (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net "{net}") (uuid "p{i}")))"#)
    };
    let pads: String = pads.into_iter().enumerate().map(pad).collect();
    let (first, last) = (2.0 - room, 18.0 + room);
    let b = Board::parse(format!(
        r#"(kicad_pcb (version 20260710) (generator "x")
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start {first} {first}) (end {last} {last}) (stroke (width 0.1) (type solid)) (layer "Edge.Cuts")){pads})"#
    )).unwrap();
    let rules = Rules::load(&b, &Places::new(&b));
    let wishes = Wishes { via_price, ..Wishes::default() };
    let found = route_as_wished(&b, &rules, &wishes, &Compute::new(Default::default()), &Watch::default());
    assert_eq!((found.wanted, found.open.len()), (2, 0));
    found.copper.vias.len()
}

#[test]
fn vias_that_are_not_needed_go() {
    assert_eq!(vias(None, 4.0), 0);
}

#[test]
fn vias_stay_where_there_is_no_way_around() {
    assert_eq!(vias(None, 0.6), 2);
}

#[test]
fn who_says_what_a_via_costs_gets_that() {
    assert_eq!(vias(Some(3.0), 4.0), 2);
}
