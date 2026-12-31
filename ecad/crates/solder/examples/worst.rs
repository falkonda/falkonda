//! One small part whose first pad hangs on as much copper as there can be, and the other on none.
use ecad_board::Board;
use ecad_solder::{Bed, Oven, Small};

fn board(layers: usize, vias: usize, pour: bool, spokes: bool, name: &str, x: f64, w: f64, h: f64, thick: f64) -> Board {
    let inner: String = (1..layers - 1).map(|i| format!(r#"({} "In{i}.Cu" signal)"#, 2 * i + 2)).collect();
    let mut body = String::new();
    let zone = |layer: &str, pts: &str| format!(r#"(zone (net "GND") (layer "{layer}") (hatch edge 0.5) (connect_pads yes (clearance 0.2)) (min_thickness 0.2) (fill yes (thermal_gap 0.2) (thermal_bridge_width 0.3)) (polygon (pts {pts})) (filled_polygon (layer "{layer}") (pts {pts})))"#);
    let rect = |a: f64, b: f64, c: f64, d: f64| format!("(xy {a} {b}) (xy {c} {b}) (xy {c} {d}) (xy {a} {d})");
    for l in (1..layers - 1).map(|i| format!("In{i}.Cu")).chain(["B.Cu".to_owned()]) {
        body += &zone(&l, &rect(0.0, 0.0, 30.0, 30.0));
    }
    let px = 15.0 - x / 2.0;
    if pour {
        let edge = if spokes { px - w / 2.0 - 0.3 } else { px + w / 2.0 };
        body += &zone("F.Cu", &rect(0.0, 0.0, edge, 30.0));
        if spokes { body += &format!(r#"(segment (start {px} 15) (end 12 15) (width 0.25) (layer "F.Cu") (net "GND"))"#); }
    }
    for i in 0..vias {
        let y = 15.0 + (i as f64 - (vias as f64 - 1.0) / 2.0) * 0.6;
        let vx = px - w / 2.0 - 0.4;
        body += &format!(r#"(via (at {vx} {y}) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net "GND"))(segment (start {vx} {y}) (end {px} 15) (width 0.3) (layer "F.Cu") (net "GND"))"#);
    }
    body += &format!(r#"(segment (start {0} 15) (end 25 15) (width 0.15) (layer "F.Cu") (net "A"))"#, 15.0 + x / 2.0);
    body += &format!(r#"(footprint "{name}" (layer "F.Cu") (at 15 15) (attr smd) (property "Reference" "C1" (at 0 0) (layer "F.SilkS"))
      (pad "1" smd rect (at {} 0) (size {w} {h}) (layers "F.Cu" "F.Paste" "F.Mask") (net "GND"))
      (pad "2" smd rect (at {} 0) (size {w} {h}) (layers "F.Cu" "F.Paste" "F.Mask") (net "A")))"#, -x / 2.0, x / 2.0);
    Board::parse(format!(r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness {thick})) (layers (0 "F.Cu" signal) {inner} (2 "B.Cu" signal) (13 "F.Paste" user) (25 "Edge.Cuts" user)) (gr_rect (start 0 0) (end 30 30) (stroke (width 0.05) (type solid)) (fill no) (layer "Edge.Cuts")) {body})"#).replace(r#"(2 "In"#, r#"(4 "In"#)).unwrap()
}

fn main() {
    for (name, x, w, h) in [("C_0201_0603Metric", 0.64, 0.46, 0.4), ("C_0402_1005Metric", 0.96, 0.56, 0.62), ("C_0603_1608Metric", 1.55, 0.9, 0.95), ("C_0805_2012Metric", 1.9, 1.0, 1.45)] {
        for (layers, vias, pour, spokes, thick) in [(2, 0, true, false, 1.6), (2, 0, true, true, 1.6), (2, 2, false, false, 1.6), (2, 4, true, false, 1.6), (4, 0, true, false, 1.6), (4, 1, false, false, 1.6), (4, 4, true, false, 1.6), (4, 4, true, true, 1.6), (8, 4, true, false, 1.6), (12, 4, true, false, 2.4)] {
            let b = board(layers, vias, pour, spokes, name, x, w, h, thick);
            let bed = Bed::new(&b, None).unwrap();
            let s = Small::of(&b, 0).unwrap();
            let e = |ramp: f64, gives: f64, wind: f64| { let e = bed.ends(&s, &Oven { ramp, gives, wind, ..Oven::default() }, ecad_solder::Grain::FINE); e.apart() };
            let u = bed.ends(&s, &Oven::default(), ecad_solder::Grain::FINE);
            println!("{name} {layers} layers {vias} vias pour {pour} spokes {spokes}: 1 °C/s {:.2}, 2 {:.2} {:.2?} (h 25 {:.2}, h 100 {:.2}, wind 0.5 {:.2}, 5 {:.2}), 3 {:.2}", e(1.0, 50.0, 2.0), e(2.0, 50.0, 2.0), u.lead, e(2.0, 25.0, 2.0), e(2.0, 100.0, 2.0), e(2.0, 50.0, 0.5), e(2.0, 50.0, 5.0), e(3.0, 50.0, 2.0));
        }
    }
}
