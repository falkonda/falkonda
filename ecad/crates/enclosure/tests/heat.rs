//! Warmth in a case, against sums by hand and against what others measured.

mod common;

use common::*;
use ecad_board::{Board, Layer};
use ecad_enclosure::{Inside, Matter, Seat, Use};
use ecad_geom::{MM, pt};
use ecad_heat::{Air, Body, Flow, Spot, Warmth};

/// A board without parts, of this size, that is warmed evenly.
fn bare(wide: f64, high: f64) -> Board {
    Board::parse(format!(
        "(kicad_pcb (version 20241229) (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) (net 0 \"\") \
         (gr_rect (start 0 0) (end {wide} {high}) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\")))"
    ))
    .unwrap()
}

fn evenly(wide: f64, high: f64, watts: f64) -> Vec<Spot> {
    const N: usize = 60;
    let place = |i: usize, all: f64| ((i as f64 + 0.5) * all / N as f64 * f64::from(MM)) as i32;
    (0..N * N).map(|i| Spot { at: pt(place(i % N, wide), place(i / N, high)), layer: Layer::F_CU, watts: watts / (N * N) as f64 }).collect()
}

/// A closed box around zero, of these outer sizes.
fn shut([w, d, h]: P3, wall: f64, vents: &[Hole]) -> Vec<(&'static str, ecad_solid::Solid)> {
    let (x, y, z) = (w / 2.0, d / 2.0, h / 2.0);
    let grey = [0.3; 3];
    let lies = |p: P2, z: f64| [p[0], p[1], z];
    let side = |a: f64| slab([-a, -z + wall], [a, z - wall]);
    vec![
        ("floor", plate(&slab([-x, -y], [x, y]), &[], -z, -z + wall, lies, grey)),
        ("lid", plate(&slab([-x, -y], [x, y]), &[], z - wall, z, lies, grey)),
        ("left", plate(&side(y), vents, -x, -x + wall, |p, x| [x, p[0], p[1]], grey)),
        ("right", plate(&side(y), &[], x - wall, x, |p, x| [x, p[0], p[1]], grey)),
        ("front", plate(&side(x - wall), &[], -y, -y + wall, |p, y| [p[0], y, p[1]], grey)),
        ("back", plate(&side(x - wall), &[], y - wall, y, |p, y| [p[0], y, p[1]], grey)),
    ]
}

/// The board lies in the middle, so far above it.
fn warm(board: Board, size: P2, pieces: &[(&str, ecad_solid::Solid)], matter: &str, high: f64, used: Use, air: Air, watts: f64) -> (Inside, Warmth) {
    let device = Device::new(board);
    let mut case = case_of(pieces);
    assert!(case.made_of(None, Matter::named(matter).unwrap()));
    let seat = Seat { axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], origin: [0.0, 0.0, high] };
    let start = std::time::Instant::now();
    let inside = Inside::new(case, &device.fitted(), seat, used);
    let made = start.elapsed();
    let body = Body::new(&device.board).unwrap().within(&inside);
    let cut = start.elapsed();
    let warmth = body.warmth(air, &[], &evenly(size[0], size[1], watts));
    println!("case {made:.1?}, faces {:.1?}, sums {:.1?}, {} lumps, {} K", cut - made, start.elapsed() - cut, warmth.around.as_ref().unwrap().lumps.len(), body.numbered().len() / 1000);
    let around = warmth.around.as_ref().unwrap();
    // What goes in comes out.
    assert!(((around.by_air + around.by_walls) / watts - 1.0).abs() < 0.02, "{} + {} of {watts} W", around.by_air, around.by_walls);
    (inside, warmth)
}

/// A sandwich that is so thin that its edges don't matter: board, still air, wall, given air. All of it can be written down.
#[test]
fn a_flat_case_as_by_hand() {
    const SIDE: f64 = 150.0;
    const GAP: f64 = 3.0;
    const WALL: f64 = 2.0;
    let watts = 5.0;
    let size = [SIDE + 2.0 * WALL + 2.0, SIDE + 2.0 * WALL + 2.0, 1.6 + 2.0 * (GAP + WALL)];
    let air = Air { celsius: 20.0, flow: Flow::Given(12.0) };
    let used = Use { on_table: false, ..Use::default() };
    let (_, w) = warm(bare(SIDE, SIDE), [SIDE; 2], &shut(size, WALL, &[]), "plastic", 0.0, used, air, watts);
    // Each side takes half. Outside, the edges of the case help a little.
    let area = SIDE * SIDE * 1e-6;
    let outside = size[0] * size[1] * 1e-6 + 2.0 * size[0] * size[2] * 1e-6;
    let mut board: f64 = 60.0;
    let mut wall = 40.0;
    for _ in 0..100 {
        let flow = watts / 2.0;
        let out = 20.0 + flow / (outside * 12.0);
        wall = out + flow * 2e-3 / 0.2 / area;
        let k = |c: f64| c + 273.15;
        let glow = 5.67e-8 / (2.0 / 0.9 - 1.0) * (k(board).powi(2) + k(wall).powi(2)) * (k(board) + k(wall));
        board = wall + flow / area / (0.0272 / (GAP * 1e-3) + glow);
    }
    println!("board {:.1} °C, by hand {board:.1} °C; wall by hand {wall:.1} °C", w.mean());
    assert!(((w.mean() - 20.0) / (board - 20.0) - 1.0).abs() < 0.05, "{} {board}", w.mean());
}

/// Closed cases with fittings inside, as nVent Hoffman measured or summed them up for its customers: how much warmer the
/// air inside gets for the watts on each square foot of all six sides (Spec-00488, read from its picture).
#[test]
fn closed_cases_as_their_maker_says() {
    // A 12 × 8 × 6 inch case.
    let size = [304.8, 203.2, 152.4];
    let feet = 2.0 * (size[0] * size[1] + size[0] * size[2] + size[1] * size[2]) / 92903.04;
    let painted = [(2.0, 9.0), (4.0, 19.0), (6.0, 28.0), (8.0, 36.0), (10.0, 42.0), (12.0, 48.0), (14.0, 53.0), (16.0, 57.0)];
    let plain = [(2.0, 18.0), (4.0, 33.0), (6.0, 48.0), (8.0, 60.0), (10.0, 72.0), (12.0, 83.0), (14.0, 93.0), (16.0, 102.0)];
    let mut worst: f64 = 0.0;
    for (matter, curve) in [("painted steel", painted), ("plastic", painted), ("stainless steel", plain)] {
        for (each, fahrenheit) in curve.into_iter().step_by(2) {
            let used = Use { on_table: false, up: [0.0, 1.0, 0.0], ..Use::default() };
            let (_, w) = warm(bare(200.0, 150.0), [200.0, 150.0], &shut(size, 2.0, &[]), matter, 0.0, used, Air::still(25.0), each * feet);
            let (ours, theirs) = (w.around.as_ref().unwrap().air - 25.0, fahrenheit / 1.8);
            println!("{matter}, {each} W/ft²: {ours:.1} K, they say {theirs:.1} K, {:+.0} %", (ours / theirs - 1.0) * 100.0);
            worst = worst.max((ours / theirs - 1.0).abs());
        }
    }
    assert!(worst < 0.45, "{worst}");
}

/// A part that breaks warms the others, and in a case more than in the open. Also where nothing gets really hot, which is
/// worked out with few cells only.
#[test]
fn a_broken_part_warms_the_others_in_the_case() {
    use ecad_bench::{Ask, How, Settings, Trials};
    let two = |name: &str, value: &str, x: f64, nets: [&str; 2]| {
        let pad = |n: usize, x: f64| format!("(pad \"{n}\" smd rect (at {x} 0) (size 1.2 2.5) (layers \"F.Cu\") (net \"{}\") (pintype \"passive\"))", nets[n - 1]);
        let lib = if name == "J1" { "Connector_BarrelJack:BarrelJack" } else { "Resistor_SMD:R_2512_6332Metric" };
        format!(
            "(footprint \"{lib}\" (layer \"F.Cu\") (at {x} 15) (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.SilkS\")) \
             (property \"Value\" \"{value}\" (at 0 0) (layer \"F.Fab\")) {}{})",
            pad(1, -3.0),
            pad(2, 3.0)
        )
    };
    // 13 mW in R2 turn into 53 mW when R1 is shorted.
    let parts = [two("J1", "5V", 6.0, ["+5V", "GND"]), two("R1", "470", 20.0, ["+5V", "/A"]), two("R2", "470", 34.0, ["/A", "GND"])].concat();
    let board = Board::parse(format!(
        "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) {parts} \
         (gr_rect (start 0 0) (end 40 30) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\")))"
    ))
    .unwrap();
    let device = Device::new(board);
    let mut case = case_of(&shut([46.0, 36.0, 20.0], 2.0, &[]));
    assert!(case.made_of(None, Matter::named("plastic").unwrap()));
    let seat = Seat { axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], origin: [0.0, 0.0, 0.0] };
    let inside = std::sync::Arc::new(Inside::new(case, &device.fitted(), seat, Use::default()));
    let hottest = |settings: &Settings| {
        let trials = Trials::of(device.board.clone(), None, settings, &Ask::default(), &|_, _| true).unwrap();
        let of = |t: &&ecad_bench::Trial| device.board.footprints[t.part as usize].reference() == "R1" && t.how == How::Shorted;
        trials.all.iter().find(of).unwrap().hottest.unwrap()
    };
    let (open, shut) = (hottest(&Settings::default()), hottest(&Settings { case: Some(inside), ..Settings::default() }));
    println!("{open:?} in the open, {shut:?} in the case");
    assert!((shut.2 - 0.053).abs() < 0.002 && shut.1 < 70.0, "{shut:?}");
    assert!(shut.1 > open.1 + 1.0, "{} °C in the case, {} °C in the open", shut.1, open.1);
}
