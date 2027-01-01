//! Checks pages against position files: each part of the file has to be on the page once, on its side and in its
//! place, and nothing else.
//!
//!     KICAD_CLI=... cargo run --release -p ecad-hand --example places -- BOARDS
//!
//! Without `KICAD_CLI` the files are our own.

use ecad_board::Board;
use ecad_fab::{Job, PlaceOptions, Stamp, place};
use ecad_hand::{Plan, Step};
use std::collections::BTreeMap;
use std::process::{Command, ExitCode};

/// Millimetres, degrees and side.
type Place = ([f64; 3], usize);
type Places = BTreeMap<String, Vec<Place>>;

/// Rows of `Ref,Val,Package,PosX,PosY,Rot,Side`.
fn rows(csv: &str) -> Places {
    let mut all = Places::new();
    for line in csv.lines().skip(1) {
        let (mut cells, mut is_quoted) = (vec![String::new()], false);
        for c in line.chars() {
            match c {
                '"' => is_quoted = !is_quoted,
                ',' if !is_quoted => cells.push(String::new()),
                c => cells.last_mut().unwrap().push(c),
            }
        }
        let n = |i: usize| cells[i].parse::<f64>().unwrap();
        all.entry(cells[0].clone()).or_default().push(([n(3), n(4), n(5)], usize::from(cells[6] == "bottom")));
    }
    all
}

/// To a thousandth of a millimetre and of a degree. 180 and -180 are the same.
fn is_same(([x, y, a], side): &Place, ([u, v, b], other): &Place) -> bool {
    let turn = (a - b).rem_euclid(360.0);
    side == other && (x - u).abs() < 0.001 && (y - v).abs() < 0.001 && turn.min(360.0 - turn) < 0.001
}

fn main() -> ExitCode {
    let kicad = std::env::var("KICAD_CLI").ok();
    let mut bad = 0;
    for file in std::env::args().skip(1) {
        let board = Board::open(file.as_ref()).unwrap();
        let start = std::time::Instant::now();
        let plan = Plan::new(&board, "a", "");
        let page = ecad_hand::write(&plan);
        let took = start.elapsed().as_secs_f64();
        let expected = match &kicad {
            Some(cli) => {
                let out = std::env::temp_dir().join(format!("places-{}.csv", std::process::id()));
                let said = Command::new(cli).args(["pcb", "export", "pos", "--format", "csv", "--units", "mm", "--side", "both", "-o"]).arg(&out).arg(&file).output().unwrap();
                assert!(said.status.success(), "{}", String::from_utf8_lossy(&said.stderr));
                std::fs::read_to_string(out).unwrap()
            }
            None => place(&Job { board: &board, name: "a", stamp: &Stamp::at(0) }, &PlaceOptions { csv: true, ..Default::default() }).text,
        };
        let expected = rows(&expected);
        let mut found = Places::new();
        let mut in_lines = vec![0; plan.parts.len()];
        plan.variants[0].lines.iter().flat_map(|l| &l.parts).for_each(|p| in_lines[*p] += 1);
        let once = in_lines.iter().all(|n| *n == 1);
        for p in &plan.parts {
            found.entry(p.name.clone()).or_default().push((p.at, p.side));
        }
        let missing: Vec<_> = expected.iter().filter(|(n, at)| !found.get(*n).is_some_and(|f| at.iter().all(|a| f.iter().any(|b| is_same(a, b))))).map(|(n, _)| n.as_str()).collect();
        // These are bought or drawn, but no machine places them.
        let more: Vec<_> = found.keys().filter(|n| !expected.contains_key(*n)).map(String::as_str).collect();
        let steps = [Step::Hot, Step::Fine, Step::Flat, Step::Through, Step::Loose, Step::Not]
            .map(|s| plan.variants[0].lines.iter().filter(|l| l.step == s).map(|l| l.parts.len()).sum::<usize>());
        let is_good = once && missing.is_empty();
        bad += usize::from(!is_good);
        println!(
            "{} {file}: {} places in the file, {} parts on the page, each once: {once}, wrong or missing: {missing:?}, only on the page: {more:?}, steps {steps:?}, {:.1} MB in {took:.2} s",
            if is_good { "good" } else { "BAD " }, expected.values().map(Vec::len).sum::<usize>(), plan.parts.len(), page.len() as f64 / 1e6,
        );
    }
    if bad == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
