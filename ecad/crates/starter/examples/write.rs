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
    let ino = to.parent().unwrap().join("ino").join(name);
    std::fs::create_dir_all(&ino).unwrap();
    std::fs::write(ino.join("pins.h"), ecad_starter::arduino::pins(&plan, name)).unwrap();
    std::fs::write(ino.join(format!("{name}.ino")), ecad_starter::arduino::main(name)).unwrap();
    println!("{}", ecad_starter::arduino::board(&plan).0);
    let rs = to.parent().unwrap().join("rs");
    for (at, text) in ecad_starter::rust::around(&plan, name) {
        let path = rs.join(at);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    std::fs::create_dir_all(rs.join("src")).unwrap();
    std::fs::write(rs.join("src/pins.rs"), ecad_starter::rust::pins(&plan, name)).unwrap();
    std::fs::write(rs.join("src/main.rs"), ecad_starter::rust::main(&plan, name)).unwrap();
    let ze = to.parent().unwrap().join("ze");
    std::fs::create_dir_all(&ze).unwrap();
    std::fs::write(ze.join("app.overlay"), ecad_starter::zephyr::overlay(&plan, name)).unwrap();
    std::fs::write(ze.join("board.conf"), ecad_starter::zephyr::drivers(&plan)).unwrap();
    println!("{:?}", ecad_starter::zephyr::board(&plan));
}
