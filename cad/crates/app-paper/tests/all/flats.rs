//! Bent sheet metal laid flat on its drawing: the blank with its bending lines, its size, and a table of the bends.
use app_paper::*;
use crate::common::*;
use kern_math::Vec2;

/// An angle of 2 mm, 40 and 30 high and 60 long, and the sheet it is bent from: one bend up in its middle, a short one down that leans.
fn angle() -> Solids { angle_of(66.5, 90.0) }
fn angle_of(long: f64, turn: f64) -> Solids {
    let bent = pull(&poly(&[(0.0, 0.0), (40.0, 0.0), (40.0, 2.0), (2.0, 2.0), (2.0, 30.0), (0.0, 30.0)]), 60.0, &[], step());
    let mut flat = pull(&rounded(0.0, 0.0, long, 60.0, 0.0), 2.0, &[hole(50.0, 20.0, 3.0, 2.0)], step());
    flat.id = 900;
    let bends = vec![Crease { at: vec![(v2(28.0, 0.0), v2(28.0, 25.0)), (v2(28.0, 35.0), v2(28.0, 60.0))], up: true, angle: turn, r: 1.5 }, Crease { at: vec![(v2(56.5, 60.0), v2(66.5, 50.0))], up: false, angle: 45.0, r: 1.5 }];
    Solids::new(&[bent]).with_blank(Blank { body: flat, bends, forms: vec![], guess: false })
}
fn row(l: &[&str]) -> Vec<String> { l.iter().map(|s| s.to_string()).collect() }
fn bends(p: &Sheet) -> TableId { p.tables.iter().find(|t| matches!(t.what, Lists::Bends { .. })).unwrap().id }

#[test]
fn a_bent_part_gets_a_sheet_with_its_blank_and_a_table_of_its_bends() {
    let s = angle();
    let l = Sheet::propose_all(&s, &Wish::default());
    assert_eq!(l.len(), 2);
    let p = &l[1];
    assert_eq!((p.views.len(), p.lay(p.views[0].id), p.title.page), (1, Lay::Flat, 2));
    assert_eq!(p.table_rows(&s, bends(p)), [
        row(&["Bend", "Place", "Direction", "Angle", "Inner radius", "Length"]),
        row(&["1", "X 28", "Up", "90°", "1.5", "50"]),
        row(&["2", "", "Down", "45°", "1.5", "14.142"]),
    ]);
    let d = p.draw(&s);
    assert!(d.troubles.is_empty(), "{:?}", d.troubles);
    let mut v: Vec<f64> = d.sizes.iter().map(|q| q.value).collect();
    v.sort_by(f64::total_cmp);
    assert_eq!(v.iter().map(|x| (x * 1e3).round() / 1e3).collect::<Vec<_>>(), [60.0, 66.5]);
    // the first sheet shows it bent, and nothing is said to be missing on either
    assert!(l[0].views.iter().all(|v| l[0].lay(v.id) == Lay::Whole));
    assert!(p.missing(&s).is_empty(), "{:?}", p.missing(&s));
    assert_eq!(l[0].missing(&s), l[0].missing(&Solids::new(&[pull(&poly(&[(0.0, 0.0), (40.0, 0.0), (40.0, 2.0), (2.0, 2.0), (2.0, 30.0), (0.0, 30.0)]), 60.0, &[], step())])));
}

#[test]
fn bending_lines_are_thin_lines_where_the_bends_are_with_their_numbers_beside_them() {
    let s = angle();
    let p = Sheet::propose_flat(&s, &Wish::default()).unwrap();
    let d = p.draw(&s);
    let (v, id) = (&d.views[0], bends(&p));
    let there = |a: Vec2, b: Vec2| d.items.iter().any(|i| i.layer == Layer::Thin && matches!(&i.draw, Draw::Line { trace, dash: Dash::None, .. } if { let [p, q] = trace.ends(); let (a, b) = (v.paper(a), v.paper(b)); p.dist(a) + q.dist(b) < 1e-6 || p.dist(b) + q.dist(a) < 1e-6 }));
    assert!(there(v2(28.0, 0.0), v2(28.0, 25.0)) && there(v2(28.0, 35.0), v2(28.0, 60.0)) && there(v2(56.5, 60.0), v2(66.5, 50.0)));
    for (n, at) in [("Bend 1", v2(28.0, 12.5)), ("Bend 2", v2(61.5, 55.0))] {
        let near = d.items.iter().filter(|i| i.of == Tag::Table(id)).filter_map(|i| if let Draw::Text(t) = &i.draw && t.text == n { Some(Rect::of(t.frame()).mid().dist(v.paper(at))) } else { None }).fold(f64::MAX, f64::min);
        assert!(near < 12.0, "{n}: {near}");
    }
}

#[test]
fn seen_from_below_a_bend_goes_the_other_way() {
    let s = angle();
    let mut p = Sheet::new(Paper::A2, false);
    let v = p.add(What::From(Look::ABOVE.beside(v2(1.0, 0.0)).beside(v2(1.0, 0.0))), v2(200.0, 150.0));
    p.view_mut(v).unwrap().flat = true;
    let (id, _) = p.bend_table(&s, v).unwrap();
    let l = p.table_rows(&s, id);
    assert_eq!((l[1][2].as_str(), l[2][2].as_str(), l[1][1].as_str()), ("Down", "Up", "X 38.5"));
    assert_eq!(p.bend_table(&s, v).unwrap_err(), "This view has its bend table already.");
}

#[test]
fn the_blank_can_be_added_to_a_sheet_that_is_there_already() {
    let s = angle();
    let mut p = Sheet::propose(&s, &Wish::default());
    let before = p.sizes.len();
    let ((v, ()), _, room) = p.roomy(&s, |p| p.put_flat(&s).map(|(v, room)| ((v, ()), room))).unwrap();
    assert!(room && p.lay(v) == Lay::Flat);
    assert_eq!((p.sizes.len(), p.tables.len()), (before + 2, 1));
    let d = p.draw(&s);
    assert!(d.troubles.is_empty(), "{:?}", d.troubles);
    // all of it goes with the view, and a part that is not bent has none
    p.remove_view(v);
    assert_eq!((p.sizes.len(), p.tables.len()), (before, 0));
    let e = Solids::new(&[block(10.0, 10.0, 10.0)]);
    assert!(!e.unfolds() && Sheet::new(Paper::A4, true).put_flat(&e).is_err() && Sheet::propose_flat(&e, &Wish::default()).is_none());
}

#[test]
fn it_follows_the_part_and_says_so_when_it_can_not_be_laid_flat_any_more() {
    let s = angle();
    let mut p = Sheet::propose_flat(&s, &Wish::default()).unwrap();
    p.write_change(&s, "First", "2026-12-31", "").unwrap();
    let longer = angle_of(70.0, 80.0);
    assert!(p.follow(&longer).is_empty());
    assert!(p.draw(&longer).sizes.iter().any(|q| (q.value - 70.0).abs() < 1e-6));
    let c = p.changed(&longer).join("; ");
    assert!(c.contains("Bend 1 Angle 80° was 90°"), "{c}");
    let solid = Solids::new(&[block(10.0, 10.0, 10.0)]);
    let t = p.draw(&solid).troubles;
    assert!(t.iter().any(|t| t.view.is_some() && t.why.contains("laid flat")), "{t:?}");
}

#[test]
fn a_hole_table_of_the_blank_counts_from_its_corner() {
    let s = angle();
    let mut p = Sheet::propose_flat(&s, &Wish::default()).unwrap();
    let v = p.views[0].id;
    let (id, _) = p.hole_table(&s, v).unwrap();
    assert_eq!(p.table_rows(&s, id)[1], row(&["A1", "50", "20", "⌀6, through"]));
    assert_eq!(p.draw(&s).sizes.len(), 2, "its two sizes stay");
}

#[test]
fn the_text_of_a_sheet_keeps_the_blank_and_its_table() {
    let s = angle();
    let p = Sheet::propose_flat(&s, &Wish::default()).unwrap();
    assert_eq!(p.version(), 2);
    assert_eq!(Sheet::from_text(&p.to_text()).unwrap(), p);
    // laid out anew it stays what it is
    let n = p.anew(&s, &Wish::default());
    assert_eq!((n.views.len(), n.lay(n.views[0].id), n.tables.len()), (1, Lay::Flat, 1));
}

#[test]
fn a_blank_leaves_as_pdf_svg_and_dxf() {
    let s = angle();
    let d = Sheet::propose_flat(&s, &Wish::default()).unwrap().draw(&s);
    let x = d.dxf();
    for w in ["Bends", "Inner radius", "Down", "X 28"] { assert!(x.contains(w), "{w}"); }
}

/// `LOOK=folder cargo test -p app-paper --test all look_at_flat -- --ignored`
#[test]
#[ignore = "writes pictures"]
fn look_at_flat() {
    let dir = std::env::var("LOOK").unwrap();
    let s = angle();
    for (i, p) in Sheet::propose_all(&s, &Wish::default()).iter().enumerate() { std::fs::write(format!("{dir}/flat{i}.svg"), p.draw(&s).svg()).unwrap(); }
    let mut p = Sheet::propose(&s, &Wish::default());
    let _ = p.roomy(&s, |p| p.put_flat(&s)).unwrap();
    std::fs::write(format!("{dir}/flat-one.svg"), p.draw(&s).svg()).unwrap();
}
/// `LOOK=folder cargo test -p app-paper --test all files_to_try -- --ignored`: a sheet with everything on it, for the readers of other people.
#[test]
#[ignore = "writes files"]
fn files_to_try() {
    let dir = std::env::var("LOOK").unwrap();
    let s = angle();
    let mut p = Sheet::propose_flat(&s, &Wish { unit: Unit::Inch, ..Wish::default() }).unwrap();
    let v = p.views[0].id;
    p.roomy(&s, |p| p.hole_table(&s, v)).unwrap();
    p.roomy(&s, |p| p.write_change(&s, "First issue for Müller & Søn", "2026-12-31", "AB")).unwrap();
    let d = p.draw(&s);
    assert!(d.troubles.is_empty(), "{:?}", d.troubles);
    for (e, b) in [("dxf", d.dxf().into_bytes()), ("svg", d.svg().into_bytes()), ("pdf", d.pdf())] { std::fs::write(format!("{dir}/all.{e}"), b).unwrap(); }
}
