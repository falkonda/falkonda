//! Lists the circuits that stand alike on boards, and how much of their copper is the same:
//! `alike BOARD... [--all]`. With `--all` each circuit has a line of its own.

use ecad_board::Board;
use ecad_connect::Network;
use ecad_repeat::{Same, Wiring, same_copper, standing_alike};
use ecad_roles::Roles;
use ecad_shape::item::Outlines;
use std::path::Path;
use std::time::Instant;

fn main() {
    let (flags, files): (Vec<String>, Vec<String>) = std::env::args().skip(1).partition(|w| w.starts_with("--"));
    let is_all = flags.iter().any(|f| f == "--all");
    for file in &files {
        let name = Path::new(file).file_stem().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let board = match Board::open(Path::new(file)) {
            Ok(b) => b,
            Err(e) => {
                println!("{name}: {e}");
                continue;
            }
        };
        let roles = Roles::of(&board);
        let start = Instant::now();
        let all = standing_alike(&Wiring::new(&board, &roles));
        let took = start.elapsed();
        let outlines = Outlines::without_rules(&board, 5_000);
        let network = Network::new(&outlines);
        let (mut sum, mut whole, mut copies) = (Same::default(), 0, 0);
        for twins in &all {
            let first = &twins[0];
            println!("  {} and {} others, {} parts: {}", first.name, twins.len() - 1, first.all().count(), first.all().take(6).map(|p| board.footprints[p].reference()).collect::<Vec<_>>().join(" "));
            for t in &twins[1..] {
                let same = same_copper(&network, first, t).0;
                sum.add(&same);
                copies += 1;
                whole += usize::from(same.is_all());
                if is_all {
                    let others: Vec<&str> = t.others.iter().map(|&p| board.footprints[p].reference()).collect();
                    println!("    {} {}: {} parts alike, others {}, {:.0} % of {:.1} mm, {} of {} vias", t.name, t.way.words(), t.all().count(), others.join(" "),
                        100.0 * same.share(0.0), same.length / 2e6, same.same_vias, same.vias);
                }
            }
        }
        println!("{name}: {} groups, {copies} copies, {whole} the same, {:.0} % of {:.0} mm and {} of {} vias in them the same, found in {took:.1?}", all.len(), 100.0 * sum.share(0.0), sum.length / 2e6, sum.same_vias, sum.vias);
    }
}
