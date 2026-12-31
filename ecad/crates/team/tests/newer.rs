//! Designs that have an older form of a part than the shared library.

mod common;

use common::*;
use ecad_board::Board;
use ecad_geom::pt;
use ecad_library::{Libraries, Places};
use ecad_schematic::{Design, Page};
use ecad_team::{News, Team, of_board, of_design, take_in_board, take_in_design, teams_of};

const LM: &str = "Acme.kicad_symdir/LM358.kicad_sym";
const SOT: &str = "Acme.pretty/SOT.kicad_mod";
const MM: i32 = 1_000_000;

fn start(room: &Room) -> (Team, Team) {
    let shared = room.folder("shared").to_string_lossy().into_owned();
    let mut anna = room.join("Anna", &shared);
    write(anna.folder(), LM, &symbol("LM358", "LM358", &[("1", "OUT", 5.08), ("2", "IN-", 2.54), ("3", "IN+", 0.0)]));
    write(anna.folder(), SOT, &footprint("SOT", &[("1", -1.0, 1.0), ("2", 1.0, 1.0)]));
    sync(&mut anna);
    let ben = room.join("Ben", &shared);
    (anna, ben)
}

fn libraries(room: &Room, who: &str) -> Libraries {
    Libraries::with(&Places { own: room.0.join(who), settings: Default::default(), built_in: false, ..Places::of_user(&room.0) })
}

fn board(libraries: &Libraries) -> Board {
    let mut board = Board::parse(ecad_board::BLANK).unwrap();
    let doc = libraries.footprint("Acme:SOT").unwrap().doc;
    board
        .edit("Add", |e| {
            for i in 0..3 {
                let node = e.add_footprint(&doc, "Acme:SOT")?;
                e.translate(&[node], pt(i * 10 * MM, 0))?;
                if i == 1 {
                    e.rotate(&[node], pt(i * 10 * MM, 0), ecad_geom::Angle(90.0))?;
                }
                if i == 2 {
                    e.flip(&[node], pt(i * 10 * MM, 0))?;
                }
            }
            Ok(())
        })
        .unwrap();
    board
}

#[test]
fn a_board_takes_in_a_newer_footprint() {
    let room = Room::new("newer-board");
    let (mut anna, mut ben) = start(&room);
    let of_ben = libraries(&room, "Ben");
    let mut board = board(&of_ben);
    assert!(of_board(&teams_of(&of_ben), &of_ben, &board).is_empty(), "turned and flipped ones are the same, too");
    change(&anna, SOT, "(size 1 1) (layers", "(size 1.4 1) (layers");
    sync(&mut anna);
    sync(&mut ben);
    let news = of_board(&teams_of(&of_ben), &of_ben, &board);
    assert_eq!(news.len(), 1);
    let one = &news[0];
    assert_eq!((one.news, one.who.as_str(), one.count, one.is_easy()), (News::Newer, "Anna", 3, true));
    assert!(one.what.iter().any(|w| w.english().contains("1.4")), "{:?}", one.what);
    let before = board.doc.write(ecad_sexpr::Style::Normal);
    assert_eq!(take_in_board(&of_ben, &mut board, &["Acme:SOT".to_owned()]).unwrap(), 3);
    assert!(of_board(&teams_of(&of_ben), &of_ben, &board).is_empty());
    assert_eq!(take_in_board(&of_ben, &mut board, &["Acme:SOT".to_owned()]).unwrap(), 0);
    board.undo().unwrap();
    assert_eq!(board.doc.write(ecad_sexpr::Style::Normal), before, "one step back");

    // A pad less: that needs a second look.
    let text = footprint("SOT", &[("1", -1.0, 1.4)]);
    write(anna.folder(), SOT, &text);
    sync(&mut anna);
    sync(&mut ben);
    let news = of_board(&teams_of(&of_ben), &of_ben, &board);
    assert_eq!((news[0].care.as_slice(), news[0].is_easy()), (["pad 2 is not there any more".into()].as_slice(), false));
    anna.remove(SOT).unwrap();
    sync(&mut anna);
    sync(&mut ben);
    assert_eq!(of_board(&teams_of(&of_ben), &of_ben, &board)[0].news, News::Gone);
}

#[test]
fn what_was_changed_on_the_board_itself_is_no_old_version() {
    let room = Room::new("newer-own");
    let (_, _) = start(&room);
    let of_ben = libraries(&room, "Ben");
    let board = board(&of_ben);
    let text = board.doc.write(ecad_sexpr::Style::Normal).replacen("(size 1 1)\n\t\t\t(layers", "(size 3 1)\n\t\t\t(layers", 1);
    let board = Board::parse(text).unwrap();
    let news = of_board(&teams_of(&of_ben), &of_ben, &board);
    assert_eq!((news.len(), news[0].news, news[0].count), (1, News::Changed, 1));
    assert!(!news[0].is_easy() && news[0].what[0].english().contains("size"), "{:?}", news[0].what);
}

/// Two of the same symbol on a page, one with a value of its own.
fn design(libraries: &Libraries) -> Design {
    let mut page = Page::parse(ecad_schematic::BLANK).unwrap();
    let doc = libraries.symbol("Acme:LM358").unwrap().doc;
    page.edit("Add", |e| {
        e.add_symbol(&doc, "Acme:LM358", pt(50 * MM, 50 * MM), 1)?;
        let own = e.add_symbol(&doc, "Acme:LM358", pt(100 * MM, 50 * MM), 1)?;
        e.set_field(own, "Value", "LM358 selected")
    })
    .unwrap();
    Design::new(std::path::Path::new("/tmp/a.kicad_sch"), page)
}

#[test]
fn a_schematic_takes_in_a_newer_symbol() {
    let room = Room::new("newer-page");
    let (mut anna, mut ben) = start(&room);
    let of_ben = libraries(&room, "Ben");
    let mut design = design(&of_ben);
    let look = |design: &Design| of_design(&teams_of(&of_ben), &of_ben, design);
    assert!(look(&design).is_empty());
    let text = symbol("LM358", "LM358B", &[("1", "OUT", 5.08), ("2", "IN-", 2.54), ("3", "IN+", 0.0), ("4", "GND", -2.54)]);
    write(anna.folder(), LM, &text.replace("\"Datasheet\" \"\"", "\"Datasheet\" \"https://example.com/lm358.pdf\""));
    sync(&mut anna);
    sync(&mut ben);
    let news = look(&design);
    assert_eq!((news.len(), news[0].news, news[0].count, news[0].is_easy()), (1, News::Newer, 2, true));
    let ids = ["Acme:LM358".to_owned()];
    assert_eq!(take_in_design(&of_ben, &mut design, &ids).unwrap(), 2);
    assert!(look(&design).is_empty());
    let page = &design.pages[0].1;
    assert_eq!(page.library.len(), 1, "the old form is gone");
    let field = |i: usize, name| page.symbols[i].field(name).unwrap().to_owned();
    assert_eq!([field(0, "Value"), field(1, "Value")], ["LM358B", "LM358 selected"], "own words stay");
    assert_eq!(field(1, "Datasheet"), "https://example.com/lm358.pdf");
    let pins = |i: usize| page.doc.find_all(page.symbols[i].node, "pin").count();
    assert_eq!([pins(0), pins(1)], [4, 4]);
    let after = page.doc.write(ecad_sexpr::Style::Normal);
    assert_eq!(design.undo().unwrap().1, "Take in newer parts");
    assert_eq!(look(&design).len(), 1);
    design.redo().unwrap();
    assert_eq!(design.pages[0].1.doc.write(ecad_sexpr::Style::Normal), after);

    // A pin at another place has a wire that would hang loose.
    change(&anna, LM, "(at -7.62 2.54 0)", "(at -7.62 -5.08 0)");
    sync(&mut anna);
    sync(&mut ben);
    let news = look(&design);
    assert!(news[0].care[0].english().starts_with("pin 2 is at another place") && !news[0].is_easy());
}

#[test]
fn what_the_board_says_about_a_part_stays() {
    let room = Room::new("newer-stays");
    let (mut anna, mut ben) = start(&room);
    let text = read(anna.folder(), SOT).replacen("(attr smd)", "(attr smd) (fp_text user \"Top\" (at 0 4 0) (layer \"F.SilkS\"))", 1);
    write(anna.folder(), SOT, &text);
    sync(&mut anna);
    sync(&mut ben);
    let of_ben = libraries(&room, "Ben");
    let mut board = board(&of_ben);
    let nodes: Vec<_> = board.footprints.iter().map(|f| f.node).collect();
    board
        .edit("Own", |e| {
            for (i, &n) in nodes.iter().enumerate() {
                e.set_field(n, "Reference", &format!("U{i}"))?;
                e.set_field(n, "LCSC", "C1234")?;
                e.set_field(n, "Datasheet", "https://example.com/own.pdf")?;
            }
            Ok(())
        })
        .unwrap();
    let text = board.doc.write(ecad_sexpr::Style::Normal);
    // A name that was hidden and moved, a clearance of its own, a text, and a part that is left out.
    let text = text.replace("(at 0 -2 0)", "(at 0 -3 0)\n\t\t\t(hide yes)").replace("(attr smd)", "(attr smd dnp)\n\t\t(clearance 0.3)");
    let text = text.replace("(pad \"2\" smd rect", "(fp_text user \"Hot!\" (at 0 5 0) (layer \"F.SilkS\"))\n\t\t(pad \"2\" smd rect");
    let text = text.replace("(size 1 1)\n\t\t\t(layers", "(size 1 1)\n\t\t\t(zone_connect 2)\n\t\t\t(layers");
    let mut board = Board::parse(text).unwrap();
    let count = |b: &Board, what: &str| b.doc.write(ecad_sexpr::Style::Normal).matches(what).count();
    let own = ["(at 0 -3 ", "C1234", "own.pdf", "smd dnp", "(clearance 0.3)", "\"Hot!\"", "(zone_connect 2)", "(hide yes)"];
    let before = own.map(|w| count(&board, w));
    assert!(before.iter().all(|n| *n >= 1), "{before:?}");

    change(&anna, SOT, "(size 1 1) (layers", "(size 1.4 1) (layers");
    change(&anna, SOT, "\"Top\"", "\"Up\"");
    sync(&mut anna);
    sync(&mut ben);
    assert!(of_board(&teams_of(&of_ben), &of_ben, &board)[0].is_easy());
    assert_eq!(take_in_board(&of_ben, &mut board, &["Acme:SOT".to_owned()]).unwrap(), 3);
    assert_eq!(own.map(|w| count(&board, w)), before);
    assert_eq!((count(&board, "\"Up\""), count(&board, "\"Top\""), count(&board, "(size 1.4 1)")), (3, 0, 3));
    let mut names: Vec<_> = board.footprints.iter().map(|f| f.reference().to_owned()).collect();
    names.sort();
    assert_eq!(names, ["U0", "U1", "U2"]);
}
