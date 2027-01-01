//! What is printed for etching: the right way round, in true size, with a point in each hole.

use ecad_board::{Board, Layer};
use ecad_paper::{Etching, etching, etching_page, svg};
use ecad_scene::{MARKS, Surface};

fn board() -> Board {
    Board::parse(
        r#"(kicad_pcb (version 20250901) (generator "t") (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user)) (net 0 "") (net 1 "A")
        (gr_rect (start 10 10) (end 70 40) (stroke (width 0.1)) (layer "Edge.Cuts"))
        (segment (start 20 20) (end 40 20) (width 1) (layer "F.Cu") (net 1))
        (segment (start 40 20) (end 40 30) (width 1) (layer "B.Cu") (net 1))
        (via (at 40 20) (size 2) (drill 1) (layers "F.Cu" "B.Cu") (net 1))
        (footprint "H" (layer "F.Cu") (at 60 30) (pad "" np_thru_hole circle (at 0 0) (size 3 3) (drill 3) (layers "*.Cu" "*.Mask")))
        (footprint "S" (layer "F.Cu") (at 20 30) (pad "1" thru_hole oval (at 0 0) (size 4 2) (drill oval 3 1) (layers "*.Cu" "*.Mask") (net 1 "A"))))"#,
    )
    .unwrap()
}

#[test]
fn both_sides_with_points_in_the_holes() {
    let sides = etching(&board(), Etching::default());
    assert_eq!(sides.iter().map(|s| s.0).collect::<Vec<_>>(), [Layer::F_CU, Layer::B_CU]);
    for (side, scene) in &sides {
        let holes = scene.sheet(Surface::PlatedHoles).unwrap();
        assert!(holes.bars.iter().all(|b| b.across == 150_000.0), "{side:?}: {:?}", holes.bars);
        // The slot keeps its way: 2 mm between the middles of its ends.
        assert!(holes.bars.iter().any(|b| b.along[0].hypot(b.along[1]) == 1_150_000.0), "{:?}", holes.bars);
        let bare = scene.sheet(Surface::BareHoles).unwrap();
        // A hole without copper has a ring to be seen by.
        assert!(scene.sheet(MARKS).unwrap().bars.iter().any(|b| b.center == bare.bars[0].center && b.across > bare.bars[0].across));
    }
    // Ink comes onto the copper: the front is mirrored, the back is as one sees it through the board.
    let how = Etching::default();
    assert_eq!(sides.iter().map(|s| etching_page(s, how).flipped).collect::<Vec<_>>(), [true, false]);
    assert!(svg(&etching_page(&sides[0], how)).contains("width=\"297mm\" height=\"210mm\""));
}

#[test]
fn the_crosses_of_both_sides_lie_on_each_other() {
    let sides = etching(&board(), Etching::default());
    let crosses = |i: usize| {
        let (_, scene) = &sides[i];
        let all = scene.sheet(MARKS).unwrap().bars.iter().filter(|b| b.along[0].hypot(b.along[1]) > 1_900_000.0);
        all.map(|b| b.center).collect::<Vec<_>>()
    };
    assert_eq!(crosses(0), crosses(1));
    assert_eq!(crosses(0).iter().filter(|c| c.iter().all(|v| (v - 5_950_000).abs() < 10)).count(), 2, "{:?}", crosses(0));
}

#[test]
fn real_holes_and_negatives() {
    let how = Etching { is_negative: true, mark: None };
    let sides = etching(&board(), how);
    assert!(sides[0].1.sheet(Surface::PlatedHoles).unwrap().bars.iter().all(|b| b.across == 500_000.0));
    let page = etching_page(&sides[0], how);
    assert_eq!((page.paints[0].1, page.paints[1].1), ([0.0, 0.0, 0.0, 1.0], [1.0; 4]));
}
