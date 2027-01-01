//! A USB plug, a supply and a chip, as a beginner puts them on a page one after the other.

use ecad_blocks::ready::{Supply, UsbC, Wish, add, offers, usb_c};
use ecad_geom::pt;
use ecad_helper::feed::{Fed, feed};
use ecad_schematic::{Design, Nets, Page, Renumber};
use std::path::Path;

fn empty() -> Design {
    let page = Page::parse(include_str!("empty.kicad_sch")).unwrap();
    Design::new(Path::new("/nowhere/top.kicad_sch"), page)
}

fn block(d: &mut Design, kind: &str, x: i32) {
    let supply = |input: f64| {
        let ask = Supply { input: (input, input), output: 3.3, current: 0.5, ambient: 40.0 };
        offers(ask, Wish::Balanced).unwrap().remove(0).ready
    };
    let ready = match kind {
        "usb" => usb_c(UsbC { data: false }),
        "12" => supply(12.0),
        _ => supply(5.0),
    };
    add(d, 0, &ready, Some(pt(x * 1_270_000, 90 * 1_270_000))).unwrap();
}

fn chip(d: &mut Design, id: &str, x: i32) {
    let doc = ecad_library::Libraries::for_project(".".as_ref()).symbol(id).unwrap().doc;
    d.edit_all("Add", |all| {
        let node = all.page(0).add_symbol(&doc, id, pt(x * 1_270_000, 90 * 1_270_000), 1)?;
        all.number_symbols(0, &[node], Renumber::New)?;
        ecad_scene::place_fields(all, 0, &[node], false)
    })
    .unwrap();
}

/// What the button "Connect the power" does.
fn connect(d: &mut Design) -> Fed {
    let nets = Nets::new(d);
    let pins = ecad_guide::unfed_pins(d, &nets);
    feed(d, &pins).unwrap()
}

/// The pins on the net of one, as `U1.VDD`.
fn on(d: &Design, pin: &str) -> Vec<String> {
    let all = Nets::new(d).all.into_iter().map(|n| n.nodes.iter().map(|n| format!("{}.{}", n.reference, n.name)).collect());
    let mut all = all.filter(|n: &Vec<String>| n.iter().any(|p| p == pin));
    all.next().unwrap_or_default()
}

fn has(d: &Design, a: &str, b: &str) -> bool {
    on(d, a).iter().any(|p| p == b)
}

#[test]
fn plug_supply_and_chip_find_each_other_in_any_order() {
    let all = [["usb", "5", "chip"], ["5", "usb", "chip"], ["chip", "5", "usb"], ["chip", "usb", "5"], ["usb", "chip", "5"], ["5", "chip", "usb"]];
    for order in all {
        let mut d = empty();
        for (i, what) in order.into_iter().enumerate() {
            let x = 70 + 65 * i as i32;
            if what == "chip" { chip(&mut d, "RF_Module:ESP32-WROOM-32E", x) } else { block(&mut d, what, x) }
        }
        let fed = connect(&mut d);
        let chip = d.parts.iter().find(|p| d.symbol(p).lib_id.contains("ESP32")).unwrap().reference.clone();
        let regulator = d.parts.iter().find(|p| d.symbol(p).lib_id.contains("Converters")).unwrap().reference.clone();
        let power = on(&d, &format!("{chip}.VDD"));
        // One that switches gives through its coil.
        assert!(power.iter().any(|p| p.starts_with(&format!("{regulator}.")) || p == "L1.2"), "{order:?} {power:?} {fed:?}");
        assert!(has(&d, &format!("{chip}.GND"), "J1.GND"), "{order:?} {:?} {fed:?}", on(&d, &format!("{chip}.GND")));
        let input = on(&d, &format!("{regulator}.VIN")).into_iter().chain(on(&d, &format!("{regulator}.IN"))).collect::<Vec<_>>();
        assert!(input.iter().any(|p| p.starts_with("R")), "{order:?} {input:?} {fed:?}");
        assert_eq!(fed.part, None, "{order:?}: no second plug is needed");
        assert!(ecad_guide::unfed_pins(&d, &Nets::new(&d)).is_empty(), "{order:?}");
    }
}

#[test]
fn what_needs_more_than_a_plug_gives_is_not_joined() {
    let mut d = empty();
    block(&mut d, "usb", 70);
    block(&mut d, "12", 150);
    let fed = connect(&mut d);
    // The plug for it stands on the page, not inside of the block.
    let plug = d.parts.iter().find(|p| Some(&p.reference) == fed.part.as_ref()).unwrap_or_else(|| panic!("{fed:?}"));
    assert_eq!(plug.sheet, 0);
    assert!(!on(&d, &format!("{}.Pin_1", plug.reference)).iter().any(|p| p.starts_with("J1.")));
    // The other way round too.
    let mut d = empty();
    block(&mut d, "12", 70);
    block(&mut d, "usb", 150);
    assert!(!on(&d, "U1.IN").iter().any(|p| p.starts_with("R1.")), "{:?}", on(&d, "U1.IN"));
}

#[test]
fn a_second_supply_of_one_voltage_stays_alone() {
    let mut d = empty();
    block(&mut d, "5", 70);
    block(&mut d, "5", 150);
    let nets = Nets::new(&d);
    let gives = |n: &&ecad_schematic::Net| n.nodes.iter().filter(|n| n.kind == ecad_schematic::PinKind::PowerOut).count() > 1;
    assert!(!nets.all.iter().any(|n| gives(&n)));
}

#[test]
fn a_chip_alone_gets_a_plug_with_its_ground() {
    let mut d = empty();
    chip(&mut d, "RF_Module:ESP32-WROOM-32E", 150);
    let fed = connect(&mut d);
    assert!(fed.part.is_some() && fed.is_grounded, "{fed:?}");
    assert!(on(&d, "U1.GND").iter().any(|p| p.starts_with("J1.")), "{:?}", on(&d, "U1.GND"));
}

#[test]
fn one_step_back_takes_a_block_and_its_wires_away() {
    let mut d = empty();
    block(&mut d, "usb", 70);
    let before = Nets::new(&d).all.len();
    block(&mut d, "5", 150);
    d.undo();
    assert_eq!(Nets::new(&d).all.len(), before);
}
#[test]
fn a_supply_reaches_a_chip_whose_parts_are_drawn_already() {
    let mut d = empty();
    chip(&mut d, "RF_Module:ESP32-WROOM-32E", 70);
    let helper = ecad_helper::Helper::built_in();
    let missing = helper.missing(&d, &Nets::new(&d), None);
    ecad_helper::add(&mut d, &missing).unwrap();
    // Its supply has a symbol of its own now, `VDD`, on this page, and the regulator is on another.
    block(&mut d, "usb", 170);
    block(&mut d, "5", 230);
    assert!(on(&d, "U1.VDD").iter().any(|p| p.starts_with("L1.")), "{:?}", on(&d, "U1.VDD"));
    assert!(ecad_guide::unfed_pins(&d, &Nets::new(&d)).is_empty());
}

#[test]
fn the_plug_for_the_program_is_not_what_others_run_from() {
    let words = ecad_helper::rail::words;
    let mut d = empty();
    block(&mut d, "5", 40);
    chip(&mut d, "RF_Module:ESP32-WROOM-32E", 100);
    let fed = |d: &mut Design| ecad_helper::feed::feed(d, &ecad_guide::unfed_pins(d, &Nets::new(d))).unwrap();
    fed(&mut d);
    let chip_at = d.parts.iter().position(|p| d.symbol(p).lib_id.contains("ESP32")).unwrap();
    ecad_helper::plugs::program_plug(&mut d, chip_at).unwrap();
    chip(&mut d, "Sensor_Temperature:DS18B20", 200);
    let said = words(&fed(&mut d).runs);
    assert!(!said.contains("from J"), "{}", said.english());
}
