//! A circuit board as a solid of its own.
use app_doc::case::{Board, Peg, Thing};
use app_doc::circuit::{Circuit, Rim};
use app_doc::steps::Does;
use app_doc::Part;
use app_engine::Engine;
use std::f64::consts::PI;
use std::sync::Arc;

#[test]
fn a_board_has_its_true_outline_and_a_box_for_each_part() {
    let thing = |no, id: &str, above, below| Thing { no, id: id.into(), above, below, ..Thing::default() };
    let board = Board { w: 50.0, d: 20.0, t: 1.6, pegs: vec![Peg { no: 1, id: "H1".into(), x: -15.0, y: 0.0, d: 3.2 }], things: vec![thing(2, "J1", Some([-4.0, -11.0, 4.0, -3.0, 3.0]), Some([-3.0, -9.0, 3.0, -5.0, 1.0])), thing(3, "U1", Some([5.0, 0.0, 9.0, 4.0, 1.0]), None)], ..Board::default() };
    // a half circle at the right end, and a hole with a diameter of 4 that the outline has itself; whichever way round they are told
    let one = [vec![[-20.0, -10.0, 0.0], [20.0, -10.0, 1.0], [20.0, 10.0, 0.0], [-20.0, 10.0, 0.0]], vec![[-20.0, 10.0, 0.0], [20.0, 10.0, -1.0], [20.0, -10.0, 0.0], [-20.0, -10.0, 0.0]]];
    for (rim, k) in one.into_iter().zip([-1.0, 1.0]) {
        let rims = vec![Rim { at: rim }, Rim { at: vec![[22.0, 0.0, k], [18.0, 0.0, k]] }];
        let mut p = Part::new("Board");
        p.add(Does::Circuit(Circuit { board: Arc::new(board.clone()), rims }));
        let b = Engine::default().build(&p, &Default::default()).unwrap();
        assert_eq!(b.failed(), 0);
        let v: Vec<f64> = b.bodies.iter().map(|s| s.body.mass().unwrap().volume).collect();
        let flat = 800.0 + 50.0 * PI - 4.0 * PI - 1.6 * 1.6 * PI;
        for (is, want) in v.iter().zip([flat * 1.6, 8.0 * 8.0 * 3.0, 6.0 * 4.0, 16.0]) { assert!((is - want).abs() < 1e-3, "{v:?}"); }
        assert_eq!(v.len(), 4);
    }
}
