//! What better choices could bring at one place of the router: each board is routed many times with random
//! [hints](ecad_autoroute::hints) at one place only, and the best of them is the most that somebody who knows better could gain there.
//!
//! `chances run LIST SITES SEEDS BOARD...` adds lines to the file LIST: SITES are names of [`SITES`] with commas between, SEEDS is
//! `0-15`. What is there already stays. Four lines on four cores at a time (`CORES`), each router has one core.
//! `chances table LIST [BOARD...]` says what the best of them gains. `chances make BOARD SITE SEED OUT` writes one of them down.
//! `LUCK=n` adds [luck](Site::Luck) of that number to all of them, which shows whether a gain stays when something else changes.

use ecad_autoroute::hints::{Field, Hints};
use ecad_autoroute::wishes::Wishes;
use ecad_autoroute::{Copper, Outcome, route_whole_task, strip, task::Task, with_first_ways};
use ecad_board::Board;
use ecad_compute::Watch;
use ecad_rules::Rules;
use ecad_shape::Places;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Where the random choices are.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
enum Site {
    /// None, the router as it is.
    Base,
    /// Layers are better or worse by up to 0.2 %. Nobody can know such things, so what this gains is luck.
    Luck,
    /// Which net goes first in each round.
    Turn,
    /// For which net room is made first.
    Rescue,
    /// Which of two that want the same place gives way.
    Yields,
    /// What a via costs each net.
    Via,
    /// What a via costs all nets.
    Price,
    /// Which layer is best for a net.
    Layer,
    /// Which places are left to others.
    Places,
    /// All of these at once.
    All,
}

const SITES: [(&str, Site); 10] = [
    ("base", Site::Base), ("luck", Site::Luck), ("turn", Site::Turn), ("rescue", Site::Rescue), ("yields", Site::Yields),
    ("via", Site::Via), ("price", Site::Price), ("layer", Site::Layer), ("places", Site::Places), ("all", Site::All),
];

/// Random numbers that are the same everywhere (splitmix64).
struct Dice(u64);

impl Dice {
    fn new(site: Site, seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (site as u64 + 1).wrapping_mul(0xD6E8_FEB8_6659_FD93))
    }

    /// From 0 to 1.
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }

    fn list(&mut self, count: usize, of: impl Fn(f32) -> f32) -> Vec<f32> {
        (0..count).map(|_| of(self.next())).collect()
    }
}

/// From `1 / most` to `most`, as often above one as below.
fn around_one(most: f32) -> impl Fn(f32) -> f32 {
    move |u| most.powf(2.0 * u - 1.0)
}

fn hints(site: Site, seed: u64, task: &Task) -> Hints {
    let (nets, layers) = (task.nets.len(), task.layers.len());
    let mut dice = Dice::new(site, seed);
    let mut out = Hints::default();
    let is = |s: Site| site == s || site == Site::All;
    if is(Site::Turn) {
        out.turn = dice.list(nets, |u| u);
    }
    if is(Site::Rescue) {
        out.rescue = dice.list(nets, |u| u);
    }
    if is(Site::Yields) {
        out.yields = dice.list(nets, |u| 5.0f32.powf(u));
    }
    if is(Site::Via) {
        out.via = dice.list(nets, around_one(3.0));
    }
    if site == Site::Price {
        out.via = vec![around_one(4.0)(dice.next()); nets];
    }
    let most = match site {
        Site::Luck => 1.002f32,
        Site::Layer | Site::All => 2.5,
        _ => 1.0,
    };
    if most > 1.0 {
        out.layers = (0..nets).map(|_| {
            let list = dice.list(layers, |u| most.powf(u));
            let least = list.iter().copied().fold(f32::INFINITY, f32::min);
            list.iter().map(|l| l / least).collect()
        }).collect();
    }
    if is(Site::Places) {
        /// Squares of so many nanometres, or fewer and larger ones on large boards.
        const SIZE: f64 = 2.5e6;
        let (wide, high) = task.bounds.size();
        let size = SIZE.max(wide.max(high) as f64 / 60.0);
        let [columns, rows] = [wide, high].map(|l| (l as f64 / size).ceil().max(1.0) as usize);
        let dear = dice.list(columns * rows * (layers + 1), |u| (u - 0.5).max(0.0) * 3.0);
        out.places = Some(Field { corner: task.bounds.min.vec(), size, columns, rows, dear });
    }
    out
}

/// The same with a little luck on top.
fn with_luck(mut hints: Hints, luck: &Hints) -> Hints {
    if hints.layers.is_empty() {
        hints.layers = luck.layers.clone();
    } else {
        for (own, luck) in hints.layers.iter_mut().flatten().zip(luck.layers.iter().flatten()) {
            *own *= luck;
        }
    }
    hints
}

/// A board without tracks, and its task.
struct Case {
    board: Board,
    rules: Rules,
    task: Task,
    first: Copper,
}

impl Case {
    fn open(path: &Path) -> Case {
        let mut board = Board::open(path).unwrap();
        strip(&mut board).unwrap();
        let rules = Rules::load(&board, &Places::new(&board));
        let plan = Arc::new(Wishes::of(&board).0.plans(&board, &rules).0.pop().unwrap());
        let task = Task::planned(&board, &rules, &Places::new(&board), plan);
        let (board, task, first) = match with_first_ways(&board, &task, &rules) {
            Some(with) => with,
            None => (board, task, Copper::default()),
        };
        Case { board, rules, task, first }
    }

    fn route(&self, hints: Option<Hints>, watch: &Watch) -> Outcome {
        let mut plan = (*self.task.plan).clone();
        plan.hints = hints.map(Arc::new);
        let task = Task { plan: Arc::new(plan), ..self.task.clone() };
        route_whole_task(task, &self.board, &self.rules, watch, std::env::var("LOG").is_ok())
    }

    fn with(&self, site: Site, seed: u64, luck: Option<u64>) -> Option<Hints> {
        let own = (site != Site::Base).then(|| hints(site, seed, &self.task));
        match luck {
            Some(n) => Some(with_luck(own.unwrap_or_default(), &hints(Site::Luck, n, &self.task))),
            None => own,
        }
    }

    /// Open connections, those that nobody can make, vias, millimetres, and what a person would pay for, as `fewer` counts it.
    fn sizes(&self, out: &Outcome) -> (usize, usize, usize, f64, f64) {
        let price = |l| self.task.layers.iter().position(|o| *o == l).map_or(1.0, |i| self.task.prices[i] as f64);
        let long = |t: &ecad_autoroute::NewTrack| t.a.distance(t.b) / 1e6;
        let track: f64 = out.copper.tracks.iter().map(long).sum();
        let cost = out.copper.tracks.iter().map(|t| long(t) * price(t.layer)).sum::<f64>() + 12.0 * out.copper.vias.len() as f64;
        (out.open.len(), out.open.iter().filter(|o| o.is_impossible()).count(), out.copper.vias.len(), track, cost)
    }
}

fn site(name: &str) -> Site {
    SITES.iter().find(|s| s.0 == name).unwrap_or_else(|| panic!("{name} is none of {:?}", SITES.map(|s| s.0))).1
}

fn lines(list: &Path) -> Vec<Vec<String>> {
    let text = std::fs::read_to_string(list).unwrap_or_default();
    text.lines().map(|l| l.split('\t').map(str::to_owned).collect()).collect()
}

fn run(list: &Path, sites: &str, seeds: &str, boards: &[String]) {
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    let luck = number("LUCK");
    let (from, to) = seeds.split_once('-').map_or((seeds, seeds), |s| s);
    let seeds = from.parse::<u64>().unwrap()..=to.parse().unwrap();
    let done: BTreeSet<[String; 4]> = lines(list).iter().map(|l| [0, 1, 2, 3].map(|i| l[i].clone())).collect();
    let file = Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(list).unwrap());
    let cases: Vec<std::sync::OnceLock<Case>> = boards.iter().map(|_| Default::default()).collect();
    let name = |b: &String| Path::new(b).file_stem().unwrap().to_string_lossy().into_owned();
    let mut jobs = Vec::new();
    // Board by board, so that something can be said early.
    for (i, b) in boards.iter().enumerate() {
        for s in sites.split(',') {
            for seed in seeds.clone().filter(|&n| site(s) != Site::Base || n == *seeds.start()) {
                let seed = if site(s) == Site::Base { 0 } else { seed };
                let key = [name(b), s.to_owned(), seed.to_string(), luck.map_or("-".to_owned(), |l| l.to_string())];
                if !done.contains(&key) {
                    jobs.push((i, site(s), seed, key));
                }
            }
        }
    }
    let next = AtomicUsize::new(0);
    let work = || {
        let own = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        while let Some((i, site, seed, key)) = jobs.get(next.fetch_add(1, Relaxed)) {
            let line = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| own.install(|| {
                let case = cases[*i].get_or_init(|| Case::open(Path::new(&boards[*i])));
                let watch = Watch::default();
                watch.end_in(Duration::from_secs(number("SECONDS").unwrap_or(600)));
                let start = Instant::now();
                let out = case.route(case.with(*site, *seed, luck), &watch);
                let (open, never, vias, track, cost) = case.sizes(&out);
                let state = if watch.is_late() { "late" } else { "ok" };
                format!("{}\t{state}\t{open}\t{never}\t{vias}\t{track:.1}\t{cost:.1}\t{}\t{:.2}\t{}", key.join("\t"), watch.steps(), start.elapsed().as_secs_f64(), out.wanted)
            })));
            match line {
                Ok(line) => writeln!(file.lock().unwrap(), "{line}").unwrap(),
                Err(_) => eprintln!("{key:?} ended with a fault"),
            }
        }
    };
    std::thread::scope(|s| (0..number("CORES").unwrap_or(4)).for_each(|_| drop(s.spawn(work))));
}

/// One line: open, cost, vias, millimetres, steps.
#[derive(Clone, Copy, Debug)]
struct Run {
    open: f64,
    cost: f64,
    vias: f64,
    track: f64,
    steps: f64,
}

impl Run {
    /// Open connections first, then copper.
    fn rank(&self) -> f64 {
        self.open * 1e6 + self.cost
    }
}

fn table(list: &Path, names: &[String]) {
    let mut all: BTreeMap<String, BTreeMap<Site, Vec<Run>>> = BTreeMap::new();
    for l in lines(list).iter().filter(|l| l[3] == "-" && (names.is_empty() || names.contains(&l[0]))) {
        let n = |i: usize| l[i].parse::<f64>().unwrap();
        let run = Run { open: n(5), cost: n(9), vias: n(7), track: n(8), steps: n(10) };
        all.entry(l[0].clone()).or_default().entry(site(&l[1])).or_default().push(run);
    }
    all.retain(|_, sites| sites.contains_key(&Site::Base));
    println!("{} boards. Sums over the boards, against the router as it is. The best is the one with the fewest open, then the least copper.", all.len());
    println!("| Choice | Runs | Open: now | best | mean | Cost: now | best | mean | Better on | Vias: now | best | Track, m: now | best | Steps, millions: now | best | mean |");
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for (name, s) in SITES.iter().filter(|s| s.1 != Site::Base) {
        let boards: Vec<(&Run, &Vec<Run>)> = all.values().filter_map(|b| Some((&b[&Site::Base][0], b.get(s)?))).collect();
        if boards.is_empty() {
            continue;
        }
        let best: Vec<Run> = boards.iter().map(|(b, r)| r.iter().chain([*b]).min_by(|a, b| a.rank().total_cmp(&b.rank())).copied().unwrap()).collect();
        let now = |f: fn(&Run) -> f64| boards.iter().map(|b| f(b.0)).sum::<f64>();
        let top = |f: fn(&Run) -> f64| best.iter().map(f).sum::<f64>();
        let mean = |f: fn(&Run) -> f64| boards.iter().map(|b| b.1.iter().map(f).sum::<f64>() / b.1.len() as f64).sum::<f64>();
        let least = boards.iter().map(|(b, r)| r.iter().chain([*b]).filter(|r| r.rank() <= b.rank() * 1.001).map(|r| r.steps).fold(f64::INFINITY, f64::min)).sum::<f64>();
        let better = boards.iter().zip(&best).filter(|((b, _), t)| t.rank() < b.rank() * 0.999).count();
        let runs = boards.iter().map(|b| b.1.len()).max().unwrap_or(0);
        let percent = |v: f64, of: f64| format!("{:+.1} %", 100.0 * (v / of - 1.0));
        println!(
            "| {name} | {runs} | {} | {} | {:.1} | {:.0} | {} | {} | {better} of {} | {} | {} | {:.2} | {} | {:.0} | {} | {} |",
            now(|r| r.open), top(|r| r.open), mean(|r| r.open), now(|r| r.cost), percent(top(|r| r.cost), now(|r| r.cost)), percent(mean(|r| r.cost), now(|r| r.cost)),
            boards.len(), now(|r| r.vias), top(|r| r.vias), now(|r| r.track) / 1e3, percent(top(|r| r.track), now(|r| r.track)),
            now(|r| r.steps) / 1e6, percent(least, now(|r| r.steps)), percent(mean(|r| r.steps), now(|r| r.steps)),
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match &words[..] {
        ["run", list, sites, seeds, ..] => run(Path::new(list), sites, seeds, &args[4..]),
        ["table", list, ..] => table(Path::new(list), &args[2..]),
        ["make", board, name, seed, out] => {
            let case = Case::open(Path::new(board));
            let found = case.route(case.with(site(name), seed.parse().unwrap(), None), &Watch::default());
            let mut board = case.board.clone();
            found.copper.add_to(&mut board).unwrap();
            println!("{:?}, {} first vias", case.sizes(&found), case.first.vias.len());
            let out = PathBuf::from(out);
            std::fs::write(&out, board.doc.write(Default::default())).unwrap();
            for ext in ["kicad_pro", "kicad_dru"] {
                let _ = std::fs::copy(Path::new(words[1]).with_extension(ext), out.with_extension(ext));
            }
        }
        _ => eprintln!("chances run LIST SITES SEEDS BOARD..., table LIST [BOARD...], or make BOARD SITE SEED OUT"),
    }
}
