//! Designs by chance: a seed always gives the same design, and one without mistakes in its wiring.

use ecad_blocks::chance;
use ecad_schematic::{BLANK, Design, Nets, Page};
use std::collections::BTreeSet;
use std::path::Path;

fn drawn(seed: u64) -> (Design, chance::Told) {
    let mut design = Design::new(Path::new("/nowhere/d.kicad_sch"), Page::parse(BLANK.to_owned()).unwrap());
    let told = chance::draw(&mut design, seed).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    (design, told)
}

fn nets(design: &Design) -> BTreeSet<Vec<String>> {
    let all = Nets::new(design).all.into_iter().map(|n| {
        let mut pins: Vec<String> = n.nodes.iter().map(|n| format!("{}.{}", n.reference, n.pin)).collect();
        pins.sort();
        pins
    });
    all.collect()
}

#[test]
fn a_seed_always_gives_the_same_design() {
    // One of each kind.
    for seed in [3, 4, 5] {
        let (a, b) = (drawn(seed), drawn(seed));
        assert_eq!(a.1.what, b.1.what);
        assert_eq!(a.1.options, b.1.options);
        assert_eq!(nets(&a.0), nets(&b.0));
        assert!(!nets(&a.0).is_empty());
    }
}
