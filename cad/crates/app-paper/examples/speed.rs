//! How long everything takes: `cargo run --release --example speed`. On four cores: `taskset -c 0-3 target/release/examples/speed`.
#[path = "../tests/common/mod.rs"]
mod common;
use app_paper::*;
use common::*;
use std::time::{Duration, Instant};

/// The best of a few runs.
fn best<T>(mut f: impl FnMut() -> T) -> Duration { (0..3).map(|_| { let t = Instant::now(); std::hint::black_box(f()); t.elapsed() }).min().unwrap() }
fn ms(d: Duration) -> String { format!("{:8.1}", d.as_secs_f64() * 1e3) }

fn main() {
    println!("{} cores, times in milliseconds\n", std::thread::available_parallelism().map_or(1, |n| n.get()));
    println!("{:<28}{:>10}{:>8}  {:>8}{:>8}{:>8}{:>8}{:>8}{:>8}", "solid", "triangles", "edges", "ready", "above", "front", "at angle", "cut", "shaded");
    let far = f64::INFINITY;
    for (name, b) in [("plate with pockets", plate()), ("shaft", shaft()), ("plate, 20 × 20 holes", sieve(20, 32)), ("plate, 50 × 50 holes", sieve(50, 8)), ("the same, finer", sieve(50, 32)), ("wavy face", hill(220))] {
        let all = std::slice::from_ref(&b);
        let ready = best(|| Solids::new(all));
        let view = |l: Look| first(all, |s| { s.view(&l, How::default()); });
        let mid = -Solids::new(all).bounds().center().y;
        let cut = first(all, |s| { s.section(&Look::FRONT, v2(1.0, 0.0), &[Slice { from: -far, to: far, near: mid }], How::default()); });
        let mut sheet = Sheet::new(Paper::A3, false);
        let v = sheet.add(What::From(Look::iso()), v2(200.0, 150.0));
        sheet.view_mut(v).unwrap().hidden = false;
        let plain = first(all, |s| { sheet.draw(s); });
        sheet.view_mut(v).unwrap().shade = true;
        let shade = first(all, |s| { sheet.draw(s); }).saturating_sub(plain);
        println!("{name:<28}{:>10}{:>8}  {}{}{}{}{}{}", b.tri.len(), b.edges.len(), ms(ready), ms(view(Look::ABOVE)), ms(view(Look::FRONT)), ms(view(Look::iso())), ms(cut), ms(shade));
    }
    println!("\n{:<28}{:>8}{:>8}{:>10}{:>8}{:>8}{:>8}{:>8}", "sheet", "views", "sizes", "proposed", "drawn", "pdf", "svg", "dxf");
    for (name, b) in [("plate with pockets", plate()), ("shaft", shaft()), ("angle bracket", bracket()), ("drilled block", drilled())] {
        let s = Solids::new(std::slice::from_ref(&b));
        let propose = best(|| Sheet::propose(&s, &Wish::default()));
        let sheet = Sheet::propose(&s, &Wish::default());
        let d = sheet.draw(&s);
        println!("{name:<28}{:>8}{:>8}  {}{}{}{}{}", sheet.views.len(), sheet.sizes.len(), ms(propose), ms(best(|| sheet.draw(&s))), ms(best(|| d.pdf())), ms(best(|| d.svg())), ms(best(|| d.dxf())));
    }
}

/// The best time of something done to bodies that nobody has looked at yet: views are kept, so the second time would cost nothing.
fn first(all: &[Body], f: impl Fn(&Solids)) -> Duration { (0..3).map(|_| { let s = Solids::new(all); let t = Instant::now(); f(&s); t.elapsed() }).min().unwrap() }
