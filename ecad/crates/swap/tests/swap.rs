//! A chip with four gates, a bus driver, resistors in one case and an FPGA between plugs. All plugs are in order, and
//! what is between them is not: each gate has the nets of the one beside it, the lines of the driver and the
//! resistors are mixed, and the pair of the FPGA is at its far end.

use ecad_board::Board;
use ecad_schematic::{Design, Nets, Page};
use ecad_swap::{Plan, ROUTED, Wish, by_hand, plan};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

fn design() -> Design {
    let text = include_str!("mix/mix.kicad_sch").to_owned();
    Design::new(Path::new("mix.kicad_sch"), Page::parse(text).unwrap())
}

fn board(tracks: &str) -> Board {
    let text = include_str!("mix/mix.kicad_pcb").trim_end();
    Board::parse(format!("{} {tracks})", text.strip_suffix(')').unwrap())).unwrap()
}

/// The net at each pin.
fn pins(d: &Design) -> BTreeMap<(String, String), String> {
    let nets = Nets::new(d);
    let at = nets.all.iter().flat_map(|n| n.nodes.iter().map(|x| ((x.reference.clone(), x.pin.clone()), n.name.clone())));
    at.collect()
}

fn net(d: &Design, part: &str, pin: &str) -> String {
    pins(d).get(&(part.to_owned(), pin.to_owned())).cloned().unwrap_or_default()
}

fn swapped(found: &Plan) -> Design {
    let mut d = design();
    found.apply(&mut d).unwrap();
    d
}

#[test]
fn mixed_lines_are_put_in_order() {
    let found = plan(&design(), &board(""), &Wish::default());
    assert!(found.before.crossings > 60 && found.after.crossings < 6, "{:?} {:?}", found.before, found.after);
    assert!(found.after.length < found.before.length);
    let d = swapped(&found);
    for i in 0..8 {
        // Both ends of each line of the driver are opposite the pins of the plugs.
        assert_eq!(net(&d, "U2", &(2 + i).to_string()), format!("/D{i}"));
        assert_eq!(net(&d, "U2", &(18 - i).to_string()), format!("/E{i}"));
    }
    for i in 0..4 {
        assert_eq!(net(&d, "RN1", &(1 + i).to_string()), format!("/X{i}"));
        assert_eq!(net(&d, "RN1", &(8 - i).to_string()), format!("/Y{i}"));
        assert_eq!(net(&d, "U3", &(3 + i).to_string()), format!("/LED{i}"));
    }
    for (gate, q) in [(1, "3"), (2, "6"), (3, "8"), (4, "11")] {
        assert_eq!(net(&d, "U1", q), format!("/Q{gate}"));
    }
    // A pair moves as one, and its ends don't change sides, as the program would have to turn it round.
    assert_eq!([net(&d, "U3", "1"), net(&d, "U3", "2")], ["/LVDS_P", "/LVDS_N"]);
    // Pins that are free now get the crosses of those that are used in their place.
    let page = &d.pages[0].1;
    let at = |pin: &str| {
        let part = d.parts.iter().find(|p| p.reference == "U3").unwrap();
        d.pins(part).find(|p| p.pin.number == pin).unwrap().at
    };
    assert_eq!(page.no_connects.iter().map(|m| m.at).collect::<Vec<_>>(), [at("7"), at("8")]);
    assert_eq!(page.labels.len(), design().pages[0].1.labels.len());
    // A clock needs its own pin.
    assert_eq!(net(&d, "U3", "9"), "/CLK");
}

#[test]
fn the_circuit_stays_what_it_is() {
    let before = pins(&design());
    let found = plan(&design(), &board(""), &Wish::default());
    let mut d = swapped(&found);
    let after = pins(&d);
    // The same pins are used, and the plugs, which are the outside, see no difference.
    assert_eq!(before.keys().collect::<Vec<_>>(), after.keys().collect::<Vec<_>>());
    assert!(before.iter().filter(|p| p.0.0.starts_with('J')).all(|(p, n)| after[p] == *n));
    // What comes into a gate, a line or a resistor still comes out of it at the same net.
    let through = |all: &BTreeMap<(String, String), String>, part: &str, ends: &[(&str, &str)]| -> BTreeSet<[String; 2]> {
        let at = |pin: &str| all[&(part.to_owned(), pin.to_owned())].clone();
        ends.iter().map(|(a, b)| [at(a), at(b)]).map(|mut e| (e.sort(), e).1).collect()
    };
    let driver: Vec<(String, String)> = (0..8).map(|i| ((2 + i).to_string(), (18 - i).to_string())).collect();
    let driver: Vec<(&str, &str)> = driver.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let inputs = [("1", "2"), ("4", "5"), ("9", "10"), ("12", "13")];
    for (part, ends) in [("U2", &driver[..]), ("RN1", &[("1", "8"), ("2", "7"), ("3", "6"), ("4", "5")]), ("U1", &inputs)] {
        assert_eq!(through(&before, part, ends), through(&after, part, ends), "{part}");
    }
    // One step takes all of it back.
    assert_eq!(d.undo().map(|u| u.1).as_deref(), Some("Swap gates and pins"));
    assert_eq!(pins(&d), before);
}

#[test]
fn nothing_is_left_to_gain() {
    let found = plan(&design(), &board(""), &Wish::default());
    let d = swapped(&found);
    // The board as it is after the update.
    let (nets, b) = (pins(&d), board(""));
    let mut text = include_str!("mix/mix.kicad_pcb").to_owned();
    for (part, pin) in nets.keys() {
        let foot = text.find(&format!("\"Reference\" \"{part}\"")).unwrap();
        let pad = foot + text[foot..].find(&format!("(pad \"{pin}\"")).unwrap();
        let from = pad + text[pad..].find("\"F.Paste\")").unwrap() + 10;
        let to = from + text[from..].find("\")").map_or(0, |i| if text[from..].starts_with(" (net") { i + 2 } else { 0 });
        let id = b.nets.iter().position(|n| *n == nets[&(part.clone(), pin.clone())]);
        text.replace_range(from..to, &id.map_or(String::new(), |i| format!(" (net {i} \"{}\")", b.nets[i])));
    }
    let again = plan(&d, &Board::parse(text).unwrap(), &Wish::default());
    assert_eq!(again.before, found.after);
    assert!(again.swaps.is_empty(), "{:?}", again.swaps);
}

#[test]
fn what_the_engineer_keeps_stays() {
    let wish = Wish { keep: ["U1".to_owned(), "U2".to_owned()].into(), ..Wish::default() };
    let found = plan(&design(), &board(""), &wish);
    assert!(!found.swaps.is_empty() && found.swaps.iter().all(|s| s.part != "U1" && s.part != "U2"), "{:?}", found.swaps);
}

#[test]
fn nets_with_tracks_stay_unless_asked() {
    let board = board(r#"(segment (start 47.3 44.285) (end 40 44) (width 0.2) (layer "F.Cu") (net 15))"#);
    assert_eq!(board.nets[15], "/D3");
    let found = plan(&design(), &board, &Wish::default());
    assert!(found.stays.iter().any(|s| s.1 == ROUTED), "{:?}", found.stays);
    assert!(found.swaps.iter().all(|s| !s.nets.contains(&"D3".to_owned())));
    assert!(found.old_tracks(&board).is_empty());
    let found = plan(&design(), &board, &Wish { routed_too: true, ..Wish::default() });
    assert!(found.swaps.iter().any(|s| s.nets.contains(&"D3".to_owned())));
    assert_eq!(found.old_tracks(&board).len(), 1);
}

#[test]
fn two_things_change_places_by_hand() {
    let (d, b, wish) = (design(), board(""), Wish::default());
    let found = by_hand(&d, &b, "U1A", "u1c", &wish).unwrap();
    assert_eq!(found.swaps.len(), 1);
    assert_eq!(found.swaps[0].words(), "U1A and U1C change places");
    let after = swapped(&found);
    assert_eq!([net(&after, "U1", "1"), net(&after, "U1", "9")], ["/A4", "/A2"]);
    // With a pin goes its whole line, and two inputs of a gate change alone.
    let after = swapped(&by_hand(&d, &b, "U2.2", "U2.3", &wish).unwrap());
    assert_eq!([net(&after, "U2", "2"), net(&after, "U2", "18")], ["/D6", "/E6"]);
    let after = swapped(&by_hand(&d, &b, "U1.1", "U1.2", &wish).unwrap());
    assert_eq!([net(&after, "U1", "1"), net(&after, "U1", "2"), net(&after, "U1", "3")], ["/B2", "/A2", "/Q2"]);
    // An input is no output.
    let no = by_hand(&d, &b, "U1.1", "U1.3", &wish).err().unwrap();
    assert!(no.contains("nothing says that U1.1 and U1.3 do the same"), "{no:?}");
}

#[test]
fn an_engineer_knows_what_a_plug_can_do() {
    let (d, b) = (design(), board(""));
    let wish = Wish { told: vec![("J7".to_owned(), ["1", "2"].map(str::to_owned).into())], ..Wish::default() };
    assert!(by_hand(&d, &b, "J7.1", "J7.2", &Wish::default()).is_err());
    let after = swapped(&by_hand(&d, &b, "J7.1", "J7.2", &wish).unwrap());
    assert_eq!([net(&after, "J7", "1"), net(&after, "J7", "2")], ["/X1", "/X0"]);
}

#[test]
fn the_program_of_an_fpga_gets_its_pins() {
    let d = design();
    let found = plan(&d, &board(""), &Wish::default());
    let code = found.code(&Nets::new(&d));
    assert_eq!(code.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["U3.xdc"]);
    let text = &code[0].text;
    assert!(text.contains("# was on 7\nset_property PACKAGE_PIN 1 [get_ports {LVDS_P}]"), "{text}");
    assert!(text.contains("\nset_property PACKAGE_PIN 9 [get_ports {CLK}]"), "{text}");
}
