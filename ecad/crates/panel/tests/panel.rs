//! Copies of a board on one sheet.

use ecad_board::{BLANK, Board, Layer};
use ecad_geom::{MM, Nm};
use ecad_panel::{Cut, Design, Panel, Wish, mixed, panel, settings};
use ecad_shape::closed::board_area;
use std::collections::HashSet;

/// Two pads and a track between them on an outline, and `more`.
fn board(edge: &str, more: &str) -> Board {
    let body = format!(
        r#"(net 1 "VCC") (net 2 "GND") {edge}
        (footprint "x:pin" (layer "F.Cu") (uuid "a") (at 10 10) (attr through_hole)
          (property "Reference" "J1" (at 0 -3 0) (layer "F.SilkS") (uuid "a1") (effects (font (size 1 1) (thickness 0.15))))
          (pad "1" thru_hole circle (at 0 0) (size 2 2) (drill 1) (layers "*.Cu") (net 1 "VCC") (uuid "a2")))
        (footprint "x:pin" (layer "F.Cu") (uuid "b") (at 30 10) (attr through_hole)
          (property "Reference" "J2" (at 0 -3 0) (layer "F.SilkS") (uuid "b1") (effects (font (size 1 1) (thickness 0.15))))
          (pad "1" thru_hole circle (at 0 0) (size 2 2) (drill 1) (layers "*.Cu") (net 1 "VCC") (uuid "b2")))
        (segment (start 10 10) (end 30 10) (width 0.5) (layer "F.Cu") (net 1) (uuid "t"))
        {more})"#
    );
    Board::parse(BLANK.trim_end().strip_suffix(')').unwrap().to_owned() + &body).unwrap()
}

const BOX: &str = r#"(gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts") (uuid "e"))"#;

fn is_whole(p: &Panel) {
    let area = board_area(&p.board, 5_000);
    assert!(area.is_good, "{:?}", area.faults);
    assert_eq!(area.area.polygons.len(), 1, "all hangs together");
    let (w, h) = area.area.bounds().size();
    assert_eq!((w, h), (i64::from(p.plan.size().x), i64::from(p.plan.size().y)));
}

#[test]
fn a_plain_board_gets_grooves_and_strips() {
    let p = panel(&board(BOX, ""), &Wish::default()).unwrap();
    assert_eq!((p.plan.across, p.plan.down, p.plan.cut), (2, 5, Cut::Score));
    assert_eq!((p.plan.size().x, p.plan.size().y), (80 * MM + 10 * MM, 100 * MM));
    is_whole(&p);
    // Between the boards, and between them and the strips along the longer sides.
    assert_eq!(p.plan.scores.len(), 3 + 4);
    for [a, b] in &p.plan.scores {
        let b_ = p.plan.bounds;
        let is_across = a.x == b_.min.x && b.x == b_.max.x || a.y == b_.min.y && b.y == b_.max.y;
        assert!(is_across, "grooves go from edge to edge");
    }
    assert_eq!((p.plan.marks.len(), p.plan.pins.len()), (3, 4));

    // For the factory they lie on the layer of the edge, in the file on that of comments.
    let on = |b: &Board, l: Layer| b.shapes.iter().filter(|s| s.layers.contains(l)).count();
    assert_eq!((on(&p.board, Layer::CMTS), on(&p.board, Layer::EDGE)), (7, 1));
    let milled = ecad_panel::for_the_mill(&p.board).unwrap();
    assert_eq!((on(&milled, Layer::CMTS), on(&milled, Layer::EDGE)), (0, 8));
    assert!(ecad_panel::for_the_mill(&board(BOX, "")).is_none());
}

#[test]
fn copies_have_names_and_nets_of_their_own_but_the_same_print() {
    let b = board(BOX, "");
    let p = panel(&b, &Wish { across: Some(2), down: Some(1), ..Wish::default() }).unwrap();
    let names: HashSet<&str> = p.board.footprints.iter().map(|f| f.reference()).collect();
    for name in ["1-J1", "1-J2", "2-J1", "2-J2"] {
        assert!(names.contains(name), "{names:?}");
    }
    let printed = |b: &Board, f: usize| {
        let of = &b.footprints[f];
        let t = of.texts.iter().find(|t| t.visible && t.layer == Layer::F_SILK).unwrap();
        (t.text.clone(), t.position, t.size)
    };
    assert_eq!(printed(&p.board, 0), printed(&b, 0));
    assert_eq!(p.board.tracks.len(), 2);
    let nets: Vec<&str> = p.board.tracks.iter().map(|t| p.board.nets[t.net.0 as usize].as_str()).collect();
    assert_eq!(nets, ["1-VCC", "2-VCC"]);
    let by = p.board.tracks[1].start - p.board.tracks[0].start;
    assert_eq!(by, p.plan.copies[1].by);
    assert!(!p.board.nets.iter().any(|n| n == "VCC"), "{:?}", p.board.nets);
    // It can be saved and read again.
    let again = Board::parse(p.board.doc.write(ecad_sexpr::Style::Normal)).unwrap();
    assert_eq!(again.footprints.len(), p.board.footprints.len());
    let ids: HashSet<String> = again.footprints.iter().filter_map(|f| ecad_edit::id(&again.doc, f.node)).collect();
    assert_eq!(ids.len(), again.footprints.len(), "no two things have the same id");
}

#[test]
fn a_round_board_hangs_on_bridges() {
    let round = r#"(gr_circle (center 20 10) (end 20 30) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts") (uuid "e"))"#;
    let p = panel(&board(round, ""), &Wish::default()).unwrap();
    assert_eq!(p.plan.cut, Cut::Tabs);
    assert!(p.says[1].contains("not a plain rectangle"), "{:?}", p.says);
    is_whole(&p);
    assert!(p.plan.tabs.iter().all(|t| t.holes.len() == 5 || t.holes.len() == 10));
    // The boards themselves lose nothing.
    let one = board_area(&board(round, ""), 5_000).area.area();
    for by in p.plan.copies.iter().map(|c| c.by) {
        let mut own = board_area(&board(round, ""), 5_000).area;
        own.shift(by);
        own.intersect(&p.plan.sheet);
        assert!((own.area() / one - 1.0).abs() < 1e-3);
    }
}

#[test]
fn bridges_keep_away_from_parts_and_copper() {
    // A plug that stands out over the right edge by 3 mm.
    let plug = r#"(footprint "x:plug" (layer "F.Cu") (uuid "p") (at 38 10)
        (fp_rect (start -4 -4) (end 5 4) (stroke (width 0.1) (type solid)) (fill none) (layer "F.Fab") (uuid "p1"))
        (pad "1" smd rect (at -3 0) (size 1 1) (layers "F.Cu") (uuid "p2")))"#;
    let p = panel(&board(BOX, plug), &Wish { across: Some(2), down: Some(2), ..Wish::default() }).unwrap();
    assert_eq!(p.plan.cut, Cut::Tabs);
    is_whole(&p);
    let gap = p.plan.copies[1].by.x - 40 * MM;
    assert_eq!(gap, 4 * MM, "3 mm of the plug and 1 mm of air");
    assert!(p.says.iter().any(|s| s.contains("stand out")), "{:?}", p.says);
    for t in p.plan.tabs.iter().filter(|t| t.from.y == t.to.y && t.from.x > 0) {
        let y = t.from.y.rem_euclid(p.plan.copies[2].by.y);
        assert!(!(4 * MM..16 * MM).contains(&y), "a bridge lies below the plug at {y}");
    }
}

#[test]
fn what_a_person_wants_counts() {
    let b = board(BOX, "");
    let wish = Wish { across: Some(3), down: Some(1), cut: Some(Cut::Tabs), rails: Some(false) };
    let p = panel(&b, &wish).unwrap();
    assert_eq!((p.plan.across, p.plan.down, p.plan.cut, p.plan.has_rails), (3, 1, Cut::Tabs, false));
    assert_eq!((p.plan.marks.len(), p.plan.pins.len()), (0, 0));
    assert_eq!(p.plan.size().x, 3 * 40 * MM + 2 * 2 * MM);
    is_whole(&p);

    // One board alone, only for the strips.
    let one = panel(&b, &Wish { across: Some(1), down: Some(1), ..Wish::default() }).unwrap();
    assert_eq!(one.plan.count(), 1);
    is_whole(&one);

    assert!(panel(&b, &Wish { across: Some(1000), down: Some(1000), ..Wish::default() }).is_err());
    assert!(panel(&board("", ""), &Wish::default()).unwrap_err().contains("outline"));
}

#[test]
fn holes_in_the_board_stay_open() {
    let hole = r#"(gr_circle (center 20 15) (end 20 16) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts") (uuid "h"))"#;
    for cut in [Cut::Score, Cut::Tabs] {
        let p = panel(&board(BOX, hole), &Wish { cut: Some(cut), ..Wish::default() }).unwrap();
        is_whole(&p);
        let small = |r: &&ecad_poly::Ring| ecad_poly::ring_area(r).abs() < 4.0 * f64::from(MM as Nm).powi(2);
        assert_eq!(p.plan.sheet.rings().filter(small).count(), p.plan.count(), "{cut:?}");
    }
}

#[test]
fn rules_for_a_net_hold_on_each_copy() {
    let text = r#"{ "net_settings": { "classes": [{ "name": "Default" }],
        "netclass_patterns": [{ "netclass": "Wide", "pattern": "+5V" }],
        "netclass_assignments": { "GND": ["Wide"] } }, "mine": 1 }"#;
    let now: serde_json::Value = serde_json::from_str(&settings(&[("", Some(text), vec![1, 2])]).unwrap()).unwrap();
    let patterns = now["net_settings"]["netclass_patterns"].as_array().unwrap();
    let patterns: Vec<&str> = patterns.iter().map(|p| p["pattern"].as_str().unwrap()).collect();
    assert_eq!(patterns, ["1-+5V", "2-+5V"]);
    assert_eq!(now["net_settings"]["netclass_assignments"]["2-GND"][0], "Wide");
    assert_eq!(now["mine"], 1);
}

#[test]
fn boards_with_rules_of_their_own_keep_them() {
    let a = r#"{ "board": { "design_settings": { "rules": { "min_clearance": 0.2, "min_track_width": 0.1 } } },
        "net_settings": { "classes": [{ "name": "Default", "clearance": 0.2 }] } }"#;
    let b = r#"{ "board": { "design_settings": { "rules": { "min_clearance": 0.1, "min_track_width": 0.3 } } },
        "net_settings": { "classes": [{ "name": "Default", "clearance": 0.1 }, { "name": "Wide", "priority": 0 }],
        "netclass_patterns": [{ "netclass": "Wide", "pattern": "+5V" }] } }"#;
    let text = settings(&[("main", Some(a), vec![1]), ("small", Some(b), vec![2, 3])]).unwrap();
    let now = read(&text);
    assert_eq!(now["board"]["design_settings"]["rules"]["min_clearance"], 0.1);
    assert_eq!(now["board"]["design_settings"]["rules"]["min_track_width"], 0.1);
    let names: Vec<&str> = now["net_settings"]["classes"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Default", "main Default", "small Default", "small Wide"]);
    assert_eq!(now["net_settings"]["classes"][0]["clearance"], 0.1, "for pads without a net");
    let patterns = now["net_settings"]["netclass_patterns"].as_array().unwrap();
    let patterns: Vec<[&str; 2]> = patterns.iter().map(|p| ["netclass", "pattern"].map(|k| p[k].as_str().unwrap())).collect();
    assert_eq!(patterns, [["main Default", "1-*"], ["small Wide", "2-+5V"], ["small Wide", "3-+5V"], ["small Default", "2-*"], ["small Default", "3-*"]]);
}

fn read(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn rectangle(w: i32, h: i32) -> Board {
    let edge = format!(
        r#"(net 1 "VCC") (gr_rect (start 100 50) (end {} {}) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts") (uuid "e"))
        (footprint "x:pin" (layer "F.Cu") (uuid "a") (at {} 60 30) (attr smd)
          (property "Reference" "R1" (at 0 -3 0) (layer "F.SilkS") (uuid "a1") (effects (font (size 1 1) (thickness 0.15))))
          (pad "1" smd rect (at 0 0 30) (size 2 1) (layers "F.Cu") (net 1 "VCC") (uuid "a2"))))"#,
        100 + w,
        50 + h,
        100 + w - 5
    );
    Board::parse(BLANK.trim_end().strip_suffix(')').unwrap().to_owned() + &edge).unwrap()
}

/// Nothing lies on something else, and each board has the edge it had.
fn all_are_whole(p: &Panel, of: &[&Board]) {
    is_whole(p);
    let mut seen: Vec<ecad_poly::PolySet> = Vec::new();
    for c in &p.plan.copies {
        let mut one = board_area(of[c.design], 5_000).area;
        if c.is_turned {
            one.map(|p| ecad_geom::pt(p.y, -p.x));
        }
        one.shift(c.by);
        let area = one.area();
        for other in &seen {
            let mut both = one.clone();
            both.intersect(other);
            assert!(both.area() < 1e6, "two boards lie on each other");
        }
        let mut left = one.clone();
        left.intersect(&p.plan.sheet);
        assert!((left.area() / area - 1.0).abs() < 1e-3, "a board has lost a part");
        seen.push(one);
    }
}

#[test]
fn different_boards_lie_on_one_sheet() {
    let (a, b, c) = (rectangle(60, 40), rectangle(25, 18), board(BOX, ""));
    let round = r#"(gr_circle (center 20 10) (end 20 25) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts") (uuid "e"))"#;
    let d = board(round, "");
    let named = [("main", &a), ("sensor", &b), ("keys", &c), ("dial", &d)];
    let designs: Vec<Design> = named.iter().map(|(n, b)| Design::new(b, n)).collect();
    let p = mixed(&designs, &Wish::default()).unwrap();
    all_are_whole(&p, &[&a, &b, &c, &d]);
    assert_eq!(p.plan.cut, Cut::Tabs);
    assert!(p.says.iter().any(|s| s.contains("1 × main, 1 × sensor, 1 × keys, 1 × dial")), "{:?}", p.says);
    assert!(p.says.iter().any(|s| s.contains("4 designs")), "{:?}", p.says);
    // Pads lie on their boards also where these were turned.
    for (f, c) in p.board.footprints.iter().zip(&p.plan.copies) {
        assert!(f.reference().is_empty() || p.plan.sheet.contains(f.pads[0].position), "{c:?}");
    }
    // So many of each as somebody wants.
    let counted = [Design { count: Some(3), ..designs[1] }, Design { count: Some(2), ..designs[2] }];
    let p = mixed(&counted, &Wish::default()).unwrap();
    assert_eq!(p.plan.copies.iter().filter(|c| c.design == 0).count(), 3);
    assert_eq!(p.plan.count(), 5);
    all_are_whole(&p, &[&b, &c]);
}

#[test]
fn boards_as_high_as_each_other_get_grooves() {
    let (a, b) = (rectangle(50, 40), rectangle(30, 40));
    let designs = [Design { count: Some(2), ..Design::new(&a, "a") }, Design { count: Some(2), ..Design::new(&b, "b") }];
    let p = mixed(&designs, &Wish { cut: Some(Cut::Score), ..Wish::default() }).unwrap();
    all_are_whole(&p, &[&a, &b]);
    assert_eq!((p.plan.cut, p.plan.tabs.len()), (Cut::Score, 0));
    assert!(p.plan.scores.len() >= 3);
    for [a, b] in &p.plan.scores {
        for c in &p.plan.copies {
            // None goes through a board.
            let mut one = board_area(designs[c.design].board, 5_000).area;
            if c.is_turned {
                one.map(|p| ecad_geom::pt(p.y, -p.x));
            }
            one.shift(c.by);
            let r = one.bounds();
            let is_through = if a.x == b.x { a.x > r.min.x && a.x < r.max.x } else { a.y > r.min.y && a.y < r.max.y };
            assert!(!is_through);
        }
    }
    let third = rectangle(33, 27);
    let odd = [Design::new(&a, "a"), Design { turned: Some(true), ..Design::new(&b, "b") }, Design::new(&third, "c")];
    let why = mixed(&odd, &Wish { cut: Some(Cut::Score), ..Wish::default() }).unwrap_err();
    assert!(why.contains("Bridges hold any boards"), "{why:?}");
}

#[test]
fn a_sheet_that_nobody_cuts_has_lines_to_saw_along() {
    let (a, b) = (rectangle(50, 40), board(BOX, ""));
    let uncut = Wish { cut: Some(Cut::Uncut), ..Wish::default() };
    for p in [mixed(&[Design::new(&a, "a"), Design::new(&b, "b")], &uncut).unwrap(), panel(&b, &uncut).unwrap()] {
        is_whole(&p);
        assert_eq!((p.plan.tabs.len(), p.plan.scores.len(), p.plan.marks.len()), (0, 0, 0));
        assert_eq!(p.plan.lines.len(), p.plan.count());
        assert_eq!(p.board.shapes.iter().filter(|s| s.layers.contains(Layer::F_SILK)).count(), p.plan.count());
    }
}

#[test]
fn what_a_sheet_can_not_give_to_both_is_told() {
    let (a, mut b) = (rectangle(50, 40), rectangle(30, 20));
    b.thickness = MM;
    let p = mixed(&[Design::new(&a, "main"), Design::new(&b, "thin")], &Wish::default()).unwrap();
    assert!(p.says.iter().any(|s| s.contains("thin is 1 mm thick")), "{:?}", p.says);
}

#[test]
fn files_in_a_board_are_on_the_sheet_once() {
    let more = "(embedded_fonts yes) (embedded_files (file (name \"a.ttf\") (type font)))";
    let p = panel(&board(BOX, more), &Wish::default()).unwrap();
    let doc = &p.board.doc;
    for name in ["embedded_fonts", "embedded_files"] {
        let all: Vec<_> = doc.find_all(doc.root(), name).collect();
        assert_eq!(all.len(), 1);
        assert!(doc.find(all[0], "uuid").is_none(), "it is no item");
    }
}

/// KiCad takes the angles of pads from the footprint while it reads, and older versions draw areas with a line around them.
#[test]
fn a_board_of_a_newer_version_is_read_right() {
    let a = rectangle(50, 40);
    let zone = r#"(zone (net "VCC") (layer "F.Cu") (uuid "z") (hatch edge 0.5) (connect_pads (clearance 0.5)) (min_thickness 0.3) (fill yes)
        (polygon (pts (xy 1 1) (xy 5 1) (xy 5 5))) (filled_polygon (layer "F.Cu") (pts (xy 1 1) (xy 5 1) (xy 5 5))))"#;
    let text = board(BOX, zone).doc.write(ecad_sexpr::Style::Normal);
    let version = |b: &Board, new: &str| Board::parse(b.doc.write(ecad_sexpr::Style::Normal).replacen(&format!("(version {})", b.version), &format!("(version {new})"), 1)).unwrap();
    let a = version(&a, "20241229");
    let b = version(&Board::parse(text).unwrap(), "20260206");
    let p = mixed(&[Design { count: Some(2), ..Design::new(&a, "a") }, Design::new(&b, "b")], &Wish::default()).unwrap();
    assert_eq!(p.board.version, 20241229);
    let doc = &p.board.doc;
    for f in &p.board.footprints {
        let place = |name: &str| doc.args(f.node).position(|n| doc.head(n) == Some(name)).unwrap();
        assert!(place("at") < place("pad"), "{}", f.reference());
    }
    assert_eq!((p.board.zones.len(), p.board.zones[0].fill_pen), (1, 0));
}

#[test]
fn a_board_can_be_turned() {
    let a = rectangle(50, 20);
    let p = mixed(&[Design { turned: Some(true), count: Some(3), ..Design::new(&a, "a") }], &Wish::default()).unwrap();
    all_are_whole(&p, &[&a]);
    assert!(p.plan.copies.iter().all(|c| c.is_turned));
    for f in p.board.footprints.iter().filter(|f| f.reference().ends_with("R1")) {
        assert!(p.plan.sheet.contains(f.pads[0].position));
        assert_eq!(f.transform.rotate, ecad_geom::Angle(120.0));
    }
}
