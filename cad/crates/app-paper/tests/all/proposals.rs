//! Whole drawings made by themselves: nothing is missing, nothing is said twice, and one can read all of it.
use app_paper::*;
use crate::common::*;
use kern_math::{Transform, Vec2, Vec3};

fn made(b: &[Body], w: &Wish) -> (Solids, Sheet, Drawing) { let s = Solids::new(b); let p = Sheet::propose(&s, w); let d = p.draw(&s); (s, p, d) }
/// Solids that a workshop could make, and what else may come.
fn parts() -> Vec<(&'static str, Body)> { let mut l = zoo(); l.extend([("rod", rod(6.0, 80.0)), ("long plate", pull(&rounded(0.0, 0.0, 300.0, 40.0, 5.0), 5.0, &[hole(20.0, 20.0, 5.0, 5.0), hole(280.0, 20.0, 5.0, 5.0), hole(150.0, 12.0, 3.0, 5.0)], step())), ("row", pull(&rounded(0.0, 0.0, 100.0, 30.0, 0.0), 8.0, &(0..5).map(|i| hole(10.0 + 18.0 * i as f64, 11.0, 3.0, 8.0)).collect::<Vec<_>>(), step())), ("flange", flange())]); l }
/// Round, with a stepped bore and four holes around it.
fn flange() -> Body {
    let holes: Vec<Dig> = (0..4).map(|i| { let t = std::f64::consts::FRAC_PI_2 * i as f64; hole(26.0 * t.cos(), 26.0 * t.sin(), 3.0, 12.0) }).chain([seat(0.0, 0.0, 10.0, 12.0, 14.0, 5.0)]).collect();
    pull(&circle(0.0, 0.0, 35.0), 12.0, &holes, step())
}

/// A turned box: middle, half sizes and direction.
struct Plate { c: Vec2, x: Vec2, y: Vec2 }
fn plate_of(t: &Text) -> Plate { let [a, b, c, _] = t.frame(); Plate { c: (a + c) * 0.5, x: (b - a) * 0.5, y: (c - b) * 0.5 } }
impl Plate {
    fn has(&self, p: Vec2, less: f64) -> bool { let d = p - self.c; d.dot(self.x).abs() <= self.x.norm() * (self.x.norm() - less) && d.dot(self.y).abs() <= self.y.norm() * (self.y.norm() - less) }
    fn meets(&self, o: &Plate) -> bool { (0..=8).any(|i| (0..=4).any(|j| { let f = |p: &Plate| p.c + p.x * (i as f64 / 4.0 - 1.0) + p.y * (j as f64 / 2.0 - 1.0); o.has(f(self), 0.05) || self.has(f(o), 0.05) })) }
}

#[test]
fn nothing_is_missing_and_everything_can_be_read() {
    for (name, b) in parts() {
        let (s, p, d) = made(std::slice::from_ref(&b), &Wish::default());
        let l = p.missing(&s);
        if name == "hill" { assert_eq!(l.iter().map(|l| l.name.english()).collect::<Vec<_>>(), ["A face has a free shape"]); } else { assert!(l.is_empty(), "{name}: {l:#?}"); }
        assert!(d.troubles.is_empty(), "{name}: {:?}", d.troubles);
        assert_eq!(d.sizes.iter().filter(|s| s.tight).count(), 0, "{name}: {:?}", d.sizes.iter().filter(|s| s.tight).map(|s| words(&d, s.size)).collect::<Vec<_>>());
        // every text stands free: not on another one, not on a line of the part, inside of the frame
        let texts: Vec<(&Item, &Text)> = d.items.iter().filter(|i| i.layer == Layer::Sizes).filter_map(|i| if let Draw::Text(t) = &i.draw { Some((i, t)) } else { None }).collect();
        for (i, (a, t)) in texts.iter().enumerate() {
            let me = plate_of(t);
            for (b, u) in &texts[i + 1..] { assert!(!me.meets(&plate_of(u)) || a.of == b.of, "{name}: “{}” on “{}”", t.text, u.text); }
            for q in t.frame() { assert!(q.x > 20.0 && q.x < d.w - 10.0 && q.y > 10.0 && q.y < d.h - 10.0, "{name}: “{}” outside", t.text); }
            for l in d.items.iter().filter(|i| i.layer == Layer::Visible) { if let Draw::Line { trace, .. } = &l.draw { for w in trace.points(0.05).windows(2) { for k in 0..=20 { assert!(!me.has(w[0].lerp(w[1], k as f64 / 20.0), 0.1), "{name}: “{}” on a line", t.text); } } } }
        }
        // views do not touch each other or the title block
        for (i, a) in d.views.iter().enumerate() {
            for b in &d.views[i + 1..] { assert!(!a.on.grown(3.0).meets(&b.on), "{name}"); }
            assert!(!a.on.meets(&p.cell_box(Cell::Title)) && !a.on.meets(&p.cell_box(Cell::Number)) && a.on.min.x > 20.0 && a.on.min.y > 10.0 && a.on.max.x < d.w - 10.0 && a.on.max.y < d.h - 10.0, "{name}: {:?}", a.on);
        }
    }
}

/// A plain block has nothing inside its outlines, and the small view of the whole still stands beside them.
#[test]
fn a_plain_block_has_its_views_side_by_side() {
    let mut seen = 0;
    for (x, y, z) in [(60.0, 40.0, 20.0), (40.0, 40.0, 40.0), (200.0, 90.0, 4.0), (10.0, 90.0, 60.0), (35.0, 30.0, 8.0), (500.0, 400.0, 300.0)] {
        for paper in [None, Some(Paper::A4), Some(Paper::A3)] {
            let (_, p, d) = made(&[pull(&rounded(0.0, 0.0, x, y, 0.0), z, &[], step())], &Wish { paper, ..Wish::default() });
            for (i, a) in d.views.iter().enumerate() { for b in &d.views[i + 1..] { assert!(!a.on.meets(&b.on), "{x} {y} {z} {paper:?}: {:?} {:?}", a.on, b.on); } }
            if p.views.iter().any(|v| v.what == What::From(Look::iso())) { seen += 1; }
        }
    }
    assert!(seen > 16, "{seen}");
}

#[test]
fn no_size_can_be_left_out() {
    for (name, b) in parts() {
        let (s, p, _) = made(std::slice::from_ref(&b), &Wish { flat: true, ..Wish::default() });
        let before = p.missing(&s).len();
        for q in &p.sizes {
            let mut o = p.clone();
            o.remove(q.id);
            let l = o.missing(&s);
            assert!(l.len() > before, "{name}: {:?} says nothing new", q.what);
            assert!(l.iter().all(|l| !l.name.is_empty() && !l.why.is_empty() && !l.on.is_empty()));
            // and what the list offers instead makes it whole again
            for k in &l { o.cure(k); }
            assert_eq!(o.missing(&s).len(), before, "{name}: {:?}", q.what);
        }
    }
}

/// All words of the sizes of a drawing, in the order of the alphabet.
fn all_words(p: &Sheet, d: &Drawing) -> Vec<String> { let mut l: Vec<String> = p.sizes.iter().map(|q| words(d, q.id).join(" | ")).collect(); l.sort(); l }

#[test]
fn the_sizes_are_those_of_a_workshop() {
    let say = |b: &Body| { let (_, p, d) = made(std::slice::from_ref(b), &Wish::default()); all_words(&p, &d) };
    let sorted = |l: &[&str]| { let mut l: Vec<String> = l.iter().map(|s| s.to_string()).collect(); l.sort(); l };
    assert_eq!(say(&block(30.0, 20.0, 10.0)), sorted(&["30", "20", "10"]));
    // the block: its size, four holes with their notes, and two sizes to each
    assert_eq!(say(&drilled()), sorted(&["80", "50", "20", "15", "15", "35", "30", "55", "25", "70", "38", "⌀10, through", "⌀8 ↧ 12", "⌀6, through | ⌴ ⌀12 ↧ 7", "⌀5, through | ⌵ ⌀10 × 90°"]));
    // the shaft: length, steps from the nearer end, the groove by its width, four diameters, round and chamfer
    assert_eq!(say(&shaft()), sorted(&["100", "30", "30", "45", "3", "⌀20", "⌀30", "⌀24", "⌀16", "R2", "1×45°"]));
    // the bracket is the same on both sides of its middle, so its holes are told by how far they are apart
    assert_eq!(say(&bracket()), sorted(&["60", "50", "40", "6", "6", "20", "45", "35", "2× ⌀6, through", "2× ⌀6, through", "R5", "R11"]));
    assert_eq!(say(&ball(10.0)), sorted(&["S⌀20"]));
    assert_eq!(say(&tube(10.0, 0.4, 30.0)), sorted(&["30", "⌀20", "⌀19.2, through"]));
    let row = say(&parts().into_iter().find(|p| p.0 == "row").unwrap().1);
    assert!(row.contains(&"4× 18".to_string()) && row.contains(&"5× ⌀6, through".to_string()) && row.len() == 7, "{row:?}");
    let flange = say(&flange());
    assert_eq!(flange, sorted(&["12", "⌀70", "⌀20, through | ⌴ ⌀28 ↧ 5", "4× ⌀6, through", "⌀52"]));
}

#[test]
fn a_section_goes_through_what_is_hidden() {
    let cuts = |b: &Body| { let (_, p, d) = made(std::slice::from_ref(b), &Wish::default()); (p.views.iter().filter(|v| matches!(v.what, What::Section { .. })).count(), d) };
    assert_eq!(cuts(&block(30.0, 20.0, 10.0)).0, 0);
    assert_eq!(cuts(&bracket()).0, 0);
    let (n, d) = cuts(&drilled());
    assert_eq!(n, 1);
    // blind hole, seat and sink are all opened up: no outline of any of them is hidden, and each has its two walls in the section
    let v = d.views.iter().find(|v| d.items.iter().any(|i| i.of == Tag::View(v.view) && i.layer == Layer::Hatch)).unwrap();
    for x in [31.0, 39.0, 49.0, 61.0, 52.0, 58.0, 67.5, 72.5] { assert!(d.items.iter().any(|i| i.layer == Layer::Visible && matches!((&i.of, &i.draw), (Tag::Line { view, .. }, Draw::Line { trace: Trace::Line { a, b }, .. }) if *view == v.view && (v.view(*a).x - x).abs() < 1e-6 && (v.view(*b).x - x).abs() < 1e-6)), "no wall at {x}"); }
    assert_eq!(cuts(&plate()).0, 1);
    assert_eq!(cuts(&flange()).0, 1);
}

#[test]
fn wishes_are_kept() {
    let b = plate();
    let (_, p, _) = made(std::slice::from_ref(&b), &Wish { paper: Some(Paper::A2), scale: Some(2.0), third: true, flat: true, ..Wish::default() });
    assert_eq!((p.paper, p.upright, p.scale, p.third), (Paper::A2, false, 2.0, true));
    assert!(!p.views.iter().any(|v| v.shade));
    let (_, p, _) = made(std::slice::from_ref(&b), &Wish { upright: Some(true), ..Wish::default() });
    assert!(p.upright);
    // a part far too large for the scale still gets a sheet
    let (_, p, d) = made(&[block(3000.0, 2000.0, 100.0)], &Wish { paper: Some(Paper::A4), scale: Some(1.0), ..Wish::default() });
    assert!(p.paper == Paper::A4 && !d.items.is_empty());
    for (w, s) in [(3.0, 1.0..=50.0), (3000.0, 0.02..=0.1), (40_000.0, 0.0001..=0.01)] { let (_, p, _) = made(&[block(w, 0.7 * w, 0.2 * w)], &Wish::default()); assert!(s.contains(&p.scale) && SCALES.contains(&p.scale), "{w}: {}", p.scale); }
}

#[test]
fn several_bodies_get_numbers_and_a_list() {
    let mut l = vec![placed(block(60.0, 40.0, 10.0), 1, Transform::IDENTITY)];
    l[0].name = "Base".into();
    for (i, x) in [10.0, 50.0].into_iter().enumerate() { let mut p = placed(rod(4.0, 30.0), 2 + i as u64, Transform::translation(v3(x, 20.0, 10.0))); (p.part, p.name, p.mass) = (2, "Pin".into(), Some(11.8)); l.push(p); }
    let (s, p, d) = made(&l, &Wish::default());
    assert!(p.parts && p.sizes.len() == 3 && p.missing(&s).is_empty(), "{:?}", p.missing(&s));
    let text = |of: &dyn Fn(&Tag) -> bool| -> Vec<&str> { d.items.iter().filter(|i| of(&i.of)).filter_map(|i| if let Draw::Text(t) = &i.draw { Some(t.text.as_str()) } else { None }).collect() };
    let rows = [0, 1].map(|n| text(&|t| *t == Tag::Part(n)));
    // the number stands in the list and in its circle, and beside it how many there are: one base, two pins
    assert!(rows[0].iter().filter(|t| **t == "1").count() == 3 && rows[0].contains(&"Base") && rows[1].iter().filter(|t| **t == "2").count() == 3, "{rows:?}");
    assert!(rows[1].contains(&"Pin") && rows[1].contains(&"11.8 g"));
    assert_eq!(p.cell(Cell::Mass, &s), "");
}

#[test]
fn nothing_gives_an_empty_sheet() {
    let (s, p, d) = made(&[], &Wish::default());
    assert!(p.views.is_empty() && p.missing(&s).is_empty() && !d.items.is_empty());
    let (_, p, _) = made(&[Body::default()], &Wish::default());
    assert!(p.views.is_empty());
}

fn texts(d: &Drawing) -> Vec<&str> { d.items.iter().filter_map(|i| if let Draw::Text(t) = &i.draw { Some(t.text.as_str()) } else { None }).collect() }
#[test]
fn an_assembly_is_cut_open_and_every_part_told_once() {
    let all = Solids::new(&unit()).called("Bearing unit");
    let mut s = Sheet::propose(&all, &Wish::default());
    let cut = s.views.iter().find(|v| matches!(v.what, What::Section { .. })).expect("nothing is cut").id;
    let d = s.draw(&all);
    assert_eq!(s.missing(&all), vec![]);
    assert!(d.sizes.iter().all(|m| !m.tight));
    // each number stands once in a circle, and the bearing of two rings counts as one piece
    let mut on: Vec<usize> = d.items.iter().filter_map(|i| if let (Tag::Part(n), Draw::Line { trace, .. }) = (i.of, &i.draw) && trace.is_closed() { Some(n as usize) } else { None }).collect();
    on.sort_unstable();
    assert_eq!(on.len(), 5, "{on:?}");
    on.dedup();
    assert_eq!(on.len(), 5);
    let t = texts(&d);
    assert!(["Bearing unit", "Housing", "Screw M4 × 14", "Bearing 12 × 32 × 11"].iter().all(|w| t.contains(w)), "{t:?}");
    let row = |name: &str| { let i = t.iter().position(|w| *w == name).unwrap(); t[i + 1..i + 4].to_vec() };
    assert_eq!((row("Bearing 12 × 32 × 11"), row("Screw M4 × 14")), (vec!["Steel", "33.3 g", "1"], vec!["Steel", "2.58 g", "4"]));
    assert!(t.contains(&"⌀60") && t.contains(&"70"));
    // the shaft and the screws stay whole, the others are cut
    let told = |s: &Sheet| s.cut_parts(&all, cut).into_iter().map(|(_, n, w)| (n, w)).collect::<Vec<_>>();
    assert_eq!(told(&s).iter().map(|(n, w)| (n.as_str(), *w)).collect::<Vec<_>>(), [("Housing", false), ("Cover", false), ("Shaft", true), ("Bearing 12 × 32 × 11", false), ("Screw M4 × 14", true)]);
    // one can cut the shaft too, and that is kept in the file
    let flat = |s: &Sheet| s.draw(&all).items.iter().filter(|i| i.layer == Layer::Hatch).count();
    let was = flat(&s);
    s.leave_whole(&all, cut, 2, false);
    assert!(!told(&s)[2].1 && flat(&s) > was);
    assert_eq!(Sheet::from_text(&s.to_text()).unwrap(), s);
    s.leave_whole(&all, cut, 2, true);
    assert!(told(&s)[2].1 && s.view(cut).unwrap().turned.is_empty());
}
#[test]
fn a_part_no_view_shows_is_told() {
    let mut l = unit();
    let mut magnet = placed(block(2.0, 2.0, 2.0), 99, Transform::translation(v3(14.0, 0.0, 8.0)));
    (magnet.part, magnet.name) = (9, "Magnet".into());
    l.push(magnet);
    let all = Solids::new(&l);
    let mut s = Sheet::propose(&all, &Wish::default());
    let cut = s.views.iter().find(|v| matches!(v.what, What::Section { .. })).unwrap().id;
    s.remove_view(cut);
    let l = s.missing(&all);
    assert!(l.iter().any(|l| l.name == "No view shows part 6, Magnet") && !l.iter().any(|l| l.name.ends_with("Cover")), "{l:?}");
}

/// Every body by itself, one above the other.
fn stacked() -> Vec<Body> { unit().into_iter().enumerate().map(|(i, b)| Body { apart: Some(Vec3::new(0.0, 0.0, 60.0 * i as f64)), ..b }).collect() }
fn circles(d: &Drawing) -> Vec<usize> {
    let mut on: Vec<usize> = d.items.iter().filter_map(|i| if let (Tag::Part(n), Draw::Line { trace, .. }) = (i.of, &i.draw) && trace.is_closed() { Some(n as usize) } else { None }).collect();
    on.sort_unstable();
    on
}

#[test]
fn an_assembly_is_shown_pulled_apart() {
    let all = Solids::new(&stacked()).called("Bearing unit");
    assert!(all.opens() && !Solids::new(&unit()).opens());
    assert_eq!(Sheet::propose_all(&Solids::new(&unit()), &Wish::default()).len(), 1);
    let l = Sheet::propose_all(&all, &Wish::default());
    assert_eq!(l.len(), 2);
    assert_eq!((l[1].title.page, l[1].title.pages), (2, 2));
    let (mut s, v) = (l[1].clone(), l[1].views[0].id);
    assert!(s.is_apart(v) && !l[0].views.iter().any(|v| l[0].is_apart(v.id)));
    // every part has its number there too, on the paper and beside each other
    let d = s.draw(&all);
    assert_eq!(circles(&d), [0, 1, 2, 3, 4]);
    let paper = s.size();
    assert!(d.items.iter().all(|i| { let b = i.bounds(); b.min.x >= 0.0 && b.min.y >= 0.0 && b.max.x <= paper.x && b.max.y <= paper.y }));
    // the first sheet is as it would be without
    assert_eq!(l[0].views, Sheet::propose(&Solids::new(&unit()).called("Bearing unit"), &Wish::default()).views);
    for (i, s) in l.iter().enumerate() { assert_eq!(s.missing_beside(&all, &[&l[1 - i]]), vec![]); }
    assert_eq!(Sheet::from_text(&s.to_text()).unwrap(), s);
    // a view made from it is pulled apart as well; a part is measured there, but not from one part to another
    let side = s.add(What::From(Look::FRONT), Vec2::new(100.0, 100.0));
    s.view_mut(side).unwrap().apart = true;
    let below = s.add(What::Beside { of: side, from: Vec2::new(0.0, 1.0), onto: None }, Vec2::new(100.0, 200.0));
    assert!(s.is_apart(below));
    let seen = s.solids_of(&all, side);
    let ring = |b: usize| (0..200).filter_map(|e| seen.edge_ref(b, e)).find(|r| s.guess(&all, below, r).is_ok_and(|m| matches!(m, Measure::Diameter { .. } | Measure::Hole { .. }))).expect("no round edge");
    let (a, b) = (ring(0), ring(1));
    assert!(s.guess(&all, below, &a).is_ok());
    assert!(s.between(&all, side, &a, &b, None).unwrap_err().contains("pulled apart"));
    let m = s.guess(&all, below, &a).unwrap();
    s.measure(below, m);
    let was = s.clone();
    assert_eq!(s.follow(&all), vec![]);
    assert_eq!(s, was, "nothing changed, so nothing moves");
}

#[test]
fn a_long_list_of_parts_has_sheets_of_its_own() {
    let one = unit().swap_remove(0);
    let many: Vec<Body> = (0..70_u64).map(|i| Body { id: i + 1, part: i + 1, piece: None, name: format!("Part number {i}"), place: Some(Transform::translation(Vec3::new(90.0 * (i % 9) as f64, 90.0 * (i / 9) as f64, 0.0))), apart: Some(Vec3::new(20.0 * (i % 9) as f64, 20.0 * (i / 9) as f64, 0.0)), ..one.clone() }).collect();
    let all = Solids::new(&many).called("Many");
    let l = Sheet::propose_all(&all, &Wish::default());
    assert_eq!(l.iter().map(|s| s.list).collect::<Vec<_>>(), [0, 0, 1, 2, 3]);
    assert!(!l[0].parts && !l[1].parts && circles(&l[0].draw(&all)).is_empty());
    assert_eq!(circles(&l[1].draw(&all)), (0..70).collect::<Vec<_>>());
    // every part stands in the list once, in order
    let names: Vec<String> = l[2..].iter().flat_map(|s| texts(&s.draw(&all)).into_iter().filter(|t| t.starts_with("Part number")).map(str::to_string).collect::<Vec<_>>()).collect();
    assert_eq!(names, (0..70).map(|i| format!("Part number {i}")).collect::<Vec<_>>());
    for s in &l { assert_eq!(Sheet::from_text(&s.to_text()).unwrap(), *s); }
    // wider paper takes more of them
    let mut wide = l[2].clone();
    wide.change(&all, Paper::A2, false, None, false);
    assert_eq!((wide.list, wide.list_pages(&all)), (1, 1));
    assert_eq!(wide.again(&all, &Wish::default()).list, 1);
    // and a list that is cut off says so
    let mut s = Sheet::new(Paper::A4, false);
    s.parts = true;
    assert!(!s.list_fits(&all));
    assert!(s.draw(&all).troubles.iter().any(|t| t.why.contains("have no row")), "{:?}", s.draw(&all).troubles);
}

#[test]
fn a_part_behind_another_goes_further_out() {
    // a small part goes up a little and still stands right behind a large one, seen from the front, the right and above
    let (large, small) = (unit().swap_remove(0), unit().swap_remove(1));
    let size = |b: &Body| b.at.iter().fold(0.0_f64, |m, p| m.max(p.norm()));
    let k = size(&large) * 3.0;
    let grown = Body { at: large.at.iter().map(|p| *p * 3.0).collect(), edges: vec![], faces: vec![], face: vec![0; large.tri.len()], id: 1, part: 1, piece: Some(1), ..large };
    let back = Vec3::new(-1.0, 1.0, -1.0) * k;
    let l = [grown, Body { id: 2, part: 2, piece: Some(2), place: Some(Transform::translation(back)), apart: Some(Vec3::new(0.0, 0.0, 1.0)), ..small }];
    let all = Solids::new(&l).called("Hidden");
    let s = Sheet::propose_apart(&all, &Wish::default()).unwrap();
    assert_eq!(circles(&s.draw(&all)), [0, 1]);
    assert_eq!(s.views[0].what, What::From(Look::iso()), "from the usual corner");
}
