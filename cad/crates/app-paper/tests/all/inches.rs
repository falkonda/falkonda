//! Sheets in inches, as workshops in America read them, and sheets that say both.
use app_paper::*;
use crate::common::*;

/// A plate of 4 by 2 inches and half an inch thick, with a hole of a quarter inch.
fn inch_plate() -> Solids { Solids::new(&[pull(&rounded(0.0, 0.0, 101.6, 50.8, 0.0), 12.7, &[hole(25.4, 25.4, 3.175, 12.7)], step())]) }
fn inch() -> Wish { Wish { unit: Unit::Inch, third: true, ..Wish::default() } }
fn all_words(d: &Drawing) -> Vec<String> { d.items.iter().filter_map(|i| if let Draw::Text(t) = &i.draw { Some(t.text.clone()) } else { None }).collect() }
fn has(d: &Drawing, w: &str) -> bool { all_words(d).iter().any(|t| t == w) }

#[test]
fn a_sheet_in_inches_says_everything_in_inches() {
    let s = inch_plate();
    let p = Sheet::propose(&s, &inch());
    let d = p.draw(&s);
    for w in ["4.000", "2.000", ".500", "⌀.250, through", "1.000"] { assert!(has(&d, w), "{w} in {:?}", all_words(&d)); }
    assert!(!all_words(&d).iter().any(|w| w.contains("101.6") || w.contains("50.8")));
    // the title block says so, and has the tolerances by decimals
    assert!(has(&d, "General tolerances, sizes in inches"), "{:?}", all_words(&d));
    assert_eq!(p.cell(Cell::Tolerances, &s), ".XX ±.01  .XXX ±.005  ∠ ±.5°");
    assert_eq!(p.cell(Cell::Surfaces, &s), "Ra 125 µin");
    assert_eq!(p.cell(Cell::Edges, &s), "−.012");
    assert!(p.missing(&s).is_empty() && d.troubles.is_empty());
    // on paper of America, standing if it is the smallest
    assert!(Paper::ANSI.contains(&p.paper), "{:?}", p.paper);
}

#[test]
fn papers_of_america_have_their_sizes() {
    let inches = |p: Paper| { let s = p.size(false); ((s.x / 25.4 * 10.0).round() / 10.0, (s.y / 25.4 * 10.0).round() / 10.0) };
    assert_eq!(Paper::ANSI.map(inches), [(11.0, 8.5), (17.0, 11.0), (22.0, 17.0), (34.0, 22.0), (44.0, 34.0)]);
    assert_eq!(Paper::ANSI.map(Paper::name), ["A", "B", "C", "D", "E"]);
    // the title block has room on all of them, also upright
    let s = inch_plate();
    for paper in Paper::ISO.into_iter().chain(Paper::ANSI) { for upright in [false, true] {
        let p = Sheet::propose(&s, &Wish { paper: Some(paper), upright: Some(upright), ..inch() });
        let d = p.draw(&s);
        let size = paper.size(upright);
        assert_eq!((d.w, d.h), (size.x, size.y));
        for i in &d.items { if let Draw::Text(t) = &i.draw { for q in t.frame() { assert!(q.x > 0.0 && q.y > 0.0 && q.x < d.w && q.y < d.h, "{} on {paper:?}", t.text); } } }
    } }
    // more room is looked for among paper of the same kind
    let mut p = Sheet::propose(&s, &Wish { paper: Some(Paper::A), ..inch() });
    for i in 0..12 { p.roomy(&s, |p| Ok(p.put(&s, What::From([Look::FRONT, Look::ABOVE, Look::iso()][i % 3])))).unwrap(); }
    assert!(Paper::ANSI.contains(&p.paper), "{:?}", p.paper);
}

#[test]
fn a_sheet_changes_to_inches_and_back() {
    let s = inch_plate();
    let was = Sheet::propose(&s, &Wish::default());
    let mut p = was.clone();
    p.write_change(&s, "First issue", "", "").unwrap();
    p.set_unit(&s, Unit::Inch, false);
    assert!(has(&p.draw(&s), "4.000"));
    // no size of the part has changed by that
    assert!(p.changed(&s).is_empty(), "{:?}", p.changed(&s));
    p.set_unit(&s, Unit::Mm, false);
    assert_eq!((&p.title.surfaces, &p.title.edges), (&was.title.surfaces, &was.title.edges));
    assert!(has(&p.draw(&s), "101.6") && p.changed(&s).is_empty());
    // what somebody wrote there in own words stays
    p.title.surfaces = "as cast".into();
    p.set_unit(&s, Unit::Inch, false);
    assert_eq!(p.title.surfaces, "as cast");
}

#[test]
fn both_units_stand_beside_each_other() {
    let s = inch_plate();
    let mut p = Sheet::propose(&s, &Wish::default());
    p.set_unit(&s, Unit::Mm, true);
    let d = p.draw(&s);
    for w in ["101.6 [4.000]", "12.7 [.500]", "⌀6.35 [.250], through"] { assert!(has(&d, w), "{w} in {:?}", all_words(&d)); }
    p.set_unit(&s, Unit::Inch, true);
    let id = p.sizes.iter().find(|q| words(&p.draw(&s), q.id).iter().any(|w| w.starts_with("4.000"))).unwrap().id;
    p.get_mut(id).unwrap().tolerance = Tolerance::Both(0.127);
    assert!(words(&p.draw(&s), id).contains(&"4.000 ±.005 [101.6 ±0.127]".to_string()), "{:?}", words(&p.draw(&s), id));
    p.get_mut(id).unwrap().tolerance = Tolerance::Limits { up: 0.0508, lo: -0.0254 };
    let w = words(&p.draw(&s), id).join(" ");
    for t in ["4.000", "+.002", "−.001", "101.6", "+0.0508"] { assert!(w.contains(t) || t == "+0.0508" && w.contains("+0.051"), "{t} in {w}"); }
}

#[test]
fn decimals_say_how_exact_a_size_in_inches_is() {
    let s = inch_plate();
    let mut p = Sheet::propose(&s, &inch());
    let id = p.sizes.iter().find(|q| words(&p.draw(&s), q.id).contains(&"4.000".to_string())).unwrap().id;
    let off = |p: &Sheet| p.loose(p.get(id).unwrap(), 101.6).unwrap() / 25.4;
    assert!((off(&p) - 0.005).abs() < 1e-9);
    p.get_mut(id).unwrap().places = Some(2);
    assert!(words(&p.draw(&s), id).contains(&"4.00".to_string()));
    assert!((off(&p) - 0.01).abs() < 1e-9);
    // all of them, and the one that says something else keeps it
    p.places = Some(4);
    assert!(words(&p.draw(&s), id).contains(&"4.00".to_string()) && has(&p.draw(&s), "2.0000"));
    // in millimetres it is ISO 2768
    p.set_unit(&s, Unit::Mm, false);
    assert_eq!(p.loose(p.get(id).unwrap(), 101.6), Some(0.3));
    // with own words for the tolerances nobody can work them out
    p.title.tolerances = "±0.1 unless noted".into();
    assert_eq!((p.cell(Cell::Tolerances, &s), p.loose(p.get(id).unwrap(), 101.6)), ("±0.1 unless noted".into(), None));
}

#[test]
fn signs_of_faces_are_in_inches_too() {
    let s = inch_plate();
    let mut p = Sheet::propose(&s, &inch());
    let (v, of) = p.sizes.iter().find_map(|q| if let Measure::Distance { a, .. } = q.what { Some((q.view, a)) } else { None }).unwrap();
    let (a, b) = (p.measure(v, Measure::Finish { of, ra: 1.6, machined: Machined::Yes }), p.measure(v, Measure::Frame { of, form: Form::Position, value: 0.254, round: true, most: false, to: vec!['A'] }));
    p.arrange(&s, Arrange::New);
    let d = p.draw(&s);
    assert!(words(&d, a).contains(&"63".to_string()), "{:?} {:?}", words(&d, a), d.troubles);
    assert!(words(&d, b).contains(&"⌀.010".to_string()), "{:?}", words(&d, b));
}

#[test]
fn tables_and_the_text_know_inches() {
    let s = inch_plate();
    let mut p = Sheet::propose(&s, &inch());
    let v = p.hole_view(&s).unwrap();
    let (id, _) = p.hole_table(&s, v).unwrap();
    assert_eq!(p.table_rows(&s, id)[1], ["A1", "1.000", "1.000", "⌀.250, through"]);
    let q = p.sizes[0].id;
    p.get_mut(q).unwrap().places = Some(2);
    (p.places, p.both, p.title.tolerances) = (Some(4), true, "own".into());
    assert_eq!(Sheet::from_text(&p.to_text()).unwrap(), p, "{}", p.to_text());
    // each of them alone needs the new version, and none of them the old one
    let old = Sheet::propose(&s, &Wish::default());
    assert_eq!(old.version(), 1);
    let with = |f: &dyn Fn(&mut Sheet)| { let mut p = old.clone(); f(&mut p); assert_eq!(Sheet::from_text(&p.to_text()).unwrap(), p); p.version() };
    for f in [&(|p: &mut Sheet| p.unit = Unit::Inch) as &dyn Fn(&mut Sheet), &|p| p.both = true, &|p| p.places = Some(1), &|p| p.sizes[0].places = Some(3), &|p| p.title.tolerances = "x".into(), &|p| p.paper = Paper::C] { assert_eq!(with(f), 2); }
}

/// Pictures to look at: `LOOK=folder cargo test … look_at -- --ignored`
#[test]
#[ignore]
fn look_at() {
    let dir = std::env::var("LOOK").unwrap();
    let s = Solids::new(&[plate()]);
    let mut p = Sheet::propose(&s, &inch());
    let q = p.sizes.iter().find(|q| matches!(q.what, Measure::Hole { .. })).unwrap().id;
    p.get_mut(q).unwrap().tolerance = Tolerance::Fit { code: "H7".into(), limits: true };
    p.arrange(&s, Arrange::New);
    std::fs::write(format!("{dir}/inch.svg"), p.draw(&s).svg()).unwrap();
    let s = Solids::new(&[drilled()]);
    let mut p = Sheet::propose(&s, &Wish::default());
    p.set_unit(&s, Unit::Mm, true);
    let d = p.draw(&s);
    eprintln!("{:?} tight {}", d.troubles, d.sizes.iter().filter(|q| q.tight).count());
    std::fs::write(format!("{dir}/both.svg"), d.svg()).unwrap();
}
