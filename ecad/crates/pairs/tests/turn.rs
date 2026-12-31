//! A pair that turns back in four bends of 45 degrees, and one that runs straight along the glass.

use ecad_advice::Advisor;
use ecad_board::Board;
use ecad_pairs::{Along, Cause, Glass, How, Known, mend, pairs, weave};
use ecad_rules::Rules;
use ecad_shape::Places;
use std::fmt::Write;

const WIDE: f64 = 0.15;
const GAP: f64 = 0.2;

/// A way beside another one, `by` millimetres to its right.
fn beside(way: &[[f64; 2]], by: f64) -> Vec<[f64; 2]> {
    let turn = |i: usize| {
        let [a, b] = [way[i], way[i + 1]];
        let long = (b[0] - a[0]).hypot(b[1] - a[1]);
        [-(b[1] - a[1]) / long, (b[0] - a[0]) / long]
    };
    let last = way.len() - 2;
    let on = |i: usize| {
        let [m, n] = [turn(i.saturating_sub(1).min(last)), turn(i.min(last))];
        let k = by / (1.0 + m[0] * n[0] + m[1] * n[1]);
        [way[i][0] + k * (m[0] + n[0]), way[i][1] + k * (m[1] + n[1])]
    };
    (0..way.len()).map(on).collect()
}

/// A pair along such a way on the front of a board with four layers, from one chip to another. There is glass of
/// kind 1080 below it, as the stack says.
fn board(way: &[[f64; 2]]) -> Board {
    let half = (WIDE + GAP) / 2.0;
    let lines = [("/PCIE_TX0_P", beside(way, -half)), ("/PCIE_TX0_N", beside(way, half))];
    made_of(&lines, [[0, 0], [1, 1]], "")
}

/// Tracks with their nets, those that end at each pin of both chips, and what else is on the board.
fn made_of(lines: &[(&str, Vec<[f64; 2]>)], ends: [[usize; 2]; 2], more: &str) -> Board {
    let mut out = String::from(
        r#"(kicad_pcb (version 20260206) (generator "x") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user) (40 "Cmts.User" user))
        (setup (stackup (layer "F.Cu" (type "copper") (thickness 0.035))
            (layer "dielectric 1" (type "prepreg") (thickness 0.0764) (material "FR4 1080") (epsilon_r 3.9) (loss_tangent 0.02))
            (layer "In1.Cu" (type "copper") (thickness 0.0152))
            (layer "dielectric 2" (type "core") (thickness 1.2) (material "FR4") (epsilon_r 4.4) (loss_tangent 0.02))
            (layer "In2.Cu" (type "copper") (thickness 0.0152))
            (layer "dielectric 3" (type "prepreg") (thickness 0.0764) (material "FR4 1080") (epsilon_r 3.9) (loss_tangent 0.02))
            (layer "B.Cu" (type "copper") (thickness 0.035))))
        (gr_rect (start 0 0) (end 120 60) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))"#,
    );
    for (chip, name) in ["U1", "U2"].into_iter().enumerate() {
        let pads = ends.iter().zip(["TX_P", "TX_N"]).enumerate().map(|(i, (own, pin))| {
            let (net, line) = &lines[own[chip]];
            let [x, y] = if chip == 0 { line[0] } else { line[line.len() - 1] };
            format!(r#"(pad "{}" smd rect (at {x} {y}) (size 0.15 0.15) (layers "F.Cu") (net "{net}") (pinfunction "{pin}") (pintype "bidirectional"))"#, i + 1)
        });
        let pads: String = pads.collect();
        let y = 55.0;
        let x = 5.0 + 5.0 * chip as f64;
        let pads = pads + &format!(
            r#"(pad "3" smd rect (at {x} {y}) (size 0.3 0.3) (layers "F.Cu") (net "GND") (pinfunction "GND") (pintype "passive"))"#
        );
        write!(out, r#"(via (at {x} {y}) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net "GND"))"#).unwrap();
        write!(
            out,
            r#"(footprint "Package_DFN:QFN-56" (layer "F.Cu") (at 0 0) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
            (property "Value" "CHIP" (at 0 0) (layer "F.Fab")) {pads})"#
        )
        .unwrap();
    }
    for (net, line) in lines {
        for w in line.windows(2) {
            let [[a, b], [c, d]] = [w[0], w[1]];
            write!(out, r#"(segment (start {a:.6} {b:.6}) (end {c:.6} {d:.6}) (width {WIDE}) (layer "F.Cu") (net "{net}"))"#).unwrap();
        }
    }
    out += more;
    let area = "(xy 1 1) (xy 119 1) (xy 119 59) (xy 1 59)";
    write!(
        out,
        r#"(zone (net "GND") (layer "In1.Cu") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.2)
        (fill yes) (polygon (pts {area})) (filled_polygon (layer "In1.Cu") (pts {area}))))"#
    )
    .unwrap();
    Board::parse(out).unwrap()
}

fn turning() -> Board {
    board(&[[10.0, 10.0], [80.0, 10.0], [84.0, 14.0], [84.0, 40.0], [80.0, 44.0], [10.0, 44.0]])
}

fn straight() -> Board {
    board(&[[10.0, 20.0], [110.0, 20.0]])
}

fn look(board: &Board, speed: Option<f64>) -> (Advisor, Along) {
    let advisor = Advisor::new(board, &Rules::load(board, &Places::new(board)));
    let all = pairs(&advisor, board);
    assert_eq!(all.len(), 1);
    let along = Along::of(&advisor, board, all[0], speed).unwrap();
    (advisor, along)
}

/// Lines `d` apart are `2 d tan(a / 2)` differently long after a bend by `a`.
#[test]
fn each_bend_leaves_the_outer_line_behind_by_what_the_formula_says() {
    let (advisor, a) = look(&turning(), None);
    // Beside a bend each line is on its own, and that is a little slower than two lines against each other.
    let m = &a.marks[0];
    let alone = advisor.lines.single(&m.place, m.sizes[0]).unwrap().delay;
    assert!(alone > a.delay && alone < 1.1 * a.delay, "{alone} and {}", a.delay);
    let bend = 2.0 * (WIDE + GAP) * (22.5f64).to_radians().tan() * alone;
    // The way turns right, so the positive line is the outer one.
    assert!((a.end + 4.0 * bend).abs() < 0.01 * bend, "{} instead of {}", a.end, -4.0 * bend);
    let bends: Vec<f64> = a.jumps.iter().filter(|j| j.cause == Cause::Bend).map(|j| j.lag).collect();
    assert_eq!(bends.len(), 4, "{:#?}", a.jumps);
    assert!(bends.iter().all(|b| (b + bend).abs() < 0.02 * bend), "{bends:?}, not {bend}");
    // The places are where the bends are.
    let first = &a.jumps.iter().find(|j| j.cause == Cause::Bend).unwrap();
    assert!((first.at.x - 80_000_000).abs() < 1_000_000 && (first.at.y - 10_000_000).abs() < 1_000_000, "{first:?}");
    assert!((first.way - 70.0).abs() < 1.0, "{first:?}");
}

#[test]
fn it_is_mended_at_the_bends() {
    let mut board = turning();
    let speed = Some(25e9);
    let (_, before) = look(&board, speed);
    assert!(!before.is_good() && !before.late().is_empty());
    let done = mend(&mut board, &[before.net], How { speed, is_free: false }, "Mend", false, |_| {}).unwrap();
    let m = done[0].as_ref().unwrap();
    let (_, after) = look(&board, speed);
    assert_eq!(after.end, m.after.end);
    assert!(after.is_good(), "{} at the end, {:?}, {:?}", after.end, after.worst(), (&m.put, m.but));
    assert!(after.end.abs() < 0.2, "{}", after.end);
    // All teeth are near the bends, and on the inner line.
    assert!(m.put.iter().all(|p| p.line == 1 && p.off < 12.0), "{:#?}", m.put);
    // Nothing is done to a pair that is good.
    let done = mend(&mut board, &[before.net], How { speed, is_free: false }, "Mend", false, |_| {}).unwrap();
    assert!(!done[0].as_ref().unwrap().has_changed());
    // One step takes all of it back.
    board.undo();
    assert_eq!(look(&board, speed).1, before);
}

#[test]
fn glass_harms_most_along_its_threads() {
    let mut board = straight();
    let (advisor, a) = look(&board, None);
    assert!(a.jumps.is_empty() && a.end == 0.0, "{:?}", a.jumps);
    let glass = Glass::new(&advisor, None, std::slice::from_ref(&a));
    assert_eq!(glass.known, Known::Board);
    let [along, turned] = [0.0, 10.0].map(|t| glass.weave(&a, t));
    println!("{along:?}\n{turned:?}");
    assert_eq!(along.most.map(|m| (m.1.name, m.2.round())), Some(("1080", 100.0)));
    assert!(along.usual > 3.0 && along.usual < along.worst);
    assert!(turned.usual < 0.35 * along.usual);

    let done = weave(&mut board, a.net, None, "Zigzag", false).unwrap().unwrap();
    println!("{done:?}");
    assert_eq!(done.but, None);
    assert!(done.after.usual < 0.35 * done.before.usual);
    assert!((1.0 / 10f64.to_radians().cos() - 1.0) * 105.0 > done.longer && done.longer > 0.0);
    let (_, new) = look(&board, None);
    assert!(new.is_good() && new.end.abs() < 0.1, "{}", new.end);
    // Nearly all of it goes across the threads now, by 10 degrees.
    let slant = |m: &ecad_pairs::Mark| {
        let [a, b] = m.points[0];
        (f64::from(b.y - a.y) / f64::from(b.x - a.x)).atan().to_degrees().abs()
    };
    let across: f64 = new.marks.iter().filter(|m| (slant(m) - 10.0).abs() < 0.5).map(|m| m.to[0] - m.from[0]).sum();
    assert!(across > 80.0, "{across} mm");
}

#[test]
fn a_name_that_changes_at_a_capacitor_does_not_end_the_pair() {
    // Plus becomes minus behind the capacitors, as on boards where that made the way easier.
    let [p, n] = [20.0, 20.0 + WIDE + GAP];
    let lines = [
        ("/PCIE_TX0_P", vec![[10.0, p], [60.0, p]]),
        ("/PCIE_TX0_N", vec![[10.0, n], [60.0, n]]),
        ("/PCIE_TX0_C_N", vec![[60.6, p], [110.0, p]]),
        ("/PCIE_TX0_C_P", vec![[60.6, n], [110.0, n]]),
    ];
    let cap = |name: &str, y: f64, from: &str, to: &str| {
        format!(
            r#"(footprint "Capacitor_SMD:C_0201" (layer "F.Cu") (at 0 0) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
            (property "Value" "100n" (at 0 0) (layer "F.Fab"))
            (pad "1" smd rect (at 60 {y}) (size 0.2 0.15) (layers "F.Cu") (net "{from}") (pintype "passive"))
            (pad "2" smd rect (at 60.6 {y}) (size 0.2 0.15) (layers "F.Cu") (net "{to}") (pintype "passive")))"#
        )
    };
    let caps = cap("C1", p, "/PCIE_TX0_P", "/PCIE_TX0_C_N") + &cap("C2", n, "/PCIE_TX0_N", "/PCIE_TX0_C_P");
    let (_, a) = look(&made_of(&lines, [[0, 2], [1, 3]], &caps), None);
    assert_eq!(a.nets.each_ref().map(Vec::len), [2, 2]);
    assert!((a.length[0] - 100.0).abs() < 0.01 && a.end.abs() < 0.01, "{:?} {}", a.length, a.end);
}

/// 21 pairs on each of 5 boards, measured by others: lines of 5 mil, 12 mil from middle to middle, 4.2 inches long
/// between planes, in Tachyon-100G (arXiv 2304.01909, figure 17). By position they were 0.64 to 2.33 ps apart along
/// the glass (one standard deviation), and 0.19 to 0.49 on boards turned by 10 degrees, with what the probes added.
/// Which glass was in them is not told, so the three that are sold for such sheets are tried.
#[test]
fn glass_throws_lines_apart_as_far_as_was_measured() {
    let (wide, apart, long) = (0.127, 0.3048, 106.7);
    let area = "(xy 1 1) (xy 119 1) (xy 119 59) (xy 1 59)";
    let zone = |layer: &str| {
        format!(
            r#"(zone (net "GND") (layer "{layer}") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.2)
            (fill yes) (polygon (pts {area})) (filled_polygon (layer "{layer}") (pts {area})))"#
        )
    };
    for (cloth, height) in [("1035", 0.066), ("1067", 0.069), ("1078", 0.081)] {
        let sheet = |n: u8| {
            format!(r#"(layer "dielectric {n}" (type "prepreg") (thickness {height}) (material "Tachyon 100G {cloth}") (epsilon_r 3.02) (loss_tangent 0.0021))"#)
        };
        let copper = |name: &str| format!(r#"(layer "{name}" (type "copper") (thickness 0.0152))"#);
        let mut out = format!(
            r#"(kicad_pcb (version 20260206) (generator "x") (general (thickness 1))
            (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
            (setup (stackup {}{}{}{}{}{}{}))
            (gr_rect (start 0 0) (end 120 60) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))"#,
            copper("F.Cu"), sheet(1), copper("In1.Cu"), sheet(2), copper("In2.Cu"), sheet(3), copper("B.Cu")
        );
        for (i, x) in [5.0, 5.0 + long].into_iter().enumerate() {
            write!(
                out,
                r#"(footprint "Package_DFN:QFN-56" (layer "F.Cu") (at 0 0) (property "Reference" "U{i}" (at 0 0) (layer "F.SilkS"))
                (property "Value" "CHIP" (at 0 0) (layer "F.Fab"))
                (pad "1" thru_hole circle (at {x} 20) (size 0.15 0.15) (drill 0.1) (layers "*.Cu") (net "/PCIE_TX0_P") (pinfunction "TX_P") (pintype "bidirectional"))
                (pad "2" thru_hole circle (at {x} {}) (size 0.15 0.15) (drill 0.1) (layers "*.Cu") (net "/PCIE_TX0_N") (pinfunction "TX_N") (pintype "bidirectional"))
                (pad "3" thru_hole circle (at {x} 50) (size 0.5 0.5) (drill 0.3) (layers "*.Cu") (net "GND") (pinfunction "GND") (pintype "passive")))"#,
                20.0 + apart
            )
            .unwrap();
        }
        for (net, y) in [("/PCIE_TX0_P", 20.0), ("/PCIE_TX0_N", 20.0 + apart)] {
            write!(out, r#"(segment (start 5 {y}) (end {} {y}) (width {wide}) (layer "In1.Cu") (net "{net}"))"#, 5.0 + long).unwrap();
        }
        let board = Board::parse(out + &zone("F.Cu") + &zone("In2.Cu") + ")").unwrap();
        let (advisor, a) = look(&board, None);
        let glass = Glass::new(&advisor, None, std::slice::from_ref(&a));
        // 19 of 20 stay below about two standard deviations.
        let [along, turned] = [0.0, 10.0].map(|t| glass.weave(&a, t).usual / 1.96);
        println!("{cloth}: {along:.2} ps along the glass, {turned:.2} ps turned");
        assert!((0.3..5.0).contains(&along) && turned < 0.49, "{cloth}: {along} and {turned} ps");
    }
}
