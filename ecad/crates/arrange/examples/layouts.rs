//! How much better the placement could be if somebody knew more: places the parts of finished boards many times, within their edge and
//! with their connectors where they are, routes each layout, and compares.
//!
//! `layouts run LIST EFFORTS SEEDS BOARD...` adds lines to LIST, EFFORTS are such as `1,4` (how long to search, 0 is the board as people
//! placed it) and SEEDS such as `1-16`. What is there already stays. Each layout has one core.
//! `layouts whole FOLDER BOARD...` places and routes boards as the program does and saves them there, with their projects, for KiCad's check.
//! `layouts table LIST` says what the best layout of many brings, whether the estimate that the search goes by finds it, and what a
//! longer search brings. `layouts judge LIST` teaches a judge with all boards but one, and sees if it picks better layouts of that one.

use ecad_arrange::review::review;
use ecad_arrange::{Options, arrange, place_and_route};
use ecad_autoroute::wishes::Wishes;
use ecad_autoroute::{route_as_wished, strip};
use ecad_board::Board;
use ecad_compute::{Choice, Compute, Watch};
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

/// All as the program does it, one board after the other with all cores (`CORES`): open, vias, track, points, area, seconds, and `late` if
/// it had no end after so many `SECONDS`.
fn whole(folder: &Path, boards: &[String]) {
    let limit = std::env::var("SECONDS").ok().and_then(|c| c.parse().ok()).unwrap_or(60);
    let cores = std::env::var("CORES").ok().and_then(|c| c.parse().ok());
    let compute = Compute::new(Choice { cores, ..Choice::default() });
    for path in boards.iter().map(Path::new) {
        let name = path.file_stem().unwrap().to_string_lossy();
        let own = folder.join(&*name);
        if own.join("done.tsv").exists() {
            continue;
        }
        let mut board = Board::open(path).unwrap();
        strip(&mut board).unwrap();
        let start = Instant::now();
        let watch = Watch::default();
        watch.end_in(Duration::from_secs(limit));
        let found = place_and_route(&board, &Roles::of(&board), &Options::default(), &compute, &watch).unwrap();
        let Some(best) = found.first() else {
            println!("{name}\tnothing moves");
            continue;
        };
        let seconds = start.elapsed().as_secs_f64();
        let copper = &best.routed.copper;
        let line = format!("{name}\t{}\t{}\t{:.1}\t{:.2}\t{:.0}\t{seconds:.1}\t{}", best.left(), copper.vias.len(), copper.length(), review(best.placed(), Roles::of(best.placed())).points(), best.proposal.outline.as_ref().map_or(0.0, |o| o.area()), if watch.is_late() { "late" } else { "ok" });
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join(path.file_name().unwrap()), best.finished().unwrap().doc.write(Default::default())).unwrap();
        for end in ["kicad_pro", "kicad_dru"] {
            let from = path.with_extension(end);
            if from.exists() {
                std::fs::copy(&from, own.join(from.file_name().unwrap())).unwrap();
            }
        }
        std::fs::write(own.join("done.tsv"), format!("{line}\n")).unwrap();
        println!("{line}");
    }
}

/// What was estimated and what came out: `cost` is what the program compares layouts by, see `Trial::worth`.
#[derive(Clone, Copy)]
struct Layout {
    guess: f64,
    /// The parts of the estimate: track, crossings, vias, track without room, fast signals, pulls.
    parts: [f64; 6],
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

type All = BTreeMap<String, BTreeMap<String, Vec<(u64, Layout)>>>;

fn layouts(list: &Path) -> All {
    let via = 3.0;
    let mut all = All::new();
    for l in lines(list).iter().filter(|l| l.len() > 12) {
        let n = |i: usize| l[i].parse::<f64>().unwrap();
        let (own, habits) = (n(7) + n(9), 1.0 + 0.1 * (10.0 - n(16)));
        // Habits can be told before a board is routed, so the guess has them too.
        let layout = Layout { guess: (n(8) + n(9)) * habits, parts: [n(3), n(4), n(5), n(6), n(7), n(9)].map(|p| p * habits), open: n(12), cost: (n(14) + via * n(13) + own) * habits, vias: n(13), track: n(14) };
        all.entry(l[0].clone()).or_default().entry(l[1].clone()).or_default().push((l[2].parse().unwrap(), layout));
    }
    // They come in the order in which cores were done.
    all.values_mut().flat_map(BTreeMap::values_mut).for_each(|v| v.sort_by_key(|l| l.0));
    all
}

/// The numbers that tell best what comes out, by least squares with a small price for large ones.
fn learned(rows: &[([f64; 6], f64)]) -> [f64; 6] {
    let mut m = [[0.0; 7]; 6];
    for (x, y) in rows {
        for i in 0..6 {
            (0..6).for_each(|j| m[i][j] += x[i] * x[j]);
            m[i][6] += x[i] * y;
        }
    }
    let most = (0..6).map(|i| m[i][i]).fold(0.0, f64::max);
    (0..6).for_each(|i| m[i][i] += 1e-3 * most);
    for i in 0..6 {
        let by = m[i][i];
        (0..7).for_each(|j| m[i][j] /= by);
        for k in (0..6).filter(|&k| k != i) {
            let times = m[k][i];
            (0..7).for_each(|j| m[k][j] -= times * m[i][j]);
        }
    }
    std::array::from_fn(|i| m[i][6])
}

/// Whether a judge that has learned from the other boards finds better layouts than the estimate does.
fn judge(list: &Path) {
    let all = layouts(list);
    let boards: Vec<(&String, Vec<Layout>)> = all.iter().filter_map(|(n, e)| Some((n, e.get("1")?.iter().map(|l| l.1).collect::<Vec<_>>()))).filter(|b| b.1.len() >= 6).collect();
    // Against the mean of the board, in parts of what it costs.
    let rows = |v: &[Layout]| -> Vec<([f64; 6], f64)> {
        let count = v.len() as f64;
        let mean = v.iter().map(|l| l.cost).sum::<f64>() / count;
        let means: [f64; 6] = std::array::from_fn(|i| v.iter().map(|l| l.parts[i]).sum::<f64>() / count);
        v.iter().map(|l| (std::array::from_fn(|i| (l.parts[i] - means[i]) / mean), l.rank().min(mean * 1.5) / mean - 1.0)).collect()
    };
    let mut sums = [0.0; 7];
    // For so many layouts and so many of them routed: by the estimate and by the judge.
    const COUNTS: [usize; 4] = [3, 6, 12, 24];
    let mut curve = [[[0.0; 2]; 4]; 4];
    for (i, (name, v)) in boards.iter().enumerate() {
        let others: Vec<_> = boards.iter().enumerate().filter(|b| b.0 != i).flat_map(|b| rows(&b.1.1)).collect();
        let by = learned(&others);
        let says: Vec<f64> = rows(v).iter().map(|r| r.0.iter().zip(by).map(|(x, b)| x * b).sum()).collect();
        let guess: Vec<f64> = v.iter().map(|l| l.guess).collect();
        let ranks: Vec<f64> = v.iter().map(Layout::rank).collect();
        let mean = v.iter().map(|l| l.cost).sum::<f64>() / v.len() as f64;
        // The best of so many that this order puts first.
        let picked = |by: &[f64], count: usize| {
            let mut order: Vec<usize> = (0..v.len()).collect();
            order.sort_by(|&a, &b| by[a].total_cmp(&by[b]));
            order[..count].iter().map(|&i| v[i]).min_by(|a, b| a.rank().total_cmp(&b.rank())).unwrap().cost / mean
        };
        for (a, &many) in COUNTS.iter().enumerate() {
            for (b, &routed) in COUNTS.iter().enumerate().filter(|c| *c.1 <= many) {
                for (c, by) in [&guess, &says].into_iter().enumerate() {
                    let groups: Vec<Vec<usize>> = (0..v.len()).collect::<Vec<_>>().chunks(many).map(<[usize]>::to_vec).collect();
                    let best = |group: &Vec<usize>| {
                        let mut group = group.clone();
                        group.sort_by(|&a, &b| by[a].total_cmp(&by[b]));
                        group.iter().take(routed).map(|&i| v[i]).min_by(|a, b| a.rank().total_cmp(&b.rank())).unwrap().cost / mean
                    };
                    curve[a][b][c] += groups.iter().map(best).sum::<f64>() / groups.len() as f64 / boards.len() as f64;
                }
            }
        }
        let now = [order(&guess, &ranks), order(&says, &ranks), picked(&guess, 1), picked(&says, 1), picked(&guess, 3), picked(&says, 3), picked(&ranks, 1)];
        println!("{name}: {}", now.map(|n| format!("{n:.3}")).join(" "));
        now.iter().zip(&mut sums).for_each(|(n, s)| *s += n / boards.len() as f64);
    }
    println!("Mean of {} boards, against their mean layout. Order told by the estimate {:.2}, by the learned judge {:.2}. First one: {:.3} and {:.3}. Best of the first three: {:.3} and {:.3}. Best of all: {:.3}", boards.len(), sums[0], sums[1], sums[2], sums[3], sums[4], sums[5], sums[6]);
    println!("| Layouts searched | {} |\n| --- | --- | --- | --- | --- |", COUNTS.map(|c| format!("{c} routed, estimate / judge")).join(" | "));
    for (a, many) in COUNTS.iter().enumerate() {
        println!("| {many} | {} |", (0..4).map(|b| if b <= a { format!("{:.3} / {:.3}", curve[a][b][0], curve[a][b][1]) } else { String::new() }).collect::<Vec<_>>().join(" | "));
    }
    println!("What it learned from all boards for a millimetre of track, a crossing, a via, a millimetre without room, a millimetre of fast signals and of pulls: {:.2?}", learned(&boards.iter().flat_map(|b| rows(&b.1)).collect::<Vec<_>>()));
}

fn table(list: &Path) {
    let via = 3.0;
    let all = layouts(list);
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
        [what, list] if what == "judge" => judge(Path::new(list)),
        [what, folder, boards @ ..] if what == "whole" => whole(Path::new(folder), boards),
        _ => eprintln!("layouts run LIST EFFORTS SEEDS BOARD..., layouts table LIST, or layouts judge LIST"),
    }
}
