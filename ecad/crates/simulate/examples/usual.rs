//! How many parts of KiCad's libraries get a usual model: `usual [LIBRARY [WORD]]`. With the name of a
//! library, it lists its parts: what each gets, or else its pins. Each model has to come to rest with a
//! resistor at each pin.

use ecad_library::{Libraries, Places, pack::{Packed, built_in}};
use rayon::prelude::*;
use ecad_schematic::read_lib_symbol;
use std::collections::BTreeMap;

fn rests(text: &str) -> Result<(), ecad_sim::Error> {
    let mut words = text.lines().find(|l| l.starts_with(".subckt")).unwrap_or("").split_whitespace().skip(1);
    let name = words.next().unwrap_or("");
    let pins: Vec<&str> = words.take_while(|w| *w != "params:").collect();
    let loads: String = pins.iter().enumerate().map(|(i, p)| format!("R{i} {p} s{} 1k\n", i % 3)).collect();
    let text = format!("t\n{text}X1 {} {name}\n{loads}V0 s0 0 5\nV1 s1 0 2\nV2 s2 0 0\n.op\n", pins.join(" "));
    let netlist = ecad_spice::Netlist::parse(&text, ecad_spice::Dialect::LTSPICE_PSPICE)?;
    let simulation = ecad_sim::Simulation::new(&netlist)?;
    simulation.run(&netlist.analyses()?[0], &[], &mut |_| true).map(|_| ())
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let pack = built_in();
    let libraries = Libraries::with(&Places { built_in: true, ..Places::default() });
    let (mut all, mut whole) = (Vec::new(), BTreeMap::<String, usize>::new());
    for library in &pack.symbols {
        if words.first().is_some_and(|w| w == "names") {
            println!("{} {}", library.name, library.parts.len());
            continue;
        }
        if words.first().is_some_and(|only| *only != library.name) {
            continue;
        }
        let (mut done, mut count) = (0, 0);
        let read = |part: &Packed| {
            let id = format!("{}:{}", library.name, part.name);
            let symbol = libraries.symbol(&id).ok()?;
            let (lib, _) = read_lib_symbol(&symbol.doc)?;
            let own = ecad_simulate::usual(&id, &lib);
            if let Some(text) = own.as_ref().and_then(|own| own.subcircuit.as_ref())
                && let Err(error) = rests(text)
            {
                println!("{id}: {error}\n{text}");
            }
            Some((id, lib, own.map(|own| String::from(own.says))))
        };
        let parts: Vec<_> = library.parts.par_iter().filter_map(read).collect();
        for (id, lib, says) in parts {
            count += 1;
            done += usize::from(says.is_some());
            if let Some(says) = &says {
                let kind = says.split([',', '.']).next().unwrap_or("");
                let kind: String = kind.chars().filter(|c| !c.is_ascii_digit()).collect();
                *whole.entry(kind).or_default() += 1;
            }
            let is_asked = words.get(1).is_none_or(|word| format!("{id} {}", lib.description).contains(word.as_str()));
            if !words.is_empty() && is_asked {
                let pins = || lib.pins.iter().map(|p| format!("{}{}={}", p.unit, p.number, p.name)).collect::<Vec<_>>().join(" ");
                println!("{id} [{}]: {}", lib.description, says.unwrap_or_else(|| format!("NONE {}", pins())));
            }
        }
        all.push((count, done, &library.name));
    }
    all.sort_unstable_by_key(|a| std::cmp::Reverse(a.0 - a.1));
    for (count, done, name) in &all {
        println!("{done:5} of {count:5}  {name}");
    }
    let sum = |k: fn(&(usize, usize, &String)) -> usize| all.iter().map(k).sum::<usize>();
    println!("{} of {}", sum(|a| a.1), sum(|a| a.0));
    for (kind, count) in whole.iter().filter(|w| *w.1 > 9) {
        println!("{count:5} {kind}");
    }
}
