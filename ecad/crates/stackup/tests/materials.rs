//! Another material in the stack of a board, and the remark that turns it against the glass.

use ecad_board::{Board, has_chosen_stack};
use ecad_signal::material::{Cloth, Foil, Laminate};
use ecad_signal::{Known, Stack};
use ecad_stackup::{Material, turn, turned, with_material};

fn board(setup: &str) -> Board {
    Board::parse(format!(
        r#"(kicad_pcb (version 20260206) (generator "x") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user) (19 "Cmts.User" user))
        (setup {setup})
        (gr_rect (start 10 10) (end 80 60) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts")))"#
    ))
    .unwrap()
}

fn put(board: &mut Board, new: &Material) {
    let (stack, thickness) = with_material(board, new).unwrap();
    board.edit("Material", |e| e.set_stackup(&stack, thickness)).unwrap();
}

#[test]
fn a_board_gets_another_material_and_keeps_the_rest() {
    let mut b = board(
        r#"(stackup (layer "F.Mask" (type "Top Solder Mask") (thickness 0.01)) (layer "F.Cu" (type "copper") (thickness 0.035))
        (layer "dielectric 1" (type "prepreg") (thickness 0.08 locked) (material "FR4") (epsilon_r 4.1) (loss_tangent 0.02) (spec_frequency 2000000000))
        (layer "In1.Cu" (type "copper") (thickness 0.0152))
        (layer "dielectric 2" (type "core") (thickness 0.5) (material "FR4") (epsilon_r 4.4) (loss_tangent 0.02)
            addsublayer (thickness 0.7) (material "FR4 2116") (epsilon_r 4.4) (loss_tangent 0.02))
        (layer "In2.Cu" (type "copper") (thickness 0.0152))
        (layer "dielectric 3" (type "prepreg") (thickness 0.08) (material "FR4") (epsilon_r 4.1) (loss_tangent 0.02))
        (layer "B.Cu" (type "copper") (thickness 0.035)) (copper_finish "ENIG"))"#,
    );
    let new = Material { laminate: Laminate::named("Megtron 6"), cloth: Cloth::named("1078"), foil: Foil::named("hvlp") };
    assert!(new.laminate.is_some());
    put(&mut b, &new);
    let text = b.doc.write(Default::default()).to_string();
    for kept in ["(thickness 0.08 locked)", "(copper_finish \"ENIG\")", "\"F.Mask\"", "addsublayer"] {
        assert!(text.contains(kept), "{kept} is gone from {text}");
    }
    let stack = Stack::of(&b);
    let sheets: Vec<_> = stack.between.iter().flat_map(|b| &b.sheets).collect();
    assert_eq!(sheets.len(), 4);
    for s in &sheets {
        assert_eq!(s.made.laminate, new.laminate);
        assert!(s.loss < 0.005 && s.permittivity < 3.8, "{s:?}");
    }
    // Thin sheets get the glass, thick ones keep theirs.
    let cloths: Vec<_> = sheets.iter().map(|s| s.made.cloth.map(|c| c.name)).collect();
    assert_eq!(cloths, [Some("1078"), None, Some("2116"), Some("1078")]);
    assert_eq!(stack.foil.map(|f| f.name), Some("hvlp"));
    b.undo();
    assert!(b.doc.write(Default::default()).to_string().contains("(epsilon_r 4.1)"));
}

#[test]
fn a_board_without_a_stack_gets_a_usual_one_first() {
    let mut b = board("");
    assert!(!has_chosen_stack(&b.doc));
    put(&mut b, &Material { cloth: Cloth::named("1080"), ..Material::default() });
    let stack = Stack::of(&b);
    assert_eq!(stack.known, Known::Described);
    assert!(stack.between[0].sheets.iter().any(|s| s.made.cloth.is_some_and(|c| c.name == "1080")), "{stack:?}");
}

#[test]
fn the_factory_is_asked_once_to_turn_the_board() {
    let mut b = board("");
    assert!(turned(&b).is_none());
    b.edit("Turn", |e| turn(e, 10.0)).unwrap();
    b.edit("Turn", |e| turn(e, 12.5)).unwrap();
    assert_eq!(turned(&b).map(|t| t.0), Some(12.5));
    assert_eq!(b.texts.len(), 1);
    // Beside the board, not on it.
    assert!(b.texts[0].position.y > 60_000_000);
    b.edit("Turn", |e| turn(e, 0.0)).unwrap();
    assert!(turned(&b).is_none() && b.texts.is_empty());
}
