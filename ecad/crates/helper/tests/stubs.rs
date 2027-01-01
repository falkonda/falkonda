//! Labels for the open pins of a part.

use ecad_helper::stubs::name_pins;
use ecad_schematic::{Design, Nets, Page, Renumber};
use std::collections::HashSet;
use std::path::Path;

/// These symbols in a row.
fn design(symbols: &[&str]) -> Design {
    let text = r#"(kicad_sch (version 20250114) (generator "ecad") (uuid "10000000-0000-0000-0000-000000000000") (paper "A2") (lib_symbols))"#;
    let mut d = Design::new(Path::new("t.kicad_sch"), Page::parse(text.to_owned()).unwrap());
    let libraries = ecad_library::Libraries::for_project(".".as_ref());
    d.edit_all("Add", |all| {
        for (i, symbol) in symbols.iter().enumerate() {
            let doc = libraries.symbol(symbol).unwrap().doc;
            let node = all.page(0).add_symbol(&doc, symbol, ecad_geom::pt(101_600_000 + 101_600_000 * i as i32, 152_400_000), 1)?;
            all.number_symbols(0, &[node], Renumber::New)?;
        }
        Ok(())
    })
    .unwrap();
    d
}

/// Each net of more than one pin.
fn joined(d: &Design) -> usize {
    Nets::new(d).all.iter().filter(|n| n.nodes.iter().map(|n| (&n.reference, &n.pin)).collect::<HashSet<_>>().len() > 1).count()
}

#[test]
fn each_open_pin_gets_its_name_and_nothing_is_joined() {
    let mut d = design(&["MCU_ST_STM32F1:STM32F103C8Tx"]);
    let before = joined(&d);
    let named = name_pins(&mut d, 0, &[0]).unwrap();
    assert!(named.crowded.is_empty(), "{named:?}");
    assert!(named.labels.len() > 35 && ["PA5", "PB12", "BOOT0"].iter().all(|n| named.labels.iter().any(|l| l == n)), "{named:?}");
    assert!(named.supplies.iter().any(|s| s == "VDD"), "{named:?}");
    assert_eq!(joined(&d), before);
    assert_eq!(named.labels.iter().collect::<HashSet<_>>().len(), named.labels.len());
    let nets = Nets::new(&d);
    let on = |net: &str| nets.all.iter().find(|n| n.name == net).map(|n| n.nodes.len());
    assert_eq!(on("/PA5"), Some(1));
    // Once more there is nothing left to do.
    assert!(name_pins(&mut d, 0, &[0]).unwrap().labels.is_empty());
}

#[test]
fn equal_names_get_the_name_of_their_part() {
    let mut d = design(&["Connector:Conn_01x04_Pin", "Sensor_Temperature:LM75B", "Sensor_Temperature:LM75B"]);
    let all: Vec<usize> = (0..d.parts.len()).collect();
    let named = name_pins(&mut d, 0, &all).unwrap();
    for label in ["J1_1", "J1_4", "U1_SDA", "U2_SDA"] {
        assert!(named.labels.iter().any(|l| l == label), "{label} in {named:?}");
    }
    assert_eq!(joined(&d), 0);
}
