//! Pairs, side by side: where one line falls behind, and what puts it right.

use crate::person::Person;
use crate::tiny::squeeze;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::{Event, Key, Mods};
use ecad_board::Board;

/// Two pairs from U1 to U2: one goes straight, the other turns back in four bends.
pub fn board() -> String {
    let chip = |name: &str, x: f64, pads: &[(&str, f64, f64)]| {
        let pads: String = pads.iter().enumerate().map(|(i, (net, x, y))| {
            let pin = &net[1..];
            format!(r#"(pad "{}" smd rect (at {x} {y}) (size 0.15 0.15) (layers "F.Cu") (net "{net}") (pinfunction "{pin}") (pintype "bidirectional"))"#, i + 1)
        }).collect();
        format!(
            r#"(footprint "Package_DFN:QFN-56" (layer "F.Cu") (at 0 0) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
            (property "Value" "CHIP" (at 0 0) (layer "F.Fab")) {pads}
            (pad "9" smd rect (at {x} 56) (size 0.3 0.3) (layers "F.Cu") (net "GND") (pinfunction "GND") (pintype "passive")))
            (via (at {x} 56) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net "GND"))"#
        )
    };
    // The bends of the inner line, 0.35 mm from the outer one.
    let (d, k) = (0.35, 0.35 * (22.5f64).to_radians().tan());
    let outer = vec![[10.0, 10.0], [60.0, 10.0], [64.0, 14.0], [64.0, 40.0], [60.0, 44.0], [10.0, 44.0]];
    let inner = vec![[10.0, 10.0 + d], [60.0 - k, 10.0 + d], [64.0 - d, 14.0 + k], [64.0 - d, 40.0 - k], [60.0 - k, 44.0 - d], [10.0, 44.0 - d]];
    let ways = [
        ("/PCIE_TX0_P", outer),
        ("/PCIE_TX0_N", inner),
        ("/PCIE_TX1_P", vec![[10.0, 52.0], [60.0, 52.0]]),
        ("/PCIE_TX1_N", vec![[10.0, 52.35], [60.0, 52.35]]),
    ];
    let ends = |last: bool| -> Vec<(&str, f64, f64)> {
        ways.iter().map(|(net, w)| (*net, if last { w[w.len() - 1] } else { w[0] })).map(|(n, p): (&str, [f64; 2])| (n, p[0], p[1])).collect()
    };
    let tracks = ways.iter().flat_map(|(net, way)| way.windows(2).map(move |w| {
        let [[a, b], [c, d]] = [w[0], w[1]];
        format!(r#"(segment (start {a:.6} {b:.6}) (end {c:.6} {d:.6}) (width 0.15) (layer "F.Cu") (net "{net}"))"#)
    }));
    let area = "(xy 1 1) (xy 79 1) (xy 79 59) (xy 1 59)";
    format!(
        r#"(kicad_pcb (version 20260206) (generator "x") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user) (19 "Cmts.User" user))
        (gr_rect (start 0 0) (end 80 60) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
        {}{}{}
        (zone (net "GND") (layer "In1.Cu") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.2)
            (fill yes) (polygon (pts {area})) (filled_polygon (layer "In1.Cu") (pts {area}))))"#,
        chip("U1", 5.0, &ends(false)), chip("U2", 70.0, &ends(true)), tracks.collect::<String>()
    )
}

impl Person {
    fn asks_for_pairs(&mut self) {
        self.does(Event::Mods(Mods { alt: true, ..Mods::default() }));
        self.presses(Key::F(7));
        self.does(Event::Mods(Mods::default()));
    }

    /// How far a line of the pair is behind at most and at the end, and what the glass adds.
    fn sees_pair(&mut self, net: &str) -> (f64, f64, f64) {
        self.waits_until(net, |p| matches!(p.app.pair_shown(), Some((n, _, _, Some(_))) if n == net));
        let Some((_, worst, end, Some(glass))) = self.app.pair_shown() else { panic!() };
        (worst, end, glass)
    }
}

fn two() -> Person {
    Person::at(Document::new("a.kicad_pcb".into(), Board::parse(board()).unwrap()))
}

#[test]
fn a_pair_is_mended_where_it_falls_behind() {
    let mut p = two();
    p.wait(0.2);
    assert!(p.app.pair_shown().is_none(), "nothing is worked out before one asks");
    p.asks_for_pairs();
    assert_eq!(p.app.beside(), [Command::Pairs]);
    // The worst is shown first.
    let (worst, end, _) = p.sees_pair("/PCIE_TX0_P");
    assert!(worst < -4.0 && end < -4.0, "{worst} and {end} ps");
    let tracks = p.doc().board.tracks.len();
    p.clicks_button("pair speed 25");
    p.wait(0.2);
    p.sees_pair("/PCIE_TX0_P");
    p.clicks_button("Mend it where it happens");
    p.waits_until("teeth", |p| p.app.pairs_said().is_some());
    p.wait(0.2);
    println!("{:?}", p.app.pairs_said());
    assert!(p.doc().board.tracks.len() > tracks);
    let (worst, end, _) = p.sees_pair("/PCIE_TX0_P");
    assert!(end.abs() < 0.2 && worst.abs() < 4.0, "{worst} and {end} ps");
    p.command('z');
    p.wait(0.2);
    assert_eq!(p.doc().board.tracks.len(), tracks);
    assert!(p.sees_pair("/PCIE_TX0_P").1 < -4.0);
    // A click on a track shows its pair.
    p.clicks(30.0, 52.0);
    let (worst, end, _) = p.sees_pair("/PCIE_TX1_P");
    assert!(worst.abs() < 0.01 && end.abs() < 0.01);
}

#[test]
fn glass_harms_less_after_a_zigzag_or_a_turn() {
    let mut p = two();
    p.clicks(30.0, 52.0);
    p.asks_for_pairs();
    let before = p.sees_pair("/PCIE_TX1_P").2;
    p.clicks_button("turn board");
    p.wait(0.2);
    let turned = p.sees_pair("/PCIE_TX1_P").2;
    assert!(turned < 0.5 * before, "{before} and {turned} ps");
    assert!(p.doc().board.texts.iter().any(|t| t.text.contains("by 10 degrees")));
    p.command('z');
    p.wait(0.2);
    assert!((p.sees_pair("/PCIE_TX1_P").2 - before).abs() < 1e-9);
    p.clicks_button("pair zigzag");
    p.waits_until("a zigzag", |p| p.app.pairs_said().is_some());
    // Until the pair is worked out again, on a slow computer much later, the figures from before stand there.
    p.waits_until("new figures", |p| !matches!(p.app.pair_shown(), Some((_, _, _, Some(g))) if g == before));
    let zigzag = p.sees_pair("/PCIE_TX1_P").2;
    assert!(zigzag < 0.6 * before, "{before} and {zigzag} ps, {:?}", p.app.pairs_said());
}

#[test]
fn the_panel_may_have_any_size() {
    let mut p = two();
    p.asks_for_pairs();
    p.sees_pair("/PCIE_TX0_P");
    let mut wrong = Vec::new();
    squeeze(&mut p, "pairs", &mut wrong);
    assert!(wrong.is_empty(), "{wrong:#?}");
}
