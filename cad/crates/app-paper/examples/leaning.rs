//! Makes drawings with views that look at something slanted, along several planes, or that are cut off or shortened:
//! `cargo run --example leaning <folder>`.
#[path = "../tests/common/mod.rs"]
mod common;
use app_paper::*;
use common::*;
use kern_math::Vec3;

fn save(to: &str, name: &str, s: &Sheet, all: &Solids) {
    let d = s.draw(all);
    println!("{name}: {} at {}, {} views, {} sizes, {} tight", s.paper.name(), scale_name(s.scale), s.views.len(), s.sizes.len(), d.sizes.iter().filter(|s| s.tight).count());
    for t in &d.troubles { println!("   {}", t.why.english()); }
    for l in s.missing(all) { println!("   missing: {}: {} {:?}", l.name.english(), l.why.english(), (&l.on, &l.fix)); }
    for (end, data) in [("svg", d.svg().into_bytes()), ("pdf", d.pdf()), ("dxf", d.dxf().into_bytes())] { if let Err(e) = std::fs::write(format!("{to}/{name}.{end}"), data) { println!("   {e}"); } }
}

fn main() {
    let to = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    // straight onto a slanted face with its holes
    let b = wedge(0.6);
    let all = Solids::new(std::slice::from_ref(&b));
    let mut p = Sheet::new(Paper::A3, false);
    let v = p.add(What::From(Look::FRONT), v2(150.0, 200.0));
    let on = plane(&b, v3(0.6f64.cos(), 0.0, 0.6f64.sin()), v3(60.0, 0.0, 20.0).dot(v3(0.6f64.cos(), 0.0, 0.6f64.sin())));
    println!("{:?}", p.straight_on(&all, v, &on).map_err(|e| e.english().to_string()));
    for l in p.missing(&all) { p.cure(&l); }
    p.arrange(&all, Arrange::All);
    save(&to, "slanted", &p, &all);
    let id = p.views[1].id;
    if let Some(v) = p.view_mut(id) { v.only = true; v.loose = true; v.at = v2(300.0, 90.0); }
    p.set_level(&all, id, true);
    save(&to, "slanted-only", &p, &all);
    for (name, b) in [("auto-slanted", wedge(0.6)), ("auto-slanted-much", wedge(1.1)), ("auto-flange", flange(&[90.0, 210.0, 330.0])), ("auto-flange-5", flange(&[20.0, 92.0, 164.0, 236.0, 308.0])), ("auto-axle", axle()), ("auto-tilted", tilted(wedge(0.6)))] {
        let all = Solids::new(std::slice::from_ref(&b));
        save(&to, name, &Sheet::propose(&all, &Wish::default()), &all);
    }
    // along three planes of a flange
    let b = flange(&[90.0, 210.0, 330.0]);
    let all = Solids::new(std::slice::from_ref(&b));
    let mut p = Sheet::new(Paper::A3, false);
    let v = p.add(What::From(Look::ABOVE), v2(110.0, 180.0));
    let at = |a: f64| round_at(&b, 4.5, v3(38.0 * a.to_radians().cos(), 38.0 * a.to_radians().sin(), 0.0));
    println!("{:?}", p.cut_along(&all, v, &[at(210.0), round_at(&b, 15.0, Vec3::ZERO), at(90.0)]).map_err(|e| e.english().to_string()));
    for l in p.missing(&all) { p.cure(&l); }
    p.arrange(&all, Arrange::All);
    save(&to, "flange", &p, &all);
    // only a piece of it, drawn by hand
    let c = p.draw(&all).views[0].on;
    let m = c.mid();
    let hand: Vec<_> = (0..200).map(|i| { let t = i as f64 / 200.0 * std::f64::consts::TAU; m + v2(14.0 + 42.0 * t.cos() + 1.5 * (7.0 * t).sin(), 38.0 * t.sin()) }).collect();
    println!("{:?}", p.crop(&all, v, &hand, true).map_err(|e| e.english().to_string()));
    save(&to, "cut-off", &p, &all);
    println!("{:?}", p.crop(&all, v, &[m + v2(-10.0, -70.0), m + v2(70.0, -70.0), m + v2(70.0, 70.0), m + v2(-10.0, 70.0)], false).map_err(|e| e.english().to_string()));
    save(&to, "cut-off-straight", &p, &all);
    // a long one
    let b = axle();
    let all = Solids::new(std::slice::from_ref(&b));
    let mut p = Sheet::new(Paper::A3, false);
    let v = p.add(What::From(Look::FRONT), v2(200.0, 130.0));
    p.scale = 0.2;
    println!("{:?}", p.shorten(&all, v).map_err(|e| e.english().to_string()));
    for l in p.missing(&all) { p.cure(&l); }
    p.arrange(&all, Arrange::All);
    save(&to, "axle", &p, &all);
}
