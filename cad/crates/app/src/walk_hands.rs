//! 3D mice, trackpads and fingers on glass, used like somebody at the desk would. Nobody here has any of these devices: what the 3D mice
//! say comes from recordings (`app-puck/tests/recorded.rs` tells whose), the rest is made up from what the systems promise.
use crate::fly::{Fingers, Takes};
use crate::guest::Input;
use crate::walk::Desk;
use app_puck::{Axes, Event, devices};
use app_stage::Cam;

const TAPES: [(&str, (u16, u16), &str); 3] = [
    ("SpaceNavigator", (0x046d, 0xc626), include_str!("../../app-puck/tests/tapes/navigator.txt")),
    ("SpaceMouse Wireless", (0x256f, 0xc62e), include_str!("../../app-puck/tests/tapes/wireless.txt")),
    ("SpaceMouse Enterprise", (0x256f, 0xc633), include_str!("../../app-puck/tests/tapes/enterprise.txt")),
];
struct Tape(std::vec::IntoIter<Vec<u8>>);
impl std::io::Read for Tape { fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> { let r = self.0.next().ok_or(std::io::ErrorKind::Other)?; b[..r.len()].copy_from_slice(&r); Ok(r.len()) } }

impl Desk {
    fn cam(&self) -> Cam { self.app().work().expect("nothing is open").scene.cam }
    fn with_puck(name: &str) -> Self { let mut d = Self::new(name); d.go("sample"); d.s.rest().unwrap(); d.go("plug"); d.s.rest().unwrap(); d }
    /// What a 3D mouse sent, one report every 16 ms, each followed by what the window does then.
    fn tape(&mut self, ids: (u16, u16), tape: &str) -> Vec<Cam> {
        let m = devices::lookup(ids.0, ids.1).unwrap();
        let all: Vec<Vec<u8>> = tape.lines().map(|l| l.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()).collect();
        let (to, from) = std::sync::mpsc::channel();
        self.s.f.app.puck.from = Some(from);
        to.send(Event::Here(m.name.into(), m.layout)).unwrap();
        let mut out = vec![];
        app_puck::read(Tape(all.into_iter()), m.format, &mut |e| { to.send(e).unwrap(); for _ in 0..3 { self.s.f.ahead += 16.0; self.s.f.tick(); } out.push(self.cam()); true });
        to.send(Event::Gone).unwrap();
        self.s.f.ahead += 16.0;
        self.s.f.tick();
        out
    }
}

#[test]
fn three_recorded_models_drive_the_view() {
    for (name, ids, tape) in TAPES {
        let mut d = Desk::with_puck(&format!("tape{:x}", ids.1));
        let was = d.cam();
        let all = d.tape(ids, tape);
        let now = d.cam();
        let (e, f) = (was.eye(800.0, 600.0, kern_math::Aabb3::EMPTY), now.eye(800.0, 600.0, kern_math::Aabb3::EMPTY));
        if name.ends_with("Enterprise") {
            // tilted away and leaned over, which level ground does not do
            assert!(now.pitch < was.pitch && now.roll == 0.0, "{name}: {was:?} {now:?}");
        } else {
            // pushed down: the part goes down, so the view goes up. Then twisted clockwise, as seen from above: so does the part
            let pushed = all.iter().find(|c| **c != was).unwrap();
            assert!((pushed.t - was.t).dot(e.y) > 0.0 && pushed.yaw == was.yaw, "{name}: {was:?} {pushed:?}");
            assert!(now.yaw > was.yaw && now.pitch == was.pitch, "{name}: {was:?} {now:?}");
        }
        assert!(f.at.dist(e.at) > 1e-6);
        // unplugged while it was held: nothing goes on, and the rest of the program works
        assert!(d.app().puck.name.is_none() && d.app().puck.axes.rests());
        d.go("wait 500"); d.s.rest().unwrap();
        assert_eq!(d.cam(), now, "{name} goes on alone");
        d.go("key Esc; key F6"); d.s.rest().unwrap();
        assert_ne!(d.cam(), now, "{name}, {}", d.told());
    }
}

#[test]
fn what_the_cap_does_to_a_part() {
    let mut d = Desk::with_puck("cap");
    assert!(d.told().starts_with("SpaceNavigator is ready"));
    let was = d.cam();
    let e = was.eye(800.0, 600.0, kern_math::Aabb3::EMPTY);
    d.go("cap 1 0 0 0 0 0 200");
    assert!((d.cam().t - was.t).dot(e.x) < -1.0 && (d.cam().t - was.t).dot(e.y).abs() < 1e-6, "the part goes right");
    d.go("key F6; wait 900"); d.s.rest().unwrap();
    let was = d.cam();
    d.go("cap 0 0 1 0 0 0 200");
    assert!(d.cam().h < was.h * 0.9, "pulled nearer it is larger");
    d.go("key F6; wait 900"); d.s.rest().unwrap();
    // a second with the cap all the way turns by a good part of a round, and never faster with a slower computer
    let was = d.cam();
    d.go("cap 0 0 0 0 1 0 1000");
    assert!((was.yaw - d.cam().yaw - 2.6).abs() < 0.06, "{}", was.yaw - d.cam().yaw);
    // the middle of the part stays where it is, for all of it was seen
    let (b, w) = (d.app().work().unwrap().in_view().center(), d.app().work().unwrap());
    let p = was.eye(f64::from(w.room.w), f64::from(w.room.h), w.scene.bounds()).project(b);
    let q = w.eye().project(b);
    assert!((p.0 - q.0).abs() < 1e-3 && (p.1 - q.1).abs() < 1e-3, "{p:?} {q:?}");
    // level: leaning does nothing. Free: it does, and "Fit to window" brings the ground back
    let was = d.cam();
    d.go("cap 0 0 0 0 0 1 300");
    assert_eq!(d.cam(), was);
    d.s.f.app.set.hands.free = true;
    d.go("cap 0 0 0 0 0 1 300");
    assert!(d.cam().roll.abs() > 0.3, "{:?}", d.cam());
    d.go("key F6; wait 900"); d.s.rest().unwrap();
    assert_eq!(d.cam().roll, 0.0);
    // another window is in front: the cap belongs to that one
    let was = d.cam();
    d.s.f.app.active = false;
    d.go("cap 1 1 1 1 1 1 300; button 1");
    assert!(d.cam() == was && d.app().find.is_none());
    d.s.f.app.active = true;
    // turned off by a button, it still moves
    d.s.f.app.puck_does("turns");
    d.go("cap 0 0 0 1 1 1 300");
    assert_eq!(d.cam(), was);
    d.go("cap 1 0 0 1 1 1 300");
    assert!(d.cam().t.dist(was.t) > 1.0 && d.cam().yaw == was.yaw);
    // nonsense from a broken one does no harm
    for v in [f64::NAN, f64::INFINITY, 1e300, -1e300] { d.s.f.app.puck_says(Event::Motion(Axes([v; 6]))); for _ in 0..5 { d.s.f.ahead += 16.0; d.s.f.tick(); } }
    d.s.f.app.puck_says(Event::Motion(Axes::default()));
    let c = d.cam();
    assert!(c.h.is_finite() && c.yaw.is_finite() && c.t.x.is_finite(), "{c:?}");
    d.go("key F6; wait 900"); d.s.rest().unwrap();
    assert!(d.cam().h > 1.0);
}

#[test]
fn buttons_of_a_3d_mouse() {
    let mut d = Desk::with_puck("button");
    d.go("button 1");
    assert!(d.app().find.is_some(), "the left one searches");
    d.go("key Esc; cap 1 0 0 0 0 0 300");
    let was = d.cam();
    d.go("button 2; wait 900"); d.s.rest().unwrap();
    assert_ne!(d.cam(), was, "the right one shows everything");
    // a large one, with the views on its buttons
    d.go("plug out; plug pro");
    let n = (1..40).find(|n| app_puck::Layout::Pro.button_name(*n) == Some("T")).unwrap();
    d.go(&format!("button {n}; wait 900")); d.s.rest().unwrap();
    assert!((d.cam().pitch - std::f64::consts::FRAC_PI_2).abs() < 1e-3, "{:?}", d.cam());
    // on its page a button only says which one it is, and another job is given to it there
    d.s.f.app.show_hands();
    d.s.rest().unwrap();
    let was = d.cam();
    assert!(d.says("Push left and right"));
    d.go(&format!("button {n}; cap 1 1 1 1 1 1 200")); d.s.rest().unwrap();
    assert!(d.cam() == was && d.says("Look from the top"));
    d.go("click Look from the top; click Undo"); d.s.rest().unwrap();
    assert_eq!(d.app().set.hands.buttons, [("T".to_string(), "Ctrl Z".to_string())]);
    d.go("click All buttons as they were; click Fastest; click One thing at a time; fingers 0 -200; click The camera; click Lift the cap to come nearer");
    let h = d.app().set.hands.clone();
    assert!(h.buttons.is_empty() && h.speed == 2.25 && h.takes == Takes::One && h.camera && h.lift, "{h:?}");
    // all of it is still there at the next start
    let t = d.app().set.to_text();
    assert_eq!(crate::set::Settings::from_text(&t).unwrap().hands, h);
}

#[test]
fn flat_pages_only_move() {
    let mut d = Desk::with_puck("flat");
    d.s.f.app.open_paper();
    d.s.rest().unwrap();
    let e = d.app().paper_eye();
    d.go("cap 0 0 0 1 1 1 200");
    assert_eq!(d.app().paper_eye(), e);
    d.go("cap 1 0 0 0 0 0 200");
    assert!(d.app().paper_eye().c.x < e.c.x && d.app().paper_eye().k == e.k);
    d.go("cap 0 0 1 0 0 0 200");
    assert!(d.app().paper_eye().k > e.k * 1.1);
    // two fingers push the paper, whatever they do elsewhere, and what lies between them stays when they spread
    let p = d.app().stage().mid() + app_ui::geom::pt(60.0, 40.0);
    let e = d.app().paper_eye();
    d.go(&format!("move {} {}; fingers 30 -20", p.x, p.y));
    let f = d.app().paper_eye();
    assert!((f.c.x - (e.c.x - 30.0 / e.k)).abs() < 1e-3 && (f.c.y - (e.c.y + 20.0 / e.k)).abs() < 1e-3, "{e:?} {f:?}");
    let was = d.app().paper_at(p);
    d.go("spread 1.5");
    let now = d.app().paper_at(p);
    assert!((was.x - now.x).abs() < 1e-2 && (was.y - now.y).abs() < 1e-2 && d.app().paper_eye().k > f.k * 1.4);
    // a sketch stays flat before the eye
    let mut d = Desk::sketch("flatsketch");
    d.s.rest().unwrap();
    d.go("plug");
    let c = d.cam();
    d.go("cap 0 0 0 1 1 1 200");
    assert_eq!(d.cam(), c);
    let p = d.app().stage().mid();
    d.go(&format!("move {} {}; fingers 40 0", p.x, p.y));
    assert!(d.cam().t.dist(c.t) > 1.0 && d.cam().yaw == c.yaw && d.cam().pitch == c.pitch);
}

#[test]
fn two_fingers_on_a_trackpad() {
    let mut d = Desk::with_puck("pad");
    let p = d.app().stage().mid();
    d.go(&format!("move {} {}", p.x, p.y));
    let c = d.cam();
    d.go("fingers 50 0");
    assert!((d.cam().yaw - (c.yaw - 50.0 * 0.0062)).abs() < 1e-9 && d.cam().pitch == c.pitch && d.cam().h == c.h);
    let c = d.cam();
    d.go("fingers 50 0 +shift");
    assert!(d.cam().yaw == c.yaw && d.cam().t.dist(c.t) > 1.0);
    let c = d.cam();
    d.go("fingers 0 20 +ctrl");
    assert!(d.cam().h < c.h && d.cam().yaw == c.yaw);
    let c = d.cam();
    d.go("spread 1.25");
    assert!((d.cam().h - c.h / 1.25).abs() < 1e-6 * c.h, "{} {}", c.h, d.cam().h);
    // the other ways of it
    d.s.f.app.set.hands.fingers = Fingers::Move;
    d.s.f.app.set.hands.reverse = true;
    let c = d.cam();
    d.go("fingers 30 0");
    let e = c.eye(800.0, 600.0, kern_math::Aabb3::EMPTY);
    assert!((d.cam().t - c.t).dot(e.x) > 0.5 && d.cam().yaw == c.yaw);
    d.s.f.app.set.hands.fingers = Fingers::Zoom;
    d.s.f.app.set.hands.reverse = false;
    let c = d.cam();
    d.go("fingers 0 30");
    assert!(d.cam().h < c.h && d.cam().yaw == c.yaw);
    // a list scrolls, and nothing behind it moves
    d.s.f.app.show_hands();
    d.s.rest().unwrap();
    let (c, k) = (d.cam(), app_ui::el::key(("settings", "hands")));
    let r = d.s.f.ui.rect(k).unwrap().mid();
    d.go(&format!("move {} {}; fingers 0 -60", r.x, r.y));
    assert!(d.cam() == c && d.s.f.ui.scrolls.get(&k).is_some_and(|s| (*s - 60.0).abs() < 1e-3), "{:?}", d.s.f.ui.scrolls);
}

#[test]
fn fingers_on_glass() {
    let mut d = Desk::with_puck("glass");
    let p = d.app().stage().mid();
    let hit = d.app().work().unwrap().under(p, true, false).is_some();
    assert!(hit, "the sample lies in the middle");
    // a tap picks, and leaves nothing that glows under a finger that is gone
    d.go(&format!("finger 7 down {0} {1}; finger 7 up {0} {1}", p.x, p.y));
    d.s.rest().unwrap();
    assert!(!d.app().work().unwrap().sel.is_empty() && d.app().work().unwrap().hot.is_none());
    d.go("key Esc; key Esc"); d.s.rest().unwrap();
    // one finger turns
    let q = app_ui::geom::pt(d.app().stage().x + 30.0, d.app().stage().bottom() - 30.0);
    let c = d.cam();
    d.go(&format!("finger 1 down {} {}; finger 1 move {} {}; finger 1 move {} {}; finger 1 up {4} {5}", q.x, q.y, q.x + 20.0, q.y, q.x + 60.0, q.y));
    assert!((c.yaw - d.cam().yaw - 60.0 * 0.0062).abs() < 1e-6, "{}", c.yaw - d.cam().yaw);
    // two fingers: 40 to the right and half as far apart again. What lay between them still does
    d.go("key F6; wait 900"); d.s.rest().unwrap();
    let c = d.cam();
    let w = d.app().work().unwrap();
    let under = w.scene.touch(&w.eye(), w.local(p).0, w.local(p).1).unwrap().p;
    d.go(&format!("finger 1 down {} {y}; finger 2 down {} {y}; finger 1 move {} {y}; finger 2 move {} {y}", p.x - 50.0, p.x + 50.0, p.x - 35.0, p.x + 115.0, y = p.y));
    let w = d.app().work().unwrap();
    let (x, y, _) = w.eye().project(under);
    let to = w.local(p + app_ui::geom::pt(40.0, 0.0));
    assert!((d.cam().h - c.h / 1.5).abs() < c.h * 1e-3 && d.cam().yaw == c.yaw, "{} {}", c.h, d.cam().h);
    assert!((x - to.0).abs() < 1e-3 && (y - to.1).abs() < 1e-3, "{x} {y} {to:?}");
    // and twisted
    let c = d.cam();
    d.go(&format!("finger 1 move {} {}; finger 2 move {} {}", p.x + 40.0, p.y - 75.0, p.x + 40.0, p.y + 75.0));
    assert!((d.cam().yaw - c.yaw).abs() > 0.2, "{} {}", c.yaw, d.cam().yaw);
    // one is lifted: the other one does not grab the part all of a sudden
    let c = d.cam();
    d.go(&format!("finger 2 up {0} {1}; finger 1 move {0} {1}; finger 1 up {0} {1}", p.x, p.y)); d.s.rest().unwrap();
    assert!(d.cam() == c && d.app().work().unwrap().sel.is_empty() && !d.s.f.touched());
    // a finger that turns, and a second one comes: the press of the first is taken back, and nothing stays held
    d.go(&format!("finger 1 down {} {}; finger 1 move {} {}; finger 2 down {} {}; finger 1 up {0} {1}; finger 2 up {0} {1}", q.x, q.y, q.x + 30.0, q.y, p.x, p.y));
    assert!(!d.s.f.ui.pressed() && d.app().grab.is_none());
    // held still it is the right button
    d.go(&format!("finger 1 down {} {}; wait 700", p.x, p.y)); d.s.rest().unwrap();
    assert!(d.app().ring.is_some());
    d.go(&format!("finger 1 up {} {}", p.x, p.y)); d.s.rest().unwrap();
    assert!(d.app().ring.is_some(), "it stays open for the next tap");
    d.go("key Esc");
    // a list goes with the finger
    d.s.f.app.show_hands();
    d.s.rest().unwrap();
    let k = app_ui::el::key(("settings", "hands"));
    let r = d.s.f.ui.rect(k).unwrap().mid();
    d.go(&format!("finger 1 down {0} {1}; finger 1 move {0} {2}; finger 1 move {0} {3}; finger 1 up {0} {3}", r.x, r.y, r.y - 30.0, r.y - 80.0));
    assert!(d.s.f.ui.scrolls.get(&k).is_some_and(|s| (*s - 80.0).abs() < 1.0), "{:?}", d.s.f.ui.scrolls);
}

/// Hands that do anything at all in any order: nothing falls over, nothing stays pressed.
#[test]
fn wild_hands() {
    let mut d = Desk::with_puck("wild hands");
    let mut s = 77u64;
    let mut dice = move |n: u64| { s ^= s << 13; s ^= s >> 7; s ^= s << 17; s % n };
    let mut lie: Vec<(u64, f32, f32)> = vec![];
    for i in 0..3000 {
        let (x, y) = (dice(1600) as f32, 100.0 + dice(800) as f32);
        match dice(14) {
            0..=3 if lie.len() < 5 => { let id = i; lie.push((id, x, y)); d.s.f.touch(id, crate::fingers::Tip::Down, app_ui::geom::pt(x, y)); }
            4..=7 => if let Some(f) = lie.first_mut() { f.1 += dice(60) as f32 - 30.0; f.2 += dice(60) as f32 - 30.0; d.s.f.touch(f.0, crate::fingers::Tip::Move, app_ui::geom::pt(f.1, f.2)); }
            8 | 9 => if !lie.is_empty() { let f = lie.remove(dice(lie.len() as u64) as usize); d.s.f.touch(f.0, if dice(5) == 0 { crate::fingers::Tip::Lost } else { crate::fingers::Tip::Up }, app_ui::geom::pt(f.1, f.2)); }
            10 => d.s.f.fingers(dice(100) as f64 - 50.0, dice(100) as f64 - 50.0),
            11 => d.s.f.spread(0.5 + dice(100) as f64 / 60.0),
            12 => { let a: [f64; 6] = std::array::from_fn(|_| dice(200) as f64 / 100.0 - 1.0); d.s.f.app.puck_says(Event::Motion(Axes(if dice(2) == 0 { a } else { [0.0; 6] }))); }
            _ => { d.s.f.ahead += dice(120) as f64; if dice(30) == 0 { d.s.f.key(Some(app_ui::ui::Key::Escape), None); } }
        }
        d.s.f.ahead += 8.0;
        d.s.f.tick();
    }
    for f in lie { d.s.f.touch(f.0, crate::fingers::Tip::Up, app_ui::geom::pt(f.1, f.2)); }
    d.s.f.app.puck_says(Event::Gone);
    d.s.f.tick();
    assert!(!d.s.f.ui.pressed() && !d.s.f.touched());
}

#[test]
fn a_board_gets_all_of_it() {
    let (mut d, n) = crate::walk_guest::with("hands");
    d.go("plug"); d.s.rest().unwrap();
    d.s.f.app.open_guest(Some(std::path::Path::new("/none/a.kicad_pcb")), false);
    d.s.rest().unwrap();
    n.borrow_mut().came.clear();
    d.go("cap 0 0 0 0 1 0 32");
    assert!(n.borrow().came.iter().any(|i| matches!(i, Input::Fly { at: None, turn, go, zoom, free: false } if turn[1] > 0.0 && *go == (0.0, 0.0) && *zoom == 1.0)), "{:?}", n.borrow().came);
    n.borrow_mut().came.clear();
    d.go("button 2; move 500 500; fingers 10 0; spread 1.5");
    let l = n.borrow().came.clone();
    assert!(l.contains(&Input::Look(crate::guest::View::All)) && l.contains(&Input::Pinch(1.5)) && l.contains(&Input::Scroll(10.0, 0.0)), "{l:?}");
    // one finger is its left button, two have the view
    n.borrow_mut().came.clear();
    d.go("finger 1 down 500 500; finger 1 move 540 500; finger 1 up 540 500");
    assert_eq!(n.borrow().came.iter().filter(|i| matches!(i, Input::Down(0) | Input::Up(0))).count(), 2);
    n.borrow_mut().came.clear();
    d.go("finger 1 down 500 500; finger 2 down 600 500; finger 2 move 700 500; finger 2 up 700 500; finger 1 up 500 500");
    assert!(n.borrow().came.iter().any(|i| matches!(i, Input::Fly { at: Some(_), zoom, go, .. } if (*zoom - 2.0).abs() < 1e-3 && go.0 > 49.0)), "{:?}", n.borrow().came);
    assert!(!n.borrow().came.iter().any(|i| matches!(i, Input::Down(_))));
}

/// The cap moves what is open now, and it stands still once the plug is out. Nothing waits here for a page to have worked out all of it.
fn moves(d: &mut Desk, page: &str) {
    d.s.f.app.set.hands.free = true;
    d.go("wait 1500; wait 50");
    let was = d.cam();
    d.go("cap 0.4 0 0.5 0.3 0.7 0.4 200");
    let now = d.cam();
    assert!(now.yaw != was.yaw && now.h < was.h && now.t != was.t, "{page}: {was:?} {now:?}");
    // a picture is kept with a level ground, everything else may lean
    assert_eq!(now.roll == 0.0, page == "Picture", "{page}: {now:?}");
    d.go("plug out; wait 50; wait 50");
    assert_eq!(d.cam(), now, "{page}: it stands still without the plug");
}
#[test]
fn the_cap_works_on_every_page_with_a_view() {
    type Open = fn(&crate::app::App) -> bool;
    let pages: [(&str, Open); 4] = [("Print it", |a| a.prints().is_some()), ("Mill it", |a| a.mills().is_some()), ("Picture", |a| a.page().is_some()), ("Strength and heat", |a| a.test().is_some())];
    for (page, open) in pages {
        let mut d = Desk::with_puck(&format!("every{}", page.len()));
        d.go(&format!("fine 2; click {page}"));
        assert!(open(d.app()), "{page} is not open");
        let t = std::time::Instant::now();
        moves(&mut d, page);
        println!("{page} {:?}", t.elapsed());
    }
}
#[test]
fn the_cap_moves_an_assembly_also_while_it_runs() {
    let mut d = Desk::new("capswing");
    d.bring_swing();
    d.go("plug");
    moves(&mut d, "assembly");
    d.go("plug; click Simulate; wait 300; run 0.1");
    assert!(d.app().asm().unwrap().runs());
    moves(&mut d, "running");
    assert!(d.app().asm().unwrap().runs(), "it runs on");
}
