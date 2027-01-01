//! Writes a board with these footprints side by side, to look at the bodies of the parts from close by:
//! `cargo run -p ecad-space --example parts -- LIBRARIES BOARD.kicad_pcb NAME[=MARKING[=ANGLE]]...`
//!
//! `LIBRARIES` is a folder with `*.pretty` in it, such as `standard` of falkonda/parts, and a name may end with
//! `*` for all that start so. `\n` in a marking starts a new line. `columns=8` sets how many stand in a row, `gap=1`
//! how many millimetres are between them.

use std::error::Error;
use std::fmt::Write;
use std::path::Path;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, board, names @ ..] = &args[..] else {
        return Err("LIBRARIES BOARD.kicad_pcb NAME...".into());
    };
    let number = |key: &str| names.iter().find_map(|n| n.strip_prefix(key)?.parse::<f64>().ok());
    let (columns, gap) = (number("columns=").unwrap_or(6.0) as usize, number("gap=").unwrap_or(1.0));
    let mut all = Vec::new();
    let mut libraries: Vec<_> = std::fs::read_dir(folder)?.filter_map(|e| Some(e.ok()?.path()).filter(|p| p.is_dir())).collect();
    libraries.sort();
    for name in names.iter().filter(|n| !n.starts_with("columns=") && !n.starts_with("gap=")) {
        let mut words = name.split('=');
        let (name, marking, angle) = (words.next().unwrap_or(""), words.next(), words.next());
        let before = all.len();
        for library in &libraries {
            let mut files: Vec<_> = std::fs::read_dir(library)?.filter_map(|e| Some(e.ok()?.path())).collect();
            files.sort();
            for file in files {
                let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let fits = name.strip_suffix('*').map_or(stem == name, |n| stem.starts_with(n));
                if fits && file.extension().is_some_and(|e| e == "kicad_mod") {
                    let own = library.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    let angle = angle.unwrap_or("0").parse::<f64>()?;
                    all.push((own, stem, std::fs::read_to_string(file)?, marking.unwrap_or(""), angle));
                }
            }
        }
        if all.len() == before {
            return Err(format!("there is no {name}").into());
        }
    }
    let (mut x, mut y, mut deep, mut wide) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let mut out = String::new();
    for (i, (library, name, text, marking, angle)) in all.iter().enumerate() {
        let [low, high] = room(text, *angle);
        if i % columns.max(1) == 0 {
            (x, y, deep) = (0.0, y + deep + if i > 0 { gap } else { 0.0 }, 0.0);
        }
        let start = text.find('\n').ok_or("not a footprint")?;
        let value = text.replace(&format!("\"Value\" \"{name}\""), &format!("\"Value\" \"{marking}\""));
        let rest = &value[start..];
        write!(out, "(footprint \"{library}:{name}\" (at {} {} {angle})", x - low[0], y - low[1])?;
        out.push_str(&turned(rest, *angle).replace("REF**", &format!("P{}", i + 1)));
        x += high[0] - low[0] + gap;
        wide = wide.max(x - gap);
        deep = deep.max(high[1] - low[1]);
    }
    let high = y + deep;
    let edge = format!(
        "(gr_rect (start {0} {0}) (end {1} {2}) (stroke (width 0.05) (type solid)) (fill none) (layer \"Edge.Cuts\"))",
        -gap,
        wide + gap,
        high + gap
    );
    let head = "(kicad_pcb (version 20240108) (generator \"ecad\") (general (thickness 1.6))\n\
        (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (35 \"F.Paste\" user) (36 \"B.SilkS\" user) (37 \"F.SilkS\" user)\
        (38 \"B.Mask\" user) (39 \"F.Mask\" user) (44 \"Edge.Cuts\" user) (47 \"F.CrtYd\" user) (49 \"F.Fab\" user))\n\
        (net 0 \"\")\n";
    std::fs::write(Path::new(board), format!("{head}{out}{edge}\n)\n"))?;
    println!("{} parts", all.len());
    Ok(())
}

/// Angles of pads in a board count from the board.
fn turned(text: &str, angle: f64) -> String {
    if angle == 0.0 {
        return text.to_owned();
    }
    let mut out = String::new();
    let mut is_pad = false;
    for line in text.lines() {
        is_pad = is_pad && !line.starts_with("\t)") || line.starts_with("\t(pad ");
        match line.trim().strip_prefix("(at ").and_then(|l| l.strip_suffix(')')).filter(|_| is_pad) {
            Some(at) => {
                let v: Vec<f64> = at.split(' ').filter_map(|v| v.parse().ok()).collect();
                let own = v.get(2).copied().unwrap_or(0.0);
                let _ = writeln!(out, "(at {} {} {})", v[0], v[1], own + angle);
            }
            None => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    out
}

/// Around all lines of the footprint.
fn room(text: &str, angle: f64) -> [[f64; 2]; 2] {
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    let (sin, cos) = angle.to_radians().sin_cos();
    for line in text.lines().map(str::trim) {
        let point = ["(start ", "(end ", "(xy "].iter().find_map(|k| line.strip_prefix(k)?.strip_suffix(')'));
        let Some(v) = point.map(|p| p.split(' ').filter_map(|v| v.parse::<f64>().ok()).collect::<Vec<_>>()) else {
            continue;
        };
        if let [x, y, ..] = v[..] {
            let p = [x * cos + y * sin, y * cos - x * sin];
            (0..2).for_each(|i| (low[i], high[i]) = (low[i].min(p[i]), high[i].max(p[i])));
        }
    }
    if low[0].is_finite() { [low, high] } else { [[-1.0; 2], [1.0; 2]] }
}
