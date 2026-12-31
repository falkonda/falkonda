//! What is worked out after a change is, to the last digit, what a run that knows nothing yet works out.
//! The example `again` does the same with whole boards, and tells how long it takes.

use ecad_bench::{Memory, Report, Settings};
use ecad_board::{Board, NetId};
use ecad_geom::pt;
use std::sync::Arc;

fn blinker() -> Board {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../app/courses/blinker.kicad_pcb");
    Board::open(path.as_ref()).unwrap()
}

struct Runs(Arc<Memory>);

impl Runs {
    fn check(&self, what: &str, board: &Board, know: &Settings) -> String {
        let own = Report::again(board.clone(), None, know, &self.0).unwrap();
        let full = Report::of(board.clone(), None, know).unwrap();
        let (own, full) = (format!("{own:?}"), format!("{full:?}"));
        assert!(own == full, "something else came out: {what}");
        own
    }
}

#[test]
fn changes_come_out_as_if_all_were_new() {
    let (first, runs) = (blinker(), Runs(Arc::default()));
    let mut know = Settings::default();
    let before = runs.check("at first", &first, &know);

    let mut board = first.clone();
    let last = board.tracks.len() - 1;
    for (i, by) in [(0, 30_000), (last / 2, -20_000), (last, 100_000)] {
        let node = board.tracks[i].node;
        board.edit("track", |e| e.translate(&[node], pt(by, 0))).unwrap();
        runs.check("a track moved", &board, &know);
    }
    for i in 0..board.footprints.len() {
        let node = board.footprints[i].node;
        board.edit("part", |e| e.translate(&[node], pt(0, 50_000))).unwrap();
        runs.check("a part moved", &board, &know);
    }
    let value = |f: &ecad_board::Footprint| f.texts.iter().find(|t| t.field.as_deref() == Some("Value")).map(|t| t.node);
    let resistor = board.footprints.iter().find(|f| f.reference().starts_with('R')).and_then(value).unwrap();
    board.edit("value", |e| e.set_text(resistor, "2.2k")).unwrap();
    assert!(runs.check("another resistor", &board, &know) != before);
    let node = board.tracks[last / 3].node;
    board.edit("less", |e| e.delete(&[node])).unwrap();
    runs.check("a track gone", &board, &know);

    know.around = 60.0;
    runs.check("a warmer place", &board, &know);
    know.wind = 1.0;
    runs.check("wind", &board, &know);
    let supply = Report::of(board.clone(), None, &know).unwrap().fed[0].net;
    know.volts = vec![(NetId(supply.0), 4.6)];
    runs.check("a lower voltage", &board, &know);

    // All of it taken back.
    assert!(runs.check("as it was", &first, &Settings::default()) == before);
}

#[test]
fn a_run_without_a_change_has_nothing_to_work_out() {
    let (board, memory) = (blinker(), Arc::new(Memory::default()));
    let run = || Report::again(board.clone(), None, &Settings::default(), &memory).map(|r| format!("{r:?}")).unwrap();
    let first = run();
    let count = memory.len();
    // Longer than anything is kept that nobody asks for: what others are made of has to stay.
    for _ in 0..6 {
        assert!(run() == first && memory.len() == count, "{} things in place of {count}", memory.len());
    }
}
