//! What sizes say, against numbers worked out by hand, and what happens to them when the part changes.
use app_paper::*;
use crate::common::*;
use kern_math::{Vec2, Vec3};

const X: Vec3 = Vec3::X;
const Y: Vec3 = Vec3::Y;
const Z: Vec3 = Vec3::Z;

/// A sheet with one view of a body.
struct Desk { all: Solids, sheet: Sheet, v: ViewId }
impl Desk {
    fn new(b: &Body, l: Look) -> Self { let all = Solids::new(std::slice::from_ref(b)); let mut sheet = Sheet::new(Paper::A2, false); let v = sheet.add(What::From(l), v2(290.0, 180.0)); Self { all, sheet, v } }
    fn add(&mut self, m: Measure) -> SizeId { self.sheet.measure(self.v, m) }
    /// The value and the words of a size, or what is wrong with it.
    fn says(&mut self, m: Measure) -> Result<(f64, Vec<String>), ecad_say::Said> { let id = self.add(m); self.look(id) }
    fn look(&self, id: SizeId) -> Result<(f64, Vec<String>), ecad_say::Said> {
        let d = self.sheet.draw(&self.all);
        if let Some(t) = d.troubles.iter().find(|t| t.size == Some(id)) { assert!(words(&d, id).is_empty()); return Err(t.why.clone()); }
        Ok((d.sizes.iter().find(|s| s.size == id).unwrap().value, words(&d, id)))
    }
    fn with(&mut self, m: Measure, t: Tolerance) -> Vec<String> { let id = self.add(m); self.sheet.get_mut(id).unwrap().tolerance = t; self.look(id).unwrap().1 }
}
fn dist(a: Ref, b: Ref, along: Along) -> Measure { Measure::Distance { a, b, along } }
#[track_caller]
fn is(got: Result<(f64, Vec<String>), ecad_say::Said>, v: f64, w: &[&str]) { let (x, t) = got.unwrap(); assert!((x - v).abs() < 1e-9, "{x} is not {v}"); assert_eq!(t, w); }

#[test]
fn distances() {
    let b = block(30.0, 20.0, 10.0);
    let mut d = Desk::new(&b, Look::FRONT);
    is(d.says(dist(plane(&b, -X, 0.0), plane(&b, X, 30.0), Along::Across)), 30.0, &["30"]);
    is(d.says(dist(plane(&b, X, 30.0), plane(&b, -X, 0.0), Along::Straight)), 30.0, &["30"]);
    is(d.says(dist(plane(&b, Z, 10.0), plane(&b, -Z, 0.0), Along::Up)), 10.0, &["10"]);
    // one edge has a length; a corner and a face; two corners at an angle, level, upright and straight
    let (e, c, f) = (edge_at(&b, v3(15.0, 0.0, 10.0)), Ref::end(1, edge_at(&b, v3(15.0, 0.0, 0.0)).id, Vec3::ZERO), Ref::end(1, edge_at(&b, v3(15.0, 0.0, 10.0)).id, v3(30.0, 0.0, 10.0)));
    is(d.says(dist(e, e, Along::Straight)), 30.0, &["30"]);
    is(d.says(dist(c, plane(&b, X, 30.0), Along::Straight)), 30.0, &["30"]);
    is(d.says(dist(c, f, Along::Across)), 30.0, &["30"]);
    is(d.says(dist(c, f, Along::Up)), 10.0, &["10"]);
    is(d.says(dist(c, f, Along::Straight)), 1000f64.sqrt(), &["31.623"]);
    // between holes, and from a hole to a side
    let b = drilled();
    let mut d = Desk::new(&b, Look::ABOVE);
    let (p, q) = (round_at(&b, 5.0, v3(15.0, 15.0, 0.0)), round_at(&b, 4.0, v3(35.0, 30.0, 0.0)));
    is(d.says(dist(p, q, Along::Straight)), 25.0, &["25"]);
    is(d.says(dist(p, q, Along::Up)), 15.0, &["15"]);
    is(d.says(dist(plane(&b, -X, 0.0), q, Along::Straight)), 35.0, &["35"]);
    // to the far side of a hole
    is(d.says(dist(plane(&b, -X, 0.0), Ref { part: Part::Rim, ..q }, Along::Across)), 39.0, &["39"]);
}

#[test]
fn notes_at_holes_tell_everything() {
    let b = drilled();
    let mut d = Desk::new(&b, Look::ABOVE);
    let hole = |r: f64, x: f64, y: f64| Measure::Hole { of: round_at(&b, r, v3(x, y, 0.0)) };
    is(d.says(hole(5.0, 15.0, 15.0)), 10.0, &["⌀10, through"]);
    is(d.says(hole(4.0, 35.0, 30.0)), 8.0, &["⌀8 ↧ 12"]);
    is(d.says(hole(3.0, 55.0, 25.0)), 6.0, &["⌀6, through", "⌴ ⌀12 ↧ 7"]);
    // the wide part belongs to the same hole
    is(d.says(hole(6.0, 55.0, 25.0)), 6.0, &["⌀6, through", "⌴ ⌀12 ↧ 7"]);
    is(d.says(hole(2.5, 70.0, 38.0)), 5.0, &["⌀5, through", "⌵ ⌀10 × 90°"]);
    // from below the wide parts lie behind
    let mut u = Desk::new(&b, Look::FRONT);
    is(u.says(hole(4.0, 35.0, 30.0)), 8.0, &["⌀8 ↧ 12"]);
    let b = plate();
    let mut d = Desk::new(&b, Look::ABOVE);
    let m = Measure::Hole { of: round_at(&b, 2.25, v3(48.0, 30.0, 0.0)) };
    is(d.says(m.clone()), 4.5, &["6× ⌀4.5, through"]);
    let id = d.add(m.clone());
    d.sheet.get_mut(id).unwrap().all = false;
    is(d.look(id), 4.5, &["⌀4.5, through"]);
    assert_eq!(d.with(m, Tolerance::Fit { code: "H8".into(), limits: true }), ["+0.018", "6× ⌀4.5 H8", "through", "0"].map(String::from).to_vec().into_iter().collect::<Vec<_>>());
}

#[test]
fn threads_have_their_name() {
    let mut b = drilled();
    let set = |b: &mut Body, r: f64, t: Thread| for f in &mut b.faces { if matches!(f.sits, Sits::Cylinder { r: q, .. } if q == r) { f.thread = Some(t.clone()); } };
    set(&mut b, 5.0, Thread { name: "M12".into(), d: 12.0, depth: None });
    set(&mut b, 4.0, Thread { name: "M10×1".into(), d: 10.0, depth: Some(9.0) });
    let mut d = Desk::new(&b, Look::ABOVE);
    is(d.says(Measure::Hole { of: round_at(&b, 5.0, v3(15.0, 15.0, 0.0)) }), 10.0, &["M12, through"]);
    is(d.says(Measure::Hole { of: round_at(&b, 4.0, v3(35.0, 30.0, 0.0)) }), 8.0, &["M10×1 ↧ 9", "⌀8 ↧ 12"]);
    // three quarters of a thin circle around each, as wide as the thread
    let draw = d.sheet.draw(&d.all);
    for r in [6.0, 5.0] { assert!(draw.items.iter().any(|i| i.layer == Layer::Thin && matches!(&i.draw, Draw::Line { trace: Trace::Arc { r: q, sweep, .. }, .. } if (q - r).abs() < 1e-9 && (sweep.abs() - 1.5 * std::f64::consts::PI).abs() < 1e-9)), "{r}"); }
}

#[test]
fn circles_of_holes() {
    let b = plate();
    let mut d = Desk::new(&b, Look::ABOVE);
    let of = round_at(&b, 2.25, v3(48.0, 30.0, 0.0));
    is(d.says(Measure::Circle { of }), 36.0, &["⌀36"]);
    // from the upright middle line to the next hole
    is(d.says(Measure::Turn { of }), 30.0, &["30°"]);
    assert!(d.says(Measure::Circle { of: round_at(&b, 8.0, v3(30.0, 30.0, 0.0)) }).unwrap_err().contains("does not lie on a circle"));
    // four holes that all lie on the middle lines have no angle
    let holes: Vec<Dig> = [(80.0, 50.0, 4.0), (50.0, 80.0, 4.0), (20.0, 50.0, 4.0), (50.0, 20.0, 4.0), (50.0, 50.0, 10.0)].map(|(x, y, r)| hole(x, y, r, 8.0)).to_vec();
    let b = pull(&rounded(0.0, 0.0, 100.0, 100.0, 0.0), 8.0, &holes, step());
    let mut d = Desk::new(&b, Look::ABOVE);
    assert_eq!(d.says(Measure::Turn { of: round_at(&b, 4.0, v3(50.0, 80.0, 0.0)) }).unwrap_err(), "A hole lies on the middle line, so that there is no angle to tell.");
    // five holes, the first one 20 degrees up
    let holes: Vec<Dig> = (0..5).map(|i| { let t = (20.0 + 72.0 * i as f64).to_radians(); hole(50.0 + 30.0 * t.cos(), 50.0 + 30.0 * t.sin(), 4.0, 8.0) }).collect();
    let b = pull(&rounded(0.0, 0.0, 100.0, 100.0, 0.0), 8.0, &holes, step());
    let mut d = Desk::new(&b, Look::ABOVE);
    let of = round_at(&b, 4.0, v3(50.0, 80.0, 0.0));
    is(d.says(Measure::Circle { of }), 60.0, &["⌀60"]);
    let (v, w) = d.says(Measure::Turn { of }).unwrap();
    // the nearest line after which a hole comes: 90 + 2 is the hole at 92
    assert!((v - 2.0).abs() < 1e-6 && w == ["2°"], "{v} {w:?}");
}

#[test]
fn radii_and_diameters() {
    let b = plate();
    let mut d = Desk::new(&b, Look::ABOVE);
    is(d.says(Measure::Radius { of: round_at(&b, 6.0, v3(6.0, 6.0, 0.0)) }), 6.0, &["4× R6"]);
    is(d.says(Measure::Radius { of: round_at(&b, 4.0, v3(66.0, 12.0, 0.0)) }), 4.0, &["8× R4"]);
    is(d.says(Measure::Diameter { of: round_at(&b, 8.0, v3(30.0, 30.0, 0.0)) }), 16.0, &["⌀16"]);
    let b = shaft();
    for l in [Look::FRONT, Look::ABOVE] { let mut d = Desk::new(&b, l); is(d.says(Measure::Diameter { of: round_at(&b, 10.0, v3(0.0, 0.0, 10.0)) }), 20.0, &["⌀20"]); }
    let mut d = Desk::new(&b, Look::FRONT);
    is(d.says(Measure::Radius { of: round_at(&b, 2.0, v3(0.0, 0.0, 72.0)) }), 2.0, &["R2"]);
    is(d.says(Measure::Chamfer { of: round_at(&b, 0.0, Vec3::ZERO) }), 1.0, &["1×45°"]);
    is(d.says(dist(plane(&b, -Z, 0.0), plane(&b, Z, 100.0), Along::Straight)), 100.0, &["100"]);
    let b = ball(10.0);
    let mut d = Desk::new(&b, Look::iso());
    is(d.says(Measure::Diameter { of: round_at(&b, 10.0, Vec3::ZERO) }), 20.0, &["S⌀20"]);
    is(d.says(Measure::Radius { of: round_at(&b, 10.0, Vec3::ZERO) }), 10.0, &["SR10"]);
    let b = ring(20.0, 5.0);
    let mut d = Desk::new(&b, Look::FRONT);
    is(d.says(Measure::Diameter { of: round_at(&b, 5.0, Vec3::ZERO) }), 10.0, &["⌀10"]);
}

#[test]
fn angles_and_arcs() {
    // a wedge with 30 degrees at the left, 60 at the right
    let h = 30f64.to_radians().tan() * 60.0;
    let b = pull(&poly(&[(0.0, 0.0), (60.0 + h / 60f64.to_radians().tan(), 0.0), (60.0, h)]), 10.0, &[], step());
    let mut d = Desk::new(&b, Look::ABOVE);
    let side = |x: f64, y: f64| edge_at(&b, v3(x, y, 10.0));
    let (low, left, right) = (side(36.0, 0.0), side(30.0, h / 2.0), side(60.0 + 0.5 * h / 60f64.to_radians().tan(), h / 2.0));
    for (a, c, v, w) in [(low, left, 30.0, "30°"), (right, low, 60.0, "60°"), (left, right, 90.0, "90°")] { let (x, t) = d.says(Measure::Angle { a, b: c }).unwrap(); assert!((x - v).abs() < 1e-9 && t == [w], "{x} {t:?}"); }
    // the full angle of a cone
    let b = cone(10.0, 24.0);
    let mut d = Desk::new(&b, Look::FRONT);
    let c = round_at(&b, 0.0, v3(0.0, 0.0, 24.0));
    let (v, w) = d.says(Measure::Angle { a: c, b: c }).unwrap();
    assert!((v - 2.0 * (10f64 / 24.0).atan().to_degrees()).abs() < 1e-9 && w == ["45.24°"]);
    // a quarter of a circle of 6
    let b = plate();
    let mut d = Desk::new(&b, Look::ABOVE);
    let e = edge_at(&b, v3(6.0 - 6.0 * 0.5f64.sqrt(), 6.0 - 6.0 * 0.5f64.sqrt(), 10.0));
    let (v, w) = d.says(Measure::Arc { of: e }).unwrap();
    assert!((v - 3.0 * std::f64::consts::PI).abs() < 1e-9 && w == ["⌒9.425"], "{v} {w:?}");
}

#[test]
fn tolerances_are_written_as_usual() {
    let b = block(20.0, 20.0, 10.0);
    let mut d = Desk::new(&b, Look::FRONT);
    let m = || dist(plane(&b, -X, 0.0), plane(&b, X, 20.0), Along::Across);
    let mut w = |t: Tolerance| d.with(m(), t);
    assert_eq!(w(Tolerance::Fit { code: "h6".into(), limits: false }), ["20 h6"]);
    assert_eq!(w(Tolerance::Fit { code: "H7".into(), limits: true }), ["+0.021", "20 H7", "0"]);
    assert_eq!(w(Tolerance::Both(0.1)), ["20 ±0.1"]);
    assert_eq!(w(Tolerance::Limits { up: 0.2, lo: -0.05 }), ["+0.2", "20", "−0.05"]);
    assert_eq!(w(Tolerance::Limits { up: 0.2, lo: -0.2 }), ["20 ±0.2"]);
    assert_eq!(w(Tolerance::Range { up: 0.2, lo: -0.05 }), ["20.2", "19.95"]);
    assert_eq!(w(Tolerance::Exact), ["20"]);
    assert_eq!(w(Tolerance::Info), ["(20)"]);
    assert_eq!(Tolerance::Fit { code: "H7".into(), limits: false }.limits(20.0), Ok(Some((0.021, 0.0))));
    assert!(Tolerance::Fit { code: "H99".into(), limits: false }.limits(20.0).is_err());
    // an exact one has a frame around it
    let id = d.add(m());
    d.sheet.get_mut(id).unwrap().tolerance = Tolerance::Exact;
    let p = d.sheet.draw(&d.all);
    assert!(p.items.iter().any(|i| i.of == Tag::Size(id) && matches!(&i.draw, Draw::Line { trace: Trace::Run(l), .. } if l.len() == 5)));
    let s = d.sheet.get_mut(id).unwrap();
    (s.tolerance, s.before, s.after) = (Tolerance::None, "2× ".into(), " A/F".into());
    assert_eq!(d.look(id).unwrap().1, ["2× 20 A/F"]);
    // fits get their table beside the title block
    let p = d.sheet.draw(&d.all);
    let words: Vec<&str> = p.items.iter().filter(|i| i.of == Tag::Frame).filter_map(|i| if let Draw::Text(t) = &i.draw { Some(t.text.as_str()) } else { None }).collect();
    for w in ["Fit", "20 H7", "+0.021", "20 h6", "−0.013"] { assert!(words.contains(&w), "{w} is not in {words:?}"); }
}

#[test]
fn signs_and_words() {
    let b = plate();
    let mut d = Desk::new(&b, Look::ABOVE);
    let of = round_at(&b, 2.25, v3(48.0, 30.0, 0.0));
    let frame = |of: Ref| Measure::Frame { of, form: Form::Position, value: 0.2, round: true, most: true, to: vec!['A', 'B'] };
    // by itself it has a line of its own
    assert_eq!(d.says(frame(of)).unwrap().1, ["⌖", "⌀0.2 Ⓜ", "A", "B"]);
    // with a note at the hole it hangs below that, and so does the letter of a datum
    let mut d = Desk::new(&b, Look::ABOVE);
    let (h, _) = (d.add(Measure::Hole { of }), (d.add(frame(of)), d.add(Measure::Datum { of, letter: 'C' })));
    assert_eq!(d.look(h).unwrap().1, ["6× ⌀4.5, through", "⌖", "⌀0.2 Ⓜ", "A", "B", "C"]);
    assert_eq!(d.sheet.draw(&d.all).sizes.len(), 1);
    let side = plane(&b, -Y, 0.0);
    assert_eq!(d.says(Measure::Datum { of: side, letter: 'A' }).unwrap().1, ["A"]);
    assert_eq!(d.says(Measure::Finish { of: side, ra: 1.6, machined: Machined::Yes }).unwrap().1, ["Ra 1.6"]);
    assert_eq!(d.says(Measure::Frame { of: plane(&b, Z, 10.0), form: Form::Flat, value: 0.05, round: false, most: false, to: vec![] }).unwrap().1, ["▱", "0.05"]);
    assert_eq!(d.says(Measure::Note { of: Some(side), text: "Mill this side first\nthen turn it".into() }).unwrap().1, ["Mill this side first", "then turn it"]);
    assert_eq!(d.says(Measure::Note { of: None, text: "Remove all burrs".into() }).unwrap().1, ["Remove all burrs"]);
    // on a face that is seen from the front the line ends in a dot, elsewhere in an arrow
    let p = d.sheet.draw(&d.all);
    assert!(p.troubles.is_empty());
    let zero = plane(&b, -X, 0.0);
    is(d.says(Measure::Coordinate { of: round_at(&b, 8.0, v3(30.0, 30.0, 0.0)), zero, along: Along::Across }), 30.0, &["30"]);
    is(d.says(Measure::Coordinate { of: zero, zero, along: Along::Across }), 0.0, &["0"]);
    for f in Form::ALL { assert!(has_letter(f.sign()) && !f.name().is_empty()); }
}

#[test]
fn what_makes_no_sense_is_said_in_words() {
    let b = drilled();
    let mut d = Desk::new(&b, Look::ABOVE);
    let (p, z) = (round_at(&b, 5.0, v3(15.0, 15.0, 0.0)), plane(&b, Z, 20.0));
    let mut no = |m: Measure, why: &str| assert_eq!(d.says(m).unwrap_err(), why);
    no(dist(z, p, Along::Straight), "This face is seen from the front here. Its place shows in a view from the side.");
    no(dist(plane(&b, -X, 0.0), plane(&b, -Y, 0.0), Along::Straight), "They are not parallel, so there is no one distance between them.");
    no(dist(p, p, Along::Straight), "Both lie on top of each other here.");
    no(dist(plane(&b, X, 80.0), plane(&b, X, 80.0), Along::Across), "Both lie in one line here, so that there is nothing to measure.");
    no(Measure::Diameter { of: z }, "It has no diameter of its own. Take it from a round edge.");
    no(Measure::Hole { of: z }, "There is no hole here.");
    no(Measure::Chamfer { of: z }, "This is not an edge that was cut off.");
    no(Measure::Angle { a: plane(&b, -X, 0.0), b: plane(&b, X, 80.0) }, "They are parallel, so there is no angle between them.");
    no(Measure::Radius { of: Ref::face(1, 9999, Vec3::ZERO) }, "What it was taken from is gone.");
    let mut d = Desk::new(&b, Look::iso());
    assert!(d.says(Measure::Hole { of: p }).unwrap_err().contains("at an angle"));
}

#[test]
fn sizes_follow_the_part() {
    let make = |w: f64, r: f64| pull(&rounded(0.0, 0.0, w, 40.0, 0.0), 10.0, &[hole(20.0, 20.0, r, 10.0), hole(w - 20.0, 20.0, r, 10.0)], step());
    let b = make(80.0, 5.0);
    let mut d = Desk::new(&b, Look::ABOVE);
    let (one, two) = (round_at(&b, 5.0, v3(20.0, 20.0, 0.0)), round_at(&b, 5.0, v3(60.0, 20.0, 0.0)));
    let (long, gap, note) = (d.add(dist(plane(&b, -X, 0.0), plane(&b, X, 80.0), Along::Across)), d.add(dist(one, two, Along::Across)), d.add(Measure::Hole { of: two }));
    d.sheet.arrange(&d.all, Arrange::All);
    // somebody puts the size of the gap somewhere else
    let before = d.sheet.draw(&d.all);
    d.sheet.move_size(&d.all, gap, v2(290.0, 230.0)).unwrap();
    let at = |p: &Drawing, id: SizeId| p.sizes.iter().find(|s| s.size == id).unwrap().on;
    let p = d.sheet.draw(&d.all);
    assert!((at(&p, gap).y - 230.0).abs() < 1e-9 && (at(&p, gap).x - 290.0).abs() < 1e-9, "{:?}", at(&p, gap));
    assert_eq!(at(&p, long), at(&before, long));
    d.sheet.arrange(&d.all, Arrange::All);
    assert_eq!(at(&d.sheet.draw(&d.all), gap), at(&p, gap));
    // the part becomes longer and its holes larger; the numbers of its faces are the same
    let c = make(100.0, 6.0);
    d.all = Solids::new(std::slice::from_ref(&c));
    assert!(d.sheet.follow(&d.all).is_empty());
    is(d.look(long), 100.0, &["100"]);
    is(d.look(gap), 60.0, &["60"]);
    is(d.look(note), 12.0, &["2× ⌀12, through"]);
    // the text stays as far from the holes as it was put
    near(at(&d.sheet.draw(&d.all), gap).y, 230.0, 1e-9, "the moved text");
    assert!(d.sheet.get(gap).unwrap().held);
    d.sheet.free_size(gap);
    assert!(d.sheet.get(gap).unwrap().at.is_none());
}

#[test]
fn a_size_whose_face_is_gone_says_so() {
    let b = drilled();
    let mut d = Desk::new(&b, Look::ABOVE);
    let (hole, side) = (round_at(&b, 5.0, v3(15.0, 15.0, 0.0)), plane(&b, -X, 0.0));
    let (gone, here) = (d.add(dist(side, hole, Along::Across)), d.add(dist(side, plane(&b, X, 80.0), Along::Across)));
    let c = pull(&rounded(0.0, 0.0, 80.0, 50.0, 0.0), 20.0, &[], step());
    d.all = Solids::new(std::slice::from_ref(&c));
    let t = d.sheet.follow(&d.all);
    assert_eq!(t.len(), 1);
    assert_eq!((t[0].size, t[0].why.english()), (Some(gone), "Distance: what it was taken from is gone."));
    assert!(!d.all.has(&hole) && d.all.has(&side));
    let p = d.sheet.draw(&d.all);
    assert!(words(&p, gone).is_empty() && words(&p, here) == ["80"] && p.troubles.len() == 1);
    // it comes back when the face does
    d.all = Solids::new(std::slice::from_ref(&b));
    assert!(d.sheet.follow(&d.all).is_empty() && d.look(gone).unwrap().0 == 15.0);
}

#[test]
fn faces_that_share_a_number_are_told_apart_by_their_place() {
    // a kernel may give two pieces of a cut face the same name
    let mut b = drilled();
    for f in &mut b.faces { if matches!(f.sits, Sits::Cylinder { .. }) { f.id = 500; } }
    let mut d = Desk::new(&b, Look::ABOVE);
    let side = plane(&b, -X, 0.0);
    for (x, y, v) in [(15.0, 15.0, 15.0), (35.0, 30.0, 35.0), (70.0, 38.0, 70.0)] { is(d.says(dist(side, Ref::face(1, 500, v3(x, y, 10.0)), Along::Across)), v, &[&format!("{v}")]); }
}

#[test]
fn a_picked_line_gives_what_to_measure() {
    let b = plate();
    let d = Desk::new(&b, Look::ABOVE);
    let p = d.sheet.draw(&d.all);
    let v = &p.views[0];
    // a click on the rim of the bore
    let at = v.paper(v2(38.0, 30.0));
    let Some(Item { of: Tag::Line { of, .. }, .. }) = p.pick(at, 1.0) else { panic!("nothing there") };
    let r = d.all.line_ref(&v.look, *of, v.view(at), 1.0 / v.scale()).unwrap();
    let mut e = Desk::new(&b, Look::ABOVE);
    is(e.says(Measure::Diameter { of: r }), 16.0, &["⌀16"]);
    // one close to the end of the lower side is that corner
    let at = v.paper(v2(6.3, 0.0));
    let Some(Item { of: Tag::Line { of, .. }, .. }) = p.pick(at, 0.5) else { panic!("nothing there") };
    let r = d.all.line_ref(&v.look, *of, v.view(at), 1.0).unwrap();
    assert!(r.part == Part::End && (r.near.x - 6.0).abs() < 1e-9 && r.near.y.abs() < 1e-9, "{r:?}");
    let back: Vec2 = v.view(v.paper(v2(12.5, 7.0)));
    assert!(back.dist(v2(12.5, 7.0)) < 1e-12);
}
