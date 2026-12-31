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

/// What our board and the files have where the first few differences are.
fn near(set: &set::Set, again: &set::Set, board: &ecad_import::Board, d: &compare::Difference) {
    use ecad_gerber::model::{What, overlap};
    let kind = |w: &What| match w {
        What::Flash(at, s) => format!("flash {at:?} {}", format!("{:?}", s.shape).chars().take(60).collect::<String>()),
        What::Line(w, p) => format!("line {w} {} steps", p.steps.len()),
        What::Area(p) => format!("area {} steps", p.steps.len()),
        What::Shape(s) => format!("shape of {}", s.polygons.len()),
    };
    let Some(layer) = d.layer else { return };
    for p in d.only.iter().flat_map(|o| o.polygons.iter().take(2)) {
        let r = ecad_geom::Rect::of(p.outline.iter().copied());
        println!("      {:?} {} points", r, p.outline.len());
        if p.outline.len() < 12 {
            println!("        {:?}", p.outline);
        }
        let sheets = set.sheets.iter().filter(|s| {
            use ecad_gerber::names::{Level, Role};
            match s.role {
                Some(Role::Copper(Level::Front)) => layer.name() == "F.Cu",
                Some(Role::Copper(Level::Back)) => layer.name() == "B.Cu",
                Some(Role::Copper(_)) => layer.name().starts_with("In"),
                Some(Role::Silk(b)) => layer.name() == if b { "B.SilkS" } else { "F.SilkS" },
                Some(Role::Mask(b)) => layer.name() == if b { "B.Mask" } else { "F.Mask" },
                _ => false,
            }
        });
        for s in sheets.take(3) {
            for o in s.plot.objects.iter().filter(|o| overlap(&o.what.bounds(), &r)).filter(|o| !matches!(o.what, What::Line(..))).take(8) {
                println!("        {} {} {}", s.file, if o.dark { "dark" } else { "clear" }, kind(&o.what));
            }
        }
        let middle = ecad_geom::pt(r.min.x / 2 + r.max.x / 2, r.min.y / 2 + r.max.y / 2);
        for s in set.sheets.iter().map(|s| (s, "first")).chain(again.sheets.iter().map(|s| (s, "ours"))).filter(|s| s.1 == "first" || s.0.file.contains(&layer.name().replace('.', "_"))) {
            for o in s.0.plot.objects.iter().filter(|o| overlap(&o.what.bounds(), &r)) {
                let area = o.what.area();
                if area.contains(middle) {
                    println!("        {} {} {} covers it, turns {:?}", s.1, s.0.file, kind(&o.what), area.polygons.iter().map(|p| p.area()).take(3).collect::<Vec<_>>());
                }
            }
        }
        let by = board.origin.unwrap_or_default();
        let r = ecad_geom::Rect { min: r.min + by, max: r.max + by };
        for z in board.zones.iter().filter(|z| z.layers.contains(layer)) {
            let all: Vec<_> = z.fills.iter().filter(|f| overlap(&ecad_geom::Rect::of(f.1.iter().copied()), &r)).map(|f| f.1.len()).collect();
            if !all.is_empty() {
                let middle = ecad_geom::pt(r.min.x / 2 + r.max.x / 2, r.min.y / 2 + r.max.y / 2);
                let mut own = ecad_poly::PolySet::new();
                z.fills.iter().for_each(|f| own.push(f.1.clone()));
                println!("        ours: zone with fills of {all:?} points, {} middle in it {}", ecad_geom::Rect::of(z.fills[0].1.iter().copied()).size().0, own.contains(middle));
            }
        }
        for g in board.drawings.iter().filter(|g| g.layers.contains(layer) && overlap(&ecad_import::geometry_bounds(&g.geometry), &r)).take(4) {
            println!("        ours: drawing {} {}", g.width, format!("{:?}", g.geometry).chars().take(1500).collect::<String>());
        }
        for f in &board.footprints {
            for p in f.pads.iter().filter(|p| r.grown(500_000).contains(f.global(p.position))) {
                println!("        ours: pad {:?} {:?} {:?} {:?} {:?}", f.global(p.position) - by, p.kind, p.hole, p.layers.iter().map(|l| l.name()).collect::<Vec<_>>(), format!("{:?}", p.copper).chars().take(1500).collect::<String>());
            }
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
            let mut corners = 0;
            for d in compare::compare(&set, &ours, compare::FINE) {
                if !d.is_none() {
                    let area = |i: usize| d.only[i].area() / 1e12;
                    let largest = d.only.iter().flat_map(|o| &o.polygons).map(|p| p.area()).fold(0.0, f64::max) / 1e12;
                    // Corners of openings are round here.
                    if !is_loud && d.name.contains("Mask") && largest < 0.05 && d.missing == [false; 2] {
                        corners += 1;
                        continue;
                    }
                    let place = d.places().first().map(|r| r.min);
                    println!("   {} {:?} only first {} ({:.4} mm²), only ours {} ({:.4} mm²) {place:?}", d.name, d.missing, d.only[0].polygons.len(), area(0), d.only[1].polygons.len(), area(1));
                    if is_loud {
                        near(&set, &ours, b, &d);
                    }
                }
            }
            if corners > 0 {
                println!("   {corners} mask layers differ by round corners");
            }
        }
    }
}
