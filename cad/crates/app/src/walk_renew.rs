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
    fn recent(&self) -> Box<dyn FnOnce() -> Vec<Old> + Send> { Box::new(Vec::new) }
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

/// The form itself opens in the browser, which no test does.
#[test]
fn a_problem_can_be_told() {
    let mut d = Desk::new("tell-us");
    d.go("key Ctrl ,; click About");
    assert!(d.says("Report a problem"));
    for w in ["report", "bug", "feedback"] {
        d.go(&format!("key Esc; click Find or do anything; type {w}"));
        assert!(d.says("Report a problem"), "{w}");
        d.go("key Esc");
    }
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
    // nothing opens by itself, only a sign is there
    assert!(d.app().sheet.is_none());
    d.go("click New version 0.3.0; click All that is new");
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

/// Version 0.4.0 is ready, and the pointer is away from the bar.
fn ready(name: &str) -> (Desk, Rc<RefCell<Notes>>) {
    let (mut d, n) = with(name);
    let l = ["An early version.", "", "Get it", "", "• Windows: start it", "", "New since 0.3.0", "", "• Faster autorouter", "• Pictures with a studio", "", "Known mistakes", "", "• One"];
    n.borrow_mut().now.notes = Some(("0.4.0".into(), l.map(String::from).to_vec()));
    d.go("move 800 600");
    is(&mut d, &n, Step::Ready("0.4.0".into()));
    (d, n)
}

#[test]
fn a_sign_in_the_bar_says_it_and_waits() {
    let (mut d, n) = ready("renew-sign");
    d.go("click New version 0.4.0");
    assert!(d.says(&format!("{} 0.4.0 is ready", crate::who().name)));
    assert!(d.says("Faster autorouter") && d.says("Pictures with a studio") && !d.says("Windows: start it") && !d.says("One"));
    d.go("key Esc");
    assert!(d.app().sheet.is_none() && d.says("New version 0.4.0"));
    d.go("click New version 0.4.0; click Later");
    // only the icon stays, and it still opens
    assert!(d.app().sheet.is_none() && !d.says("New version 0.4.0") && d.says("newer"));
    d.go("click newer; click Restart and update");
    assert_eq!(n.borrow().did, ["install nothing"]);
}

#[test]
fn the_sign_waits_for_a_calm_moment() {
    let (mut d, n) = with("renew-calm");
    d.go("move 800 20");
    is(&mut d, &n, Step::Ready("0.4.0".into()));
    assert!(!d.says("New version 0.4.0"));
    d.go("move 800 600; wait 50");
    assert!(d.says("New version 0.4.0"));
    d.go("size 900x600");
    assert!(!d.says("New version 0.4.0") && d.says("newer"));
    // gone when there is nothing new any more
    is(&mut d, &n, Step::Newest);
    assert!(!d.says("newer"));
}

/// Takes pictures of it into the folder `SIGN_SHOTS`, on a computer that can draw.
#[test]
fn pictures_of_the_sign() {
    let Some(to) = std::env::var_os("SIGN_SHOTS").map(std::path::PathBuf::from) else { return };
    let (mut d, _) = ready("renew-pictures");
    let shot = |d: &mut Desk, name: &str| { d.go(&format!("shot {}", to.join(name).display())); };
    d.go("sample; wait 3000");
    for shade in ["light", "dark"] {
        d.go(&format!("{shade}; move 800 600"));
        shot(&mut d, &format!("cad-{shade}-1.png"));
        d.go("click New version 0.4.0; move 800 600");
        shot(&mut d, &format!("cad-{shade}-2.png"));
        d.go("key Esc");
    }
    d.go("size 900x600; move 500 400");
    shot(&mut d, "cad-small-1.png");
    d.go("click newer; move 300 500");
    shot(&mut d, "cad-small-2.png");
}

/// If the fast card cannot take over, that is said at once, with a way to get it.
#[test]
fn a_card_that_needs_a_restart_says_so() {
    let mut d = Desk::new("renew-card");
    d.s.f.app.card_needs_restart("the driver did not answer");
    d.go("wait 50");
    assert!(d.says("Restart to use the fast card") && d.says("Falkonda CAD could not switch to it while it is open: the driver did not answer. A restart begins with the fast card, and your project opens again."));
    // whoever wants it later finds it where the card is chosen
    d.go("click Later; key Ctrl ,; click Speed");
    assert!(d.says("The fast card needs a restart") && d.app().wants.is_empty());
    d.go("click Restart now");
    assert!(d.app().renews.anew.is_some());
    // the script takes away what is asked of the window, so once more without it
    d.s.f.app.restart_same();
    assert_eq!(d.app().wants, [Want::Close]);
    // closing afterwards is only closing
    d.s.f.app.close();
    assert!(d.app().renews.anew.is_none());
}

#[test]
fn the_settings_say_what_draws_and_what_renders() {
    let mut d = Desk::new("renew-cards");
    // Whether a card renders is one answer for the whole program, and a test next to this one may have its page for pictures open.
    // So the card is laid to rest right before each look.
    let rests = |d: &mut Desk, what: &str| (0..50).any(|_| { app_picture::use_card(false); d.s.f.app.dirty = true; d.go("wait 20"); d.says(what) });
    (d.s.f.app.card, d.s.f.app.card_sleeps) = ("Small one".into(), true);
    d.go("key Ctrl ,; click Speed");
    assert!(d.says("Now drawn by Small one. The fast card was asleep when the program began, and Automatic does not wake it. Choose \"The fast card\" to wake it now."));
    assert!(rests(&mut d, "Nothing is rendered now, so the graphics card rests. It starts by itself when you open Picture. It takes a card from NVIDIA, from 2018 or later."));
    d.go("click Render on the graphics card");
    assert!(rests(&mut d, "The processor renders them alone."));
}
