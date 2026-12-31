//! Says what is in schematics of PADS Logic: `sheets FILE…`. It also checks that each pin is where
//! its wires end, which shows if parts were turned as in the original.

use ecad_geom::Pt;
use ecad_pads::logic::{self, design::*};
use std::collections::BTreeMap;

fn main() {
    for path in std::env::args().skip(1) {
        let data = std::fs::read(&path).expect("the file can be read");
        let name = path.rsplit('/').next().unwrap_or(&path);
        let Some(d) = logic::read(&data) else {
            println!("{name}: not a schematic");
            continue;
        };
        let sum = |f: fn(&Sheet) -> usize| d.sheets.iter().map(f).sum::<usize>();
        println!(
            "{name}: {} {} sheets {} drawings {} types {} parts {} nets {} ways {} signs {} dots {} buses {} names {} texts {} items {} groups {} fields {} pictures {} skipped {:?}",
            d.version,
            d.paper,
            d.sheets.len(),
            d.drawings.len(),
            d.types.len(),
            sum(|s| s.parts.len()),
            sum(|s| s.nets.len()),
            sum(|s| s.nets.iter().map(|n| n.ways.len()).sum()),
            sum(|s| s.links.len()),
            sum(|s| s.dots.len()),
            sum(|s| s.buses.len()),
            sum(|s| s.names.len()),
            sum(|s| s.texts.len()),
            sum(|s| s.items.len()),
            d.groups.len(),
            d.fields.len(),
            sum(|s| s.pictures.len()),
            d.skipped,
        );
        let mut odd: BTreeMap<String, usize> = BTreeMap::new();
        let mut good = 0;
        for s in &d.sheets {
            for (net, w) in s.nets.iter().flat_map(|n| n.ways.iter().map(move |w| (n, w))) {
                let ends = [w.corners.first(), w.corners.last()];
                for (key, at) in w.ends.iter().zip(ends) {
                    let own = place(&d, s, key);
                    if own.is_some() && own == at.copied() {
                        good += 1;
                    } else {
                        let text = format!("{key} of {} is at {own:?}, not {at:?}", net.name);
                        *odd.entry(text).or_default() += 1;
                    }
                }
            }
        }
        println!("   {good} ends of wires fit, {} do not", odd.len());
        odd.keys().take(200).for_each(|o| println!("   {o}"));
    }
}

/// Where a wire that leads to this has to end.
fn place(d: &Design, s: &Sheet, key: &str) -> Option<Pt> {
    if key.starts_with("@@@D") {
        return s.dots.iter().find(|x| x.0 == key).map(|x| x.1);
    }
    if key.starts_with("@@@O") {
        return s.links.iter().find(|x| x.key == key).map(|x| x.stand.at);
    }
    d.find_pin(s, key).map(|(p, at)| p.stand.apply(at.stand.at))
}
