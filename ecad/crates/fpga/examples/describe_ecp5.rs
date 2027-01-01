//! Writes what Project Trellis found out about the ECP5 as this crate reads it:
//! `describe_ecp5 /usr/share/trellis/database data`
//!
//! `ecp5.gz` has all kinds of tiles: a line `=KIND KIND …` for those that are alike, and then their switches (`m`, with a
//! line for each wire that can be taken), words (`w`), choices (`e`) and fixed joints (`f`). `ecp5-25.gz` and the others
//! have a chip each: its tiles with their place and their bits, its wide clock lines, and the pins of its packages.

use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

fn main() {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let [from, to] = &all[..] else { return eprintln!("describe_ecp5 DATABASE FOLDER") };
    let (from, to) = (Path::new(from).join("ECP5"), Path::new(to));
    let mut kinds: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for entry in std::fs::read_dir(from.join("tiledata")).expect("kinds of tiles").flatten() {
        let name = entry.file_name().into_string().expect("a name");
        // The blocks for gigabits are not simulated.
        if name.contains("DCU") || name.starts_with("DUMMY") {
            continue;
        }
        let text = std::fs::read_to_string(entry.path().join("bits.db")).expect("bits");
        let text = tile(&text);
        if !text.is_empty() {
            kinds.entry(text).or_default().push(name);
        }
    }
    let mut out = String::new();
    let mut all: Vec<(Vec<String>, String)> = kinds.into_iter().map(|(t, mut n)| { n.sort(); (n, t) }).collect();
    all.sort();
    for (names, text) in all {
        write!(out, "={}\n{text}", names.join(" ")).unwrap();
    }
    put(&to.join("ecp5.gz"), &out);
    let devices = read(&from.join("../devices.json"));
    for (name, short) in [("LFE5U-25F", "25"), ("LFE5U-45F", "45"), ("LFE5U-85F", "85")] {
        let device = &devices["families"]["ECP5"]["devices"][name];
        put(&to.join(format!("ecp5-{short}.gz")), &chip(&from.join(name), device));
    }
}

fn put(path: &Path, text: &str) {
    let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    std::io::Write::write_all(&mut out, text.as_bytes()).unwrap();
    std::fs::write(path, out.finish().unwrap()).expect("a file");
    println!("{}: {} bytes of text", path.display(), text.len());
}

fn read(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).expect("JSON")
}

/// Bits of a tile, `!` in front if they have to be low.
fn bits(words: &[&str]) -> String {
    words.iter().filter(|w| **w != "-").map(|w| format!(" {}", w.replace('F', "").replace('B', ","))).collect()
}

fn tile(text: &str) -> String {
    let mut out = String::new();
    for part in text.split("\n.").map(|p| p.trim_start_matches('.')) {
        let mut lines = part.lines().map(|l| l.split('#').next().unwrap_or("").trim()).filter(|l| !l.is_empty());
        let Some(head) = lines.next() else { continue };
        let head: Vec<&str> = head.split_whitespace().collect();
        match head[..] {
            ["mux", sink] => {
                writeln!(out, "m {sink}").unwrap();
                for line in lines {
                    let words: Vec<&str> = line.split_whitespace().collect();
                    writeln!(out, "{}{}", words[0], bits(&words[1..])).unwrap();
                }
            }
            ["config", name, ..] => {
                writeln!(out, "w {name}").unwrap();
                for line in lines {
                    writeln!(out, "-{}", bits(&line.split_whitespace().collect::<Vec<_>>())).unwrap();
                }
            }
            ["config_enum", name, ref rest @ ..] => {
                writeln!(out, "e {name}{}", rest.first().map(|r| format!(" {r}")).unwrap_or_default()).unwrap();
                for line in lines {
                    let words: Vec<&str> = line.split_whitespace().collect();
                    writeln!(out, "{}{}", words[0], bits(&words[1..])).unwrap();
                }
            }
            ["fixed_conn", sink, source] => writeln!(out, "f {sink} {source}").unwrap(),
            _ => panic!("what is {head:?}"),
        }
    }
    out
}

/// The place of a tile, by its name.
fn place(name: &str, rows: u64, columns: u64) -> (u64, u64) {
    let name = name.split(':').next().unwrap();
    let number = |from: usize| -> Option<(u64, usize)> {
        let digits = name[from..].bytes().take_while(u8::is_ascii_digit).count();
        Some((name[from..from + digits].parse().ok()?, from + digits))
    };
    for (k, _) in name.match_indices('R') {
        if let Some((row, behind)) = number(k + 1)
            && name[behind..].starts_with('C')
            && let Some((column, _)) = number(behind + 1)
        {
            return (row, column);
        }
    }
    for side in ['T', 'B', 'L', 'R'] {
        // The last one, as the names before it may have the same letter.
        for (k, _) in name.rmatch_indices(side) {
            if let Some((at, _)) = number(k + 1) {
                return match side {
                    'T' => (0, at),
                    'B' => (rows, at),
                    'L' => (at, 0),
                    _ => (at, columns),
                };
            }
        }
    }
    panic!("where is {name}")
}

fn chip(from: &Path, device: &Value) -> String {
    let number = |v: &Value| v.as_u64().unwrap_or_else(|| panic!("{v} is no number"));
    let [frames, bits, before, rows, columns] =
        ["frames", "bits_per_frame", "pad_bits_before_frame", "max_row", "max_col"].map(|n| number(&device[n]));
    let mut out = format!("size {frames} {bits} {before} {rows} {columns}\n");
    for (name, t) in read(&from.join("tilegrid.json")).as_object().expect("tiles") {
        let kind = t["type"].as_str().unwrap();
        if kind.starts_with("DUMMY") {
            continue;
        }
        let (row, column) = place(name, rows, columns);
        let [frame, bit, wide, high] = ["start_frame", "start_bit", "cols", "rows"].map(|n| number(&t[n]));
        writeln!(out, "t {kind} {column} {row} {frame} {bit} {wide} {high}").unwrap();
    }
    let wide = read(&from.join("globals.json"));
    for (name, q) in wide["quadrants"].as_object().unwrap() {
        writeln!(out, "q {name} {} {} {} {}", q["x0"], q["x1"], q["y0"], q["y1"]).unwrap();
    }
    for (name, t) in wide["taps"].as_object().unwrap() {
        writeln!(out, "p {} {} {} {} {}", &name[1..], t["lx0"], t["lx1"], t["rx0"], t["rx1"]).unwrap();
    }
    for (name, s) in wide["spines"].as_object().unwrap() {
        writeln!(out, "s {} {} {} {}", &name[..2], &name[2..], s["x"], s["y"]).unwrap();
    }
    let pins = read(&from.join("iodb.json"));
    for p in pins["pio_metadata"].as_array().unwrap() {
        let does = p["function"].as_str().unwrap_or("-").replace(' ', "");
        writeln!(out, "b {} {} {} {} {does}", p["col"], p["row"], p["pio"].as_str().unwrap(), p["bank"]).unwrap();
    }
    for (package, all) in pins["packages"].as_object().unwrap() {
        writeln!(out, "package {package}").unwrap();
        for (name, p) in all.as_object().unwrap() {
            writeln!(out, "{name} {} {} {}", p["col"], p["row"], p["pio"].as_str().unwrap()).unwrap();
        }
    }
    out
}
