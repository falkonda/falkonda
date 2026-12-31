//! How much thnew.edit("Turn", |e| e.rotate(&all, pt(100_000_000, 100_000_000), Angle(10.0))).unwrap(); calculation alone makes of difference: a board against itself, turned by 10° on its sheet so that all
//! squares lie otherwise. `cargo run --release -p ecad-behaviour --example turned -- BOARD...`

use ecad_behaviour::{Behaviour, headline, shifts};
use ecad_bench::Settings;
use ecad_board::Board;
use ecad_geom::{Angle, pt};
use std::sync::atomic::AtomicBool;

fn main() {
    let never = AtomicBool::new(false);
    for file in std::env::args().skip(1) {
        let old = Board::open(file.as_ref()).unwrap();
        let mut new = old.clone();
        let kinds = ["footprint", "segment", "arc", "via", "zone", "gr_line", "gr_arc", "gr_rect", "gr_circle", "gr_poly", "gr_curve"];
        let doc = &new.doc;
        let all: Vec<_> = doc.children(doc.root()).filter(|&n| doc.head(n).is_some_and(|h| kinds.contains(&h))).collect();
        new.edit("Turn", |e| e.rotate(&all, pt(100_000_000, 100_000_000), Angle(10.0))).unwrap();
        let same = ecad_diff::same(&old, &new);
        let of = |b| Behaviour::of(b, None, &Settings::default(), &never).unwrap();
        let (old, new) = (of(old), of(new));
        let all = shifts(&old, &new, &same, true);
        let told = all.iter().filter(|s| !s.is_little);
        println!("{file}: {} of {} are told. {}", told.clone().count(), all.len(), headline(&all));
        for s in told {
            println!("  {} | {}: {}", s.kind.name(), s.name, s.words());
        }
        let mut worst = all;
        worst.sort_by(|a, b| b.times().total_cmp(&a.times()));
        for s in worst.iter().take(8) {
            println!("    {:.2} {} | {}: {}", s.times(), s.kind.name(), s.name, s.words());
        }
    }
}
