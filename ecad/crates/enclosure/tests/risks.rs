//! Parts in the way of the case, fingers at the mains, antennas in metal, and openings that are all off the same way.

mod common;

use common::*;
use ecad_board::Board;
use ecad_enclosure::{About, Case, Finding, How, Level, Look, Setup};

fn look_at(board: Board, case: &[(&'static str, ecad_solid::Solid)], made_of: &[(&str, &str)]) -> Look {
    let device = Device::new(board);
    let mut setup = Setup::default();
    made_of.iter().for_each(|m| setup.say_made_of(m.0, m.1));
    Look::new(case_of(&turned(case.to_vec(), [30.0, 10.0, -4.0])), &device.fitted(), &setup).unwrap()
}

fn about(look: &Look, about: About) -> Vec<&Finding> {
    look.findings.iter().filter(|f| f.about == about).collect()
}

/// A board with one more part.
fn with(more: &str) -> Board {
    let mut all = parts();
    all.push(more.to_owned());
    board_with(&all)
}

const TWO: &str = "(pad \"1\" smd rect (at -1 0) (size 1 1) (layers \"F.Cu\")) (pad \"2\" smd rect (at 1 0) (size 1 1) (layers \"F.Cu\"))";

#[test]
fn a_device_that_is_right_has_nothing_in_the_way() {
    let look = look_at(board(), &bodies(&openings(), 0.5), &[("", "plastic")]);
    let bad: Vec<&str> = look.findings.iter().filter(|f| f.level > Level::Note).map(|f| f.title.english()).collect();
    assert_eq!(bad, [""; 0]);
    assert!(about(&look, About::Finger).is_empty() && about(&look, About::Radio).is_empty() && about(&look, About::Clash).is_empty());
    assert!(look.shift.is_none());
}

/// The lid is 10.2 mm over the board.
#[test]
fn parts_that_are_too_tall() {
    for (high, deep) in [(10.0, None), (10.7, Some(0.5)), (11.2, Some(1.0))] {
        let part = footprint("Capacitor_SMD:CP_Elec_6.3", "C1", [30.0, 15.0], 0.0, [-3.0, -3.0, 3.0, 3.0], high, TWO);
        let look = look_at(with(&part), &bodies(&openings(), 0.5), &[]);
        let titles: Vec<&str> = about(&look, About::Clash).iter().map(|f| f.title.english()).collect();
        match deep {
            None => assert!(titles.is_empty(), "{titles:?}"),
            Some(d) => {
                let says: f64 = titles[0].strip_prefix("C1 is ").and_then(|t| t.strip_suffix(" mm deep in the case (lid)")).unwrap().parse().unwrap();
                assert!(titles.len() == 1 && (says - d).abs() < 0.03, "{titles:?}");
            }
        }
    }
    // A wall that is half a millimetre too far in.
    let mut case = bodies(&openings(), 0.5);
    case.push(("rib", block([30.0, BOARD[1] - 0.5, FLOOR], [34.0, BOARD[1] + 1.0, INNER])));
    let look = look_at(board(), &case, &[]);
    let titles: Vec<&str> = about(&look, About::Clash).iter().map(|f| f.title.english()).collect();
    assert!(titles.len() == 1 && ["The board is 0.49 mm deep in the case (rib)", "The board is 0.5 mm deep in the case (rib)"].contains(&titles[0]), "{titles:?}");
}

#[test]
fn a_finger_at_the_mains() {
    let live = |n: u32, net: &str| format!("(pad \"{n}\" thru_hole circle (at {} 0) (size 2 2) (drill 1) (layers \"*.Cu\") (net {n} \"{net}\"))", f64::from(n) * 5.0 - 7.5);
    let pads = format!("{} {}", live(1, "AC_L"), live(2, "AC_N"));
    let inlet = footprint("Own:Inlet", "J9", [30.0, 14.0], 0.0, [-5.0, -8.5, 5.0, -6.5], 3.0, &pads);
    let board = || with(&inlet);
    let hole = |wide: f64| Opening { of: "J9", wall: 4, at: [30.0, 14.0], size: [wide; 2], round: wide / 2.0 };
    for (wide, level) in [(0.0, Level::Note), (9.0, Level::Note), (14.0, Level::Wrong), (20.0, Level::Wrong)] {
        let mut all = openings().to_vec();
        if wide > 0.0 {
            all.push(hole(wide));
        }
        // The other openings are closed, as fingers go through that of USB-A too.
        all.retain(|o| o.of == "J9" || o.wall == 4);
        let look = look_at(board(), &bodies(&all, 0.01), &[]);
        let own = about(&look, About::Finger);
        println!("{wide} mm: {} / {}", own[0].title.english(), own[0].help.english());
        assert_eq!((own.len(), own[0].level), (1, level), "{wide}");
    }
    // Without a lid.
    let open: Vec<_> = bodies(&openings(), 0.5).into_iter().filter(|b| b.0 != "lid").collect();
    let look = look_at(board(), &open, &[]);
    assert!(about(&look, About::Finger)[0].title.starts_with("The mains lies open"), "{:?}", about(&look, About::Finger));
}

#[test]
fn antennas_in_metal() {
    let module = |name: &str| with(&footprint(&format!("RF_Module:{name}"), "U1", [30.0, 14.0], 0.0, [-6.0, -5.0, 6.0, 5.0], 3.0, TWO));
    let says = |name: &str, made_of: &[(&str, &str)]| {
        let look = look_at(module(name), &bodies(&openings(), 0.5), made_of);
        about(&look, About::Radio).iter().map(|f| (f.level, f.title.clone())).collect::<Vec<_>>()
    };
    assert_eq!(says("ESP32-WROOM-32E", &[("", "plastic")]), []);
    let shut = says("ESP32-WROOM-32E", &[("", "aluminium")]);
    assert!(shut.len() == 1 && shut[0].0 == Level::Wrong, "{shut:?}");
    let lid = says("ESP32-WROOM-32E", &[("", "aluminium"), ("lid", "plastic")]);
    assert!(lid.iter().all(|f| f.0 == Level::Doubt), "{lid:?}");
    // One with a socket for a cable.
    assert_eq!(says("ESP32-WROOM-32UE", &[("", "aluminium")]), []);
}

#[test]
fn a_board_that_lies_elsewhere() {
    let moved: Vec<Opening> = openings().iter().map(|o| if matches!(o.wall, 2..=4) { Opening { at: [o.at[0] + 0.5, o.at[1]], ..*o } } else { *o }).collect();
    let look = look_at(board(), &bodies(&moved, 0.5), &[]);
    // The case is turned a quarter: x of the board is y of the case.
    let by = look.shift.unwrap();
    assert!(by[0].abs() < 0.03 && (by[1] - 0.5).abs() < 0.03 && by[2].abs() < 0.03, "{by:?}");
    // One that is off by itself is no reason to move the board.
    let mut one = openings();
    one[2].at[0] += 0.5;
    assert!(look_at(board(), &bodies(&one, 0.5), &[]).shift.is_none());
}

/// A case without posts, one that is only a floor, and one that is no case.
#[test]
fn cases_that_tell_little() {
    let bare: Vec<_> = bodies(&[], 0.5).into_iter().filter(|b| b.0 != "post").collect();
    let look = look_at(board(), &bare, &[]);
    assert_eq!(look.found.how, How::Middle);
    assert!(about(&look, About::Place).iter().any(|f| f.title.contains("guess")));
    look_at(board(), &bare[..1], &[]);
    look_at(board(), &[("cube", block([0.0; 3], [5.0; 3]))], &[]);
    assert!(Case::read("case.step", b"nothing").is_err());
}

#[test]
fn a_board_that_bends_is_said_to_be_taken_as_flat() {
    let keepout = "(keepout (tracks allowed) (vias not_allowed) (pads allowed) (copperpour allowed) (footprints allowed)) (fill)";
    let zone = |name: &str, from: f64, to: f64| {
        format!("(zone (net 0) (net_name \"\") (layers \"F.Cu\") (name \"{name}\") (hatch edge 0.5) {keepout} (polygon (pts (xy {from} -1) (xy {to} -1) (xy {to} 41) (xy {from} 41))))")
    };
    let look = look_at(with(&format!("{} {}", zone("Flex 1", 25.0, 40.0), zone("Bend 1: 90", 30.0, 34.0))), &bodies(&openings(), 0.5), &[]);
    assert!(about(&look, About::Place).iter().any(|f| f.title.contains("taken as flat")));
}

/// Rests in the corners instead of posts for screws, as the CAD app makes them for a board without holes.
#[test]
fn a_board_that_only_lies_in_its_case() {
    let mut all: Vec<_> = bodies(&openings(), 0.5).into_iter().filter(|b| b.0 != "post").collect();
    for [x, y] in [[1.0, 1.0], [57.0, 1.0], [1.0, 37.0], [57.0, 37.0]] {
        all.push(("rest", block([x, y, FLOOR - 0.01], [x + 2.0, y + 2.0, FLOOR + POST])));
    }
    let look = look_at(board(), &all, &[("", "plastic")]);
    assert!(look.found.how == How::Fits && look.found.is_sure, "{:#?}", look.others);
    let bad: Vec<&str> = look.findings.iter().filter(|f| f.level > Level::Note).map(|f| f.title.english()).collect();
    assert_eq!(bad, [""; 0]);
}

/// An opening that has the right size and stands too high: it wants to be moved and not to be larger.
#[test]
fn an_opening_that_is_large_enough_is_to_be_moved() {
    let mut all = openings();
    let usb = all.iter_mut().find(|o| o.of == "J4").unwrap();
    usb.at[1] += 0.9;
    let look = look_at(board(), &bodies(&all, 0.5), &[("", "plastic")]);
    let f = look.findings.iter().find(|f| f.level > Level::Note).unwrap();
    assert!(f.help.english().to_lowercase().contains("move") && f.help.contains("0.9 mm down") && !f.help.contains("at least"), "{f:?}");
}
