//! What is left after milling, from the files alone.

use ecad_board::{Board, Layer, NetId};
use ecad_geom::{Pt, Rect, pt, round};
use ecad_mill::{How, Job, Side, job};
use ecad_poly::{Fit, PolySet};

fn board(parts: &str) -> Board {
    Board::parse(format!(
        "(kicad_pcb (version 20260710) (generator \"x\") (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))
          (gr_rect (start 100 100) (end 140 130) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\")) {parts})"
    ))
    .unwrap()
}

/// Where a file goes while the cutter is in the material, with the depth at the end of each move.
fn moves(text: &str) -> Vec<([f64; 3], [f64; 3], bool)> {
    let (mut at, mut out) = ([0.0, 0.0, 5.0], Vec::new());
    for line in text.lines() {
        let Some(fast) = line.strip_prefix("G").and_then(|l| l.split(' ').next()).and_then(|n| n.parse::<u32>().ok()).filter(|n| *n < 2).map(|n| n == 0) else { continue };
        let mut to = at;
        for word in line.split(' ').skip(1) {
            let v = word[1..].parse::<f64>().unwrap_or(0.0);
            match &word[..1] {
                "X" => to[0] = v,
                "Y" => to[1] = v,
                "Z" => to[2] = v,
                _ => {}
            }
        }
        // It never goes sideways in the material at full speed.
        assert!(!fast || at[2] > 0.0 || to[0..2] == at[0..2], "{line}");
        out.push((at, to, fast));
        at = to;
    }
    out
}

fn text<'a>(job: &'a Job, name: &str) -> &'a str {
    &job.files.iter().find(|f| f.name == name).unwrap_or_else(|| panic!("no {name}")).text
}

/// The pieces of copper that are left of a full sheet.
fn left(text: &str, cut: f64, is_back: bool) -> PolySet {
    let corners = [pt(100_000_000, 100_000_000), pt(140_000_000, 100_000_000), pt(140_000_000, 130_000_000), pt(100_000_000, 130_000_000)];
    let mut sheet: PolySet = corners.to_vec().into();
    let on_board = |p: [f64; 3]| {
        let x = if is_back { 140.0 - p[0] } else { 100.0 + p[0] };
        pt(round(x * 1e6), round((130.0 - p[1]) * 1e6))
    };
    let mut gone = PolySet::new();
    for (a, b, fast) in moves(text) {
        if !fast && b[2] < 0.0 && a[2] < 0.0 {
            gone.append(ecad_poly::oval(on_board(a), on_board(b), round(cut * 1e6), 2000, Fit::Inside));
        }
    }
    gone.simplify();
    sheet.subtract(&gone);
    sheet
}

/// A chip with narrow pads, tracks on both sides, a via, and a ground area on the back.
const PARTS: &str = r#"
  (footprint "x:soic" (layer "F.Cu") (at 115 115) (property "Reference" "U1" (at 0 0) (layer "F.Cu") (hide yes))
    (pad "1" smd rect (at -2.5 -0.64) (size 1.5 0.6) (layers "F.Cu") (net "A")) (pad "2" smd rect (at -2.5 0.64) (size 1.5 0.6) (layers "F.Cu") (net "B"))
    (pad "3" thru_hole circle (at 5 0) (size 2 2) (drill 1) (layers "*.Cu") (net "GND")) (pad "" np_thru_hole circle (at 12 8) (size 4 4) (drill 4) (layers "*.Cu")))
  (segment (start 112.5 114.36) (end 105 107) (width 0.3) (layer "F.Cu") (net "A"))
  (segment (start 112.5 115.64) (end 105 123) (width 0.3) (layer "F.Cu") (net "B"))
  (via (at 105 123) (size 1) (drill 0.5) (layers "F.Cu" "B.Cu") (net "B"))
  (segment (start 105 123) (end 105 128) (width 0.3) (layer "B.Cu") (net "B"))
  (zone (net "GND") (layer "B.Cu") (hatch edge 0.5) (connect_pads (clearance 0.3)) (min_thickness 0.2) (fill yes)
    (polygon (pts (xy 110 105) (xy 135 105) (xy 135 125) (xy 110 125)))
    (filled_polygon (layer "B.Cu") (pts (xy 110 105) (xy 135 105) (xy 135 125) (xy 110 125))))"#;

#[test]
fn each_net_is_whole_and_alone_after_milling() {
    let board = board(PARTS);
    let how = How::default();
    let job = job(&board, &how).unwrap();
    assert!(job.joined.is_empty(), "{:?}", job.joined);
    assert!(job.both && job.wires == 1);
    for (name, layer) in [("front", Layer::F_CU), ("back", Layer::B_CU)] {
        // A hair less than the cutter takes, as circles are cut in straight pieces.
        let left = left(text(&job, name), 0.2, layer == Layer::B_CU);
        let pads = board.footprints[0].pads.iter().filter(|p| p.net != NetId::NONE && p.layers.contains(layer)).map(|p| (p.position, p.net));
        let tracks = board.tracks.iter().filter(|t| t.layer == layer).flat_map(|t| [(t.start, t.net), (t.end, t.net)]);
        let vias = board.vias.iter().map(|v| (v.position, v.net));
        let places: Vec<(Pt, NetId)> = pads.chain(tracks).chain(vias).collect();
        let piece = |p: Pt| left.polygons.iter().position(|q| q.contains(p)).unwrap_or_else(|| panic!("the copper at {p:?} on the {name} is gone"));
        for (i, a) in places.iter().enumerate() {
            for b in &places[i + 1..] {
                assert_eq!(piece(a.0) == piece(b.0), a.1 == b.1, "{name}: {a:?} {b:?}");
            }
        }
        // The picture shows the same.
        let side = if layer == Layer::F_CU { Side::Front } else { Side::Back };
        let shown = ecad_mill::left(&board, side, &how);
        assert!((shown.area() / left.area() - 1.0).abs() < 0.002, "{} {}", shown.area(), left.area());
        // And nothing was taken from a pad.
        for p in board.footprints[0].pads.iter().filter(|p| p.net != NetId::NONE && p.layers.contains(layer) && p.drill.is_none()) {
            let (x, y) = (740_000, 290_000);
            assert!([pt(x, y), pt(-x, y), pt(x, -y), pt(-x, -y)].iter().all(|c| left.contains(p.position + *c)));
        }
    }
}

#[test]
fn holes_and_outline_are_where_they_belong() {
    let board = board(PARTS);
    let job = job(&board, &How::default()).unwrap();
    let names: Vec<&str> = job.files.iter().map(|f| f.name.as_str()).collect();
    // The hole of 4 mm is wider than any drill, and the one of 3 mm holds the pins for turning the board over.
    assert_eq!(names, ["front", "back", "drill-0.5", "drill-1", "drill-3", "outline"]);
    let down = |name: &str| -> Vec<[f64; 2]> { moves(text(&job, name)).iter().filter(|m| m.1[2] < -1.6).map(|m| [m.1[0], m.1[1]]).collect() };
    assert_eq!((down("drill-0.5"), down("drill-1")), (vec![[5.0, 7.0]], vec![[20.0, 15.0]]));
    assert_eq!(down("drill-3"), [[-6.0, 15.0], [46.0, 15.0]]);
    // The outline goes around outside, half of the cutter away.
    let all = moves(text(&job, "outline"));
    let deep: Vec<_> = all.iter().filter(|m| m.0[2] < -1.6 && m.1[2] < -1.6).collect();
    let around: Vec<Pt> = deep.iter().map(|m| pt(round(m.1[0] * 1e6), round(m.1[1] * 1e6))).collect();
    let r = Rect::of(around.iter().copied());
    assert_eq!((r.min, r.max), (pt(-1_000_000, -1_000_000), pt(41_000_000, 31_000_000)));
    // The hole in the board is done before the board comes loose.
    let is_hole = |m: &&([f64; 3], [f64; 3], bool)| (m.1[0] - 27.0).hypot(m.1[1] - 7.0) < 1.1;
    assert!(deep.iter().position(|m| is_hole(m)).unwrap() < deep.iter().position(|m| !is_hole(m)).unwrap());
    // Four bridges of 0.6 mm hold it.
    let held: f64 = all.iter().filter(|m| (m.1[2] + 1.0).abs() < 1e-6 && (m.0[2] + 1.0).abs() < 1e-6).map(|m| (m.1[0] - m.0[0]).hypot(m.1[1] - m.0[1])).sum();
    assert!((held / 20.0 - held.div_euclid(20.0)).abs() < 0.01 && held > 19.0, "{held}");
}

#[test]
fn what_the_cutter_cannot_part_is_told() {
    let close = PARTS.replace("-2.5 0.64) (size 1.5 0.6)", "-2.5 0.08) (size 1.5 0.6)");
    let found = job(&board(&close), &How::default()).unwrap().joined;
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].nets.join(" "), found[0].gap), ("A B".to_owned(), 120_000));
    assert!(job(&board(&close), &How { cut: 100_000, ..How::default() }).unwrap().joined.is_empty());
    assert!(job(&Board::parse("(kicad_pcb (version 20260710) (generator \"x\"))").unwrap(), &How::default()).is_none());
}
