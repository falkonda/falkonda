//! A board with as many small parts as wanted, in rows and with tracks from one to the next, around one chip with
//! 100 pads. Its back is one area of ground.

use std::fmt::Write;

/// Parts in a row.
const ROW: usize = 100;
/// From one part to the next, in millimetres.
const APART: f64 = 3.0;

pub fn large_board(parts: usize) -> String {
    let rows = parts.div_ceil(ROW);
    let [wide, high] = [ROW, rows].map(|n| n as f64 * APART + 10.0);
    let [mx, my] = [wide / 2.0, high / 2.0];
    // The chip has room for itself.
    let is_free = |x: f64, y: f64| (x - mx).abs() > 13.0 || (y - my).abs() > 13.0;
    let mut out = String::from(
        "(kicad_pcb (version 20260206) (generator \"x\") (general (thickness 1.6))
        (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (25 \"Edge.Cuts\" user))\n",
    );
    let mut add = |text: String| writeln!(out, "{text}").unwrap();
    add(format!("(gr_rect (start 0 0) (end {wide} {high}) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\"))"));
    let net = |row: usize, column: usize| format!("N{row}_{column}");
    for i in 0..parts {
        let (row, column) = (i / ROW, i % ROW);
        let (x, y) = (6.5 + column as f64 * APART, 6.5 + row as f64 * APART);
        if !is_free(x, y) {
            continue;
        }
        let (before, after) = (net(row, column), net(row, column + 1));
        add(format!(
            "(footprint \"R:R\" (layer \"F.Cu\") (at {x} {y})
            (property \"Reference\" \"R{i}\" (at 0 -1) (layer \"F.SilkS\") (effects (font (size 0.5 0.5) (thickness 0.1))))
            (fp_line (start -0.3 0.4) (end 0.3 0.4) (stroke (width 0.1) (type solid)) (layer \"F.SilkS\"))
            (pad \"1\" smd rect (at -0.8 0) (size 0.6 0.6) (layers \"F.Cu\") (net \"{before}\"))
            (pad \"2\" smd rect (at 0.8 0) (size 0.6 0.6) (layers \"F.Cu\") (net \"{after}\")))"
        ));
        if column + 1 < ROW && is_free(x + APART, y) {
            let (from, to) = (x + 0.8, x + APART - 0.8);
            add(format!("(segment (start {from} {y}) (end {to} {y}) (width 0.2) (layer \"F.Cu\") (net \"{after}\"))"));
        }
        if i % 5 == 0 {
            let (x, y) = (x, y + APART / 2.0);
            add(format!("(via (at {x} {y}) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net \"GND\"))"));
        }
    }
    let mut pads = String::new();
    for n in 0..100 {
        let along = (n % 25) as f64 * 0.5 - 6.0;
        let (x, y, dx, dy) = match n / 25 {
            0 => (-7.5, along, -1.0, 0.0),
            1 => (along, 7.5, 0.0, 1.0),
            2 => (7.5, -along, 1.0, 0.0),
            _ => (-along, -7.5, 0.0, -1.0),
        };
        let (w, h) = if dx == 0.0 { (0.25, 1.0) } else { (1.0, 0.25) };
        write!(pads, "\n(pad \"{n}\" smd rect (at {x} {y}) (size {w} {h}) (layers \"F.Cu\") (net \"P{n}\"))").unwrap();
        // Ways out of different lengths, as the vias need room.
        let far = if n % 2 == 0 { 1.5 } else { 2.7 };
        let (x, y) = (mx + x, my + y);
        let (tx, ty) = (x + dx * far, y + dy * far);
        add(format!("(segment (start {x} {y}) (end {tx} {ty}) (width 0.15) (layer \"F.Cu\") (net \"P{n}\"))"));
        add(format!("(via (at {tx} {ty}) (size 0.5) (drill 0.25) (layers \"F.Cu\" \"B.Cu\") (net \"P{n}\"))"));
    }
    add(format!(
        "(footprint \"Q:Q\" (layer \"F.Cu\") (at {mx} {my}) (property \"Reference\" \"U1\" (at 0 0) (layer \"F.SilkS\")){pads})"
    ));
    let corners = [(1.0, 1.0), (wide - 1.0, 1.0), (wide - 1.0, high - 1.0), (1.0, high - 1.0)];
    let corners: String = corners.iter().map(|(x, y)| format!("(xy {x} {y})")).collect();
    add(format!(
        "(zone (net \"GND\") (layer \"B.Cu\") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.2)
        (fill yes (thermal_gap 0.3) (thermal_bridge_width 0.3)) (polygon (pts {corners})))"
    ));
    out.push(')');
    out
}
