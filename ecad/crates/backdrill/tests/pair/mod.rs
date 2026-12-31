//! The board of the tests.

/// `below` is from the third layer to the fourth one, in millimetres.
pub fn text(below: f64, more: &str) -> String {
    let mut stack = String::new();
    let copper = ["F.Cu", "In1.Cu", "In2.Cu", "In3.Cu", "In4.Cu", "B.Cu"];
    for (i, name) in copper.iter().enumerate() {
        stack += &format!(r#"(layer "{name}" (type "copper") (thickness 0.035))"#);
        if let Some(thick) = [0.2, 0.2, below, 1.1 - below, 0.2].get(i) {
            let (n, kind) = (i + 1, if i % 2 == 0 { "prepreg" } else { "core" });
            let made = format!(r#"(type "{kind}") (thickness {thick}) (epsilon_r 4.3) (loss_tangent 0.01)"#);
            stack += &format!(r#"(layer "dielectric {n}" {made})"#);
        }
    }
    let track = |net: &str, layer: &str, y: f64, from: f64, to: f64| {
        format!(r#"(segment (start {from} {y}) (end {to} {y}) (width 0.18) (layer "{layer}") (net "{net}"))"#)
    };
    let mut lines = String::new();
    for (net, y) in [("/PCIE_TX0_P", 20.0), ("/PCIE_TX0_N", 21.0)] {
        lines += &track(net, "F.Cu", y, 10.0, 15.0);
        lines += &track(net, "In2.Cu", y, 15.0, 55.0);
        lines += &track(net, "F.Cu", y, 55.0, 60.0);
        for x in [15.0, 55.0] {
            lines += &format!(
                r#"(via (at {x} {y}) (size 0.45) (drill 0.2) (layers "F.Cu" "B.Cu") (net "{net}"))"#
            );
        }
    }
    let part = |name: &str, x: f64| {
        let pad = |n: u32, y: f64, net: &str| {
            format!(
                r#"(pad "{n}" smd rect (at 0 {y}) (size 0.3 0.2) (layers "F.Cu") (net "{net}") (pintype "bidirectional"))"#
            )
        };
        let pads = [pad(1, 0.0, "/PCIE_TX0_P"), pad(2, 1.0, "/PCIE_TX0_N"), pad(3, 5.0, "GND")].concat();
        format!(
            r#"(footprint "Package_DFN:QFN-56" (layer "F.Cu") (at {x} 20) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
            (property "Value" "CHIP" (at 0 0) (layer "F.Fab")) {pads})"#
        )
    };
    let ground = |layer: &str| {
        let points = "(xy 1 1) (xy 69 1) (xy 69 39) (xy 1 39)";
        // Two slots leave room for the holes of the pair.
        let filled = "(xy 1 1) (xy 14.4 1) (xy 14.4 21.6) (xy 15.6 21.6) (xy 15.6 1) (xy 54.4 1) (xy 54.4 21.6) \
                      (xy 55.6 21.6) (xy 55.6 1) (xy 69 1) (xy 69 39) (xy 1 39)";
        format!(
            r#"(zone (net "GND") (layer "{layer}") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.2)
            (filled_areas_thickness no)
            (fill yes) (polygon (pts {points})) (filled_polygon (layer "{layer}") (pts {filled})))"#
        )
    };
    format!(
        r#"(kicad_pcb (version 20241229) (generator "x") (general (thickness 2.1))
        (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (8 "In3.Cu" signal) (10 "In4.Cu" signal)
        (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (25 "Edge.Cuts" user)) (setup (stackup {stack}))
        (net 0 "") (net 1 "GND") (net 2 "/PCIE_TX0_P") (net 3 "/PCIE_TX0_N") (net 4 "/LED")
        (gr_rect (start 0 0) (end 70 40) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
        {}{}{lines}{}{}{more})"#,
        part("U1", 10.0),
        part("U2", 60.0),
        ground("In1.Cu"),
        ground("In3.Cu"),
    )
}
