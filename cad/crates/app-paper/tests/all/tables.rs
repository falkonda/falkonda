//! Tables on a sheet: every hole with its place, lists that the app brings, and what has changed since the last time.
use app_paper::*;
use crate::common::*;
use kern_math::Vec3;

/// A part seen from above on its own sheet with all sizes.
fn sheet(b: &Body) -> (Solids, Sheet, ViewId) {
    let s = Solids::new(std::slice::from_ref(b));
    let p = Sheet::propose(&s, &Wish::default());
    let v = p.views.iter().find(|v| matches!(v.what, What::From(l) if l == Look::ABOVE)).unwrap_or(&p.views[0]).id;
    (s, p, v)
}
fn top(b: &Body) -> (Solids, Sheet, ViewId) {
    let s = Solids::new(std::slice::from_ref(b));
    let mut p = Sheet::new(Paper::A2, false);
    let v = p.add(What::From(Look::ABOVE), v2(200.0, 150.0));
    (s, p, v)
}
fn row(l: &[&str]) -> Vec<String> { l.iter().map(|s| s.to_string()).collect() }
fn texts(d: &Drawing, id: TableId) -> Vec<String> { d.items.iter().filter(|i| i.of == Tag::Table(id)).filter_map(|i| if let Draw::Text(t) = &i.draw { Some(t.text.clone()) } else { None }).collect() }
fn placed(d: &Drawing, id: TableId) -> Rect { d.tables.iter().find(|t| t.table == id).unwrap().on }

#[test]
fn a_hole_table_tells_every_hole_with_its_place_from_the_lower_left_corner() {
    let (s, mut p, v) = top(&drilled());
    let (id, room) = p.hole_table(&s, v).unwrap();
    assert!(room);
    assert_eq!(p.table_rows(&s, id), [
        row(&["Hole", "X", "Y", "Size"]),
        row(&["A1", "15", "15", "⌀10, through"]),
        row(&["B1", "35", "30", "⌀8 ↧ 12"]),
        row(&["C1", "55", "25", "⌀6, through ⌴ ⌀12 ↧ 7"]),
        row(&["D1", "70", "38", "⌀5, through ⌵ ⌀10 × 90°"]),
    ]);
    // everything of it is on the paper, and every hole has its name beside it
    let d = p.draw(&s);
    let t = texts(&d, id);
    for w in ["Holes", "A1", "D1", "⌀8 ↧ 12", "70"] { assert!(t.iter().any(|x| x == w), "{w} in {t:?}"); }
    for w in ["A1", "B1", "C1", "D1"] { assert_eq!(t.iter().filter(|x| *x == w).count(), 2, "{w} at its hole and in the table"); }
    let near_hole = d.items.iter().filter_map(|i| if let Draw::Text(t) = &i.draw && t.text == "B1" { Some(Rect::of(t.frame()).mid()) } else { None }).map(|q| q.dist(d.views[0].paper(v2(35.0, 30.0)))).fold(f64::MAX, f64::min);
    assert!(near_hole < 14.0, "{near_hole}");
}

#[test]
fn equal_holes_share_a_letter_and_slots_are_in_the_table_too() {
    let (s, mut p, v) = top(&plate());
    let (id, _) = p.hole_table(&s, v).unwrap();
    let l = p.table_rows(&s, id);
    let of = |t: &str| l.iter().filter(|r| r[0].starts_with(t)).count();
    // six on a circle, the one in their middle, and the slot
    assert_eq!((of("A"), of("B"), of("C"), l.len()), (6, 1, 1, 9), "{l:?}");
    assert_eq!(l[1], row(&["A1", "12", "30", "⌀4.5, through"]));
    assert_eq!(l[2], row(&["A2", "21", "14.412", "⌀4.5, through"]));
    assert_eq!(l[8], row(&["C1", "110", "30", "6 × 26 slot, through"]));
}

#[test]
fn one_row_for_each_size_counts_them_instead() {
    let (s, mut p, v) = top(&plate());
    let (id, _) = p.hole_table(&s, v).unwrap();
    let Lists::Holes { each, .. } = &mut p.table_mut(id).unwrap().what else { panic!() };
    *each = false;
    assert_eq!(p.table_rows(&s, id)[..2], [row(&["Hole", "Count", "Size"]), row(&["A", "6", "⌀4.5, through"])]);
    assert_eq!(texts(&p.draw(&s), id).iter().filter(|t| *t == "A").count(), 7);
}

#[test]
fn the_zero_can_be_put_on_a_hole_or_an_edge() {
    let b = drilled();
    let (s, mut p, v) = top(&b);
    let (id, _) = p.hole_table(&s, v).unwrap();
    p.zero_at(&s, id, round_at(&b, 5.0, v3(15.0, 15.0, 0.0))).unwrap();
    assert_eq!(p.table_rows(&s, id)[1][1..3], row(&["0", "0"]));
    assert_eq!(p.table_rows(&s, id)[2][1..3], row(&["20", "15"]));
    // an edge at the right gives only the way to the side
    p.zero_at(&s, id, edge_at(&b, v3(80.0, 25.0, 20.0))).unwrap();
    assert_eq!(p.table_rows(&s, id)[1][1..3], row(&["−65", "0"]));
    p.zero_at(&s, id, edge_at(&b, v3(40.0, 50.0, 20.0))).unwrap();
    assert_eq!(p.table_rows(&s, id)[1][1..3], row(&["−65", "−35"]));
}

#[test]
fn on_a_turned_part_the_zero_is_its_axis() {
    let mut l = vec![];
    for i in 0..4 { let t = std::f64::consts::FRAC_PI_2 * i as f64; l.push(hole(20.0 * t.cos(), 20.0 * t.sin(), 2.0, 8.0)); }
    let b = pull(&circle(0.0, 0.0, 30.0), 8.0, &l, step());
    let (s, mut p, v) = top(&b);
    let (id, _) = p.hole_table(&s, v).unwrap();
    assert_eq!(p.table_rows(&s, id)[1], row(&["A1", "−20", "0", "⌀4, through"]));
}

#[test]
fn a_view_without_holes_gets_no_table() {
    let (s, mut p, v) = top(&block(40.0, 30.0, 10.0));
    let was = p.clone();
    assert_eq!(p.hole_table(&s, v).unwrap_err(), "No hole is seen from the front in this view. Take the view that looks into the holes.");
    assert_eq!(p, was);
}

#[test]
fn with_the_table_the_sizes_it_repeats_go_and_nothing_is_missing() {
    for b in [drilled(), plate(), bracket(), sieve(6, 24)] {
        let (s, mut p, v) = sheet(&b);
        assert!(p.missing(&s).is_empty(), "{:?}", p.missing(&s));
        let was = p.sizes.len();
        if p.hole_table(&s, v).is_err() { continue; }
        assert!(p.sizes.len() < was, "{}: {} of {was} sizes are left", b.name, p.sizes.len());
        assert!(p.missing(&s).is_empty(), "{:?}", p.missing(&s));
    }
}

#[test]
fn a_size_with_a_fit_stays_and_its_fit_is_in_the_table() {
    let b = drilled();
    let (s, mut p, v) = top(&b);
    let q = p.measure(v, Measure::Hole { of: round_at(&b, 5.0, v3(15.0, 15.0, 0.0)) });
    p.get_mut(q).unwrap().tolerance = Tolerance::Fit { code: "H7".into(), limits: false };
    let (id, _) = p.hole_table(&s, v).unwrap();
    assert!(p.get(q).is_some());
    assert_eq!(p.table_rows(&s, id)[1][3], "⌀10 H7, through");
}

#[test]
fn a_hole_told_nowhere_else_is_missing_again_without_the_table() {
    let (s, mut p, v) = sheet(&drilled());
    let (id, _) = p.hole_table(&s, v).unwrap();
    p.remove_table(id);
    let names: Vec<String> = p.missing(&s).into_iter().map(|l| String::from(l.name)).collect();
    assert!(names.iter().any(|n| n == "A hole has no size") && names.iter().any(|n| n == "The place of a hole is missing"), "{names:?}");
}

#[test]
fn a_table_stands_free_and_stays_where_it_is_put() {
    let (s, mut p, v) = sheet(&plate());
    let ((id, _), _, room) = p.roomy(&s, |p| p.hole_table(&s, v).map(|(t, r)| ((t, 0), r))).unwrap();
    assert!(room);
    let d = p.draw(&s);
    let on = placed(&d, id);
    for q in &d.views { assert!(!q.on.meets(&on), "{on:?} stands on a view"); }
    for c in Cell::ALL { assert!(!p.cell_box(c).meets(&on)); }
    assert!(d.troubles.is_empty(), "{:?}", d.troubles);
    // nothing written lies in it that is not its own
    for i in d.items.iter().filter(|i| !matches!(i.of, Tag::Table(_) | Tag::Frame)) { if let Draw::Text(t) = &i.draw { assert!(!Rect::of(t.frame()).meets(&on), "{}", t.text); } }
    p.move_table(&s, id, v2(60.0, 40.0));
    p.arrange(&s, Arrange::All);
    assert!(placed(&p.draw(&s), id).min.dist(v2(60.0, 40.0)) < 1e-9);
    // on a view it is said to be in the way
    let mid = d.views[0].on.mid();
    p.move_table(&s, id, mid);
    assert!(p.draw(&s).troubles.iter().any(|t| t.table == Some(id)), "{:?}", p.draw(&s).troubles);
    p.free_table(&s, id);
    assert!(p.draw(&s).troubles.is_empty());
}

#[test]
fn a_long_table_stands_in_blocks_beside_each_other() {
    let (s, mut p, v) = top(&sieve(10, 24));
    let (id, _) = p.hole_table(&s, v).unwrap();
    let on = placed(&p.draw(&s), id);
    assert!(on.min.y >= 10.0 && on.max.y <= 410.0 && on.min.x >= 20.0 && on.max.x <= 584.0, "{on:?}");
    let t = texts(&p.draw(&s), id);
    assert!(t.iter().filter(|t| *t == "Size").count() > 1, "every block has its headings");
    assert_eq!(t.iter().filter(|t| t.starts_with("⌀")).count(), p.table_rows(&s, id).len() - 1);
}

#[test]
fn the_app_can_bring_a_list_of_its_own() {
    let b = drilled();
    let list = List { name: "Cut list".into(), head: vec!["No.".into(), "Profile".into(), "Length".into(), "Ends".into(), "Mass".into()], rows: vec![
        vec![Value::Count(1), Value::Text("Tube 40 × 40 × 2".into()), Value::Length(812.5), Value::Angle(45.0), Value::Mass(1980.0)],
        vec![Value::Count(2), Value::Text("Tube 20 × 20 × 1.5".into()), Value::Length(300.0), Value::Angle(90.0), Value::Mass(260.0)],
    ] };
    let s = Solids::new(&[b]).with_list(list.clone());
    let mut p = Sheet::propose(&s, &Wish::default());
    let (id, _) = p.own_table(&s, "Cut list").unwrap();
    assert_eq!(p.table_rows(&s, id)[1], row(&["1", "Tube 40 × 40 × 2", "812.5", "45°", "1.98 kg"]));
    // numbers end in one line at the right, words begin in one at the left
    let d = p.draw(&s);
    let end = |t: &str| d.items.iter().find_map(|i| if let Draw::Text(q) = &i.draw && i.of == Tag::Table(id) && q.text == t { Some((q.at.x, q.at.x + q.width())) } else { None }).unwrap();
    near(end("812.5").1, end("300").1, 1e-9, "right");
    near(end("Tube 40 × 40 × 2").0, end("Tube 20 × 20 × 1.5").0, 1e-9, "left");
    assert_eq!(p.own_table(&s, "Welds").unwrap_err(), "There is no list called Welds for this part.");
    // when the list is gone, the sheet says so instead of an empty box
    let bare = Solids::new(&[drilled()]);
    let d = p.draw(&bare);
    assert!(texts(&d, id).is_empty() && d.troubles.iter().any(|t| t.table == Some(id) && t.why == "The table Cut list is empty: this part has no such list any more."), "{:?}", d.troubles);
}

#[test]
fn a_change_gets_the_next_letter_and_says_by_itself_what_was_changed() {
    let grow = |r: f64| pull(&rounded(0.0, 0.0, 80.0, 50.0, 0.0), 20.0, &[hole(15.0, 15.0, r, 20.0)], step());
    let s = Solids::new(&[grow(5.0)]);
    let mut p = Sheet::propose(&s, &Wish::default());
    assert_eq!(p.next_change(), "A");
    assert!(p.changed(&s).is_empty());
    let (id, room) = p.write_change(&s, "First issue", "2026-12-31", "S").unwrap();
    assert!(room);
    assert_eq!(p.cell(Cell::Revision, &s), "A");
    assert!(p.changed(&s).is_empty());
    // the part grows a larger hole
    let s = Solids::new(&[grow(6.0)]);
    p.follow(&s);
    assert_eq!(p.changed(&s), ["⌀12, through was ⌀10, through"]);
    assert_eq!(p.next_change(), "B");
    p.write_change(&s, "", "2027-01-02", "S").unwrap();
    assert_eq!(p.table_rows(&s, id), [row(&["Rev.", "Change", "Date", "By"]), row(&["A", "First issue", "2026-12-31", "S"]), row(&["B", "⌀12, through was ⌀10, through", "2027-01-02", "S"])]);
    assert_eq!(p.cell(Cell::Revision, &s), "B");
    // what has changed has the letter in a triangle at it, and nothing else does
    let d = p.draw(&s);
    let with: Vec<SizeId> = p.sizes.iter().map(|q| q.id).filter(|q| words(&d, *q).iter().any(|w| w == "B")).collect();
    assert_eq!(with, p.sizes.iter().filter(|q| matches!(q.what, Measure::Hole { .. })).map(|q| q.id).collect::<Vec<_>>());
    // with the next change only its own triangles are left
    p.write_change(&s, "Other steel", "2027-01-03", "S").unwrap();
    let d = p.draw(&s);
    assert!(p.sizes.iter().all(|q| !words(&d, q.id).iter().any(|w| w == "B" || w == "C")));
}

#[test]
fn a_table_that_grows_does_not_push_another_one_onto_a_view() {
    let (s, mut p, v) = sheet(&plate());
    p.roomy(&s, |p| p.hole_table(&s, v)).unwrap();
    for i in 0..4 { p.roomy(&s, |p| p.write_change(&s, &format!("Change number {i}, which is so long that it needs more than one row of words"), "2026-12-31", "S. Smith")).unwrap(); }
    let d = p.draw(&s);
    assert!(d.troubles.is_empty(), "{:?}", d.troubles);
    assert!(!d.tables[0].on.grown(-0.1).meets(&d.tables[1].on));
}

#[test]
fn a_sheet_that_is_laid_out_anew_keeps_its_tables_and_its_changes() {
    let (s, mut p, v) = sheet(&plate());
    p.hole_table(&s, v).unwrap();
    p.write_change(&s, "First issue", "2026-12-31", "S").unwrap();
    (p.title.number, p.general) = ("77-1".into(), General::Fine);
    let n = p.anew(&s, &Wish::default());
    assert_eq!((n.title.number.as_str(), n.general, &n.changes), ("77-1", General::Fine, &p.changes));
    let holes = n.tables.iter().find(|t| matches!(t.what, Lists::Holes { .. })).expect("the hole table is gone");
    assert_eq!(n.table_rows(&s, holes.id), p.table_rows(&s, p.tables[0].id));
    assert!(n.tables.iter().any(|t| t.what == Lists::Changes));
    assert!(n.changed(&s).is_empty(), "{:?}", n.changed(&s));
    assert!(n.draw(&s).troubles.is_empty(), "{:?}", n.draw(&s).troubles);
}

#[test]
fn sizes_that_are_taken_anew_but_say_the_same_are_no_change() {
    let (s, mut p, _) = sheet(&drilled());
    p.write_change(&s, "First issue", "", "").unwrap();
    let q = p.sizes.iter().find(|q| matches!(q.what, Measure::Hole { .. })).unwrap().clone();
    p.remove(q.id);
    assert_eq!(p.changed(&s).len(), 1, "one is missing: {:?}", p.changed(&s));
    p.measure(q.view, q.what);
    assert!(p.changed(&s).is_empty(), "{:?}", p.changed(&s));
}

#[test]
fn a_sheet_that_comes_later_only_says_that_it_is_new() {
    let (s, mut p, _) = sheet(&drilled());
    p.write_change(&s, "First issue", "", "").unwrap();
    let (_, mut q, _) = sheet(&drilled());
    q.changes = p.changes.clone();
    assert_eq!(q.changed(&s), ["new sheet"]);
    q.note_change(&s, &Change { letter: "B".into(), ..Change::default() });
    assert!(q.changed(&s).is_empty() && q.sizes.iter().all(|q| q.changed.is_none()));
}

#[test]
fn the_view_with_most_holes_gets_the_table() {
    let (s, mut p, v) = sheet(&plate());
    assert_eq!(p.hole_view(&s), Some(v));
    assert!(p.hole_at(&s, v, v2(12.5, 30.0)).is_some() && p.hole_at(&s, v, v2(3.0, 3.0)).is_none(), "inside of a hole is enough");
    p.hole_table(&s, v).unwrap();
    assert_ne!(p.hole_view(&s), Some(v), "it has its table");
    let (s, p, _) = sheet(&block(20.0, 30.0, 10.0));
    assert_eq!(p.hole_view(&s), None);
}

#[test]
fn letters_of_changes_go_on_from_what_is_written() {
    let mut p = Sheet::default();
    for (now, next) in [("", "A"), ("A", "B"), ("H", "J"), ("N", "P"), ("P", "R"), ("R", "T"), ("W", "Y"), ("Y", "AA"), ("AA", "AB"), ("AY", "BA"), ("0", "1"), ("9", "10"), ("01", "02"), ("P1", "P2"), ("draft", "A")] {
        p.title.revision = now.into();
        assert_eq!(p.next_change(), next, "after {now}");
    }
}

#[test]
fn changes_that_are_taken_back_are_gone() {
    let s = Solids::new(&[drilled()]);
    let mut p = Sheet::propose(&s, &Wish::default());
    let (id, _) = p.write_change(&s, "First issue", "", "").unwrap();
    p.changes.clear();
    let d = p.draw(&s);
    assert!(texts(&d, id).is_empty() && d.troubles.is_empty(), "a list with nothing in it is not drawn");
    assert_eq!(p.cell(Cell::Revision, &s), "");
}

#[test]
fn tables_and_changes_are_kept_as_text() {
    let b = drilled();
    let (s, mut p, v) = sheet(&b);
    assert!(p.to_text().starts_with("paper 1 "), "a sheet without them is read by older versions too");
    let (h, _) = p.hole_table(&s, v).unwrap();
    p.zero_at(&s, h, round_at(&b, 5.0, v3(15.0, 15.0, 0.0))).unwrap();
    p.write_change(&s, "A \"new\" thing\nin two rows", "2026-12-31", "S").unwrap();
    p.move_table(&s, h, v2(33.0, 44.5));
    for q in &mut p.sizes { q.changed = Some("A".into()); }
    let t = p.to_text();
    assert!(t.starts_with("paper 2 "));
    assert_eq!(Sheet::from_text(&t).unwrap(), p);
    assert_eq!(Sheet::from_text(&t).unwrap().draw(&s), p.draw(&s));
    // a table of a view that is not there is refused
    let bad = t.replace(&format!("holes {v}"), "holes v9999");
    assert!(Sheet::from_text(&bad).is_err());
    p.remove_view(v);
    assert!(p.table(h).is_none());
}

#[test]
fn a_sheet_with_a_table_keeps_it_on_other_paper() {
    let (s, mut p, v) = sheet(&plate());
    let (id, _) = p.hole_table(&s, v).unwrap();
    p.change(&s, Paper::A1, false, None, false);
    let d = p.draw(&s);
    assert_eq!(p.paper, Paper::A1);
    assert!(p.table(id).is_some() && p.table_rows(&s, id).len() == 9 && d.troubles.is_empty(), "{:?}", d.troubles);
    let _ = Vec3::X;
}

/// Pictures to look at: `LOOK=folder cargo test … look_at -- --ignored`
#[test]
#[ignore]
fn look_at() {
    let Ok(dir) = std::env::var("LOOK") else { return };
    for b in [drilled(), plate(), bracket(), sieve(8, 24)] {
        let (s, mut p, v) = sheet(&b);
        let r = p.roomy(&s, |p| p.hole_table(&s, v));
        eprintln!("{} {:?} {:?}", b.name, r, p.paper);
        let _ = p.roomy(&s, |p| p.write_change(&s, "First issue", "2026-12-31", "S. Smith"));
        let _ = p.roomy(&s, |p| p.write_change(&s, "The holes for the motor moved outwards, so that its larger flange fits between them", "2027-01-02", "S. Smith"));
        let d = p.draw(&s);
        eprintln!("  {:?} tight {:?}", d.troubles, d.sizes.iter().filter(|q| q.tight).map(|q| words(&d, q.size)).collect::<Vec<_>>());
        std::fs::write(format!("{dir}/{}.svg", title_of(&b)), d.svg()).unwrap();
    }
}
fn title_of(b: &Body) -> String { format!("{}{}", b.name, b.faces.len()) }
