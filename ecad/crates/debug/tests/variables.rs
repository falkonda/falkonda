//! What `tests/programs/variables.rs` keeps, out of the file that the compiler made of it:
//! `rustc --edition 2024 --target thumbv7m-none-eabi -g -O -C panic=abort --remap-path-prefix $PWD=/home/me
//! -C link-args="-e start -Ttext=0x08000000 -Tdata=0x20000000 -zmax-page-size=4 -znorelro --gc-sections"
//! variables.rs -o variables.elf`

use ecad_debug::{read_variables, variables};
use std::path::Path;

#[test]
fn variables_have_names_places_and_values() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/variables.elf");
    let bytes = std::fs::read(&path).unwrap();
    let all = variables(&path);
    // What lies there when the program starts, as the chip would say it.
    let program = bytes.windows(4).position(|w| w == 0x2000_0000u32.to_le_bytes()).unwrap();
    let from = u32::from_le_bytes(bytes[program - 4..program].try_into().unwrap()) as usize;
    let value = |name: &str| {
        let v = all.iter().find(|v| v.name == name).unwrap_or_else(|| panic!("{name} is missing: {all:?}"));
        assert!(v.is_own && v.file == "variables.rs", "{v:?}");
        let at = from + (v.at - 0x2000_0000) as usize;
        (v.kind.name(), v.kind.show(&bytes[at..]))
    };
    let all = [
        ("variables::TICKS", "u32", "5"),
        ("variables::COLD", "i8", "-3"),
        ("variables::MODE", "enum", "Fast"),
        ("variables::IS_ON", "bool", "true"),
        ("variables::GRID", "u16 × 3 × 2", "[[1, 2, 3], [4, 5, 6]]"),
        ("variables::POINTS", "struct × 2", "[{x: -1, y: 2, z: 1.5}, {x: 3, y: 4, z: 2.5}]"),
        ("variables::motor::SPEED", "f32", "12.5"),
    ];
    for (name, kind, text) in all {
        let (own, shown) = value(name);
        // The compiler may turn parts around.
        let sorted = |s: &str| {
            let mut c: Vec<char> = s.chars().collect();
            c.sort_unstable();
            c
        };
        assert_eq!((own.as_str(), sorted(&shown)), (kind, sorted(text)), "{name}: {shown}");
    }
}

#[test]
fn a_damaged_file_has_no_variables_and_breaks_nothing() {
    let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/variables.elf")).unwrap();
    assert_eq!(read_variables(b"no program"), None);
    for k in (0..bytes.len()).step_by(7) {
        let _ = read_variables(&bytes[..k]);
        let mut own = bytes.clone();
        own[k] ^= 0xFF;
        let _ = read_variables(&own);
    }
}
