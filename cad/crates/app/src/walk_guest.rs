//! Tabs that another program draws, here with a guest that only writes down what it is told.
use crate::files::Old;
use crate::guest::{Dress, Guest, Input, Maker, Press, Wish};
use crate::walk::Desk;
use app_draw::{Gpu, Size};
use app_ui::el::Cursor;
use app_ui::ui::Key;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

#[derive(Default)]
pub struct Notes { asked: Option<app_case::Order>, pub came: Vec<Input>, room: Option<(Size, f64)>, dress: Option<Dress>, unsaved: bool, asks: bool, wishes: Vec<Wish>, gone: usize, drawn: usize, found: usize }
struct Fake { bye: bool, path: Option<PathBuf>, n: Rc<RefCell<Notes>> }
impl Drop for Fake { fn drop(&mut self) { self.n.borrow_mut().gone += 1; } }
impl Guest for Fake {
    fn name(&self) -> String { self.path.as_ref().map_or("New board".into(), |p| p.file_stem().unwrap().to_string_lossy().into_owned()) }
    fn unsaved(&self) -> bool { self.n.borrow().unsaved }
    fn path(&self) -> Option<PathBuf> { self.path.clone() }
    fn fit(&mut self, o: &app_case::Order) { self.n.borrow_mut().asked = Some(o.clone()); }
    fn room(&mut self, s: Size, scale: f64) { self.n.borrow_mut().room = Some((s, scale)); }
    fn dress(&mut self, d: Dress) { self.n.borrow_mut().dress = Some(d); }
    fn input(&mut self, i: Input) { self.n.borrow_mut().came.push(i); }
    fn tick(&mut self, _: f64) -> bool { false }
    fn wake(&self) -> Option<f64> { None }
    fn wishes(&mut self) -> Vec<Wish> { let mut l = std::mem::take(&mut self.n.borrow_mut().wishes); if std::mem::take(&mut self.bye) { l.push(Wish::Close); } l }
    fn draw(&mut self, _: &Gpu, _: &wgpu::TextureView) { self.n.borrow_mut().drawn += 1; }
    fn fresh_card(&mut self) {}
    fn cursor(&self) -> Cursor { Cursor::Cross }
    fn typing(&self) -> bool { false }
    fn find(&mut self) { self.n.borrow_mut().found += 1; }
    fn leave(&mut self) { let mut n = self.n.borrow_mut(); if n.unsaved { n.asks = true; } else { self.bye = true; } }
    fn asks(&self) -> bool { self.n.borrow().asks }
}
pub struct Shop { pub n: Rc<RefCell<Notes>>, pub list: Vec<Old> }
impl Maker for Shop {
    fn what(&self) -> &'static str { "circuit board" }
    fn takes(&self, p: &Path) -> bool { p.extension().is_some_and(|e| e == "kicad_pcb") }
    fn ends(&self) -> Vec<String> { vec!["kicad_pcb".into()] }
    fn make(&mut self, p: Option<&Path>, _: bool, _: Arc<dyn Fn() + Send + Sync>) -> Box<dyn Guest> { Box::new(Fake { bye: false, path: p.map(Path::to_path_buf), n: self.n.clone() }) }
    fn starts(&self) -> Vec<(&'static str, &'static str)> { vec![("play", "Build your first board")] }
    fn recent(&self) -> Box<dyn FnOnce() -> Vec<Old> + Send> { let l = self.list.clone(); Box::new(|| l) }
    fn forget(&mut self, p: &Path) { self.list.retain(|o| o.path != p); }
}
/// One whose files lie on a disk that takes its time.
pub struct Far;
impl Maker for Far {
    fn what(&self) -> &'static str { "circuit board" }
    fn takes(&self, _: &Path) -> bool { false }
    fn ends(&self) -> Vec<String> { vec![] }
    fn make(&mut self, _: Option<&Path>, _: bool, _: Arc<dyn Fn() + Send + Sync>) -> Box<dyn Guest> { unreachable!() }
    fn recent(&self) -> Box<dyn FnOnce() -> Vec<Old> + Send> {
        Box::new(|| { std::thread::sleep(std::time::Duration::from_millis(1500)); vec![Old { path: "/none/slow.kicad_pcb".into(), name: "Slow board".into(), when: 1, guest: true }] })
    }
    fn forget(&mut self, _: &Path) {}
}
pub fn with(name: &str) -> (Desk, Rc<RefCell<Notes>>) {
    let mut d = Desk::new(name);
    let n = Rc::new(RefCell::new(Notes::default()));
    let old = |s: &str, when| Old { path: PathBuf::from(format!("/none/{s}.kicad_pcb")), name: s.into(), when, guest: true };
    d.s.f.app.guests.maker = Some(Box::new(Shop { n: n.clone(), list: vec![old("Lamp", 2), old("Radio", 1)] }));
    d.s.f.app.look_at_shelf();
    d.go("home");
    (d, n)
}

#[test]
fn without_a_maker_nothing_shows() {
    let mut d = Desk::new("guest-none");
    d.go("home");
    assert!(!d.says("New circuit board") && !d.says("Circuit boards"));
}

#[test]
fn a_board_opens_in_a_tab_and_gets_hands_and_keys() {
    let (mut d, n) = with("guest-tab");
    assert!(d.says("New circuit board"));
    d.go("click Lamp");
    assert!(d.app().guests.here.is_some() && !d.app().at_home() && d.app().work().is_none());
    // the room is the window without the bar
    assert_eq!(n.borrow().room, Some((Size { w: 1600, h: 896 }, 1.0)));
    // and stays so when the window gets another size
    d.s.f.resize(Size { w: 1200, h: 800 }, 1.0);
    assert_eq!(n.borrow().room, Some((Size { w: 1200, h: 756 }, 1.0)));
    d.s.f.resize(Size { w: 1600, h: 940 }, 1.0);
    n.borrow_mut().came.clear();
    d.go("click 300 144");
    assert_eq!(n.borrow().came.iter().filter(|i| !matches!(i, Input::Mods(_))).cloned().collect::<Vec<_>>(), [Input::At(300.0, 100.0), Input::Down(0), Input::Up(0)]);
    assert_eq!(d.s.f.cursor(), Cursor::Cross);
    d.go("key Ctrl S; type r");
    assert!(n.borrow().came.contains(&Input::Key(Press::Key(Key::Char('s')))) && n.borrow().came.contains(&Input::Text("r".into())));
    // the bar is not its room
    n.borrow_mut().came.clear();
    d.go("move 700 20");
    assert_eq!(n.borrow().came.iter().filter(|i| !matches!(i, Input::Mods(_))).cloned().collect::<Vec<_>>(), [Input::Left]);
    // the search in the bar is its own one
    d.go("click Find or do anything");
    assert!(n.borrow().found == 1 && d.app().find.is_none());
}

#[test]
fn the_first_page_has_other_ways_to_begin() {
    let (mut d, _) = with("guest-start");
    d.go("click Build your first board");
    assert!(d.app().guests.here.is_some() && d.app().guests.seats.len() == 1);
}

#[test]
fn a_file_has_one_tab_and_tabs_go_round() {
    let (mut d, _) = with("guest-round");
    d.go("click New project; key Enter; home; click Lamp; home; click Radio; home; click Lamp#1");
    assert_eq!(d.app().guests.seats.len(), 2);
    let first = d.app().guests.here;
    assert_eq!(first, Some(d.app().guests.seats[0].id));
    d.go("key Ctrl Tab");
    assert_eq!(d.app().guests.here, Some(d.app().guests.seats[1].id));
    d.go("key Ctrl Tab");
    assert!(d.app().here.is_some() && d.app().guests.here.is_none());
    d.go("key Ctrl Shift Tab; key Ctrl W");
    assert_eq!((d.app().guests.seats.len(), d.app().guests.here), (1, first));
    // from the first page, too
    d.go("home; key Ctrl Shift Tab");
    assert_eq!(d.app().guests.here, first);
}

#[test]
fn a_tab_with_unsaved_work_asks_first() {
    let (mut d, n) = with("guest-unsaved");
    d.go("click Lamp");
    n.borrow_mut().unsaved = true;
    d.s.f.app.dirty = true;
    d.go("key Ctrl W");
    assert!(n.borrow().asks && d.app().guests.seats.len() == 1);
    // the same when the window is to close, also from another place
    n.borrow_mut().asks = false;
    d.s.f.app.go(None);
    d.s.f.app.close();
    assert!(d.app().guests.here.is_some() && d.app().wants.is_empty());
    // thought better of it: later the tab closes without the window
    n.borrow_mut().asks = false;
    d.go("wait 100");
    n.borrow_mut().wishes.push(Wish::Close);
    n.borrow_mut().unsaved = false;
    let _ = d.s.f.tick();
    assert!(d.app().guests.seats.is_empty() && d.app().wants.is_empty() && n.borrow().gone == 1);
}

#[test]
fn the_window_closes_when_the_board_agrees() {
    let (mut d, n) = with("guest-close");
    d.go("click Lamp");
    n.borrow_mut().unsaved = true;
    d.s.f.app.close();
    assert!(d.app().wants.is_empty());
    { let mut n = n.borrow_mut(); (n.asks, n.unsaved) = (false, false); n.wishes.push(Wish::Close); }
    let _ = d.s.f.tick();
    assert_eq!(d.app().wants, [crate::app::Want::Close]);
}

#[test]
fn colours_go_both_ways() {
    let (mut d, n) = with("guest-colours");
    d.go("click Lamp; dark");
    assert_eq!(n.borrow().dress, Some(Dress { dark: true, clear: false }));
    n.borrow_mut().wishes.push(Wish::Dress(Dress { dark: false, clear: true }));
    let _ = d.s.f.tick();
    assert!(!d.app().t.dark && d.app().clear());
    assert_eq!(n.borrow().dress, Some(Dress { dark: false, clear: true }));
}

#[test]
fn files_go_where_they_belong() {
    let (mut d, n) = with("guest-files");
    d.go("click Lamp");
    n.borrow_mut().came.clear();
    d.s.f.dropped("/none/parts.zip".into());
    assert!(n.borrow().came.contains(&Input::File("/none/parts.zip".into())));
    assert!(d.app().own_file(Path::new("/a/b.STEP")) && d.app().own_file(Path::new("/a/b.cad")) && !d.app().own_file(Path::new("/a/b.kicad_sch")));
    d.go("home; right Radio; click Take it off this page");
    assert!(!d.says("Radio") && d.says("Lamp"));
}

#[test]
fn a_case_that_leads_hands_its_wishes_to_the_board() {
    let (mut d, n) = with("guest-fit");
    let p = std::env::temp_dir().join(format!("cad-guest-fit-{}.kicad_pcb", std::process::id()));
    std::fs::write(&p, crate::walk_case::SENSOR).unwrap();
    d.go(&format!("board {}; wait 100", p.display()));
    d.s.rest().unwrap();
    assert!(d.says("Give it another size") && !d.says("Change the board"));
    d.go("click Give it another size");
    assert!(d.says("The board fits this case.") && d.says("Width"), "{}", d.told());
    d.go("click 66; key Ctrl A; type 90; key Tab; wait 100");
    assert!(d.says("Change the board"), "{}", d.told());
    d.go("click Change the board");
    let o = n.borrow().asked.clone().expect("the board was not asked");
    assert!(o.size.is_some_and(|s| s[0] > 70.0) && o.plugs.is_empty(), "{o:?}");
    assert!(d.app().guests.here.is_some());
    // the board follows and is saved: the case takes it over by itself, as nothing is left to decide
    let s = std::fs::read_to_string(&p).unwrap();
    let s = s.replace("(end 160 140)", "(end 184 140)").replace("(at 156 ", "(at 180 ");
    std::fs::write(&p, s).unwrap();
    d.go("key Ctrl Tab; wait 2600");
    d.s.rest().unwrap();
    d.go("wait 2600");
    d.s.rest().unwrap();
    let w = d.app().work().unwrap();
    let (id, c) = w.cases().next().unwrap();
    assert_eq!((c.board.w, w.fit_of(id).unwrap().1.size()[0]), (84.0, 90.0), "{}", d.told());
    let _ = std::fs::remove_file(p);
}
