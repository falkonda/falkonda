//! Uses the program as somebody at the desk would: keys, clicks and typing, on the real kernel. No window and no
//! graphics card is needed, so this runs everywhere.
use crate::app::App;
use crate::front::Front;
use crate::set::{Homes, Settings};
use crate::shot::{Pocket, Script};
use crate::sketch::Session;
use app_doc::app_sketch::{ConKind, Constraint, Point2, Sketch};
use app_draw::{Power, Size};
use app_ui::geom::Pt;
use std::path::PathBuf;

/// A desk with an empty drawer: settings and projects of its own, gone when the test is over.
pub struct Desk { pub s: Script, pub home: PathBuf }
impl Drop for Desk { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.home); } }
impl Desk {
    pub fn new(name: &str) -> Self {
        let home = std::env::temp_dir().join(format!("cad-walk-{}-{name}", std::process::id()));
        let homes = Homes { config: home.join("config"), data: home.join("data") };
        let mut f = Front::new(Settings::default(), homes, Box::new(Pocket::default())).unwrap();
        f.stall = Some(1000.0);
        f.app.look_at_shelf();
        let mut d = Self { s: Script::new(f, Size { w: 1600, h: 940 }, 1.0, Power::Thrifty), home };
        d.s.rest().unwrap();
        d
    }
    /// An empty part with a sketch open on the top plane.
    pub fn sketch(name: &str) -> Self { let mut d = Self::new(name); d.go("click New project; key Enter; key Shift S; key 1"); assert!(d.app().session().is_some(), "no sketch is open"); d }
    pub fn go(&mut self, script: &str) -> &mut Self { for l in script.split([';', '\n']) { if let Err(e) = self.s.run(l.trim()) { panic!("{}: {e}", l.trim()); } self.usable(l.trim()); } self }
    /// Wherever a test goes: everything that does something has a name and can be reached without a mouse.
    fn usable(&mut self, after: &str) {
        let f = &mut self.s.f;
        let mut bad: Vec<String> = f.things().0.iter().flat_map(|t| t.nameless().into_iter().map(|t| format!("no name: {:?} at {:?} {:?} {}", t.is, t.place.map(f32::round), t.kids.iter().map(|k| &k.name).collect::<Vec<_>>(), t.more)).collect::<Vec<_>>()).collect();
        bad.extend(f.ui.out_of_reach().into_iter().map(|s| format!("only with a mouse: {s}")));
        assert!(bad.is_empty(), "after \"{after}\" not everybody can use this:\n{}", bad.join("\n"));
    }
    pub fn app(&self) -> &App { &self.s.f.app }
    fn open(&self) -> &Session { self.app().session().expect("no sketch is open") }
    fn sk(&self) -> &Sketch { &self.open().sk }
    /// A place of the drawing on the screen.
    #[track_caller]
    fn px(&self, x: f64, y: f64) -> Pt { let f = self.app().flat().unwrap(); let p = f.px(Point2::new(x, y)); assert!(f.room.has(p), "({x}, {y}) lies beside the stage"); p }
    pub fn click(&mut self, x: f64, y: f64) -> &mut Self { let p = self.px(x, y); self.go(&format!("click {} {}", p.x, p.y)) }
    fn click_too(&mut self, x: f64, y: f64) -> &mut Self { let p = self.px(x, y); self.go(&format!("click {} {} +shift", p.x, p.y)) }
    fn drag(&mut self, a: (f64, f64), b: (f64, f64)) -> &mut Self { let (p, q) = (self.px(a.0, a.1), self.px(b.0, b.1)); self.go(&format!("drag {} {} {} {}", p.x, p.y, q.x - p.x, q.y - p.y)) }
    /// Where a point of the part is on the screen.
    pub fn on(&self, x: f64, y: f64, z: f64) -> Pt { self.app().work().unwrap().seen_at(kern_math::Vec3::new(x, y, z)) }
    /// What a parameter is now.
    pub fn param(&self, name: &str) -> f64 { self.app().work().unwrap().vals.of(name).unwrap() }
    /// Whether these words stand somewhere on the screen.
    pub fn says(&self, words: &str) -> bool { self.s.place(words, 0).is_some() }
    pub fn told(&self) -> &str { self.app().say.as_ref().map_or("", |s| s.text.english()) }
    fn sizes(&self) -> Vec<f64> { self.sk().constraints().iter().filter(|c| c.kind.is_size() && !c.driven && !c.quiet).map(|c| c.value).collect() }
    fn size(&self, f: impl Fn(&ConKind) -> bool) -> &Constraint { self.sk().constraints().iter().find(|c| f(&c.kind)).expect("no such size") }
    pub fn volume(&self) -> f64 { self.app().work().unwrap().shown.iter().map(|s| s.solid.body.mass().unwrap().volume).sum() }
}
/// Compares numbers that went through a solver.
fn near(a: &[f64], b: &[f64]) -> bool { a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6) }

#[test]
fn a_plate_from_nothing() {
    let mut d = Desk::sketch("plate");
    d.go("key R").click(0.0, 0.0).go("type 60; key Tab; type 40; key Enter");
    assert!(near(&d.sizes(), &[60.0, 40.0]), "{:?}", d.sizes());
    assert_eq!((d.sk().entities().len(), d.open().know.regions.list.len(), d.open().know.state.free), (4, 1, 0));
    // with the pointer somewhere else, the numbers count from where it points
    let (a, b) = (d.px(-5.0, -8.0), d.px(-30.0, -30.0));
    d.go(&format!("click {} {}; move {} {}; type 20; key Tab; type 15; key Enter", a.x, a.y, b.x, b.y));
    assert!(near(&d.sizes(), &[60.0, 40.0, 20.0, 15.0]), "{:?}", d.sizes());
    d.go("key Ctrl Z");
    assert!(near(&d.sizes(), &[60.0, 40.0]), "{:?}", d.sizes());
    // the tool stays in the hand, Esc puts it down, and then the panel says how things stand
    assert_eq!(d.open().tool.as_ref().map(|t| t.id()), Some("rect"));
    d.go("key Esc");
    assert!(d.open().tool.is_none() && d.says("Everything is held"));
    d.go("key E; type 12; key Enter");
    assert!(d.app().session().is_none());
    assert!((d.volume() - 60.0 * 40.0 * 12.0).abs() < 1e-3, "{}", d.volume());
}

#[test]
fn a_sketch_goes_back_to_where_it_began_and_no_further() {
    let mut d = Desk::sketch("back");
    d.go("key C").click(0.0, 0.0).go("type 20; key Enter").click(40.0, 0.0).go("type 8; key Enter; key Esc");
    assert!(near(&d.sizes()[..], &[20.0, 8.0]) || d.sizes().len() == 3, "{:?}", d.sizes());
    assert_eq!(d.sk().entities().len(), 2);
    d.go("key Ctrl Z");
    assert_eq!(d.sk().entities().len(), 1);
    d.go("key Ctrl Z; key Ctrl Z; key Ctrl Z; key Ctrl Z");
    assert!(d.open().empty());
    assert_eq!(d.told(), "This is how it was when you opened the sketch");
    d.go("key Ctrl Y");
    assert_eq!(d.sk().entities().len(), 1);
    // Esc lets go of one thing after another, but never of the sketch
    for _ in 0..4 { d.go("key Esc"); }
    assert!(d.app().session().is_some() && d.told().starts_with("You are still in the sketch"));
    d.go("key Enter");
    assert!(d.app().session().is_none());
}

#[test]
fn an_empty_sketch_leaves_nothing_behind() {
    let mut d = Desk::sketch("empty");
    d.go("key Enter");
    let w = d.app().work().unwrap();
    assert!(w.sketch.is_none() && w.part.steps.is_empty() && !w.past.can_undo());
}

/// Two lines that nothing holds, one above the other.
fn two_lines(name: &str) -> Desk {
    let mut d = Desk::sketch(name);
    d.go("key L").click(5.0, 10.0).click(55.0, 24.0).go("key Esc").click(8.0, 60.0).click(48.0, 40.0).go("key Esc; key Esc");
    assert!(d.open().tool.is_none() && d.sk().entities().len() == 2);
    d
}

#[test]
fn rules_come_from_what_is_picked() {
    let mut d = two_lines("rules");
    d.click(30.0, 17.0).click_too(28.0, 50.0);
    assert_eq!(d.open().sel.len(), 2);
    assert!(d.says("2 lines") && d.says("What should be true for them?"));
    d.go("click Parallel");
    assert!(d.sk().constraints().iter().any(|c| matches!(c.kind, ConKind::Parallel(..))));
    // it holds: one is turned, the other goes along
    d.go("key Esc").drag((55.0, 24.0), (62.0, 5.0));
    let way = |i: usize| { let g = d.sk().piece(d.sk().entities()[i].id).unwrap(); let v = g.end() - g.start(); v.y.atan2(v.x) };
    assert!((way(0) - way(1)).rem_euclid(std::f64::consts::PI).min(std::f64::consts::PI - (way(0) - way(1)).rem_euclid(std::f64::consts::PI)) < 1e-6);
}

#[test]
fn what_cannot_be_says_why_and_offers_a_way() {
    let mut d = Desk::sketch("fight");
    d.go("key R").click(0.0, 0.0).go("type 60; key Tab; type 40; key Enter; key Esc");
    // two sides that are held at 60 and 40 cannot be equally long
    d.click(30.0, 0.0).click_too(60.0, 20.0);
    let was = d.sk().clone();
    d.go("click Equal");
    let f = d.open().fight.as_ref().expect("nothing was refused");
    assert!(!f.why.is_empty() && !f.ways.is_empty(), "{:?}", f.why);
    assert_eq!(*d.sk(), was, "a refusal changes nothing");
    d.go("key Esc");
    assert!(d.open().fight.is_none());
}

#[test]
fn a_number_that_does_not_fit_says_the_nearest_that_does() {
    let mut d = Desk::sketch("room");
    d.go("key R").click(0.0, 0.0).go("type 60; key Tab; type 40; key Enter; key Esc");
    d.go("key F").click(60.0, 40.0).go("type 5; key Enter; key Esc");
    let r = d.size(|k| matches!(k, ConKind::Rad(_))).id;
    assert_eq!(d.sk().constraint(r).unwrap().value, 5.0);
    let at = d.app().session().unwrap().size_item(r).unwrap().at;
    d.go(&format!("double {} {}; type 70; key Enter", at.x, at.y));
    let q = d.open().slip.as_ref().expect("70 was taken");
    assert!(q.best.is_some_and(|b| b > 20.0 && b <= 40.0), "{:?}", q.best);
    assert_eq!(d.sk().constraint(r).unwrap().value, 5.0);
}

#[test]
fn sums_and_names_drive_other_sizes() {
    let mut d = Desk::sketch("names");
    d.go("key R").click(0.0, 0.0).go("type 60; key Tab; type 40; key Enter; key Esc");
    let (w, h) = { let l: Vec<_> = d.sk().constraints().iter().filter(|c| c.kind.is_size()).map(|c| (c.id, c.value)).collect(); (l.iter().find(|c| c.1 == 60.0).unwrap().0, l.iter().find(|c| c.1 == 40.0).unwrap().0) };
    d.s.f.app.name_size(w, 0);
    d.s.f.app.dirty = true;
    d.go("type width; key Enter");
    assert_eq!(d.sk().constraint(w).unwrap().name.as_deref(), Some("width"));
    let at = d.open().size_item(h).unwrap().at;
    d.go(&format!("double {} {}; type width/2; key Enter", at.x, at.y));
    assert!(near(&d.sizes(), &[60.0, 30.0]), "{:?}, said: {}", d.sizes(), d.told());
    let at = d.open().size_item(w).unwrap().at;
    d.go(&format!("double {} {}; type 80; key Enter", at.x, at.y));
    assert!(near(&d.sizes(), &[80.0, 40.0]), "{:?}", d.sizes());
    // the name cannot go while it is used
    d.s.f.app.name_size(w, 0);
    d.go("key Ctrl A; key Del; key Enter");
    assert!(d.open().naming.as_ref().is_some_and(|n| n.why.is_some()));
}

#[test]
fn what_can_move_is_said_and_can_be_held() {
    let mut d = Desk::sketch("loose");
    d.go("key C").click(20.0, 12.0).go("type 10; key Enter; key Esc");
    assert_eq!(d.open().know.state.free, 2);
    assert!(d.says("2 things can still move"));
    let list = d.open().ways.list.clone().expect("the ways are not there");
    assert_eq!(list.len(), 2);
    d.go("click Hold both here");
    assert_eq!(d.open().know.state.free, 0);
    assert!(d.says("Everything is held"));
}

#[test]
fn a_drag_moves_what_is_loose_and_a_size_what_is_held() {
    let mut d = Desk::sketch("drag");
    d.go("key C").click(20.0, 12.0).go("type 10; key Enter; key Esc");
    let c = d.sk().entities()[0].what.centre().unwrap();
    d.drag((20.0, 12.0), (31.0, 25.0));
    let p = d.sk().point(c).unwrap();
    assert!(p.dist(Point2::new(31.0, 25.0)) < 0.5, "{p:?}");
    assert_eq!(d.sizes(), [10.0]);
    d.go("key Ctrl Z");
    assert!(d.sk().point(c).unwrap().dist(Point2::new(20.0, 12.0)) < 0.5);
    // a plate that is held: pulling its side changes the number behind it
    let mut d = Desk::sketch("lever");
    d.go("key R").click(0.0, 0.0).go("type 60; key Tab; type 40; key Enter; key Esc").drag((60.0, 25.0), (72.0, 25.0));
    assert!(d.sizes()[0] > 70.0 && d.sizes()[0] < 74.0 && d.sizes()[1] == 40.0, "{:?}", d.sizes());
    assert!(d.told().contains("is now"), "{}", d.told());
    d.go("key Ctrl Z");
    assert!(near(&d.sizes(), &[60.0, 40.0]));
}

#[test]
fn trim_offset_round_and_mirror() {
    let mut d = Desk::sketch("change");
    // a line across a circle: what is outside goes
    d.go("key C").click(0.0, 0.0).go("type 40; key Enter; key L").click(-35.0, 3.0).click(35.0, 9.0).go("key Esc; key Esc; key T").click(30.0, 8.6).go("key Esc");
    let g = d.sk().entities().iter().find(|e| e.what.is_line()).and_then(|e| d.sk().piece(e.id)).unwrap();
    assert!((g.start().norm().max(g.end().norm()) - 35.13).abs() < 0.2 && g.start().norm().min(g.end().norm()) < 20.01, "{g:?}");
    let mut d = Desk::sketch("offset");
    d.go("key R").click(0.0, 0.0).go("type 60; key Tab; type 40; key Enter; key Esc; key O").click(60.0, 20.0).go("type 3; key Enter; key Esc");
    assert_eq!(d.open().know.regions.list.len(), 2, "a frame and what is inside");
    let mut d = Desk::sketch("mirror");
    d.go("key L").click(0.0, -20.0).click(0.0, 30.0).go("key Esc").click(8.0, 5.0).click(30.0, 18.0).go("key Esc; key Esc").click(19.0, 11.5).go("click Mirror").click(0.0, 22.0).go("key Esc");
    assert_eq!(d.sk().entities().len(), 3, "{}", d.told());
}

/// A face is picked and a number typed, digit by digit: the thickness follows, and one step back undoes it.
#[test]
fn a_picked_face_takes_a_typed_number() {
    let mut d = Desk::new("face");
    d.go("sample");
    let (was, p) = (d.volume(), d.on(150.0, -17.0, 20.0));
    d.go(&format!("click {} {}; type 25", p.x, p.y));
    assert_eq!(d.app().typing.as_ref().map(|t| t.now.as_str()), Some("25"));
    d.go("key Enter");
    assert_eq!(d.param("thick"), 25.0, "{}", d.told());
    assert!(d.volume() > was * 1.1, "{} after {was}", d.volume());
    d.go("key Ctrl Z");
    assert_eq!(d.param("thick"), 20.0);
    assert!((d.volume() - was).abs() < 1e-3);
}

/// A project is named once, and its part is called the same, also after the project got another name.
#[test]
fn a_name_is_given_once() {
    let mut d = Desk::new("name");
    d.go("click New project; type Bracket; key Enter");
    assert_eq!(d.app().work().unwrap().part.name, "Bracket");
    d.go("key Shift S; key 1; key C").click(0.0, 0.0).go("type 20; key Enter; key Esc; key Enter; key Ctrl S");
    let p = d.app().file.path.clone().expect("it was not saved");
    assert!(p.ends_with("Bracket.cad"), "{p:?}");
    d.s.f.app.rename_project(&p, "Holder");
    assert_eq!(d.app().work().unwrap().part.name, "Holder");
    // renamed by somebody else while it was closed
    d.go("key Ctrl S; home");
    let p = d.app().file.path.clone().unwrap();
    let q = p.with_file_name("Clamp.cad");
    std::fs::rename(&p, &q).unwrap();
    d.go(&format!("open {}", q.display()));
    assert_eq!(d.app().work().unwrap().part.name, "Clamp", "{}", d.told());
    // a second part is the second one
    d.go("key Ctrl N");
    assert_eq!(d.app().work().unwrap().part.name, "Part 2");
}

/// Once this lost all settings with it, for the file could not be read any more.
#[test]
fn the_choice_of_a_card_is_there_at_the_next_start() {
    let mut d = Desk::new("settings-card");
    d.go("key Ctrl ,; click Dark; click Speed; click The fast card; key Esc; wait 50");
    let mut next = crate::set::Settings::find(&d.app().homes);
    assert_eq!((next.card, next.shade), (crate::set::Card::Fast, crate::set::Shade::Dark));
    // and it is still there after the start that follows, which writes the file anew
    next.opened("/a.cad");
    next.keep(&d.app().homes).unwrap();
    assert_eq!(crate::set::Settings::find(&d.app().homes), next);
}

/// A tool is put on another key: it works there, the old key is free, and the settings know it.
#[test]
fn a_key_can_be_moved() {
    let mut d = Desk::new("keys");
    let tool = |d: &Desk| d.app().work().and_then(|w| w.tool.as_ref()).map(|t| t.id);
    d.go("sample; key ?; key E; click Use another key; key B; key Esc; key B");
    assert_eq!(tool(&d), Some("extrude"), "{}", d.told());
    d.go("key Esc; key Esc; key E");
    assert_eq!(tool(&d), None);
    // a taken key is traded, and one step back takes only that back
    d.go("key ?; key B; click Use another key; key H; click Undo; key Esc; key H");
    assert_eq!(tool(&d), Some("hole"), "{}", d.told());
    assert_eq!(crate::set::Settings::find(&d.app().homes).keys, [("Extrude".to_string(), "B".to_string())]);
    // a tool that came without a key
    d.go("key Esc; key Esc; key ?; key K; click Give it to a tool; click Draft; key Esc; key K");
    assert_eq!(tool(&d), Some("draft"), "{}", d.told());
    d.go("key Esc; key Esc; key ?; click Back to the Fusion keys; key Esc; key E");
    assert_eq!((tool(&d), d.app().set.keys.len()), (Some("extrude"), 0));
}

/// Two keys can come before the first one is on the screen.
#[test]
fn fast_typing_loses_nothing() {
    use app_ui::ui::Key;
    let mut d = Desk::new("fast");
    d.go("sample");
    let p = d.on(150.0, -17.0, 20.0);
    d.go(&format!("click {} {}", p.x, p.y));
    for c in ["2", "5", ".", "5"] { d.s.f.key(Some(Key::Char(c.chars().next().unwrap())), Some(c)); }
    d.s.f.key(Some(Key::Backspace), None);
    d.s.f.key(Some(Key::Backspace), None);
    d.s.f.key(Some(Key::Enter), None);
    d.s.rest().unwrap();
    assert_eq!(d.param("thick"), 25.0, "{}", d.told());
}

/// Every number on the screen opens where it stands: in the list, in the panel, on the part, among the parameters.
#[test]
fn a_clicked_number_can_be_typed_over() {
    let mut d = Desk::new("click");
    d.go("sample; step Extrude");
    let height = crate::num::doc(d.app().work().unwrap().step_picked().unwrap(), app_doc::Key::new("h"));
    let mut place = |at: &'static str, n: &crate::num::N, v: f64| {
        let k = crate::num::place(at, n);
        let Some(r) = d.s.f.ui.rect(k) else { panic!("no number at {at}") };
        let m = r.mid();
        d.go(&format!("click {} {}; type {v}; key Enter; wait", m.x, m.y));
        assert_eq!(d.param("thick"), v, "typed at {at}: {}", d.told());
    };
    place("big", &height, 24.0);
    place("part", &height, 22.0);
    place("step", &height, 21.0);
    place("param", &crate::num::param("thick"), 25.0);
}

/// The part shows a number while it is typed. Escape takes it back, Enter keeps it as one step.
#[test]
fn what_is_typed_shows_at_once() {
    let mut d = Desk::new("live");
    d.go("sample");
    let (was, p) = (d.volume(), d.on(150.0, -17.0, 20.0));
    let undo = |d: &Desk| d.app().work().unwrap().past.can_undo();
    d.go(&format!("click {} {}; type 25; wait 400", p.x, p.y));
    assert!(d.app().typing.is_some() && d.volume() > was * 1.1, "{} after {was}", d.volume());
    d.go("key Backspace; key Backspace; type 30; wait 400");
    let more = d.volume();
    assert!(more > was * 1.3, "{more} after {was}");
    d.go("key Esc; wait 400");
    assert!(d.app().typing.is_none() && (d.volume() - was).abs() < 1e-3 && d.param("thick") == 20.0 && !undo(&d));
    d.go("type 30; wait 400; key Enter; wait 400");
    assert!((d.volume() - more).abs() < 1e-3 && d.param("thick") == 30.0, "{} instead of {more}: {}", d.volume(), d.told());
    d.go("key Ctrl Z; wait 400");
    assert!((d.volume() - was).abs() < 1e-3 && !undo(&d));
}

/// Several numbers one after the other, without the mouse.
#[test]
fn tab_goes_from_number_to_number() {
    let mut d = Desk::new("tab");
    d.go("sample");
    let m = d.s.f.ui.rect(crate::num::place("param", &crate::num::param("reach"))).unwrap().mid();
    d.go(&format!("click {} {}; type 160; key Tab; type 22; key Shift Tab; type 155; key Enter; wait", m.x, m.y));
    assert_eq!((d.param("reach"), d.param("thick")), (155.0, 22.0), "{}", d.told());
}

/// A step keeps to the shapes it was made from. What is drawn later beside them changes nothing by itself.
#[test]
fn what_is_drawn_beside_a_used_shape_stays_out_of_the_part() {
    let mut d = Desk::sketch("beside");
    d.go("key R").click(0.0, 0.0).go("type 60; key Tab; type 40; key Enter; key Esc; key E; type 12; key Enter");
    let was = d.volume();
    assert!((was - 60.0 * 40.0 * 12.0).abs() < 1e-3, "{was}");
    let name = d.app().work().unwrap().part.steps[0].name.clone();
    d.go(&format!("step {name}; key Enter; key C")).click(69.0, 20.0).go("type 8; key Enter; key Esc; click Done");
    assert!(d.app().session().is_none());
    assert_eq!(d.app().work().unwrap().part.steps[0].sketch().unwrap().entities().len(), 5);
    assert!((d.volume() - was).abs() < 1e-3, "{} after {was}", d.volume());
}

/// Something goes wrong beside the window: it is said, the part stays, and the next change is built and saved as always.
#[test]
fn a_mistake_in_the_program_costs_no_work() {
    let mut d = Desk::sketch("mistake");
    d.go("key R").click(0.0, 0.0).go("type 30; key Tab; type 20; key Enter; key Esc; key E; type 5; key Enter");
    assert!((d.volume() - 3000.0).abs() < 1e-3);
    d.app().worker.later(|_| -> fn(&mut App) { panic!("made for this test") });
    d.s.rest().unwrap();
    assert!(!d.app().worker.busy() && d.told().contains("went wrong"), "{}", d.told());
    d.go("step Extrude; type 8; key Enter");
    assert!((d.volume() - 4800.0).abs() < 1e-3, "{}", d.volume());
    d.go("wait 4000");
    let p = d.app().file.path.clone().expect("it was never saved");
    assert!(std::fs::read_to_string(p).unwrap().contains(" 8"));
}

/// The film of a part goes through its steps in their order. When it is over or a key stops it, everything is as before.
#[test]
fn a_part_shows_how_it_was_made() {
    let mut d = Desk::new("film");
    d.go("sample");
    let stage = |d: &Desk| { let s = &d.app().work().unwrap().scene; (s.cam.yaw, s.items.iter().map(|i| i.mesh.id).collect::<Vec<_>>(), s.cut, s.look) };
    let now = |d: &Desk| d.app().work().unwrap().film.as_ref().and_then(|f| f.step());
    let go = |d: &mut Desk| { if d.app().worker.busy() && let Some(o) = d.app().worker.wait(20) { d.s.f.app.got(o); } d.s.f.ahead += 30.0; d.s.f.tick(); };
    let (was, all) = (stage(&d), d.app().work().unwrap().part.steps.iter().map(|s| s.id).collect::<Vec<_>>());
    d.s.f.app.play(2600.0);
    let (mut steps, mut cuts, mut lines, from) = (vec![], 0, 0, std::time::Instant::now());
    while let Some(id) = now(&d) {
        assert!(from.elapsed().as_secs() < 100, "it does not end: {steps:?}");
        if steps.last() != Some(&id) { steps.push(id); }
        let w = d.app().work().unwrap();
        cuts += w.scene.cut.is_some() as u32;
        lines += !w.film.as_ref().unwrap().lines().is_empty() as u32;
        go(&mut d);
    }
    let place = |id: &u32| all.iter().position(|a| a == id).unwrap();
    assert!(steps.len() + 2 >= all.len() && steps.windows(2).all(|s| place(&s[0]) < place(&s[1])), "{steps:?} of {all:?}");
    assert!(cuts > 10 && lines > 2, "{cuts} pictures of something growing, {lines} of a drawing");
    assert_eq!(stage(&d), was);
    d.s.f.app.play(2600.0);
    for _ in 0..40 { go(&mut d); }
    assert!(now(&d).is_some() && stage(&d) != was);
    d.go("key Esc");
    assert!(now(&d).is_none());
    assert_eq!(stage(&d), was);
}

/// Every page that can be reached, and on each of them: every icon has its drawing.
#[test]
fn every_page_has_its_icons() {
    let mut d = Desk::new("icons");
    let mut seen = std::collections::BTreeSet::new();
    let mut look = |d: &Desk, on: &str| for e in &d.s.f.ui.tree.n {
        if let app_ui::el::Kind::Icon { name, .. } = &e.kind { assert!(d.s.f.ui.studio.icons.has(name), "{on}: there is no icon {name}"); seen.insert(*name); }
    };
    for l in ["home", "key ?", "key Esc", "sample", "key Shift A", "key Esc", "key ?", "key Esc", "key Ctrl ,", "click Mouse and keys", "click Speed", "click Files", "click About", "key Esc", "key Ctrl E", "key Esc", "key S", "key Esc", "key Ctrl K", "type a", "key Esc", "key Esc",
        "step Extrude", "key Enter", "key Esc", "step Bolt circle", "key Enter", "key Esc", "step Pockets", "key Enter", "key Esc", "step Fillet outer edges", "key Enter", "key Esc", "key X", "key Esc", "key I", "key Esc", "step Outline", "key Enter", "key L", "key Esc", "key ?", "key Esc", "key Enter", "key Ctrl N", "key Shift S", "key 1", "key C", "key Esc"] { d.go(l); look(&d, l); }
    let list = include_str!("../assets/icons.txt");
    assert!(seen.len() > 60, "only {} of {} icons were met", seen.len(), list.lines().count());
}

/// What is there of a large file is on the stage before the rest of it is read, and goes when the whole comes.
#[test]
fn a_file_shows_up_while_it_is_read() {
    use crate::worker::{Early, Out, whole};
    use app_engine::Glimpse;
    use kern_math::{Transform, Vec3};
    let mut d = Desk::new("early");
    let plate = app_doc::Project::read(include_str!("../tests/plate.cad")).unwrap();
    let (_, shown) = whole(&d.app().worker.engine, plate.items[0].part().unwrap(), &Default::default()).unwrap();
    d.go("click New project; key Enter");
    let (id, no) = { let w = d.app().work().unwrap(); (w.id, w.no) };
    let had = d.app().work().unwrap().scene.items.len();
    let reach = shown[0].seen.mesh.bounds;
    let all = kern_math::Aabb3 { max: reach.max + Vec3::new(0.0, 0.0, 300.0), ..reach };
    let name = |piece| app_doc::Body { step: 1, piece };
    let bring = |no| Out::Early(Early { no, work: id, all: vec![Glimpse::All(all), Glimpse::Body(shown[0].seen.clone(), vec![(name(0), Transform::IDENTITY), (name(1), Transform::translation(Vec3::new(0.0, 0.0, 300.0)))])] });
    // of a file that has been taken back meanwhile nothing shows
    d.s.f.app.got(bring(no + 1));
    assert_eq!(d.app().work().unwrap().scene.items.len(), had);
    d.s.f.app.got(bring(no));
    let seen = |d: &Desk| { let w = d.app().work().unwrap(); (w.scene.items.len() - had, w.scene.items[had..].iter().all(|i| i.ghost && i.visible), w.whole() == all.union(w.whole())) };
    assert_eq!(seen(&d), (2, true, true));
    // the names and colours come later, and so may another shade of the window
    let t = d.app().t;
    d.s.f.app.work_mut().unwrap().part.set_look(name(1), app_doc::BodyLook { color: "#ff0000".into(), ..Default::default() });
    d.s.f.app.work_mut().unwrap().dress(t);
    assert_eq!((seen(&d), d.app().work().unwrap().scene.items[had + 1].surface.color), ((2, true, true), [1.0, 0.0, 0.0]));
    // the whole is there
    d.s.f.app.edit(|p| { p.add(app_doc::steps::Does::Simple(Default::default())); Ok(()) }).unwrap();
    d.s.rest().unwrap();
    let w = d.app().work().unwrap();
    assert!(w.early.is_none() && w.shown.len() == 1 && w.scene.items.len() == 1 && !w.scene.items[0].ghost);
    // and the view has gone over to it
    let (c, b) = (w.scene.cam, w.best(w.scene.cam.yaw, w.scene.cam.pitch, w.scene.cam.fov));
    assert!((c.h - b.h).abs() < 1e-6 * b.h && c.t.dist(b.t) < 1e-6 * b.h, "{c:?} {b:?}");
}

/// A busy computer that stands still for a while does not take a message away before a test has read it.
#[test]
fn time_stands_still_with_the_computer() {
    let mut d = Desk::new("stall");
    d.s.f.stall = Some(50.0);
    d.s.f.tick();
    let was = d.s.f.now();
    std::thread::sleep(std::time::Duration::from_millis(600));
    d.s.f.tick();
    let gone = d.s.f.now() - was;
    assert!((0.0..400.0).contains(&gone), "{gone}");
    d.s.f.ahead += 3000.0;
    assert!(d.s.f.now() - was > 3000.0, "time that a script lets pass counts");
}

/// Work that waits for other tests takes as long as it takes, and what was told before it is still to be read.
#[test]
fn a_message_outlives_slow_work() {
    let mut d = Desk::new("slow-work");
    d.s.f.app.tell("Still here", None);
    d.s.f.app.worker.later(|_| { std::thread::sleep(std::time::Duration::from_secs(4)); |_: &mut App| {} });
    d.s.rest().unwrap();
    assert!(!d.app().worker.busy() && d.told() == "Still here", "{}", d.told());
    d.go("wait 4000; wait 10");
    assert_eq!(d.told(), "", "it goes when its time is over");
}
