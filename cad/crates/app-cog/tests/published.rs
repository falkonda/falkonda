//! Worked examples that others have published, line by line beside ours.
use app_cog::{hold::*, stuff::*, tooth::*};

fn near(what: &str, ours: f64, theirs: f64, percent: f64) { let off = (ours / theirs - 1.0) * 100.0; println!("{what:28} {ours:10.4} {theirs:10.4} {off:+7.2} %"); assert!(off.abs() <= percent, "{what}: {ours} instead of {theirs}"); }

/// A report of the program KISSsoft 2024, ISO 6336:2019: a planetary set. kadkraft.com.
fn planetary() -> (Mesh, Mesh) {
    let w = |z, x, thin| Wheel { thin, ..Wheel::new(z, 1.3, 20.0, 0.0, x, 10.0) };
    let (s, p) = (w(22.0, 0.3, 0.084), w(27.0, 0.589, 0.084));
    let r = Wheel { cutter: Cutter { z: 30.0, x: 0.1, high: 1.2, round: 0.2 }, ..w(-77.0, -0.9021, 0.11) };
    (Mesh { a: s, b: p, apart: 32.89 }, Mesh { a: p, b: r, apart: 32.89 })
}
#[test]
fn planetary_geometry() {
    let (a, b) = planetary();
    near("working angle 1", a.awt().to_degrees(), 24.498, 0.1);
    near("working angle 2", b.awt().to_degrees(), 21.790, 0.1);
    near("tip sun", a.a.da(), 31.98, 1.0);
    near("root ring", Wheel { thin: 0.0, ..b.b }.df(), -105.366, 0.1);
    near("play 1", a.play(), 0.185, 8.0);
    near("play 2", b.play(), 0.206, 8.0);
    println!("{:?} {:?} clash {} {}", a.room(), b.room(), a.clash(20), b.clash(20));
    println!("{} {}", a.contact(), b.contact());
}

fn s(key: &str) -> Stuff { *find(key).unwrap() }
/// The report's tips are rounded by 0.35 mm, so they carry less high: by the share of the round that lies inside of the involute.
fn rounded(mut w: Wheel, round: f64) -> Wheel { let a = (w.db() / w.da()).acos(); w.short += round * (1.0 - a.sin()); w }

#[test]
fn e01_planetary_sun_and_planet() {
    let (g, _) = planetary();
    let g = Mesh { a: rounded(Wheel { short: 0.116, ..g.a }, 0.35), b: rounded(Wheel { short: 0.116, ..g.b }, 0.35), ..g };
    let steel = Stuff { bend: 430.0, ..s("18CrNiMo7-6") };
    let d = Duty { torque: 15.915 / 3.0, speed: 942.9 * 0.0 + 1200.0 * 77.0 / 99.0, hours: 20000.0, grade: 6.0, meets: [3.0, 1.0], both_ways: [false, true], flank: [4.8; 2], root: [20.0; 2], crowned: false, ..Duty::default() };
    let f = check(&g, [&steel, &steel], &Duty { known: [Some(1.02), Some(1.43), Some(1.30), Some(1.0), Some(1.0)], ..d }).unwrap();
    near("contact", f.contact, 1.190, 5.0);
    near("ZH", f.zh, 2.23, 1.0); near("Zeps", f.zeps, 0.968, 2.0);
    for i in 0..2 {
        near("YF", f.yf[i], [1.88, 1.62][i], 5.0); near("YS", f.ys[i], [1.81, 2.02][i], 5.0);
        near("root stress", f.bend[i], [165.06, 158.42][i], 5.0);
        near("flank stress", f.press[i], [920.20, 858.82][i], 5.0);
        near("YNT", f.ynt[i], [0.869, 0.892][i], 1.0); near("ZNT", f.znt[i], [0.879, 0.915][i], 1.0);
        near("root safety", f.root[i], [4.31, 3.25][i], 5.0); near("flank safety", f.flank[i], [1.31, 1.46][i], 5.0);
    }
    let own = check(&g, [&steel, &steel], &d).unwrap();
    near("Kv, ours", own.kv, 1.02, 5.0);
    println!("KHb ours {} theirs 1.43", own.khb);
}
#[test]
fn e02_planetary_planet_and_ring() {
    let (_, g) = planetary();
    let g = Mesh { a: rounded(Wheel { short: 0.116, ..g.a }, 0.35), b: rounded(g.b, 0.35), ..g };
    let steel = Stuff { bend: 430.0, ..s("18CrNiMo7-6") };
    let d = Duty { torque: 15.915 / 3.0 * 27.0 / 22.0, speed: 1200.0 * 77.0 / 99.0 * 22.0 / 27.0, hours: 20000.0, grade: 6.0, meets: [1.0, 3.0], both_ways: [true, false], flank: [4.8, 8.0], root: [20.0; 2], known: [Some(1.05), Some(1.45), Some(1.31), Some(1.0), Some(1.0)], ..Duty::default() };
    let f = check(&g, [&steel, &s("34CrNiMo6")], &d).unwrap();
    near("contact", f.contact, 1.273, 1.0);
    near("ZH", f.zh, 2.38, 1.0); near("Zeps", f.zeps, 0.953, 2.0);
    for i in 0..2 {
        near("YF", f.yf[i], [1.48, 1.09][i], 5.0); near("YS", f.ys[i], [2.10, 3.14][i], 5.0);
        near("root stress", f.bend[i], [151.23, 165.83][i], 5.0);
        near("flank stress", f.press[i], [509.13, 490.94][i], 5.0);
        near("ZNT", f.znt[i], [0.915, 0.913][i], 1.0);
        near("root safety", f.root[i], [3.40, 3.04][i], 5.0); near("flank safety", f.flank[i], [2.28, 1.13][i], 5.0);
    }
}
/// Budzik and others, acta mechanica et automatica 14-3 (2020), DOI 10.2478/ama-2020-0018: three stages of a gearbox for a sedimentation tank. Stresses without factors.
fn tank(m: f64, z: [f64; 2], x: [f64; 2], b: f64, rw: [f64; 2], force: f64) -> Found {
    let mut g = Mesh { a: Wheel::new(z[0], m, 20.0, 0.0, x[0], b), b: Wheel::new(z[1], m, 20.0, 0.0, x[1], b), apart: rw[0] + rw[1] };
    g.shorten(0.25 * m);
    let steel = Stuff { stiff: 205_000.0, ..s("16MnCr5") };
    check(&g, [&steel, &steel], &Duty { torque: force * rw[0] / 1000.0, speed: 10.0, rough: 1.0, known: [Some(1.0); 5], ..Duty::default() }).unwrap()
}
#[test]
fn e03_tank_first_stage() { let f = tank(2.75, [21.0, 56.0], [0.1799, 0.2450], 25.0, [29.1818, 77.8182], 1950.0 / 29.1818); near("flank stress", f.press0, 103.20, 5.0); near("root 1", f.bend0[0], 2.79, 5.0); near("root 2", f.bend0[1], 2.80, 5.0); }
#[test]
fn e04_tank_second_stage() { let f = tank(3.0, [30.0, 29.0], [0.6110, 0.7100], 45.0, [46.7797, 45.2203], 28949.0 / 3.0); near("flank stress", f.press0, 851.02, 5.0); near("root 3", f.bend0[0], 212.0, 5.0); near("root 4", f.bend0[1], 208.61, 5.0); }
#[test]
fn e05_tank_third_stage() { let f = tank(3.5, [26.0, 27.0], [-0.0786, -0.1219], 45.0, [45.1321, 46.8679], 29006.0 / 3.0); near("flank stress", f.press0, 927.54, 5.0); near("root 5", f.bend0[0], 169.43, 5.0); near("root 6", f.bend0[1], 171.27, 5.0); }
/// A thesis of the University of Technology Sydney: gears of a tractor after ISO 6336.
#[test]
fn e06_tractor() {
    let g = Mesh { a: Wheel::new(26.0, 3.0, 20.0, 0.0, 0.43, 17.8), b: Wheel::new(28.0, 3.0, 20.0, 0.0, 0.43, 16.0), apart: 83.53 };
    let steel = s("16MnCr5");
    let f = check(&g, [&steel, &steel], &Duty { torque: 232.24, speed: 2919.0, rough: 1.0, grade: 8.0, known: [Some(1.05), Some(1.15), None, Some(1.0), Some(1.0)], ..Duty::default() }).unwrap();
    near("flank stress 0", f.press0, 1188.72, 5.0); near("flank stress", f.press[1], 1313.18, 5.0);
    // Its table gives roots 0.9 mm deeper than its shift of 0.43 does, so its teeth are cut thinner by an amount it does not name: its form factor is above ours.
    near("YF 1", f.yf[0], 1.45, 7.0); near("YF 2", f.yf[1], 1.48, 8.0); near("YS 1", f.ys[0], 2.02, 7.0); near("YS 2", f.ys[1], 2.01, 7.0);
    near("root 1", f.bend[0], 381.54, 5.0); near("root 2", f.bend[1], 425.13, 5.0);
}
/// The check that mechanixcalc.com publishes of its own calculator.
#[test]
fn e07_mechanixcalc() {
    let g = |round| { let w = |z| Wheel { rack: Rack { round, ..Rack::A }, ..Wheel::new(z, 4.0, 20.0, 0.0, 0.0, 40.0) }; Mesh::new(w(20.0), w(50.0)).unwrap() };
    let steel = Stuff { bend: 500.0, ..s("16MnCr5") };
    let d = Duty { torque: 30000.0 / (1450.0 * std::f64::consts::PI / 30.0), speed: 1450.0, rough: 1.0, grade: 7.0, flank: [4.0; 2], oil: 100.0, known: [Some(1.1615), Some(1.2), None, Some(1.1), Some(1.1)], endless: true, hours: 1e5, ..Duty::default() };
    for (round, want) in [(0.38, [7.693818, 8.152738]), (0.20, [6.719842, 7.001262])] {
        let f = check(&g(round), [&steel, &steel], &d).unwrap();
        near("flank stress", f.press[0], 816.522, 5.0); near("flank safety", f.flank[0], 1.709981, 5.0); near("KFb", f.kfb, 1.153646, 2.0);
        if round == 0.2 { near("YF YS", f.yf[0] * f.ys[0], 3.270440, 5.0); }
        near("root safety 1", f.root[0], want[0], 5.0); near("root safety 2", f.root[1], want[1], 5.0);
    }
    let own = check(&g(0.38), [&steel, &steel], &Duty { known: [None; 5], ..d }).unwrap();
    println!("Kv ours {} theirs 1.1615", own.kv);
}
/// A report of KISSsoft 2015, DIN 3990:1987 method B: leaning teeth. kadkraft.com.
#[test]
fn e08_leaning() {
    let w = |z, x, thin, b| Wheel { thin, short: 0.018, ..Wheel::new(z, 1.5, 20.0, 14.0, x, b) };
    let g = Mesh { a: w(27.0, 0.3255, 0.044, 21.0), b: w(104.0, 0.0739, 0.08, 20.0), apart: 101.845 };
    let d = Duty { torque: 40.463, speed: 2950.0, hours: 20000.0, grade: 6.0, flank: [20.0; 2], root: [20.0; 2], oil: 150.0, hole: [0.0, 146.39], endless: true, ..Duty::default() };
    let st = [s("31CrMoV9"), s("42CrMo4-nitrided")];
    let f = check(&g, [&st[0], &st[1]], &d).unwrap();
    near("working angle", g.awt().to_degrees(), 21.425, 0.1);
    near("contact", f.contact, 1.571, 1.0); near("overlap", f.overlap, 1.027, 1.0); near("stiffness", f.bendy * 0.933, 13.649, 5.0);
    println!("Kv {} (1.063) KHb {} (1.351) KFb {} (1.284) KHa {} (1.069)", f.kv, f.khb, f.kfb, f.kha);
    let f = check(&g, [&st[0], &st[1]], &Duty { known: [Some(1.063), Some(1.351), Some(1.284), Some(1.069), Some(1.069)], ..d }).unwrap();
    near("ZH", f.zh, 2.379, 1.0); near("Zeps", f.zeps, 0.798, 1.0); near("Zbeta", f.zbeta, 0.985, 0.5); near("ZL", f.zl, 0.988, 2.0); near("ZV", f.zv, 0.981, 2.0); near("ZR", f.zr, 0.797, 3.0);
    for i in 0..2 {
        near("YF", f.yf[i], [1.20, 1.35][i], 5.0); near("YS", f.ys[i], [2.19, 2.12][i], 5.0);
        near("root stress", f.bend[i], [260.31, 298.87][i], 5.0); near("flank stress", f.press[i], 841.26, 2.0);
        near("root safety", f.root[i], [3.21, 2.45][i], 5.0); near("flank safety", f.flank[i], [1.15, 0.92][i], 5.0);
    }
}
/// Four speeds of a tractor, KISSsoft beside the formulas of ISO 6336: Machines, Technologies, Materials XIII-1 (2019), pages 7 to 10. 238 Nm.
#[test]
fn e09_to_12_speeds() {
    let rows = [(20.0, 64.0, 2.0, 13.0, 0.6, 0.9419, 40.0, 6.0, [543.96, 1363.60]), (30.0, 55.0, 2.0, 15.0, 0.3, 0.2201, 25.0, 7.0, [569.46, 1286.05]), (40.0, 45.0, 2.0, 17.0, 0.1, -0.0416, 20.0, 8.0, [576.47, 1292.8]), (57.0, 41.0, 1.75, 15.0, 0.0, 0.1297, 20.0, 8.0, [570.03, 1197.23])];
    let steel = s("16MnCr5");
    for r in rows {
        let w = |z, x| Wheel::new(z, r.2, 20.0, r.3, x, r.6);
        let mut g = Mesh::new(w(r.0, r.4), w(r.1, r.5)).unwrap();
        g.shorten(0.25 * r.2);
        let f = check(&g, [&steel, &steel], &Duty { torque: 238.0, speed: 2006.0, rough: 1.0, grade: r.7, ..Duty::default() }).unwrap();
        // They don't print their factors K, so the stresses can be up to a quarter apart; what both stresses have in common does not hang on them.
        let same = |root: f64, flank: f64| flank * flank / root;
        near("flank² over root", same(f.bend[0], f.press[0]), same(r.8[0], r.8[1]), 7.0);
        near("  root stress", f.bend[0], r.8[0], 15.0); near("  flank stress", f.press[0], r.8[1], 10.0);
    }
}
/// M. Octrue, "Evolution of Worm Gear Standards", Power Transmission Engineering, September 2014: how hard worm and wheel press on each other, worked out line by line.
#[test]
fn e13_worm_contact() {
    use app_cog::worm::*;
    for (form, q, z2, x, want) in [(Form::Straight, 9.0, 41.0, 0.0, 0.8561), (Form::Involute, 9.0, 41.0, 0.0, 0.8726), (Form::Involute, 10.28, 39.0, 0.36, 0.8887)] {
        let w = Worm { x, width: 30.0, form, ..Worm::new(4.0, 2.0, z2, q) };
        let t = w.touch(61);
        near("p*", t.p, want, 5.0);
    }
}
/// The report of KISSsoft 2015 for the first example of DIN 3996:2012. kadkraft.com.
#[test]
fn e14_worm() {
    use app_cog::worm::{check, *};
    let w = Worm { width: 31.0, form: Form::Involute, ..Worm::new(4.0, 2.0, 41.0, 9.0) };
    let f = check(&w, &s("16MnCr5"), find("CuSn12Ni").unwrap(), &Duty { torque: 587.282, hours: 25000.0, bearings: 150.0, worn: 0.728 / 12.5288f64.to_radians().cos() / 4.0, ..Duty::default() }).unwrap();
    near("slides", f.slide, 2.896, 1.0); near("friction", f.mu, 0.0234, 5.0); near("arrives", f.gets, 0.90002, 1.0); near("bows", f.bow, 0.030, 5.0);
    near("limit of the flank", f.press_may, 442.766, 1.0);
    near("pressure", f.press, 367.36, 5.0);
    near("flank safety", f.flank, 1.205, 5.0);
    near("shear at the root", f.shear, 35.51, 5.0); near("root safety", f.root, 2.534, 5.0);
}
