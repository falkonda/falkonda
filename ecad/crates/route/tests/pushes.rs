//! Drags tracks about on real boards, so that they push others, and looks at what becomes of round
//! corners. Boards with round corners come from `curves.rs`.
//!
//! `ROUTE_BOARDS` is a list of files, `ROUTE_DRAGS` how many drags per board. `ROUTE_CHECK` runs the
//! design checks after each, `ROUTE_SHOW` lists those that made something worse.

use ecad_board::{Board, Layer, LayerSet, Track};
use ecad_drc::Kind;
use ecad_geom::{Vec2, pt};
use ecad_route::{Copper, Mode, Place, Pointer, Router, Settings, Spot};
use ecad_rules::Rules;
use ecad_shape::Places;
use std::path::Path;
use std::time::{Duration, Instant};

const MM: f64 = 1e6;

/// Numbers that look random, but are the same each time.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

/// Things that are too close or loose.
fn faults(board: &Board) -> Vec<String> {
    let kinds = [
        Kind::Clearance,
        Kind::ShortingItems,
        Kind::TracksCrossing,
        Kind::HoleClearance,
        Kind::CopperEdgeClearance,
        Kind::TrackDangling,
    ];
    let mut board = board.clone();
    board.zones.clear();
    ecad_drc::check(board, true).findings.iter().filter(|f| kinds.contains(&f.kind)).map(|f| format!("{:?} {}", f.at, f.message.english().to_owned())).collect()
}

#[derive(Default, Debug)]
struct Sums {
    drags: usize,
    /// Moves after which the track is where the pointer is.
    there: usize,
    moves: usize,
    pushed: usize,
    /// Tracks that went away and came: arcs, and straight ones shorter than half their width.
    arcs: [usize; 2],
    splinters: [usize; 2],
    worse: usize,
}

#[test]
#[ignore = "needs boards"]
fn pushes_round_corners() {
    let files = std::env::var("ROUTE_BOARDS").expect("ROUTE_BOARDS lists boards");
    let drags = std::env::var("ROUTE_DRAGS").map_or(40, |d| d.parse().unwrap());
    let checks = std::env::var_os("ROUTE_CHECK").is_some();
    let mut times: Vec<Duration> = Vec::new();
    let mut all = Sums::default();
    for file in files.lines().filter(|l| !l.is_empty()) {
        let board = Board::open(Path::new(file)).unwrap();
        let rules = Rules::load(&board, &Places::new(&board));
        let places = Places::with_rules(&board, &rules);
        let mut dice = Dice(0x2545_f491_4f6c_dd1d);
        let good = |t: &Track| t.mid.is_none() && t.start.distance(t.end) > MM && !t.locked;
        let mut good: Vec<usize> =
            (0..board.tracks.len()).filter(|&i| good(&board.tracks[i])).collect();
        // The same ones on a board with round corners and on one without.
        good.sort_by_key(|&i| {
            let (a, b) = (board.tracks[i].start, board.tracks[i].end);
            ((a.x + b.x) / 100_000, (a.y + b.y) / 100_000)
        });
        let before = if checks { faults(&board) } else { Vec::new() };
        let mut own: Vec<Duration> = Vec::new();
        let mut sums = Sums::default();
        for _ in 0..drags {
            let i = good[dice.below(good.len())];
            let track = &board.tracks[i];
            let far = (0.3 + dice.below(1700) as f64 / 1000.0) * if dice.below(2) == 0 { -1.0 } else { 1.0 };
            let settings = Settings { mode: Mode::Shove, ..Settings::default() };
            let mut router = Router::new(rules.on(&board, &places), settings);
            let v = track.end.vec() - track.start.vec();
            let at = (track.start.vec() + v.scaled(0.5)).round();
            let shown = LayerSet::ALL_COPPER;
            let pointer = Pointer { at, reach: 0, grid: None, snaps: true, layer: Layer::F_CU, shown };
            let Some(start) = router.spot_on(Place::Track(i as u32), &pointer) else { continue };
            if !router.start_drag(start, false) {
                continue;
            }
            sums.drags += 1;
            let across = Vec2::new(-v.y, v.x).scaled(far * MM / v.length());
            let steps = (far.abs() / 0.05).ceil() as usize;
            for step in 1..=steps {
                let by = across.scaled(step as f64 / steps as f64).round();
                let clock = Instant::now();
                sums.there += usize::from(router.go_to(Spot::from(start.at + pt(by.x, by.y))));
                sums.moves += 1;
                own.push(clock.elapsed());
            }
            let Some(changes) = router.finish(false) else { continue };
            let mut count = |t: &Track, k: usize| {
                let is_short = t.start.distance(t.end) < f64::from(t.width) / 2.0;
                sums.arcs[k] += usize::from(t.mid.is_some());
                sums.splinters[k] += usize::from(t.mid.is_none() && is_short);
                sums.pushed += usize::from(k == 1 && t.net != track.net);
            };
            for place in changes.hidden() {
                if let Place::Track(t) = place {
                    count(&board.tracks[t as usize], 0);
                }
            }
            for copper in changes.shown() {
                if let Copper::Track(t) = copper {
                    count(t, 1);
                }
            }
            if checks {
                let mut changed = board.clone();
                changed.edit("Drag", |e| changes.apply(e).map(|_| ())).unwrap();
                let after = faults(&changed);
                if after.len() > before.len() {
                    sums.worse += 1;
                    if let Some(dir) = std::env::var_os("ROUTE_SAVE") {
                        let to = Path::new(&dir).join(format!("worse-{}.kicad_pcb", sums.drags));
                        std::fs::write(&to, changed.doc.write(Default::default())).unwrap();
                    }
                    if std::env::var_os("ROUTE_SHOW").is_some() {
                        println!("  {:?} on {} by {far:.2}, net {:?}:", start.at, track.layer.name(), track.net);
                        after.iter().filter(|f| !before.contains(f)).for_each(|f| println!("    {f}"));
                    }
                }
            }
        }
        own.sort_unstable();
        let part = |own: &[Duration], p: usize| own.get(own.len() * p / 100).copied().unwrap_or_default();
        println!(
            "{}: {sums:?}, half {:.2?}, 9 in 10 {:.2?}, all {:.2?}",
            Path::new(file).file_stem().unwrap().to_string_lossy(),
            part(&own, 50),
            part(&own, 90),
            own.iter().sum::<Duration>()
        );
        times.extend(own);
        all.drags += sums.drags;
        all.there += sums.there;
        all.moves += sums.moves;
        all.pushed += sums.pushed;
        all.worse += sums.worse;
        for k in 0..2 {
            all.arcs[k] += sums.arcs[k];
            all.splinters[k] += sums.splinters[k];
        }
    }
    times.sort_unstable();
    let part = |p: usize| times.get(times.len() * p / 100).copied().unwrap_or_default();
    println!("all: {all:?}, half {:.2?}, 9 in 10 {:.2?}, 99 in 100 {:.2?}, all {:.2?}", part(50), part(90), part(99), times.iter().sum::<Duration>());
}
