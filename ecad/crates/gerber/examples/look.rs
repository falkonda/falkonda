//! Shows what is found in folders of Gerber files: `cargo run --example look -- FOLDER...`

use ecad_gerber::{drill, set};
use std::path::Path;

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
    for folder in std::env::args().skip(1) {
        let mut all = Vec::new();
        files(Path::new(&folder), "", &mut all);
        let start = std::time::Instant::now();
        for mut set in set::read("board", &all) {
            let again = |name: &str, form| drill::read(&all.iter().find(|f| f.0 == name)?.1, Some(form)).ok();
            set.align(&again);
            println!("== {folder}: {} ({} ms)", set.name, start.elapsed().as_millis());
            for s in &set.sheets {
                println!("  {:?} {} {}{}", s.role, s.file, s.plot.objects.len(), if s.plot.negative { " NEGATIVE" } else { "" });
            }
            for b in &set.bores {
                let d = &b.drills;
                let plated = |p| d.holes.iter().filter(|h| h.plated == p).count();
                println!("  drill {} {:?} sure {} span {:?} plated {} bare {} unknown {} {:?}", b.file, d.form, d.is_sure, d.span, plated(Some(true)), plated(Some(false)), plated(None), d.faults);
            }
            println!("  points {} job {}", set.points.len(), set.job.is_some());
            set.remarks.iter().for_each(|r| println!("  {r:?}"));
        }
    }
}
