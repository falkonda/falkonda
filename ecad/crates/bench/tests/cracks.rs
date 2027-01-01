//! Which solder joints of a board crack first. The rules themselves are held against published tests in `src/cracks`.

mod common;

use common::board;
use ecad_bench::cracks::rules::{WITH_LEAD, WITHOUT_LEAD};
use ecad_bench::cracks::{Cause, Held, Help, Joints, Row, Use, Way, What};
use ecad_bench::{Bench, Settings};
use ecad_intent::Intent;
use ecad_roles::Roles;
use ecad_rules::{NoShapes, Rules};

/// Two pads `apart` mm from each other, each as wide as the part, and the body between them.
fn chip(lib: &str, name: &str, value: &str, at: [f64; 3], [long, wide]: [f64; 2]) -> String {
    let [x, y, turned] = at;
    let pad = |n: u32, x: f64| format!(r#"(pad "{n}" smd rect (at {x} 0 {turned}) (size 1 {wide}) (layers "F.Cu") (net "N{n}") (pintype "passive"))"#);
    format!(
        r#"(footprint "{lib}" (layer "F.Cu") (at {x} {y} {turned}) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
        (property "Value" "{value}" (at 0 0) (layer "F.Fab"))
        (fp_rect (start -{0} -{1}) (end {0} {1}) (stroke (width 0.1)) (fill none) (layer "F.Fab")) {2} {3})"#,
        long / 2.0, wide / 2.0, pad(1, -long / 2.0), pad(2, long / 2.0)
    )
}

/// Ten by ten balls, 1 mm from each other.
fn balls(name: &str, x: f64, y: f64) -> String {
    let pads: String = (0..100).map(|i| format!(
        r#"(pad "{}{}" smd circle (at {} {}) (size 0.4 0.4) (layers "F.Cu") (net "B{i}") (pintype "bidirectional"))"#,
        char::from(b'A' + (i / 10) as u8), i % 10 + 1, f64::from(i % 10) - 4.5, f64::from(i / 10) - 4.5
    )).collect();
    format!(
        r#"(footprint "Package_BGA:BGA-100_11x11mm_P1.0mm" (layer "F.Cu") (at {x} {y}) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
        (property "Value" "Logic" (at 0 0) (layer "F.Fab")) (fp_rect (start -5.5 -5.5) (end 5.5 5.5) (stroke (width 0.1)) (fill none) (layer "F.Fab")) {pads})"#
    )
}

fn hole(name: &str, x: f64, y: f64) -> String {
    format!(
        r#"(footprint "MountingHole:MountingHole_3.2mm_M3" (layer "F.Cu") (at {x} {y}) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
        (property "Value" "MountingHole" (at 0 0) (layer "F.Fab")) (pad "" np_thru_hole circle (at 0 0) (size 3.2 3.2) (drill 3.2) (layers "*.Cu" "*.Mask")))"#
    )
}

fn holes() -> Vec<String> {
    [(5.0, 5.0), (95.0, 5.0), (5.0, 75.0), (95.0, 75.0)].iter().zip(1..).map(|(p, i)| hole(&format!("H{i}"), p.0, p.1)).collect()
}

fn joints(parts: &[String], setup: &str) -> Result<Joints, String> {
    let edge = r#"(gr_rect (start 0 0) (end 100 80) (stroke (width 0.1)) (layer "Edge.Cuts"))"#.to_owned();
    let all: Vec<String> = [setup.to_owned(), edge].into_iter().chain(parts.iter().cloned()).collect();
    let board = board(&all);
    let roles = Roles::of(&board);
    let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
    let settings = Settings::default();
    let bench = Bench::new(&board, &roles, &intent, &settings);
    let body = bench.warm_body().unwrap();
    bench.joints(&body, bench.run_all(&body).as_ref().map_err(|e| e.to_string()))
}

fn usual() -> Vec<String> {
    let mut all = holes();
    all.extend([
        balls("U1", 50.0, 40.0),
        chip("Resistor_SMD:R_2512_6332Metric", "R1", "1", [30.0, 60.0, 0.0], [6.3, 3.2]),
        chip("Resistor_SMD:R_0402_1005Metric", "R2", "1k", [30.0, 20.0, 0.0], [1.0, 0.5]),
        chip("Capacitor_SMD:C_1812_4532Metric", "C1", "10uF", [11.0, 11.0, 45.0], [4.5, 3.2]),
        chip("Capacitor_SMD:C_1812_4532Metric", "C2", "1nF", [89.0, 11.0, -45.0], [4.5, 3.2]),
    ]);
    all
}

const THICK: &str = "(general (thickness 1.6))";

fn row<'a>(joints: &Joints, rows: &'a [Row], name: &str) -> &'a Row {
    rows.iter().find(|r| joints.name(joints.all[r.joint].part) == name).unwrap_or_else(|| panic!("no {name}"))
}

#[test]
fn the_largest_goes_first_and_every_use_has_an_answer() {
    let j = joints(&usual(), THICK).unwrap();
    assert_eq!(j.held, Held::Screws(4));
    let under = |key: &str| j.under(&Use::named(key).unwrap(), WITHOUT_LEAD);
    for how in Use::all() {
        let rows = j.under(&how, WITHOUT_LEAD);
        assert_eq!(rows.len(), 5);
        assert!(rows.iter().all(|r| r.years.is_some_and(|y| y[0] > 0.0 && y[0] < y[1])), "{rows:?}");
        assert!(rows.iter().all(|r| r.falls.is_some() == how.fall.is_some() && r.shaking.is_some() == how.shake.is_some()));
        assert!(j.sums_up(&rows, &how).contains(how.says), "{}", j.sums_up(&rows, &how));
    }
    let car = under("car");
    let years = |rows: &[Row], n: &str| row(&j, rows, n).years.unwrap()[0];
    // A long chip lasts much less than a short one, and hotter is worse.
    assert!(years(&car, "R2") > 10.0 * years(&car, "R1"), "{car:?}");
    assert!(years(&under("bonnet"), "R1") < years(&car, "R1") / 2.0);
    // In a fall it is the chip on balls in the middle, and solder with lead shakes longer.
    let pocket = under("pocket");
    assert_eq!(j.name(j.all[Joints::by_falls(&pocket)[0].joint].part), "U1");
    let with = j.under(&Use::named("truck").unwrap(), WITH_LEAD);
    let without = under("truck");
    assert!(row(&j, &with, "U1").shaking.unwrap() > 2.0 * row(&j, &without, "U1").shaking.unwrap());
}

#[test]
fn a_ceramic_capacitor_beside_a_screw_is_found_and_helped() {
    let j = joints(&usual(), THICK).unwrap();
    let how = Use::named("desk").unwrap();
    let rows = j.under(&how, WITHOUT_LEAD);
    let bent = |n: &str| row(&j, &rows, n).bent;
    // C1 stands beside a screw. C2 is as large and as near, but of ceramic that bears more.
    let near = bent("C1").unwrap();
    assert!(near[0] > 0.1 && near[1] > near[0] && bent("C2").is_none() && bent("R1").is_none(), "{near:?}");
    let helps = j.helps(row(&j, &rows, "C1"), Cause::Bent, &how, WITHOUT_LEAD);
    let of = |what: &str| helps.iter().find(|h| h.what.says().contains(what)).unwrap_or_else(|| panic!("no {what} in {helps:?}"));
    assert!(of("smaller").gain.unwrap() > 1.25 && of("ends that give").gain.is_none());
    // Moved as told, it is as safe as told.
    let mut moved = usual();
    moved[7] = chip("Capacitor_SMD:C_1812_4532Metric", "C1", "10uF", [11.0, 16.0, 45.0], [4.5, 3.2]);
    let other = joints(&moved, THICK).unwrap();
    let rows = other.under(&how, WITHOUT_LEAD);
    let worst = |b: [f64; 2]| b[0].max(b[1]);
    let got = worst(near) / worst(row(&other, &rows, "C1").bent.unwrap());
    let told = of("move it 5 mm down").gain.unwrap();
    assert!((got / told - 1.0).abs() < 0.1, "{got} instead of {told}");
}

#[test]
fn what_helps_keeps_what_it_promises() {
    let j = joints(&usual(), THICK).unwrap();
    // How much longer U1 lasts on another board than on the first.
    let (truck, pocket) = (Use::named("truck").unwrap(), Use::named("pocket").unwrap());
    let shaking = |j: &Joints| row(j, &j.under(&truck, WITHOUT_LEAD), "U1").shaking.unwrap();
    let falls = |j: &Joints| row(j, &j.under(&pocket, WITHOUT_LEAD), "U1").falls.unwrap()[1];
    let helps = |how: &Use, cause| j.helps(row(&j, &j.under(how, WITHOUT_LEAD), "U1"), cause, how, WITHOUT_LEAD);
    let of = |helps: &[Help], what: &str| *helps.iter().find(|h| h.what.says().contains(what)).unwrap_or_else(|| panic!("no {what} in {helps:?}"));

    let told = helps(&truck, Cause::Shaking);
    assert!(told.iter().any(|h| h.what == What::Glue && h.gain.is_none()));
    // A thicker board, made as told.
    let thick = joints(&usual(), "(general (thickness 2))").unwrap();
    let (got, gain) = (shaking(&thick) / shaking(&j), of(&told, "a board of 2 mm").gain.unwrap());
    assert!((got / gain - 1.0).abs() < 0.02, "{got} instead of {gain}");
    // One more screw, put where it is told.
    let screw = of(&told, "one more screw");
    let What::Screw(at) = screw.what else { panic!("{screw:?}") };
    let mut more = usual();
    more.push(hole("H5", at[0], at[1]));
    let held = joints(&more, THICK).unwrap();
    assert_eq!(held.held, Held::Screws(5));
    let got = shaking(&held) / shaking(&j);
    assert!(got > screw.gain.unwrap() / 2.0 && got > 1.5, "{got} instead of {screw:?}");
    // In a fall a thicker board doesn't help one as soft as this, and that isn't told. Another place does.
    let told = helps(&pocket, Cause::Fall);
    assert!(told.iter().all(|h| !matches!(h.what, What::Thicker(..))), "{told:?}");
    let place = of(&told, "move it");
    let What::Move(far, Way::Right) = place.what else { panic!("{place:?}") };
    let mut other = usual();
    other[4] = balls("U1", 50.0 + far, 40.0);
    let got = falls(&joints(&other, THICK).unwrap()) / falls(&j);
    assert!((got / place.gain.unwrap() - 1.0).abs() < 0.2, "{got} instead of {place:?}");
}

#[test]
fn nothing_is_left_out_in_silence() {
    let mut parts = usual();
    parts.push(chip("Connector_JST:JST_PH_S2B", "J1", "Plug", [70.0, 20.0, 0.0], [4.0, 4.0]));
    parts.push(chip("RF_Module:ESP32-WROOM-32", "U2", "ESP32", [70.0, 60.0, 0.0], [25.0, 18.0]));
    let j = joints(&parts, THICK).unwrap();
    let unknown: Vec<&str> = j.unknown.iter().flat_map(|u| &u.1).map(|p| j.name(*p)).collect();
    assert_eq!(unknown, ["J1", "U2"]);
    assert_eq!(j.all.len() + unknown.len() + 4, parts.len());
    let rows = j.under(&Use::named("truck").unwrap(), WITHOUT_LEAD);
    let csv = j.csv(&rows);
    assert_eq!(csv.lines().count(), 1 + 7);
    let commas = |l: &str| l.split('"').step_by(2).map(|t| t.matches(',').count()).sum::<usize>();
    assert!(csv.lines().all(|l| commas(l) == commas(csv.lines().next().unwrap())), "{csv}");
}

#[test]
fn other_boards() {
    let of = |material: &str| format!(r#"{THICK} (setup (stackup (layer "F.Cu" (type "copper")) (layer "dielectric 1" (type "core") (thickness 1.5) (material "{material}")) (layer "B.Cu" (type "copper"))))"#);
    let how = Use::named("outside").unwrap();
    let years = |j: &Joints| row(j, &j.under(&how, WITHOUT_LEAD), "R1").years.unwrap()[1];
    // Aluminium grows more, so chips of ceramic last less long on it.
    let (usual_board, metal) = (joints(&usual(), &of("FR4")).unwrap(), joints(&usual(), &of("Aluminum")).unwrap());
    assert!(years(&metal) < years(&usual_board) / 2.0, "{} {}", years(&metal), years(&usual_board));
    assert!(joints(&usual(), &of("Polyimide")).is_err_and(|e| e.contains("bends")));
    // Without holes for screws it says what it takes instead, and that screws would help.
    let bare = joints(&usual()[4..], THICK).unwrap();
    assert_eq!(bare.held, Held::Sides);
    let how = Use::named("pocket").unwrap();
    let rows = bare.under(&how, WITHOUT_LEAD);
    assert!(rows.iter().all(|r| r.bent.is_none_or(|b| b[0] == 0.0)));
}

#[test]
fn a_use_in_words_or_numbers() {
    assert_eq!(Use::named("Under the bonnet").unwrap().key, "bonnet");
    assert!(Use::named("car").unwrap().key == "car" && Use::named("boat").is_none() && Use::named("").is_none() && Use::named("x").is_none());
    for odd in ["1e6=2/day", "1e999=1/day", "-60=2/day", "60=0/day", "900=1/day", "=", "nan=1/day"] {
        assert!(Use::nothing().warm(odd).is_err(), "{odd}");
    }
    for odd in ["-1", "1e300", "1e-300", "nan", "high"] {
        assert!(Use::nothing().falls(odd).is_err(), "{odd}");
    }
    let mut own = Use::nothing();
    own.warm("60=2/day").unwrap();
    let told = own.clone();
    own.warm("60 °C, 2 a day").unwrap();
    assert_eq!(own, told);
    own.shaken("3@120=20").unwrap();
    let told = own.clone();
    own.shaken("3 g, 120 Hz, 20 hours").unwrap();
    assert_eq!(own, told);
    own.falls("1.5m").unwrap();
    assert_eq!((own.warmth.air, own.warmth.a_year.round(), own.fall), (60.0, 731.0, Some(1.5)));
    assert!(own.sums_up().contains("3 g at 120 Hz for 20 hours"), "{}", own.sums_up());
    own.shaken("10:0.015,40:0.015,500:0.00015=30").unwrap();
    // The lorry of MIL-STD-810 is 1.04 g in all.
    assert!(own.sums_up().contains("1.0 g for 30 hours"), "{}", own.sums_up());
    for wrong in ["60", "x=2/day", "60=often", "-5=1/day", "nan=1/day"] {
        assert!(own.warm(wrong).is_err(), "{wrong}");
    }
    for wrong in ["3@120", "3@0=5", "10:1=5", "40:1,10:1=5", "3@120=-1", "inf@1=1"] {
        assert!(own.shaken(wrong).is_err(), "{wrong}");
    }
    for wrong in ["-1", "far", "900"] {
        assert!(own.falls(wrong).is_err(), "{wrong}");
    }
}
