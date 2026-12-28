//! Whole drawings made by themselves: nothing is missing, nothing is said twice, and one can read all of it.
use app_paper::*;
use crate::common::*;
use kern_math::{Transform, Vec2};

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
        if name == "hill" { assert_eq!(l.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["A face has a free shape"]); } else { assert!(l.is_empty(), "{name}: {l:#?}"); }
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
