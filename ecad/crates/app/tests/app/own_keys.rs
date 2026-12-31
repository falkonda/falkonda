//! Keys that somebody chooses: for tools, rows of keys, buttons of the mouse and scripts.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::input::{Button, Event, Key, Mods};
use ecad_app::own_keys::Press;

fn press(p: &mut Person, b: Button) {
    p.does(Event::Press(b));
    p.does(Event::Release(b));
}

fn opens(p: &mut Person, tool: &str) {
    p.app.run(Command::Keys);
    p.wait(0.3);
    p.types(tool);
    p.wait(0.3);
}

#[test]
fn a_tool_gets_keys_of_ones_own() {
    let mut p = Person::new();
    opens(&mut p, "flip board");
    p.clicks_button("keys of Flip board view");
    p.presses(Key::Letter('g'));
    p.presses(Key::Letter('b'));
    p.clicks_button("Use these keys");
    p.clicks_button("Done");
    p.wait(0.3);
    assert_eq!(p.app.keys_for(Command::Flip), "G B");
    // What the first of them did before is without a key now, and nothing says otherwise.
    assert_eq!(p.app.keys_for(Command::Polygon), "");
    let before = p.app.camera.flipped();
    p.presses(Key::Letter('g'));
    assert_eq!(p.app.camera.flipped(), before);
    p.presses(Key::Letter('b'));
    assert_ne!(p.app.camera.flipped(), before);
    // The usual one still works beside it.
    p.does(Event::Mods(Mods { shift: true, ..Default::default() }));
    p.presses(Key::Letter('f'));
    p.does(Event::Mods(Mods::default()));
    assert_eq!(p.app.camera.flipped(), before);
    // It is written down, and can be taken back.
    assert!(p.app.prefs.write().contains("key G B = Flip\n"));
    opens(&mut p, "flip board");
    p.clicks_button("forget keys of Flip board view");
    assert_eq!(p.app.keys_for(Command::Flip), "Shift F");
}

#[test]
fn buttons_of_the_mouse_are_keys_too() {
    let mut p = Person::new();
    opens(&mut p, "rotate view");
    p.clicks_button("keys of Rotate view");
    press(&mut p, Button::Back);
    p.presses(Key::Enter);
    p.presses(Key::Escape);
    p.presses(Key::Escape);
    p.wait(0.3);
    assert_eq!(p.app.keys_for(Command::TurnView), "Mouse 4");
    let before = p.app.camera.turns();
    press(&mut p, Button::Back);
    assert_ne!(p.app.camera.turns(), before);
    // The wheel moves the board while it is pulled, and is a key where it is only pressed.
    p.app.set_key("Mouse 3", Press::Run(Command::TurnView));
    let before = p.app.camera.turns();
    p.points(10.0, 5.0);
    press(&mut p, Button::Middle);
    assert_ne!(p.app.camera.turns(), before);
    let before = p.app.camera.turns();
    p.points(10.0, 5.0);
    p.does(Event::Press(Button::Middle));
    p.points(20.0, 15.0);
    p.does(Event::Release(Button::Middle));
    assert_eq!(p.app.camera.turns(), before);
}

#[test]
fn a_script_runs_by_a_key() {
    let dir = std::env::temp_dir().join(format!("ecad-script-key-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("move it.kern");
    std::fs::write(&file, "part(\"R1\").move(1,0)").unwrap();
    let mut p = Person::new();
    p.app.run(Command::Keys);
    p.wait(0.3);
    p.clicks_button("key for a script");
    p.does(Event::File(file));
    p.presses(Key::F(4));
    p.clicks_button("Use these keys");
    p.presses(Key::Escape);
    p.presses(Key::F(4));
    p.waits_until("the script", |p| p.doc().board.footprints[0].transform.translate.x != 10_000_000);
    std::fs::remove_dir_all(dir).unwrap();
}
