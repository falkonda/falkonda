//! The file for repairs, read again as OpenBoardView reads it.

use ecad_board::Board;
use ecad_fab::board_view;

struct Pin {
    at: [i64; 2],
    net: String,
    side: u32,
}

/// Name, corners and pins of each part, with all counts checked and all from the front with y upwards.
fn read(text: &str) -> ([i64; 2], Vec<(String, [i64; 4], u32, Vec<Pin>)>) {
    let mut blocks: Vec<(&str, Vec<i64>, Vec<Vec<&str>>)> = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match line.split_once(": ") {
            Some((name, rest)) => blocks.push((name, rest.split(' ').map(|n| n.parse().unwrap()).collect(), Vec::new())),
            None => blocks.last_mut().iter_mut().for_each(|b| b.2.push(line.split(' ').collect())),
        }
    }
    assert!(blocks.iter().all(|b| b.1[0] as usize == b.2.len()), "the counts");
    assert_eq!(blocks.iter().map(|b| b.0).collect::<Vec<_>>(), ["BRDOUT", "NETS", "PARTS", "PINS", "NAILS"]);
    let most = [blocks[0].1[1], blocks[0].1[2]];
    let number = |w: &str| w.parse::<i64>().unwrap();
    assert!(blocks[0].2.iter().all(|p| (0..=most[0]).contains(&number(p[0])) && (0..=most[1]).contains(&number(p[1]))));
    let (nets, parts, pins) = (&blocks[1].2, &blocks[2].2, &blocks[3].2);
    let side = |w: &str| w.parse::<u32>().unwrap();
    let part = |(i, p): (usize, &Vec<&str>)| {
        let to = parts.get(i + 1).map_or(pins.len(), |n| n[5].parse().unwrap());
        let up = |v: &str, is_turned: bool| if is_turned { most[1] - number(v) } else { number(v) };
        let is_back = side(p[6]) == 2;
        let all = pins[p[5].parse().unwrap()..to].iter().map(|w| Pin {
            at: [number(w[0]), up(w[1], side(w[3]) != 1)],
            net: nets.iter().find(|n| n[0] == w[2]).map_or(String::new(), |n| n[1].to_owned()),
            side: side(w[3]),
        });
        (p[0].to_owned(), [number(p[1]), up(p[2], is_back), number(p[3]), up(p[4], is_back)], side(p[6]), all.collect())
    };
    (most, parts.iter().enumerate().map(part).collect())
}

#[test]
fn parts_pins_and_nets_are_where_they_are_on_the_board() {
    let part = |name: &str, layer: &str, at: &str, pads: &str| {
        format!("(footprint \"x:y\" (layer \"{layer}\") (at {at}) (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.SilkS\")) {pads})")
    };
    let smd = |n: &str, x: f64, layer: &str, net: &str| format!("(pad \"{n}\" smd rect (at {x} 0) (size 1 1) (layers \"{layer}\") {net})");
    let parts = [
        // Its pads are not in the order of their numbers.
        part("U 1", "F.Cu", "110 110", &[smd("10", 2.54, "F.Cu", "(net \"GND\")"), smd("2", 0.0, "F.Cu", "(net \"A B\")"), smd("1", -2.54, "F.Cu", "")].concat()),
        part("R2", "B.Cu", "120 105", &[smd("1", -1.27, "B.Cu", "(net \"GND\")"), smd("2", 1.27, "B.Cu", "(net \"A B\")")].concat()),
        part("J3", "F.Cu", "115 118", "(pad \"1\" thru_hole circle (at 0 0) (size 2 2) (drill 1) (layers \"*.Cu\") (net \"GND\")) (pad \"\" np_thru_hole circle (at 2 0) (size 2 2) (drill 2) (layers \"*.Cu\"))"),
        part("LOGO", "F.Cu", "110 110", ""),
    ]
    .concat();
    let text = format!(
        "(kicad_pcb (version 20260710) (generator \"x\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (25 \"Edge.Cuts\" user))
          (gr_rect (start 100 100) (end 125.4 120.32) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\")) {parts})"
    );
    let (view, count) = board_view(&Board::parse(&text).unwrap());
    let (most, parts) = read(&view);
    assert_eq!((count, most), (3, [1000, 800]));
    let names: Vec<(&str, u32)> = parts.iter().map(|p| (p.0.as_str(), p.2)).collect();
    assert_eq!(names, [("U_1", 1), ("R2", 2), ("J3", 1)]);
    let pins = |i: usize| parts[i].3.iter().map(|p| (p.at, p.net.as_str(), p.side)).collect::<Vec<_>>();
    assert_eq!(pins(0), [([294, 406], "", 1), ([394, 406], "A_B", 1), ([494, 406], "GND", 1)]);
    assert_eq!(parts[0].1, [294, 406, 494, 406]);
    // It lies on the back, and still everything is where one sees it from the front.
    assert_eq!(pins(1).iter().map(|p| p.0[1]).collect::<Vec<_>>(), [603, 603]);
    assert!(pins(1).iter().all(|p| p.2 == 2) && parts[1].1[1] == 603);
    assert_eq!(pins(2), [([591, 91], "GND", 0)]);
}

#[test]
fn a_board_without_an_outline_has_one_round_its_parts() {
    let text = "(kicad_pcb (version 20260710) (generator \"x\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))
      (footprint \"x:y\" (layer \"F.Cu\") (at 50 50) (property \"Reference\" \"R1\" (at 0 0) (layer \"F.Cu\"))
        (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\")) (pad \"2\" smd rect (at 3 0) (size 1 1) (layers \"F.Cu\"))))";
    let (most, parts) = read(&board_view(&Board::parse(text).unwrap()).0);
    assert_eq!(most, [276, 157]);
    assert_eq!(parts[0].3[0].at, [79, 78]);
    read(&board_view(&Board::parse("(kicad_pcb (version 20260710) (generator \"x\"))").unwrap()).0);
}
