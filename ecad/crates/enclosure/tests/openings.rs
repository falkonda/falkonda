//! Openings that were moved on purpose, and those that were not.

mod common;

use common::*;
use ecad_enclosure::{How, Level};

const SHIFT: P3 = [120.0, -35.0, 12.0];

#[test]
fn finds_the_place_of_the_board() {
    let device = Device::new(board());
    let fitted = device.fitted();
    for (name, shift) in [("there", [0.0; 3]), ("away", SHIFT)] {
        let case = case_of(&turned(bodies(&openings(), 0.5), shift));
        let (_, found, all) = look(&fitted, &case);
        assert_eq!((found.how, found.is_sure), (How::Holes(4, 4), true), "{name}");
        // The middle of the board, turned as the case is.
        let want = [-20.0 + shift[0], 30.0 + shift[1], FLOOR + POST + 0.8 + shift[2]];
        assert!((0..3).all(|k| (found.seat.origin[k] - want[k]).abs() < 0.02), "{:?} {want:?}", found.seat);
        let says: Vec<&str> = all.iter().filter(|m| m.level != Level::Good).map(|m| m.title.english()).collect();
        assert_eq!(says, [""; 0]);
    }
}

/// Each opening by itself, moved by half a millimetre each way, in cases with little and with much room.
#[test]
fn finds_all_openings_that_were_moved() {
    let device = Device::new(board());
    let fitted = device.fitted();
    let (mut tried, mut missed, mut wrong_part, mut false_alarms) = (0, Vec::new(), Vec::new(), Vec::new());
    for room in [0.3, 0.5, 0.75, 1.0] {
        let case = case_of(&turned(bodies(&openings(), room), SHIFT));
        let (_, _, all) = look(&fitted, &case);
        false_alarms.extend(all.iter().filter(|m| m.level > Level::Note).map(|m| format!("{room}: {}", m.title.english())));
        for (i, own) in openings().iter().enumerate() {
            for d in [[0.5, 0.0], [-0.5, 0.0], [0.0, 0.5], [0.0, -0.5]] {
                let mut moved = openings();
                moved[i].at = [own.at[0] + d[0], own.at[1] + d[1]];
                let case = case_of(&turned(bodies(&moved, room), SHIFT));
                let (_, _, all) = look(&fitted, &case);
                tried += 1;
                let said = |name: &str| all.iter().find(|m| m.name == name).unwrap();
                if said(own.of).level <= Level::Note {
                    missed.push(format!("{room} {} {d:?}: {}", own.of, said(own.of).title.english()));
                }
                wrong_part.extend(all.iter().filter(|m| m.name != own.of && m.level > Level::Note).map(|m| format!("{room} {} {d:?}: {}", own.of, m.title.english())));
                // How far, and which way: walls and the lid are seen from outside.
                if let Some(off) = said(own.of).off {
                    let far = off[0].abs().max(off[1].abs());
                    if said(own.of).level > Level::Note && (far - 0.5).abs() > 0.05 {
                        missed.push(format!("{room} {} {d:?}: by {far:.2}", own.of));
                    }
                }
            }
        }
    }
    println!("{tried} openings moved, {} missed, {} false alarms", missed.len(), wrong_part.len() + false_alarms.len());
    assert_eq!((missed, wrong_part, false_alarms), (vec![], vec![], vec![]));
    assert_eq!(tried, 112);
}
