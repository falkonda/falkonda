//! Views in their places, the frame around them, and the sheet as text.
use app_paper::*;
use crate::common::*;
use kern_math::{Vec2, Vec3};

fn desk(b: &Body, third: bool) -> (Solids, Sheet, [ViewId; 5]) {
    let s = Solids::new(std::slice::from_ref(b));
    let mut p = Sheet::new(Paper::A2, false);
    p.third = third;
    let v = p.add(What::From(Look::FRONT), v2(300.0, 200.0));
    let side = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)].map(|(x, y)| p.add(What::Beside { of: v, from: v2(x, y), onto: None }, v2(300.0 + 170.0 * if third { x } else { -x } + 7.0, 200.0 - 110.0 * if third { y } else { -y } - 9.0)));
    (s, p, [v, side[0], side[1], side[2], side[3]])
}
fn shown(d: &Drawing, v: ViewId) -> &Shown { d.views.iter().find(|x| x.view == v).unwrap() }

#[test]
fn views_stand_where_the_projection_says() {
    let b = bracket();
    for third in [false, true] {
        let (s, p, [front, right, left, above, below]) = desk(&b, third);
        let d = p.draw(&s);
        let on = |v: ViewId, q: Vec3| { let x = shown(&d, v); x.paper(x.look.at(q)) };
        // the same corner lies level in the views beside each other and upright in those above each other
        for q in [v3(60.0, 0.0, 6.0), v3(0.0, 40.0, 50.0), v3(6.0, 10.0, 35.0)] {
            for v in [right, left] { near(on(v, q).y, on(front, q).y, 1e-9, "level"); }
            for v in [above, below] { near(on(v, q).x, on(front, q).x, 1e-9, "upright"); }
        }
        // third angle: what one sees from the right stands at the right; first angle: at the left
        let way = if third { 1.0 } else { -1.0 };
        let mid = |v: ViewId| shown(&d, v).on.mid();
        assert!((mid(right).x - mid(front).x) * way > 0.0 && (mid(left).x - mid(front).x) * way < 0.0);
        assert!((mid(above).y - mid(front).y) * way < 0.0 && (mid(below).y - mid(front).y) * way > 0.0);
        // from above the front of the part is at the bottom of the view
        assert!(on(above, v3(0.0, 0.0, 0.0)).y > on(above, v3(0.0, 40.0, 0.0)).y);
    }
}

#[test]
fn views_move_only_along_their_line() {
    let (s, mut p, [front, right, _, above, _]) = desk(&bracket(), true);
    let at = |p: &Sheet, v: ViewId| { let d = p.draw(&s); let x = shown(&d, v); x.paper(x.look.at(s.bounds().center())) };
    p.move_view(right, v2(450.0, 300.0));
    assert!(at(&p, right).dist(v2(450.0, 200.0)) < 1e-9);
    // never over to the other side
    p.move_view(right, v2(100.0, 200.0));
    assert!(at(&p, right).x > 300.0);
    p.move_view(right, v2(450.0, 200.0));
    // the others go with the one they are made from
    p.move_view(front, v2(280.0, 220.0));
    assert!(at(&p, front).dist(v2(280.0, 220.0)) < 1e-9 && at(&p, right).dist(v2(430.0, 220.0)) < 1e-9 && at(&p, above).x == 280.0);
    p.view_mut(right).unwrap().loose = true;
    p.move_view(right, v2(450.0, 300.0));
    assert!(at(&p, right).dist(v2(450.0, 300.0)) < 1e-9);
    // changing the projection moves the views to their other sides
    p.view_mut(right).unwrap().loose = false;
    p.third = false;
    assert!(at(&p, right).x < 280.0 && at(&p, above).y > 220.0);
}

#[test]
fn a_detail_shows_a_piece_larger() {
    let b = plate();
    let s = Solids::new(std::slice::from_ref(&b));
    let mut p = Sheet::new(Paper::A2, false);
    let v = p.add(What::From(Look::ABOVE), v2(200.0, 150.0));
    let hole = round_at(&b, 2.25, v3(48.0, 30.0, 0.0));
    let z = p.add(What::Detail { of: v, at: hole, r: 6.0 }, v2(420.0, 150.0));
    let d = p.draw(&s);
    assert_eq!(p.scale_of(z), 2.0);
    let q = shown(&d, z);
    assert!(q.on.mid().dist(v2(420.0, 150.0)) < 1e-9 && (q.on.w() - 24.0).abs() < 1e-9);
    // the hole twice as large in its middle, and nothing outside of the circle
    let lines: Vec<&Trace> = d.items.iter().filter(|i| matches!(i.of, Tag::Line { view, .. } if view == z)).filter_map(|i| if let Draw::Line { trace, .. } = &i.draw { Some(trace) } else { None }).collect();
    assert!(lines.iter().any(|t| matches!(t, Trace::Arc { c, r, .. } if c.dist(v2(420.0, 150.0)) < 1e-9 && (r - 4.5).abs() < 1e-9)));
    for t in &lines { for k in t.points(0.1) { assert!(k.dist(v2(420.0, 150.0)) < 12.0 + 1e-6); } }
    // its name with its scale, and a ring with its letter in the view it comes from
    let words: Vec<(&Tag, &str)> = d.items.iter().filter_map(|i| if let Draw::Text(t) = &i.draw { Some((&i.of, t.text.as_str())) } else { None }).collect();
    assert!(words.contains(&(&Tag::View(z), "A (2:1)")) && words.contains(&(&Tag::From(z), "A")));
    assert!(d.items.iter().any(|i| i.of == Tag::From(z) && matches!(&i.draw, Draw::Line { trace, .. } if trace.is_closed())));
    p.view_mut(z).unwrap().scale = Some(5.0);
    assert_eq!(shown(&p.draw(&s), z).scale(), 5.0);
}

#[test]
fn the_letter_of_a_detail_stands_on_no_line() {
    let b = plate();
    let s = Solids::new(std::slice::from_ref(&b));
    // rings of all sizes in many places, so that the outline and the holes run right beside many of them
    let mut bad = vec![];
    for scale in [0.2, 0.5, 1.0, 2.0] { for r in [1, 2, 3, 5, 8, 12, 20, 30] { for n in 0..42 {
        let hole = Ref::place(v3(10.0 * (n % 7) as f64, 8.0 * (n / 7) as f64, 0.0));
        let mut p = Sheet::new(Paper::A2, false);
        p.scale = scale;
        let v = p.add(What::From(Look::ABOVE), v2(200.0, 150.0));
        let z = p.add(What::Detail { of: v, at: hole.clone(), r: r as f64 }, v2(480.0, 150.0));
        let d = p.draw(&s);
        let t = d.items.iter().find_map(|i| if let (Tag::From(o), Draw::Text(t)) = (&i.of, &i.draw) { (*o == z).then_some(t) } else { None }).unwrap();
        let (lo, hi) = (v2(t.at.x, t.at.y - t.h), v2(t.at.x + t.width(), t.at.y));
        for i in &d.items { if let (Tag::Line { .. } | Tag::From(_), Draw::Line { trace, .. }) = (&i.of, &i.draw) { for q in trace.points(0.05).windows(2) { for n in 0..=20 {
            let q = q[0].lerp(q[1], n as f64 / 20.0);
            if q.x > lo.x && q.x < hi.x && q.y > lo.y && q.y < hi.y { bad.push((scale, r, n)); }
        } } } }
    } } }
    bad.dedup();
    assert!(bad.is_empty(), "a line runs through the letter of {} rings (scale, radius, place): {bad:?}", bad.len());
}

#[test]
fn a_long_part_can_be_broken() {
    let b = rod(5.0, 400.0);
    let s = Solids::new(std::slice::from_ref(&b));
    let mut p = Sheet::new(Paper::A3, false);
    let v = p.add(What::From(Look::new(-Vec3::Y, Vec3::X).unwrap()), v2(200.0, 120.0));
    let id = p.measure(v, Measure::Distance { a: plane(&b, -Vec3::Z, 0.0), b: plane(&b, Vec3::Z, 400.0), along: Along::Straight });
    let whole = shown(&p.draw(&s), v).on;
    let wide = whole.w() > whole.h();
    p.view_mut(v).unwrap().breaks = vec![Break { up: !wide, from: -150.0, to: 150.0 }];
    let d = p.draw(&s);
    let on = shown(&d, v).on;
    // 300 are left out and a gap of 4 stays; the size still says how long it is
    near(on.w().max(on.h()), 104.0, 1e-9, "length on the paper");
    assert_eq!(words(&d, id), ["400"]);
    near(d.sizes[0].value, 400.0, 1e-9, "value");
    // two thin lines with a bend, and nothing drawn between them
    assert_eq!(d.items.iter().filter(|i| i.layer == Layer::Thin && matches!(&i.draw, Draw::Line { trace: Trace::Run(_), .. })).count(), 2);
    let mid = on.mid();
    for i in d.items.iter().filter(|i| i.layer == Layer::Visible) { assert!(i.distance(mid + if wide { v2(0.0, 5.0) } else { v2(5.0, 0.0) }) > 1.9); }
}

#[test]
fn the_title_block_fills_itself() {
    let mut b = plate();
    (b.name, b.material, b.mass) = ("Motor plate".into(), "Aluminium 6082".into(), Some(1534.2));
    let s = Solids::new(std::slice::from_ref(&b));
    let mut p = Sheet::new(Paper::A3, false);
    p.scale = 0.5;
    let says = |p: &Sheet| Cell::ALL.map(|c| p.cell(c, &s));
    assert_eq!(says(&p), ["Motor plate", "", "", "Aluminium 6082", "1.53 kg", "1:2", "", "", "ISO 2768-m", "Ra 3.2", "−0.3", "1 of 1, A3", ""]);
    (p.title.title, p.title.number, p.title.mass, p.general) = ("Plate".into(), "M-17".into(), "1.5 kg".into(), General::Fine);
    (p.title.page, p.title.pages) = (2, 3);
    let v = p.add(What::From(Look::FRONT), v2(100.0, 100.0));
    p.view_mut(v).unwrap().scale = Some(5.0);
    let t = says(&p);
    assert_eq!((t[0].as_str(), t[1].as_str(), t[4].as_str(), t[5].as_str(), t[8].as_str(), t[11].as_str()), ("Plate", "M-17", "1.5 kg", "1:2 (5:1)", "ISO 2768-f", "2 of 3, A3"));
    // every field stands inside of its box, on every paper
    for paper in Paper::ISO.into_iter().chain(Paper::ANSI) { for upright in [false, true] {
        (p.paper, p.upright) = (paper, upright);
        let d = p.draw(&s);
        assert_eq!(v2(d.w, d.h), paper.size(upright));
        for (i, c) in Cell::ALL.into_iter().enumerate() {
            let r = p.cell_box(c).grown(0.01);
            assert!(r.max.x < d.w - 9.9 && r.max.y < d.h - 9.9);
            for i in d.items.iter().filter(|x| x.of == Tag::Title(i as u8)) { let b = i.bounds(); assert!(r.has(b.min) && r.has(b.max), "{c:?} on {}: {b:?} {r:?}", paper.name()); }
        }
        // the frame is closed and leaves 20 mm at the left for binding
        let frame: Vec<&Trace> = d.items.iter().filter(|i| i.of == Tag::Frame).filter_map(|i| if let Draw::Line { trace, pen, .. } = &i.draw && *pen == 0.7 { Some(trace) } else { None }).collect();
        let has = |a: Vec2, b: Vec2| frame.iter().any(|t| { let [p, q] = t.ends(); (p.dist(a) < 1e-9 && q.dist(b) < 1e-9) || (p.dist(b) < 1e-9 && q.dist(a) < 1e-9) });
        assert!(has(v2(20.0, 10.0), v2(d.w - 10.0, 10.0)) && has(v2(20.0, 10.0), v2(20.0, d.h - 10.0)));
    } }
}

/// A sheet with one of everything.
fn full() -> (Solids, Sheet) {
    let b = plate();
    let s = Solids::new(std::slice::from_ref(&b));
    let mut p = Sheet::propose(&s, &Wish::default());
    let (v, hole, side) = (p.views[0].id, round_at(&b, 2.25, v3(48.0, 30.0, 0.0)), plane(&b, -Vec3::Y, 0.0));
    p.title.title = "Say \"plate\" \\ or\nboard".into();
    (p.title.page, p.title.pages, p.third, p.upright, p.parts) = (2, 7, true, !p.upright, true);
    let r = Ref::place(v3(0.1 + 0.2, -0.0, 1e-17));
    let z = p.add(What::Detail { of: v, at: r, r: 4.0 / 3.0 }, v2(1.0 / 3.0, 2.0));
    { let w = p.view_mut(z).unwrap(); (w.scale, w.loose, w.numbers, w.shade, w.breaks) = (Some(2.5), true, true, true, vec![Break { up: true, from: -1.5, to: 3.0 }, Break { up: false, from: 0.0, to: 0.1 }]); }
    p.add(What::Section { of: v, from: v2(0.6, 0.8), cut: Cutting { through: vec![Pass { at: hole, until: Some(r) }, Pass { at: side, until: None }], half: Some(Half::Low), way: vec![] } }, v2(5.0, 6.0));
    p.add(What::From(Look::new(v3(1.0, 2.0, 3.0), Vec3::Z).unwrap()), v2(-5.0, 6.5));
    let what = [
        Measure::Distance { a: Ref { part: Part::Rim, ..hole }, b: Ref::end(1, 1003, Vec3::X), along: Along::Up }, Measure::Coordinate { of: hole, zero: side, along: Along::Across }, Measure::Angle { a: side, b: Ref::edge(1, 1002, Vec3::Y) }, Measure::Arc { of: Ref { part: Part::Middle, ..Ref::edge(1, 1005, Vec3::Y) } },
        Measure::Turn { of: hole }, Measure::Diameter { of: hole }, Measure::Frame { of: hole, form: Form::Position, value: 0.1, round: true, most: true, to: vec!['A', 'B'] }, Measure::Frame { of: side, form: Form::FullRunout, value: 0.05, round: false, most: false, to: vec![] },
        Measure::Datum { of: side, letter: 'Ä' }, Measure::Finish { of: side, ra: 0.8, machined: Machined::No }, Measure::Note { of: None, text: "two\nrows \"and\" more".into() }, Measure::Note { of: Some(side), text: String::new() },
    ];
    let t = [Tolerance::None, Tolerance::Fit { code: "H7".into(), limits: true }, Tolerance::Fit { code: "g6".into(), limits: false }, Tolerance::Both(0.1), Tolerance::Limits { up: 0.1, lo: -0.2 }, Tolerance::Range { up: 0.3, lo: 0.0 }, Tolerance::Exact, Tolerance::Info];
    for (i, m) in what.into_iter().enumerate() {
        let id = p.measure(v, m);
        let q = p.get_mut(id).unwrap();
        q.tolerance = t[i % t.len()].clone();
        if i % 2 == 0 { (q.before, q.after) = ("n ".into(), " end".into()); }
        if i % 3 == 0 { (q.at, q.held, q.all) = (Some(v2(0.1 * i as f64, -7.0 / 3.0)), i % 2 == 0, true); }
    }
    let gone = p.sizes[0].id;
    p.remove(gone);
    (s, p)
}

#[test]
fn a_sheet_comes_back_as_it_was() {
    let (s, p) = full();
    let t = p.to_text();
    let q = Sheet::from_text(&t).unwrap();
    assert_eq!(p, q);
    assert_eq!(q.to_text(), t);
    assert_eq!(p.draw(&s), q.draw(&s));
    // numbers go on where they stopped
    let (mut p, mut q) = (p, q);
    assert_eq!(p.add(What::From(Look::FRONT), v2(0.0, 0.0)), q.add(What::From(Look::FRONT), v2(0.0, 0.0)));
    for (_, b) in zoo() { let s = Solids::new(std::slice::from_ref(&b)); let p = Sheet::propose(&s, &Wish::default()); assert_eq!(Sheet::from_text(&p.to_text()).unwrap(), p); }
    assert_eq!(Sheet::from_text(&Sheet::default().to_text()).unwrap(), Sheet::default());
}

#[test]
fn a_damaged_text_is_refused_in_words() {
    let (_, p) = full();
    let t = p.to_text();
    let no = |t: &str| Sheet::from_text(t).unwrap_err();
    assert_eq!(no(""), "This sheet is empty: not even its first line is there.");
    assert_eq!(no("sketch 1 last 4\nend\n"), "This is not the text of a sheet.");
    assert_eq!(no(&t.replacen("paper 1", "paper 9", 1)), "This sheet was saved by a newer version, which writes things this one does not know.");
    assert_eq!(no(&t[..t.len() - 4]), "The end of this sheet is missing.");
    assert_eq!(no(&t.replacen("v1 from", "v1 form", 1)), "Line 5 of this sheet is damaged: “form” means nothing here.");
    assert_eq!(no("paper 1 last 2\nv1 from front at 1 2\ns1 v1 note free \"x\"\nend\n"), "Line 3 of this sheet is damaged: the number 1 is used twice.");
    assert_eq!(no("paper 1 last 2\nv3 from front at 1 2\nend\n"), "Line 2 of this sheet is damaged: the number 3 was never given, the last one is 2.");
    assert_eq!(no("paper 1 last 2\ns1 v2 note free \"x\"\nend\n"), "This sheet is damaged: s1 stands in v2, which is not there.");
    assert_eq!(no("paper 1 last 2\nv1 beside v2 1 0 at 1 2\nv2 beside v1 1 0 at 1 2\nend\n"), "This sheet is damaged: v1 is made from itself.");
    // whatever happens to a text, it is read or refused, never more
    let mut rnd = Rnd(77);
    let c: Vec<char> = t.chars().collect();
    let (mut read, mut refused) = (0, 0);
    for _ in 0..3000 {
        let mut u = c.clone();
        for _ in 0..1 + (rnd.next() * 3.0) as usize {
            let i = (rnd.next() * u.len() as f64) as usize % u.len();
            match (rnd.next() * 4.0) as u32 { 0 => { u.remove(i); } 1 => u.insert(i, ['9', '-', ' ', '"', '\\', 'e', '\n'][(rnd.next() * 7.0) as usize % 7]), 2 => u.truncate(i + 1), _ => { let j = (rnd.next() * u.len() as f64) as usize % u.len(); u.swap(i, j); } }
        }
        match Sheet::from_text(&u.into_iter().collect::<String>()) { Ok(p) => { read += 1; assert_eq!(Sheet::from_text(&p.to_text()).unwrap(), p); } Err(e) => { refused += 1; assert!(e.ends_with(".")); } }
    }
    assert!(read > 50 && refused > 50, "{read} {refused}");
}
