//! Drawings as other programs write them, and what they become in a sketch.
use app_bring::{Corner, Dark, Drawing, Grey, Kind, Shape, Way, outlines, read};
use app_sketch::{Entity, Point2, Sketch};
use std::f64::consts::PI;

fn way(d: &Drawing) -> Way { Way { at: Corner::File, ..Way::new(d) } }
fn sketch(d: &Drawing, w: &Way) -> (Sketch, app_bring::Put) { let mut s = Sketch::default(); let p = d.put(&mut s, w).unwrap(); (s, p) }
fn dxf(head: &str, items: &str) -> Drawing { read(Kind::Dxf, format!("0\nSECTION\n2\nHEADER\n{head}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{items}0\nENDSEC\n0\nEOF\n").as_bytes()).unwrap() }
fn svg(text: &str) -> Drawing { read(Kind::Svg, text.as_bytes()).unwrap() }
fn near(a: f64, b: f64, t: f64) { assert!((a - b).abs() <= t, "{a} is not {b}"); }
fn areas(s: &Sketch) -> Vec<f64> { s.regions().list.iter().map(|r| r.area).collect() }

const PLATE: &str = "0\nLWPOLYLINE\n8\nCUT\n90\n8\n70\n1\n10\n5\n20\n0\n10\n95\n20\n0\n42\n0.414213562373095\n10\n100\n20\n5\n10\n100\n20\n45\n42\n0.414213562373095\n10\n95\n20\n50\n10\n5\n20\n50\n42\n0.414213562373095\n10\n0\n20\n45\n10\n0\n20\n5\n42\n0.414213562373095\n0\nCIRCLE\n8\nHOLES\n10\n20\n20\n25\n40\n4\n0\nLINE\n8\nMID\n6\nCENTER\n10\n-10\n20\n25\n11\n110\n21\n25\n";

#[test]
fn a_plate_from_a_dxf_file_is_exact() {
    let d = dxf("9\n$INSUNITS\n70\n4\n", PLATE);
    assert_eq!(d.unit, Some(1.0));
    assert_eq!(d.layers.iter().map(|l| (l.name.english(), l.count)).collect::<Vec<_>>(), [("CUT", 8), ("HOLES", 1), ("MID", 1)]);
    let (s, p) = sketch(&d, &way(&d));
    assert_eq!((p.doubles, p.tiny, p.lost), (0, 0, 0));
    assert!(p.rules >= 12, "{p:?}");
    let a = areas(&s);
    let hole = PI * 16.0;
    near(a[0], 5000.0 - (4.0 - PI) * 25.0 - hole, 1e-6);
    near(a[1], hole, 1e-9);
    // the centre line is a helper
    assert_eq!(s.entities().iter().filter(|e| e.help).count(), 1);
    // inches
    let d = dxf("9\n$INSUNITS\n70\n1\n", PLATE);
    near(areas(&sketch(&d, &way(&d)).0)[1], hole * 25.4 * 25.4, 1e-6);
    // without a layer
    let mut w = way(&d);
    w.on[1] = false;
    assert_eq!(sketch(&d, &w).0.regions().list.len(), 1);
}

#[test]
fn it_can_be_put_anywhere() {
    let d = dxf("", PLATE);
    let mut w = Way { scale: 2.0, at: Corner::Middle, turn: 90.0, ..way(&d) };
    w.on[2] = false;
    let (s, _) = sketch(&d, &w);
    let (a, b) = s.regions().list.iter().map(|r| r.outline.sides.iter().map(|s| &s.piece).fold((Point2::new(9e9, 9e9), Point2::new(-9e9, -9e9)), |m, g| { let b = g.bounds(); (m.0.min(b.0), m.1.max(b.1)) })).next().unwrap();
    near(a.x, -50.0, 1e-9); near(a.y, -100.0, 1e-9); near(b.x, 50.0, 1e-9); near(b.y, 100.0, 1e-9);
}

#[test]
fn doubles_go_and_near_ends_join() {
    let d = dxf("", "0\nLINE\n10\n0\n20\n0\n11\n10\n21\n0\n0\nLINE\n10\n10\n20\n0\n11\n0\n21\n0\n0\nLINE\n10\n10.004\n20\n0\n11\n10\n21\n10\n0\nLINE\n10\n10\n20\n10.003\n11\n0\n21\n0.002\n0\nLINE\n10\n3\n20\n3\n11\n3.0001\n21\n3\n");
    let (s, p) = sketch(&d, &way(&d));
    assert_eq!((p.doubles, p.tiny, p.ents.len()), (1, 1, 3));
    assert_eq!(s.regions().list.len(), 1);
}

#[test]
fn blocks_mirrored_stretched_and_in_rows() {
    let t = "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nB\n10\n1\n20\n0\n0\nARC\n8\n0\n10\n1\n20\n0\n40\n2\n50\n0\n51\n90\n0\nCIRCLE\n8\n0\n10\n1\n20\n0\n40\n1\n0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nINSERT\n8\nX\n2\nB\n10\n100\n20\n0\n41\n-1\n42\n1\n70\n3\n71\n2\n44\n10\n45\n20\n0\nINSERT\n8\nY\n2\nB\n10\n0\n20\n0\n41\n2\n42\n1\n50\n30\n0\nENDSEC\n0\nEOF\n";
    let d = read(Kind::Dxf, t.as_bytes()).unwrap();
    assert_eq!(d.lines.len(), 14);
    let arcs: Vec<_> = d.lines.iter().filter_map(|l| if let Shape::Arc { c, r, a, b } = &l.shape { Some((*c, *r, *a, *b)) } else { None }).collect();
    assert_eq!(arcs.len(), 6);
    // mirrored: from the top to the left
    assert!(arcs.iter().any(|(c, r, a, b)| c.dist(Point2::new(100.0, 0.0)) < 1e-9 && (r - 2.0).abs() < 1e-9 && a.dist(Point2::new(100.0, 2.0)) < 1e-9 && b.dist(Point2::new(98.0, 0.0)) < 1e-9), "{arcs:?}");
    assert_eq!(d.lines.iter().filter(|l| matches!(l.shape, Shape::Ellipse { .. })).count(), 2);
    assert!(d.layers.iter().any(|l| l.name == "Y"));
}

#[test]
fn splines_and_ellipses_stay_exact() {
    // three quarters of an ellipse, and a circle as a spline with weights
    let w = 0.5f64.sqrt();
    let mut t = "0\nELLIPSE\n10\n0\n20\n0\n11\n10\n21\n0\n40\n0.5\n41\n0\n42\n4.71238898038469\n0\nSPLINE\n70\n8\n71\n2\n".to_string();
    for k in [0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 4] { t += &format!("40\n{k}\n"); }
    for (i, (x, y)) in [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1), (1, 0)].into_iter().enumerate() { t += &format!("41\n{}\n10\n{}\n20\n{}\n", if i % 2 == 1 { w } else { 1.0 }, 50 + 5 * x, 5 * y); }
    let d = dxf("", &t);
    assert!(matches!(d.lines[0].shape, Shape::Ellipse { .. }));
    let Shape::Circle { c, r } = d.lines[1].shape else { panic!("{:?}", d.lines[1]) };
    assert!(c.dist(Point2::new(50.0, 0.0)) < 1e-9 && (r - 5.0).abs() < 1e-9);
    // a free one goes into the sketch pole by pole
    let d = dxf("", "0\nSPLINE\n70\n8\n71\n3\n40\n0\n40\n0\n40\n0\n40\n0\n40\n1\n40\n2\n40\n2\n40\n2\n40\n2\n10\n0\n20\n0\n10\n5\n20\n9\n10\n10\n20\n-9\n10\n15\n20\n9\n10\n20\n20\n0\n");
    let (s, p) = sketch(&d, &way(&d));
    assert_eq!((p.lost, p.ents.len()), (0, 1));
    assert!(s.point(s.entity(p.ents[0]).unwrap().ends().unwrap()[1]).unwrap().dist(Point2::new(20.0, 0.0)) < 1e-9);
}

#[test]
fn svg_with_sizes_groups_and_turns() {
    let d = svg(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" width="100mm" height="50mm" viewBox="0 0 200 100">
        <style>.cut{fill:none;stroke:red}.no{display:none}</style>
        <g inkscape:groupmode="layer" inkscape:label="Outline"><rect class="cut" x="0" y="0" width="200" height="100" rx="20"/></g>
        <g inkscape:groupmode="layer" inkscape:label="Holes" transform="translate(50 50)"><circle r="10"/><circle cx="100" r="10" class="no"/><g transform="rotate(90) scale(2 1)"><rect x="-2" y="-60" width="4" height="8"/></g></g>
    </svg>"#);
    assert_eq!(d.layers.iter().map(|l| l.name.english()).collect::<Vec<_>>(), ["Outline", "Holes"]);
    let (s, p) = sketch(&d, &way(&d));
    assert_eq!((p.lost, p.doubles), (0, 0));
    let a = areas(&s);
    assert_eq!(a.len(), 3);
    near(a[1], PI * 25.0, 1e-6);
    near(a[2], 16.0, 1e-6);
    near(a[0] + a[1] + a[2], 5000.0 - (4.0 - PI) * 100.0, 1e-6);
    // up is up: the hole is in the middle of the height
    assert!(s.entities().iter().any(|e| matches!(e.what, Entity::Circle { c, .. } if s.point(c).unwrap().dist(Point2::new(25.0, 25.0)) < 1e-9)));
}

#[test]
fn circles_of_bezier_curves_become_circles() {
    let k = 0.5522847498;
    let (x, y, r) = (30.0, 40.0, 10.0);
    let c = |a: f64, b: f64| format!("{} {}", x + a * r, y + b * r);
    let path = format!("M{}C{},{},{}C{},{},{}C{},{},{}C{},{},{}z", c(1.0, 0.0), c(1.0, k), c(k, 1.0), c(0.0, 1.0), c(-k, 1.0), c(-1.0, k), c(-1.0, 0.0), c(-1.0, -k), c(-k, -1.0), c(0.0, -1.0), c(k, -1.0), c(1.0, -k), c(1.0, 0.0));
    let d = svg(&format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><path d="{path}"/><path transform="scale(1 .5)" d="{path}"/></svg>"#));
    assert_eq!(d.lines.len(), 2, "{:?}", d.lines);
    assert!(matches!(d.lines[0].shape, Shape::Circle { r, .. } if (r / 25.4 * 96.0 - 10.0).abs() < 4e-3), "{:?}", d.lines[0]);
    assert!(matches!(d.lines[1].shape, Shape::Ellipse { .. }), "{:?}", d.lines[1]);
    // arcs of a path are exact
    let d = svg(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M0 5a5 5 0 1 1 10 0 5 5 0 0 1-10 0zm2,0h6v1H2z"/></svg>"#);
    let (s, _) = sketch(&d, &way(&d));
    let a = areas(&s);
    let f = (25.4f64 / 96.0).powi(2);
    near(a[0] + a[1], PI * 25.0 * f, 1e-6);
    near(a[1], 6.0 * f, 1e-9);
}

#[test]
fn what_can_not_be_read_says_so() {
    for (k, t) in [(Kind::Dxf, "hello"), (Kind::Dxf, ""), (Kind::Svg, "<html/>"), (Kind::Svg, "<svg"), (Kind::Dxf, "0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n"), (Kind::Svg, "<svg xmlns=\"http://www.w3.org/2000/svg\"/>")] {
        let e = read(k, t.as_bytes()).unwrap_err();
        assert!(e.english().len() > 10 && !e.contains("unwrap"), "{e:?}");
    }
}

/// A picture of what is inside a shape, with soft edges like those of a photo.
fn grey(w: usize, h: usize, inside: impl Fn(f64, f64) -> bool) -> Grey {
    let v = (0..w * h).map(|i| { let (x, y) = ((i % w) as f64, (h - 1 - i / w) as f64); let n = (0..64).filter(|k| inside(x + (f64::from(k % 8) + 0.5) / 8.0, y + (f64::from(k / 8) + 0.5) / 8.0)).count(); 235 - (n * 200 / 64) as u8 }).collect();
    Grey { w, h, v }
}

#[test]
fn a_picture_becomes_lines_arcs_and_circles() {
    // a plate of 160 by 100 with a hole and round corners of 20 on the right
    let g = grey(200, 140, |x, y| {
        let (x, y) = (x - 20.0, y - 20.0);
        let plate = (0.0..160.0).contains(&x) && (0.0..100.0).contains(&y) && !(x > 140.0 && ((y > 80.0 && (x - 140.0).hypot(y - 80.0) > 20.0) || (y < 20.0 && (x - 140.0).hypot(y - 20.0) > 20.0)));
        plate && (x - 50.0).hypot(y - 50.0) > 15.0
    });
    let d = outlines(&g, &Dark::default()).unwrap();
    for l in &d.lines { eprintln!("{:?}", l.shape); }
    let c: Vec<_> = d.lines.iter().filter_map(|l| if let Shape::Circle { c, r } = l.shape { Some((c, r)) } else { None }).collect();
    assert_eq!(c.len(), 1);
    assert!(c[0].0.dist(Point2::new(70.0, 70.0)) < 0.05 && (c[0].1 - 15.0).abs() < 0.12, "{c:?}");
    let n = |f: fn(&Shape) -> bool| d.lines.iter().filter(|l| f(&l.shape)).count();
    assert_eq!((n(|s| matches!(s, Shape::Line { .. })), n(|s| matches!(s, Shape::Arc { .. }))), (4, 2));
    let (s, p) = sketch(&d, &way(&d));
    assert_eq!(p.lost, 0);
    let a = areas(&s);
    near(a[0] + a[1], 16000.0 - 2.0 * (400.0 - PI * 100.0), 30.0);
}

/// A plate with all four corners round, turned by this much, with some noise in the picture.
fn rounded(w: usize, h: usize, a: f64, b: f64, r: f64, by: f64) -> Grey {
    let (s, c) = by.to_radians().sin_cos();
    let mut g = grey(w, h, |x, y| { let (x, y) = (x - w as f64 / 2.0, y - h as f64 / 2.0); let (u, v) = (x * c + y * s, y * c - x * s); let (p, q) = ((u.abs() - a / 2.0 + r).max(0.0), (v.abs() - b / 2.0 + r).max(0.0)); u.abs() < a / 2.0 && v.abs() < b / 2.0 && p.hypot(q) < r });
    let mut z = 7u32;
    for v in &mut g.v { z = z.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); *v = (i32::from(*v) + (z >> 24) as i32 % 9 - 4).clamp(0, 255) as u8; }
    g
}
#[test]
fn round_corners_all_round_are_lines_and_arcs() {
    for (w, h, a, b, r, by) in [(700, 500, 500.0, 300.0, 60.0, 0.0), (700, 500, 500.0, 300.0, 60.0, 3.0), (700, 500, 500.0, 300.0, 15.0, 20.0), (1600, 1100, 1400.0, 840.0, 168.0, -3.0), (300, 200, 240.0, 140.0, 8.0, 0.0)] {
        let d = outlines(&rounded(w, h, a, b, r, by), &Dark::default()).unwrap();
        let n = |f: fn(&Shape) -> bool| d.lines.iter().filter(|l| f(&l.shape)).count();
        assert_eq!((n(|s| matches!(s, Shape::Line { .. })), n(|s| matches!(s, Shape::Arc { .. }))), (4, 4), "{a} x {b}, round {r}, turned {by}: {:?}", d.lines.iter().map(|l| &l.shape).collect::<Vec<_>>());
        for l in &d.lines { if let Shape::Arc { r: q, .. } = l.shape { near(q, r, 0.02 * r + 0.4); } }
        let (s, p) = sketch(&d, &way(&d));
        assert_eq!(p.lost, 0);
        near(areas(&s)[0], a * b - (4.0 - PI) * r * r, 0.12 * (a + b));
    }
}
#[test]
fn light_from_one_side_is_taken_out() {
    // the part in the light is as bright as the paper in the shadow
    let mut g = rounded(900, 600, 700.0, 360.0, 50.0, 2.0);
    for i in 0..g.v.len() { let (x, y) = ((i % 900) as f64 / 900.0, (i / 900) as f64 / 600.0); g.v[i] = ((f64::from(g.v[i]) + 60.0).min(250.0) * (1.0 - 0.6 * x - 0.1 * y * y)) as u8; }
    let old = outlines(&g, &Dark::default()).map_or(0, |d| d.lines.len());
    let g = g.even();
    let d = outlines(&g, &Dark::default()).unwrap();
    assert!(d.lines.len() == 8 && old != 8, "{old}, then {}", d.lines.len());
    let (s, _) = sketch(&d, &way(&d));
    near(areas(&s)[0], 700.0 * 360.0 - (4.0 - PI) * 2500.0, 400.0);
    // even light stays as it is
    let g = grey(200, 200, |x, y| (x - 100.0).hypot(y - 100.0) < 60.0);
    let v = g.v.clone();
    assert_eq!(g.even().v, v);
}
#[test]
fn a_bracket_with_many_rounds_stays_exact() {
    // three teeth with round heads and round feet
    let g = grey(520, 300, |x, y| {
        let (x, y) = (x - 20.0, y - 20.0);
        if !(0.0..480.0).contains(&x) || y < 0.0 { return false; }
        let u = (x % 160.0) - 80.0;
        let (e, r) = (u.abs() - 40.0, 14.0);
        // a head of 80 with rounds of 14, on a base of 100
        if y < 100.0 { return true; }
        if e < 0.0 { let p = (u.abs() - 40.0 + r).max(0.0); let q = (y - 240.0 + r).max(0.0); return y < 240.0 && p.hypot(q) < r; }
        let (p, q) = ((e - r).min(0.0), (y - 100.0 - r).min(0.0));
        e < r && y < 100.0 + r && p.hypot(q) > r
    });
    let d = outlines(&g, &Dark::default()).unwrap();
    assert!(d.lines.iter().all(|l| matches!(l.shape, Shape::Line { .. } | Shape::Arc { .. })), "{:?}", d.lines.iter().map(|l| &l.shape).collect::<Vec<_>>());
    assert!((24..=28).contains(&d.lines.len()), "{}", d.lines.len());
}

#[test]
fn slanted_shapes_keep_sharp_corners() {
    let (s, c) = 0.3f64.sin_cos();
    let g = grey(300, 300, |x, y| { let (x, y) = (x - 150.0, y - 150.0); let (u, v) = (x * c + y * s, y * c - x * s); u.abs() < 90.0 && v.abs() < 50.0 && !(u > 30.0 && v > 10.0) });
    let d = outlines(&g, &Dark::default()).unwrap();
    for l in &d.lines { eprintln!("{:?}", l.shape); }
    assert_eq!(d.lines.len(), 6);
    for (u, v) in [(-90.0, -50.0), (90.0, -50.0), (90.0, 10.0), (30.0, 10.0), (30.0, 50.0), (-90.0, 50.0)] {
        let q = Point2::new(150.0 + u * c - v * s, 150.0 + u * s + v * c);
        let near = d.lines.iter().filter_map(|l| l.shape.ends()).flatten().map(|e| e.dist(q)).fold(9.0, f64::min);
        assert!(near < 0.15, "corner {u} {v} is {near} beside");
    }
}

#[test]
fn free_shapes_become_few_curves() {
    // a leaf with waves
    let g = grey(400, 400, |x, y| { let (x, y) = (x - 200.0, y - 200.0); x.hypot(y) < 120.0 + 25.0 * (3.0 * y.atan2(x)).cos() });
    let d = outlines(&g, &Dark::default()).unwrap();
    for l in &d.lines { eprintln!("{:?}", l.shape); }
    assert!(d.lines.len() <= 4, "{}", d.lines.len());
    let (s, p) = sketch(&d, &way(&d));
    assert_eq!(p.lost, 0);
    near(areas(&s)[0], PI * (120.0 * 120.0 + 25.0 * 25.0 / 2.0), 150.0);
}

#[test]
fn a_picture_of_nothing_says_so() {
    assert!(outlines(&Grey { w: 50, h: 50, v: vec![200; 2500] }, &Dark::default()).is_err());
    assert!(outlines(&Grey { w: 0, h: 0, v: vec![] }, &Dark::default()).is_err());
}

#[test]
fn rows_of_short_lines_become_what_they_stand_for() {
    // a slot of two half circles, each made of 24 lines, and a wave
    let mut l = String::from("0\nLWPOLYLINE\n70\n1\n");
    for i in 0..=24 { let a = -PI / 2.0 + PI * f64::from(i) / 24.0; l += &format!("10\n{}\n20\n{}\n", 40.0 + 8.0 * a.cos(), 8.0 * a.sin()); }
    for i in 0..=24 { let a = PI / 2.0 + PI * f64::from(i) / 24.0; l += &format!("10\n{}\n20\n{}\n", 8.0 * a.cos(), 8.0 * a.sin()); }
    l += "0\nLWPOLYLINE\n8\nW\n70\n0\n";
    for i in 0..=80 { let x = f64::from(i); l += &format!("10\n{x}\n20\n{}\n", 50.0 + 6.0 * (x / 9.0).sin()); }
    let d = dxf("", &l);
    assert!(d.has_rows());
    let (s, p) = sketch(&d, &way(&d));
    let n = |f: fn(&Entity) -> bool| p.ents.iter().filter(|e| f(&s.entity(**e).unwrap())).count();
    assert_eq!((n(Entity::is_line), n(|e| matches!(e, Entity::Arc { .. }))), (2, 2), "{:?}", p.ents.iter().map(|e| s.entity(*e)).collect::<Vec<_>>());
    assert!(p.ents.len() <= 6);
    near(areas(&s)[0], 640.0 + PI * 64.0, 1e-3);
    // as it is, if one wants
    assert_eq!(sketch(&d, &Way { smooth: false, ..way(&d) }).1.ents.len(), 130);
}

#[test]
fn what_nobody_sees_stays_out() {
    let d = svg(r##"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm"><g stroke="#000"><rect width="9" height="9" opacity="0"/><rect width="8" height="8" fill="none" stroke="none"/><rect width="7" height="7"/></g></svg>"##);
    assert_eq!(d.lines.len(), 4);
}

fn frame(kind: Kind, t: &str) -> Drawing { app_bring::sheet(kind, t.as_bytes()).unwrap() }

#[test]
fn a_frame_keeps_its_words_and_fields() {
    let t = "0\nSECTION\n2\nTABLES\n0\nLAYER\n2\nTHICK\n370\n50\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nTB\n10\n0\n20\n0\n\
0\nLINE\n8\n0\n10\n0\n20\n0\n11\n50\n21\n0\n0\nTEXT\n1\nDrawn %%c by\n10\n1\n20\n2\n40\n2.5\n0\nATTDEF\n2\nDWG_NO\n1\n-\n10\n0\n20\n0\n11\n25\n21\n5\n40\n5\n72\n1\n73\n2\n0\nENDBLK\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nTHICK\n67\n1\n10\n0\n20\n0\n11\n100\n21\n0\n0\nLINE\n10\n7\n20\n7\n11\n8\n21\n8\n\
0\nINSERT\n67\n1\n2\nTB\n66\n1\n10\n100\n20\n10\n41\n2\n42\n2\n0\nATTRIB\n67\n1\n2\nDWG_NO\n1\n77\n10\n9\n20\n9\n40\n5\n0\nSEQEND\n\
0\nMTEXT\n67\n1\n10\n0\n20\n100\n40\n3\n41\n60\n71\n2\n1\n{\\fArial|b0;ACME} \\H2x;Ltd.\\PMill {x} \\U+00e4\n0\nENDSEC\n0\nEOF\n";
    let d = frame(Kind::Dxf, t);
    // the frame is on the paper, what stands in the model is none of it
    assert_eq!(d.lines.len(), 2);
    assert_eq!((d.lines[0].width, d.lines[1].width), (Some(0.5), None));
    let w: Vec<(&str, Option<&str>)> = d.words.iter().map(|w| (w.text.as_str(), w.tag.as_deref())).collect();
    assert_eq!(w, [("Drawn ⌀ by", None), ("77", Some("DWG_NO")), ("ACME Ltd.", None), ("Mill {x} ä", None)]);
    let q = &d.words[0];
    assert_eq!((q.at, q.h, q.side), (Point2::new(102.0, 14.0), 5.0, 0.0));
    // in the middle of its place, both ways: the line of the letters is half their height lower
    let q = &d.words[1];
    assert_eq!((q.at, q.h, q.side), (Point2::new(150.0, 15.0), 10.0, 0.5));
    let q = &d.words[2];
    assert_eq!((q.at, q.h, q.side, q.room), (Point2::new(0.0, 97.0), 3.0, 0.5, 60.0));
    near(q.at.y - d.words[3].at.y, 5.0, 1e-9);
    // a sketch takes no words, and says so
    assert!(read(Kind::Dxf, t.replace("67\n1\n", "").as_bytes()).unwrap().words.is_empty());
}

#[test]
fn a_frame_from_an_svg_file_keeps_the_edge_of_its_paper() {
    let d = frame(Kind::Svg, "<svg width='420mm' height='297mm' viewBox='0 0 420 297'><style>.t{font-size:5px;text-anchor:middle}</style><rect x='10' y='10' width='400' height='277' fill='none' stroke='#000' stroke-width='0.7'/><g class='t'><text x='100' y='280'> {title}\n </text></g><text transform='translate(5 100) rotate(-90)' font-size='4'><tspan x='0'>One</tspan><tspan x='0' dy='6'>Two</tspan></text></svg>");
    let (a, b) = d.lines.iter().map(|l| l.shape.bounds()).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).unwrap();
    assert!(a.dist(Point2::new(10.0, -287.0)) < 1e-6 && b.dist(Point2::new(410.0, -10.0)) < 1e-6, "{a:?} {b:?}");
    near(d.lines[0].width.unwrap(), 0.7, 1e-6);
    let q = &d.words[0];
    assert!(q.text == "{title}" && q.side == 0.5 && q.at.dist(Point2::new(100.0, -280.0)) < 1e-6);
    near(q.h, 3.6, 0.2);
    assert_eq!(d.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["{title}", "One", "Two"]);
    near(d.words[1].turn, PI / 2.0, 1e-9);
    assert!(d.words[2].at.dist(Point2::new(11.0, -100.0)) < 1e-6, "{:?}", d.words[2].at);
}

/// Drawings with wild numbers and words in them: read and put into a sketch, or refused, and always soon. `cargo test` tries a few, `WILD=50000` more.
#[test]
fn drawings_with_wild_numbers() {
    let blocks = format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n0\nLAYER\n2\nCUT\n70\n0\n62\n7\n6\nCONTINUOUS\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nA\n10\n0\n20\n0\n{PLATE}0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{PLATE}0\nINSERT\n2\nA\n10\n5\n20\n6\n41\n2\n42\n1\n50\n30\n70\n3\n71\n2\n44\n200\n45\n90\n0\nELLIPSE\n10\n0\n20\n0\n11\n30\n21\n0\n40\n0.5\n41\n0\n42\n3\n0\nARC\n10\n1\n20\n2\n40\n9\n50\n10\n51\n200\n0\nSPLINE\n70\n8\n71\n3\n72\n8\n73\n4\n40\n0\n40\n0\n40\n0\n40\n0\n40\n1\n40\n1\n40\n1\n40\n1\n10\n0\n20\n0\n10\n5\n20\n9\n10\n9\n20\n9\n10\n15\n20\n0\n0\nTEXT\n10\n3\n20\n4\n40\n5\n1\nHello\n0\nENDSEC\n0\nEOF\n");
    let page = "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"100mm\" height=\"50mm\" viewBox=\"0 0 200 100\"><style>.a{fill:none;stroke:#000;stroke-width:2}</style><defs><g id=\"g\"><rect x=\"1\" y=\"2\" width=\"30\" height=\"20\" rx=\"3\"/></g></defs><g transform=\"translate(10 5) rotate(30) scale(2,1.5)\"><use xlink:href=\"#g\" x=\"4\" y=\"5\"/><circle class=\"a\" cx=\"9\" cy=\"9\" r=\"4\"/></g><ellipse cx=\"50\" cy=\"40\" rx=\"20\" ry=\"10\" transform=\"matrix(1 .2 .3 1 5 6)\"/><path d=\"M10 10 L40 10 A 15 15 0 0 1 40 40 C 30 50 20 50 10 40 S 0 20 10 10 Z m5 5 h 9 v 9 q 3 4 5 6 t 7 8\"/><polygon points=\"1,2 30,4 20,30\"/><line x1=\"0\" y1=\"0\" x2=\"99\" y2=\"1\" stroke-dasharray=\"4 2\"/></svg>".to_string();
    let good = [(Kind::Dxf, blocks), (Kind::Svg, page)];
    let mut seed = 1u64;
    let mut any = move |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((seed >> 33) % n.max(1) as u64) as usize };
    let wild = ["0", "-1", "1e300", "-1e300", "1e-300", "NaN", "inf", "2147483647", "4294967296", "-2147483648", "99999999999999999999", "1000000", "0.000001", "", " ", "\n", "g", "A", "ß漢"];
    for (k, t) in &good { assert!(!read(*k, t.as_bytes()).unwrap().lines.is_empty()); }
    // a curve that goes to 1e300 ended the program; it is left out, and that is said
    let d = svg("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9mm\" height=\"9mm\"><path d=\"M0 0 C 3 5 2 5 1e300 4\"/><circle r=\"3\"/></svg>");
    assert!(d.lines.len() == 1 && d.notes.iter().any(|n| n.english().contains("damaged curve")), "{:?}", d.notes);
    for i in 0..std::env::var("WILD").ok().and_then(|n| n.parse().ok()).unwrap_or(600) {
        let (k, t) = &good[i % 2];
        let mut b = t.clone().into_bytes();
        for _ in 0..=any(4) {
            let n = b.len();
            if n < 99 { break; }
            let at = any(n - 1);
            match any(8) {
                0 => b.truncate(at),
                1 => b[at] = any(256) as u8,
                2 => { let to = (at + any(200)).min(n); let w = b[at..to].to_vec(); let to = any(n); b.splice(to..to, w); }
                3 => { let to = (at + any(30)).min(n); b.drain(at..to); }
                _ => { let word = |c: &u8| c.is_ascii_digit() || matches!(c, b'.' | b'-'); if let Some(a) = b[at..].iter().position(word).map(|a| a + at) { let e = b[a..].iter().position(|c| !word(c)).map_or(n, |e| e + a); b.splice(a..e, wild[any(wild.len())].bytes()); } }
            }
        }
        let from = std::time::Instant::now();
        let done = std::panic::catch_unwind(|| {
            let Ok(d) = read(*k, &b) else { return };
            assert!(d.lines.len() <= app_bring::MOST && d.lines.iter().all(|l| { let (a, b) = l.shape.bounds(); a.is_finite() && b.is_finite() }), "lines without measure");
            let _ = app_bring::sheet(*k, &b);
            let mut s = Sketch::default();
            if d.lines.len() < 500 && d.put(&mut s, &way(&d)).is_ok() { let _ = s.regions(); }
        });
        let took = from.elapsed();
        if let Some(to) = std::env::var_os("KEEP").filter(|_| done.is_err() || took.as_secs() > 5) { let _ = std::fs::write(std::path::Path::new(&to).join(format!("wild-{i}.{k:?}")), &b); eprintln!("number {i}: {took:?}"); continue; }
        assert!(done.is_ok() && took.as_secs() < 30, "{k:?} number {i}: {took:?}");
    }
}
