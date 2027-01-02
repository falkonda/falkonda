//! Letters at the desk: typed, put down, moved, raised, bent around a shaft, and with values of the part in them.
use crate::walk::Desk;
use app_doc::steps::{Blend, Does, Letters, On, Stand};
use kern_math::Vec3;

impl Desk {
    fn text(&self) -> &Letters { self.app().work().unwrap().part.steps.iter().rev().find_map(|s| if let Does::Letters(l) = &s.does { Some(l) } else { None }).expect("there is no text") }
    fn stands(&self) -> (f64, f64) { let v = &self.app().work().unwrap().vals; let l = self.text(); (v.num(&l.x).unwrap(), v.num(&l.y).unwrap()) }
    /// The letters that only show as ink so far, by their triangles.
    fn ink(&mut self) -> Vec<[Vec3; 3]> { let a = &mut self.s.f.app; let t = a.t; a.work_mut().unwrap().inks(t).iter().flat_map(|i| i.0.to_vec()).collect() }
    fn over(&mut self, x: f64, y: f64, z: f64) -> &mut Self { let p = self.on(x, y, z); self.go(&format!("move {} {}", p.x, p.y)) }
    fn carry(&mut self, a: (f64, f64, f64), b: (f64, f64, f64)) -> &mut Self { let (p, q) = (self.on(a.0, a.1, a.2), self.on(b.0, b.1, b.2)); self.go(&format!("drag {} {} {} {}", p.x, p.y, q.x - p.x, q.y - p.y)) }
    fn gap(&self, whole: f64) -> f64 { whole - self.volume() }
}
/// The middle of what is written, and how far it reaches.
fn middle(l: &[[Vec3; 3]]) -> (Vec3, Vec3) { let (lo, hi) = l.iter().flatten().fold((Vec3::new(f64::MAX, f64::MAX, f64::MAX), Vec3::new(f64::MIN, f64::MIN, f64::MIN)), |b, p| (b.0.min(*p), b.1.max(*p))); ((lo + hi) * 0.5, hi - lo) }

#[test]
fn a_text_on_a_plate() {
    let mut d = Desk::block("text", 60.0, 40.0, 10.0);
    // the words come first: the keyboard is in their field, and they hang at the pointer
    d.tool("text3d").go("type Hello");
    assert_eq!(d.app().last.letters.words, "Hello");
    assert!(d.says("Text") && d.says("Letter height") && d.ink().is_empty());
    d.over(10.0, 5.0, 10.0);
    let (at, size) = middle(&d.ink());
    assert!(at.dist(Vec3::new(10.0, 5.0, 10.0)) < 1.0 && size.y > 4.0 && size.y < 7.0 && size.x > 12.0, "{at:?} {size:?}");
    // beside the part there is nothing to write on
    d.over(60.0, 45.0, 10.0);
    assert!(d.ink().is_empty());
    // the first click puts them there, engraved
    d.hit(10.0, 5.0, 10.0);
    assert_eq!((d.text().words.as_str(), d.stands(), &d.text().result), ("Hello", (10.0, 5.0), &Blend::Cut));
    let gone = d.gap(24000.0);
    assert!(gone > 5.0 && gone < 60.0, "{gone}, said: {}", d.told());
    // the letters are taken where they are and pulled somewhere else
    d.carry((10.0, 5.0, 10.0), (-12.0, -8.0, 10.0));
    assert_eq!(d.stands(), (-12.0, -8.0));
    d.go("wait 400");
    assert!((d.gap(24000.0) - gone).abs() < 1e-3, "{} instead of {gone}", d.gap(24000.0));
    // a click puts them elsewhere, in line with the middle of the face where that is near
    d.hit(0.4, 9.0, 10.0);
    assert_eq!(d.stands(), (0.0, 9.0));
    // to another face, and back
    d.hit(3.0, -20.0, 5.0);
    assert!(matches!(d.text().on, On::Face(f) if f.near[1] < -19.0) && (d.gap(24000.0) - gone).abs() < 1e-3, "{:?} {}", d.text().on, d.told());
    d.hit(0.0, 0.0, 10.0).go("click Emboss; wait 400");
    assert!((d.gap(24000.0) + gone).abs() < 1e-3, "{}", d.gap(24000.0));
    d.go("key Enter");
    assert_eq!(d.steps(), ["Box", "Text"]);
    d.holds(24000.0 + gone);
    // the next one is raised as well, but says something of its own
    d.tool("text3d");
    assert!(d.app().last.letters.words.is_empty() && d.app().last.letters.result == Blend::Join);
    d.go("key Esc; key Esc");
    d.go("key Ctrl Z");
    d.holds(24000.0);
}

/// Without words nothing is made, and what was typed goes back word by word before the tool does.
#[test]
fn a_text_without_words() {
    let mut d = Desk::block("no words", 60.0, 40.0, 10.0);
    d.tool("text3d").over(0.0, 0.0, 10.0);
    // something hangs at the pointer all the same, so that one sees how large it is going to be
    assert!(!d.ink().is_empty());
    d.go("key Enter");
    assert_eq!(d.told(), "Type the words first");
    d.hit(0.0, 0.0, 10.0);
    assert!(d.s.f.ui.typing() && d.says("Type what it should say") && !d.ink().is_empty(), "{}", d.told());
    d.go("key Esc");
    assert!(d.app().work().unwrap().tool.is_some(), "the first Esc only leaves the field");
    d.go("key Esc");
    assert_eq!(d.steps(), ["Box"]);
    d.holds(24000.0);

    d.tool("text3d").hit(0.0, 0.0, 10.0).go("type Top side");
    assert_eq!(d.text().words, "Top side");
    d.go("key Ctrl Z");
    assert_eq!(d.text().words, "Top ");
    d.go("type 5; key Ctrl Z; key Ctrl Y");
    assert_eq!(d.text().words, "Top 5");
    d.go("key Shift Enter; type mm");
    assert_eq!(d.text().words, "Top 5\nmm");
    // an empty line that is left over goes when the tool is done
    d.go("key Shift Enter; key Enter");
    assert_eq!((d.steps(), d.text().words.as_str()), (vec!["Box", "Text"], "Top 5\nmm"));
}

#[test]
fn around_a_shaft() {
    let mut d = Desk::empty("shaft text");
    d.tool("cylinder").go("type 30; key Tab; type 40; key Enter");
    let whole = d.volume();
    d.tool("text3d").go("type BREMSE");
    d.over(0.0, -20.0, 15.0);
    let (_, size) = middle(&d.ink());
    assert!(size.y > 1.5, "the ink does not bend: {size:?}");
    d.hit(0.0, -20.0, 15.0);
    assert_eq!(d.stands(), (0.0, 15.0), "{}", d.told());
    let gone = d.gap(whole);
    assert!(gone > 5.0 && gone < 80.0, "{gone}, said: {}", d.told());
    // too large for it: the sentence says so, and how large it may be
    let id = d.app().work().unwrap().part.steps[1].id;
    d.s.f.app.edit(|p| p.set_text(&app_doc::At::Step(id, app_doc::Key::new("tall")), "60").map_err(Into::into)).unwrap();
    d.go("wait 300");
    assert!(d.says("The letters are too large for this round face"), "{}", d.told());
    assert!(!d.ink().is_empty(), "one still sees what does not fit");
}

/// Names and sizes of the part in the words, from the menu of the field.
#[test]
fn a_text_knows_the_part() {
    let mut d = Desk::block("values", 60.0, 40.0, 10.0);
    d.s.f.app.edit(|p| { let n = p.add_param(); p.rename_param(&n, "wide")?; p.set_text(&app_doc::At::Param("wide".into()), "60").map_err(Into::into) }).unwrap();
    d.tool("text3d").go("type No");
    let put = d.s.f.ui.rect(app_ui::el::key(("values", 0usize))).unwrap().mid();
    d.go(&format!("key Space; click {} {}; click wide", put.x, put.y));
    assert_eq!(d.app().last.letters.words, "No {wide}");
    assert!(d.says("Reads \u{201c}No 60\u{201d}"));
    d.go("key Space; type mm").hit(0.0, 0.0, 10.0).go("key Enter; wait 400");
    let gone = d.gap(24000.0);
    assert_eq!(d.text().words, "No {wide} mm");
    // another number, other letters
    d.s.f.app.edit(|p| p.set_text(&app_doc::At::Param("wide".into()), "71").map_err(Into::into)).unwrap();
    d.go("wait 400");
    assert!((d.gap(24000.0) - gone).abs() > 0.1 && d.steps().len() == 2);
}

/// With nothing solid there a text stands on a plane, as bodies of its own.
#[test]
fn a_text_on_a_plane() {
    let mut d = Desk::empty("plane text");
    d.tool("text3d").go("type Oi");
    d.hit(0.0, 0.0, 0.0);
    assert_eq!((&d.text().on, &d.text().result), (&On::Top, &Blend::New), "{}", d.told());
    d.go("key Enter; wait 300");
    assert_eq!(d.app().work().unwrap().shown.len(), 3, "O, and two pieces for i");
}

/// Another end stands at the place: the letters stay, the numbers change.
#[test]
fn the_place_can_be_an_end() {
    let mut d = Desk::block("ends", 60.0, 40.0, 10.0);
    d.tool("text3d").go("type Anna").hit(0.0, 6.0, 10.0);
    let gone = d.gap(24000.0);
    let box_of = |d: &Desk| { let w = d.app().work().unwrap(); let id = w.part.steps[1].id; let q = w.writing_of(id).unwrap().1; let (lo, hi) = q.size().unwrap(); (q.place(lo).unwrap().origin(), q.place(hi).unwrap().origin()) };
    let was = box_of(&d);
    d.go("click Left; wait 400");
    let now = box_of(&d);
    assert!(d.text().stand == Stand::Left && was.0.dist(now.0) < 0.01 && was.1.dist(now.1) < 0.01, "{was:?} {now:?}");
    assert!(d.stands().0 < -4.0 && (d.gap(24000.0) - gone).abs() < 1e-3);
    // longer words now grow to the right
    let put = d.s.f.ui.rect(crate::words::line_key(0)).unwrap().mid();
    d.go(&format!("click {} {}; key End; key Space; type B", put.x, put.y));
    assert_eq!(d.text().words, "Anna B");
    let more = box_of(&d);
    assert!((more.0.x - now.0.x).abs() < 0.01 && more.1.x > now.1.x + 3.0, "{now:?} {more:?}");
}
