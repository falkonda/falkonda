//! Files of FreeCAD, IGES and AutoCAD. Those in `tests/data/own` were made for this with FreeCAD, which also measured them; the drawings are made here.
use acadrust::entities::{EntityType, Line, Solid3D, acis::primitives};
use acadrust::{CadDocument, DwgWriter};
use app_engine::{Engine, Order};
use app_exchange::{damage, dwg, open, solid::Measure};

fn file(n: &str) -> Vec<u8> { std::fs::read(format!("{}/tests/data/own/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap() }
/// The solids and the open surfaces of a part.
fn made(p: &app_doc::Part) -> (Vec<Measure>, Vec<Measure>) {
    let b = Engine::default().build(p, &Order::default()).unwrap();
    let of = |sheet: bool| b.bodies.iter().filter(|b| b.body.sheet == sheet).map(|b| Measure::of(&b.body).unwrap()).collect();
    (of(false), of(true))
}
#[track_caller]
fn has(l: &[Measure], volume: f64) { assert!(l.iter().any(|m| (m.volume - volume).abs() < 1e-6 * volume), "no {volume} in {:?}", l.iter().map(|m| m.volume).collect::<Vec<_>>()); }
const PLATE: f64 = 24000.0 - 360.0 * std::f64::consts::PI - 160.0 * (4.0 - std::f64::consts::PI);

#[test]
fn a_part_of_freecad_comes_with_its_steps() {
    let o = open(&file("plate.FCStd"), "plate").unwrap();
    assert_eq!(o.report.short(), "All 5 steps can be edited. The solid is the same as in the file.", "{}", o.report);
    let (l, _) = made(&o.part);
    assert_eq!(l.len(), 1);
    has(&l, PLATE);
}
/// A group that stands there a second time, turned: every object is there, not only the last one.
#[test]
fn every_object_of_freecad_is_there() {
    let o = open(&file("pair.FCStd"), "pair").unwrap();
    assert!(o.report.exact, "{}", o.report);
    assert!(o.report.short().starts_with("All 2 steps can be edited"), "{}", o.report);
    let (l, _) = made(&o.part);
    assert_eq!(l.len(), 4);
    for v in [1000.0, 108.0 * std::f64::consts::PI] { assert_eq!(l.iter().filter(|m| (m.volume - v).abs() < 1e-6 * v).count(), 2); }
    let far = |i: usize| l.iter().map(|m| m.high[i]).fold(f64::MIN, f64::max) - l.iter().map(|m| m.low[i]).fold(f64::MAX, f64::min);
    assert!((far(0) - 30.0).abs() < 1e-3 && (far(1) - 70.0).abs() < 1e-3 && (far(2) - 17.0).abs() < 1e-3, "{} {} {}", far(0), far(1), far(2));
}
/// One sheet that stands in three places, by links to the group that holds it.
#[test]
fn a_sheet_stands_wherever_freecad_has_it() {
    let o = open(&file("sheets.FCStd"), "sheets").unwrap();
    let (l, sheets) = made(&o.part);
    has(&l, 125.0);
    let mut at: Vec<[i64; 3]> = sheets.iter().map(|m| { assert!((m.area - 48.0).abs() < 1e-6); m.low.map(|v| v.round() as i64) }).collect();
    at.sort_unstable();
    assert_eq!(at, [[0, 20, 0], [20, 20, 3], [40, 20, 6]], "{}", o.report);
}
/// A ball that has nothing but holes in it, an arc turned around an axis that it reaches over, and a sheet that stands far off and turned.
#[test]
fn difficult_faces_of_freecad_are_exact() {
    let o = open(&file("ball.FCStd"), "ball").unwrap();
    assert!(o.report.exact, "{}", o.report);
    assert!(o.report.short().starts_with("All 8 steps can be edited"), "{}", o.report);
    let (l, sheets) = made(&o.part);
    // FreeCAD takes these numbers from the shapes in the file
    for v in [4103.031_520_671, 10836.652_356_999] { has(&l, v); }
    let sheet = sheets.iter().find(|m| (m.area - 48.0).abs() < 1e-6).expect("the sheet");
    assert!((sheet.low[0] - 40.0).abs() < 1e-3 && (sheet.high[0] - 40.0).abs() < 1e-3 && (sheet.high[2] - 30.0).abs() < 1e-3 && (sheet.low[2] - 22.0).abs() < 1e-3, "{sheet:?}");
}
/// IGES knows only single faces. They become a solid again.
#[test]
fn faces_of_iges_become_a_solid() {
    let o = open(&file("plate_faces.igs"), "plate").unwrap();
    let (l, sheets) = made(&o.part);
    assert_eq!((l.len(), sheets.len()), (1, 0), "{}", o.report);
    has(&l, PLATE);
}
/// A broken file says that it is broken, or opens and says so.
#[test]
fn broken_files_say_so() {
    let mut all: Vec<(String, Vec<u8>)> = ["plate.FCStd", "pair.FCStd", "plate_faces.igs"].iter().map(|n| (n.to_string(), file(n))).collect();
    all.push(("drawing.dwg".into(), drawing(1, 25.4, true)));
    for (n, b) in all {
        assert_eq!(damage::of(&b), None, "{n}");
        for part in [5, 50, 99] {
            let cut = &b[..b.len() * part / 100];
            let (notes, solids) = if dwg::is_one(cut) { dwg::open(cut, "x").map(|d| (d.notes, 0)) } else { open(cut, "x").map(|o| (o.report.notes, o.report.solids)) }.unwrap_or_else(|e| (vec![e.0], 0));
            let known = !dwg::is_one(cut) && app_exchange::Kind::of(cut).is_none();
            assert!(known || notes.iter().any(|n| n.starts_with(damage::SAYS)), "{n} with {part} % ({solids} solids) says {notes:?}");
        }
    }
}

/// A box of 10 by 20 by 30 units, whose body says how many millimetres it takes a unit for, and a line if there is one.
fn drawing(unit: i16, body: f64, line: bool) -> Vec<u8> {
    let mut d = CadDocument::new();
    d.header.insertion_units = unit;
    let text = primitives::build_box([5.0, 10.0, 15.0], 10.0, 20.0, 30.0).to_sat_string();
    let text: Vec<String> = text.lines().enumerate().map(|(i, l)| if i == 2 { format!("{body} {}", l.split_once(' ').unwrap().1) } else { l.to_string() }).collect();
    let mut s = Solid3D::new();
    s.set_sat_data(&text.join("\n"));
    d.add_entity(EntityType::Solid3D(s)).unwrap();
    if line { d.add_entity(EntityType::Line(Line::from_coords(0.0, 0.0, 0.0, 50.0, 0.0, 0.0))).unwrap(); }
    DwgWriter::write_to_vec(&d).unwrap()
}
/// A solid has the units of its drawing, whatever is written in its body.
#[test]
fn solids_in_drawings_have_the_right_size() {
    for (unit, mm) in [(1, 25.4), (4, 1.0), (6, 1000.0), (0, 1.0)] {
        for body in [1.0, 25.4, 10.0] {
            let d = dwg::open(&drawing(unit, body, false), "box").unwrap();
            assert!(d.dxf.is_none());
            let (l, _) = made(&d.part.unwrap().part);
            assert_eq!(l.len(), 1);
            has(&l, 6000.0 * f64::powi(mm, 3));
        }
    }
}
#[test]
fn what_is_drawn_beside_a_solid_comes_too() {
    let d = dwg::open(&drawing(4, 1.0, true), "box").unwrap();
    assert!(d.part.is_some());
    let t = String::from_utf8(d.dxf.unwrap()).unwrap();
    assert!(t.contains("LINE") && t.contains("50"));
}
