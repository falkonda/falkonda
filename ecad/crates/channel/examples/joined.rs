// Which pads of a net hang together in the wiring: joined BOARD NET
use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_rules::Rules;
use ecad_shape::Places;
fn main() {
    let w: Vec<String> = std::env::args().skip(1).collect();
    let board = Board::open(w[0].as_ref()).unwrap();
    let advisor = Advisor::new(&board, &Rules::load(&board, &Places::new(&board)));
    for (i, name) in board.nets.iter().enumerate().filter(|(_, n)| w[1..].iter().any(|w| n.ends_with(&**w))) {
        let wiring = advisor.wiring(&board, &[NetId(i as u32)]);
        let mut of: Vec<usize> = (0..wiring.spots.len()).collect();
        fn top(of: &[usize], mut i: usize) -> usize { while of[i] != i { i = of[i] } i }
        for s in &wiring.stretches { for e in &s.ends { let (a, b) = (top(&of, e[0]), top(&of, e[1])); of[a] = b; } }
        for b in &wiring.barrels { for t in b.taps.windows(2) { let (a, c) = (top(&of, t[0].1), top(&of, t[1].1)); of[a] = c; } }
        println!("{name}: {} spots, {} stretches, {} barrels", wiring.spots.len(), wiring.stretches.len(), wiring.barrels.len());
        for j in &wiring.joints {
            let f = &board.footprints[j.pad.part as usize];
            println!("  {}.{} spot {} group {} at {:?}", f.reference(), f.pads[j.pad.pad as usize].number, j.spot, top(&of, j.spot), wiring.spots[j.spot].at);
        }
        for b in &wiring.barrels { println!("  hole {:?} {:?} taps {:?} group {:?}", b.at, b.layers, b.taps, b.taps.iter().map(|t| top(&of, t.1)).collect::<Vec<_>>()); }
        for s in &wiring.stretches { println!("  {:.2} {} {:?} {:?} group {}", s.length, s.place.layer.name(), s.ends, s.points.iter().map(|p| p.map(|p| (p.x as f64 * 1e-6, p.y as f64 * 1e-6))).collect::<Vec<_>>(), top(&of, s.ends[0][0])); }
    }
}
