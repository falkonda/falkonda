//! Two nets named as a pair.

use ecad_helper::pair::pair;
use ecad_schematic::{Design, Nets, Page, Renumber};
use std::path::Path;

/// Resistors in a row, each on a net of its own above, which has a label or only a wire. All meet below.
fn design(nets: &[&str]) -> Design {
    let text = r#"(kicad_sch (version 20250114) (generator "ecad") (uuid "10000000-0000-0000-0000-000000000000") (paper "A4") (lib_symbols))"#;
    let mut d = Design::new(Path::new("t.kicad_sch"), Page::parse(text.to_owned()).unwrap());
    let doc = ecad_library::Libraries::for_project(".".as_ref()).symbol("Device:R").unwrap().doc;
    d.edit_all("Add", |all| {
        for (i, net) in nets.iter().enumerate() {
            let x = 50.8 + 25.4 * i as f64;
            let at = |y: f64| ecad_geom::pt((x * 1e6) as i32, (y * 1e6) as i32);
            let node = all.page(0).add_symbol(&doc, "Device:R", at(101.6), 1)?;
            all.page(0).add_wire(&[at(87.63), at(97.79)], false)?;
            for (y, name) in [(92.71, *net), (105.41, "MID")] {
                if !name.is_empty() {
                    all.page(0).add(&format!("(label \"{name}\" (at {x} {y} 0) (effects (font (size 1.27 1.27))))"))?;
                }
            }
            all.number_symbols(0, &[node], Renumber::New)?;
        }
        Ok(())
    })
    .unwrap();
    d
}

fn net_at(d: &Design, part: &str) -> String {
    let nets = Nets::new(d);
    nets.all.iter().find(|n| n.nodes.iter().any(|n| n.reference == part && n.pin == "1")).unwrap().name.clone()
}

#[test]
fn labels_get_the_names_of_a_pair_by_what_they_say() {
    for (now, new) in [
        (["CANH", "CANL"], ["/CAN_P", "/CAN_N"]),
        (["USB_DM", "USB_DP"], ["/USB_N", "/USB_P"]),
        (["CLK-", "CLK+"], ["/CLK_N", "/CLK_P"]),
        (["OUTA", "OUTB"], ["/OUT_P", "/OUT_N"]),
        (["LEFT", "RIGHT"], ["/PAIR1_P", "/PAIR1_N"]),
    ] {
        let mut d = design(&now);
        let is_known = now == ["CLK-", "CLK+"];
        let done = pair(&mut d, 0, [&format!("/{}", now[0]), &format!("/{}", now[1])], None, false).unwrap().unwrap();
        if is_known {
            assert_eq!((done.names, done.pages.len()), (["CLK+".to_owned(), "CLK-".to_owned()], 0));
            continue;
        }
        assert_eq!(done.pages, [0]);
        assert_eq!([net_at(&d, "R1"), net_at(&d, "R2")], new, "{now:?}");
        assert_eq!(d.undo().unwrap().1, "Define differential pair");
        assert_eq!(net_at(&d, "R1"), format!("/{}", now[0]));
    }
}

#[test]
fn nets_without_a_name_get_labels_on_their_wires() {
    let mut d = design(&["", ""]);
    let of = [net_at(&d, "R1"), net_at(&d, "R2")];
    pair(&mut d, 0, [&of[0], &of[1]], Some("USB"), true).unwrap().unwrap();
    assert_eq!([net_at(&d, "R1"), net_at(&d, "R2")], ["/USB_P", "/USB_N"]);
    let copy = Design::new(Path::new("t.kicad_sch"), Page::parse(d.page(0).doc.write(Default::default())).unwrap());
    assert_eq!(net_at(&copy, "R1"), "/USB_P");
}

#[test]
fn what_would_join_other_nets_is_left_alone() {
    let mut d = design(&["A1", "B2", "X_P", "PAIR1_N"]);
    let before = d.page(0).doc.write(Default::default());
    let why = pair(&mut d, 0, ["/A1", "/B2"], Some("X"), true).unwrap().unwrap_err();
    assert!(why.contains("already"), "{}", why.english());
    for of in [["/A1", "/A1"], ["/A1", "/NONE"]] {
        assert!(pair(&mut d, 0, of, Some("Y"), true).unwrap().is_err());
    }
    assert_eq!(d.page(0).doc.write(Default::default()), before);
    // A name that is free is found.
    let done = pair(&mut d, 0, ["/A1", "/B2"], None, true).unwrap().unwrap();
    assert_eq!(done.names, ["PAIR2_P", "PAIR2_N"]);
}
