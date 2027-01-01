//! "Save as": under another name and in another place.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::{Event, Key};
use std::path::{Path, PathBuf};

fn root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ecad-app-as-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A schematic and its board in a folder of their own.
fn project(name: &str) -> (Person, PathBuf) {
    let dir = root(name).join("test");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in crate::schematic::files() {
        std::fs::write(dir.join(name), text).unwrap();
    }
    std::fs::write(dir.join("test.kicad_pcb"), crate::project::board()).unwrap();
    let mut p = Person::at(Document::open(&dir.join("test.kicad_sch")).unwrap());
    p.app.meet(Document::open(&dir.join("test.kicad_pcb")).unwrap());
    (p, dir)
}

fn arrives(p: &mut Person) {
    p.wait(0.01);
    for _ in 0..3000 {
        if !(p.app.is_loading() || p.app.is_loading_other() || p.app.is_copying()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        p.wait(0.01);
    }
    panic!("the copy never came");
}

/// A change that is in no file goes into the copy, the first project stays as it is, and one works on the copy.
#[test]
fn a_changed_board_goes_on_under_another_name() {
    let (mut p, dir) = project("as");
    let to = root("first");
    p.app.home = Some(to.clone());
    p.app.run(Command::Switch);
    p.wait(0.1);
    assert!(p.sees_board());
    let old = p.doc().path.clone();
    let before = std::fs::read(&old).unwrap();
    p.app.run(Command::SelectAll);
    p.presses(Key::Delete);
    p.wait(0.1);
    assert!(p.doc().is_unsaved());
    let parts = p.doc().board.footprints.len();
    // By the keys, with a name typed over the one that is offered.
    p.app.run(Command::SaveAs);
    p.command('a');
    p.types("Second one");
    p.presses(Key::Enter);
    arrives(&mut p);
    let new = p.doc().path.clone();
    assert_eq!(new.parent().and_then(Path::parent), dir.parent(), "beside the first one");
    assert!(new.ends_with("Second one/Second one.kicad_pcb"), "{}", new.display());
    assert!(!p.doc().is_unsaved());
    assert_eq!(p.doc().board.footprints.len(), parts);
    assert!(before == std::fs::read(&old).unwrap(), "the first one is as it was");
    assert!(new.with_extension("kicad_sch").is_file());
    let said = p.app.notice.as_ref().unwrap();
    assert!(!said.error && said.text.contains("You work on this one now"), "{}", said.text);
    // It is a project like any other: change, save, done.
    p.app.run(Command::Save);
    arrives(&mut p);
    for d in [dir.parent().unwrap(), &to] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// What can't be written says why, and the changes are still there.
#[test]
fn a_copy_that_fails_loses_nothing() {
    let (mut p, dir) = project("as-no");
    let to = root("no");
    std::fs::write(to.join("taken"), "a file").unwrap();
    let old = p.doc().path.clone();
    p.does(Event::SaveAs(to.join("taken/new")));
    arrives(&mut p);
    assert_eq!(p.doc().path, old);
    assert!(p.app.is_naming(), "another name can be typed at once");
    assert_eq!(std::fs::read(to.join("taken")).unwrap(), b"a file");
    p.presses(Key::Escape);
    assert!(!p.app.is_naming());
    // Twice quickly, and Escape while it runs.
    p.does(Event::SaveAs(to.join("a")));
    p.does(Event::SaveAs(to.join("b")));
    p.presses(Key::Escape);
    arrives(&mut p);
    assert!(p.doc().path.starts_with(&to), "{}", p.doc().path.display());
    let made = |n: &str| to.join(n).join(format!("{n}.kicad_sch")).is_file();
    assert!(made("a") != made("b"), "only one of them");
    for d in [dir.parent().unwrap(), &to] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// Nothing open, nothing happens.
#[test]
fn without_a_project_there_is_nothing_to_copy() {
    let mut app = ecad_app::app::App::new([800, 600], 1.0, std::sync::Arc::new(|| ()));
    app.save_as(Path::new("/nowhere/x"));
    app.run(Command::SaveAs);
    assert!(!app.is_naming());
}
