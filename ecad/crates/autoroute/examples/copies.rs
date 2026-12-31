//! Gives equal circuits of routed boards equal tracks: `copies BOARD...`. The boards go to the folder `OUT`, `LOG=1` tells more,
//! `ONLY_LOOK=1` changes nothing.

use ecad_autoroute::{Copper, NewTrack, NewVia, Outcome, alike, strip, wishes::Wishes};
use ecad_board::{Board, ViaKind};
use ecad_compute::Watch;
use ecad_rules::Rules;
use ecad_shape::Places;
use std::{path::PathBuf, sync::Arc, time::Instant};

fn main() {
    let set = |name: &str| std::env::var(name).is_ok();
    let out = std::env::var("OUT").ok().map(PathBuf::from);
    for path in std::env::args().skip(1).map(PathBuf::from) {
        let mut board = match Board::open(&path) {
            Ok(b) => b,
            Err(e) => {
                println!("{}: {e}", path.display());
                continue;
            }
        };
        let tracks = board.tracks.iter().filter(|t| !t.locked).map(|t| NewTrack { a: t.start, b: t.end, width: t.width, layer: t.layer, net: t.net });
        let short = |v: &ecad_board::Via| (v.kind != ViaKind::Through).then_some((v.top, v.bottom, v.kind));
        let vias: Vec<NewVia> = board.vias.iter().filter(|v| !v.locked).map(|v| NewVia { at: v.position, width: v.largest_size(), drill: v.drill, net: v.net, in_pad: None, short: short(v) }).collect();
        // Those without tracks join areas.
        let (vias, ground): (Vec<_>, Vec<_>) = vias.into_iter().partition(|v| board.tracks.iter().any(|t| t.net == v.net && (t.start == v.at || t.end == v.at)));
        let ground_vias = ground.len();
        let mut found = Outcome { copper: Copper { tracks: tracks.collect(), vias: vias.into_iter().chain(ground).collect() }, ground_vias, ..Outcome::default() };
        strip(&mut board).unwrap();
        let rules = Rules::load(&board, &Places::new(&board));
        let plan = Arc::new(Wishes::default().plans(&board, &rules).0.pop().unwrap());
        let of = |c: &Copper| format!("{:.0} mm, {} vias", c.length(), c.vias.len());
        let before = of(&found.copper);
        let start = Instant::now();
        let told = if set("ONLY_LOOK") { alike::sameness(&board, &found.copper) } else { alike::make(&board, &rules, &plan, &Watch::default(), std::env::var("STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(10_000_000), &mut found, set("LOG")) };
        println!("{}: {before} before, {} now, {} open, {:.1} s", path.file_stem().unwrap().display(), of(&found.copper), found.open.len(), start.elapsed().as_secs_f64());
        alike::told(&told).iter().for_each(|w| println!("  {w}"));
        for a in told {
            println!("  {}", a.name);
            for c in a.copies {
                println!("    {}: {}", c.name, c.words());
            }
        }
        if let Some(out) = &out {
            let _ = std::fs::create_dir_all(out);
            found.copper.add_to(&mut board).unwrap();
            let file = out.join(path.file_name().unwrap());
            std::fs::write(&file, board.doc.write(Default::default())).unwrap();
            for ext in ["kicad_pro", "kicad_dru"] {
                let _ = std::fs::copy(path.with_extension(ext), file.with_extension(ext));
            }
        }
    }
}
