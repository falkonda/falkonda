//! Compares the voltages that the names of fixed regulators tell with what KiCad's library says of them.

use ecad_roles::supply::volts_of_name;
use ecad_library::pack::built_in;

fn main() {
    let (mut same, mut silent, mut wrong) = (0, 0, 0);
    for library in built_in().symbols.iter().filter(|l| l.name.starts_with("Regulator_")) {
        for part in &library.parts {
            let about = part.info.description.replace("Fixed Output ", "Fixed: ");
            // `Fixed Output 3.3V`, `3.3V fixed`, `3.3V output`.
            let words: Vec<&str> = about.split([' ', ',']).filter(|w| !w.is_empty()).collect();
            let volts = |w: &str| w.trim_start_matches(['+', '~']).strip_suffix('V')?.parse::<f64>().ok();
            let is_fixed = |w: &str| ["fixed", "fixed:", "output", "positive"].contains(&&*w.to_lowercase());
            let told = (0..words.len()).find_map(|i| {
                let near = [i.checked_sub(1).map(|k| words[k]), words.get(i + 1).copied()];
                let is_fixed = about.to_lowercase().contains("fixed") && near.iter().flatten().any(|w| is_fixed(w));
                volts(words[i]).filter(|_| is_fixed)
            });
            let Some(told) = told else { continue };
            match volts_of_name(&part.name) {
                Some(own) if (own.abs() - told.abs()).abs() < 0.051 => same += 1,
                own => {
                    match own {
                        Some(_) => wrong += 1,
                        None => silent += 1,
                    }
                    println!("{}: {own:?}, not {told}: {}", part.name, part.info.description);
                }
            }
        }
    }
    println!("{same} the same, {wrong} wrong, {silent} not told by the name");
}
