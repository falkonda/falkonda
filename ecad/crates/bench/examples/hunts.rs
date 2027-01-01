//! How good the search for faults is: hides faults in boards by chance and lets `Hunt` look for them.
//!
//! `cargo run --release -p ecad-bench --example hunts -- [-n 20] [-m 8] [-s SEED] [-v] BOARD...`

use ecad_bench::{Hunt, Settings, Slip, Wrong};
use ecad_board::Board;
use std::path::Path;
use std::time::Instant;

/// What came out of some searches.
#[derive(Default, Clone, Copy)]
struct Sum {
    all: usize,
    /// By the place of the real one: first, among three, and among the first three places to look.
    first: usize,
    three: usize,
    part: usize,
    /// The part that most is at is the right one.
    at: usize,
    /// Without those that a meter can only see at the joint itself.
    seen: usize,
    seen_three: usize,
    /// Measurements until one was told as found, and how often it was the right one.
    found: usize,
    right: usize,
    took: usize,
}

impl Sum {
    fn add(&mut self, o: &Sum) {
        for (a, b) in [
            (&mut self.all, o.all), (&mut self.first, o.first), (&mut self.three, o.three), (&mut self.part, o.part), (&mut self.at, o.at), (&mut self.seen, o.seen),
            (&mut self.seen_three, o.seen_three), (&mut self.found, o.found), (&mut self.right, o.right), (&mut self.took, o.took),
        ] {
            *a += b;
        }
    }

    fn says(&self) -> String {
        let of = |a: usize, b: usize| format!("{a}/{b}");
        format!("first three {:>8}  first {:>8}  place {:>8}  at {:>8}  seen {:>8}  told {:>8}  after {:.1}", of(self.three, self.all), of(self.first, self.all), of(self.part, self.all), of(self.at, self.all),
            of(self.seen_three, self.seen), of(self.right, self.found), self.took as f64 / self.found.max(1) as f64)
    }
}

fn kind(wrong: Wrong) -> &'static str {
    match wrong {
        Wrong::Open(_) => "open part",
        Wrong::Joint(_) => "open joint",
        Wrong::Joined(..) => "joined",
        Wrong::Turned(_) => "turned",
        Wrong::Value(_) | Wrong::Swapped(..) => "value",
        Wrong::Dead(_) => "dead",
        Wrong::Nothing => "nothing",
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut count, mut most, mut seed, mut is_loud) = (20, 8, 1, false);
    let mut boards = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let number = || args.get(i + 1).and_then(|a| a.parse::<usize>().ok()).expect("a number");
        match &*args[i] {
            "-n" => { count = number(); i += 1 }
            "-m" => { most = number(); i += 1 }
            "-s" => { seed = number(); i += 1 }
            "-v" => is_loud = true,
            a => boards.push(a.to_owned()),
        }
        i += 1;
    }
    let slips: [(&str, usize, &[Option<Slip>]); 6] = [
        ("told what fails", most, &[None]),
        ("told nothing", most, &[None]),
        ("one 5 % off", most, &[Some(Slip::Off(0, 0.05)), Some(Slip::Off(2, -0.05))]),
        ("one wrong", most, &[Some(Slip::Wrong(0)), Some(Slip::Wrong(1)), Some(Slip::Wrong(3))]),
        ("one wrong, 4 more", most + 4, &[Some(Slip::Wrong(0)), Some(Slip::Wrong(1)), Some(Slip::Wrong(3))]),
        ("4 more", most + 4, &[None]),
    ];
    let mut sums = [Sum::default(); 6];
    let mut kinds: std::collections::BTreeMap<&str, Sum> = Default::default();
    for path in &boards {
        let name = Path::new(path).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let Ok(board) = Board::open(Path::new(path)) else { println!("{name}: not read"); continue };
        let design = ecad_bench::drawn_beside(&board, Path::new(path));
        let start = Instant::now();
        let hunt = match Hunt::of(board.clone(), design.as_ref(), &Settings::default(), &|_, _| true) {
            Ok(h) => h,
            Err(e) => { println!("{name}: {e}"); continue }
        };
        let took = start.elapsed().as_secs_f64();
        let start = Instant::now();
        let first = hunt.judge(&[], &[], &[]);
        let thinks = start.elapsed().as_secs_f64();
        println!("{name}: {} parts, {} faults ({} unseen, {} left out), {} places, {took:.1} s, then {thinks:.2} s a step{}", board.footprints.len(), hunt.entries.len(),
            hunt.entries.iter().filter(|e| e.is_unseen).count(), hunt.left_out, hunt.places.len(), if hunt.is_cold { ", mains" } else { "" });
        if is_loud {
            println!("   starts at {:?}", first.next.map(|n| &hunt.places[n].title));
        }
        let hidden = match hunt.hide(&board, design.as_ref(), &Settings::default(), count, seed as u64) {
            Ok(h) => h,
            Err(e) => { println!("   {e}"); continue }
        };
        for (k, (_, most, slips)) in slips.iter().enumerate() {
            let mut sum = Sum::default();
            for h in &hidden {
                for slip in *slips {
                    let seen: Vec<_> = h.seen.into_iter().filter(|_| k != 1).collect();
                    let all = hunt.seek(h, &seen, *most, *slip);
                    let end = all.last().expect("one at least");
                    let place = end.suspects.iter().position(|s| s.entry == h.entry);
                    let own = &hunt.entries[h.entry];
                    let named = end.lines.iter().take(3).any(|l| l.entries.contains(&h.entry));
                    let found = all.iter().position(|o| o.is_found);
                    let is_right = found.is_some_and(|f| all[f].lines[0].entries.contains(&h.entry));
                    let one = Sum {
                        all: 1, first: usize::from(place == Some(0)), three: usize::from(place.is_some_and(|p| p < 3)), part: usize::from(named),
                        at: usize::from(end.parts.first().is_some_and(|p| own.parts.iter().take(2).any(|o| o == &p.0))),
                        seen: usize::from(!own.is_unseen), seen_three: usize::from(!own.is_unseen && place.is_some_and(|p| p < 3)),
                        found: usize::from(found.is_some()), right: usize::from(is_right), took: found.unwrap_or(0),
                    };
                    sum.add(&one);
                    if k == 0 {
                        kinds.entry(kind(own.wrong)).or_default().add(&one);
                        if is_loud && place.is_none_or(|p| p > 2) {
                            println!("   MISSED {}{} {} (place {place:?}, sees {:?})", own.says, if own.is_unseen { " [unseen]" } else { "" }, h.more, h.seen);
                            let mut read = Vec::new();
                            for o in &all {
                                let Some(n) = o.next.filter(|_| read.len() < *most) else { break };
                                let v = h.read(&hunt, n, read.len(), None);
                                println!("      {} = {v:.4}, good {:?}, with it {:?}", hunt.places[n].title, hunt.range(n), hunt.range_with(n, h.entry, &seen, &read));
                                read.push((n, v));
                            }
                            for s in end.suspects.iter().take(3) {
                                println!("      {:.3} {}", s.share, hunt.entries[s.entry].says);
                            }
                        }
                    }
                }
            }
            println!("   {:<18} {}", slips_name(k), sum.says());
            sums[k].add(&sum);
        }
    }
    println!("ALL");
    for (k, sum) in sums.iter().enumerate() {
        println!("   {:<18} {}", slips_name(k), sum.says());
    }
    for (kind, sum) in kinds {
        println!("   {kind:<18} {}", sum.says());
    }
}

fn slips_name(k: usize) -> &'static str {
    ["told what fails", "told nothing", "one 5 % off", "one wrong", "one wrong, 4 more", "4 more"][k]
}
