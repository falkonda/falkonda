//! What is told while something takes time: it stays until the work is over, and no bar is full before that.
use crate::app::App;
use crate::going::Phase;
use crate::walk::Desk;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

/// Time goes on, whatever still works beside the window.
fn on(d: &mut Desk, ms: f64) { d.s.f.ahead += ms; d.s.f.tick(); d.s.f.view(); }

#[test]
fn what_takes_long_is_told_until_it_is_over() {
    let mut d = Desk::new("going-long");
    let (go, wait) = channel::<()>();
    let hold = d.s.f.app.long("Reading big.step".into());
    d.app().worker.later(move |_| { let _ = wait.recv(); move |_: &mut App| drop(hold) });
    on(&mut d, 50.0);
    assert!(!d.says("Reading big.step"), "a moment is not worth a word");
    on(&mut d, 400.0);
    assert!(d.says("Reading big.step"));
    // much longer than a message stays, with another one beside it
    on(&mut d, 9000.0);
    d.s.f.app.tell("Something else", None);
    on(&mut d, 300.0);
    assert!(d.says("Reading big.step, 9 s so far") && d.says("Something else"));
    // the line moves by itself, but slowly enough to leave the computer to the work
    let wake = d.app().wake().unwrap() - d.app().clock;
    assert!((1.0..=41.0).contains(&wake), "{wake}");
    d.s.f.app.set.calm = true;
    on(&mut d, 1100.0);
    assert!(d.app().going_wake().unwrap() - d.app().clock > 900.0);
    d.s.f.app.set.calm = false;
    go.send(()).unwrap();
    d.s.rest().unwrap();
    on(&mut d, 50.0);
    assert!(!d.says("Reading big.step") && d.app().going_wake().is_none());
}

#[test]
fn a_crash_ends_it_too() {
    let mut d = Desk::new("going-crash");
    let hold = d.s.f.app.long("Reading bad.step".into());
    d.app().worker.later(move |_| -> fn(&mut App) { let _hold = hold; panic!("made for this test") });
    d.s.rest().unwrap();
    on(&mut d, 500.0);
    assert!(!d.says("Reading bad.step") && d.told().contains("went wrong"), "{}", d.told());
}

/// Whether something on the screen begins with this.
fn begins(d: &Desk, words: &str) -> bool {
    d.s.f.ui.tree.n.iter().any(|e| !e.r.meet(e.seen).is_empty() && matches!(&e.kind, app_ui::el::Kind::Text(q) if q.spans.iter().map(|s| s.text.as_str()).collect::<String>().starts_with(words)))
}

/// Every state of a file on its way, as the window shows it.
fn phases(d: &mut Desk) -> Vec<Phase> {
    let (from, mut l) = (Instant::now(), vec![]);
    while let Some(p) = d.app().saving.as_ref().map(crate::picture::Saving::phase) {
        assert!(from.elapsed() < Duration::from_secs(120), "it is never saved");
        if l.last() != Some(&p) { l.push(p); }
        let word = match p { Phase::Ready => "Getting ready", Phase::Light => "Saving", Phase::Noise => "Taking the noise out", Phase::Film => "Putting the film together", Phase::Write => "Writing the file" };
        d.s.f.view();
        let c = d.s.cut();
        assert!(c.is_empty(), "{p:?}: {c:?}");
        assert!(begins(d, word), "{p:?}");
        assert_eq!(d.says("Stop"), p != Phase::Write);
        if let Some(o) = d.app().worker.wait(2) { d.s.f.app.got(o); }
        // so that every state has its time below it as well
        d.s.f.ahead += 700.0;
        d.s.f.tick();
    }
    l
}
#[test]
fn a_picture_tells_what_comes_after_the_light() {
    let mut d = Desk::at_page("going-picture");
    let to = d.file();
    d.s.f.app.pic_most = 8;
    d.s.f.app.pic_set(|p| (p.size, p.w, p.h, p.samples, p.clean) = (app_doc::pic::Size::Own, 400, 300, 8, true));
    d.s.f.app.pic_write(to.clone());
    let l = phases(&mut d);
    assert!(l.contains(&Phase::Noise) && l.last() == Some(&Phase::Write), "{l:?}");
    assert!(to.exists() && l.windows(2).all(|q| (q[0] as u8) < q[1] as u8), "{l:?}");
}
#[test]
fn a_film_is_on_its_way_until_it_is_on_the_disk() {
    let mut d = Desk::at_page("going-film");
    let to = d.file().with_extension("mp4");
    d.s.f.app.pic_set(|p| (p.samples, p.film) = (64, 4));
    d.s.f.app.pic_write(to.clone());
    let l = phases(&mut d);
    assert!(l.last() == Some(&Phase::Write) && to.exists(), "{l:?}");
}
