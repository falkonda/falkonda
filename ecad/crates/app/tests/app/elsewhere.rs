//! Another program writes the files of a design that is open, as an AI does with the command `ecad`.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::question::Question;
use ecad_board::Board;
use ecad_schematic::Design;
use std::path::{Path, PathBuf};

/// A new project with a schematic and a board, in a folder that no other test uses.
fn project(test: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ecad-elsewhere-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    ecad_finish::create(&folder.join("lamp")).unwrap()
}

fn on_page(file: &Path, script: &str) {
    let mut d = Design::load(file).unwrap();
    let answer = ecad_script::run_on_sheets(&mut d, script, 0, &[]);
    assert!(answer.ok && answer.changed, "{}", answer.text);
    std::fs::write(file, d.pages[0].1.doc.write(Default::default())).unwrap();
}

fn on_board(file: &Path, script: &str) {
    let mut b = Board::open(file).unwrap();
    let answer = ecad_script::run(&mut b, script, &[]);
    assert!(answer.ok && answer.changed, "{}", answer.text);
    std::fs::write(file, b.doc.write(Default::default())).unwrap();
}

fn parts(p: &Person) -> usize {
    p.doc().pages.as_ref().map_or(0, |p| p.design.parts.len())
}

const RESISTOR: &str = "add(\"Device:R\",\"R?\",70,120,value=\"10k\")";
const SECOND: &str = "add(\"Device:C\",\"C?\",90,120,value=\"1uF\")";

#[test]
fn a_schematic_grows_while_one_looks() {
    let file = project("page");
    let mut p = Person::at(Document::open(&file).unwrap());
    on_page(&file, RESISTOR);
    p.waits_until("the resistor comes", |p| parts(p) == 1);
    assert!(!p.doc().is_unsaved());
    on_page(&file, SECOND);
    p.waits_until("the capacitor comes", |p| parts(p) == 2);
    // Both are steps that stand in the list, and each can be taken back.
    let steps = p.app.aide.told(&p.app);
    assert_eq!(steps.iter().filter(|s| s.1).count(), 2);
    p.app.run(Command::Undo);
    assert_eq!(parts(&p), 1);
    assert!(p.doc().is_unsaved());
    p.app.run(Command::Undo);
    assert_eq!(parts(&p), 0);
    p.app.run(Command::Redo);
    p.app.run(Command::Redo);
    assert_eq!(parts(&p), 2);
    assert!(!p.doc().is_unsaved());
    // What was taken back is so in the file, too, once it is saved.
    p.app.run(Command::Undo);
    p.command('s');
    p.waits_until("it is saved", |p| !p.doc().is_unsaved());
    assert_eq!(Design::load(&file).unwrap().parts.len(), 1);
    // Our own writing is nothing new.
    std::thread::sleep(std::time::Duration::from_millis(800));
    p.wait(0.1);
    assert_eq!(p.app.aide.told(&p.app).len(), 2);
    std::fs::remove_dir_all(file.parent().unwrap().parent().unwrap()).unwrap();
}

#[test]
fn a_board_changes_while_one_looks_and_can_go_on() {
    let file = project("board").with_extension("kicad_pcb");
    let mut p = Person::at(Document::open(&file).unwrap());
    on_board(&file, "track((10,10),(30,10),layer=\"F.Cu\",w=0.3)");
    p.waits_until("the track comes", |p| p.doc().board.tracks.len() == 1);
    assert!(!p.doc().is_unsaved());
    p.app.run(Command::Undo);
    assert_eq!(p.doc().board.tracks.len(), 0);
    p.app.run(Command::Redo);
    assert_eq!(p.doc().board.tracks.len(), 1);
    std::fs::remove_dir_all(file.parent().unwrap().parent().unwrap()).unwrap();
}

#[test]
fn what_is_not_saved_is_not_lost() {
    let file = project("unsaved");
    for keeps in [true, false] {
        let mut p = Person::at(Document::open(&file).unwrap());
        let before = parts(&p);
        p.app.run(Command::SelectAll);
        p.app.aide.folder = None;
        on_page(&file, RESISTOR);
        p.waits_until("it comes", |p| parts(p) == before + 1);
        p.app.run(Command::Undo);
        // Now there is a change of the person's own.
        on_page(&file, SECOND);
        p.waits_until("a question comes", |p| p.app.question == Some(Question::WrittenElsewhere));
        assert_eq!(parts(&p), before);
        p.clicks_button(if keeps { "Keep mine" } else { "Show the new one" });
        std::thread::sleep(std::time::Duration::from_millis(800));
        p.wait(0.2);
        assert_eq!(p.app.question, None);
        assert_eq!(parts(&p), if keeps { before } else { before + 2 });
        if !keeps {
            p.app.run(Command::Undo);
            assert_eq!(parts(&p), before);
        }
    }
    std::fs::remove_dir_all(file.parent().unwrap().parent().unwrap()).unwrap();
}

#[test]
fn a_broken_file_changes_nothing() {
    let file = project("broken");
    let mut p = Person::at(Document::open(&file).unwrap());
    let whole = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, &whole[..whole.len() / 2]).unwrap();
    p.waits_until("one is told", |p| p.app.notice.as_ref().is_some_and(|n| n.error));
    std::fs::write(&file, &whole).unwrap();
    on_page(&file, RESISTOR);
    p.waits_until("it is whole again", |p| parts(p) == 1);
    std::fs::remove_dir_all(file.parent().unwrap().parent().unwrap()).unwrap();
}

#[test]
fn who_sees_all_goes_on_to_see_all_while_it_grows() {
    let file = project("view");
    let mut p = Person::at(Document::open(&file).unwrap());
    let sees = |p: &Person, x: f64, y: f64| {
        let [x, y] = p.app.camera.to_screen([x * 1e6, y * 1e6]);
        x > 0.0 && y > 0.0 && x < p.app.camera.size()[0] && y < p.app.camera.size()[1]
    };
    // In steps of the grid: 20, 20 is 25.4 mm.
    on_page(&file, "add(\"Device:R\",\"R?\",20,20,value=\"10k\")");
    p.waits_until("the resistor comes", |p| parts(p) == 1);
    p.wait(1.5);
    assert!(sees(&p, 25.4, 25.4));
    // Who looks at one place stays there.
    let [w, h] = p.app.camera.size();
    p.app.camera.zoom_now(20.0, [w / 2.0, h / 2.0]);
    p.wait(1.0);
    let before = p.app.camera.view();
    on_page(&file, "add(\"Device:C\",\"C?\",180,120,value=\"1uF\")");
    p.waits_until("the capacitor comes", |p| parts(p) == 2);
    p.wait(1.5);
    assert_eq!(format!("{before:?}"), format!("{:?}", p.app.camera.view()));
    std::fs::remove_dir_all(file.parent().unwrap().parent().unwrap()).unwrap();
}

#[test]
fn a_design_whose_file_was_destroyed_can_be_saved() {
    for kind in ["kicad_sch", "kicad_pcb"] {
        let file = project(&format!("destroyed-{kind}")).with_extension(kind);
        let mut p = Person::at(Document::open(&file).unwrap());
        let whole = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, &whole[..whole.len() / 2]).unwrap();
        p.waits_until("one is told", |p| p.app.notice.as_ref().is_some_and(|n| n.error));
        // Only the window has it now.
        assert!(p.doc().is_unsaved());
        p.command('s');
        p.waits_until("one is asked", |p| p.app.question.is_some());
        p.clicks_button("Save anyway");
        p.waits_until("it is saved", |p| !p.doc().is_unsaved());
        let words = |text: &str| text.split_whitespace().collect::<String>();
        assert_eq!(words(&std::fs::read_to_string(&file).unwrap()), words(&whole));
        std::fs::remove_dir_all(file.parent().unwrap().parent().unwrap()).unwrap();
    }
}

/// Placing takes a while, and what comes from elsewhere would be lost under it. It waits, and one knows why.
#[test]
fn what_waits_for_work_says_so() {
    let part = |i: usize| {
        let (x, y) = (10 + i % 20 * 5, 10 + i / 20 * 5);
        let nets = [i, (i * 7 + 3) % 24].map(|n| format!("N{n}"));
        format!(
            "(footprint \"R:R\" (layer \"F.Cu\") (at {x} {y}) (property \"Reference\" \"R{i}\" (at 0 0) (layer \"F.SilkS\"))
            (pad \"1\" smd rect (at -1 0) (size 1 1) (layers \"F.Cu\") (net \"{}\")) (pad \"2\" smd rect (at 1 0) (size 1 1) (layers \"F.Cu\") (net \"{}\")))",
            nets[0], nets[1]
        )
    };
    let all: String = (0..24).map(part).collect();
    let text = format!(
        "(kicad_pcb (version 20260206) (generator \"x\") (general (thickness 1.6))
        (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (17 \"Dwgs.User\" user) (25 \"Edge.Cuts\" user)) {all})"
    );
    let file = project("work").with_extension("kicad_pcb");
    std::fs::write(&file, text).unwrap();
    let mut p = Person::at(Document::open(&file).unwrap());
    p.app.run(Command::Arrange);
    p.waits_until("it is being placed", |p| p.app.works_on().is_some());
    on_board(&file, "track((10,210),(30,210),layer=\"F.Cu\",w=0.3)");
    p.waits_until("it says that it waits", |p| {
        let says = p.app.notice.as_ref().map_or(String::new(), |n| n.text.to_string());
        says == "Another program changed lamp.kicad_pcb. You see it as soon as placing is done"
    });
    assert!(p.doc().board.tracks.is_empty() && p.app.is_read_later());
    // The layouts are still tried one after the other, until one is enough.
    let was = p.doc().board.footprints[0].transform.translate;
    p.waits_until("the parts are placed", |p| p.doc().board.footprints[0].transform.translate != was);
    p.presses(ecad_app::input::Key::Escape);
    p.waits_until("it asks, as the parts lie elsewhere now", |p| p.app.question == Some(Question::WrittenElsewhere));
    p.clicks_button("Show the new one");
    p.waits_until("the track comes", |p| p.doc().board.tracks.len() == 1);
    std::fs::remove_dir_all(file.parent().unwrap().parent().unwrap()).unwrap();
}
