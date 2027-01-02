//! Everything without a mouse. A hand on the keyboard alone goes from an empty page to the file for a printer, and a screen reader is asked
//! what it would say on the way.
use crate::walk::Desk;
use app_doc::app_sketch::Point2;
use app_ui::el::key;
use app_ui::geom::Pt;
use ecad_access::{Ask, Is, Thing};

impl Desk {
    fn things(&mut self) -> (Vec<Thing>, Option<u64>) { self.s.f.things() }
    /// What a screen reader says of the thing with the keyboard.
    fn heard(&mut self) -> Option<Thing> { let (l, at) = self.things(); let at = at?; l.iter().find_map(|t| t.find(at)).cloned() }
    /// What is said by itself.
    fn aloud(&mut self) -> Vec<String> { let mut v = vec![]; for t in &self.things().0 { t.each(&mut |t| if t.loud.is_some() { v.push(t.name.clone()); }); } v }
    /// Goes to something by its name with F10 and Tab alone, as often as it takes.
    #[track_caller]
    fn tab_to(&mut self, name: &str) -> &mut Self {
        let mut met = vec![];
        for i in 0..400 {
            if self.heard().is_some_and(|t| t.name.starts_with(name)) { return self; }
            if let Some(t) = self.heard() { met.push(t.name); }
            self.go(if i == 0 { "key F10" } else { "key Tab" });
        }
        met.dedup();
        met.truncate(80);
        panic!("no way to \"{name}\" with the keyboard, only to {met:?}");
    }
    /// Goes to the picture.
    fn to_stage(&mut self) -> &mut Self { for _ in 0..9 { if self.s.f.on_stage() { break; } self.go("key F10"); } assert!(self.s.f.on_stage()); self }
    fn hand_at(&self) -> Pt { self.s.f.ui.at }
    fn mm(&self) -> Point2 { self.app().flat().unwrap().mm(self.hand_at()) }
    /// Moves the pointer of the keyboard to a place of the drawing with the arrows.
    #[track_caller]
    fn steer(&mut self, x: f64, y: f64) -> &mut Self {
        for _ in 0..600 {
            let p = self.mm();
            let (dx, dy) = (x - p.x, y - p.y);
            if dx.abs() < 1e-3 && dy.abs() < 1e-3 { return self; }
            let (way, far) = if dx.abs() > 1e-3 { (if dx > 0.0 { "Right" } else { "Left" }, dx.abs()) } else { (if dy > 0.0 { "Up" } else { "Down" }, dy.abs()) };
            let fine = crate::sketch::draw::fine(self.app().flat().unwrap().u);
            self.go(&format!("key {}{way}", if far > 10.0 * fine { "Shift " } else if far < fine - 1e-6 { "Alt " } else { "" }));
        }
        panic!("({x}, {y}) is never reached, only {:?}", self.mm());
    }
}

/// A plate with four holes, from an empty page to the file for the printer, by keyboard alone.
#[test]
fn a_plate_with_four_holes_without_a_mouse() {
    let mut d = Desk::new("reach-plate");
    d.tab_to("New project").go("key Enter; type Plate; key Enter");
    d.tab_to("Sketch").go("key Enter; wait 50");
    // where to draw is asked with keys of its own
    d.go("key 1; wait 1000");
    assert!(d.app().session().is_some());
    d.tab_to("Rectangle").go("key Enter");
    d.to_stage().steer(-40.0, -25.0).go("key Space; type 80; key Tab; type 50; key Enter; wait 50");
    assert!(d.s.f.on_stage(), "the keyboard comes back to the drawing");
    d.go("key C");
    for (x, y) in [(-30.0, -15.0), (30.0, -15.0), (30.0, 15.0), (-30.0, 15.0)] { d.steer(x, y).go("key Space; type 6; key Enter; wait 50"); }
    d.go("key Esc; key E; type 5; key Enter; wait 1000");
    let hole = std::f64::consts::PI * 9.0 * 5.0;
    assert!((d.volume() - (80.0 * 50.0 * 5.0 - 4.0 * hole)).abs() < 1e-2, "{} {}", d.volume(), d.told());
    d.go("key Esc; key Esc; key Ctrl K; type 3D print; key Enter; wait 1500");
    assert!(d.app().prints().is_some(), "{}", d.told());
    // another printer, which takes its steps as a file
    d.tab_to("Printer").go("key Enter; wait 50");
    for _ in 0..60 { if d.heard().is_some_and(|t| t.name.starts_with("Prusa MK4S")) { break; } d.go("key Down"); }
    d.go("key Enter; wait 1500");
    assert_eq!(d.app().printer().name, "Prusa MK4S");
    d.tab_to("Save the G-code").go("key Enter; wait 1000");
    assert!(d.told().contains("gcode"), "{}", d.told());
    let told = d.told().to_string();
    assert!(d.aloud().contains(&told), "it is read out");
}

/// On a part the pointer of the keyboard goes from face to face and says what it is on, and everything the mouse does with one can be done.
#[test]
fn faces_by_key() {
    let mut d = Desk::new("reach-faces");
    d.go("sample; wait 1000");
    d.to_stage();
    let mut names = std::collections::BTreeSet::new();
    let n = d.app().places().len();
    assert!(n > 12, "{n} things to pick");
    for _ in 0..n {
        d.go("key PageDown");
        let w = d.app().work().unwrap();
        assert!(w.hot.is_some(), "nothing lies at {:?}", d.hand_at());
        names.extend(d.aloud());
    }
    assert!(names.len() > 5, "{names:?}");
    // Space picks, with Shift one more
    d.go("key PageUp; key Space");
    assert_eq!(d.app().work().unwrap().sel.len(), 1);
    d.go("key PageUp; key Shift Space");
    assert_eq!(d.app().work().unwrap().sel.len(), 2);
    assert!(d.s.f.on_stage());
    // the key for menus opens the ring, and the arrows go round it
    d.go("key Shift F10; wait 10");
    assert!(d.app().ring.is_some());
    d.go("key Down");
    assert_eq!(d.heard().unwrap().is, Is::Entry);
    d.go("key Esc");
    assert!(d.app().ring.is_none());
    // turning, moving and coming nearer
    let cam = |d: &Desk| d.app().work().unwrap().scene.cam;
    let was = cam(&d);
    d.to_stage().go("key Ctrl Left");
    assert!((cam(&d).yaw - was.yaw - 15f64.to_radians()).abs() < 1e-9, "{} {}", cam(&d).yaw, was.yaw);
    d.go("key Ctrl Right; key Ctrl +");
    assert!(cam(&d).h < was.h);
    let t = cam(&d).t;
    d.go("key Ctrl Shift Right");
    assert!(cam(&d).t.dist(t) > 1.0);
}

/// What is pulled with a mouse is held with Ctrl Space and moved with the arrows.
#[test]
fn a_line_is_pulled_by_key() {
    let mut d = Desk::sketch("reach-pull");
    d.to_stage().go("key L").steer(0.0, 0.0).go("key Space").steer(20.0, 10.0).go("key Space; key Esc; key Esc");
    let end = |d: &Desk| d.app().session().unwrap().sk.entities()[0].what.points().filter_map(|p| d.app().session().unwrap().sk.point(p)).map(|p| (p.x.round(), p.y.round())).collect::<Vec<_>>();
    assert_eq!(end(&d), [(0.0, 0.0), (20.0, 10.0)]);
    d.steer(20.0, 10.0).go("key Ctrl Space").steer(30.0, 20.0).go("key Space; wait 10");
    assert_eq!(end(&d)[1], (30.0, 20.0));
    // Esc puts it back
    d.to_stage().go("key Ctrl Space").steer(10.0, 20.0).go("key Esc; wait 10");
    assert_eq!(end(&d)[1], (30.0, 20.0));
}

/// Tab hides the panels as ever, until somebody goes through the window by key or asks for it.
#[test]
fn tab_hides_the_panels_or_walks() {
    let mut d = Desk::new("reach-tab");
    d.go("sample; wait 500; key Tab");
    assert!(!d.app().left && !d.app().right);
    d.go("key Tab; key F10; key Tab; key Tab");
    assert!(d.app().left && d.app().right && d.s.f.ui.walked());
    d.go("key Esc; key Tab");
    assert!(!d.app().left);
    d.go("key Tab; key Ctrl ,; click Accessibility; move 900 500; wheel 400; click Tab goes through the whole window; key Esc; key Tab; key Tab");
    assert!(d.app().left && d.s.f.ui.walked());
}

/// A screen reader presses, types and counts, and everything stands in the order of the window.
#[test]
fn a_screen_reader_works_the_window() {
    let mut d = Desk::new("reach-reader");
    d.go("sample; wait 500");
    let (l, _) = d.things();
    let areas: Vec<&str> = l.iter().filter(|t| t.is == Is::Region).map(|t| t.name.as_str()).collect();
    assert_eq!(areas, ["Window", "Tools", "How it is made", "Your part", "What can be changed", "What can be done here"]);
    let find = |d: &mut Desk, name: &str| { let mut at = None; for t in &d.things().0 { t.each(&mut |t| if t.name == name && t.can != Default::default() { at.get_or_insert(t.clone()); }); } at.unwrap_or_else(|| panic!("nothing is called {name}")) };
    let reach = find(&mut d, "reach");
    assert!(reach.is == Is::Button || reach.is == Is::Number, "{reach:?}");
    let n = { let mut at = None; for t in &d.things().0 { t.each(&mut |t| if t.is == Is::Number && t.name == "reach" { at = Some(t.clone()); }); } at.expect("the number") };
    let (was, q) = (d.param("reach"), n.number.unwrap());
    assert!((q.now - was).abs() < 1e-9);
    d.s.f.asked(&Ask::More(n.id));
    d.go("key Enter; wait 300");
    assert!(d.param("reach") > was);
    d.s.f.asked(&Ask::Set(n.id, was + 7.0));
    d.go("wait 300");
    assert!((d.param("reach") - was - 7.0).abs() < 1e-9);
    d.s.f.asked(&Ask::Write(n.id, "3*50".into()));
    d.go("wait 300");
    assert!((d.param("reach") - 150.0).abs() < 1e-9);
    let b = find(&mut d, "Settings");
    d.s.f.asked(&Ask::Press(b.id));
    d.go("wait 10");
    assert!(d.app().sheet.is_some());
    // only what lies in front is there now
    assert!(d.things().0.iter().all(|t| t.is != Is::Region || t.name != "Tools"));
    let b = find(&mut d, "Less motion");
    assert_eq!((b.is, b.on), (Is::Switch, Some(false)));
    d.s.f.asked(&Ask::Press(b.id));
    d.go("wait 10");
    assert_eq!(find(&mut d, "Less motion").on, Some(true));
    // what has the colour of a chosen thing is read as chosen
    d.go("key Esc; step Extrude; wait 10");
    let mut on = vec![];
    for t in &d.things().0 { if t.name == "How it is made" { t.each(&mut |t| if t.on == Some(true) { on.push(t.name.clone()); }); } }
    assert!(on.iter().any(|n| n.starts_with("Extrude")), "{on:?}");
    // the view cube offers its sides in words
    d.go("key Esc");
    d.s.f.asked(&Ask::Press(key("cube")));
    d.go("wait 10");
    assert!(d.says("Look at the front"));
}

/// What is said is translated: in the language for trying every name stands between ⟦ ⟧, except names people gave, numbers and keys.
#[test]
fn a_screen_reader_speaks_the_language_of_the_window() {
    struct Back; impl Drop for Back { fn drop(&mut self) { app_ui::tongue::speak(std::sync::Arc::new(ecad_say::Language::english())); } }
    let _back = Back;
    let mut lost = std::collections::BTreeSet::new();
    let mut d = Desk::new("reach-words");
    for (page, go) in [("start", "wait 50"), ("settings", "key Ctrl ,; wait 300"), ("part", "key Esc; key Ctrl N; key Enter; wait 500"), ("commands", "key Ctrl K; wait 300"), ("sketch", "key Esc; key S; key 1; wait 1000")] {
        app_ui::tongue::speak(std::sync::Arc::new(ecad_say::Language::english()));
        d.go(go);
        app_ui::tongue::speak(std::sync::Arc::new(ecad_say::Language::trial()));
        d.s.f.app.dirty = true;
        d.go("wait 50");
        let mut n = 0;
        for t in &d.things().0 { t.each(&mut |t| for s in [&t.name, &t.more] { n += 1; if s.chars().filter(|c| c.is_alphabetic()).count() > 3 && !s.contains('⟦') && s != "Part 1" { lost.insert(format!("{page}: {s}")); } }); }
        assert!(n > 20, "{page} says next to nothing");
    }
    assert!(lost.is_empty(), "only in English:\n{}", lost.into_iter().collect::<Vec<_>>().join("\n"));
}
