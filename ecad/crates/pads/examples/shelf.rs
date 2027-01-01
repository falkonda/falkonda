//! Reads the files of a library together: `shelf FOLDER FILES…`. The folder gets the parts, `-`
//! writes nothing.

use std::path::Path;

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = args.next().expect("a folder");
    let files: Vec<(String, Vec<u8>)> =
        args.map(|f| (f.clone(), std::fs::read(&f).expect("a file"))).collect();
    let all: Vec<(&str, &[u8])> =
        files.iter().map(|(name, data)| (name.as_str(), data.as_slice())).collect();
    for (path, library) in ecad_pads::library::import(&all, None) {
        show(&path, &library, &folder);
    }
}

fn show(path: &str, library: &ecad_import::Library, folder: &str) {
    let pads: usize = library.board.footprints.iter().map(|f| f.pads.len()).sum();
    println!("{path}: {} symbols, {} footprints, {pads} pads", library.symbols.len(), library.board.footprints.len());
    for n in &library.report.notes {
        println!("  {}", n.said().english());
    }
    if folder == "-" {
        return;
    }
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder).expect("a folder");
    for (name, doc) in library.symbol_docs() {
        std::fs::write(folder.join(format!("{name}.kicad_sym")), doc.write(Default::default())).expect("written");
    }
    for (name, doc) in library.footprint_docs() {
        std::fs::write(folder.join(format!("{name}.kicad_mod")), doc.write(Default::default())).expect("written");
    }
}
