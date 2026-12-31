//! How many chips of KiCad's libraries do their work on a running board: `known [LIBRARY]`. With the
//! name of a library, it lists its chips that don't with their pins, and with `all` those of every
//! library.

use ecad_bench::work_of;
use ecad_library::{Libraries, Places, pack::built_in};
use ecad_schematic::PinKind;
use rayon::prelude::*;
use std::collections::BTreeMap;

fn main() {
    let word = std::env::args().nth(1);
    let is_told = word.is_some();
    let only = word.filter(|w| w != "all");
    let libraries = Libraries::with(&Places { built_in: true, ..Places::default() });
    let of = |library: &ecad_library::pack::PackedLibrary| {
        let (mut done, mut count) = (0, 0);
        let mut by_work: BTreeMap<&str, usize> = BTreeMap::new();
        let mut lost = Vec::new();
        for part in library.parts.iter().filter(|p| p.info.reference == "U") {
            let Ok(symbol) = libraries.symbol(&format!("{}:{}", library.name, part.name)) else {
                continue;
            };
            let doc = &symbol.doc;
            let mut pins = Vec::new();
            for whole in doc.children(doc.root()).filter(|c| doc.head(*c) == Some("symbol")) {
                for unit in std::iter::once(whole).chain(doc.find_all(whole, "symbol")) {
                    for pin in doc.find_all(unit, "pin") {
                        let text = |head| {
                            let own = doc.find(pin, head).and_then(|n| doc.arg(n, 0));
                            own.map(|a| doc.text(a).into_owned()).unwrap_or_default()
                        };
                        let kind = doc.arg(pin, 0).and_then(|a| PinKind::parse(&doc.text(a)));
                        pins.push((text("number"), text("name"), kind.unwrap_or(PinKind::Unspecified)));
                    }
                }
            }
            pins.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
            pins.dedup();
            let own: Vec<_> = pins.iter().map(|(a, b, k)| (&**a, &**b, *k)).collect();
            count += 1;
            match work_of(&part.name, &part.info.description, &own) {
                Some(work) => {
                    done += 1;
                    *by_work.entry(work).or_default() += 1;
                }
                None => {
                    let pins: Vec<String> = pins.iter().map(|p| format!("{}={}", p.0, p.1)).collect();
                    lost.push(format!("{}\t{}\t{}\t{}", library.name, part.name, part.info.description, pins.join(" ")));
                }
            }
        }
        (count, done, library.name.clone(), by_work, lost)
    };
    let is_asked = |l: &&ecad_library::pack::PackedLibrary| only.as_ref().is_none_or(|o| *o == l.name);
    let mut all: Vec<_> = built_in().symbols.par_iter().filter(is_asked).map(of).filter(|a| a.0 > 0).collect();
    all.sort_by_key(|a| std::cmp::Reverse(a.0 - a.1));
    let mut by_work: BTreeMap<&str, usize> = BTreeMap::new();
    for (count, done, name, own, lost) in &all {
        if is_told {
            lost.iter().for_each(|l| println!("{l}"));
        }
        println!("{done:5} of {count:5}  {name}");
        for (work, count) in own {
            *by_work.entry(work).or_default() += count;
        }
    }
    let (count, done) = all.iter().fold((0, 0), |s, a| (s.0 + a.0, s.1 + a.1));
    println!("{done} of {count}: {by_work:?}");
}
