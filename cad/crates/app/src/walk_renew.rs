//! New versions of the program, here with one that only writes down what is asked of it.
use crate::app::{Sheet, Want};
use crate::files::Old;
use crate::guest::{Guest, Maker};
use crate::renew::{Renewal, Step, Tidings};
use crate::walk::Desk;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

#[derive(Default)]
struct Notes { now: Tidings, did: Vec<String>, refuses: bool, alone: bool }
struct Fake(Rc<RefCell<Notes>>);
impl Renewal for Fake {
    fn tidings(&mut self) -> Tidings { self.0.borrow().now.clone() }
    fn look(&mut self) { self.0.borrow_mut().did.push("look".into()); }
    fn fetch(&mut self) { self.0.borrow_mut().did.push("fetch".into()); }
    fn alone(&mut self, on: bool) { self.0.borrow_mut().alone = on; }
    fn install(&mut self, back: bool, open: Option<&Path>) -> Result<(), String> {
        let mut n = self.0.borrow_mut();
        n.did.push(format!("{} {}", if back { "back" } else { "install" }, open.and_then(|p| p.extension()).map_or("nothing".into(), |e| e.to_string_lossy())));
        if n.refuses { Err("The disk is full".into()) } else { Ok(()) }
    }
    fn end(&mut self) {}
    fn shown(&mut self) {}
    fn greeting(&mut self) -> Option<String> { Some("This is version 0.2.0 now".into()) }
    fn page(&self) -> &'static str { "https://example.org" }
}
struct Shop(Rc<RefCell<Notes>>);
impl Maker for Shop {
    fn what(&self) -> &'static str { "circuit board" }
    fn takes(&self, _: &Path) -> bool { false }
    fn ends(&self) -> Vec<String> { vec![] }
    fn make(&mut self, _: Option<&Path>, _: bool, _: Arc<dyn Fn() + Send + Sync>) -> Box<dyn Guest> { unreachable!() }
    fn recent(&self) -> Vec<Old> { vec![] }
    fn forget(&mut self, _: &Path) {}
    fn renewal(&mut self, alone: bool, _: Arc<dyn Fn() + Send + Sync>) -> Option<Box<dyn Renewal>> { self.0.borrow_mut().alone = alone; Some(Box::new(Fake(self.0.clone()))) }
}
fn with(name: &str) -> (Desk, Rc<RefCell<Notes>>) {
    let mut d = Desk::new(name);
    let n = Rc::new(RefCell::new(Notes::default()));
    d.s.f.app.guests.maker = Some(Box::new(Shop(n.clone())));
    d.s.f.app.renews();
    d.go("wait 50");
    (d, n)
}
fn is(d: &mut Desk, n: &Rc<RefCell<Notes>>, step: Step) { n.borrow_mut().now.step = step; d.go("wait 50"); }

#[test]
fn without_one_nothing_shows() {
    let mut d = Desk::new("renew-none");
    d.go("key Ctrl ,");
    assert!(d.says("About") && !d.says("New versions"));
    d.go("key Esc; click Find or do anything; type new version");
    assert!(!d.says("New versions"));
}

#[test]
fn a_new_version_comes_and_opens() {
    let (mut d, n) = with("renew-comes");
    assert_eq!(d.told(), "This is version 0.2.0 now");
    d.go("key Ctrl ,; click New versions; click Look now");
    assert_eq!(n.borrow().did, ["look"]);
    is(&mut d, &n, Step::Found("0.3.0".into()));
    d.go("click Get it");
    is(&mut d, &n, Step::Coming("0.3.0".into(), 0.42));
    assert!(d.says("42 % of 0 MB is here. You can go on with your work.") && !d.says("Get it"));
    // the last bit is not told as everything, and what comes after it has words of its own
    is(&mut d, &n, Step::Coming("0.3.0".into(), 0.994));
    assert!(d.says("99 % of 0 MB is here. You can go on with your work."));
    is(&mut d, &n, Step::Coming("0.3.0".into(), 1.0));
    assert!(d.says("All of it is here. Checking and unpacking it. You can go on with your work."));
    d.go("key Esc");
    assert!(!d.says("0.3.0 is ready"));
    n.borrow_mut().now.notes = Some(("0.3.0".into(), vec!["• Faster".into()]));
    is(&mut d, &n, Step::Ready("0.3.0".into()));
    // nothing opens by itself, only a button is there
    assert!(d.app().sheet.is_none());
    d.go("click 0.3.0 is ready");
    assert!(d.says("What is new in 0.3.0") && d.says("• Faster"));
    d.go("click Restart into 0.3.0");
    assert_eq!(n.borrow().did[1..], ["fetch", "install nothing"]);
    // the script takes away what is asked of the window, so once more without it
    d.s.f.app.restart(false);
    assert_eq!(d.app().wants, [Want::Close]);
}

#[test]
fn what_was_open_opens_again() {
    let (mut d, n) = with("renew-again");
    d.go("click New project; key Enter; key Shift S; key 1; key Esc; wait 1500");
    n.borrow_mut().now.before = Some("0.1.0".into());
    is(&mut d, &n, Step::Newest);
    d.go("key Ctrl K; type go back to the version; key Enter");
    assert!(matches!(d.app().sheet, Some(Sheet::Settings("new"))));
    d.go("click Go back to 0.1.0");
    assert_eq!(n.borrow().did, ["back cad"]);
}

#[test]
fn a_restart_that_fails_leaves_the_window_open() {
    let (mut d, n) = with("renew-fails");
    n.borrow_mut().refuses = true;
    is(&mut d, &n, Step::Ready("0.3.0".into()));
    d.s.f.app.restart(false);
    assert!(d.app().wants.is_empty() && d.told() == "The disk is full");
    // closing afterwards is only closing
    d.s.f.app.close();
    assert_eq!((n.borrow().did.len(), &d.app().wants[..]), (1, &[Want::Close][..]));
}

#[test]
fn it_can_be_switched_off() {
    let (mut d, n) = with("renew-off");
    assert!(n.borrow().alone);
    d.go("key Ctrl ,; click New versions; click Get new versions automatically");
    assert!(!n.borrow().alone && !d.app().set.renew);
}
