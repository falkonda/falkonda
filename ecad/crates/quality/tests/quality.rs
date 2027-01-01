//! Small boards of which one sees what is good and what is not.

use ecad_board::Board;
use ecad_quality::{Fault, Quality};

fn part(name: &str, at: (f64, f64), pads: &[(&str, f64, f64, u32, &str)]) -> String {
    let pads = pads.iter().map(|(number, x, y, net, kind)| {
        format!("(pad \"{number}\" smd rect (at {x} {y}) (size 0.5 0.5) (layers \"F.Cu\") (net {net} \"{}\") (pinfunction \"{}\") (pintype \"{kind}\"))", NETS[*net as usize], NETS[*net as usize])
    });
    format!("(footprint \"x:{name}\" (layer \"F.Cu\") (at {} {}) (property \"Reference\" \"{name}\" (at 0 0 0) (layer \"F.SilkS\")) (attr smd) {})", at.0, at.1, pads.collect::<Vec<_>>().join("\n"))
}

const NETS: [&str; 7] = ["", "GND", "+3V3", "D0", "D1", "D2", "D3"];

/// A chip with four lines to another one, and a capacitor beside its supply.
fn board(copper: &str) -> Board {
    let nets: String = NETS.iter().enumerate().map(|(i, n)| format!("(net {i} \"{n}\")\n")).collect();
    let chip = |power| {
        let lines = [("3", 0.0, 0.0, 3, "bidirectional"), ("4", 0.0, 1.0, 4, "bidirectional"), ("5", 0.0, 2.0, 5, "bidirectional"), ("6", 0.0, 3.0, 6, "bidirectional")];
        [&[("1", 0.0, -2.0, 2, power), ("2", 0.0, -1.0, 1, power)], &lines[..]].concat()
    };
    let parts = [
        part("U1", (10.0, 10.0), &chip("power_in")),
        part("U2", (40.0, 10.0), &chip("power_in")),
        part("C1", (8.0, 8.0), &[("1", 0.0, 0.0, 2, "passive"), ("2", 0.0, 1.0, 1, "passive")]),
    ];
    let edge = "(gr_rect (start 0 0) (end 50 30) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\"))";
    let layers = "(layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user) (5 \"F.SilkS\" user))";
    let text = format!("(kicad_pcb (version 20241229) (generator \"test\") (general (thickness 1.6)) {layers}\n{nets}{}{edge}{copper})", parts.join("\n"));
    Board::parse(&text).unwrap()
}

fn track(a: (f64, f64), b: (f64, f64), net: u32) -> String {
    format!("(segment (start {} {}) (end {} {}) (width 0.2) (layer \"F.Cu\") (net {net}))\n", a.0, a.1, b.0, b.1)
}

fn lines(apart: f64) -> String {
    (0..4).map(|i| {
        let (y, by) = (10.0 + f64::from(i), 14.0 + apart * f64::from(i));
        track((10.0, y), (14.0, by), 3 + i as u32) + &track((14.0, by), (36.0, by), 3 + i as u32) + &track((36.0, by), (40.0, y), 3 + i as u32)
    }).collect()
}

#[test]
fn lines_of_a_bus_are_together_or_not() {
    let part = |apart| {
        let q = Quality::of(&board(&lines(apart)));
        assert_eq!(q.groups.len(), 1);
        assert_eq!(q.groups[0].nets.len(), 4);
        q.groups[0].together / q.groups[0].length
    };
    assert!(part(0.5) > 0.7, "{}", part(0.5));
    assert!(part(3.0) < 0.2, "{}", part(3.0));
}

#[test]
fn the_way_to_a_capacitor_is_measured_along_the_copper() {
    let ground = track((8.0, 9.0), (10.0, 9.0), 1);
    let short = Quality::of(&board(&(track((8.0, 8.0), (10.0, 8.0), 2) + &ground)));
    let of_u1 = |q: &Quality| q.loops.iter().find(|l| l.pin.part == 0).copied().unwrap();
    assert!((of_u1(&short).way.unwrap() - 2.0).abs() < 1e-6);
    assert!((of_u1(&short).to_ground.unwrap() - 2.0).abs() < 1e-6);
    assert_eq!(short.count(Fault::Capacitor), 0);
    // Along the brim, although the capacitor is right beside the pin.
    let around = [(8.0, 8.0), (8.0, 2.0), (48.0, 2.0), (48.0, 5.0), (10.0, 5.0), (10.0, 8.0)];
    let around: String = around.windows(2).map(|p| track(p[0], p[1], 2)).collect();
    let long = Quality::of(&board(&(around + &ground)));
    assert!((of_u1(&long).way.unwrap() - 90.0).abs() < 1e-6);
    assert_eq!(long.count(Fault::Capacitor), 1);
    // A track that ends in the middle of another one.
    let middle = track((8.0, 8.0), (8.0, 6.0), 2) + &track((4.0, 6.0), (20.0, 6.0), 2) + &track((10.0, 6.0), (10.0, 8.0), 2);
    let middle = Quality::of(&board(&(middle + &ground)));
    assert!((of_u1(&middle).way.unwrap() - 6.0).abs() < 1e-6);
}

#[test]
fn a_pair_as_far_apart_as_the_board_asks_for_is_together() {
    let text = |gap: f64| {
        let line = |net: &str, y: f64| format!("(footprint \"x:{net}\" (layer \"F.Cu\") (at 10 {y}) (pad \"1\" smd rect (at 0 0) (size 0.2 0.2) (layers \"F.Cu\") (net \"{net}\")) (pad \"2\" smd rect (at 20 0) (size 0.2 0.2) (layers \"F.Cu\") (net \"{net}\")))(segment
 (start 10 {y}) (end 30 {y}) (width 0.1) (layer \"F.Cu\") (net \"{net}\"))");
        format!("(kicad_pcb (version 20260710) (generator \"test\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)){}{})", line("USB_P", 10.0), line("USB_N", 10.1 + gap))
    };
    let part = |gap: f64, rules: Option<&str>| {
        let mut board = Board::parse(text(gap)).unwrap();
        board.beside.rules = rules.map(Into::into);
        let q = Quality::of(&board);
        assert_eq!(q.pairs.len(), 1);
        (100.0 * q.pairs[0].together / q.pairs[0].length).round()
    };
    let wide = "(version 1)(rule wide (constraint diff_pair_gap (min 0.1mm) (opt 0.305mm)))";
    assert_eq!((part(0.305, None), part(0.305, Some(wide)), part(0.5, Some(wide))), (0.0, 100.0, 0.0));
}
