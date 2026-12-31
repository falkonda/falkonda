//! The groups of lines on some boards, how much of each lies side by side, its vias (through the board and others), and the
//! millimetres on each layer: `groups BOARD...`.
use std::collections::BTreeMap;

fn main() {
    for path in std::env::args().skip(1) {
        let board = ecad_board::Board::open(std::path::Path::new(&path)).unwrap();
        println!("{path}");
        for g in ecad_quality::Quality::of(&board).groups {
            let [a, b] = g.parts.map(|p| board.footprints[p as usize].reference().to_owned());
            let mut layers: BTreeMap<String, f64> = BTreeMap::new();
            for t in board.tracks.iter().filter(|t| g.nets.contains(&t.net)) {
                *layers.entry(format!("{:?}", t.layer)).or_default() += (t.end.vec() - t.start.vec()).length() / 1e6;
            }
            let vias = board.vias.iter().filter(|v| g.nets.contains(&v.net));
            let (through, others): (Vec<_>, Vec<_>) = vias.partition(|v| v.kind == ecad_board::ViaKind::Through);
            let layers: Vec<String> = layers.iter().map(|(l, long)| format!("{l} {long:.0}")).collect();
            println!("  {a} to {b}: {} lines, {:.0} of {:.0} mm, {:.2}, {}+{} vias, {}", g.nets.len(), g.together, g.length, g.together / g.length, through.len(), others.len(), layers.join(", "));
        }
    }
}
