//! Parts that make way for others.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_even::bumps;
use ecad_geom::Pt;

#[test]
fn parts_make_way_for_one_that_is_put_down() {
    let mut p = Person::new();
    let at = |p: &Person| -> Vec<Pt> { p.doc().board.footprints.iter().map(|f| f.transform.translate).collect() };
    let old = p.doc().board.clone();
    let start = at(&p);
    let name = old.footprints[1].reference().to_owned();
    // Without the wish parts may lie on each other, and the command brings them apart.
    p.clicks(10.0, 10.0);
    p.wait(0.6);
    p.drags([10.0, 10.0], [28.5, 10.0]);
    p.waits_until("it is down", |p| !p.app.is_landing());
    assert_eq!(at(&p)[1], start[1]);
    p.app.run(Command::PushAside);
    p.waits_until("the others", |p| !p.app.is_lining_up());
    assert_ne!(at(&p)[1], start[1], "{name} makes way: {:?} {:?} {:?}", p.app.notice.as_ref().map(|n| n.text.clone()), p.has(), at(&p));
    let node = p.doc().board.footprints[0].node;
    assert!(bumps(&old, &p.doc().board, &[node]).is_empty());
    p.command('z');
    p.command('z');
    assert_eq!(at(&p), start);
    // With it that happens by itself, and one step takes both back.
    p.app.run(Command::Catch);
    p.wait(0.1);
    p.clicks_button("push parts");
    p.presses(ecad_app::input::Key::Escape);
    p.wait(0.6);
    p.presses(ecad_app::input::Key::Escape);
    p.wait(0.6);
    p.clicks(10.0, 10.0);
    p.wait(0.6);
    p.drags([10.0, 10.0], [28.5, 10.0]);
    p.waits_until("it is down", |p| !p.app.is_landing());
    p.waits_until("the others", |p| !p.app.is_lining_up());
    assert_ne!(at(&p)[1], start[1], "{:?} {:?} {:?} {}", p.app.notice.as_ref().map(|n| n.text.clone()), p.has(), at(&p), p.app.prefs.catch.pushes);
    assert!(bumps(&old, &p.doc().board, &[node]).is_empty());
    p.command('z');
    assert_eq!(at(&p), start);
}
