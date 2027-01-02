//! Curved shapes as they come out of the kernel, laid flat.
use app_engine::skin::skin;
use app_flat::{Order, Pattern, Sewing, kind, pattern, stuff};
use kern_math::{Frame, Vec3};
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::{BoolOp, Cancel, Ctx};
use std::f64::consts::PI;

fn cx() -> Ctx { Ctx::new(1, Cancel::default()) }
fn at(x: f64, y: f64, z: f64) -> Frame { Frame::new(Vec3::new(x, y, z), Vec3::Z, Vec3::X).unwrap() }
fn block(x: f64, y: f64, z: f64, s: [f64; 3]) -> Body { Occt.cuboid(&cx(), &at(x - 0.5 * s[0], y - 0.5 * s[1], z - 0.5 * s[2]), Vec3::new(s[0], s[1], s[2])).unwrap() }
fn both(op: BoolOp, a: &Body, b: &[&Body]) -> Body { Occt.boolean(&cx(), op, &[a], b).unwrap().into_iter().next().unwrap() }
fn round(b: &Body, r: f64, some: impl Fn(Vec3) -> bool) -> Body { let l: Vec<(usize, f64)> = Occt.edges(b).unwrap().iter().enumerate().filter(|(_, e)| some(e.mid)).map(|(i, _)| (i, r)).collect(); Occt.fillet(&cx(), b, &l).unwrap() }
fn faces(b: &Body, some: impl Fn(Vec3) -> bool) -> Vec<usize> { Occt.faces(b).unwrap().iter().enumerate().filter(|(_, f)| some(f.mid)).map(|(i, _)| i).collect() }
fn lay(b: &Body, faces: &[usize], stuffed: &str, folds: bool) -> Pattern {
    let k = kind(stuffed);
    let i = skin(b, faces).unwrap();
    pattern(&i, &Order { how: stuff(k, 0.0, false, k.give, k.lean, None, 0.0), sewing: Sewing { allow: k.allow, hem: k.hem, marks: 50.0 }, own: None, folds, fixed: vec![], stop: &|| false }).unwrap()
}
fn say(name: &str, b: &Body, l: &[usize], stuffed: &str) -> Pattern {
    let t = std::time::Instant::now();
    let p = lay(b, l, stuffed, true);
    let s = p.strain();
    println!("{name:24} {stuffed:8} {:2} pieces, {:2} seams of {:6.0} mm, stretch {:+6.2} % {:+6.2} %, lean {:4.1}°, load {:.2}, uneven {:.4}, stuck {}, {} places in {:?}", p.laid.len(), p.sewn.seams.len(), p.sewn.seam_long(), 100.0 * s.0, 100.0 * s.1, p.slant().to_degrees(), p.load(), p.sewn.uneven(), p.stuck(), p.skin.at.len(), t.elapsed());
    p
}
#[test]
fn what_unrolls_is_exact() {
    let b = Occt.cylinder(&cx(), &at(3.0, 4.0, 5.0), 50.0, 120.0).unwrap();
    let p = say("tube", &b, &faces(&b, |c| (c.z - 65.0).abs() < 1.0), "paper");
    let d = p.sewn.cloths[0].sewn.first().unwrap_or(&p.sewn.cloths[0].cut).bounds().size();
    let (x, y) = (d.x.max(d.y), d.x.min(d.y));
    println!("{x} {y}");
    assert!((x - 100.0 * PI).abs() < 0.01 && (y - 120.0).abs() < 0.01, "{x} {y}");
    let b = Occt.cone(&cx(), &at(0.0, 0.0, 0.0), 60.0, 20.0, 90.0).unwrap();
    let p = say("cone", &b, &faces(&b, |c| c.z > 1.0 && c.z < 89.0), "paper");
    let s = (40.0f64 * 40.0 + 90.0 * 90.0).sqrt();
    // the outline of it: both arcs and the seam twice
    let p0 = p.sewn.cloths[0].sewn.first().unwrap_or(&p.sewn.cloths[0].cut);
    println!("{} {}", p0.long(), 2.0 * PI * 80.0 + 2.0 * s);
    assert!((p0.long() - 2.0 * PI * 80.0 - 2.0 * s).abs() < 0.02 && (p.laid[0].area - PI * 80.0 * s).abs() < 2.0, "{} {}", p.laid[0].area, PI * 80.0 * s);
    assert!(p.strain().0 < 1e-4);
}
#[test]
fn curved_shapes_say_how_much_they_stretch() {
    let all = |b: &Body| -> Vec<usize> { (0..Occt.faces(b).unwrap().len()).collect() };
    let ball = Occt.sphere(&cx(), &at(0.0, 0.0, 0.0), 60.0).unwrap();
    let egg = Occt.scale(&cx(), &ball, Vec3::ZERO, Vec3::new(1.8, 1.1, 0.8)).unwrap();
    let dome = both(BoolOp::Intersection, &Occt.sphere(&cx(), &at(0.0, 0.0, -100.0), 200.0).unwrap(), &[&block(0.0, 0.0, 100.0, [240.0, 240.0, 200.0])]);
    let cushion = round(&block(0.0, 0.0, 50.0, [400.0, 400.0, 100.0]), 30.0, |_| true);
    let seat = round(&round(&block(0.0, 0.0, 50.0, [400.0, 350.0, 100.0]), 80.0, |m| (m.z - 50.0).abs() < 1.0), 30.0, |m| m.z > 99.0);
    let wheel = Occt.torus(&cx(), &at(0.0, 0.0, 0.0), 180.0, 15.0).unwrap();
    let bend = both(BoolOp::Intersection, &Occt.torus(&cx(), &at(0.0, 0.0, 0.0), 100.0, 30.0).unwrap(), &[&block(100.0, 100.0, 0.0, [200.0, 200.0, 200.0])]);
    let saddle = both(BoolOp::Intersection, &Occt.torus(&cx(), &at(0.0, 0.0, 0.0), 200.0, 80.0).unwrap(), &[&block(140.0, 0.0, 0.0, [80.0, 120.0, 120.0])]);
    let pill = both(BoolOp::Union, &Occt.cylinder(&cx(), &at(0.0, 0.0, 0.0), 40.0, 150.0).unwrap(), &[&Occt.sphere(&cx(), &at(0.0, 0.0, 0.0), 40.0).unwrap(), &Occt.sphere(&cx(), &at(0.0, 0.0, 150.0), 40.0).unwrap()]);
    let cup = round(&Occt.cone(&cx(), &at(0.0, 0.0, 0.0), 60.0, 35.0, 90.0).unwrap(), 12.0, |m| m.z > 80.0);
    let shapes: Vec<(&str, &Body, Vec<usize>, &str)> = vec![
        ("ball", &ball, all(&ball), "leather"), ("egg", &egg, all(&egg), "vinyl"), ("dome", &dome, faces(&dome, |c| c.z > 20.0), "leather"), ("cushion", &cushion, all(&cushion), "vinyl"),
        ("seat", &seat, faces(&seat, |c| c.z > 1.0), "leather"), ("steering wheel", &wheel, all(&wheel), "leather"), ("bend", &bend, faces(&bend, |c| c.x > 1.0 && c.y > 1.0), "vinyl"), ("saddle", &saddle, faces(&saddle, |c| c.x < 130.0 && c.y.abs() < 50.0), "leather"),
        ("pill", &pill, all(&pill), "knit"), ("cup", &cup, faces(&cup, |c| c.z > 1.0), "film"),
        ("dome", &dome, faces(&dome, |c| c.z > 20.0), "woven"), ("dome", &dome, faces(&dome, |c| c.z > 20.0), "veneer"), ("seat", &seat, faces(&seat, |c| c.z > 1.0), "woven"),
    ];
    let pick = std::env::var("SHAPE").unwrap_or_default();
    for (name, b, l, s) in shapes.iter().filter(|s| s.0.contains(&pick)) {
        let p = say(name, b, l, s);
        if let Ok(d) = std::env::var("FLAT") { std::fs::write(format!("{d}/{name}-{s}.pdf"), app_flat::file::print(&p.sewn, app_flat::Paper::One, name).unwrap()).unwrap(); }
    }
}
