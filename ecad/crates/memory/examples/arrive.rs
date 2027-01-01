//! When each line of the memories on a board arrives, for looking at a board closely: `arrive BOARD [NET]`.
//! Picoseconds after it left its driver: a lone edge, one that goes up and down all the time, and the length.

use ecad_advice::Advisor;
use ecad_board::Board;
use ecad_channel::Eyes;
use ecad_memory::{Options, traffic};
use ecad_rules::Rules;
use ecad_shape::Places;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut words = std::env::args().skip(1);
    let board = Board::open(words.next().ok_or("expected a board")?.as_ref())?;
    let part = words.next().unwrap_or_default();
    let advisor = Advisor::new(&board, &Rules::load(&board, &Places::new(&board)));
    let eyes = Eyes::told(&advisor, &board, traffic(&advisor, &board, &Options::default()), None);
    let memories: Vec<u32> = advisor.intent.memories.iter().map(|m| m.part).collect();
    let mut all = eyes.sights(|nets| nets.iter().any(|n| board.nets[n.0 as usize].contains(&part)));
    all.retain(|s| memories.contains(&s.from) || memories.contains(&s.to));
    all.sort_by(|a, b| (a.to, a.eye.edge).partial_cmp(&(b.to, b.eye.edge)).expect("no NaN"));
    let name = |p: u32| board.footprints[p as usize].reference();
    for s in all {
        let length: f64 = board.tracks.iter().filter(|t| t.net == s.nets[0]).map(|t| t.start.distance(t.end) * 1e-6).sum();
        let layers: std::collections::BTreeSet<_> = board.tracks.iter().filter(|t| t.net == s.nets[0]).map(|t| t.layer.name().to_string()).collect();
        println!(
            "{:30} {:>5} to {:5} edge {:6.1} beat {:6.1} full {:4.0} mV echoes {:4.0} noise {:4.0}, {length:.2} mm {layers:?}",
            board.nets[s.nets[0].0 as usize],
            name(s.from),
            name(s.to),
            s.eye.edge * 1e12,
            s.eye.beat * 1e12,
            s.eye.full * 1e3,
            s.eye.echoes * 1e3,
            s.eye.noise * 1e3
        );
    }
    Ok(())
}
