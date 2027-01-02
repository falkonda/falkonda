//! Makes drawings of the solids the tests use, as PDF, SVG and DXF: `cargo run --release --example sheet <folder> [names…]`.
//! `dressed` is the plate again with fits, tolerances of form and place, datums, signs for surfaces and a detail.
#[path = "../tests/common/mod.rs"]
mod common;
use app_paper::*;
use common::*;
use kern_math::{Transform, Vec3};

/// Everything a drawing of a plate can say beyond its sizes.
fn dress(p: &mut Sheet, all: &Solids, b: &Body) {
    let (top, cut) = (p.views[0].id, p.views[1].id);
    let (bore, bolt) = (round_at(b, 8.0, v3(30.0, 30.0, 0.0)), round_at(b, 2.25, v3(48.0, 30.0, 0.0)));
    for q in &mut p.sizes {
        match &q.what {
            Measure::Hole { of } if of.id == bore.id => q.tolerance = Tolerance::Fit { code: "H7".into(), limits: false },
            Measure::Circle { .. } => q.tolerance = Tolerance::Exact,
            _ => {}
        }
    }
    p.measure(top, Measure::Frame { of: bolt, form: Form::Position, value: 0.2, round: true, most: false, to: vec!['A', 'B'] });
    p.measure(top, Measure::Datum { of: bore, letter: 'B' });
    p.measure(cut, Measure::Datum { of: plane(b, -Vec3::Z, 0.0), letter: 'A' });
    p.measure(cut, Measure::Frame { of: plane(b, Vec3::Z, 10.0), form: Form::Flat, value: 0.05, round: false, most: false, to: vec![] });
    p.measure(cut, Measure::Finish { of: plane(b, Vec3::Z, 10.0), ra: 1.6, machined: Machined::Yes });
    p.add(What::Detail { of: top, at: edge_at(b, v3(110.0, 40.0, 10.0)), r: 9.0 }, v2(350.0, 190.0));
    p.measure(top, Measure::Note { of: None, text: "All pockets with a cutter of 8 mm at most".into() });
    p.arrange(all, Arrange::All);
}

fn main() {
    let mut args = std::env::args().skip(1);
    let to = args.next().unwrap_or_else(|| ".".into());
    let names: Vec<String> = args.collect();
    let mut list: Vec<(&str, Vec<Body>)> = zoo().into_iter().map(|(n, b)| (n, vec![b])).collect();
    list.push(("dressed", vec![plate()]));
    // two pins in a plate, as several bodies
    let base = pull(&rounded(0.0, 0.0, 80.0, 40.0, 4.0), 12.0, &[hole(20.0, 20.0, 5.0, 12.0), hole(60.0, 20.0, 5.0, 12.0)], step());
    let mut whole = vec![base];
    for (i, x) in [20.0, 60.0].into_iter().enumerate() { let mut p = placed(rod(5.0, 35.0), 2 + i as u64, Transform::translation(v3(x, 20.0, 0.0))); (p.part, p.name, p.material, p.mass) = (2, "Dowel pin 10 × 35".into(), "Steel".into(), Some(21.6)); whole.push(p); }
    list.push(("assembly", whole));
    list.push(("unit", unit()));
    // many of them in a row, to see how long a large one takes
    list.push(("row", (0..40_u64).flat_map(|i| unit().into_iter().map(move |b| { let t = kern_math::Transform::translation(kern_math::Vec3::new(70.0 * (i % 8) as f64, 70.0 * (i / 8) as f64, 0.0)); Body { id: b.id + 100 * i, piece: Some(b.piece.unwrap_or(b.id + 10) + 100 * i), place: Some(b.place.map_or(t, |p| p.then(&t))), ..b } })).collect()));
    for (name, mut bodies) in list {
        if !names.is_empty() && !names.iter().any(|n| n == name) { continue; }
        if !matches!(name, "unit" | "row") {
            let mass = volume(&bodies[0]) * 2.7e-3;
            let body = &mut bodies[0];
            (body.name, body.material, body.mass) = (title(name).into(), "Aluminium 6082".into(), Some(mass));
        }
        let all = Solids::new(&bodies).called(match name { "assembly" => "Plate with pins", "unit" => "Bearing unit", _ => "" });
        let start = std::time::Instant::now();
        // everything a plate can say needs a larger sheet
        let mut sheet = Sheet::propose(&all, &Wish { paper: (name == "dressed").then_some(Paper::A3), ..Wish::default() });
        if name == "dressed" { dress(&mut sheet, &all, &bodies[0]); }
        (sheet.title.number, sheet.title.revision, sheet.title.date) = (format!("P-{:03}", name.len() * 7), "A".into(), "2026-12-25".into());
        let took = start.elapsed();
        let start = std::time::Instant::now();
        let d = sheet.draw(&all);
        println!("{name}: {} at {}, {} views, {} sizes, {} of them tight, {} missing, {} not drawn; proposed in {took:.1?}, drawn in {:.1?}", sheet.paper.name(), scale_name(sheet.scale), sheet.views.len(), sheet.sizes.len(), d.sizes.iter().filter(|s| s.tight).count(), sheet.missing(&all).len(), d.troubles.len(), start.elapsed());
        for s in d.sizes.iter().filter(|s| s.tight) { println!("   tight: {}", words(&d, s.size).join(" | ")); }
        for t in &d.troubles { println!("   {}", t.why.english()); }
        for l in sheet.missing(&all) { println!("   {}: {}", l.name.english(), l.why.english()); }
        for (end, data) in [("pdf", d.pdf()), ("svg", d.svg().into_bytes()), ("dxf", d.dxf().into_bytes()), ("txt", sheet.to_text().into_bytes())] { if let Err(e) = std::fs::write(format!("{to}/{name}.{end}"), data) { println!("   {e}"); } }
    }
}
