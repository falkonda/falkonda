//! Says where tracks can end on the pins of some nets of a board without its tracks, and why not: BOARD, and names or numbers of nets
use ecad_autoroute::world::{Piece, World};
use ecad_autoroute::{route::Router, strip, task::Task, wishes::Wishes};
use ecad_board::Board;
use ecad_rules::Rules;
use ecad_shape::Places;
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut board = Board::open(std::path::Path::new(&args[1])).unwrap();
    strip(&mut board).unwrap();
    let places = Places::new(&board);
    let rules = Rules::load(&board, &places);
    let mut wishes = Wishes::default();
    wishes.only.extend(args[2..].iter().map(|a| a.parse::<usize>().map_or(a.clone(), |i| board.nets[i].clone())));
    let plan = Arc::new(wishes.plans(&board, &rules).0.pop().unwrap());
    let task = Task::planned(&board, &rules, &places, plan);
    let watch = Default::default();
    println!("layers {:?} prices {:?}", task.layers, task.prices);
    let router = Router::new(&task, task.grid_step(), &watch);
    let world = World::new(&task);
    for (i, net) in task.nets.iter().enumerate().filter(|n| n.1.pins.len() > 1) {
        println!("{} (net {i}) class {} width {:?} neck {:?} barred {:b} whole {:b} no_vias {} pair {:?}", board.nets[i], net.class, net.width, net.neck, net.barred, net.whole, net.no_vias, net.of_pair);
        for &p in &net.pins {
            let (pin, entry) = (&task.pins[p as usize], &router.entries[p as usize]);
            let layers: Vec<usize> = pin.copper.iter().map(|c| c.0.trailing_zeros() as usize).collect();
            println!("  pin {p} at ({:.3}, {:.3}) on {layers:?} width {:.3} {} ports, {} gates, vias in it: {}", pin.center.x / 1e6, pin.center.y / 1e6, pin.width / 1e6, entry.ports.len(), pin.gates.len(), pin.takes_vias);
            if entry.ports.is_empty() && let Some(&layer) = layers.first() {
                let (at, half) = (pin.center, net.neck[layer] / 2.0);
                println!("    in the way of a track of {:.3}: {}", 2e-6 * half, world.say_beside(&Piece { net: i as u32, layers: 1 << layer, a: at, b: at, half, drill: 0.0 }, None));
                for t in task.things.iter().filter(|t| t.net != i as u32 && t.layers >> layer & 1 == 1 && t.solid.distance(at, 1e6) < half + task.gap(t, net.class).track) {
                    println!("      net {} {} at {:.3}, gap {:.3}, {:?}", t.net, if t.is_area { "area" } else { "thing" }, t.solid.distance(at, 1e6) / 1e6, task.gap(t, net.class).track / 1e6, t.solid.bounds);
                }
            }
        }
    }
}
