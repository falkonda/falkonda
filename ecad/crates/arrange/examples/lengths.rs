//! How near parts stand to each other where the rules only allow so much track: for each two parts how many
//! connections there are, how long their tracks are at least, and what is allowed, in millimetres.
//!
//!     lengths BOARDS

use ecad_arrange::spans::ruled;
use ecad_board::Board;
use std::collections::BTreeMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for path in std::env::args().skip(1) {
        let board = Board::open(std::path::Path::new(&path))?;
        println!("{path}");
        let mut groups: BTreeMap<[String; 2], Vec<(f64, f64)>> = BTreeMap::new();
        for r in ruled(&board) {
            let part = |pin: &String| pin.rsplit_once('-').map_or(pin.clone(), |p| p.0.to_owned());
            groups.entry([part(&r.pins[0]), part(&r.pins[1])]).or_default().push((r.least, r.most));
        }
        for ([a, b], all) in groups {
            let most = all.iter().map(|a| a.1).fold(0.0, f64::max);
            let least = all.iter().map(|a| a.1).fold(f64::INFINITY, f64::min);
            let far = all.iter().map(|a| a.0).fold(0.0, f64::max);
            let mean = all.iter().map(|a| a.0).sum::<f64>() / all.len() as f64;
            let beyond = all.iter().filter(|a| a.0 > a.1).count();
            println!("  {a:8} {b:8} {:4} connections, at least {mean:6.1} on average and {far:6.1} at most, allowed {least:.1} to {most:.1}, {beyond} impossible", all.len());
        }
    }
    Ok(())
}
