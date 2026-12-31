//! What a routing says about parts that no track can help.

use ecad_autoroute::reasons::{joined, of};
use ecad_autoroute::{Open, Why};
use ecad_board::{Board, NetId};
use ecad_geom::pt;
use ecad_rules::Rules;
use ecad_shape::Places;

/// A jumper whose two pads are joined by a line of copper, or by one that ends before the second.
fn jumper(end: f64, more: &str) -> Board {
    Board::parse(format!(
        r#"(kicad_pcb (version 20260710) (generator "x") (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 20 20) (stroke (width 0.1) (type solid)) (layer "Edge.Cuts"))
        (footprint "J" (layer "F.Cu") (uuid "f") (at 10 10) (property "Reference" "JP1" (at 0 0) (layer "F.SilkS")) {more}
            (fp_line (start -1 0) (end {end} 0) (stroke (width 0.3) (type solid)) (layer "F.Cu") (uuid "l"))
            (fp_line (start -1 0) (end 1 0) (stroke (width 0.3) (type solid)) (layer "F.SilkS") (uuid "s"))
            (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu") (net "A") (uuid "p1"))
            (pad "2" smd rect (at 1 0) (size 1 1) (layers "F.Cu") (net "B") (uuid "p2"))
            (pad "3" smd rect (at 1 3) (size 1 1) (layers "F.Cu") (net "C") (uuid "p3"))))"#
    )).unwrap()
}

#[test]
fn parts_that_join_their_pads_are_named() {
    let words = |b: &Board| joined(b, &Rules::load(b, &Places::new(b))).iter().map(|j| j.words()).collect::<Vec<_>>();
    let found = words(&jumper(1.0, ""));
    assert_eq!(found.len(), 1);
    assert!(found[0].starts_with("JP1 joins its pads 1 and 2 with copper of its own, but isn't marked as a net tie."), "{found:?}");
    // One that says that it is meant, and one that only seems to.
    assert!(words(&jumper(1.0, r#"(net_tie_pad_groups "1,2")"#)).is_empty());
    assert!(words(&jumper(0.0, "")).is_empty());
}

#[test]
fn an_area_that_forbids_tracks_is_named() {
    let area = r#"(zone (net 0) (net_name "") (layers "F.Cu") (uuid "z") (name "ANTENNA") (hatch edge 0.5) (keepout (tracks not_allowed) (vias not_allowed) (pads allowed) (copperpour allowed) (footprints allowed))
        (polygon (pts (xy 0 0) (xy 2 0) (xy 2 2) (xy 0 2))))"#;
    let mut b = jumper(1.0, "").doc.write(Default::default());
    b.truncate(b.trim_end().len() - 1);
    let b = Board::parse(format!("{b}{})", area.replace("(xy 0 0) (xy 2 0) (xy 2 2) (xy 0 2)", "(xy 10 9) (xy 12 9) (xy 12 11) (xy 10 11)"))).unwrap();
    let net = NetId(b.nets.iter().position(|n| n == "B").unwrap() as u32);
    let open = Open { net, from: pt(11_000_000, 10_000_000), to: pt(5_000_000, 5_000_000), why: Why::Forbidden };
    let words = of(&b, &Rules::load(&b, &Places::new(&b)), &[open], false);
    assert_eq!(words, ["JP1.2 lies in the rule area ANTENNA, which forbids tracks and vias. Allow them there, or make the area smaller"]);
}
