//! Which half of the program shows: 3D parts, circuit boards or both.
use crate::app::Sheet;
use crate::files::Old;
use crate::guest::{Guest, Maker};
use crate::manual::Page;
use crate::set::{Settings, Uses};
use crate::walk::Desk;
use crate::walk_guest::{Notes, Shop};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// The maker of the other tests, with an installer that said something.
struct Told(Shop, Option<Uses>);
impl Maker for Told {
    fn what(&self) -> &'static str { self.0.what() }
    fn takes(&self, p: &Path) -> bool { self.0.takes(p) }
    fn ends(&self) -> Vec<String> { self.0.ends() }
    fn make(&mut self, p: Option<&Path>, new: bool, r: Arc<dyn Fn() + Send + Sync>) -> Box<dyn Guest> { self.0.make(p, new, r) }
    fn starts(&self) -> Vec<(&'static str, &'static str)> { self.0.starts() }
    fn recent(&self) -> Box<dyn FnOnce() -> Vec<Old> + Send> { self.0.recent() }
    fn forget(&mut self, p: &Path) { self.0.forget(p); }
    fn guides(&self) -> Vec<Page> { vec![Page { id: "README.md", group: "Start", text: "# All guides\n\nHello." }, Page { id: "boards/first-board.md", group: "Circuit boards", text: "# Your first board" }] }
    fn told(&mut self) -> Option<Uses> { self.1.take() }
}
fn with(name: &str, told: Option<Uses>) -> Desk {
    let mut d = Desk::new(name);
    let list = vec![Old { path: "/none/Lamp.kicad_pcb".into(), name: "Lamp".into(), when: 2, guest: true }];
    d.s.f.app.guests.maker = Some(Box::new(Told(Shop { n: Rc::new(RefCell::new(Notes::default())), list }, told)));
    d
}
/// The very first start, as `lib.rs` does it.
fn start(d: &mut Desk) {
    let first = d.s.f.app.uses_told(true) || d.app().asks.is_some();
    d.s.f.app.look_at_shelf();
    if first { d.s.f.app.begin(); }
    d.go("wait 50");
}
fn kept(d: &mut Desk) -> Uses { d.go("wait 50"); d.s.rest().unwrap(); Settings::find(&d.app().homes).uses }

#[test]
fn the_first_start_asks_and_nothing_is_chosen_beforehand() {
    let mut d = with("uses-ask", None);
    start(&mut d);
    assert!(d.says("What do you want to make?") && !d.says("Set it up once"));
    // neither a click nor a key goes on without an answer
    d.go("click Next; key Enter");
    assert!(d.says("What do you want to make?") && d.app().first);
    d.go("click 3D parts (CAD); click Both; click 3D parts (CAD); click Next");
    // then the other choices, which are tried on a part
    assert!(d.says("Set it up once") && d.app().uses() == Uses::Parts);
    d.go("key Enter; home");
    assert!(d.says("New project") && !d.says("New circuit board") && !d.says("Build your first board") && !d.says("Lamp") && d.says("Add circuit boards"));
    assert_eq!(kept(&mut d), Uses::Parts);
}

#[test]
fn who_wants_circuit_boards_sees_nothing_of_parts() {
    let mut d = with("uses-boards", None);
    start(&mut d);
    d.go("click Circuit boards (ECAD); key Enter");
    // how one turns a part is no question then
    assert!(!d.app().first && d.app().at_home() && d.app().works.is_empty());
    assert!(d.says("New circuit board") && d.says("Lamp") && d.says("Open a file") && d.says("Add 3D parts"));
    assert!(!d.says("New project") && !d.says("Case for a circuit board") && !d.says("Deleted"));
    d.go("right Lamp");
    assert!(d.says("Show it in its folder") && !d.says("Make a case for it"));
    d.go("key Esc; key Ctrl K");
    assert!(!d.says("Fillet") && d.says("New circuit board"));
    d.go("type extrude");
    assert!(!d.says("Extrude"));
    d.go("key Esc; key Ctrl ,");
    assert!(d.says("Parts and boards") && !d.says("Mouse and keys"));
    d.go("click Speed");
    assert!(!d.says("Building shapes"));
    d.go("key Esc; key F1");
    assert!(d.says("Your first board") && d.says("Settings") && !d.says("Your first part"));
    // the key for something new makes a board
    d.go("key Esc; key Ctrl N");
    assert!(d.app().guests.here.is_some() && d.app().works.is_empty());
}

#[test]
fn the_other_half_comes_with_one_click_and_goes_again() {
    let mut d = with("uses-add", Some(Uses::Boards));
    start(&mut d);
    assert!(!d.app().first && !d.says("What do you want to make?") && !d.says("New project"));
    d.go("click Add 3D parts");
    assert!(d.says("New project") && d.says("New circuit board") && !d.says("Add 3D parts") && d.told() == "3D parts are here now");
    assert_eq!(kept(&mut d), Uses::Both);
    d.go("click Undo");
    assert!(!d.says("New project"));
    d.go("key Ctrl ,; click Parts and boards; click 3D parts (CAD); key Esc");
    assert!(d.says("New project") && !d.says("Lamp") && !d.says("New circuit board"));
    d.go("key Ctrl K; type parts and boards; key Enter");
    assert!(matches!(d.app().sheet, Some(Sheet::Settings("uses"))));
    d.go("click Both; key Esc");
    assert!(d.says("Lamp"));
}

#[test]
fn whoever_had_everything_keeps_it() {
    // set up long ago, and no installer said anything
    let mut d = with("uses-old", None);
    assert!(!d.s.f.app.uses_told(false) && d.app().asks.is_none() && d.app().uses() == Uses::Both);
    // the same for somebody who never set anything up and now gets a new version
    let mut d = with("uses-update", Some(Uses::Unsaid));
    assert!(d.s.f.app.uses_told(true) && d.app().asks.is_none() && d.app().uses() == Uses::Both);
    // an update never changes what was chosen
    let mut d = with("uses-chosen", Some(Uses::Unsaid));
    d.s.f.app.set.uses = Uses::Boards;
    assert!(!d.s.f.app.uses_told(true) && d.app().uses() == Uses::Boards);
    // installed anew with another answer
    let mut d = with("uses-anew", Some(Uses::Parts));
    d.s.f.app.set.uses = Uses::Boards;
    d.s.f.app.uses_told(false);
    assert_eq!(d.app().uses(), Uses::Parts);
}

#[test]
fn a_file_of_the_other_half_asks_first() {
    let mut d = with("uses-file", None);
    d.s.f.app.set.uses = Uses::Parts;
    d.go("home");
    d.s.f.app.open_path("/none/Radio.kicad_pcb".into());
    d.go("wait 10");
    assert!(d.says("This is a circuit board") && d.says("Make a case for it") && d.app().guests.seats.is_empty());
    d.go("click Cancel");
    assert!(d.app().uses() == Uses::Parts && d.app().sheet.is_none());
    d.s.f.app.open_path("/none/Radio.kicad_pcb".into());
    d.go("wait 10; click Show circuit boards");
    assert!(d.app().guests.seats.len() == 1 && d.app().uses() == Uses::Both);
    // and the other way round, also while a board is in front
    d.s.f.app.use_it(Uses::Boards);
    let p: PathBuf = d.home.join("Plate.cad");
    std::fs::create_dir_all(&d.home).unwrap();
    std::fs::write(&p, include_str!("../../app-doc/assets/upper-link.cad")).unwrap();
    d.s.f.dropped(p);
    d.go("wait 10");
    assert!(d.says("This is a 3D part") && d.app().works.is_empty() && !d.says("Make a case for it"));
    d.go("click Show 3D parts; wait 100");
    d.s.rest().unwrap();
    assert!(d.app().here.is_some() && d.app().has_parts());
}

/// Takes pictures of it into the folder `USES_SHOTS`, on a computer that can draw.
#[test]
fn pictures_of_the_choice() {
    let Some(to) = std::env::var_os("USES_SHOTS").map(PathBuf::from) else { return };
    let mut d = with("uses-pictures", None);
    start(&mut d);
    let shot = |d: &mut Desk, name: &str| { d.go(&format!("move 500 900; shot {}", to.join(name).display())); };
    shot(&mut d, "1-asked.png");
    d.go("click Circuit boards (ECAD)");
    shot(&mut d, "2-chosen.png");
    d.go("dark");
    shot(&mut d, "2-chosen-dark.png");
    d.go("light; click Next");
    shot(&mut d, "3-boards.png");
    d.go("key Ctrl ,; click Parts and boards");
    shot(&mut d, "4-settings.png");
    d.go("key Esc; click Add 3D parts");
    shot(&mut d, "5-both.png");
    d.s.f.app.use_it(Uses::Parts);
    shot(&mut d, "6-parts.png");
}

/// All ways to begin can be reached in every window, not only in a wide one.
#[test]
fn no_way_to_begin_is_cut_off() {
    let mut d = with("uses-small", Some(Uses::Both));
    start(&mut d);
    d.go("key Enter; home; wait 100");
    for w in (960..1500).step_by(20) {
        d.go(&format!("size {w}x700; wait 50"));
        for name in ["Open a file", "New project"] {
            let r = d.s.place(name, 0).unwrap();
            assert!(r.x + r.w + 14.0 <= w as f32 - 8.0, "{name} ends at {} of {w}", r.x + r.w);
        }
    }
}

/// Where nothing but the processor can draw, the settings say so, and not the name of a library.
#[test]
fn a_computer_without_a_card_is_told() {
    let mut d = Desk::new("no-card");
    d.s.f.app.card = format!("{} (llvmpipe)", crate::window::PROCESSOR);
    d.go("key Enter; home; wait 100; key Ctrl ,; click Speed; wait 100");
    assert!(d.says("Now drawn by the processor (llvmpipe). No graphics card can be used here, so large parts move slowly. Often only its driver is missing."));
}
