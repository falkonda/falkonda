//! A symbol that names a footprint finds a pad there for each of its pins.
//!
//! With `ECAD_KICAD_FOOTPRINTS` it looks at those of KiCad's footprints too that are not ours yet.

use ecad_sexpr::Doc;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// One pin can stand for several: `[1,3-5]`.
fn several(number: &str) -> Vec<String> {
    let Some(list) = number.strip_prefix('[').and_then(|n| n.strip_suffix(']')) else {
        return vec![number.to_owned()];
    };
    let one = |part: &str| match part.split_once('-') {
        Some((a, b)) => {
            let (a, b): (u32, u32) = (a.parse().unwrap(), b.parse().unwrap());
            (a..=b).map(|n| n.to_string()).collect()
        }
        None => vec![part.to_owned()],
    };
    list.split(',').flat_map(one).collect()
}

#[test]
fn every_pin_has_a_pad() {
    let mut pads: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let read = |text: String| -> BTreeSet<String> {
        let doc = Doc::parse(text).unwrap();
        let all = doc.find_all(doc.root(), "pad");
        all.filter_map(|p| Some(doc.text(doc.arg(p, 0)?).into_owned())).collect()
    };
    if let Ok(folder) = std::env::var("ECAD_KICAD_FOOTPRINTS") {
        let list = |path: &Path| std::fs::read_dir(path).unwrap().map(|f| f.unwrap().path());
        for library in list(Path::new(&folder)).filter(|p| p.extension() == Some("pretty".as_ref()))
        {
            for file in list(&library).filter(|p| p.extension() == Some("kicad_mod".as_ref())) {
                let [library, name] =
                    [&library, &file].map(|p| p.file_stem().unwrap().to_string_lossy());
                let text = std::fs::read_to_string(&file).unwrap();
                pads.insert(format!("{library}:{name}"), read(text));
            }
        }
    }
    for library in ecad_standard::libraries() {
        for (name, text) in library.footprints {
            pads.insert(format!("{}:{name}", library.name), read(text));
        }
    }
    let (mut count, mut bare, mut wrong) = (0, 0, Vec::new());
    for library in ecad_standard::symbols() {
        for (name, text) in library.symbols {
            let doc = Doc::parse(text).unwrap();
            let symbol = doc.find(doc.root(), "symbol").unwrap();
            let word = |n, i| doc.text(doc.arg(n, i).unwrap()).into_owned();
            let mut fields = doc.find_all(symbol, "property");
            let Some(field) = fields.find(|&p| word(p, 0) == "Footprint") else { continue };
            let footprint = word(field, 1);
            let Some(pads) = pads.get(&footprint) else {
                bare += usize::from(!footprint.is_empty());
                continue;
            };
            let units = doc.find_all(symbol, "symbol");
            let pins: BTreeMap<String, String> = units
                .flat_map(|u| doc.find_all(u, "pin").collect::<Vec<_>>())
                // Pins that are left out of the case, hidden and for nothing, need none.
                .filter(|&p| word(p, 0) != "no_connect" || doc.find(p, "hide").is_none())
                .flat_map(|p| {
                    let at = doc.find(p, "at").unwrap();
                    let at = [0, 1].map(|i| word(at, i)).join(" ");
                    let numbers = several(&word(doc.find(p, "number").unwrap(), 0));
                    // KiCad's ECH81 has a pin without a number, for what is joined inside.
                    let numbers = numbers.into_iter().filter(|n| !n.is_empty());
                    numbers.map(move |n| (n, at.clone())).collect::<Vec<_>>()
                })
                .collect();
            count += 1;
            let lost: Vec<_> = (pins.iter())
                .filter(|(number, at)| {
                    // One that lies on another with a pad is joined by that one.
                    let is_joined = || pins.iter().any(|(n, a)| a == *at && pads.contains(n));
                    !pads.contains(*number) && !is_joined()
                })
                .map(|(number, _)| number.as_str())
                .collect();
            if pads.len() > pins.len() && std::env::var("ECAD_SHOW_FREE").is_ok() {
                let free = pads.iter().filter(|p| !pins.contains_key(*p));
                let free: Vec<_> = free.map(String::as_str).collect();
                println!("free {}:{name} on {footprint}: {}", library.name, free.join(" "));
            }
            if !lost.is_empty() {
                wrong.push(format!("{}:{name} on {footprint}: {}", library.name, lost.join(" ")));
            }
        }
    }
    println!("{count} symbols on footprints of ours, {bare} on others, {} wrong", wrong.len());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
