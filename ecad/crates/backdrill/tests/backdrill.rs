//! A fast pair that goes from the front to the third of six layers and comes up again, so that four holes go on for
//! 1.4 mm below it.

mod pair;

use ecad_advice::Advisor;
use ecad_backdrill::{LABEL, Plan, Verdict, Wish, clear, plan, put, stands};
use ecad_board::{Board, Layer};
use ecad_channel::Eyes;
use ecad_rules::Rules;
use ecad_shape::Places;
use pair::text;

fn inner(n: u32) -> Layer {
    Layer::inner(n).unwrap()
}

fn board(below: f64, more: &str) -> Board {
    Board::parse(text(below, more)).unwrap()
}

fn at(speed: f64) -> Wish {
    Wish { speed: Some(speed * 1e9), ..Wish::default() }
}

fn drill(b: &mut Board, p: &Plan) {
    b.edit(LABEL, |e| put(e, p)).unwrap();
    // As it is after it was saved and opened again.
    *b = Board::parse(b.doc.write(Default::default())).unwrap();
}

/// How high the eye is at the worst receiver.
fn eye(b: &Board, speed: f64) -> f64 {
    let rules = Rules::load(b, &Places::new(b));
    let advisor = Advisor::new(b, &rules);
    let nets = (0..b.nets.len() as u32).map(ecad_board::NetId).collect();
    let sights = Eyes::alone(&advisor, b, |_| Some(speed * 1e9), &nets).sights(|_| true);
    sights.iter().map(ecad_channel::Sight::height).reduce(f64::min).unwrap()
}

#[test]
fn faster_signals_stand_less() {
    let b = board(0.5, "");
    // 1.4 mm. At the usual 5 Gbit/s, 1.5 mm are fine.
    let slow = plan(&b, &Wish::default());
    assert_eq!((slow.kinds.len(), slow.kinds[0].name, slow.kinds[0].nets), (1, "PCI Express", 2));
    assert_eq!((slow.stubs.len(), slow.drilled().count()), (4, 0));
    assert!(slow.stubs.iter().all(|s| s.verdict == Verdict::Short && s.long < stands(5e9)), "{:?}", slow.stubs);
    // At 16 Gbit/s, 0.48 mm are.
    let fast = plan(&b, &at(16.0));
    assert_eq!(fast.drilled().count(), 4, "{:?}", fast.stubs);
    for s in &fast.stubs {
        assert_eq!((s.from, s.keep, s.to, s.size), (Layer::B_CU, inner(2), inner(3), 400_000));
        assert!(s.rest == 500_000 && s.long > 1_300_000, "{s:?}");
    }
    assert_eq!(fast.runs(), [(Layer::B_CU, inner(3), 400_000, 4)]);
}

#[test]
fn the_drill_stops_early_enough() {
    // The fourth layer is only 0.1 mm away, and a drill is not that exact.
    let p = plan(&board(0.1, ""), &at(16.0));
    assert_eq!(p.drilled().count(), 4, "{:?}", p.stubs);
    assert!(p.stubs.iter().all(|s| s.to == inner(4) && s.rest > 1_000_000));
    // More may be asked for.
    let p = plan(&board(0.5, ""), &Wish { spare: 1_300_000, ..at(16.0) });
    assert!(p.stubs.iter().all(|s| s.verdict == Verdict::NoDepth), "{:?}", p.stubs);
}

#[test]
fn both_lines_of_a_pair_or_none() {
    // From the middle of the hole 0.45 mm to the middle of this track, so 0.15 mm from the drill to its edge.
    let led = r#"(segment (start 10 19.55) (end 20 19.55) (width 0.2) (layer "In4.Cu") (net "/LED"))"#;
    let p = plan(&board(0.5, led), &at(16.0));
    let of = |x: i32, y: i32| p.stubs.iter().find(|s| (s.at.x, s.at.y) == (x * 1_000_000, y * 1_000_000)).unwrap();
    assert_eq!(of(15, 20).verdict, Verdict::NoRoom(inner(4), "a track of /LED".to_owned()));
    assert_eq!(of(15, 21).verdict, Verdict::Pair("/PCIE_TX0_P".to_owned()));
    assert_eq!((of(55, 20).verdict.clone(), of(55, 21).verdict.clone()), (Verdict::Drill, Verdict::Drill));
    // On a layer that the drill doesn't reach, it is not in the way.
    let p = plan(&board(0.5, &led.replace("In4.Cu", "F.Cu")), &at(16.0));
    assert_eq!(p.drilled().count(), 4);
}

#[test]
fn nets_that_somebody_names_are_drilled() {
    let named = Wish { nets: Some(["/PCIE_TX0_P".to_owned()].into()), ..Wish::default() };
    let p = plan(&board(0.5, ""), &named);
    assert_eq!((p.stubs.len(), p.drilled().count()), (2, 2), "{:?}", p.stubs);
}

#[test]
fn it_is_written_and_the_signal_gets_better() {
    let mut b = board(0.5, "");
    let before = eye(&b, 16.0);
    let first = plan(&b, &at(16.0));
    assert!(first.raises && first.now == 0);
    drill(&mut b, &first);
    let written = b.doc.write(Default::default());
    assert_eq!(written.matches(r#"(layers "B.Cu" "In3.Cu")"#).count(), 4, "{written}");
    assert!(written.contains("(version 20251101)") || b.version > 20_251_101);
    let after = eye(&b, 16.0);
    assert!(after > before + 0.1, "{before} to {after}");
    // Looked at again, it is the same plan, and once more changes nothing.
    let again = plan(&b, &at(16.0));
    assert_eq!((again.now, again.drilled().count(), again.raises), (4, 4, false));
    assert_eq!(again.stubs, first.stubs);
    drill(&mut b, &again);
    assert_eq!(b.doc.write(Default::default()), written);
    b.edit(LABEL, |e| clear(e).map(|n| assert_eq!(n, 4))).unwrap();
    assert!(!b.doc.write(Default::default()).contains("backdrill"));
}
