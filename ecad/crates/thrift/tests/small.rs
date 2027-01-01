//! Boards that are as small as they can be, each with something that costs more than it has to.

use ecad_bench::Settings;
use ecad_board::Board;
use ecad_finish::{FACTORIES, Factory};
use ecad_mend::Mender;
use ecad_thrift::{Done, Found, Hint, Kind, No, Prices, Stage, look, prove};

fn board(size: [f64; 2], items: &str) -> Board {
    let layers = r#"(layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user)
        (5 "F.SilkS" user) (25 "Edge.Cuts" user) (35 "F.Fab" user))"#;
    let edge = format!(r#"(gr_rect (start 0 0) (end {} {}) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts") (uuid "edge"))"#, size[0], size[1]);
    Board::parse(format!(r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6)) {layers} {edge} {items})"#)).unwrap()
}

/// A flat part with two pads, 1.6 mm apart.
fn two(name: &str, value: &str, package: &str, at: [f64; 2], nets: [&str; 2]) -> String {
    let pads: String = [(-0.8, "1", nets[0]), (0.8, "2", nets[1])].iter().map(|(x, n, net)| {
        format!(r#"(pad "{n}" smd rect (at {x} 0) (size 0.8 0.9) (layers "F.Cu" "F.Mask") (net "{net}") (uuid "{name}-{n}"))"#)
    }).collect();
    format!(
        r#"(footprint "x:{package}" (layer "F.Cu") (at {} {}) (uuid "{name}") (attr smd)
        (property "Reference" "{name}" (at 0 -2) (layer "F.Fab")) (property "Value" "{value}" (at 0 2) (layer "F.Fab")) {pads})"#,
        at[0], at[1]
    )
}

fn track(net: &str, layer: &str, a: [f64; 2], b: [f64; 2]) -> String {
    format!(r#"(segment (start {} {}) (end {} {}) (width 0.2) (layer "{layer}") (net "{net}") (uuid "{net}{layer}{a:?}{b:?}"))"#, a[0], a[1], b[0], b[1])
}

fn via(net: &str, at: [f64; 2], kind: &str, layers: [&str; 2]) -> String {
    format!(
        r#"(via {kind} (at {} {}) (size 0.4) (drill 0.2) (layers "{}" "{}") (net "{net}") (uuid "{net}{at:?}"))"#,
        at[0], at[1], layers[0], layers[1]
    )
}

const R: &str = "R_0603_1608Metric";

/// Two resistors that are joined on the other side, through two holes. `near` is how far away a foreign track passes.
fn joined(near: f64, kind: &str, back: &str) -> Board {
    let ends = ["F.Cu", back];
    let items = [
        two("R1", "10k", R, [5.0, 5.0], ["B", "A"]),
        two("R2", "10k", R, [25.0, 5.0], ["A", "B"]),
        track("A", "F.Cu", [5.8, 5.0], [8.0, 5.0]),
        via("A", [8.0, 5.0], kind, ends),
        track("A", back, [8.0, 5.0], [22.0, 5.0]),
        via("A", [22.0, 5.0], kind, ends),
        track("A", "F.Cu", [22.0, 5.0], [24.2, 5.0]),
        track("B", "F.Cu", [4.2, 5.0], [4.2, 5.0 + near]),
        track("B", "F.Cu", [4.2, 5.0 + near], [25.8, 5.0 + near]),
        track("B", "F.Cu", [25.8, 5.0 + near], [25.8, 5.0]),
    ];
    board([30.0, 15.0], &items.concat())
}

fn factory(name: &str) -> &'static Factory {
    FACTORIES.iter().find(|f| f.name == name).unwrap()
}

fn seen(board: &Board) -> Found {
    let factory = factory("JLCPCB");
    look(board, None, factory, &Prices::of(factory)).unwrap()
}

fn hint(board: &Board, kind: Kind) -> Hint {
    let found = seen(board);
    let all: Vec<_> = found.hints.iter().map(|h| &h.title).collect();
    found.hints.iter().find(|h| h.kind == kind).unwrap_or_else(|| panic!("no {kind:?} in {all:?}")).clone()
}

fn change(board: &Board, kind: Kind) -> Result<Done, No> {
    prove(board, None, &hint(board, kind), &Settings::default())
}

fn mistakes(board: &Board) -> usize {
    Mender::new(board.clone()).findings().count()
}

#[test]
fn a_plain_board_has_nothing_but_empty_layers() {
    let board = board([30.0, 15.0], &two("R1", "10k", R, [5.0, 5.0], ["A", "B"]));
    let kinds = |b: &Board| -> Vec<Kind> { seen(b).hints.iter().map(|h| h.kind).collect() };
    assert_eq!(kinds(&board), [Kind::Layers]);
    let text = board.doc.write(Default::default()).to_string();
    let plain = text.replace(r#"(4 "In1.Cu" signal)"#, "").replace(r#"(6 "In2.Cu" signal)"#, "");
    assert_eq!(kinds(&Board::parse(plain).unwrap()), []);
}

#[test]
fn small_holes_get_wider_where_there_is_room() {
    let board = joined(4.0, "", "B.Cu");
    let hint = hint(&board, Kind::Holes);
    assert_eq!(hint.nodes.len(), 2);
    assert_eq!(hint.step.unwrap().stage(), Stage::OneUp);
    let done = change(&board, Kind::Holes).unwrap();
    assert!(done.board.vias.iter().all(|v| v.drill == 300_000 && v.largest_size() >= 450_000));
    assert!(mistakes(&done.board) <= mistakes(&board));
    assert!(seen(&done.board).hints.iter().all(|h| h.kind != Kind::Holes));
    // One step back leads to where it was.
    let mut back = done.board;
    back.undo();
    assert_eq!(back.doc.write(Default::default()), board.doc.write(Default::default()));
}

#[test]
fn small_holes_without_room_all_stay() {
    // 0.5 mm less half a track and half a via leave 0.2 mm, and a via of 0.5 mm only 0.15 mm.
    let no = change(&joined(0.5, "", "B.Cu"), Kind::Holes).unwrap_err();
    assert!(no.words.contains("no room for a hole of 0.3 mm"), "{}", no.words.english());
    assert_eq!(no.nodes.len(), 2);
}

#[test]
fn vias_inside_the_board_go_through_it() {
    let board = joined(4.0, "blind", "In1.Cu");
    let done = change(&board, Kind::Vias).unwrap();
    assert!(done.board.vias.iter().all(|v| v.kind == ecad_board::ViaKind::Through));
    assert!(mistakes(&done.board) <= mistakes(&board));
    // On the back, a pad lies where one of them would come out.
    let text = board.doc.write(Default::default()).to_string();
    let end = text.trim_end().strip_suffix(')').unwrap();
    let pad = two("R3", "10k", R, [8.8, 5.0], ["C", "D"]).replace("F.", "B.");
    let blocked = Board::parse(format!("{end}{pad})")).unwrap();
    let no = change(&blocked, Kind::Vias).map(|d| d.words).unwrap_err();
    assert_eq!(no.nodes.len(), 1, "{}", no.words.english());
}

#[test]
fn one_value_written_in_two_ways_becomes_one() {
    let parts = [("R1", "4.7k"), ("R2", "4k7"), ("R3", "4.7k"), ("R4", "10k")];
    let parts = parts.iter().enumerate().map(|(i, (name, value))| two(name, value, R, [5.0 + 5.0 * i as f64, 5.0], ["A", "B"]));
    let board = board([30.0, 15.0], &parts.collect::<String>());
    let hint = hint(&board, Kind::Names);
    assert_eq!(hint.joins.len(), 1);
    assert_eq!((hint.joins[0].names.as_slice(), hint.joins[0].to.as_str()), (["R2".to_owned()].as_slice(), "4.7k"));
    let done = change(&board, Kind::Names).unwrap();
    let values: Vec<_> = done.board.footprints.iter().map(|f| f.field("Value").unwrap().to_owned()).collect();
    assert_eq!(values, ["4.7k", "4.7k", "4.7k", "10k"]);
    assert_eq!(done.design[0].names, ["R2"]);
}

/// A supply with three lights, one of which has a resistor of its own kind.
fn lights(odd: &str) -> Board {
    let mut items = String::from(
        r#"(footprint "x:PinHeader_1x02" (layer "F.Cu") (at 3 3) (uuid "J1") (property "Reference" "J1" (at 0 -2) (layer "F.Fab"))
        (property "Value" "5V" (at 0 2) (layer "F.Fab"))
        (pad "1" thru_hole circle (at 0 0) (size 1.7 1.7) (drill 1) (layers "*.Cu" "*.Mask") (net "+5V") (uuid "J1-1"))
        (pad "2" thru_hole circle (at 0 2.54) (size 1.7 1.7) (drill 1) (layers "*.Cu" "*.Mask") (net "GND") (uuid "J1-2")))"#,
    );
    for (i, value) in [odd, "560", "560"].iter().enumerate() {
        let (n, x) = (i + 1, 8.0 + 6.0 * i as f64);
        items += &two(&format!("R{n}"), value, R, [x, 4.0], ["+5V", &format!("L{n}")]);
        items += &two(&format!("D{n}"), "RED", "LED_0603_1608Metric", [x, 9.0], ["GND", &format!("L{n}")]);
    }
    board([30.0, 15.0], &items)
}

#[test]
fn a_light_may_get_a_little_darker_but_not_brighter() {
    let board = lights("470");
    let hint = hint(&board, Kind::Values);
    assert_eq!((hint.joins[0].from.as_str(), hint.joins[0].to.as_str()), ("470", "560"));
    let done = change(&board, Kind::Values).unwrap();
    assert!(done.notes.iter().any(|n| n.starts_with("The simulation ran again")), "{:?}", done.notes);
    assert!(seen(&lights("1k")).hints.iter().all(|h| h.kind != Kind::Values));
    // A value that is asked for with its tolerance stays.
    assert!(seen(&lights("100")).hints.iter().all(|h| h.kind != Kind::Values));
}

#[test]
fn an_empty_strip_goes_if_it_makes_the_board_cheap() {
    let parts = two("R1", "10k", R, [20.0, 20.0], ["A", "B"]);
    let long = board([104.0, 50.0], &parts);
    let done = change(&long, Kind::Size).unwrap();
    assert!(done.words.contains("102 × 50 mm"), "{}", done.words.english());
    assert!(seen(&done.board).hints.iter().all(|h| h.kind != Kind::Size));
    // Parts at both ends need all of it, and a board that is meant to be large is none of our business.
    let full = board([104.0, 50.0], &(two("R1", "10k", R, [2.0, 20.0], ["A", "B"]) + &two("R2", "10k", R, [102.0, 20.0], ["A", "B"])));
    assert!(!hint(&full, Kind::Size).can_change());
    assert!(seen(&board([150.0, 50.0], &parts)).hints.iter().all(|h| h.kind != Kind::Size));
}

#[test]
fn own_prices_count_and_come_back_from_a_file() {
    let aisler = factory("AISLER");
    let board = joined(4.0, "", "B.Cu");
    let holes = |prices: &Prices| look(&board, None, factory("JLCPCB"), prices).unwrap().hints.into_iter().find(|h| h.kind == Kind::Holes).unwrap().saves;
    assert_eq!(holes(&Prices::of(aisler)), None);
    let mut own = Prices::of(aisler);
    own.read("holes=12.5\ncurrency=euros").unwrap();
    assert_eq!(holes(&own), Some(12.5));
    assert!(own.words(12.5).contains("euros"));
    let file = std::env::temp_dir().join(format!("ecad-prices-{}", std::process::id()));
    own.save(&file).unwrap();
    let again = Prices::with_own(aisler, &file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(holes(&again), Some(12.5));
    assert!(own.read("holes=cheap").is_err() && own.read("luck=3").is_err());
}
