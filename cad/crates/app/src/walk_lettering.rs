//! Texts in a sketch at the desk: put down, written, pulled along their line, turned into lines and into bodies.
use crate::sketch::{Session, Thing};
use crate::walk::Desk;
use app_doc::app_sketch::{EntityId, Point2};
use app_doc::steps::{Does, Extrude, Lettering, Stand, Stroke};
use app_engine::lettering::whole;
use app_engine::shape::extent;

impl Desk {
    fn sess(&self) -> &Session { self.app().session().expect("no sketch is open") }
    #[track_caller]
    fn text1(&self) -> &Lettering { let [t] = &self.sess().texts[..] else { panic!("{} texts, said: {}", self.sess().texts.len(), self.told()) }; t }
    /// The box around the letters of a text.
    #[track_caller]
    fn around(&self, id: u32) -> [f64; 4] {
        let l = self.sess().letters(id).unwrap_or_else(|| panic!("{:?}", self.sess().know.texts));
        let all: Vec<_> = l.iter().flat_map(|l| l.shapes.clone()).collect();
        let (a, b) = extent(&all);
        [a.x, a.y, b.x, b.y]
    }
    fn letterer(&mut self) -> &mut Self { self.s.f.app.pencil(Some("text")); self.go("wait 20") }
    fn heave(&mut self, a: (f64, f64), b: (f64, f64)) -> &mut Self {
        let f = self.app().flat().unwrap();
        let (p, q) = (f.px(Point2::new(a.0, a.1)), f.px(Point2::new(b.0, b.1)));
        self.go(&format!("drag {} {} {} {}", p.x, p.y, q.x - p.x, q.y - p.y))
    }
    fn high(&mut self, v: &str) { let (s, id) = (self.sess().step, self.text1().id); self.s.f.app.edit(|p| p.set_text(&app_doc::At::Step(s, app_doc::Key("tall", id)), v).map_err(Into::into)).unwrap(); self.go("wait 300"); }
}

#[test]
fn a_text_on_an_empty_place() {
    let mut d = Desk::sketch("words");
    d.letterer().click(-20.0, 5.0);
    let t = d.text1().clone();
    assert_eq!((t.words.as_str(), &t.stand, d.sess().sk.entities().len()), ("Text", &Stand::Left, 1), "{}", d.told());
    assert!(d.sess().tool.is_none() && d.sess().text_picked() == Some(t.id));
    // the words are typed at once, without another click
    d.go("type Oil 5W");
    assert_eq!(d.text1().words, "Oil 5W");
    d.high("8");
    let b = d.around(t.id);
    assert!((b[0] + 20.0).abs() < 2.0 && (b[1] - 5.0).abs() < 0.2 && (b[3] - 14.0).abs() < 0.3, "{b:?}");
    // typing is one step back, putting it down is another one
    d.go("key Enter; key Ctrl Z; wait 100");
    assert_eq!(d.text1().words, "Text", "{}", d.told());
    d.go("key Ctrl Z");
    assert!(d.sess().texts.is_empty() && d.sess().sk.entities().is_empty());
    d.go("key Ctrl Shift Z; key Ctrl Shift Z; wait 100");
    assert_eq!(d.text1().words, "Oil 5W");
    // a click on a letter picks all of it, E pulls it up, and the part keeps to the text whatever it says
    let m = { let l = d.sess().letters(t.id).unwrap()[2].mid; [l.x, l.y] };
    d.go("key Esc").click(m[0], m[1]);
    assert_eq!(d.sess().sel, [Thing::Text(t.id)]);
    let area: f64 = d.sess().ink(t.id).iter().map(|i| d.sess().know.regions.list[*i].area).sum();
    d.go("key E; type 2; key Enter; wait 300");
    assert!((d.volume() - 2.0 * area).abs() < 1e-3 * area, "{} and not {}", d.volume(), 2.0 * area);
    let Does::Extrude(Extrude { shapes, .. }) = &d.app().work().unwrap().part.steps[1].does else { panic!() };
    assert_eq!(shapes.iter().map(|s| s.lines.clone()).collect::<Vec<_>>(), [vec![whole(t.id)]]);
    let step = d.app().work().unwrap().part.steps[0].id;
    let was = d.volume();
    d.s.f.app.edit(|p| { let Does::Sketch(k) = &mut p.step_mut(step).unwrap().does else { panic!() }; k.texts[0].words = "Oil 10W-40".into(); Ok(()) }).unwrap();
    d.go("wait 500");
    assert!(d.volume() > was * 1.2, "{} after {was}", d.volume());
}

#[test]
fn round_a_circle_outside_and_inside() {
    let mut d = Desk::sketch("dial");
    d.go("key C").click(0.0, 0.0).click(20.0, 0.0).go("key Esc; key Esc");
    // outside of it the text stands at the top
    let p = 20.4 / 2f64.sqrt();
    d.letterer().click(p, p).go("type AB; key Enter");
    let t = d.text1().clone();
    assert!(!d.sess().sk.entities().is_empty() && t.on == d.sess().sk.entities()[0].id.number() && t.back && t.stand == Stand::Middle, "{t:?}");
    d.high("4");
    let b = d.around(t.id);
    assert!((b[0] + b[2]).abs() < 1.0 && b[1] > 19.0 && b[3] < 24.6, "{b:?}");
    // the other side of it: inside at the bottom
    d.go("click On the other side; wait 100");
    let b = d.around(t.id);
    assert!((b[0] + b[2]).abs() < 1.0 && b[1] > -20.1 && b[3] < -15.0, "{b:?}");
    d.go("click On the other side; key Esc; wait 100");
    // pulled a quarter to the right, away from its circle as well
    d.heave((1.5, 22.0), (26.0, 0.0));
    let t = d.text1().clone();
    let (along, up): (f64, f64) = (t.shift.0.parse().unwrap(), t.lift.0.parse().unwrap());
    assert!((along - 20.0 * 1.5).abs() < 1.6 && (up - 4.0).abs() < 1.0, "{t:?}");
    d.go("key Ctrl Z; wait 100");
    assert_eq!(d.text1().shift.0, "0", "one step back is the whole pull");
    // too long for it: the card says how high it may be
    d.high("120");
    let b = d.sess().know.texts[0].1.as_ref().unwrap_err().clone();
    assert!(b.contains("The text is longer than its line"), "{b:?}");
    d.high("4");
    // the circle goes, and the text with it, but not for good
    d.go("key Esc").click(20.0, 0.0).go("key Del; wait 100");
    assert!(d.sess().texts.is_empty() && d.told().contains("gone too"), "{}", d.told());
    d.go("key Ctrl Z; wait 100");
    assert_eq!(d.text1().words, "AB");
}

#[test]
fn along_a_line_that_runs_the_other_way() {
    let mut d = Desk::sketch("leftwards");
    d.go("key L").click(30.0, 0.0).click(-30.0, 0.0).go("key Esc; key Esc; key Esc");
    d.letterer().click(10.0, 0.0).go("type Fuse; key Enter; wait 100");
    let t = d.text1().clone();
    let b = d.around(t.id);
    assert!(t.back && b[1] > -0.2 && (b[0] + b[2]).abs() < 1.5, "it can be read, and stands over the line: {t:?} {b:?}");
    d.go("click Bold; click Left; wait 100");
    let (t, b) = (d.text1().clone(), d.around(t.id));
    assert!(t.stroke == Stroke::Bold && b[0] > -30.1 && b[0] < -27.0, "{t:?} {b:?}");
    // the line gets longer, and the text goes along with its beginning
    d.go("key Esc").heave((-30.0, 0.0), (-40.0, 0.0));
    let c = d.around(t.id);
    assert!((c[0] - b[0] + 10.0).abs() < 0.6, "{b:?} {c:?}");
}

#[test]
fn letters_become_lines_and_a_text_is_deleted() {
    let mut d = Desk::sketch("lines");
    d.letterer().click(-10.0, 0.0).go("type Rb8; key Enter; wait 100");
    let (id, n) = (d.text1().id, d.sess().know.regions.list.len());
    let area: f64 = d.sess().know.regions.list.iter().map(|r| r.area).sum();
    d.go("click Turn into lines; wait 200");
    let s = d.sess();
    assert!(s.texts.is_empty() && s.sk.entities().len() > 20, "{}", d.told());
    assert!(s.sk.entities().iter().all(|e| !app_engine::lettering::is_letter(e.id.number())));
    assert_eq!(s.know.regions.list.len(), n);
    assert!((s.know.regions.list.iter().map(|r| r.area).sum::<f64>() - area).abs() < 1e-6 * area);
    assert!(s.know.regions.gaps.is_empty());
    d.go("key Ctrl Z; wait 100");
    assert_eq!(d.text1().id, id);
    // its point was there for nothing else
    let b = d.around(id);
    d.go("key Esc").click((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0).go("key Del; wait 100");
    assert!(d.sess().empty() && d.sess().texts.is_empty());
}

/// A plate with a word cut through it: all that is closed, in one pull.
#[test]
fn a_word_cut_through_a_plate() {
    let mut d = Desk::sketch("stencil");
    d.go("key R").click(-28.0, -14.0).click(28.0, 14.0).go("key Esc; key Esc");
    d.letterer().click(-20.0, -5.0).go("type NO; key Enter; wait 100");
    let id = d.text1().id;
    assert!(matches!(d.sess().sk.entity(EntityId::new(d.text1().on)), Some(_)));
    let ink: f64 = d.sess().ink(id).iter().map(|i| d.sess().know.regions.list[*i].area).sum();
    assert_eq!(d.sess().ink(id).len(), 2);
    d.go("key Esc; key E; type 3; key Enter; wait 400");
    let v = d.volume();
    assert!((v - 3.0 * (1568.0 - ink)).abs() < 1.0, "{v} and not {}", 3.0 * (1568.0 - ink));
}
