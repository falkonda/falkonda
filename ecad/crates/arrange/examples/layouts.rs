//! How much better the placement could be if somebody knew more: places the parts of finished boards many times, within their edge and
//! with their connectors where they are, routes each layout, and compares.
//!
//! `layouts run LIST EFFORTS SEEDS BOARD...` adds lines to LIST, EFFORTS are such as `1,4` (how long to search, 0 is the board as people
//! placed it) and SEEDS such as `1-16`. What is there already stays. Each layout has one core.
//! `layouts table LIST` says what the best layout of many brings, whether the estimate that the search goes by finds it, and what a
//! longer search brings.

use ecad_arrange::review::review;
use ecad_arrange::{Options, arrange};
use ecad_autoroute::wishes::Wishes;
use ecad_autoroute::{route_as_wished, strip};
use ecad_board::Board;
use ecad_compute::{Choice, Compute, Watch};
use ecad_congest::Weights;
use ecad_roles::Roles;
use ecad_rules::Rules;
use ecad_shape::Places;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

fn lines(list: &Path) -> Vec<Vec<String>> {
    let text = std::fs::read_to_string(list).unwrap_or_default();
    text.lines().map(|l| l.split('\t').map(str::to_owned).collect()).collect()
}

/// What the estimate says of a layout, and what comes out once it is routed.
fn one(board: &Board, effort: f64, seed: u64) -> String {
    let compute = Compute::new(Choice { cores: std::num::NonZero::new(1), ..Choice::default() });
    let start = Instant::now();
    let roles = Roles::of(board);
    let mut placed = board.clone();
    let estimate = if effort > 0.0 {
        let options = Options { count: 1, seed, effort, ..Options::default() };
        let found = compute.pool.install(|| arrange(board, roles.clone(), &options, &|_| true));
        let Some(best) = found.first() else { return "nothing moves".into() };
        placed.edit("Place", |e| best.apply(e)).unwrap();
        let r = &best.report;
        [r.length, r.crossings, r.vias, r.overflow, r.extra, r.wires, r.pulls, best.no_room.len() as f64]
    } else {
        [0.0; 8]
    };
    let searched = start.elapsed().as_secs_f64();
    let rules = Rules::load(&placed, &Places::new(&placed));
    let wishes = Wishes { no_ground_vias: true, ..Wishes::of(&placed).0 };
    let watch = Watch::default();
    watch.end_in(Duration::from_secs(300));
    let out = route_as_wished(&placed, &rules, &wishes, &compute, &watch);
    let points = review(&placed, roles).points();
    let estimate = estimate.map(|e| format!("{e:.1}")).join("\t");
    let state = if watch.is_late() { "late" } else { "ok" };
    format!("{estimate}\t{state}\t{}\t{}\t{:.1}\t{}\t{points:.2}\t{searched:.1}\t{:.1}", out.open.len(), out.copper.vias.len(), out.copper.length(), watch.steps(), start.elapsed().as_secs_f64() - searched)
}

fn run(list: &Path, efforts: &str, seeds: &str, boards: &[String]) {
    let (from, to) = seeds.split_once('-').unwrap_or((seeds, seeds));
    let seeds = from.parse::<u64>().unwrap()..=to.parse().unwrap();
    let done: BTreeSet<[String; 3]> = lines(list).iter().map(|l| [0, 1, 2].map(|i| l[i].clone())).collect();
    let file = Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(list).unwrap());
    let cases: Vec<OnceLock<Board>> = boards.iter().map(|_| OnceLock::new()).collect();
    let mut jobs = Vec::new();
    for (i, b) in boards.iter().enumerate() {
        let name = Path::new(b).file_stem().unwrap().to_string_lossy().into_owned();
        for e in efforts.split(',') {
            let effort: f64 = e.parse().unwrap();
            for seed in seeds.clone().take(if effort == 0.0 { 1 } else { usize::MAX }) {
                let key = [name.clone(), e.to_owned(), seed.to_string()];
                if !done.contains(&key) {
                    jobs.push((i, effort, seed, key));
                }
            }
        }
    }
    let next = AtomicUsize::new(0);
    let work = || while let Some((i, effort, seed, key)) = jobs.get(next.fetch_add(1, Relaxed)) {
        let line = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let board = cases[*i].get_or_init(|| {
                let mut board = Board::open(Path::new(&boards[*i])).unwrap();
                strip(&mut board).unwrap();
                board
            });
            one(board, *effort, *seed)
        }));
        match line {
            Ok(line) => writeln!(file.lock().unwrap(), "{}\t{line}", key.join("\t")).unwrap(),
            Err(_) => eprintln!("{key:?} ended with a fault"),
        }
    };
    let cores = std::env::var("CORES").ok().and_then(|c| c.parse().ok()).unwrap_or(4);
    std::thread::scope(|s| (0..cores).for_each(|_| drop(s.spawn(work))));
}

/// What was estimated and what came out, both without open connections in the first place and then in millimetres.
#[derive(Clone, Copy)]
struct Layout {
    guess: f64,
    open: f64,
    cost: f64,
    vias: f64,
    track: f64,
}

impl Layout {
    fn rank(&self) -> f64 {
        self.open * 1e6 + self.cost
    }
}

/// How well one order tells the other, from -1 to 1 (Spearman).
fn order(a: &[f64], b: &[f64]) -> f64 {
    let places = |v: &[f64]| v.iter().map(|x| v.iter().map(|y| if y < x { 1.0 } else if y == x { 0.5 } else { 0.0 }).sum::<f64>()).collect::<Vec<f64>>();
    let (a, b) = (places(a), places(b));
    let mean = a.iter().sum::<f64>() / a.len() as f64;
    let of = |p: &[f64], q: &[f64]| p.iter().zip(q).map(|(x, y)| (x - mean) * (y - mean)).sum::<f64>();
    of(&a, &b) / (of(&a, &a) * of(&b, &b)).sqrt().max(1e-9)
}

fn table(list: &Path) {
    let via = Weights::default().via;
    let mut all: BTreeMap<String, BTreeMap<String, Vec<(u64, Layout)>>> = BTreeMap::new();
    for l in lines(list).iter().filter(|l| l.len() > 12) {
        let n = |i: usize| l[i].parse::<f64>().unwrap();
        let own = n(7) + n(9);
        let layout = Layout { guess: n(8) + n(9), open: n(12), cost: n(14) + via * n(13) + own, vias: n(13), track: n(14) };
        all.entry(l[0].clone()).or_default().entry(l[1].clone()).or_default().push((l[2].parse().unwrap(), layout));
    }
    let least = |v: &[Layout], by: fn(&Layout) -> f64| *v.iter().min_by(|a, b| by(a).total_cmp(&by(b))).unwrap();
    let mean = |v: &[Layout], of: fn(&Layout) -> f64| v.iter().map(of).sum::<f64>() / v.len() as f64;
    println!("Three layouts are what the program routes today. Costs are millimetres of track, with {via} for a via, and what fast signals and helpers at their pins count more.");
    println!("| Board | Layouts | One | Three, routed | Best guess of all | Best of all | Guess tells the order | Open: three | Open: best | Longer search: one | Its guess |");
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    let mut sums: Vec<[f64; 6]> = Vec::new();
    for (name, efforts) in &all {
        let Some(usual) = efforts.get("1") else { continue };
        let v: Vec<Layout> = usual.iter().map(|l| l.1).collect();
        // Every three of them could have been the three.
        let threes: Vec<Layout> = v.chunks_exact(3).map(|c| least(c, Layout::rank)).collect();
        if threes.is_empty() {
            continue;
        }
        let (one, three, guess, best) = (mean(&v, |l| l.cost), mean(&threes, |l| l.cost), least(&v, |l| l.guess), least(&v, Layout::rank));
        let told = order(&v.iter().map(|l| l.guess).collect::<Vec<_>>(), &v.iter().map(Layout::rank).collect::<Vec<_>>());
        let long: Option<Vec<Layout>> = efforts.iter().filter(|e| e.0 != "1" && e.0 != "0").max_by_key(|e| e.0.parse::<u32>().unwrap_or(0)).map(|e| e.1.iter().map(|l| l.1).collect());
        let (longer, its) = long.map_or((f64::NAN, f64::NAN), |l| (mean(&l, |l| l.cost) / one, mean(&l, |l| l.guess) / mean(&v, |l| l.guess)));
        let percent = |x: f64| format!("{:+.1} %", 100.0 * (x - 1.0));
        println!(
            "| {name} | {} | {one:.0} | {} | {} | {} | {told:.2} | {:.1} | {} | {} | {} |",
            v.len(), percent(three / one), percent(guess.cost / one), percent(best.cost / one), mean(&threes, |l| l.open), best.open, percent(longer), percent(its)
        );
        sums.push([three / one, guess.cost / one, best.cost / one, told, longer, its]);
    }
    let of = |i: usize| {
        let v: Vec<f64> = sums.iter().map(|s| s[i]).filter(|v| v.is_finite()).collect();
        v.iter().sum::<f64>() / v.len().max(1) as f64
    };
    println!("Mean over {} boards against one layout: three routed {:.3}, best guess {:.3}, best of all {:.3}; the guess tells the order {:.2}; longer search {:.3}, its guess {:.3}", sums.len(), of(0), of(1), of(2), of(3), of(4), of(5));
    let people: Vec<(Layout, Layout)> = all.values().filter_map(|e| Some((e.get("0")?[0].1, least(&e.get("1")?.iter().map(|l| l.1).collect::<Vec<_>>(), Layout::rank)))).collect();
    let sum = |of: fn(&Layout) -> f64, ours: bool| people.iter().map(|p| of(if ours { &p.1 } else { &p.0 })).sum::<f64>();
    println!("People placed {} of them: track {:.0} mm and {} vias, the best of ours {:.0} mm and {}", people.len(), sum(|l| l.track, false), sum(|l| l.vias, false), sum(|l| l.track, true), sum(|l| l.vias, true));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match &args[..] {
        [what, list, efforts, seeds, boards @ ..] if what == "run" => run(Path::new(list), efforts, seeds, boards),
        [what, list] if what == "table" => table(Path::new(list)),
        _ => eprintln!("layouts run LIST EFFORTS SEEDS BOARD..., or layouts table LIST"),
    }
}
