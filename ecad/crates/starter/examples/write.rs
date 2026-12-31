//! Prints the pins of a schematic as a program: `write SCHEMATIC FOLDER`

use ecad_schematic::{Design, Nets};
use std::path::Path;

fn main() {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let path = Path::new(&all[0]);
    let design = Design::load(path).unwrap();
    let nets = Nets::new(&design);
    let brain = ecad_starter::brains(&design, &nets).remove(0);
    let plan = ecad_starter::plan(&design, &nets, &brain).unwrap();
    let name = path.file_stem().unwrap().to_str().unwrap();
    let to = Path::new(&all[1]);
    std::fs::create_dir_all(to).unwrap();
    std::fs::write(to.join("pins.py"), ecad_starter::python::pins(&plan, name)).unwrap();
    std::fs::write(to.join("main.py"), ecad_starter::python::main(name)).unwrap();
}
