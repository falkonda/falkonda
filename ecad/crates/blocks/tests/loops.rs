//! The control loops of supplies that stand in a schematic, and the parts that calm one.

use ecad_blocks::ready::{CALM, Looked, Own, Steady, Supply, Told, add, look, make_calm, offer_with};
use ecad_schematic::{Design, Nets, Page};
use std::path::Path;

fn with(chip: &str, input: f64, output: f64, current: f64) -> (Design, Steady) {
    let page = Page::parse(include_str!("empty.kicad_sch")).unwrap();
    let mut design = Design::new(Path::new("/nowhere/top.kicad_sch"), page);
    let offer = offer_with(Supply { input: (input, input), output, current, ambient: 40.0 }, chip).unwrap();
    add(&mut design, 0, &offer.ready, None).unwrap();
    (design, offer.figures.steady)
}

fn found(design: &Design, told: &Told) -> Vec<Looked> {
    look(design, &Nets::new(design), &|_| *told)
}

fn set(design: &mut Design, value: &str, new: &str) {
    let all: Vec<_> = design.parts.iter().filter(|p| p.value == value).map(|p| (design.sheets[p.sheet].page, design.symbol(p).node)).collect();
    assert!(!all.is_empty(), "{value}");
    design.edit_all("Change", |e| all.iter().try_for_each(|(page, node)| e.page(*page).set_field(*node, "Value", new))).unwrap();
}

fn least(steady: Steady) -> f64 {
    match steady {
        Steady::Known { least, .. } => least,
        other => panic!("{other:?}"),
    }
}

const FIVE: Told = Told { input: Some((5.0, 5.0)), amps: Some(6.0), own: None };

#[test]
fn what_was_designed_is_found_again() {
    let (design, planned) = with("SGM61060", 5.0, 1.2, 6.0);
    let all = found(&design, &FIVE);
    assert_eq!(all.len(), 1);
    let one = &all[0];
    println!("{}: {}; {:?}", one.chip, one.says(), one.counts);
    assert_eq!((one.reference.as_str(), one.changes.len()), ("U1", 0));
    // By the symbol of its voltage, where the page above has room for one.
    assert!(["VOUT", "+1V2"].contains(&one.net.as_str()), "{}", one.net);
    assert!((least(one.steady) - least(planned)).abs() < 1.0, "{:?} {planned:?}", one.steady);
    assert!((one.circuit.output - 1.2).abs() < 1e-9 && one.curves.is_some());
    // All others are found too, and say that their margin is not known.
    for (chip, input, output, current) in [
        ("SGM61137A", 12.0, 3.3, 3.0),
        ("SGM61430", 12.0, 5.0, 3.0),
        ("SGM61630A", 24.0, 5.0, 2.0),
        ("AP63203WU", 12.0, 3.3, 1.0),
        ("SGM66051-ADJ", 3.6, 5.0, 0.5),
        ("SGM62112-ADJ", 3.6, 3.3, 0.5),
    ] {
        let (design, _) = with(chip, input, output, current);
        let all = found(&design, &Told { input: Some((input, input)), amps: Some(current), own: None });
        assert_eq!(all.len(), 1, "{chip}");
        println!("{chip}: {} {:?} {:?}", all[0].says(), all[0].counts, all[0].check);
        assert!(all[0].steady.is_calm().is_none() && all[0].changes.is_empty() && all[0].check.is_empty(), "{chip}: {:?}", all[0].check);
        assert!((all[0].circuit.output / output - 1.0).abs() < 0.02, "{chip}: {}", all[0].circuit.output);
    }
}

#[test]
fn one_that_swings_is_calmed_in_one_step() {
    let (mut design, _) = with("SGM61060", 5.0, 1.2, 6.0);
    set(&mut design, "10.5k 1%", "120k 1%");
    set(&mut design, "4.7nF 50V X7R", "220pF");
    let before = found(&design, &FIVE).remove(0);
    println!("{}", before.says());
    assert!(least(before.steady) < 25.0);
    before.changes.iter().for_each(|c| println!("{} {} to {} ({})", c.reference, c.from, c.to, c.role));
    assert!(before.changes.len() >= 2);
    make_calm(&mut design, &before).unwrap();
    let after = found(&design, &FIVE).remove(0);
    println!("{}", after.says());
    assert!(least(after.steady) >= CALM && after.changes.is_empty());
    assert_eq!(after.steady.words(), before.then.unwrap().0.words());
    design.undo().unwrap();
    assert_eq!(found(&design, &FIVE)[0].steady, before.steady);
}

#[test]
fn figures_off_a_sheet_make_do_for_other_chips() {
    let (design, planned) = with("SGM61060", 5.0, 1.2, 6.0);
    let own = Own { siemens: 265e-6, gain: 19.0, stops: 12.0, hertz: 500e3, reference: 0.6 };
    let one = found(&design, &Told { own: Some(own), ..FIVE }).remove(0);
    assert!((least(one.steady) - least(planned)).abs() < 1.0);
}

#[test]
fn too_few_capacitors_are_told() {
    let (mut design, _) = with("SGM61137A", 12.0, 3.3, 3.0);
    set(&mut design, "22uF 6.3V X5R", "2.2uF 10V X7R");
    let one = found(&design, &Told::default()).remove(0);
    println!("{:?} {:?}", one.check, one.counts);
    assert!(one.check.iter().any(|c| c.contains("can swing")));
}
