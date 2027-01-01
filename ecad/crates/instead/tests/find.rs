//! Looks for stand-ins in the libraries that are part of the program.

use ecad_geom::pt;
use ecad_instead::{Reason, Shelf, StandIn, Topic, Unknown, Way, put};
use ecad_library::{Libraries, Places};
use ecad_schematic::{Design, Page};
use std::sync::OnceLock;

fn shelf() -> &'static Shelf {
    static SHELF: OnceLock<Shelf> = OnceLock::new();
    let own = Places { built_in: true, ..Places::default() };
    SHELF.get_or_init(|| Shelf::new(Libraries::with(&own)))
}

fn find(name: &str) -> Vec<StandIn> {
    shelf().find(&shelf().original(name).unwrap()).unwrap()
}

fn less(all: &[StandIn], name: &str) -> Option<Vec<String>> {
    let new = all.iter().find(|s| s.name == name)?;
    Some(new.notes.iter().filter(|n| n.is_less).map(|n| n.text().to_owned()).collect())
}

#[test]
fn a_regulator_keeps_its_voltage() {
    let all = find("AMS1117-3.3");
    // What a maker names comes first, then what is as good on paper.
    assert!(all[0].named_by.is_some() && all.iter().any(StandIn::is_good));
    assert_eq!(less(&all, "NCP1117-3.3_SOT223").unwrap(), [""; 0]);
    assert_eq!(less(&all, "TLV1117-33").unwrap(), ["800 mA instead of 1 A"]);
    assert!(all.iter().all(|s| !s.description.contains("5V fixed") && !s.name.contains("ADJ")));
    // 5 V is written without a word beside it.
    let all = find("LM2596S-5");
    assert!(all.iter().all(|s| s.limits.most(Topic::Output) == Some(5.0)) && !all.is_empty());
}

#[test]
fn what_is_worse_is_said() {
    let all = find("MCP2551-I-SN");
    assert_eq!(less(&all, "SN65HVD230").unwrap(), ["supply 3.3 V instead of 5 V"]);
    let all = find("2N7002");
    assert_eq!(less(&all, "2N7002K").unwrap(), [""; 0]);
    // Another kind of transistor is never one.
    assert!(all.iter().filter(|s| s.way == Way::Same).all(|s| s.description.contains("N-Channel")));
}

#[test]
fn numbers_with_endings_and_beginnings_are_known() {
    let id = |name: &str| shelf().original(name).map(|o| o.id);
    assert_eq!(id("BSS138LT1G").unwrap(), "Transistor_FET:BSS138");
    assert_eq!(id("2N7002,215").unwrap(), "Transistor_FET:2N7002");
    assert!(id("LT1373").unwrap().starts_with("Regulator_Switching:LT1373C"));
    // One of 5 V is not the one that can be set.
    assert!(id("AMS1117-5.0").unwrap().ends_with("AMS1117-5.0"));
    assert_eq!(id("AMS1117-4.7"), Err(Unknown::Missing));
    assert_eq!(id("ZQX4711"), Err(Unknown::Missing));
    let find = |name: &str| shelf().find(&shelf().original(name).unwrap()).map(|_| ());
    assert_eq!(find("Device:R"), Err(Unknown::Plain));
}

#[test]
fn it_takes_the_place_of_the_old_part() {
    let mut page = Page::parse(r#"(kicad_sch (version 20250114) (uuid "top") (paper "A4"))"#).unwrap();
    let old = shelf().symbol("Regulator_Linear:AMS1117-3.3").unwrap();
    let node = page.edit("Place", |e| e.add_symbol(&old.doc, "Regulator_Linear:AMS1117-3.3", pt(0, 0), 1)).unwrap();
    page.edit("Number", |e| e.set_field(node, "MPN", "AMS1117-3.3")).unwrap();
    let all = find("AMS1117-3.3");
    let new = all.iter().find(|s| s.name == "NCP1117-3.3_SOT223").unwrap();
    let source = shelf().symbol(&new.id).unwrap();
    page.edit("Exchange", |e| put(e, node, new, &source.doc, &["MPN".to_owned()])).unwrap();
    let s = &page.symbols[0];
    let field = |name: &str| s.field(name).map(str::to_owned);
    assert_eq!(field("Value").as_ref(), Some(&new.name));
    assert_eq!(field("MPN"), None);
    assert_eq!(field("Description").as_ref(), Some(&new.description));
    assert_eq!(s.lib_id, new.id);
    assert_eq!(page.lib(s).unwrap().pins.len(), 3);
    // Wires would hang in the air with other places of the pins, so the drawing stays then.
    let source = shelf().symbol("Amplifier_Operational:LM358").unwrap();
    let done = page.edit("Exchange", |e| e.exchange_symbol(node, &source.doc, "Amplifier_Operational:LM358"));
    assert!(!done.unwrap());
    assert_eq!(page.symbols[0].lib_id, new.id);
    page.undo();
    assert_eq!(page.symbols[0].field("MPN"), Some("AMS1117-3.3"));
}

#[test]
fn a_part_without_a_footprint_says_so() {
    let mut page = Page::parse(r#"(kicad_sch (version 20250114) (uuid "top") (paper "A4"))"#).unwrap();
    let lm = shelf().symbol("Amplifier_Operational:LM358").unwrap();
    page.edit("Place", |e| e.add_symbol(&lm.doc, "Amplifier_Operational:LM358", pt(0, 0), 1)).unwrap();
    let dir = std::env::temp_dir().join(format!("ecad-instead-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.kicad_sch");
    std::fs::write(&file, page.doc.write(ecad_sexpr::Style::Normal).replace("U?", "U1")).unwrap();
    let design = Design::load(&file).unwrap();
    assert_eq!(shelf().original_of(&design, "U1").err(), Some(Unknown::NoPackage));
    assert_eq!(shelf().original_of(&design, "U2").err(), Some(Unknown::Missing));
    std::fs::remove_dir_all(dir).unwrap();
}

fn check(name: &str, other: &str) -> Result<StandIn, (Reason, String)> {
    let part = shelf().original(name).unwrap();
    shelf().check(&part, other).unwrap().map_err(|e| (e.kind, e.text))
}

#[test]
fn the_same_pads_come_first_then_other_packages() {
    let all = find("TLV73333PDBV");
    let ways: Vec<Way> = all.iter().map(|s| s.way).collect();
    assert!(ways.is_sorted() && ways.contains(&Way::Package), "{ways:?}");
    // The maker's own number of the version for this voltage.
    let new = check("TPS7A0518PDBV", "SGM2036S").unwrap();
    assert_eq!((new.way, &*new.name), (Way::Same, "SGM2036S-1.8XN5G/TR"));
    assert_eq!(new.named_by.unwrap().maker, "SGMicro");
}

#[test]
fn other_pins_on_the_same_pads_are_told() {
    // Ground and input are swapped.
    let new = check("AMS1117-3.3", "AP7361C-33E").unwrap();
    assert_eq!(new.way, Way::Pins);
    assert_eq!(new.notes[0].text, "its pin 1 is VI instead of GND, 2 is GND instead of VO, 3 is VO instead of VI");
    // Without a pin to switch it, the other one's goes to the input.
    let new = check("TPS7A0528PDBZ", "SGM2036S").unwrap();
    assert_eq!(new.way, Way::Package);
    let on = new.wires.iter().find(|w| w.pin == "3").unwrap();
    assert_eq!(on.to, new.wires.iter().find(|w| w.pin == "4").unwrap().to, "EN is on IN");
}

#[test]
fn a_refusal_says_why() {
    let why = |a: &str, b: &str| check(a, b).unwrap_err();
    assert_eq!(why("AMS1117-3.3", "AMS1117-5.0"), (Reason::Value, "it gives 5 V instead of 3.3 V".into()));
    assert_eq!(why("TPS54302", "AMS1117-3.3").0, Reason::Job);
    assert_eq!(why("2N7002", "BSS84").0, Reason::Job);
    assert_eq!(why("MIC5205YM5", "SGM2209").1, "it is for something else: negative");
    assert_eq!(why("AMS1117-3.3", "ZQX4711").0, Reason::Missing);
}
