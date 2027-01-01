//! Coils are as large as said, their turns never touch, and they have what was wanted.

use ecad_board::{Board, Geometry, Layer};
use ecad_winding::{Form, Wanted, Winding};

const NEW: &str = "(kicad_pcb (version 20260710) (generator \"x\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (7 \"B.SilkS\" user) (25 \"Edge.Cuts\" user) (31 \"F.CrtYd\" user) (29 \"B.CrtYd\" user) (35 \"F.Fab\" user)))";

fn on_board(w: &Winding) -> Board {
    let mut b = Board::parse(NEW).unwrap();
    b.edit("Coil", |e| ecad_winding::add(e, w, "1uH", ecad_geom::pt(0, 0), None)).unwrap();
    b
}

/// Points along the middle of the copper of one side, in mm.
fn points(b: &Board, layer: Layer) -> Vec<Vec<[f64; 2]>> {
    let mm = |p: ecad_geom::Pt| [f64::from(p.x) / 1e6, f64::from(p.y) / 1e6];
    let of = |s: &ecad_board::Shape| match &s.geometry {
        Geometry::Line(a, b) => {
            let (a, b) = (mm(*a), mm(*b));
            (0..=40).map(|i| [0, 1].map(|k| a[k] + (b[k] - a[k]) * f64::from(i) / 40.0)).collect()
        }
        Geometry::Arc(arc) => {
            let (a, m, b) = (mm(arc.start), mm(arc.mid), mm(arc.end));
            let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            let up = [m[0] - middle[0], m[1] - middle[1]];
            (0..=60)
                .map(|i| {
                    let (sin, cos) = (f64::from(i) * 3f64.to_radians()).sin_cos();
                    [0, 1].map(|k| middle[k] + (a[k] - middle[k]) * cos + up[k] * sin)
                })
                .collect()
        }
        other => panic!("{other:?}"),
    };
    b.footprints[0].shapes.iter().filter(|s| s.layers.contains(layer)).map(of).collect()
}

#[test]
fn turns_keep_their_gap_and_the_size_is_right() {
    for form in [Form::Round, Form::Square] {
        for (turns, both) in [(3.0, false), (4.5, false), (5.0, true), (5.5, true)] {
            let w = Winding { form, turns, both, outer: 12_000_000, width: 250_000, gap: 200_000, ..Winding::default() };
            assert!(w.fits());
            let b = on_board(&w);
            assert_eq!(b.footprints[0].pads.len(), if both { 3 } else { 2 });
            for layer in if both { vec![Layer::F_CU, Layer::B_CU] } else { vec![Layer::F_CU] } {
                let pieces = points(&b, layer);
                // Without the piece that leads out.
                let far = pieces.iter().flatten().filter(|p| p[0] > -5.9).map(|p| p[0].hypot(if form == Form::Round { p[1] } else { 0.0 })).fold(0.0, f64::max);
                assert!((far - 5.875).abs() < 0.13, "{form:?} {turns}: {far}");
                let order: Vec<&Vec<[f64; 2]>> = pieces.iter().collect();
                for (i, a) in order.iter().enumerate() {
                    for c in order.iter().skip(i + 1) {
                        let is_joined = [a[0], a[a.len() - 1]].iter().any(|p| [c[0], c[c.len() - 1]].iter().any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-3));
                        if is_joined {
                            continue;
                        }
                        let near = a.iter().flat_map(|p| c.iter().map(move |q| (p[0] - q[0]).hypot(p[1] - q[1]))).fold(f64::MAX, f64::min);
                        assert!(near > 0.449, "{form:?} {turns} {both}: {near}");
                    }
                }
                // The pads keep away from all turns but their own.
                for pad in b.footprints[0].pads.iter().filter(|p| p.layers.contains(layer)) {
                    let at = [f64::from(pad.position.x) / 1e6, f64::from(pad.position.y) / 1e6];
                    let radius = if pad.drill.is_some() { 0.3 } else { 0.4 };
                    let touching = pieces.iter().filter(|p| p.iter().any(|q| (q[0] - at[0]).hypot(q[1] - at[1]) < radius + 0.125 + 0.199)).count();
                    // The end of the way and the piece it goes on with.
                    assert!((1..=3).contains(&touching), "{form:?} {turns} {both}, pad {}: {touching}", pad.number);
                }
            }
        }
    }
}

#[test]
fn what_was_calculated_is_close_to_the_formula_of_others() {
    // They name up to 8 % where the gap is as wide as the track. The ends, which the formula leaves out, add a little.
    for form in [Form::Round, Form::Square] {
        for (outer, turns) in [(20_000_000, 8.0), (40_000_000, 5.0), (10_000_000, 9.0)] {
            let w = Winding { form, outer, turns, ..Winding::default() };
            let (real, about) = (w.values(1e5).henries, w.about());
            println!("{form:?} {outer} {turns}: {real:e} {about:e}");
            assert!((real / about - 1.0).abs() < 0.08, "{form:?} {outer} {turns}: {real:e} {about:e}");
        }
    }
    // By hand: 0.0172 ohms times mm2 per m, over 0.2 by 0.035 mm.
    let v = Winding::default().values(100.0);
    assert!((v.ohms / (v.length * 1.72e-5 / (0.2 * 0.035)) - 1.0).abs() < 0.01, "{v:?}");
}

#[test]
fn finds_the_coil_for_a_value() {
    for (henries, both) in [(1e-6, false), (4.7e-6, false), (10e-6, true)] {
        let max = Winding { both, outer: 25_000_000, width: 200_000, gap: 200_000, ..Winding::default() };
        let (w, v) = max.for_inductance(&Wanted { henries, hertz: 1e5 }).unwrap();
        assert!((v.henries / henries - 1.0).abs() < 0.005, "{w:?} {v:?}");
        assert!(w.outer <= max.outer && w.fits());
    }
    let tiny = Winding { outer: 5_000_000, ..Winding::default() };
    let Err(Some(most)) = tiny.for_inductance(&Wanted { henries: 1e-3, hertz: 1e5 }) else { panic!() };
    assert!(most.henries < 2e-6);
}

#[test]
fn takes_the_place_of_a_part_and_keeps_its_nets() {
    let mut b = Board::parse(NEW.replace(
        "(35 \"F.Fab\" user))",
        "(35 \"F.Fab\" user)) (footprint \"L:0805\" (layer \"F.Cu\") (at 30 40) (property \"Reference\" \"L7\" (at 0 0) (layer \"F.SilkS\"))
          (pad \"1\" smd rect (at -1 0) (size 1 1) (layers \"F.Cu\") (net \"SW\")) (pad \"2\" smd rect (at 1 0) (size 1 1) (layers \"F.Cu\") (net \"OUT\")))",
    ))
    .unwrap();
    let old = b.footprints[0].node;
    b.edit("Coil", |e| ecad_winding::add(e, &Winding { both: true, ..Winding::default() }, "1uH", ecad_geom::pt(0, 0), Some(old))).unwrap();
    let f = &b.footprints[0];
    let nets: Vec<&str> = f.pads.iter().map(|p| b.nets[p.net.0 as usize].as_str()).collect();
    assert_eq!((b.footprints.len(), f.reference(), nets), (1, "L7", vec!["SW", "OUT", ""]));
}
