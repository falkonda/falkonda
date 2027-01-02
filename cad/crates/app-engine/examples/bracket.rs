//! Draws the bracket of the guide to sizes, and the table that belongs to it:
//! `cargo run -p app-engine --example bracket -- docs/guide/scenes`
use app_doc::steps::*;
use app_doc::{Item, Param, Part, Project, What};
use app_engine::{Engine, Order};
use app_sketch::Sketch as Paper;

const TABLE: &str = "Name\twide\thigh\tRib\tMaterial\nSmall\t36\t40\tno\tSteel\nMedium\t56\t60\tyes\tSteel\nLarge\t84\t90\tyes\tBrass\n";

fn main() {
    let mut p = Part::new("Bracket");
    for (id, v, note) in [("wide", 56.0, "Along the wall"), ("high", 60.0, "Up the wall"), ("wall", 5.0, "How thick the sheet is")] { p.params.push(Param { id: id.into(), v: v.into(), note: note.into() }); }
    let eng = Engine::default();
    let add = |p: &mut Part, name: &str, does: Does| { let id = p.add(does); p.step_mut(id).unwrap().name = name.into(); id };
    let base = add(&mut p, "Base", Does::Simple(Simple { y: 27.5.into(), w: "wide".into(), l: 55.0.into(), h: "wall".into(), r: 0.0.into(), ..Default::default() }));
    let back = add(&mut p, "Wall", Does::Simple(Simple { y: "wall / 2".into(), w: "wide".into(), l: "wall".into(), h: "high".into(), ..Default::default() }));
    let b = eng.build(&p, &Order::default()).unwrap();
    let face = |step: u32, k: usize, v: f64| *b.bodies[0].faces.iter().find(|f| f.step == step && (f.near[k] - v).abs() < 0.01 && f.near[2] > 4.0).unwrap();
    let hole = |on: On, y: Num, spots: &[&str]| Does::Hole(Hole { on, spots: spots.iter().map(|x| Spot { x: (*x).into(), y: y.clone() }).collect(), fit: Fit::Clear, screw: "M5".into(), head: Head::None, ..Default::default() });
    add(&mut p, "Holes in the base", hole(On::Face(face(base, 2, 5.0)), 40.0.into(), &["wide / 2 - 10", "10 - wide / 2"]));
    add(&mut p, "Holes in the wall", hole(On::Face(face(back, 1, 5.0)), "high - 12".into(), &["wide / 2 - 10", "10 - wide / 2"]));
    let mut s = Paper::new();
    let q = [[4.0, 4.0], [34.0, 4.0], [4.0, 34.0]];
    for i in 0..3 { s.line(q[i], q[(i + 1) % 3]).unwrap(); }
    let k = add(&mut p, "Rib outline", Does::Sketch(Sketch { on: On::Right, draw: Drawing(s), ..Default::default() }));
    add(&mut p, "Rib", Does::Extrude(Extrude { of: k, h: "wall".into(), to: To::Both, ..Default::default() }));
    p.now = p.steps.len();
    let b = eng.build(&p, &Order::default()).unwrap();
    for (d, s) in b.steps.iter().zip(&p.steps) { println!("{}: {:?} {:?}", s.name, d.is, d.remarks); }
    b.refresh(&mut p);
    println!("{:.1} mm³", b.bodies[0].body.mass().unwrap().volume);
    let mut q = p.clone();
    q.take_sizes(TABLE).unwrap();
    for i in 0..3 { let r = q.row(i).unwrap(); let b = eng.build(&r, &Order::default()).unwrap(); println!("{}: {:.1} mm³ {:?}", r.called(), b.bodies[0].body.mass().unwrap().volume, b.trouble(&r)); assert!(b.trouble(&r).is_none() && b.bodies.len() == 1); }
    let mut all = Project::new("Bracket");
    all.items.push(Item { id: 1, what: What::Part(p) });
    all.last = 1;
    if let Some(to) = std::env::args().nth(1) { std::fs::write(format!("{to}/bracket-sizes.cad"), all.write()).unwrap(); std::fs::write(format!("{to}/bracket-sizes.tsv"), TABLE).unwrap(); }
}
