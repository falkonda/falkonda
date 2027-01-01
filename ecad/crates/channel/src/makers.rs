//! Chips whose makers give their signal models a name that is not on the chip: those with pins that can be anything have
//! one file for a whole family.

/// How order numbers begin, and what the file or the chip in it is called.
const FAMILIES: [(&str, &str); 22] = [
    ("LFE5", "ecp5"),
    ("LFE3", "ecp3"),
    ("LCMXO2", "machxo2 xo2"),
    ("LCMXO3D", "machxo3d xo3d"),
    ("LCMXO3L", "machxo3 xo3l"),
    ("LIFMD", "lifmd crosslink"),
    ("LIFCL", "lifcl crosslinknx"),
    ("LFD2NX", "certusnx"),
    ("ICE40", "ice40"),
    ("XC6S", "spartan6"),
    ("XC7S", "spartan7"),
    ("XC7A", "artix7"),
    ("XC7K", "kintex7"),
    ("XC7V", "virtex7"),
    ("XC7Z", "zynq"),
    ("XCZU", "zynqu zynquplus"),
    ("XCKU", "kintexu kintexuplus"),
    ("10M", "max10"),
    ("EP4C", "cyclone4 cycloneiv"),
    ("5C", "cyclone5 cyclonev"),
    ("10CL", "cyclone10lp"),
    ("A3P", "proasic3"),
];

fn plain(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// Whether a file that is called `stem`, or the chip in it, is that of the family of a part.
pub(crate) fn is_family(part: &str, component: &str, stem: &str) -> bool {
    let part = plain(part);
    let known = FAMILIES.iter().filter(|f| part.starts_with(&plain(f.0))).max_by_key(|f| f.0.len());
    let Some((_, words)) = known else { return false };
    [plain(component), plain(stem)].iter().any(|name| words.split(' ').any(|w| name.starts_with(w)))
}
