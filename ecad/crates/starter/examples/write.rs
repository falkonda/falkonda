//! Writes the programs for a schematic in every language: `write SCHEMATIC FOLDER`

use ecad_schematic::{Design, Nets};
use ecad_starter::files::{Came, Language, write};
use std::path::Path;

fn main() {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let path = Path::new(&all[0]);
    let design = Design::load(path).unwrap();
    let nets = Nets::new(&design);
    let brain = ecad_starter::brains(&design, &nets).remove(0);
    let plan = ecad_starter::plan(&design, &nets, &brain).unwrap();
    let name = path.file_stem().unwrap().to_str().unwrap();
    for language in Language::ALL {
        if let Some(why) = language.refuses(&plan) {
            println!("{}: {why}", language.name());
        }
        for (path, came) in write(Path::new(&all[1]), &plan, name, language).unwrap() {
            if came != Came::Same {
                println!("{came:?} {}", path.display());
            }
        }
    }
    println!("{}", ecad_starter::arduino::board(&plan).0);
    println!("{:?}", ecad_starter::zephyr::board(&plan));
}
