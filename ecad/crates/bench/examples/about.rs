//! What KiCad's own library says of chips, to compare ours with it: `about [--whole] NAME...`, each the
//! start of a name. `--whole` prints the whole symbol, with its pins.

use ecad_library::pack::built_in;

fn main() {
    let (flags, names): (Vec<String>, Vec<String>) = std::env::args().skip(1).partition(|a| a == "--whole");
    let names: Vec<String> = names.iter().map(|n| n.to_uppercase()).collect();
    for library in &built_in().symbols {
        let fits = |name: &str| names.iter().any(|n| name.to_uppercase().starts_with(n.as_str()));
        for part in library.parts.iter().filter(|p| fits(&p.name)) {
            println!("{}:{}: {}", library.name, part.name, part.info.description);
            if !flags.is_empty() {
                println!("{}", built_in().text(part).unwrap_or_else(|e| e.to_string()));
            }
        }
    }
}
