//! How one looks at the board: a turned view, what the pointer catches, and colours that go with the system.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::catch::Catch;
use ecad_app::document::Target;
use ecad_app::input::{Event, Key, Mods};
use ecad_app::prefs::Prefs;
use ecad_app::theme::Shade;
use ecad_geom::Pt;

fn first(p: &Person) -> Pt {
    p.doc().board.footprints[0].transform.translate
}

fn waits(p: &mut Person) {
    while p.app.is_lining_up() {
        std::thread::sleep(std::time::Duration::from_millis(1));
        p.wait(0.01);
    }
}

#[test]
fn a_turned_view_leaves_the_board_as_it_is() {
    let mut p = Person::new();
    let (board, before) = (p.doc().board.clone(), first(&p));
    let at = [f64::from(before.x), f64::from(before.y)];
    for turn in 1..=4 {
        p.does(Event::Mods(Mods { alt: true, ..Mods::default() }));
        p.presses(Key::Letter('r'));
        p.does(Event::Mods(Mods::default()));
        p.wait(0.3);
        assert_eq!(p.app.camera.turns(), turn % 4);
        // What is clicked is what lies there on the screen.
        p.clicks(at[0] / 1e6, at[1] / 1e6);
        p.wait(0.6);
        assert_eq!(p.has(), ["Part on the front  R1"], "after {turn} quarters");
        p.presses(Key::Escape);
    }
    assert!(p.doc().board.writes_like(&board));
    // The arrow keys go where they point.
    p.app.run(Command::TurnView);
    p.app.select(vec![Target::Part(0)]);
    p.wait(0.1);
    let seen = |p: &Person| p.app.camera.to_screen([f64::from(first(p).x), f64::from(first(p).y)]);
    let was = seen(&p);
    p.presses(Key::Right);
    p.wait(0.1);
    let now = seen(&p);
    assert!(now[0] > was[0] + 1.0 && (now[1] - was[1]).abs() < 1.0, "{was:?} {now:?}");
}

#[test]
fn left_is_left_in_a_turned_view_too() {
    let mut p = Person::new();
    p.app.run(Command::TurnView);
    p.app.select(vec![Target::Part(0), Target::Part(1)]);
    p.app.run(Command::LineLeft);
    waits(&mut p);
    let all: Vec<Pt> = p.doc().board.footprints.iter().map(|f| f.transform.translate).collect();
    let seen = |q: Pt| p.app.camera.to_screen([f64::from(q.x), f64::from(q.y)]);
    assert!((seen(all[0])[0] - seen(all[1])[0]).abs() < 1.0, "{all:?}");
}

#[test]
fn one_part_goes_to_the_grid() {
    let mut p = Person::new();
    p.app.set_prefs(Prefs { catch: Catch { step: Some(100_000), ..Catch::default() }, ..Prefs::default() });
    p.app.select(vec![Target::Part(0)]);
    // Off the grid first, by a hair.
    p.does(Event::Mods(Mods { alt: true, ..Mods::default() }));
    p.app.run(Command::Move);
    let at = first(&p);
    p.points(f64::from(at.x + 137_000) / 1e6, f64::from(at.y + 41_000) / 1e6);
    p.clicks(f64::from(at.x + 137_000) / 1e6, f64::from(at.y + 41_000) / 1e6);
    p.does(Event::Mods(Mods::default()));
    p.waits_for_the_router();
    assert_ne!(first(&p).x % 100_000, 0, "{:?}", first(&p));
    p.app.select(vec![Target::Part(0)]);
    p.app.run(Command::ToGrid);
    waits(&mut p);
    assert_eq!((first(&p).x % 100_000, first(&p).y % 100_000), (0, 0));
}

#[test]
fn what_the_pointer_catches_is_said_and_can_be_switched() {
    let mut p = Person::new();
    p.wait(0.1);
    assert!(!p.app.is_catching());
    p.app.run(Command::Catch);
    p.wait(0.1);
    assert!(p.app.is_catching());
    p.clicks_button("catch the grid");
    p.wait(0.1);
    assert!(!p.app.prefs.catch.to_grid);
    p.presses(Key::Escape);
    p.wait(0.1);
    assert!(!p.app.is_catching());
    // Now a part goes to any place, without a key held down.
    let at = first(&p);
    p.app.select(vec![Target::Part(0)]);
    p.app.run(Command::Move);
    p.points(f64::from(at.x + 137_123) / 1e6, f64::from(at.y) / 1e6);
    p.clicks(f64::from(at.x + 137_123) / 1e6, f64::from(at.y) / 1e6);
    p.waits_for_the_router();
    assert_ne!(first(&p).x % 1_000, 0, "{:?}", first(&p));
}

#[test]
fn the_colours_go_with_the_system() {
    let mut p = Person::new();
    p.app.system_shade.set(false);
    p.wait(0.1);
    assert_eq!(p.app.shade(), Shade::Dark, "nobody asked for it");
    p.app.run(Command::Colors);
    p.wait(0.2);
    p.clicks_button("as the system");
    p.wait(0.1);
    assert_eq!(p.app.shade(), Shade::Light);
    p.app.system_shade.set(true);
    p.wait(0.1);
    assert_eq!(p.app.shade(), Shade::Dark);
    // Whoever picks one gets that one, whatever the system says.
    p.app.choose_shade(Shade::Light);
    p.wait(0.1);
    assert!(!p.app.prefs.as_system);
    assert_eq!(p.app.shade(), Shade::Light);
}
