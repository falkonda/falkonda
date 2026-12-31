use ecad_board::Board;
use ecad_fab::{Job, Stamp};
use std::collections::HashSet;

const BOARD: &str = r#"(kicad_pcb (version 20241229) (generator "x") (general (thickness 1.6))
  (title_block (title "Lamp") (date "2026-01-02") (rev "B") (company "A & B"))
  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (3 "B.Mask" user) (1 "F.Mask" user) (25 "Edge.Cuts" user))
  (net 0 "") (net 1 "A") (net 2 "B")
  (gr_rect (start 100 50) (end 140 80) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
  (footprint "R:R" (layer "F.Cu") (at 110 60 30)
    (property "Reference" "R1" (at 0 0) (layer "F.SilkS"))
    (pad "1" smd roundrect (at -1 0 30) (size 1 1.4) (layers "F.Cu" "F.Mask") (roundrect_rratio 0.2)
      (chamfer_ratio 0.3) (chamfer top_left) (net 1 "A"))
    (pad "2" smd rect (at 1 0 30) (size 1 1.4) (layers "F.Cu" "F.Mask") (net 2 "B")))
  (footprint "R:R" (layer "B.Cu") (at 130 60 30)
    (property "Reference" "R2" (at 0 0) (layer "B.SilkS"))
    (pad "1" smd roundrect (at -1 0 30) (size 1 1.4) (layers "B.Cu" "B.Mask") (roundrect_rratio 0.2)
      (chamfer_ratio 0.3) (chamfer bottom_left) (net 1 "A"))
    (pad "2" smd rect (at 1 0 30) (size 1 1.4) (layers "B.Cu" "B.Mask") (net 2 "B")))
  (footprint "H:H" (layer "F.Cu") (at 120 70)
    (property "Reference" "H1" (at 0 0) (layer "F.SilkS"))
    (pad "1" thru_hole circle (at 0 0) (size 2.6 2.6) (drill 2.2) (layers "*.Cu" "*.Mask") (net 1 "A"))
    (pad "1" connect circle (at 0 0) (size 3.8 3.8) (layers "F.Cu" "F.Mask") (net 1 "A")))
  (segment (start 111 60) (end 125 60) (width 0.25) (layer "F.Cu") (net 2))
  (via (at 125 60) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net 2)))"#;

fn written(text: &str) -> String {
    let mut board = Board::parse(text).unwrap();
    ecad_connect::settle_nets(&mut board);
    let stamp = Stamp::now();
    let file = ecad_exchange::ipc2581(&Job { board: &board, name: "lamp", stamp: &stamp });
    assert_eq!(file.name, "lamp-ipc2581.xml");
    file.text
}

/// What this attribute says wherever such an element has it.
fn all<'a>(text: &'a str, element: &str, attribute: &str) -> Vec<&'a str> {
    let (open, key) = (format!("<{element} "), format!(" {attribute}=\""));
    let heads = text.split(open.as_str()).skip(1).map(|r| r.split('>').next().unwrap());
    // The space in front of the first attribute went with the name.
    let from = |head: &'a str| {
        let at = if head.starts_with(&key[1..]) { key.len() - 1 } else { head.find(&key)? + key.len() };
        head[at..].split('"').next()
    };
    heads.filter_map(from).collect()
}

/// The text of the element whose head holds this.
fn element<'a>(text: &'a str, name: &str, has: &str) -> &'a str {
    let (open, close) = (format!("<{name} "), format!("</{name}>"));
    let mut found = text.split(open.as_str()).skip(1).map(|r| r.split(close.as_str()).next().unwrap());
    found.find(|e| e.split('>').next().unwrap().contains(has)).unwrap()
}

#[test]
fn every_element_is_closed() {
    let text = written(BOARD);
    let mut open = Vec::new();
    for tag in text.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap();
        if let Some(name) = tag.strip_prefix('/') {
            assert_eq!(open.pop(), Some(name));
        } else if !tag.starts_with('?') && !tag.ends_with('/') {
            open.push(tag.split_whitespace().next().unwrap());
        }
    }
    assert!(open.is_empty(), "{open:?}");
    assert!(!text.contains("A & B"));
}

#[test]
fn whatever_is_named_is_there() {
    let text = written(BOARD);
    let set = |e, a| all(&text, e, a).into_iter().collect::<HashSet<_>>();
    let (shapes, packages, parts) = (set("EntryStandard", "id"), set("Package", "name"), set("Component", "refDes"));
    assert_eq!(parts, HashSet::from(["R1", "R2", "H1"]));
    assert!(set("StandardPrimitiveRef", "id").is_subset(&shapes));
    assert!(set("Component", "packageRef").is_subset(&packages));
    assert!(set("PinRef", "componentRef").is_subset(&parts));
    assert!(set("LayerFeature", "layerRef").is_subset(&set("Layer", "name")));
    assert_eq!(set("PhyNet", "name"), HashSet::from(["A", "B"]));
}

#[test]
fn equal_parts_on_both_sides_have_one_package() {
    let text = written(BOARD);
    assert_eq!(all(&text, "Package", "name"), ["R", "H"]);
    let back = element(&text, "Component", "refDes=\"R2\"");
    assert!(back.contains("mirror=\"true\""), "{back}");
    assert!(!element(&text, "Component", "refDes=\"R1\"").contains("mirror=\"true\""));
}

#[test]
fn pads_on_one_another_are_one_pin_of_the_largest_shape() {
    let text = written(BOARD);
    let hole = element(&text, "Package", "name=\"H\"");
    assert_eq!(all(hole, "Pin", "number"), ["1"]);
    assert_eq!(all(hole, "Pin", "type"), ["THRU"]);
    let shape = all(hole, "StandardPrimitiveRef", "id")[0];
    let entry = element(&text, "EntryStandard", &format!("id=\"{shape}\""));
    assert_eq!(all(entry, "Circle", "diameter"), ["3.8"]);
}

/// Four layers of 60 × 20 mm. The middle is film, folded down, and a plate is behind a part on it.
const NECK: &str = r#"(kicad_pcb (version 20241229) (generator "x") (general (thickness 1.6))
  (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (3 "B.Mask" user) (1 "F.Mask" user) (25 "Edge.Cuts" user))
  (net 0 "") (net 1 "A")
  (gr_rect (start 0 0) (end 60 20) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
  (segment (start 5 10) (end 55 10) (width 0.25) (layer "In1.Cu") (net 1))"#;
const FLEX: &str = r#"
  (zone (net 0) (net_name "") (layers "F.Cu" "B.Cu") (name "Flex 1") (hatch edge 0.5) (connect_pads (clearance 0)) (min_thickness 0.25)
    (keepout (tracks not_allowed) (vias not_allowed) (pads not_allowed) (copperpour not_allowed) (footprints not_allowed)) (fill)
    (polygon (pts (xy 20 -1) (xy 40 -1) (xy 40 21) (xy 20 21))))
  (zone (net 0) (net_name "") (layers "F.Cu" "In1.Cu" "In2.Cu" "B.Cu") (name "Bend 1: 90° down, radius 2 mm") (hatch edge 0.5) (connect_pads (clearance 0)) (min_thickness 0.25)
    (keepout (tracks allowed) (vias not_allowed) (pads not_allowed) (copperpour allowed) (footprints not_allowed)) (fill)
    (polygon (pts (xy 28 -1) (xy 31.253 -1) (xy 31.253 21) (xy 28 21))))
  (zone (net 0) (net_name "") (layer "B.Cu") (name "Stiffener 1: Polyimide 0.2 mm") (hatch edge 0.5) (connect_pads (clearance 0)) (min_thickness 0.25)
    (keepout (tracks allowed) (vias allowed) (pads allowed) (copperpour allowed) (footprints allowed)) (fill)
    (polygon (pts (xy 34 5) (xy 38 5) (xy 38 15) (xy 34 15))))"#;

#[test]
fn a_flexible_part_has_its_own_layers() {
    let text = written(&format!("{NECK}{FLEX})"));
    let zones = all(&text, "StackupZone", "name");
    assert_eq!(zones, ["Rigid a", "Rigid b", "Flex 1 with Stiffener 1", "Flex 1"]);
    assert_eq!(all(&text, "StackupZone", "stackupRef"), ["stackup", "stackup", "Flex 1 with Stiffener 1", "Flex 1"]);
    let own = |stack: &str| all(element(&text, "Stackup", &format!("name=\"{stack}\"")), "StackupLayer", "layerOrGroupRef");
    let film = ["COVERLAY_FRONT_FLEX_1", "GLUE_FRONT_FLEX_1", "In1.Cu", "DIELECTRIC_2", "In2.Cu", "GLUE_BACK_FLEX_1", "COVERLAY_BACK_FLEX_1"];
    assert_eq!(own("Flex 1"), film);
    assert_eq!(own("Flex 1 with Stiffener 1"), [&film[..], &["STIFFENER_1 Polyimide 0.2mm"]].concat());
    assert_eq!(own("stackup"), ["F.Mask", "F.Cu", "DIELECTRIC_1", "In1.Cu", "DIELECTRIC_2", "In2.Cu", "DIELECTRIC_3", "B.Cu", "B.Mask"]);
    // The layers that end are only on the rigid parts, and those that go on need no word about it.
    let pieces = |layer: &str| element(&text, "Layer", &format!("name=\"{layer}\"")).matches("<Profile").count();
    assert_eq!([pieces("F.Cu"), pieces("In1.Cu"), pieces("GLUE_BACK_FLEX_1")], [2, 0, 2]);
    // Around the plate the film has a hole.
    assert_eq!(element(&text, "StackupZone", "name=\"Flex 1\"").matches("<Cutout").count(), 1);
    let bend = element(&text, "BendArea", "name=\"Bend 1\"");
    assert_eq!([all(bend, "CircularBend", "innerSide")[0], all(bend, "CircularBend", "innerRadius")[0]], ["BOTTOM", "2"]);
    assert_eq!(all(bend, "CircularBend", "innerAngle"), ["90"]);
    assert_eq!(all(&text, "Technology", "type"), ["RIGID_FLEX"]);
    let set = |e, a| all(&text, e, a).into_iter().collect::<HashSet<_>>();
    assert!(set("StackupLayer", "layerOrGroupRef").is_subset(&set("Layer", "name")));
    assert!(set("StackupZone", "stackupRef").is_subset(&set("Stackup", "name")));
    assert!(set("SpecRef", "id").is_subset(&set("Spec", "name")));
}

#[test]
fn a_rigid_board_has_no_zones() {
    let text = written(&format!("{NECK})"));
    assert!(!text.contains("StackupZone") && !text.contains("BendArea") && !text.contains("RIGID_FLEX"));
    assert_eq!(all(&text, "Stackup", "name"), ["stackup"]);
}
