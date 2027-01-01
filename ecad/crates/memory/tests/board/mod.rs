//! A processor with a DDR3L memory beside it, both with one row of pads: straight lines from one to the other.

/// Nets with their duty, and what comes between the two lines of a pair.
const LINES: [&str; 38] = [
    "DQ0", "DQ1", "DQ2", "DQ3", "DQS", "DQS#", "DQ4", "DQ5", "DQ6", "DQ7", "DM", "A0", "A1", "A2", "A3", "A4", "A5", "A6", "CK", "CK#",
    "A7", "A8", "A9", "A10", "A11", "A12", "A13", "A14", "BA0", "BA1", "BA2", "RAS#", "CAS#", "WE#", "CS#", "CKE", "ODT", "RESET#",
];
/// From the middle of one chip to that of the other, in millimetres.
const LONG: f64 = 30.0;
/// From one line to the next.
const PITCH: f64 = 1.4;

/// Each of `longer` takes detours of 1.6 mm each.
pub fn board(longer: &[(&str, usize)]) -> String {
    let y = |i: usize| {
        // The lines of a pair run close together.
        let pairs = LINES[..=i].iter().filter(|l| l.ends_with("S#") || **l == "CK#").count() as f64;
        5.0 + PITCH * i as f64 - 1.1 * pairs
    };
    let last = y(LINES.len() - 1);
    let chip = |name: &str, value: &str, x: f64, is_memory: bool| {
        let pads = LINES.iter().enumerate().map(|(i, l)| {
            let pin = if is_memory { l.to_string() } else { format!("DDR_{l}") };
            format!(r#"(pad "{i}" smd rect (at {x} {}) (size 0.25 0.2) (layers "F.Cu") (net "/{l}") (pinfunction "{pin}") (pintype "bidirectional"))"#, y(i))
        });
        let side = if is_memory { 2.0 } else { -2.0 };
        let supply = [("VDDQ", "+1V35", 0.0), ("VSS", "GND", 3.0)].into_iter().flat_map(|(pin, net, off)| {
            (0..3).map(move |k| {
                let (x, y) = (x + side, 10.0 + off + 12.0 * f64::from(k));
                format!(
                    r#"(pad "{pin}{k}" thru_hole circle (at {x} {y}) (size 0.6 0.6) (drill 0.3) (layers "*.Cu") (net "{net}") (pinfunction "{pin}") (pintype "power_in"))"#
                )
            })
        });
        let pads: String = pads.chain(supply).collect();
        format!(
            r#"(footprint "Package_BGA:{name}" (layer "F.Cu") (at 0 0) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
            (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {pads})"#
        )
    };
    let capacitors = (0..6).map(|k| {
        let (x, y) = (if k < 3 { 6.0 } else { 14.0 + LONG }, 11.0 + 12.0 * f64::from(k % 3));
        let pad = |n: u8, y: f64, net: &str| {
            format!(r#"(pad "{n}" thru_hole circle (at {x} {y}) (size 0.6 0.6) (drill 0.3) (layers "*.Cu") (net "{net}") (pintype "passive"))"#)
        };
        format!(
            r#"(footprint "Capacitor_SMD:C_0402_1005Metric" (layer "F.Cu") (at 0 0) (property "Reference" "C{}" (at 0 0) (layer "F.SilkS"))
            (property "Value" "1uF" (at 0 0) (layer "F.Fab")) {}{})"#,
            k + 1, pad(1, y, "+1V35"), pad(2, y + 1.0, "GND")
        )
    });
    let tracks = LINES.iter().enumerate().flat_map(|(i, l)| {
        let (y, count) = (y(i), longer.iter().find(|n| n.0 == *l).map_or(0, |n| n.1));
        let mut way = vec![[10.0, y]];
        for k in 0..count {
            let x = 13.0 + 2.0 * k as f64;
            way.extend([[x, y], [x, y + 0.8], [x + 1.0, y + 0.8], [x + 1.0, y]]);
        }
        way.push([10.0 + LONG, y]);
        let one = move |w: &[[f64; 2]]| {
            let [[a, b], [c, d]] = [w[0], w[1]];
            format!(r#"(segment (start {a:.4} {b:.4}) (end {c:.4} {d:.4}) (width 0.15) (layer "F.Cu") (net "/{l}"))"#)
        };
        way.windows(2).map(one).collect::<Vec<_>>()
    });
    let area = format!("(xy 1 1) (xy 49 1) (xy 49 {0:.2}) (xy 1 {0:.2})", last + 3.0);
    let zone = |net: &str, layer: &str| {
        format!(
            r#"(zone (net "{net}") (layer "{layer}") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.2)
            (fill yes) (polygon (pts {area})) (filled_polygon (layer "{layer}") (pts {area})))"#
        )
    };
    format!(
        r#"(kicad_pcb (version 20260206) (generator "x") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 50 {:.2}) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
        {}{}{}{}{}{})"#,
        last + 4.0,
        chip("U1", "AM3358BZCZ100", 10.0, false),
        chip("U2", "MT41K128M8DA-125", 10.0 + LONG, true),
        capacitors.collect::<String>(),
        tracks.collect::<String>(),
        zone("GND", "In1.Cu"),
        zone("+1V35", "In2.Cu"),
    )
}
