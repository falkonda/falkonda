//! Compares schematics that PADS Logic has saved itself with those it has exported as text:
//! `twins FILE.sch…`, each with a `.txt` beside it.

use ecad_pads::logic::{binary, design::*, text};

fn main() {
    let mut same = 0;
    let mut other = 0;
    for path in std::env::args().skip(1) {
        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
        let read = |p: &str| std::fs::read(p).expect("the file can be read");
        let Some(mut ours) = binary::read(&read(&path)) else {
            println!("{name}: can't be read");
            other += 1;
            continue;
        };
        let twin = path.replace(".sch", ".txt");
        let mut theirs = text::read(&read(&twin)).expect("the text can be read");
        [&mut ours, &mut theirs].into_iter().for_each(level);
        let (a, b) = (format!("{ours:#?}"), format!("{theirs:#?}"));
        let lines = a.lines().zip(b.lines());
        let differ: Vec<(usize, (&str, &str))> = lines.enumerate().filter(|(_, (a, b))| a != b).collect();
        if differ.is_empty() && a.lines().count() == b.lines().count() {
            same += 1;
            continue;
        }
        other += 1;
        println!("{name}: {} lines differ, {} and {} in all", differ.len(), a.lines().count(), b.lines().count());
        let all: Vec<&str> = a.lines().collect();
        let mut seen = std::collections::BTreeMap::new();
        for (i, (ours, theirs)) in &differ {
            let above = |indent: usize| {
                let deep = |l: &&&str| l.len() - l.trim_start().len() == indent;
                all[..*i].iter().rev().find(deep).map_or("", |l| l.trim())
            };
            let place = format!("{} {} {} {}", above(4), above(12), above(16), above(20));
            seen.entry(place).or_insert_with(Vec::new).push(format!("{} | {}", ours.trim(), theirs.trim()));
        }
        for (place, all) in seen {
            println!("   {place}: {} of {}", all[..all.len().min(3)].join("  ;  "), all.len());
        }
    }
    println!("{same} are the same, {other} are not");
}

/// Takes out what the two forms cannot have alike.
fn level(d: &mut Design) {
    d.version.clear();
    for s in &mut d.sheets {
        s.name = s.name.rsplit_once(']').map_or(s.name.clone(), |n| n.1.to_owned());
        s.nets.sort_by(|a, b| a.name.cmp(&b.name));
        s.pictures.clear();
        s.nets.retain(|n| !n.ways.is_empty());
    }
}
