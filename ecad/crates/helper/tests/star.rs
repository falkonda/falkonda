//! Grounds that meet at one place.

use ecad_helper::star::{Bridge, joinable, tie};
use ecad_schematic::{Design, Nets, Page};
use std::path::Path;

/// Resistors in a row, each from a net to the one with the next letter.
fn design(nets: &[&str]) -> Design {
    let text = r#"(kicad_sch (version 20250114) (generator "ecad") (uuid "10000000-0000-0000-0000-000000000000") (paper "A4") (lib_symbols))"#;
    let mut d = Design::new(Path::new("t.kicad_sch"), Page::parse(text.to_owned()).unwrap());
    let doc = ecad_library::Libraries::for_project(".".as_ref()).symbol("Device:R").unwrap().doc;
    d.edit_all("Add", |all| {
        for (i, net) in nets.iter().enumerate() {
            let (x, y) = (50.8 + 25.4 * i as f64, 101.6);
            let at = ecad_geom::pt((x * 1e6) as i32, (y * 1e6) as i32);
            let node = all.page(0).add_symbol(&doc, "Device:R", at, 1)?;
            for (y, name) in [(y - 3.81, *net), (y + 3.81, "MID")] {
                all.page(0).add(&format!("(label \"{name}\" (at {x} {y:.2} 0) (effects (font (size 1.27 1.27))))"))?;
            }
            all.number_symbols(0, &[node], ecad_schematic::Renumber::New)?;
        }
        Ok(())
    })
    .unwrap();
    d
}

#[test]
fn nets_meet_in_a_part_of_their_own_and_stay_apart() {
    for bridge in Bridge::ALL {
        let mut d = design(&["GND", "AGND", "PGND"]);
        let nets = Nets::new(&d);
        let all = joinable(&d, &nets, 0);
        assert!(all[..3].iter().all(|j| j.is_ground), "{all:?}");
        let names: Vec<String> = ["/GND", "/AGND", "/PGND"].map(str::to_owned).to_vec();
        let new = tie(&mut d, 0, &names, bridge).unwrap().unwrap();
        assert_eq!(new, ["NT1"]);
        let nets = Nets::new(&d);
        let on = |net: &str| nets.all.iter().find(|n| n.name == net).unwrap().nodes.iter().filter(|n| n.reference == "NT1").count();
        assert!(names.iter().all(|n| on(n) == 1));
        let part = d.parts.iter().find(|p| p.reference == "NT1").unwrap();
        let id = d.symbol(part).field("Footprint").unwrap().to_owned();
        assert!(ecad_library::Libraries::for_project(".".as_ref()).footprint(&id).is_ok(), "{id}");
    }
}

#[test]
fn more_than_four_nets_take_several_with_the_first_in_each() {
    let names = ["GND", "AGND", "PGND", "DGND", "CHASSIS", "SHIELD"];
    let mut d = design(&names);
    let names: Vec<String> = names.iter().map(|n| format!("/{n}")).collect();
    assert_eq!(tie(&mut d, 0, &names, Bridge::Small).unwrap().unwrap().len(), 2);
    let nets = Nets::new(&d);
    let ties = |net: &str| nets.all.iter().find(|n| n.name == net).unwrap().nodes.iter().filter(|n| n.reference.starts_with("NT")).count();
    assert_eq!(names.iter().map(|n| ties(n)).collect::<Vec<_>>(), [2, 1, 1, 1, 1, 1]);
}

#[test]
fn what_cannot_be_joined_is_told() {
    let mut d = design(&["GND", "AGND"]);
    let mut why = |names: &[&str]| tie(&mut d, 0, &names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>(), Bridge::Small).unwrap().unwrap_err();
    assert!(why(&["/GND"]).contains("two nets"));
    assert!(why(&["/GND", "/NONE"]).contains("no net /NONE"));
    assert!(why(&["/GND", "/GND"]).contains("twice"));
}
