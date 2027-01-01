//! Writes all symbols of ours into this folder, one file each, to look at them in KiCad.

use std::path::Path;

fn main() -> std::io::Result<()> {
    let folder = std::env::args().nth(1).expect("a folder");
    for library in ecad_standard::symbols() {
        let to = Path::new(&folder).join(format!("{}.kicad_symdir", library.name));
        std::fs::create_dir_all(&to)?;
        for (name, text) in library.symbols {
            std::fs::write(to.join(format!("{name}.kicad_sym")), text)?;
        }
    }
    Ok(())
}
