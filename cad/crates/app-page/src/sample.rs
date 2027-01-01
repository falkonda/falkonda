//! A made-up machine for trying the page out: plates, columns, rollers, bolts and a crank, as many as one asks for.
use crate::pack::{Edge, Face, Form, Group, Kind, Look, Model, Note, On, Pose, Stand, folded, rows};
use app_joint::{Assembly, Connector};
use kern_math::{Transform, Vec3};
use std::f64::consts::TAU;

/// Something round about Z: from profile points `(r, z)` from the bottom inside outwards and up, around a hole if the first radius is not 0.
/// `n` corners around; with `n` of 6 it is a hexagon.
pub fn round(profile: &[(f64, f64)], n: usize, grid: f64) -> Form {
    let q = |p: Vec3| [p.x, p.y, p.z].map(|v| (v / grid).round() as i32);
    let at = |r: f64, z: f64, i: usize| { let a = (i % n) as f64 / n as f64 * TAU; Vec3::new(r * a.cos(), r * a.sin(), z) };
    let (mut faces, mut edges) = (vec![], vec![]);
    let m = profile.len();
    for k in 0..m {
        let (a, b) = (profile[k], profile[(k + 1) % m]);
        if a.0 < 1e-9 && b.0 < 1e-9 { continue; }
        let flat = (a.1 - b.1).abs() < 1e-9;
        let side = (a.0 - b.0).abs() < 1e-9;
        let d = Vec3::new(b.1 - a.1, 0.0, a.0 - b.0).normalized().unwrap_or(Vec3::X);
        let out = |i: f64| { let t = i / n as f64 * TAU; Vec3::new(d.x * t.cos(), d.x * t.sin(), d.z) };
        let quads = |f: &mut Face, i: usize, j: usize, o: [Vec3; 2]| {
            let s = f.at.len() as u32;
            f.at.extend([at(a.0, a.1, i), at(a.0, a.1, j), at(b.0, b.1, j), at(b.0, b.1, i)].map(q));
            f.out.extend([o[0], o[1], o[1], o[0]].map(folded));
            if a.0 > 1e-9 { f.tri.push([s, s + 1, s + 2]); }
            if b.0 > 1e-9 { f.tri.push([s, s + 2, s + 3]); }
        };
        let ring = std::f64::consts::PI * (a.0 + b.0) * (a.0 - b.0).hypot(a.1 - b.1);
        let new = |on: On, area: f64| Face { on, hollow: false, area, look: None, at: vec![], out: vec![], tri: vec![] };
        if n > 8 || flat {
            let on = if flat { On::Flat { o: Vec3::new(0.0, 0.0, a.1), n: d } } else if side { On::Cylinder { o: Vec3::ZERO, axis: Vec3::Z, r: a.0 } } else { let k = (b.0 - a.0) / (b.1 - a.1); let tip = a.1 - a.0 / k; On::Cone { tip: Vec3::new(0.0, 0.0, tip), axis: if k > 0.0 { Vec3::Z } else { -Vec3::Z }, half: k.abs().atan() } };
            let mut f = new(on, ring);
            f.hollow = !flat && d.x < 0.0;
            for i in 0..n { quads(&mut f, i, i + 1, [out(i as f64), out(i as f64 + 1.0)]); }
            faces.push(f);
        } else {
            for i in 0..n { let o = out(i as f64 + 0.5); let w = a.0 * 2.0 * (TAU / n as f64 / 2.0).sin(); let mut f = new(On::Flat { o: at(a.0, a.1, i), n: o }, w * (b.1 - a.1).abs()); quads(&mut f, i, i + 1, [o, o]); faces.push(f); }
        }
        if a.0 > 1e-9 {
            if n > 8 { edges.push(Edge { kind: Kind::Circle { o: Vec3::new(0.0, 0.0, a.1), axis: Vec3::Z, r: a.0 }, len: TAU * a.0, sharp: true, at: (0..=n).map(|i| q(at(a.0, a.1, i))).collect() }); }
            else { for i in 0..n { let (p, s) = (at(a.0, a.1, i), at(a.0, a.1, i + 1)); edges.push(Edge { kind: Kind::Line, len: p.dist(s), sharp: true, at: vec![q(p), q(s)] }); if side { let u = at(b.0, b.1, i); edges.push(Edge { kind: Kind::Line, len: p.dist(u), sharp: true, at: vec![q(p), q(u)] }); } } }
        }
    }
    Form { grid, open: false, faces, edges }
}
/// A block with its corner at the origin.
pub fn block(w: f64, d: f64, h: f64, grid: f64) -> Form {
    let p = |i: usize| Vec3::new(if i & 1 > 0 { w } else { 0.0 }, if i & 2 > 0 { d } else { 0.0 }, if i & 4 > 0 { h } else { 0.0 });
    let q = |p: Vec3| [p.x, p.y, p.z].map(|v| (v / grid).round() as i32);
    let sides = [(Vec3::new(0.0, 0.0, -1.0), [0, 2, 3, 1]), (Vec3::Z, [4, 5, 7, 6]), (-Vec3::Y, [0, 1, 5, 4]), (Vec3::Y, [2, 6, 7, 3]), (-Vec3::X, [0, 4, 6, 2]), (Vec3::X, [1, 3, 7, 5])];
    let faces = sides.iter().map(|(n, c)| Face { on: On::Flat { o: p(c[0]), n: *n }, hollow: false, area: p(c[0]).dist(p(c[1])) * p(c[1]).dist(p(c[2])), look: None, at: c.map(|i| q(p(i))).to_vec(), out: vec![folded(*n); 4], tri: vec![[0, 1, 2], [0, 2, 3]] }).collect();
    let edges = [(0, 1), (1, 3), (3, 2), (2, 0), (4, 5), (5, 7), (7, 6), (6, 4), (0, 4), (1, 5), (2, 6), (3, 7)].map(|(a, b)| Edge { kind: Kind::Line, len: p(a).dist(p(b)), sharp: true, at: vec![q(p(a)), q(p(b))] }).to_vec();
    Form { grid, open: false, faces, edges }
}

/// A machine of `n` parts or a few more. `fine` corners around everything round.
pub fn machine(n: usize, fine: usize) -> Model {
    let g = 1.0 / 1024.0;
    let steel = Look { color: [176, 180, 186], metal: 0.9, rough: 0.35, clear: false };
    let looks = vec![steel, Look { color: [200, 74, 52], metal: 0.0, rough: 0.5, clear: false }, Look { color: [52, 92, 160], metal: 0.0, rough: 0.45, clear: false }, Look { color: [214, 176, 92], metal: 0.9, rough: 0.3, clear: false }, Look { color: [150, 190, 215], metal: 0.0, rough: 0.1, clear: true }];
    let bolt = round(&[(0.0, 0.0), (2.0, 0.0), (2.0, 10.0), (3.8, 10.0), (3.8, 13.0), (3.4, 13.6), (0.0, 13.6)], fine, g);
    let nut = round(&[(2.0, 0.0), (4.0, 0.0), (4.0, 3.2), (2.0, 3.2)], 6, g);
    let column = round(&[(4.0, 0.0), (7.0, 0.0), (7.0, 40.0), (4.0, 40.0)], fine, g);
    let roller = round(&[(3.0, 0.0), (9.0, 0.0), (10.0, 1.0), (10.0, 15.0), (9.0, 16.0), (3.0, 16.0)], fine, g);
    let side = ((n as f64 / 5.0).sqrt().ceil().max(2.0)) as usize;
    let wide = side as f64 * 30.0;
    let forms = vec![block(wide, wide, 6.0, g), bolt, nut, column, roller, block(60.0, 8.0, 6.0, g), round(&[(0.0, 0.0), (2.5, 0.0), (2.5, 24.0), (0.0, 24.0)], fine, g)];
    let mut m = Model { title: "Made-up machine".into(), exact: true, looks, forms, yaw: -58f64.to_radians(), pitch: 28f64.to_radians(), ..Model::default() };
    m.groups = vec![Group { name: "Frame".into(), up: None }, Group { name: "Bolts".into(), up: Some(0) }, Group { name: "Rollers".into(), up: None }];
    let mut a = Assembly::new();
    let base = a.part("Base");
    a.set_ground(base, true).ok();
    let arm = a.part("Crank");
    let j = a.tie(app_joint::Kind::Turning.between(Connector::along(base, Vec3::new(wide / 2.0, wide / 2.0, 56.0), Vec3::Z), Connector::along(arm, Vec3::new(4.0, 4.0, 0.0), Vec3::Z)).name("Crank")).ok();
    let mut stands: Vec<Stand> = vec![];
    let mut put = |name: String, stuff: &str, form: u32, look: u32, group: Option<u32>, comp: Option<u32>, t: Transform, grams: f64, apart: Vec3| stands.push(Stand { name, stuff: stuff.into(), grams, form, look, group, comp, place: rows(&t), apart });
    let at = Transform::translation;
    put("Lower plate".into(), "Aluminium 6061", 0, 0, Some(0), Some(0), Transform::IDENTITY, wide * wide * 6.0 * 0.0027, Vec3::ZERO);
    put("Upper plate".into(), "Acrylic", 0, 4, Some(0), Some(0), at(Vec3::new(0.0, 0.0, 46.0)), wide * wide * 6.0 * 0.0012, Vec3::new(0.0, 0.0, 60.0));
    put("Crank arm".into(), "Steel", 5, 1, None, Some(1), Transform::IDENTITY, 22.0, Vec3::new(0.0, 0.0, 110.0));
    put("Handle".into(), "Brass", 6, 3, None, Some(1), at(Vec3::new(55.0, 4.0, 6.0)), 4.0, Vec3::new(0.0, 0.0, 140.0));
    let mut count = 4;
    'all: for i in 0..side { for k in 0..side {
        let o = Vec3::new(15.0 + i as f64 * 30.0, 15.0 + k as f64 * 30.0, 0.0);
        let no = i * side + k + 1;
        for (name, form, look, group, z, up) in [("Bolt", 1, 0, 1, 42.4, 95.0), ("Nut", 2, 0, 1, -3.2, -40.0), ("Column", 3, 0, 0, 6.0, 20.0), ("Roller", 4, 2, 2, 16.0, 40.0), ("Roller", 4, 3, 2, -19.2, -75.0)] {
            if count >= n { break 'all; }
            count += 1;
            put(format!("{name} {no}"), "Steel", form, look, Some(group), Some(0), at(o + Vec3::new(0.0, 0.0, z)), 3.0, Vec3::new(0.0, 0.0, up));
        }
    } }
    m.count = stands.len() as u32;
    m.stands = stands;
    if j.is_some() { m.poses = vec![Pose { name: "Start".into(), secs: 1.0, at: vec![(0, 0, 0.0)] }, Pose { name: "Half way".into(), secs: 1.5, at: vec![(0, 0, 180.0)] }]; }
    a.solve();
    m.joints = a.to_text();
    m.notes = vec![Note { text: "Turn the crank by hand before you switch the motor on.".into(), stand: 3, at: Vec3::new(0.0, 0.0, 24.0), out: Vec3::Z }, Note { text: "Check this edge for burrs.".into(), stand: 0, at: Vec3::new(wide / 2.0, 0.0, 3.0), out: -Vec3::Y }];
    m
}
