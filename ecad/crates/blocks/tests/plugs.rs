//! Plugs for the motors of a driver and for the program of a processor, drawn with one click.

use ecad_geom::pt;
use ecad_guide::{Path as Guide, Plug};
use ecad_helper::plugs::{bring_out, program_plug};
use ecad_schematic::{Design, Nets, Page, Renumber};
use std::path::Path;

fn with(id: &str) -> Design {
    let page = Page::parse(include_str!("empty.kicad_sch")).unwrap();
    let mut d = Design::new(Path::new("/nowhere/top.kicad_sch"), page);
    let doc = ecad_library::Libraries::for_project(".".as_ref()).symbol(id).unwrap().doc;
    d.edit_all("Add", |all| {
        let node = all.page(0).add_symbol(&doc, id, pt(127_000_000, 101_600_000), 1)?;
        all.number_symbols(0, &[node], Renumber::New)?;
        ecad_scene::place_fields(all, 0, &[node], false)
    })
    .unwrap();
    d
}

/// The pins that are on one net with others, as `J1.1 U1.AOUT1`.
fn nets(d: &Design) -> Vec<String> {
    let all = Nets::new(d).all.into_iter().filter(|n| n.nodes.len() > 1).map(|n| {
        let mut pins: Vec<String> = n.nodes.iter().map(|n| if n.reference.starts_with('J') { format!("{}.{}", n.reference, n.pin) } else { format!("{}.{}", n.reference, n.name) }).collect();
        pins.sort();
        pins.join(" ")
    });
    all.collect()
}

fn tips(d: &Design) -> Vec<ecad_guide::Tip> {
    Guide::of(Some((d, &Nets::new(d))), None).steps.into_iter().flat_map(|s| s.tips).collect()
}

#[test]
fn a_driver_gets_a_plug_for_each_motor_and_one_that_steers() {
    let mut d = with("Driver_Motor:DRV8833PW");
    let before = tips(&d);
    let out: Vec<_> = before.iter().filter(|t| t.plug == Some(Plug::Motors)).collect();
    assert!(!out.is_empty() && out.iter().all(|t| t.fix_all.is_none()), "{:#?}", before.iter().map(|t| (&t.title, t.plug)).collect::<Vec<_>>());
    // Its own voltages want a capacitor, no supply.
    let own: Vec<_> = before.iter().filter(|t| t.key == "own-voltage").map(|t| t.title.clone()).collect();
    assert_eq!(own.len(), 2, "{own:?}");

    let plugs = bring_out(&mut d, 0).unwrap();
    assert_eq!(plugs.names, ["Motor 1", "Motor 2", "Control"], "{plugs:?}");
    assert!(!plugs.is_short);
    let all = nets(&d);
    println!("{all:#?}");
    for pin in ["AOUT1", "AOUT2", "BOUT1", "BOUT2", "AIN1", "AIN2", "BIN1", "BIN2"] {
        assert!(all.iter().any(|n| n.starts_with('J') && n.ends_with(&format!("U1.{pin}"))), "{pin} {all:?}");
    }
    assert!(tips(&d).iter().all(|t| t.plug != Some(Plug::Motors)));
    // One step to undo.
    d.undo();
    assert_eq!(d.parts.len(), 1);
}

#[test]
fn a_processor_gets_a_way_in_for_its_program() {
    for (id, says) in [("RF_Module:ESP32-WROOM-32E", "serial"), ("MCU_ST_STM32F1:STM32F103C8Tx", "PA13"), ("MCU_Microchip_ATmega:ATmega328P-A", "")] {
        let mut d = with(id);
        let before = tips(&d);
        let tip = before.iter().find(|t| t.key == "no-program-way").unwrap_or_else(|| panic!("{id}"));
        println!("{id}: {} {}", tip.title.english(), tip.says.english());
        assert!(tip.says.contains(says), "{}", tip.says.english());
        // Marking all other pins must not close the way.
        let all = before.iter().find_map(|t| t.fix_all.clone()).unwrap();
        let ecad_guide::Change::Page(page, change) = all.change else { panic!() };
        d.edit(page, "Mark all", |e| change(e)).unwrap();
        let after = tips(&d);
        assert!(after.iter().any(|t| t.key == "no-program-way"), "{id}");
        let plugs = program_plug(&mut d, 0).unwrap();
        println!("{plugs:?} {:#?}", nets(&d));
        assert_eq!(plugs.names, ["Program"], "{id}");
        assert!(tips(&d).iter().all(|t| t.key != "no-program-way"), "{id}");
    }
}

#[test]
fn a_chip_that_nobody_can_wake_is_told() {
    let mut d = with("Driver_Motor:DRV8833PW");
    let at = d.pins(&d.parts[0]).find(|p| p.name.contains("SLEEP")).unwrap().at;
    let mark = format!("(no_connect (at {} {}) (uuid \"x\"))", at.x as f64 / 1e6, at.y as f64 / 1e6);
    d.edit(0, "Mark", |e| e.add(&mark).map(drop)).unwrap();
    assert!(tips(&d).iter().any(|t| t.key == "asleep"));
}
