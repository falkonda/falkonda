//! Parts from the kernel are written as triangles, and what comes back is compared with what they were.
use crate::*;
use kern_math::{Frame, Transform};
use kern_script::kernel::{BoolOp, FaceKind, Format, Part};

type B = <Occt as Kernel>::Body;
fn cx() -> Ctx { Ctx::new(0, Default::default()) }
fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }
fn at(o: Vec3, z: Vec3) -> Frame { Frame::new(o, z, if z.cross(Vec3::X).norm() < 0.1 { Vec3::Y } else { Vec3::X }).unwrap() }
fn cuboid(o: Vec3, s: Vec3) -> B { Occt.cuboid(&cx(), &at(o, Vec3::Z), s).unwrap() }
fn peg(o: Vec3, z: Vec3, r: f64, h: f64) -> B { Occt.cylinder(&cx(), &at(o, z), r, h).unwrap() }
fn one(op: BoolOp, a: &B, b: &[&B]) -> B { let mut l = Occt.boolean(&cx(), op, &[a], b).unwrap(); assert_eq!(l.len(), 1); l.remove(0) }
/// The edges whose middle is so.
fn edges(b: &B, f: impl Fn(Vec3) -> bool) -> Vec<usize> { Occt.edges(b).unwrap().iter().enumerate().filter(|(_, e)| f(e.mid)).map(|e| e.0).collect() }
fn written(b: &B, f: Format) -> Vec<u8> { Occt.write(&cx(), f, &[Part { name: "Part", bodies: std::slice::from_ref(b) }]).unwrap() }
fn kinds(b: &B) -> Vec<String> {
    let r = |v: f64| format!("{:.3}", v);
    let mut l: Vec<String> = Occt.faces(b).unwrap().iter().map(|f| match f.kind { FaceKind::Flat { .. } => "flat".into(), FaceKind::Cylinder { r: q, .. } => format!("{} {}", if f.convex == Some(true) { "peg" } else { "hole" }, r(q)), FaceKind::Cone { half_angle, .. } => format!("cone {}", r(half_angle.to_degrees())), FaceKind::Sphere { r: q } => format!("ball {}", r(q)), FaceKind::Torus { major, minor } => format!("ring {} {}", r(major), r(minor)), FaceKind::Other => "other".into() }).collect();
    l.sort();
    l
}
fn back(b: &B, round: bool) -> (Made, B) {
    let m = read(Kind::Stl, &written(b, Format::Stl)).unwrap();
    let d = solid(&m.bodies[0].mesh, round).unwrap();
    assert!(d.closed);
    let mut l = Occt.read(&cx(), d.text.as_bytes()).unwrap();
    assert_eq!(l.len(), 1);
    let b = l.remove(0);
    assert_eq!(Occt.check(&b).unwrap(), Vec::<String>::new());
    (d, b)
}
#[track_caller]
fn same(b: &B) {
    let (d, n) = back(b, true);
    assert_eq!(kinds(&n), kinds(b), "{} faces, {} of them round", d.faces, d.round);
    let (x, y) = (b.mass().unwrap(), n.mass().unwrap());
    assert!((x.volume - y.volume).abs() < 1e-4 * x.volume && (x.area - y.area).abs() < 1e-4 * x.area, "{x:?} became {y:?}");
}

#[test]
fn a_plate_with_holes_comes_back_exactly() {
    let p = cuboid(v(0.0, 0.0, 0.0), v(60.0, 40.0, 8.0));
    let p = one(BoolOp::Difference, &p, &[&peg(v(10.0, 10.0, -1.0), Vec3::Z, 3.0, 20.0), &peg(v(40.0, 20.0, 3.0), Vec3::Z, 9.0, 20.0), &peg(v(-1.0, 30.0, 4.0), Vec3::X, 1.65, 20.0)]);
    same(&p);
    let (_, n) = back(&p, true);
    // the numbers are the ones that were meant
    assert!(Occt.faces(&n).unwrap().iter().any(|f| matches!(f.kind, FaceKind::Cylinder { r, .. } if r == 1.65)));
    // or as it is
    let (d, n) = back(&p, false);
    assert!(d.round == 0 && kinds(&n).iter().all(|k| k == "flat"));
}
#[test]
fn rounds_and_bevels_come_back() {
    let p = cuboid(v(0.0, 0.0, 0.0), v(50.0, 30.0, 10.0));
    let up = edges(&p, |m| (m.z - 5.0).abs() < 1e-6);
    let p = Occt.fillet(&cx(), &p, &up.iter().map(|e| (*e, 6.0)).collect::<Vec<_>>()).unwrap();
    same(&p);
    // a countersunk hole
    let c = Occt.cone(&cx(), &at(v(25.0, 15.0, 7.0), Vec3::Z), 2.0, 5.5, 3.5).unwrap();
    let p = one(BoolOp::Difference, &p, &[&c, &peg(v(25.0, 15.0, -1.0), Vec3::Z, 2.0, 9.0)]);
    same(&p);
}
#[test]
fn rounds_all_around_come_back() {
    let p = cuboid(v(0.0, 0.0, 0.0), v(50.0, 30.0, 20.0));
    let all = edges(&p, |_| true);
    same(&Occt.fillet(&cx(), &p, &all.iter().map(|e| (*e, 4.0)).collect::<Vec<_>>()).unwrap());
    // a boss with a round at its foot
    let p = one(BoolOp::Union, &cuboid(v(-20.0, -20.0, 0.0), v(40.0, 40.0, 5.0)), &[&peg(v(0.0, 0.0, 1.0), Vec3::Z, 8.0, 16.0)]);
    let foot = edges(&p, |m| (m.z - 5.0).abs() < 1e-6 && m.x.abs() < 9.0 && m.y.abs() < 9.0);
    let p = Occt.fillet(&cx(), &p, &foot.iter().map(|e| (*e, 3.0)).collect::<Vec<_>>()).unwrap();
    same(&p);
}
#[test]
fn turned_and_slanted_it_is_the_same() {
    let p = one(BoolOp::Difference, &peg(v(0.0, 0.0, 0.0), Vec3::Z, 12.0, 40.0), &[&peg(v(0.0, 0.0, -1.0), Vec3::Z, 7.0, 50.0)]);
    // cut off slanted: its rims are ellipses
    let big = Occt.cuboid(&cx(), &at(v(-50.0, 0.0, 30.0), v(0.3, 0.0, 1.0)), v(200.0, 200.0, 100.0)).unwrap();
    let big = Occt.transform(&cx(), &big, &Transform::translation(v(0.0, -100.0, 0.0)), &[(0, 0)]).unwrap();
    let p = one(BoolOp::Difference, &p, &[&big]);
    same(&p);
    let t = Transform::rotation(v(3.0, 4.0, 5.0), v(1.0, 2.0, 0.5), 0.7).unwrap();
    same(&Occt.transform(&cx(), &p, &t, &[(0, 0)]).unwrap());
}
#[test]
fn what_is_meant_to_be_flat_stays_flat() {
    // a nut
    let ring: Vec<Vec3> = (0..6).map(|i| { let a = f64::from(i) * std::f64::consts::FRAC_PI_3; v(10.0 * a.cos(), 10.0 * a.sin(), 0.0) }).collect();
    let mut m = Mesh { corners: ring.iter().copied().chain(ring.iter().map(|p| *p + Vec3::Z * 5.0)).collect(), triangles: vec![] };
    for i in 0..6u32 { let j = (i + 1) % 6; m.triangles.extend([[i, j, j + 6], [i, j + 6, i + 6]]); }
    for i in 1..5u32 { m.triangles.extend([[0, i + 1, i], [6, 6 + i, 7 + i]]); }
    let d = solid(&m, true).unwrap();
    assert_eq!((d.faces, d.round, d.gaps), (8, 0, 0));
    // without its bottom, with triangles the wrong way round, and with corners a little apart
    m.triangles.retain(|t| t.iter().any(|c| *c > 5));
    m.triangles[3].swap(0, 1);
    let mut loose = Mesh::default();
    for (n, t) in m.triangles.iter().enumerate() { let c = loose.corners.len() as u32; loose.corners.extend(t.map(|c| m.corners[c as usize] + v(1e-5, -1e-5, 2e-5) * f64::from(n as u32 % 3))); loose.triangles.push([c, c + 1, c + 2]); }
    let d = solid(&loose, true).unwrap();
    assert!(d.closed && d.gaps == 1, "{} gaps", d.gaps);
    let l = Occt.read(&cx(), d.text.as_bytes()).unwrap();
    assert!((l[0].mass().unwrap().volume - 1.5 * 3f64.sqrt() * 100.0 * 5.0).abs() < 0.1);
}
#[test]
fn a_ball_and_a_pointed_cone() {
    let p = one(BoolOp::Union, &peg(v(0.0, 0.0, 0.0), Vec3::Z, 5.0, 20.0), &[&Occt.sphere(&cx(), &at(v(0.0, 0.0, 24.0), Vec3::Z), 9.0).unwrap()]);
    same(&p);
    // all of it, a slice, a hollow half, and one that lies slanted in a block
    let ball = |o: Vec3| Occt.sphere(&cx(), &at(o, Vec3::Z), 9.0).unwrap();
    same(&ball(v(1.0, 2.0, 3.0)));
    same(&one(BoolOp::Intersection, &ball(Vec3::ZERO), &[&cuboid(v(-20.0, -20.0, -3.0), v(40.0, 40.0, 8.0))]));
    same(&one(BoolOp::Difference, &cuboid(v(-15.0, -15.0, -20.0), v(30.0, 30.0, 20.0)), &[&ball(v(0.0, 0.0, 1.0))]));
    let slant = Occt.cuboid(&cx(), &at(v(0.0, 0.0, 2.0), v(0.2, 0.3, 1.0)), v(60.0, 60.0, 30.0)).unwrap();
    same(&one(BoolOp::Difference, &ball(Vec3::ZERO), &[&slant]));
    let c = Occt.cone(&cx(), &at(v(0.0, 0.0, 5.0), -Vec3::Z), 3.0, 0.0, 2.0).unwrap();
    let p = one(BoolOp::Difference, &cuboid(v(-10.0, -10.0, 0.0), v(20.0, 20.0, 12.0)), &[&peg(v(0.0, 0.0, 5.0), Vec3::Z, 3.0, 20.0), &c]);
    same(&p);
}
#[test]
fn all_the_files_say_the_same() {
    let p = one(BoolOp::Difference, &cuboid(v(0.0, 0.0, 0.0), v(20.0, 10.0, 5.0)), &[&peg(v(5.0, 5.0, -1.0), Vec3::Z, 2.0, 20.0)]);
    let m = read(Kind::Stl, &written(&p, Format::Stl)).unwrap().bodies.remove(0).mesh;
    let three = read(Kind::ThreeMf, &written(&p, Format::ThreeMf)).unwrap();
    assert_eq!((three.unit, three.bodies.len(), three.bodies[0].name.as_str()), (Some(1.0), 1, "Part"));
    let volume = |m: &Mesh| m.triangles.iter().map(|t| { let [a, b, c] = t.map(|c| m.corners[c as usize]); a.dot(b.cross(c)) / 6.0 }).sum::<f64>();
    let is = volume(&m);
    let mut l = vec![three.bodies[0].mesh.clone()];
    let mut text = String::from("solid A b\n");
    for t in &m.triangles { text += "facet normal 0 0 0\nouter loop\n"; for c in t { let p = m.corners[*c as usize]; text += &format!("vertex {:e} {:e} {:e}\n", p.x, p.y, p.z); } text += "endloop\nendfacet\n"; }
    let s = read(Kind::Stl, (text + "endsolid A b\n").as_bytes()).unwrap();
    assert_eq!(s.bodies[0].name, "A b");
    l.push(s.bodies[0].mesh.clone());
    let mut obj = String::from("# a\no Part\n");
    let mut ply = format!("ply\nformat ascii 1.0\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nelement face {}\nproperty list uchar int vertex_indices\nend_header\n", m.corners.len(), m.triangles.len());
    let mut bin = format!("ply\nformat binary_big_endian 1.0\nelement vertex {}\nproperty double x\nproperty double y\nproperty double z\nelement face {}\nproperty uchar flag\nproperty list uchar uint vertex_index\nend_header\n", m.corners.len(), m.triangles.len()).into_bytes();
    for p in &m.corners { obj += &format!("v {} {} {}\n", p.x, p.y, p.z); ply += &format!("{} {} {} 7\n", p.x, p.y, p.z); for v in [p.x, p.y, p.z] { bin.extend(v.to_be_bytes()); } }
    for [a, b, c] in &m.triangles { obj += &format!("f {}/1/1 {}//2 {}\n", a + 1, b + 1, c + 1); ply += &format!("3 {a} {b} {c}\n"); bin.extend([9, 3]); for v in [a, b, c] { bin.extend(v.to_be_bytes()); } }
    let o = read(Kind::Obj, obj.as_bytes()).unwrap();
    assert_eq!(o.bodies[0].name, "Part");
    l.extend([o.bodies[0].mesh.clone(), read(Kind::Ply, ply.as_bytes()).unwrap().bodies[0].mesh.clone(), read(Kind::Ply, &bin).unwrap().bodies[0].mesh.clone()]);
    for (n, m) in l.iter().enumerate() { assert!((volume(m) - is).abs() < 1e-2, "{n}: {} is not {is}", volume(m)); let d = solid(m, true).unwrap(); assert_eq!((d.faces, d.round), (7, 1), "{n}"); }
    // several bodies in inches, and a sheet of paper that is none
    let one = Body { name: "A".into(), color: Some([1, 2, 3]), mesh: m.clone() };
    let paper = Body { mesh: Mesh { corners: vec![v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)], triangles: vec![[0, 1, 2]] }, ..Body::default() };
    let d = open(&Meshes { bodies: vec![one.clone(), paper.clone(), one], unit: None }, 25.4, true).unwrap();
    assert_eq!((d.solids.clone(), d.thin, d.round, d.triangles), (vec![(0, 7), (2, 7)], 1, 2, 2 * m.triangles.len() + 1));
    let b = Occt.read(&cx(), d.text.as_bytes()).unwrap();
    assert!(b.len() == 2 && (b[0].mass().unwrap().volume / p.mass().unwrap().volume / 25.4f64.powi(3) - 1.0).abs() < 1e-4);
    // alone it is a surface
    let d = open(&Meshes { bodies: vec![paper], unit: None }, 1.0, true).unwrap();
    assert!(d.skin && d.solids == vec![(0, 1)]);
    let b = kern_occt::file::read(&cx(), d.text.as_bytes(), &|_, _| {}).unwrap().pieces;
    assert!(b.len() == 1 && (b[0].body.mass().unwrap().area - 0.5).abs() < 1e-9);
    assert!(open(&Meshes::default(), 1.0, true).is_none());
    // whatever is broken only says so
    for k in [Kind::Stl, Kind::Obj, Kind::ThreeMf, Kind::Ply] { for b in [&b""[..], b"solid", b"ply\nformat ascii 1.0\nend_header\n", &[0; 90], &bin[..40]] { assert!(read(k, b).is_err(), "{k:?}"); } }
}
#[test]
fn rings_without_a_cylinder() {
    let ring = Occt.torus(&cx(), &at(v(1.0, 2.0, 3.0), Vec3::Z), 20.0, 5.0).unwrap();
    same(&ring);
    let half = cuboid(v(-40.0, -40.0, -20.0), v(80.0, 80.0, 23.0));
    same(&one(BoolOp::Difference, &ring, &[&half]));
    same(&one(BoolOp::Union, &half, &[&ring]));
    // the round at the end of a tapered peg
    let p = Occt.cone(&cx(), &at(Vec3::ZERO, Vec3::Z), 12.0, 8.0, 20.0).unwrap();
    let top = edges(&p, |m| (m.z - 20.0).abs() < 1e-6);
    same(&Occt.fillet(&cx(), &p, &top.iter().map(|e| (*e, 2.0)).collect::<Vec<_>>()).unwrap());
    // and of a straight one, with a small flat end left
    let p = peg(Vec3::ZERO, Vec3::Z, 8.0, 20.0);
    let top = edges(&p, |m| (m.z - 20.0).abs() < 1e-6);
    for r in [2.0, 5.0, 7.5] { same(&Occt.fillet(&cx(), &p, &top.iter().map(|e| (*e, r)).collect::<Vec<_>>()).unwrap()); }
}
/// A ball that is cut off near its top keeps the flat end, and the ball is still found.
#[test]
fn a_flat_end_is_none_of_a_ball() {
    let ball = Occt.sphere(&cx(), &at(Vec3::ZERO, Vec3::Z), 20.0).unwrap();
    for h in [12.0, 17.5, 19.0] { same(&one(BoolOp::Difference, &ball, &[&cuboid(v(-30.0, -30.0, h), v(60.0, 60.0, 30.0))])); }
}

// Triangles from SolidWorks and Fusion files.
/// A box as twelve triangles, with its corners outwards or inwards.
fn cube(low: f64, high: f64, inwards: bool, m: &mut Mesh) {
    let first = m.corners.len() as u32;
    for i in 0..8 { let c = |b: u32| if i >> b & 1 == 1 { high } else { low }; m.corners.push(Vec3::new(c(0), c(1), c(2))); }
    for [a, b, c, d] in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] { for t in [[a, b, c], [a, c, d]] { let t = t.map(|c| c + first); m.triangles.push(if inwards { [t[0], t[2], t[1]] } else { t }); } }
}
/// What it becomes, and the volume and area of each solid.
fn kept(m: &Mesh) -> (Made, Vec<(f64, f64)>) {
    let d = made(m).unwrap();
    let l = Occt.read(&cx(), d.text.as_bytes()).unwrap();
    for b in &l { assert_eq!(Occt.check(b).unwrap(), Vec::<String>::new()); }
    let l = l.iter().map(|b| { let m = b.mass().unwrap(); (m.volume, m.area) }).collect();
    (d, l)
}
#[test]
fn a_box_of_triangles_has_six_faces() {
    let mut m = Mesh::default();
    cube(0.0, 10.0, false, &mut m);
    let (d, l) = kept(&m);
    assert!(d.closed && d.faces == 6 && l.len() == 1);
    assert!((l[0].0 - 1000.0).abs() < 1e-9 && (l[0].1 - 600.0).abs() < 1e-9);
}
#[test]
fn a_hollow_belongs_to_the_solid_around_it() {
    let mut m = Mesh::default();
    cube(0.0, 10.0, false, &mut m);
    cube(4.0, 6.0, true, &mut m);
    cube(20.0, 21.0, false, &mut m);
    let (d, mut l) = kept(&m);
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(d.closed && l.len() == 2, "{}", l.len());
    assert!((l[0].0 - 1.0).abs() < 1e-9 && (l[1].0 - 992.0).abs() < 1e-9, "{l:?}");
}
#[test]
fn a_lump_of_many_triangles_is_made_coarser() {
    // Rings of corners around an axis, and one at each end.
    let (n, r) = (120u32, 20.0);
    let mut m = Mesh { corners: vec![Vec3::new(0.0, 0.0, -r), Vec3::new(0.0, 0.0, r)], triangles: vec![] };
    for i in 1..n { let a = std::f64::consts::PI * f64::from(i) / f64::from(n); for j in 0..n { let b = std::f64::consts::TAU * f64::from(j) / f64::from(n); let r = r * (1.0 + 0.03 * (5.0 * a).sin() * (3.0 * b).cos()); m.corners.push(Vec3::new(r * a.sin() * b.cos(), r * a.sin() * b.sin(), -r * a.cos())); } }
    let at = |i: u32, j: u32| 2 + (i - 1) * n + j % n;
    for j in 0..n {
        m.triangles.push([0, at(1, j + 1), at(1, j)]);
        m.triangles.push([1, at(n - 1, j), at(n - 1, j + 1)]);
        for i in 1..n - 1 { m.triangles.push([at(i, j), at(i, j + 1), at(i + 1, j + 1)]); m.triangles.push([at(i, j), at(i + 1, j + 1), at(i + 1, j)]); }
    }
    let volume = |m: &Mesh| m.triangles.iter().map(|t| { let [a, b, c] = t.map(|c| m.corners[c as usize]); a.dot(b.cross(c)) / 6.0 }).sum::<f64>();
    let whole = volume(&m);
    assert!(whole > 0.0);
    let (d, l) = kept(&m);
    let off = d.off.unwrap();
    assert!(d.closed && l.len() == 1 && d.faces <= 4000, "{} faces", d.faces);
    assert!((l[0].0 - whole).abs() < off * l[0].1, "{} instead of {whole}", l[0].0);
    assert!(off < 0.3, "{off}");
}
#[test]
fn small_gaps_are_closed() {
    let mut m = Mesh::default();
    cube(0.0, 10.0, false, &mut m);
    // A small gap is closed again, a large one is not.
    m.triangles.pop();
    let (d, l) = kept(&m);
    assert!(d.closed && d.gaps == 1 && (l[0].0 - 1000.0).abs() < 1e-9);
    let round = |i: u32| { let a = f64::from(i) * std::f64::consts::TAU / 40.0; Vec3::new(a.cos(), a.sin(), 0.0) };
    let cup = Mesh { corners: (0..40).map(round).chain([Vec3::new(0.0, 0.0, -1.0)]).collect(), triangles: (0..40).map(|i| [(i + 1) % 40, i, 40]).collect() };
    let d = made(&cup).unwrap();
    assert!(!d.closed && d.gaps == 0);
}

#[test]
fn a_ply_text_may_hold_more_than_it_says() {
    let t = "ply\nformat ascii 1.0\nelement vertex 4\nproperty float x\nproperty float y\nproperty float z\nelement face 4\nproperty list uchar int vertex_indices\nproperty uchar red\nend_header\n0 0 0\n9 0 0\n0 9 0\n0 0 9\n3 0 2 1 9 1 1 1\n3 0 1 3 9 1 1 1\n3 1 2 3 9 1 1 1\n3 2 0 3 9 1 1 1\n";
    let m = read(Kind::Ply, t.as_bytes()).unwrap();
    assert_eq!((m.bodies[0].mesh.corners.len(), m.bodies[0].mesh.triangles.clone()), (4, vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]]));
}
