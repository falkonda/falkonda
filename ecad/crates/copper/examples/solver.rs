//! Solves webs such as those that warmth makes, and says how long it took, with a number that changes if any result
//! does. For work on the speed of the solver: the number has to stay.
//!
//! `cargo run --release -p ecad-copper --example solver`

use ecad_copper::solve::{Solver, Web};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

/// So many floors of cells, which pass heat on along copper and, much worse, from floor to floor.
fn web(side: u32, floors: u32) -> Web {
    let node = |x: u32, y: u32, floor: u32| (y * side + x) * floors + floor;
    let mut links = Vec::new();
    // Copper here and there, always the same.
    let mut chance = 7_u32;
    let mut copper = || {
        chance = chance.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        if chance >> 16 & 7 < 5 { 0.014 } else { 0.0004 }
    };
    for (y, x) in (0..side).flat_map(|y| (0..side).map(move |x| (y, x))) {
        for floor in 0..floors {
            let here = node(x, y, floor);
            let along = |is_copper: bool, value: f64| if is_copper { value } else { 0.0001 };
            if x + 1 < side {
                links.push((here, node(x + 1, y, floor), along(floor % 2 == 0, copper())));
            }
            if y + 1 < side {
                links.push((here, node(x, y + 1, floor), along(floor % 2 == 0, copper())));
            }
            if floor + 1 < floors {
                links.push((here, here + 1, 0.003));
            }
        }
    }
    let count = (side * side * floors) as usize;
    let ground = (0..count as u32).map(|i| if i % floors == 0 || i % floors == floors - 1 { 1e-5 } else { 0.0 });
    Web::new(count, &links, ground.collect())
}

fn main() {
    for (side, floors, rounds) in [(20, 8, 400), (130, 12, 4)] {
        let web = web(side, floors);
        let mut watts = vec![0.0; web.len()];
        (0..watts.len()).step_by(997).for_each(|i| watts[i] = 0.01);
        let mut sum = DefaultHasher::new();
        let start = Instant::now();
        let solver = (0..rounds).fold(None, |_, _| Some(Solver::new(web.clone())));
        let ready = start.elapsed();
        let Some(solver) = solver else { return };
        for good in (0..rounds).map(|i| if i % 2 == 0 { 1e-3 } else { 1e-6 }) {
            solver.solve_until(vec![0.0; watts.len()], &watts, good).iter().for_each(|v| v.to_bits().hash(&mut sum));
        }
        let all = start.elapsed();
        let each = |t: std::time::Duration| t.as_secs_f64() * 1e3 / f64::from(rounds);
        println!("{:7} nodes  made ready in {:7.3} ms, solved in {:7.3} ms  {:016x}", web.len(), each(ready), each(all - ready), sum.finish());
    }
}
