//! Prints what the pins of the processors of schematics do: `plan SCHEMATIC...`

use ecad_schematic::{Design, Nets};
use std::path::Path;

fn main() {
    for path in std::env::args().skip(1) {
        let design = Design::load(Path::new(&path)).unwrap();
        let nets = Nets::new(&design);
        for r in ecad_starter::brains(&design, &nets) {
            let plan = ecad_starter::plan(&design, &nets, &r).unwrap();
            println!("{path}: {r} {} {:?} quartz {:?} usb {}", plan.brain.chip, plan.brain.family, plan.quartz, plan.has_usb);
            for u in &plan.uses {
                println!("  {:14} {:8} {:?}: {}", u.name, plan.brain.call(u.pin), u.job, u.to);
            }
            for b in &plan.buses {
                println!("  {:?} {} {:?}", b.kind, b.which, b.lines);
            }
            for d in &plan.devices {
                println!("  {} {} bus {} {:02X?} {:?} {:?} {:?} {:?}", d.reference, d.value, d.bus, d.address, d.select, d.which, d.reset, d.light);
            }
            for t in &plan.troubles {
                println!("  ! {} {}", t.at, t.text);
            }
        }
    }
}
