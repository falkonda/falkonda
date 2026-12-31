//! The groups of lines on some boards, and how much of each lies side by side: `groups BOARD...`.
fn main() {
    for path in std::env::args().skip(1) {
        let board = ecad_board::Board::open(std::path::Path::new(&path)).unwrap();
        println!("{path}");
        for g in ecad_quality::Quality::of(&board).groups {
            let [a, b] = g.parts.map(|p| board.footprints[p as usize].reference().to_owned());
            println!("  {a} to {b}: {} lines, {:.0} of {:.0} mm, {:.2}", g.nets.len(), g.together, g.length, g.together / g.length);
        }
    }
}
