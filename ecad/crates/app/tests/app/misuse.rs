//! What people do wrong at a plug, in the window, and the circuit that saves the board.

#[path = "../../../cli/tests/made/supply.rs"]
mod supply;

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_bench::{Ending, Wrong};

fn waits(p: &mut Person) {
    for _ in 0..20_000 {
        p.wait(0.01);
        if !p.app.misuse.is_busy() && p.app.misuse.found().is_some() {
            return p.wait(0.5);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("the list is never worked out");
}

#[test]
fn a_click_draws_what_saves_the_board() {
    let dir = std::env::temp_dir().join(format!("ecad-app-misuse-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.kicad_pro"), "{}").unwrap();
    std::fs::write(dir.join("a.kicad_pcb"), supply::board(None)).unwrap();
    std::fs::write(dir.join("a.kicad_sch"), supply::schematic()).unwrap();
    let mut p = Person::at(Document::open(&dir.join("a.kicad_pcb")).unwrap());
    p.app.run(Command::Misuse);
    waits(&mut p);
    let found = p.app.misuse.found().unwrap().clone();
    let turned = found.all.iter().find(|m| m.wrong == Wrong::Turned).expect("a plug with two wires can be turned round");
    assert!(matches!(turned.fate, Ending::Burns | Ending::Dies), "{turned:?}");
    let best = found.offers.iter().position(|o| o.is_best && o.saves.iter().any(|m| found.all[*m].wrong == Wrong::Turned)).expect("something saves it");
    // The plug with the worst end is open by itself, so its button is there at once.
    let button = format!("draw protection {best}");
    let at = p.app.ui.place(ecad_app::ui::id(button.as_str())).expect("its button");
    p.app.ui.scroll_by("used the wrong way", at.y - 300.0);
    p.wait(1.0);
    p.clicks_button(&button);
    for _ in 0..5_000 {
        p.wait(0.01);
        if p.app.notice.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(p.app.notice.as_ref().is_some_and(|n| n.text.starts_with("Drew ")), "{:?}", p.app.notice.as_ref().map(|n| &n.text));
    let parts = |p: &Person| p.doc().pages.as_ref().unwrap().design.parts.len();
    assert!(p.doc().is_schematic());
    assert_eq!(parts(&p), 2 + found.offers[best].fix.bought.len());
    // One step back, and it is gone.
    p.app.run(Command::Undo);
    p.wait(0.5);
    assert_eq!(parts(&p), 2);
    drop(p);
    std::fs::remove_dir_all(&dir).unwrap();
}
