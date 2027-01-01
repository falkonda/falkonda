//! Frames for a small board, and the real program of their Pico in the simulated one.

mod pico;

use ecad_board::{Board, Layer};
use ecad_compute::{Choice, Compute};
use ecad_jig::{Ask, Held, Made, Needles, Seen, Wants, make};
use std::path::Path;

const BLINKER: &str = include_str!("../../app/courses/blinker.kicad_pcb");

/// The board with new spots wherever one is missing.
fn board(text: &str, ask: &Ask) -> Board {
    let mut b = Board::parse(text.to_owned()).unwrap();
    b.path = Path::new("blinker.kicad_pcb").into();
    let mut wish = ask.wish();
    wish.add = Some(5_000_000);
    let plan = ecad_probes::plan(&b, &wish);
    ecad_probes::add(&mut b, &plan).unwrap();
    b
}

fn made(text: &str, ask: &Ask, wants: &Wants) -> Made {
    let compute = Compute::new(Choice::default());
    make(board(text, ask), None, &Default::default(), ask, wants, compute, "2027-01-01T00:00:00", &|_, _| true).unwrap()
}

/// What holds for each frame.
fn is_sound(m: &Made, text: &str, ask: &Ask) {
    for p in m.frame.printed() {
        assert!(p.is_closed(), "{} is closed", p.name);
        assert_eq!(p.pieces(), 1, "{} is one piece", p.name);
        assert!(p.hangs() < 0.01, "{} is printed without supports: {} mm²", p.name, p.hangs());
        // 50 bytes for each triangle behind a head of 84.
        assert_eq!((p.stl().len() - 84) % 50, 0);
    }
    assert_eq!(m.frame.touches(&board(text, ask), 0.1), Vec::<String>::new());
    let (off, play) = m.frame.off(ask.wider);
    assert!(off < 0.001, "the middle of a hole is {off} mm off its spot");
    assert!(play < 0.3, "a needle has {play} mm of play");
}

#[test]
fn a_frame_holds_a_board_at_its_edge() {
    for ask in [Ask::default(), Ask { needles: Needles::Long, ..Ask::default() }, Ask { side: Layer::F_CU, ..Ask::default() }] {
        let m = made(BLINKER, &ask, &Wants::default());
        is_sound(&m, BLINKER, &ask);
        assert!(matches!(m.frame.held, Held::Edge));
        assert!(m.reach.starts_with("Needles reach") && !m.frame.needles.is_empty());
    }
}

#[test]
fn a_board_with_holes_sits_on_pins() {
    // More room around it, with a hole in two corners.
    let hole = |x: f64, y: f64| {
        format!("\t(footprint \"H\" (layer \"F.Cu\") (at {x} {y}) (pad \"\" np_thru_hole circle (at 0 0) (size 3.2 3.2) (drill 3.2) (layers \"*.Cu\" \"*.Mask\")))\n")
    };
    let mut text = BLINKER.replace("(start 138.635 107.051329)", "(start 130.635 99.051329)").replace("(end 157.635 121.051329)", "(end 165.635 129.051329)");
    let end = text.rfind(')').unwrap();
    text.insert_str(end, &(hole(134.6, 103.0) + &hole(161.6, 125.0)));
    let m = made(&text, &Ask::default(), &Wants::default());
    assert!(matches!(m.frame.held, Held::Holes));
    is_sound(&m, &text, &Ask::default());
}

#[test]
fn the_real_program_says_good_or_bad() {
    let m = made(BLINKER, &Ask::default(), &Wants::default());
    let t = &m.tester;
    let mut table = pico::Table::new(t);
    let before = |c: &ecad_jig::Channel| c.before.map_or(0.0, |v| 20.0 * v);
    let good = |c: &ecad_jig::Channel, power: bool, trickle: bool| if power { c.good } else if trickle { before(c) } else { 0.0 };
    let (is_good, says) = table.press(&good);
    assert!(is_good && says.contains("Testing blinker") && says.contains("GOOD"), "{says}");
    // Each net is told once, with what it should be.
    assert_eq!(says.matches("should be").count(), t.channels.len(), "{says}");

    for trial in t.trials.all.iter().filter(|t| !t.reads.is_empty()) {
        let (is_good, says) = table.press(&|c, power, trickle| match (power, trickle) {
            (true, _) => t.reads(trial, c.net),
            (_, true) if !t.is_shorted(trial, c) => before(c),
            _ => 0.0,
        });
        assert_eq!(is_good, t.sees(trial) == Seen::No, "{} {}: {says}", t.trials.parts[trial.part as usize], trial.what);
    }
    let (found, all) = t.found();
    assert!(found >= 7 && found + t.missed().len() == all, "{found} of {all}");

    // The supply is shorted: the board must get no power at all.
    let feed = t.channels.iter().find(|c| c.feed.is_some()).unwrap();
    assert!(feed.before.is_some());
    let had_power = std::cell::Cell::new(false);
    let (is_good, says) = table.press(&|_, power, _| {
        had_power.set(had_power.get() || power);
        0.0
    });
    assert!(!is_good && !had_power.get() && says.contains("shorted to ground"), "{says}");
}

#[test]
fn the_folder_has_all_that_one_needs() {
    let m = made(BLINKER, &Ask::default(), &Wants::default());
    let folder = std::env::temp_dir().join(format!("jig-{}", std::process::id()));
    let files = m.save(&folder).unwrap();
    let read = |name: &str| std::fs::read(folder.join(name)).unwrap();
    assert!(files.iter().all(|f| !read(f).is_empty()));
    let wires = String::from_utf8(read("wires.csv")).unwrap();
    assert_eq!(wires.lines().count(), m.frame.needles.len() + 1);
    // Each channel is wired once.
    for c in &m.tester.channels {
        let to = format!("multiplexer {}", m.tester.place(c));
        assert_eq!(wires.lines().filter(|l| l.contains(&(to.clone() + ";")) || l.contains(&(to.clone() + ",")) || l.contains(&(to.clone() + "\""))).count(), 1, "{to}\n{wires}");
    }
    let guide = String::from_utf8(read("BUILD.md")).unwrap();
    assert!(guide.contains("through the relay to the needles of") && guide.contains("It doesn't find"), "{guide}");
    assert_eq!(read("tester.uf2").len() % 512, 0);
    assert!(String::from_utf8(read("frame.step")).unwrap().starts_with("ISO-10303-21;"));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn nets_can_be_left_out() {
    let b = board(BLINKER, &Ask::default());
    let all = made(BLINKER, &Ask::default(), &Wants::default());
    let out = all.tester.channels.iter().find(|c| c.feed.is_none()).unwrap().net;
    assert!(b.nets.len() > out.0 as usize);
    let m = made(BLINKER, &Ask::default(), &Wants { without: [out].into(), ..Wants::default() });
    assert_eq!(m.tester.channels.len() + 1, all.tester.channels.len());
    assert!(m.frame.needles.iter().all(|n| n.net != out));
}
