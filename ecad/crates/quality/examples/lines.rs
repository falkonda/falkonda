//! The lines between two parts, one by one: pads, vias, and millimetres on each layer. `lines BOARD PART PART`.
use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let board = ecad_board::Board::open(std::path::Path::new(&args[0])).unwrap();
    for g in ecad_quality::Quality::of(&board).groups {
        let parts = g.parts.map(|p| board.footprints[p as usize].reference().to_owned());
        if !args[1..].iter().all(|a| parts.contains(a)) {
            continue;
        }
        for n in &g.nets {
            let mut layers: BTreeMap<String, f64> = BTreeMap::new();
            for t in board.tracks.iter().filter(|t| t.net == *n) {
                *layers.entry(format!("{:?}", t.layer)).or_default() += (t.end.vec() - t.start.vec()).length() / 1e6;
            }
            let pads: Vec<String> = board.footprints.iter().flat_map(|f| f.pads.iter().filter(|p| p.net == *n).map(|p| format!("{} ({:.1}, {:.1})", f.reference(), p.position.x as f64 / 1e6, p.position.y as f64 / 1e6))).collect();
            let vias: Vec<String> = board.vias.iter().filter(|v| v.net == *n).map(|v| format!("({:.1}, {:.1})", v.position.x as f64 / 1e6, v.position.y as f64 / 1e6)).collect();
            let layers: Vec<String> = layers.iter().map(|(l, long)| format!("{l} {long:.1}")).collect();
            println!("{}: {} | vias {} | {}", board.nets[n.0 as usize], pads.join(" "), vias.join(" "), layers.join(", "));
        }
    }
}
