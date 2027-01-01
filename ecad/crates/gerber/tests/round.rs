//! Our own boards as factory files, and back.

use ecad_board::{Board, Layer};
use ecad_fab::gerber::seen;
use ecad_fab::{GerberOptions, Job, Stamp};
use ecad_gerber::model::What;
use ecad_gerber::{build, compare, plot};
use ecad_geom::{Nm, Pt};

const BOARDS: [&str; 5] = ["scene/tests/everything", "app/courses/light", "app/courses/blinker", "swap/tests/mix/mix", "pins/tests/lamp/lamp"];

fn board(name: &str) -> Board {
    let path = format!("{}/../{name}.kicad_pcb", env!("CARGO_MANIFEST_DIR"));
    Board::parse(std::fs::read_to_string(path).expect("the board is there")).expect("it can be read")
}

/// Where an object goes, and how wide its pen is.
type Way = (Nm, Vec<Pt>);

fn read(o: &What) -> Way {
    match o {
        What::Flash(at, _) => (0, vec![*at]),
        What::Line(w, p) => (*w, std::iter::once(p.start).chain(p.steps.iter().map(|s| s.to)).collect()),
        What::Area(p) => (0, std::iter::once(p.start).chain(p.steps.iter().map(|s| s.to)).collect()),
        What::Shape(_) => panic!("no file says this"),
    }
}

fn written(o: &seen::What) -> Way {
    match o {
        seen::What::Flash(f) => (0, vec![f.at]),
        seen::What::Line(w, p) => (*w, std::iter::once(p.start).chain(p.steps.iter().map(|s| s.to)).collect()),
        seen::What::Area(p) => (0, std::iter::once(p.start).chain(p.steps.iter().map(|s| s.to)).collect()),
    }
}

/// Each object, each corner and each net of what we write is there again after reading.
#[test]
fn every_corner_comes_back() {
    let mut count = 0;
    for name in BOARDS {
        let board = board(name);
        let stamp = Stamp::at(0);
        let files = ecad_fab::gerbers(&Job { board: &board, name: "own", stamp: &stamp }, &GerberOptions::to_make());
        for l in board.layers.iter().map(|l| l.layer) {
            let label = l.name().replace('.', "_");
            let Some(file) = files.iter().find(|f| f.name.contains(&format!("-{label}."))) else { continue };
            let plot = plot::read(file.text.as_bytes()).expect("our own file can be read");
            assert!(plot.faults.is_empty(), "{name} {label}: {:?}", plot.faults);
            let own = &seen::drawn(&board, &[l])[0];
            assert_eq!(plot.objects.len(), own.len(), "{name} {label}");
            for (a, b) in plot.objects.iter().zip(own) {
                assert_eq!(read(&a.what), written(&b.what), "{name} {label}");
                assert_eq!(a.tag.net.as_deref().unwrap_or(""), b.net, "{name} {label} {a:?}");
                let pad = a.tag.pad.as_ref().map(|p| (p.0.to_string(), p.1.to_string()));
                assert_eq!(pad, b.pad, "{name} {label}");
                count += 1;
            }
        }
    }
    assert!(count > 800, "only {count} objects");
}

/// A board made of our files makes the same files.
#[test]
fn a_board_made_of_the_files_makes_the_same_files() {
    for name in BOARDS {
        let mut own = board(name);
        ecad_connect::settle_nets(&mut own);
        let files = compare::of_board(&own, "own");
        let again = build::import(&files).write();
        let text = &again.files.iter().find(|f| f.0.extension().is_some_and(|e| e == "kicad_pcb")).expect("there is a board").1;
        let mut again = Board::parse(String::from_utf8_lossy(text).into_owned()).expect("it can be read");
        ecad_connect::settle_nets(&mut again);
        for d in compare::compare(&files, &compare::of_board(&again, "again"), compare::FINE) {
            // Pads are open where the files say nothing about it.
            if d.missing[0] && matches!(d.layer, Some(Layer::F_MASK | Layer::B_MASK)) {
                continue;
            }
            let largest = d.only.iter().flat_map(|o| &o.polygons).map(|p| p.area()).fold(0.0, f64::max) / 1e12;
            // Openings around square pads get round corners, as in KiCad.
            let is_round = matches!(d.layer, Some(Layer::F_MASK | Layer::B_MASK)) && largest < 0.05;
            assert!(d.is_none() || is_round, "{name} {}: {:?} {:?}, up to {largest} mm²", d.name, d.missing, d.places());
        }
    }
}

/// ODB++ and Gerber files of the same board show the same copper, holes, nets and parts.
#[test]
fn odb_files_say_the_same_as_gerber_files() {
    for name in BOARDS {
        let own = board(name);
        let stamp = Stamp::at(0);
        let (file, packed) = ecad_exchange::odb(&Job { board: &own, name: "own", stamp: &stamp });
        let files = ecad_gerber::pack::unpack(&file, packed).expect("our own archive opens");
        let sets = ecad_gerber::sets("own", &files);
        assert_eq!(sets.len(), 1, "{name}");
        assert!(sets[0].remarks.is_empty(), "{name}: {:?}", sets[0].remarks);
        for d in compare::compare(&compare::of_board(&own, "own"), &sets[0], compare::FINE) {
            assert!(d.is_none(), "{name} {}: {:?} {:?}", d.name, d.missing, d.places());
        }
    }
}
