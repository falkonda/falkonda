//! Holes without plating may have copper around them all the same. Tracks keep the distance of their class from
//! it, not only the one that holds for holes.

use ecad_autoroute::route;
use ecad_board::Board;
use ecad_compute::{Compute, Watch};
use ecad_rules::{Item, Rules, Settings};
use ecad_shape::Places;
use ecad_shape::item::Outlines;

const GAP: f64 = 0.5;

/// Two pads with holes in the way between them, whose pads are as wide as `copper` says.
fn board(copper: f64) -> Board {
    let holes: String = (0..5).map(|i| {
        let y = 4 + i * 5;
        format!(r#"(pad "" np_thru_hole circle (at 20 {y}) (size {copper} {copper}) (drill 2) (layers "*.Cu" "*.Mask") (uuid "h{i}"))"#)
    }).collect();
    let pad = |i: usize, x: f64, net: &str| {
        let y = 12.0 + i as f64;
        format!(r#"(pad "{i}" smd circle (at {x} {y}) (size 0.5 0.5) (layers "F.Cu") (net "{net}") (uuid "p{i}{x}"))"#)
    };
    let pads: String = ["A", "B", "C"].iter().enumerate().map(|(i, n)| pad(i, 5.0, n) + &pad(i + 3, 35.0, n)).collect();
    Board::parse(format!(
        r#"(kicad_pcb (version 20260710) (generator "x")
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 40 28) (stroke (width 0.1) (type solid)) (layer "Edge.Cuts"))
        (footprint "P" (layer "F.Cu") (uuid "f") (at 0 0) (property "Reference" "J1" (at 0 0) (layer "F.SilkS")) {holes}{pads}))"#
    )).unwrap()
}

/// The least distance in millimetres from the tracks to the copper and the holes of the pads without a net.
fn nearest(b: &mut Board) -> f64 {
    let project = serde_json::json!({
        "board": {"design_settings": {"rules": {"min_hole_clearance": 0.0}}},
        "net_settings": {"classes": [{"name": "Default", "clearance": GAP, "track_width": 0.3, "via_diameter": 0.6, "via_drill": 0.3}], "meta": {"version": 5}}
    });
    let rules = Rules::new(b, Settings::new(b, &project), None, &Places::new(b));
    let found = route(b, &rules, &Compute::new(Default::default()), &Watch::default());
    assert_eq!(found.open, []);
    found.copper.add_to(b).unwrap();
    let outlines = Outlines::without_rules(b, 1_000);
    let holes: Vec<Item> = Item::all(b).filter(|i| matches!(i, Item::Pad(_, p) if p.number.is_empty())).collect();
    let mut least = f64::INFINITY;
    for t in &b.tracks {
        let track = outlines.shape(Item::Track(t), t.layer);
        for h in &holes {
            least = least.min(outlines.shape(*h, t.layer).hit(&track, 30_000_000).map_or(f64::INFINITY, |h| h.distance as f64 / 1e6));
        }
    }
    least
}

#[test]
fn tracks_keep_away_from_the_copper_around_a_hole() {
    let least = nearest(&mut board(3.0));
    assert!((GAP - 0.001..GAP + 0.6).contains(&least), "{least} mm");
}

#[test]
fn a_hole_without_copper_only_asks_for_the_distance_of_holes() {
    // The straight ways are the ones between the holes, and nothing else keeps tracks away.
    let least = nearest(&mut board(2.0));
    assert!(least < GAP, "{least} mm");
}

/// A pin that only has copper where something is connected has none in a plane that comes no closer to its middle than the gap around
/// its copper, so it needs a track.
#[test]
fn a_pin_without_copper_in_its_plane_gets_a_track() {
    let pad = |name: &str, x: f64, size: &str, drill: &str| {
        format!(r#"(pad "{name}" thru_hole oval (at {x} 5) (size {size}) (drill oval {drill}) (layers "*.Cu" "*.Mask") (remove_unused_layers yes) (keep_end_layers yes) (net "G") (uuid "p{name}"))"#)
    };
    let pads = pad("1", 5.0, "3.4 2", "2.4 1") + &pad("2", 25.0, "2 2", "1 1");
    let mut b = Board::parse(format!(
        r#"(kicad_pcb (version 20260710) (generator "x")
        (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 40 28) (stroke (width 0.1) (type solid)) (layer "Edge.Cuts"))
        (footprint "P" (layer "F.Cu") (uuid "f") (at 0 0) (property "Reference" "J1" (at 0 0) (layer "F.SilkS")) {pads})
        (zone (net "G") (layer "In1.Cu") (uuid "z") (hatch edge 0.5) (connect_pads (clearance 0)) (min_thickness 0.1) (fill yes (thermal_gap 0.25) (thermal_bridge_width 0.25))
            (polygon (pts (xy 3.7 4.3) (xy 10 4.3) (xy 10 1) (xy 35 1) (xy 35 20) (xy 10 20) (xy 10 5.8) (xy 3.7 5.8)))))"#
    )).unwrap();
    let rules = Rules::new(&b, Settings::new(&b, &serde_json::json!({})), None, &Places::new(&b));
    let found = route(&b, &rules, &Compute::new(Default::default()), &Watch::default());
    found.copper.add_to(&mut b).unwrap();
    assert_eq!(ecad_fill::gaps(&b, &rules), []);
    assert!(!b.tracks.is_empty());
}
