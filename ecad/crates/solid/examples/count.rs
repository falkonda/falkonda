//! How many triangles a model has by material, and how long it takes to read: `count FILE.step [DISTANCE ANGLE]`.

use ecad_solid::{Fineness, read};
use std::collections::BTreeMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, usual: f64| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(usual);
    let bytes = std::fs::read(&args[0])?;
    let start = std::time::Instant::now();
    let solid = read(&args[0], &bytes, Fineness { distance: number(1, 0.004), angle: number(2, 0.25) })?;
    println!("{} ms, {:?}", start.elapsed().as_millis(), solid.warnings);
    let mut all = BTreeMap::new();
    for p in &solid.pieces {
        *all.entry(format!("{:?} {}", p.material.color, p.material.roughness)).or_insert(0) += p.triangles.len();
    }
    for (what, count) in all {
        println!("{count:8} {what}");
    }
    Ok(())
}
