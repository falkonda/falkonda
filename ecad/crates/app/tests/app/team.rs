//! Parts that several people share, with one of them at the window.

use crate::add_parts::notice;
use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::{Event, Key};
use ecad_board::Board;
use ecad_library::{Libraries, Places};
use ecad_team::{Same, Team};
use std::path::{Path, PathBuf};

const PAD: &str = "Resistor_SMD:R_0603_1608Metric";
const FILE: &str = "Lab.pretty/R_0603_1608Metric.kicad_mod";

struct Room(PathBuf);

impl Drop for Room {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn built_in() -> Libraries {
    Libraries::with(&Places { built_in: true, ..Places::default() })
}

/// Anna shares parts, and somebody else sits at the window with a board that has one of them twice.
fn start(name: &str) -> (Room, Team, Person) {
    let dir = std::env::temp_dir().join(format!("ecad-{name}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("shared")).unwrap();
    let place = dir.join("shared").to_string_lossy().into_owned();
    let (mut anna, _) = Team::join(&dir.join("anna"), &place, "Lab", "Anna").unwrap();
    let ids = ["Device:R".to_owned(), PAD.to_owned()];
    assert_eq!(anna.put(&built_in(), &ids, None, Same::Ask, None).unwrap().done.len(), 2);
    anna.sync().unwrap();
    let doc = built_in().footprint(PAD).unwrap().doc;
    let mut board = Board::parse(ecad_board::BLANK).unwrap();
    let two = |e: &mut ecad_board::Edit| {
        let a = e.add_footprint(&doc, "Lab:R_0603_1608Metric")?;
        let b = e.add_footprint(&doc, "Lab:R_0603_1608Metric")?;
        e.translate(&[a], ecad_geom::pt(50_000_000, 50_000_000))?;
        e.translate(&[b], ecad_geom::pt(60_000_000, 50_000_000))
    };
    board.edit("Add", two).unwrap();
    let file = dir.join("small.kicad_pcb");
    std::fs::write(&file, board.doc.write(ecad_sexpr::Style::Normal)).unwrap();
    let mut p = Person::at(Document::open(&file).unwrap());
    p.app.own_parts = Some(dir.join("ben"));
    (Room(dir), anna, p)
}

impl Person {
    fn waits_for_the_team(&mut self) {
        self.wait(0.02);
        while self.app.is_busy_with_team() {
            std::thread::sleep(std::time::Duration::from_millis(2));
            self.wait(0.02);
        }
        self.wait(0.05);
    }

    /// Until something was read in the background.
    fn waits_for_button(&mut self, name: &str) {
        let start = std::time::Instant::now();
        while self.app.place_of_button(name).is_none() {
            assert!(start.elapsed().as_secs() < 60, "{name} never came");
            std::thread::sleep(std::time::Duration::from_millis(2));
            self.wait(0.02);
        }
    }

    fn joins(&mut self, room: &Room) {
        self.app.run(Command::Team);
        self.waits_for_the_team();
        self.clicks_button("team address");
        self.does(Event::Paste(room.0.join("shared").to_string_lossy().into_owned()));
        self.presses(Key::Tab);
        self.presses(Key::Tab);
        self.command('a');
        self.types("Ben");
        self.presses(Key::Enter);
        self.waits_for_the_team();
        assert_eq!(self.app.wrong_with_team(), None);
        assert_eq!(notice(self), "You take part in Lab now");
    }

    fn widths(&self) -> Vec<i32> {
        self.doc().board.footprints.iter().map(|f| f.pads[0].stack.on(ecad_board::Layer::F_CU).size.x).collect()
    }
}

fn change(folder: &Path, file: &str, old: &str, new: &str) {
    let path = folder.join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(old), "{old} is not in {}", path.display());
    std::fs::write(path, text.replace(old, new)).unwrap();
}

#[test]
fn one_takes_part_and_approves_a_part() {
    let (room, mut anna, mut p) = start("team-join");
    p.joins(&room);
    let all = p.app.shared_parts().unwrap();
    assert_eq!(all[0], ("Lab:R".to_owned(), "Anna".to_owned(), false));
    assert_eq!(all.len(), 2);
    p.clicks_button("team part Lab:R");
    p.clicks_button("team note");
    p.types("Measured");
    p.presses(Key::Enter);
    p.waits_for_the_team();
    assert!(p.app.shared_parts().unwrap()[0].2, "{:?}", p.app.wrong_with_team());
    anna.sync().unwrap();
    let mark = anna.part("Lab.kicad_symdir/R.kicad_sym").unwrap().approved.unwrap();
    assert_eq!((mark.who.as_str(), mark.note.as_str()), ("Ben", "Measured"));

    // Taken out and brought back.
    p.clicks_button("team remove");
    p.waits_for_the_team();
    assert_eq!(p.app.shared_parts().unwrap().len(), 1);
    p.clicks_button("bring back Lab:R");
    p.waits_for_the_team();
    assert_eq!(p.app.shared_parts().unwrap().len(), 2);

    // The place is away, and all of it is here all the same.
    std::fs::rename(room.0.join("shared"), room.0.join("away")).unwrap();
    p.clicks_button("team sync");
    p.waits_for_the_team();
    assert_eq!(notice(&p), "Lab is away just now. Your copy goes on working");
    assert_eq!(p.app.shared_parts().unwrap().len(), 2);
    p.clicks_button("team part Lab:R_0603_1608Metric");
    p.clicks_button("Approve it");
    p.waits_for_the_team();
    p.presses(Key::Escape);
    p.clicks_button("team leave");
    assert!(p.app.wrong_with_team().unwrap().contains("not at the others yet"));
    std::fs::rename(room.0.join("away"), room.0.join("shared")).unwrap();
    p.clicks_button("team sync");
    p.waits_for_the_team();
    assert_eq!(notice(&p), "1 change went to the others");
    p.clicks_button("team leave");
    p.waits_for_the_team();
    assert_eq!(p.app.shared_parts(), None);
    assert!(room.0.join("shared").join(FILE).exists(), "the others keep it");
}

#[test]
fn what_is_newer_is_told_on_the_board_and_taken_in_by_one_click() {
    let (room, mut anna, mut p) = start("team-newer");
    p.joins(&room);
    p.clicks_button("Done");
    let old = p.widths();
    assert_eq!(p.app.newer_parts(), []);
    change(anna.folder(), FILE, "(size 0.875 0.95)", "(size 0.9 0.95)");
    anna.sync().unwrap();
    // It comes by itself, a minute later at most.
    p.wait(61.0);
    p.waits_for_the_team();
    p.wait(0.1);
    assert_eq!(p.app.newer_parts(), [("Lab:R_0603_1608Metric", true)]);
    p.clicks_button("Take it in");
    assert_eq!(p.widths(), [900_000; 2]);
    assert!(notice(&p).starts_with("2 parts are as in the shared library now"), "{}", notice(&p));
    p.wait(1.5);
    p.waits_for_the_team();
    assert_eq!(p.app.newer_parts(), []);
    p.command('z');
    assert_eq!(p.widths(), old, "one step back");
    p.wait(1.5);
    p.waits_for_the_team();
    // Who took it back is not told again, but the list has it.
    assert!(p.app.place_of_button("Take it in").is_none());
    p.app.run(Command::NewerParts);
    p.waits_for_the_team();
    p.clicks_button("Take in 1 part");
    assert_eq!(p.widths(), [900_000; 2]);
}

#[test]
fn drawing_on_a_shared_part_is_for_all_and_loses_nothing() {
    let (room, mut anna, mut p) = start("team-draw");
    p.joins(&room);
    p.clicks_button("Done");
    p.clicks(50.0, 50.0);
    p.app.run(Command::DrawFootprint);
    p.wait(0.1);
    assert_eq!(p.app.wrong_with_footprint().map(|w| w.len()), Some(0));
    // Anna changes the other thing at the same time.
    change(anna.folder(), FILE, "Resistor, size 0603", "Our resistor, size 0603");
    anna.sync().unwrap();
    let at = p.pads()[0].1;
    // Beside the letters that lie on it.
    p.clicks_on_footprint(at[0] - 0.3, at[1]);
    p.fills("pad height", "1.1");

    p.command('s');
    p.waits_for_the_team();
    assert!(notice(&p).ends_with("for all who share Lab"), "{}", notice(&p));
    let ids: Vec<_> = p.doc().board.footprints.iter().map(|f| f.lib_id.as_str()).collect();
    assert_eq!(ids, ["Lab:R_0603_1608Metric"; 2], "it stays the same part");
    anna.sync().unwrap();
    let text = std::fs::read_to_string(anna.folder().join(FILE)).unwrap();
    assert!(text.contains("1.1)") && text.contains("Our resistor, size 0603"), "{text}");
}

#[test]
fn own_parts_go_to_the_others() {
    let (room, mut anna, mut p) = start("team-give");
    let own = room.0.join("ben/My_Parts.pretty");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::copy(anna.folder().join(FILE), own.join("Mine.kicad_mod")).unwrap();
    change(&own, "Mine.kicad_mod", "R_0603_1608Metric", "Mine");
    p.joins(&room);
    p.clicks_button("team give");
    p.waits_for_button("team gives My_Parts:Mine");
    p.clicks_button("team gives My_Parts:Mine");
    p.clicks_button("Add 1 part");
    p.waits_for_the_team();
    assert_eq!(notice(&p), "1 part is in Lab now", "{:?}", p.app.wrong_with_team());
    anna.sync().unwrap();
    assert!(anna.find("Mine").is_ok());

    // Another one with the same name is not put in its place without a word.
    change(&own, "Mine.kicad_mod", "(size 0.875 0.95)", "(size 0.6 0.95)");
    p.clicks_button("team give");
    p.waits_for_button("team gives My_Parts:Mine");
    p.clicks_button("team gives My_Parts:Mine");
    p.clicks_button("Add 1 part");
    p.waits_for_the_team();
    p.clicks_button("Keep both");
    p.waits_for_the_team();
    assert_eq!(p.app.shared_parts().unwrap().len(), 4);
}

const SYMBOL: &str = "Lab.kicad_symdir/R.kicad_sym";

/// The resistor of the schematics in these tests.
fn resistor() -> String {
    let pin = |x: f64, turn: u32, n: u32| {
        format!(r#"(pin passive line (at {x} 0 {turn}) (length 2.54) (name "~") (number "{n}"))"#)
    };
    format!(
        r#"(kicad_symbol_lib (version 20231120) (generator "test")
  (symbol "R" (pin_numbers hide) (pin_names (offset 0) hide) (in_bom yes) (on_board yes)
    (property "Reference" "R" (at 0 0 0)) (property "Value" "R" (at 0 0 0))
    (symbol "R_0_1" (rectangle (start -2.54 1.27) (end 2.54 -1.27) (stroke (width 0.2)) (fill (type none))))
    (symbol "R_1_1" {} {})))"#,
        pin(-5.08, 0, 1),
        pin(5.08, 180, 2),
    )
}

#[test]
fn a_schematic_takes_in_what_is_newer_and_two_who_disagree_are_asked() {
    let (room, mut anna, _) = start("team-symbol");
    std::fs::write(anna.folder().join(SYMBOL), resistor()).unwrap();
    anna.sync().unwrap();
    let (_, dir) = Person::with_schematic("team-symbol-pages");
    for f in ["test.kicad_sch", "power.kicad_sch"] {
        let text = std::fs::read_to_string(dir.join(f)).unwrap();
        let text = text.replace(r#"(symbol "R" "#, r#"(symbol "Lab:R" "#).replace(r#"(lib_id "R")"#, r#"(lib_id "Lab:R")"#);
        std::fs::write(dir.join(f), text).unwrap();
    }
    let mut p = Person::at(Document::open(&dir.join("test.kicad_sch")).unwrap());
    p.app.own_parts = Some(room.0.join("ben"));
    p.joins(&room);
    p.clicks_button("Done");
    p.wait(1.5);
    p.waits_for_the_team();
    assert_eq!(p.app.newer_parts(), []);

    // Anna names a pin. The sheet below has the part, too.
    change(anna.folder(), SYMBOL, r#"(name "~") (number "1")"#, r#"(name "HOT") (number "1")"#);
    anna.sync().unwrap();
    p.wait(61.0);
    p.waits_for_the_team();
    p.wait(0.1);
    assert_eq!(p.app.newer_parts(), [("Lab:R", true)]);
    p.clicks_button("Take it in");
    assert!(notice(&p).starts_with("3 parts are as in the shared library now"), "{}", notice(&p));

    // Both name the other pin, each in another way.
    p.clicks(50.8, 50.8);
    p.clicks_button("change symbol");
    p.wait(0.2);
    p.drags_pin("2", [0.0, 0.0]);
    p.clicks_button("pin name");
    p.command('a');
    p.types("COLD");
    change(anna.folder(), SYMBOL, r#"(name "~""#, r#"(name "WARM""#);
    anna.sync().unwrap();
    p.command('s');
    p.waits_for_the_team();
    assert_eq!(p.app.wrong_with_symbol(), None);
    assert_eq!(notice(&p), "Two people changed the same thing in Lab:R. Look at it in the list");
    assert_eq!(p.symbol_of("R1"), "Lab:R", "it stays the same part");

    p.app.run(Command::Team);
    p.waits_for_the_team();
    p.clicks_button("team part Lab:R");
    let name = |t: &Team| {
        let text = std::fs::read_to_string(t.folder().join(SYMBOL)).unwrap();
        ["COLD", "WARM"].into_iter().find(|n| text.contains(n)).unwrap()
    };
    anna.sync().unwrap();
    let first = name(&anna);
    assert_eq!(anna.part(SYMBOL).unwrap().clashes.len(), 1);
    p.clicks_button("team other");
    p.waits_for_the_team();
    assert_eq!(p.app.wrong_with_team(), None);
    anna.sync().unwrap();
    assert_ne!(name(&anna), first);
    assert_eq!(anna.part(SYMBOL).unwrap().clashes.len(), 0);
    std::fs::remove_dir_all(dir).unwrap();
}
