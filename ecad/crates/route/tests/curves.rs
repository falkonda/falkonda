//! Real boards with all corners made round, and square again.
//!
//! `ROUTE_BOARDS` is a list of files. `ROUTE_SAVE` is a folder for the boards: `NAME-round.kicad_pcb` and
//! `NAME-square.kicad_pcb`, each with its project beside it. `ROUTE_RADIUS` is in millimetres.

use ecad_board::Board;
use ecad_drc::Kind;
use ecad_route::{Changes, Curves, Router, Settings};
use ecad_rules::Rules;
use ecad_shape::Places;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

const KINDS: [Kind; 9] = [
    Kind::Clearance,
    Kind::ShortingItems,
    Kind::TracksCrossing,
    Kind::HoleClearance,
    Kind::CopperEdgeClearance,
    Kind::TrackWidth,
    Kind::UnconnectedItems,
    Kind::TrackDangling,
    Kind::ViaDangling,
];

/// How often the design checks find something of each kind, with areas filled anew.
fn faults(board: &Board) -> BTreeMap<String, usize> {
    let mut board = board.clone();
    let poured = ecad_fill::refill(board.clone());
    board.edit("Fill zones", |e| poured.store(e)).unwrap();
    let mut out = BTreeMap::new();
    for f in ecad_drc::check(board, true).findings {
        if KINDS.contains(&f.kind) {
            *out.entry(format!("{:?}", f.kind)).or_default() += 1;
        }
    }
    out
}

fn changed(board: &Board, changes: &Changes) -> Board {
    let mut board = board.clone();
    board.edit("Curves", |e| changes.apply(e).map(|_| ())).unwrap();
    board
}

fn save(board: &Board, file: &str, what: &str) {
    let Ok(folder) = std::env::var("ROUTE_SAVE") else { return };
    let from = Path::new(file);
    let name = from.file_stem().unwrap().to_string_lossy();
    let to = Path::new(&folder).join(format!("{name}-{what}.kicad_pcb"));
    std::fs::write(&to, board.doc.write(Default::default())).unwrap();
    for end in ["kicad_pro", "kicad_dru"] {
        let _ = std::fs::copy(from.with_extension(end), to.with_extension(end));
    }
}

#[test]
#[ignore = "needs boards"]
fn whole_boards_with_curves() {
    let files = std::env::var("ROUTE_BOARDS").expect("ROUTE_BOARDS lists boards");
    let radius = std::env::var("ROUTE_RADIUS").ok().map(|r| (r.parse::<f64>().unwrap() * 1e6) as i32);
    for file in files.lines().filter(|l| !l.is_empty()) {
        let board = Board::open(Path::new(file)).unwrap();
        let name = Path::new(file).file_stem().unwrap().to_string_lossy();
        let go = |board: &Board, is_round: bool| {
            let rules = Rules::load(board, &Places::new(board));
            let places = Places::with_rules(board, &rules);
            let checker = rules.on(board, &places);
            let mut router = Router::new(checker, Settings::default());
            let start = Instant::now();
            let out = match is_round {
                true => router.round_off(None, Curves { radius }),
                false => router.square_off(None),
            };
            (out, start.elapsed(), changed(board, &router.changes()))
        };
        let (round, time, curved) = go(&board, true);
        let (square, back_time, back) = go(&curved, false);
        println!("{name}: {round:?} in {time:.1?}, back {square:?} in {back_time:.1?}");
        save(&board, file, "before");
        save(&curved, file, "round");
        save(&back, file, "square");
        if std::env::var_os("ROUTE_CHECK").is_some() {
            println!("  before {:?}\n  round  {:?}\n  square {:?}", faults(&board), faults(&curved), faults(&back));
        }
    }
}
