//! What an engineer does without a rule that says so.

use ecad_autoroute::route_as_wished;
use ecad_autoroute::wishes::Wishes;
use ecad_board::Board;
use ecad_compute::{Compute, Watch};
use ecad_quality::{Fault, Quality};
use ecad_rules::Rules;
use ecad_shape::Places;

const NETS: [&str; 9] = ["", "GND", "+3V3", "D0", "D1", "D2", "D3", "D4", "D5"];

/// A chip, by its number, place, and pads with their nets.
fn part(name: &str, at: (f64, f64), pads: &[(f64, f64, usize, &str)]) -> String {
    let pads = pads.iter().enumerate().map(|(i, &(x, y, net, kind))| {
        let net = NETS[net];
        format!(r#"(pad "{i}" smd rect (at {x} {y}) (size 0.5 0.5) (layers "F.Cu") (net "{net}") (pinfunction "{net}") (pintype "{kind}") (uuid "{name}{i}"))"#)
    });
    format!(
        r#"(footprint "x:{name}" (layer "F.Cu") (uuid "{name}") (at {} {}) (property "Reference" "{name}" (at 0 0 0) (layer "F.SilkS")) (attr smd) {})"#,
        at.0, at.1, pads.collect::<String>()
    )
}

fn routed(parts: &[String], copper: &str) -> Board {
    let mut b = Board::parse(format!(
        r#"(kicad_pcb (version 20260710) (generator "x")
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user) (5 "F.SilkS" user))
        (gr_rect (start 0 0) (end 60 40) (stroke (width 0.1) (type solid)) (layer "Edge.Cuts")){}{copper})"#,
        parts.concat()
    )).unwrap();
    let rules = Rules::load(&b, &Places::new(&b));
    let found = route_as_wished(&b, &rules, &Wishes::default(), &Compute::new(Default::default()), &Watch::default());
    assert_eq!(found.open.len(), 0);
    found.copper.add_to(&mut b).unwrap();
    b
}

#[test]
fn lines_between_two_chips_lie_side_by_side() {
    // Their pads are so far apart that straight tracks would not be.
    let pads: Vec<_> = (0..6).map(|i| (0.0, 2.5 * i as f64, 3 + i, "bidirectional")).collect();
    let quality = Quality::of(&routed(&[part("U1", (8.0, 12.0), &pads), part("U2", (52.0, 12.0), &pads)], ""));
    let [group] = &quality.groups[..] else { panic!("{} groups", quality.groups.len()) };
    assert_eq!(group.nets.len(), 6);
    assert!(group.together > 0.5 * group.length, "{} of {} mm", group.together, group.length);
}

#[test]
fn a_capacitor_that_is_joined_by_a_detour_gets_a_short_way() {
    let chip = part("U1", (10.0, 10.0), &[(0.0, -2.0, 2, "power_in"), (0.0, -1.0, 1, "power_in"), (0.0, 2.0, 3, "bidirectional")]);
    let other = part("U2", (40.0, 10.0), &[(0.0, 2.0, 3, "bidirectional")]);
    let capacitor = part("C1", (8.0, 8.0), &[(0.0, 0.0, 2, "passive"), (0.0, 1.0, 1, "passive")]);
    let around = [(8.0, 8.0), (8.0, 2.0), (48.0, 2.0), (48.0, 5.0), (10.0, 5.0), (10.0, 8.0)];
    let track = |(i, p): (usize, &[(f64, f64)])| {
        format!(r#"(segment (start {} {}) (end {} {}) (width 0.2) (layer "F.Cu") (net "+3V3") (uuid "t{i}"))"#, p[0].0, p[0].1, p[1].0, p[1].1)
    };
    let quality = Quality::of(&routed(&[chip, other, capacitor], &around.windows(2).enumerate().map(track).collect::<String>()));
    let way = quality.loops.iter().find(|l| l.pin.part == 0).unwrap().way.unwrap();
    assert!(way < 3.0, "{way} mm");
    assert_eq!(quality.count(Fault::Capacitor), 0);
}
