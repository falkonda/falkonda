//! Makes a board of each folder of Gerber files, makes Gerber files of the board, and compares
//! both: `cargo run --example again -- OUT FOLDER...`

use ecad_gerber::{compare, drill, set};
use std::path::Path;
use std::time::Instant;

fn files(folder: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) {
    let Ok(all) = std::fs::read_dir(folder) else { return };
    let mut all: Vec<_> = all.flatten().map(|e| e.path()).collect();
    all.sort();
    for p in all {
        let name = format!("{prefix}{}", p.file_name().unwrap_or_default().to_string_lossy());
        if p.is_dir() {
            files(&p, &format!("{name}/"), out);
        } else if let Ok(data) = std::fs::read(&p) {
            out.push((name, data));
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let to = args.next().expect("a folder for the boards");
    let is_loud = std::env::var_os("LOUD").is_some();
    for folder in args {
        let mut all = Vec::new();
        files(Path::new(&folder), "", &mut all);
        for (n, mut set) in set::read("board", &all).into_iter().enumerate() {
            let start = Instant::now();
            let again = |name: &str, form| drill::read(&all.iter().find(|f| f.0 == name)?.1, Some(form)).ok();
            set.align(&again);
            let import = ecad_gerber::build::import(&set);
            let read = start.elapsed().as_millis();
            let written = import.write();
            let label = format!("{}-{n}", folder.trim_end_matches('/').rsplit('/').next().unwrap_or("x"));
            let own = Path::new(&to).join(&label);
            _ = std::fs::remove_dir_all(&own);
            written.save(&own).expect("the folder can be written");
            let text = written.files.iter().find(|f| f.0.extension().is_some_and(|e| e == "kicad_pcb")).expect("there is a board").1;
            let mut board = ecad_board::Board::parse(String::from_utf8_lossy(text).into_owned()).expect("our own board can be read");
            ecad_connect::settle_nets(&mut board);
            let b = import.board.as_ref().expect("there is one");
            let nets = b.nets.len() - 1;
            println!(
                "== {label}: {} layers, {} parts, {} pads alone, {} vias, {} tracks, {} zones, {} drawings, {nets} nets, {read} ms",
                b.copper_layers().count(),
                b.footprints.iter().filter(|f| !f.board_only).count(),
                b.footprints.iter().filter(|f| f.board_only).count(),
                b.vias.len(), b.tracks.len(), b.zones.len(), b.drawings.len()
            );
            if is_loud {
                print!("{}", import.report);
            }
            let ours = compare::of_board(&board, "again");
            for d in compare::compare(&set, &ours, compare::FINE) {
                if !d.is_none() {
                    let area = |i: usize| d.only[i].area() / 1e12;
                    let place = d.places().first().map(|r| r.min);
                    println!("   {} {:?} only first {} ({:.4} mm²), only ours {} ({:.4} mm²) {place:?}", d.name, d.missing, d.only[0].polygons.len(), area(0), d.only[1].polygons.len(), area(1));
                }
            }
        }
    }
}
