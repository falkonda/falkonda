//! Flat transformers for a usual wish, with their windings in words.
use crate::ecad_winding::{Place, Stack, Task, draw, transformers};
extern crate ecad_winding;

fn main() {
    let task = Task { input: 24.0, output: 5.0, amps: 3.0, hertz: 300e3, ambient: 25.0 };
    for t in transformers(task, &Place { stack: Stack::usual(6), ..Place::default() }).unwrap() {
        println!("{} {:?} {:.3?}", t.core.name(), t.turns(), t.does());
        for w in &t.windings {
            println!("  {}\n  {:.2?}", w.words(), draw(w).unwrap().holes);
        }
    }
}
