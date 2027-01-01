//! Libraries of KiCad go into one file and come out the same.

use ecad_library::SymbolLibrary;
use ecad_library::pack::{About, Pack};
use ecad_sexpr::Doc;
use std::fs;

const PAD: &str = r#"(footprint "NAME" (version 20241229) (generator "ecad") (layer "F.Cu") (descr "a NAME")
    (pad "1" smd rect (at 0.5 0) (size 1 1) (layers "F.Cu" "F.Mask")))"#;
const SYMBOLS: &str = r#"(kicad_symbol_lib (version 20241209) (generator "ecad")
    (symbol "A/B" (property "Reference" "U" (at 0 0 0)) (symbol "A/B_1_1" (pin input line (at 0 0 0) (length 2.54) (name "A") (number "1"))))
    (symbol "C" (extends "A/B") (property "Reference" "U" (at 0 0 0)) (property "Value" "C" (at 0 2.54 0))))"#;

#[test]
fn a_library_is_packed_and_unpacked() {
    let dir = std::env::temp_dir().join(format!("ecad-pack-files-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let pretty = dir.join("all/Pads.pretty");
    fs::create_dir_all(&pretty).unwrap();
    for name in ["One", "Two"] {
        fs::write(pretty.join(format!("{name}.kicad_mod")), PAD.replace("NAME", name)).unwrap();
    }
    fs::write(dir.join("all/Chips.kicad_sym"), SYMBOLS).unwrap();
    fs::write(dir.join("all/readme.txt"), "no library").unwrap();

    let about = About { name: "All".into(), licence: "CC0-1.0".into(), credits: String::new() };
    let made = ecad_parts::pack_files(&[dir.join("all")], about).unwrap();
    assert_eq!((made.symbols, made.footprints, made.notes.len()), (2, 2, 0));
    let pack = Pack::open(made.bytes.leak()).unwrap();
    let out = dir.join("out");
    let done = ecad_parts::unpack(&pack, &out).unwrap();
    assert_eq!((done.symbols, done.footprints, done.libraries.len()), (2, 2, 2));

    for name in ["One", "Two"] {
        let own = Doc::parse(fs::read_to_string(out.join(format!("Pads.pretty/{name}.kicad_mod"))).unwrap()).unwrap();
        assert!(own.same_tokens(&Doc::parse(PAD.replace("NAME", name)).unwrap()), "{name}");
    }
    let open = |folder: &str| SymbolLibrary::open("Chips", &[dir.join(folder).join("Chips.kicad_sym")]).unwrap();
    let (before, after) = (open("all"), open("out"));
    assert_eq!(before.names().collect::<Vec<_>>(), after.names().collect::<Vec<_>>());
    let text = |l: &SymbolLibrary, n: &str| l.symbol(n).unwrap().doc.write(ecad_sexpr::Style::Normal);
    for name in ["A/B", "C"] {
        assert_eq!(text(&before, name), text(&after, name));
    }
    // What is there stays as it is.
    assert!(ecad_parts::unpack(&pack, &out).is_err());
    fs::remove_dir_all(dir).unwrap();
}
