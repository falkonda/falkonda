//! What the driver of a motor needs around it, by its data sheet.

use ecad_helper::Helper;
use ecad_schematic::{Design, Nets, Page, Renumber};

fn driver() -> Design {
    let empty = r#"(kicad_sch (version 20250114) (generator "eeschema") (uuid "10000000-0000-0000-0000-000000000000") (paper "A4") (lib_symbols))"#;
    let mut d = Design::new("/nowhere/top.kicad_sch".as_ref(), Page::parse(empty.to_owned()).unwrap());
    let id = "Driver_Motor:DRV8833PW";
    let doc = ecad_library::Libraries::for_project(".".as_ref()).symbol(id).unwrap().doc;
    d.edit_all("Add", |all| {
        let node = all.page(0).add_symbol(&doc, id, ecad_geom::pt(127_000_000, 101_600_000), 1)?;
        all.number_symbols(0, &[node], Renumber::New)
    })
    .unwrap();
    d
}

fn missing(d: &Design) -> Vec<ecad_helper::Advice> {
    let all = Helper::built_in().missing(d, &Nets::new(d), None);
    all.into_iter().filter(|a| a.is_likely()).collect()
}

#[test]
fn a_motor_driver_gets_its_capacitors_once() {
    let mut d = driver();
    let mut all: Vec<_> = missing(&d).iter().map(|a| (a.name.clone(), a.value)).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    let wanted = [("VCP", 1e-8), ("VINT", 2.2e-6), ("VM", 1e-5)].map(|(n, v)| (n.to_owned(), Some(v)));
    assert_eq!(all, wanted);
    let advice = missing(&d);
    ecad_helper::add(&mut d, &advice).unwrap();
    assert!(missing(&d).is_empty(), "{:?}", missing(&d));
}

#[test]
fn the_plug_of_a_driver_has_its_supply_and_ground_alone() {
    let mut d = driver();
    let advice = missing(&d);
    ecad_helper::add(&mut d, &advice).unwrap();
    let nets = Nets::new(&d);
    let named = |n: &str| n.starts_with("VM") || n == "GND" || n.ends_with("SEN");
    let pins: Vec<_> = (d.parts.iter().filter(|p| p.reference == "U1"))
        .flat_map(|p| d.pins(p).filter(|q| named(q.name)).map(|q| (p.sheet, q.at)).collect::<Vec<_>>())
        .collect();
    drop(nets);
    let fed = ecad_helper::feed::feed(&mut d, &pins).unwrap();
    assert_eq!(fed.part.as_deref(), Some("J1"));
    let nets = Nets::new(&d);
    let on = |pin: &str| nets.all.iter().find(|n| n.nodes.iter().any(|n| n.reference == "U1" && n.name == pin)).unwrap();
    assert_eq!(nets.all.iter().flat_map(|n| &n.nodes).filter(|n| n.reference == "J1").count(), 2);
    for pin in ["AISEN", "BISEN"] {
        assert!(on(pin).nodes.iter().any(|n| n.name == "GND"), "{pin} {fed:?} {pins:?} {:?}", nets.all.iter().map(|n| n.nodes.iter().map(|n| format!("{}.{}", n.reference, n.name)).collect::<Vec<_>>()).collect::<Vec<_>>());
    }
}
