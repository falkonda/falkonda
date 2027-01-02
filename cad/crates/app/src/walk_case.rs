//! A case around a circuit board, at the desk: from the file to the printer, and what happens when the board changes.
use crate::walk::Desk;
use app_case::Fit;
use app_doc::case::{Case, Way};
use app_doc::file::{Project, What};
use app_doc::steps::Does;
use std::path::PathBuf;

pub const SENSOR: &str = include_str!("../../app-board/tests/sensor.kicad_pcb");

/// A board of its own that a test may change.
struct Board(PathBuf);
impl Board {
    fn new(name: &str) -> Self { let d = std::env::temp_dir().join(format!("cad-board-{}-{name}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); let b = Self(d.join("sensor.kicad_pcb")); b.write(SENSOR); b }
    fn write(&self, s: &str) { std::fs::write(&self.0, s).unwrap(); }
    /// Somebody moves a part and saves.
    fn swap(&self, from: &str, to: &str) { let s = std::fs::read_to_string(&self.0).unwrap(); assert!(s.contains(from), "no {from}"); self.write(&s.replace(from, to)); }
}
impl Drop for Board { fn drop(&mut self) { let _ = std::fs::remove_dir_all(self.0.parent().unwrap()); } }

impl Desk {
    fn boarded(name: &str, b: &Board) -> Self { let mut d = Self::new(name); d.go(&format!("open {}; wait 100", b.0.display())); d.s.rest().unwrap(); d }
    #[track_caller]
    fn case(&self) -> &Case { self.app().work().unwrap().part.steps.iter().find_map(|s| if let Does::Case(c) = &s.does { Some(c) } else { None }).expect("there is no case") }
    #[track_caller]
    fn fit(&self) -> Fit { let w = self.app().work().unwrap(); w.fit_of(w.cases().next().expect("there is no case").0).expect("the case has a number that does not work").1 }
    fn bodies(&self) -> Vec<String> { let w = self.app().work().unwrap(); w.shown.iter().map(|s| String::from(w.body_name(s.solid.id))).collect() }
    /// Time goes by until the file is looked at again.
    fn later(&mut self) -> &mut Self { self.go("wait 2600"); self.s.rest().unwrap(); self }
}

#[test]
fn a_board_gets_a_case() {
    let b = Board::new("gets");
    let mut d = Desk::boarded("gets", &b);
    assert_eq!(d.app().tool().map(|t| t.id), Some("case"), "{}", d.told());
    assert_eq!(d.app().work().unwrap().part.name, "sensor case");
    assert_eq!(d.bodies(), ["Case", "Lid", "Button SW1"]);
    let m = d.fit();
    assert!(m.good() && m.posts.len() == 4 && m.cuts.len() == 1 && m.wants.len() == 1, "{:#?}", m.checks);
    assert!(d.says("USB-C J1") && d.says("Close the lid"));
    // the board stands in it with its parts, and the lid is up
    let w = d.app().work().unwrap();
    assert!(w.scene.items.len() > w.shown.len() && w.lift == 1.0);
    // pointing at a line shows where that is
    let one = w.scene.items.len();
    let p = d.s.place("USB-C J1", 0).unwrap();
    d.go(&format!("move {} {}; wait 100", p.x, p.y));
    assert_eq!(d.app().work().unwrap().scene.items.len(), one + 1);
    d.go("click Close the lid; wait 1500");
    d.s.rest().unwrap();
    assert!(d.app().work().unwrap().lift == 0.0 && d.says("Open the lid"));
    d.go("key Enter");
    assert!(d.app().tool().is_none());
    // cut open the board still stands in it, and an open lid goes down first
    d.go("click Open the lid; wait 1500; key X; wait 100");
    let w = d.app().work().unwrap();
    assert!(w.cut.open && w.lift == 0.0 && w.sliced.is_some() && w.scene.items.iter().any(|i| i.cut && !i.cap && i.mesh.bounds.size().x > 59.0), "the board is not in the cut");
    // it is cut as well: a strip as long and as thick as the board lies in the plane, in the colour of its core
    let y = w.cut.at;
    assert!(w.scene.items.iter().any(|i| { let b = i.bounds(); i.surface.color == app_board::CORE && !i.cut && (b.size().x - 60.0).abs() < 0.01 && (b.size().z - 1.6).abs() < 0.01 && (b.min.y - y).abs() < 0.05 && b.size().y < 0.01 }), "the board itself is not cut");
}

#[test]
fn an_opening_can_go_and_come_back() {
    let b = Board::new("opening");
    let mut d = Desk::boarded("opening", &b);
    let knob = |d: &Desk| { let r = d.s.f.ui.rect(app_ui::el::key(("case part", d.fit().wants.first().map_or(7, |w| w.no)))).expect("no line for the plug"); (r.x + r.w - 20.0, r.mid().y) };
    let (x, y) = knob(&d);
    d.go(&format!("click {x} {y}; wait 200"));
    d.s.rest().unwrap();
    assert!(d.fit().cuts.is_empty() && d.case().own.iter().any(|o| o.way == Way::Closed), "{:?}", d.case().own);
    d.go(&format!("click {x} {y}; wait 200"));
    d.s.rest().unwrap();
    assert!(d.fit().cuts.len() == 1);
    d.go("key Enter; key Ctrl Z");
    assert!(d.app().work().unwrap().part.steps.is_empty(), "one step back takes the whole case away");
}

#[test]
fn the_case_follows_a_newer_board() {
    let b = Board::new("newer");
    let mut d = Desk::boarded("newer", &b);
    d.go("key Enter");
    let at = |d: &Desk| d.fit().cuts[0].big.mid()[0];
    let was = at(&d);
    // saved again without a change nobody is asked
    b.write(SENSOR);
    assert!(!d.later().says("The board file changed"));
    b.swap("(at 120 136.9)", "(at 125 136.9)");
    d.later();
    assert_eq!(d.told(), "The board file changed");
    assert!((at(&d) - was).abs() < 1e-9, "it followed without a yes");
    d.go("click Show what; wait 300");
    assert!(d.says("USB-C J1: moved 5 mm to the right"));
    // not now, and then after all
    d.go("click Not now; wait 300");
    assert!(!d.says("Take it over") && d.says("Show what changed"));
    d.go("click Show what changed; wait 300; click Take it over; wait 300");
    d.s.rest().unwrap();
    assert!((at(&d) - was - 5.0).abs() < 1e-9 && !d.says("Take it over"));
    d.go("click Undo; wait 300");
    d.s.rest().unwrap();
    assert!((at(&d) - was).abs() < 1e-9);
}

/// What the foot of the stage offers goes away once it would do something else, and nothing stays lit behind the card.
#[test]
fn an_offer_ends_with_its_reason() {
    let b = Board::new("offer");
    let mut d = Desk::boarded("offer", &b);
    d.go("key Enter");
    assert!(d.says("66 × 46 × 17.2"), "the list says another height than the card");
    b.swap("(at 120 136.9)", "(at 125 136.9)");
    d.later();
    assert_eq!(d.told(), "The board file changed");
    // the card is opened another way than by the offer
    d.go("double Case; wait 100");
    assert!(d.says("Take it over") && d.told().is_empty(), "{}", d.told());
    d.go("click Take it over; wait 100");
    assert_eq!(d.told(), "The case follows the new board");
    let p = d.s.place("USB-C J1", 0).unwrap();
    d.go(&format!("move {} {}; wait 100", p.x, p.y));
    assert!(d.app().work().unwrap().point.is_some());
    // Escape takes the new board back, so there is nothing left to undo
    d.go("key Esc; wait 100");
    assert!(d.app().tool().is_none() && d.told().is_empty(), "{}", d.told());
    assert_eq!(d.app().work().unwrap().point, None);
}

/// From the page with all projects a case never lands in the project that was open before.
#[test]
fn a_case_gets_a_project_of_its_own() {
    let b = Board::new("own");
    let mut d = Desk::new("own");
    d.go("sample; home; wait 100");
    assert!(d.says("Case for a circuit board"), "the page with projects does not offer a case");
    d.go(&format!("board {}; wait 100", b.0.display()));
    d.s.rest().unwrap();
    assert_eq!((d.app().works.len(), d.app().file.name.as_str()), (1, "sensor case"));
    assert_eq!(d.bodies(), ["Case", "Lid", "Button SW1"]);
}

/// Whoever saves or closes the window with the card of the case still open has the case in the file.
#[test]
fn a_case_with_its_card_open_is_saved() {
    let b = Board::new("card");
    let kept = |p: &std::path::Path| Project::read(&std::fs::read_to_string(p).unwrap()).unwrap().items.iter().any(|i| matches!(&i.what, What::Part(p) if p.steps.iter().any(|s| matches!(s.does, Does::Case(_)))));
    let mut d = Desk::boarded("card", &b);
    let to = b.0.with_file_name("mine.cad");
    d.s.f.app.save_to(to.clone());
    d.s.rest().unwrap();
    assert!(d.app().tool().is_none() && kept(&to), "saved without the case");
    let mut d = Desk::boarded("closed", &b);
    assert!(d.app().tool().is_some());
    d.s.f.app.save_all();
    assert!(kept(d.app().file.path.as_ref().unwrap()), "closed without the case");
}

/// Half a file, no file, and the file back again: the case stands through all of it.
#[test]
fn a_lost_board_does_no_harm() {
    let b = Board::new("lost");
    let mut d = Desk::boarded("lost", &b);
    b.write(&SENSOR[..SENSOR.len() / 2]);
    d.later();
    assert!(d.app().lost_board(1).is_some_and(|e| e.is_some()) && d.fit().good());
    std::fs::remove_file(&b.0).unwrap();
    d.later();
    assert_eq!(d.app().lost_board(1), Some(None));
    d.go("key Enter; key Ctrl S");
    let p = d.app().file.path.clone().expect("it was not saved");
    // opened again without the board, it is complete all the same
    d.go("home; wait 100");
    let mut e = Desk::new("lost2");
    e.go(&format!("open {}; wait 200", p.display()));
    e.later();
    assert_eq!(e.bodies(), ["Case", "Lid", "Button SW1"]);
    let w = e.app().work().unwrap();
    assert!(w.scene.items.len() > w.shown.len(), "no boxes stand for the parts");
    // beside the project it is found
    std::fs::write(p.with_file_name("sensor.kicad_pcb"), SENSOR).unwrap();
    e.later().later();
    assert_eq!(e.app().lost_board(1), None);
}

/// The board as a part of an assembly: it goes into its case, is one line in the list, keeps clear of the case, and follows its file.
#[test]
fn a_board_stands_in_an_assembly() {
    let b = Board::new("asm");
    let mut d = Desk::boarded("asm-board", &b);
    d.go("key Enter; wait 500; click plus#1; click Assembly with sensor case; wait 1500; key I; click sensor; wait 2500");
    d.s.rest().unwrap();
    let a = d.app().asm().expect("no assembly");
    let l: Vec<String> = a.doc.mech.components().iter().map(|c| c.name.clone()).collect();
    assert_eq!(l, ["sensor case", "sensor"], "{}", d.told());
    let (case, own) = (a.doc.mech.components()[0].id, a.doc.mech.components()[1].id);
    let (c, q) = (a.bounds(Some(case)), a.bounds(Some(own)));
    assert!(q.min.z > c.min.z + 1.0 && q.min.x > c.min.x - 1.0 && q.max.x < c.max.x + 1.0, "{q:?} in {c:?}");
    assert!(a.doc.mech.component(own).unwrap().ground, "it stands as fast as its case");
    // one sees the real board, and picks its body
    let w = d.app().work().unwrap();
    assert!(!w.drawn.is_empty() && w.scene.items.len() > a.pieces.len() && w.scene.items.iter().filter(|i| i.veil).count() == a.pieces.iter().filter(|p| p.comp == own).count());
    let told = d.app().parts_told();
    assert_eq!(told.len(), 2, "a board is one part");
    // nothing of it is in the walls
    assert!(a.check.hits.iter().all(|h| h.depth < 0.05), "{:?}", a.check.hits.iter().map(|h| (a.pieces[h.a].is().name.clone(), a.pieces[h.b].is().name.clone(), h.depth)).collect::<Vec<_>>());
    // moved, the real board goes along
    let at = w.scene.items[w.drawn[0].0].place;
    assert!(w.scene.items[w.drawn[0].1.clone()].iter().all(|i| i.place == at));
    // somebody moves the socket in the board and saves: the board here follows by itself, also behind the assembly, and can be undone there
    let x = |d: &Desk| { let w = d.app().works.iter().find(|w| w.part.name == "sensor").unwrap(); let c = w.part.circuits().next().unwrap().1; c.board.things.iter().find(|t| t.id == "J1").unwrap().middle()[0] };
    let was = x(&d);
    b.swap("(at 120 136.9)", "(at 125 136.9)");
    d.later();
    d.go("wait 1500");
    assert!((x(&d) - was - 5.0).abs() < 1e-6, "{}", d.told());
    let a = d.app().asm().unwrap();
    let j = a.pieces.iter().find(|p| p.is().name == "J1").unwrap();
    assert!((j.is().middle.x - was - 5.0).abs() < 0.01, "the shape did not follow");
}
