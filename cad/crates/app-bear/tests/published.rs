//! What others have published, and what comes out here. Each line of a test is one number of an example: within 5 % unless the line says why not.
//! `cargo test -p app-bear --test published -- --nocapture` prints them all.
use app_bear::bearing::{self, Clean, Duty, Kind, Oil, Rolling, Stretch};
use app_bear::bolt::{self, End, Head, Joint, Layer, Thread};
use app_bear::fit::{Key, Press};
use app_bear::notch::{self, Cut, Line, Notch};
use app_bear::shaft::{Load, Mark, Piece, Shaft, Support, Use};
use app_bear::spring::{self, Ends, Pull, Push, Stands, Twist, Work};
use app_bear::stuff::{Kind as Made, Steel};

struct Book { name: &'static str, bad: Vec<String> }
impl Book {
    fn of(name: &'static str) -> Self { println!("\n{name}"); Self { name, bad: Vec::new() } }
    fn near(&mut self, what: &str, got: f64, want: f64) { self.within(what, got, want, 5.0, ""); }
    /// The reason stands beside everything that is further off.
    fn within(&mut self, what: &str, got: f64, want: f64, percent: f64, why: &str) {
        let off = (got / want - 1.0) * 100.0;
        println!("  {what:34} {got:>12.4} published {want:>12.4} {off:>+6.1} % {why}");
        if off.abs() > percent || !off.is_finite() { self.bad.push(format!("{what}: {got} instead of {want}, {off:+.1} %")); }
    }
}
impl Drop for Book { fn drop(&mut self) { if !std::thread::panicking() { assert!(self.bad.is_empty(), "{}: {:#?}", self.name, self.bad); } } }

// ---------------------------------------------------------------------------------------------------------------- shafts
// Shigley's Mechanical Engineering Design, 8th edition, chapter 7. Inches, pounds and psi go together just as mm, N and N/mm² do.

fn inch_steel() -> Steel { Steel { key: "", name: "", kind: Made::Tempered, breaks: 68_000.0, yields: 57_000.0, reference: 16.0, stiff: 30e6, dense: 7.83 } }
const BOOK: Use = Use { turns: true, swings: 0.0, shock: 1.0, peak: 1.0, rough: 1.0, shears: false };

#[test]
fn shaft_7_1_shoulder() {
    let mut b = Book::of("Shigley example 7-1: a shoulder, four lines");
    let c = Cut { along: (0.0, 0.0), bend: (1260.0, 0.0), twist: (0.0, 1100.0) };
    let f = |l| notch::american(l, &c, 1.1, 1.58, 1.39, 29_300.0, 105_000.0, 82_000.0);
    b.near("Goodman", f(Line::Goodman), 1.62);
    b.near("Gerber", f(Line::Gerber), 1.87);
    b.near("Ellipse (ASME)", f(Line::Ellipse), 1.88);
    b.near("Soderberg", f(Line::Soderberg), 1.56);
    b.near("yield", notch::american_yield(&c, 1.1, 1.58, 1.39, 82_000.0), 4.48);
}
/// The countershaft of examples 7-2 and 7-3, from the left end of the shaft at 0.
fn countershaft() -> Shaft {
    let p = |from: f64, to: f64, d: f64| Piece { long: to - from, d, bore: 0.0, round: 0.1 };
    Shaft {
        pieces: vec![p(0.0, 1.25, 1.0), p(1.25, 2.0, 1.4), p(2.0, 3.5, 1.625), p(3.5, 7.5, 2.0), p(7.5, 9.5, 1.625), p(9.5, 10.25, 1.4), p(10.25, 11.5, 1.0)],
        marks: Vec::new(),
        loads: vec![Load { at: 2.75, across: [-197.0, 540.0], twist: 3240.0, ..Load::default() }, Load { at: 8.5, across: [-885.0, -2431.0], twist: -3240.0, ..Load::default() }],
        supports: vec![Support { at: 0.75, along: true }, Support { at: 10.75, along: false }],
    }
}
#[test]
fn shaft_7_2_countershaft() {
    let mut b = Book::of("Shigley example 7-2: forces in a countershaft, its weak places");
    let s = countershaft();
    let (line, holds) = s.bend(&inch_steel(), &BOOK, 60).unwrap();
    b.near("bearing A, across y", holds[0][0], 356.7);
    b.near("bearing A, across z", holds[0][1].abs(), 115.0);
    b.near("bearing B, across y", holds[1][0], 725.3);
    b.near("bearing B, across z", holds[1][1], 1776.0);
    let at = |x: f64| s.at(&line, x).unwrap().bends();
    b.near("bending at gear J", at(8.5), 4316.0);
    b.near("bending at shoulder I", at(7.5), 3651.0);
    b.near("bending at groove K", at(9.5), 2398.0);
    let cut = |m: f64, t: f64| Cut { along: (0.0, 0.0), bend: (m, 0.0), twist: (0.0, t) };
    b.near("shoulder I, 1020 CD", notch::american(Line::Goodman, &cut(at(7.5), 3240.0), 1.625, 1.49, 1.33, 25_100.0, 68_000.0, 57_000.0), 1.55);
    b.near("keyway, 1020 CD", notch::american(Line::Goodman, &cut(3750.0, 3240.0), 1.625, 1.74, 2.8, 25_100.0, 68_000.0, 57_000.0), 1.12);
    b.near("keyway, 1050 CD", notch::american(Line::Goodman, &cut(3750.0, 3240.0), 1.625, 1.82, 2.8, 33_300.0, 100_000.0, 84_000.0), 1.49);
    b.near("ring groove K, 1050 CD", notch::american(Line::Goodman, &cut(at(9.5), 0.0), 1.625, 3.15, 1.0, 33_300.0, 100_000.0, 84_000.0), 1.86);
}
#[test]
fn shaft_7_3_bending() {
    let mut b = Book::of("Shigley example 7-3: how the countershaft bends");
    let s = countershaft();
    let (line, _) = s.bend(&inch_steel(), &BOOK, 60).unwrap();
    let at = |x: f64| *s.at(&line, x).unwrap();
    b.near("tilt in the left bearing", at(0.75).tilts(), 0.000501);
    b.near("tilt in the right bearing", at(10.75).tilts(), 0.001095);
    b.near("tilt of the left gear", at(2.75).tilts(), 0.000414);
    b.near("tilt of the right gear", at(8.5).tilts(), 0.000426);
    b.near("sag at the left gear", at(2.75).sags(), 0.0009155);
    b.near("sag at the right gear", at(8.5).sags(), 0.0017567);
}
#[test]
fn shaft_7_5_whipping() {
    let mut b = Book::of("Shigley example 7-5: the speed at which it whips");
    // here with mm, kg and N, because masses take part: 1 in, 31 in, 35 lbf at 7 in, 55 lbf at 20 in
    let (inch, pound) = (25.4, 0.453_592);
    let steel = Steel { stiff: 30e6 * 0.006_894_757, dense: 0.282 * pound * 1000.0 / 16.387_064, ..inch_steel() };
    let s = |masses: bool| Shaft { pieces: vec![Piece { long: 31.0 * inch, d: inch, bore: 0.0, round: 0.0 }], marks: Vec::new(), loads: if masses { vec![Load { at: 7.0 * inch, mass: 35.0 * pound, ..Load::default() }, Load { at: 20.0 * inch, mass: 55.0 * pound, ..Load::default() }] } else { Vec::new() }, supports: vec![Support { at: 0.0, along: true }, Support { at: 31.0 * inch, along: false }] };
    b.near("with both weights and its own", s(true).whips(&steel, &BOOK, 1)[0], 1120.0);
    b.near("the shaft alone", s(false).whips(&steel, &BOOK, 1)[0], 4970.0);
    let one = |at: f64| { let q = Shaft { loads: vec![Load { at: at * inch, across: [1.0, 0.0], ..Load::default() }], ..s(false) }; let (l, _) = q.bend(&steel, &BOOK, 60).unwrap(); (q.at(&l, 7.0 * inch).unwrap().sag[0], q.at(&l, 20.0 * inch).unwrap().sag[0]) };
    let per = 4.448_222 / inch;
    b.near("give at 7 in for a force there", one(7.0).0 * per, 2.061e-4);
    b.near("give at 20 in for a force there", one(20.0).1 * per, 3.534e-4);
    b.near("give at 7 in for a force at 20 in", one(20.0).0 * per, 2.224e-4);
}
#[test]
fn shaft_7_6_key_and_fit() {
    let mut b = Book::of("Shigley example 7-6: a key; Hamrock 11.3: a stepped shaft");
    let one = Key { d: 1.4375, wide: 0.375, high: 0.375, deep: 0.1875, long: 1.0 }.check(4200.0, 1, 65_000.0, 65_000.0);
    b.near("length against shearing, in", 2.8 / one.safe_shear, 1.16);
    b.near("length against crushing, in", 2.8 / one.safe_press, 1.34);
    // Lamé, by the book's own sums 7-39: 2 in, hub 4 in wide, 0.001 in over, both of steel
    let p = Press { d: 2.0, bore: 0.0, outer: 4.0, long: 2.0, hub: (30e6, 0.292), shaft: (30e6, 0.292) }.check(0.001, 0.2);
    b.near("pressure of a press fit", p.press, 30e6 * 0.001 / (2.0 * 8.0) * ((16.0 - 4.0) * 4.0 / 16.0));
}
/// The factors of DIN 743 against the curves of Peterson that Shigley prints: no example of DIN 743 with numbers was found in the open.
#[test]
fn shaft_notches_by_shape() {
    let mut b = Book::of("DIN 743-2 against Peterson's curves (Shigley, figures A-15-8 and A-15-9)");
    let soft = Steel { breaks: 470.0, yields: 400.0, stiff: 210_000.0, ..inch_steel() };
    let a = notch::factors(Notch::Shoulder { r: 4.0, big: 50.0 }, &soft, 40.6).1.unwrap();
    b.within("shoulder bent, r/d 0.1, D/d 1.23", a[1], 1.6, 12.0, "DIN's fit lies above the curve");
    b.within("shoulder twisted", a[2], 1.35, 12.0, "");
}

// -------------------------------------------------------------------------------------------------------------- bearings
// JTEKT (Koyo), "Applied calculation examples" of its catalogue for rolling bearings.

const fn koyo(kind: Kind, name: &'static str, n: [f64; 9]) -> Rolling { Rolling { kind, name, bore: n[0], outer: n[1], wide: n[2], c: n[3], c0: n[4], f0: n[5], e: n[6], y: n[7], y0: n[8], grease: 9000.0, oil: 11_000.0, mass: 0.6, centre: 0.0 } }
const K6308: Rolling = koyo(Kind::Deep, "6308", [40.0, 90.0, 23.0, 50_900.0, 24_000.0, 13.2, 0.0, 0.0, 0.0]);
fn runs(speed: f64, across: f64, along: f64, hours: f64) -> Duty { Duty { stretches: vec![Stretch { share: 1.0, speed, across, along }], hours, ..Duty::default() } }

#[test]
fn bearing_1_2_ball() {
    let mut b = Book::of("JTEKT examples 1 and 2: life of a 6308");
    b.near("across alone, h", bearing::life(&K6308, &runs(800.0, 3500.0, 0.0, 1.0)).unwrap().basic, 64_100.0);
    let e = K6308.equal(3500.0, 1000.0).unwrap();
    b.near("e", e.e, 0.24);
    b.near("Y", e.y, 1.82);
    b.near("both ways, P", e.p, 3780.0);
    b.near("both ways, h", bearing::life(&K6308, &runs(800.0, 3500.0, 1000.0, 1.0)).unwrap().basic, 50_900.0);
}
#[test]
fn bearing_3_modern_life() {
    let mut b = Book::of("JTEKT example 3: modern life of the same with oil, 96 of 100");
    let oil = Oil { grade: 68.0, warm: 70.0, grease: false, clean: Clean::Usual };
    b.near("oil VG 68 at 70 °C, mm²/s", oil.thick(), 20.0);
    b.near("thick enough", bearing::thick_enough(K6308.middle(), 800.0), 21.7);
    let a = bearing::modern(Kind::Deep, 0.92, 0.5, 1_850.0, 3780.0);
    b.near("a_ISO", a, 7.7);
    b.near("modern life, h", 50_900.0 * bearing::sure(96.0) * a, 216_000.0);
    b.within("by C0/22 instead of its maker's C_u", K6308.endless(), 1_850.0, 50.0, "the simple way of ISO 281 gives a lower one, so less life is promised");
}
#[test]
fn bearing_4_tapered_pair() {
    let mut b = Book::of("JTEKT example 4: two tapered ones against each other");
    let a = koyo(Kind::Taper, "30207", [35.0, 72.0, 18.25, 68_800.0, 70_700.0, 0.0, 0.37, 1.60, 0.88]);
    let c = koyo(Kind::Taper, "30209", [45.0, 85.0, 20.75, 83_900.0, 89_700.0, 0.0, 0.40, 1.48, 0.81]);
    let (fa, fb) = bearing::pair((5200.0, 1.60), (6800.0, 1.48), 1600.0);
    // the push goes from A to B: B takes it
    b.near("P of A", a.equal(5200.0, fa).unwrap().p, 5200.0);
    b.near("P of B", c.equal(6800.0, fb).unwrap().p, 7493.0);
    let turns = |r: &Rolling, p: f64| (r.c / p).powf(r.kind.power());
    b.near("life of A, million turns", turns(&a, 5200.0), 5480.0);
    b.near("life of B, million turns", turns(&c, c.equal(6800.0, fb).unwrap().p), 3140.0);
}
#[test]
fn bearing_5_6_choosing() {
    let mut b = Book::of("JTEKT examples 5 and 6: choosing one");
    let small = koyo(Kind::Deep, "6205", [25.0, 52.0, 15.0, 17_500.0, 9_300.0, 12.8, 0.0, 0.0, 0.0]);
    b.near("least C for 2 kN, 10 000 h, N", bearing::needed(Kind::Deep, small.equal(2000.0, 300.0).unwrap().p, 1600.0, 10_000.0, 1.0), 19_730.0);
    let big = koyo(Kind::Deep, "6309", [45.0, 100.0, 25.0, 61_100.0, 29_500.0, 13.3, 0.0, 0.0, 0.0]);
    b.near("6309, P", big.equal(4000.0, 2400.0).unwrap().p, 5940.0);
    b.near("6309, h", bearing::life(&big, &runs(1000.0, 4000.0, 2400.0, 1.0)).unwrap().basic, 18_100.0);
    b.near("6308, h", bearing::life(&K6308, &runs(1000.0, 4000.0, 2400.0, 1.0)).unwrap().basic, 11_500.0);
}
#[test]
fn bearing_8_gear_shaft() {
    let mut b = Book::of("JTEKT example 8: what comes on the bearings of a gear shaft");
    // 150 kW at 1000 turns; both gears straight with 20°; 1.5 for the load and 1.2 for the gears
    let t = 9_550_000.0 * 150.0 / 1000.0;
    let (k1, k2) = (1.5 * 1.2 * t * 2.0 / 360.0, 1.5 * 1.2 * t * 2.0 / 180.0);
    let tan = 20f64.to_radians().tan();
    let s = Shaft { pieces: vec![Piece { long: 360.0, d: 50.0, bore: 0.0, round: 0.0 }], marks: Vec::new(), loads: vec![Load { at: 95.0, across: [k1, k1 * tan], ..Load::default() }, Load { at: 245.0, across: [k2, -k2 * tan], ..Load::default() }], supports: vec![Support { at: 0.0, along: true }, Support { at: 360.0, along: false }] };
    let (_, h) = s.bend(&Steel { stiff: 210_000.0, ..inch_steel() }, &BOOK, 40).unwrap();
    b.within("bearing A, N", h[0][0].hypot(h[0][1]), 19_703.0, 5.0, "");
    b.within("bearing B, N", h[1][0].hypot(h[1][1]), 23_971.0, 5.0, "");
}

// ----------------------------------------------------------------------------------------------------------------- bolts
// The five examples B1 to B5 of VDI 2230-1, with the numbers that the program SR1+ of Hexagon prints for them.

fn grade(name: &str, stiff: f64) -> bolt::Grade { bolt::Grade { stiff, ..*bolt::grade(name).unwrap() } }
fn layer(thick: f64, outer: f64, stiff: f64, bears: f64) -> Layer { Layer { thick, outer, stiff, bears, grows: 11.5e-6 } }

#[test]
fn bolt_b1_piston_rod() {
    let mut b = Book::of("VDI 2230 B1: piston and rod, M12 x 60 - 10.9");
    let j = Joint { thread: Thread { d: 12.0, pitch: 1.75 }, grade: grade("10.9", 210_000.0), head: Head::Cap, seat: 17.23, shank: vec![(24.0, 12.0)], free: 18.0, bore: 0.0, hole: 13.5, layers: vec![layer(42.0, 80.0, 205_000.0, 1300.0)], end: End::Tapped { stiff: 205_000.0, breaks: 700.0, deep: 18.0, wide: 25.0 }, bending: None };
    let d = bolt::Duty { pull: (24_900.0, 0.0), keep: 1000.0, enters: 0.35, scatter: 1.8, thread_rubs: 0.10, head_rubs: 0.10, settles: Some(8.0), ..bolt::Duty::default() };
    let f = j.check(&d);
    b.near("bolt gives, 1e-6 mm/N", f.bolt_gives * 1e6, 2.882);
    b.near("parts give, 1e-6 mm/N", f.parts_give * 1e6, 0.422);
    b.near("cone, degrees", f.cone, 29.5);
    b.near("share of the bolt", f.takes, 0.063);
    b.near("lost by settling", f.lost, 2421.0);
    b.near("force it may have", f.may, 64_902.0);
    b.near("force needed", f.most, 48_164.0);
    b.near("torque, Nm", f.torque / 1000.0, 109.0);
    b.near("left between the parts", f.left, 10_299.0);
    b.near("stress while it works", f.stress, 823.0);
    b.within("swing of the stress", f.swings, 9.0, 7.0, "printed without decimals");
    b.near("yield", f.safe_yield, 1.14);
    b.near("pressure under the head", f.pressure, 738.0);
    b.near("under the head", f.safe_press, 1.76);
}
#[test]
fn bolt_b2_coupling() {
    let mut b = Book::of("VDI 2230 B2: coupling, twelve M16 x 80 - 10.9 that only rub");
    let j = Joint { thread: Thread { d: 16.0, pitch: 2.0 }, grade: grade("10.9", 210_000.0), head: Head::Hex, seat: 22.5, shank: vec![(42.0, 16.0)], free: 18.0, bore: 0.0, hole: 17.5, layers: vec![layer(30.0, 99.0, 110_000.0, 850.0), layer(30.0, 99.0, 110_000.0, 850.0)], end: End::Nut { wide: 22.5 }, bending: None };
    let on = bolt::share(&(0..12).map(|i| { let a = f64::from(i) * std::f64::consts::TAU / 12.0; [129.0 * a.cos(), 129.0 * a.sin()] }).collect::<Vec<_>>(), [0.0; 3], [0.0; 3], [0.0, 0.0, 13e6]);
    b.near("across each", on[3].1, 8398.0);
    let f = j.check(&bolt::Duty { shove: on[3].1, parts_rub: 0.15, rough: 8.0, ..bolt::Duty::default() });
    b.near("force needed between the parts", f.needs, 55_986.0);
    b.near("bolt gives, 1e-6 mm/N", f.bolt_gives * 1e6, 2.195);
    b.within("parts give, 1e-6 mm/N", f.parts_give * 1e6, 0.783, 6.0, "the example counts the small chamfer at the hole");
    b.near("cone, degrees", f.cone, 30.9);
    b.near("lost by settling", f.lost, 3694.0);
    b.near("force it may have", f.may, 118_931.0);
    b.near("torque, Nm", f.torque / 1000.0, 303.4);
    b.near("force needed", f.most, 95_488.0);
    b.near("left between the parts", f.left, 70_638.0);
    b.near("yield", f.safe_yield, 1.18);
    b.within("under the head", f.safe_press, 1.08, 6.0, "the example takes the chamfer off the ring");
    b.near("against sliding", f.safe_slide, 1.26);
    b.near("against shearing", f.safe_shear, 12.03);
}
#[test]
fn bolt_b3_flywheel() {
    let mut b = Book::of("VDI 2230 B3: flywheel, hollow bolt M27 x 2 x 36 - 8.8");
    let j = Joint { thread: Thread { d: 27.0, pitch: 2.0 }, grade: grade("8.8", 210_000.0), head: Head::Cap, seat: 36.0, shank: vec![(1.5, 27.0), (14.5, 24.0)], free: 0.0, bore: 16.0, hole: 28.0, layers: vec![layer(1.5, 40.0, 205_000.0, 710.0), layer(7.0, 72.0, 205_000.0, 1300.0), layer(7.5, 50.0, 205_000.0, 1300.0)], end: End::Tapped { stiff: 205_000.0, breaks: 1000.0, deep: 20.0, wide: 0.0 }, bending: None };
    let f = j.check(&bolt::Duty { shove: 5641.0, parts_rub: 0.10, thread_rubs: 0.12, head_rubs: 0.10, settles: Some(12.5), ..bolt::Duty::default() });
    b.near("force needed between the parts", f.needs, 56_411.0);
    b.near("bolt gives, 1e-6 mm/N", f.bolt_gives * 1e6, 0.779);
    b.within("parts give, 1e-6 mm/N", f.parts_give * 1e6, 0.103, 10.0, "three rings of different width: the example cuts the cone elsewhere, and the force needed moves by less than 1 %");
    b.near("force it may have", f.may, 140_516.0);
    b.near("torque, Nm", f.torque / 1000.0, 520.8);
    b.near("lost by settling", f.lost, 14_174.0);
    b.near("force needed", f.most, 112_936.0);
    b.near("yield", f.safe_yield, 1.17);
    b.near("against sliding", f.safe_slide, 1.31);
}
#[test]
fn bolt_b4_conrod() {
    let mut b = Book::of("VDI 2230 B4: connecting rod, special bolt M8 - 12.9 beside the pull");
    let j = Joint { thread: Thread { d: 8.0, pitch: 1.25 }, grade: grade("12.9", 210_000.0), head: Head::Hex, seat: 12.3, shank: vec![(22.0, 5.82), (6.0, 9.0), (15.0, 5.82)], free: 2.0, bore: 0.0, hole: 9.0, layers: vec![layer(45.0, 18.6, 205_000.0, 770.0)], end: End::Nut { wide: 11.6 }, bending: None };
    let f = j.check(&bolt::Duty { pull: (5000.0, 0.0), shove: 2440.0, parts_rub: 0.15, off: 9.6, beside: 0.5, enters: 0.58, scatter: 1.11, used: 1.0, thread_rubs: 0.08, head_rubs: 0.14, settles: Some(11.0), ..bolt::Duty::default() });
    b.near("bolt gives, 1e-6 mm/N", f.bolt_gives * 1e6, 8.624);
    b.near("parts give, 1e-6 mm/N", f.parts_give * 1e6, 1.407);
    b.near("with the bolt beside", f.parts_beside * 1e6, 1.423);
    b.near("with the pull beside", f.parts_pulled * 1e6, 1.702);
    b.near("share of the bolt", f.takes, 0.098);
    b.near("force it may have", f.may, 26_442.0);
    b.near("torque, Nm", f.torque / 1000.0, 33.83);
    b.near("lost by settling", f.lost, 1097.0);
    b.near("force needed", f.most, 24_372.0);
    b.near("yield", f.safe_yield, 1.00);
    b.near("against sliding", f.safe_slide, 1.12);
    b.within("for ever", f.safe_endless, 1.72, 5.0, "");
}
#[test]
fn bolt_b5_cylinder_cap() {
    let mut b = Book::of("VDI 2230 B5: cap of a cylinder, M20 x 60 - 10.9 beside the pull");
    let j = Joint { thread: Thread { d: 20.0, pitch: 2.5 }, grade: grade("10.9", 210_000.0), head: Head::Cap, seat: 28.87, shank: vec![(7.5, 20.0)], free: 27.5, bore: 0.0, hole: 22.0, layers: vec![layer(35.0, 39.1, 205_000.0, 710.0)], end: End::Tapped { stiff: 205_000.0, breaks: 470.0, deep: 25.0, wide: 0.0 }, bending: Some(139_000.0) };
    let f = j.check(&bolt::Duty { pull: (20_525.0, 6158.0), keep: 68_130.0, opens: Some(0.0), off: 24.0, beside: -1.7, enters: 0.28, scatter: 1.7, thread_rubs: 0.10, head_rubs: 0.10, settles: Some(8.0), ..bolt::Duty::default() });
    b.near("bolt gives, 1e-6 mm/N", f.bolt_gives * 1e6, 1.13);
    b.near("parts give, 1e-6 mm/N", f.parts_give * 1e6, 0.259);
    b.near("cone, degrees", f.cone, 22.2);
    b.within("share of the bolt", f.takes, 0.063, 5.0, "");
    b.near("force it may have", f.may, 190_291.0);
    b.near("torque, Nm", f.torque / 1000.0, 521.0);
    b.near("lost by settling", f.lost, 5756.0);
    b.near("force needed", f.most, 157_955.0);
    b.near("force in the bolt", f.bolt, 191_576.0);
    b.near("yield", f.safe_yield, 1.12);
    b.within("for ever", f.safe_endless, 3.80, 12.0, "its face is a rectangle that only its results tell about; ours promises less");
}

// --------------------------------------------------------------------------------------------------------------- springs
// Shigley, 11th edition, problems of chapter 10 with the publisher's solutions. Widths of wire in mm where the book has them so.

fn american_wire(a: f64, m: f64, shear: f64, twists: f64) -> spring::Wire {
    let law: &'static [(f64, f64, f64)] = Box::leak(Box::new([(99.0, a, m)]));
    spring::Wire { key: "", name: "", law: spring::Law::Power(law), from: 0.1, to: 20.0, shear, stiff: 200_000.0, dense: 7.85, twists, bends: 0.78 }
}
const STILL: Work = Work { low: 0.0, high: 0.0, often: 1.0, stands: Stands::Flat, peened: false };

#[test]
fn spring_10_3_pushed() {
    let mut b = Book::of("Shigley 10-3 and 10-4: pushed, music wire 2.5 mm");
    let w = american_wire(2211.0, 0.145, 81_000.0, 0.45);
    let p = Push { d: 2.5, middle: 28.5, turns: 13.0, free: 162.8, ends: Ends::Ground };
    let f = p.check(&w, &Work { high: 130.0, ..STILL });
    b.near("rate, N/mm", f.rate, 1.314);
    b.near("breaks at", f.breaks, 1936.0);
    b.near("peak on the inside", spring::bow(f.index), 1.117);
    b.near("force that presses it flat", 1.314 * (162.8 - 35.0), 167.9);
    b.near("stress under 130 N, with the peak", f.stress * spring::bow(f.index), 674.0);
    b.near("safe under 130 N", 871.2 / (f.stress * spring::bow(f.index)), 1.29);
    // ends plain and ground lie flat with fourteen turns
    b.within("flat length", p.flat(), 35.0, 8.0, "the book's ends are not laid flat: one turn less");
}
#[test]
fn spring_10_3_toppling() {
    let mut b = Book::of("Shigley 10-3: how long before it topples");
    let w = american_wire(2211.0, 0.145, 81_000.0, 0.45);
    let first = |free: f64| Push { d: 2.5, middle: 28.5, turns: 13.0, free, ends: Ends::Ground }.check(&w, &STILL).topples.is_some();
    let (mut lo, mut hi) = (100.0, 300.0);
    for _ in 0..40 { let m = 0.5 * (lo + hi); if first(m) { hi = m } else { lo = m } }
    b.near("longest that never topples, mm", lo, 149.9);
}
#[test]
fn spring_10_16_17_pushed() {
    let mut b = Book::of("Shigley 10-16 and 10-17: pressed flat");
    let p = Push { d: 1.2, middle: 5.3, turns: 8.2, free: 15.7, ends: Ends::Ground };
    let f = p.check(&american_wire(2211.0, 0.145, 81_700.0, 0.50), &STILL);
    b.near("10-16 rate", f.rate, 17.35);
    b.near("10-16 force, flat", f.flat_force, 60.03);
    b.near("10-16 stress, flat", f.flat_stress * spring::bow(f.index), 641.4);
    b.near("10-16 safe", 969.0 / (f.flat_stress * spring::bow(f.index)), 1.51);
    let p = Push { d: 3.5, middle: 47.1, turns: 3.5, free: 75.5, ends: Ends::Ground };
    let f = p.check(&american_wire(1855.0, 0.187, 79_300.0, 0.50), &STILL);
    b.near("10-17 rate", f.rate, 4.067);
    b.near("10-17 force, flat", f.flat_force, 228.8);
    b.near("10-17 stress, flat", f.flat_stress * spring::bow(f.index), 702.8);
}
#[test]
fn spring_10_35_for_ever() {
    let mut b = Book::of("Shigley 10-35: for ever, stainless 0.080 in between 4 and 18 pounds");
    let (inch, pound, ksi) = (25.4f64, 4.448_222, 6.894_757);
    let d = 0.080 * inch;
    let w = american_wire(169.0 * ksi * inch.powf(0.146), 0.146, 69_000.0, 0.35);
    let p = Push { d, middle: 0.558 * inch, turns: 8.0, free: 60.0, ends: Ends::Ground };
    let f = p.check(&w, &Work { low: 4.0 * pound, high: 18.0 * pound, often: 1e9, ..STILL });
    b.near("index", f.index, 6.98);
    b.near("swing of the stress, kpsi", f.swing / ksi, 23.3);
    b.near("safe for ever", f.safe_endless, 1.5);
}
#[test]
fn spring_10_41_pulled() {
    let mut b = Book::of("Shigley 10-41: pulled, 0.162 in hard-drawn, 84 turns");
    let (inch, pound, ksi) = (25.4f64, 4.448_222, 6.894_757);
    let w = spring::Wire { stiff: 28.5e3 * ksi, ..american_wire(140.0 * ksi * inch.powf(0.190), 0.190, 11.4e3 * ksi, 0.45) };
    let d = 0.162 * inch;
    let p = Pull { d, middle: 1.5 * inch - d, turns: 84.0, start: 16.0 * pound, hook: 0.25 * inch };
    let f = p.check(&w, &Work { high: 16.0 * pound, ..STILL });
    b.near("length between the hooks, in", f.free / inch, 16.12);
    b.near("stress wound in, with the peak, psi", f.wound * spring::bow(f.index) / ksi * 1000.0, 14_950.0);
    b.near("turns that work", f.turns, 84.4);
    b.near("rate, lbf/in", f.rate / pound * inch, 4.855);
    let most = |of: f64, may: f64| 16.0 * may / of;
    b.near("force that bends the body, no peak, lbf", most(f.stress, f.may) * spring::bow(f.index), 110.8);
    b.near("force that bends the hook, lbf", most(f.hook, f.hook_may), 85.8);
}
#[test]
fn spring_10_44_twisted() {
    let mut b = Book::of("Shigley 10-44 and Penn State's garage door: twisted");
    let w = spring::Wire { stiff: 196_500.0, ..american_wire(1783.0, 0.190, 78_600.0, 0.45) };
    // the legs add 0.086 turns each way in the book's drawing: 25 mm each
    let p = Twist { d: 4.0, middle: 28.0, turns: 2.5, legs: (0.0, 0.0) };
    let f = p.check(&w, &Work { high: 6000.0, ..STILL });
    b.near("breaks at", f.breaks, 1370.0);
    b.near("peak on the inside", spring::bow_bent(7.0), 1.119);
    b.near("twist until it stays bent, Nm", 6.0 * 1069.0 / f.stress, 6.00);
    b.near("breaks at 78 of 100", f.may, 1069.0);
    let (inch, pound) = (25.4, 4.448_222);
    let w = spring::Wire { stiff: 30e6 * 0.006_894_757, ..american_wire(1783.0, 0.190, 78_600.0, 0.45) };
    let g = Twist { d: 0.242 * inch, middle: 2.484 * inch, turns: 143.0, legs: (0.0, 0.0) }.check(&w, &STILL);
    b.within("garage door, in lbf a turn", g.rate * 360.0 / (pound * inch), 26.82, 5.0, "");
}

/// A mark that says nothing must not change anything.
#[test]
fn marks_are_weighed() {
    let s = Shaft { marks: vec![Mark { at: 30.0, notch: Notch::Known { bend: 1.0, twist: 1.0 } }], pieces: vec![Piece { long: 60.0, d: 10.0, bore: 0.0, round: 0.0 }], loads: vec![Load { at: 30.0, across: [-100.0, 0.0], ..Load::default() }], supports: vec![Support { at: 0.0, along: true }, Support { at: 60.0, along: false }] };
    let f = s.check(app_bear::stuff::find("C45").unwrap(), &Use::default()).unwrap();
    assert_eq!(f.places.len(), 2);
    assert!((f.places[0].cut.bend.0 - 1500.0).abs() < 1e-6, "{:?}", f.places[0].cut);
}
