//! Files made here: a board and its schematic with two gates, a resistor, a choke and a sign, and
//! a library.

use crate::{import, import_library, import_pair, is_one, names, trouble};
use ecad_geom::pt;
use ecad_import::Level;
use ecad_import::board::{Layer, PadKind};
use ecad_import::schematic::{LabelKind, PinKind, Power, SymbolThing};

const HEAD: &str = r#"ACCEL_ASCII "test"
(asciiHeader (asciiVersion 3 0) (timeStamp 2025 3 4 12 0 0) (program "P-CAD 2006" "19") (fileUnits Mil))
"#;

const STYLES: &str = r#"
  (textStyleDef "(Default)" (font (fontType Stroke) (fontHeight 100.0) (strokeWidth 10.0)))
  (padStyleDef "Round" (holeDiam 32.0) (startRange 1) (endRange 2)
    (padShape (layerNumRef 1) (padShapeType Ellipse) (shapeWidth 60.0) (shapeHeight 60.0))
    (padShape (layerNumRef 2) (padShapeType Ellipse) (shapeWidth 60.0) (shapeHeight 60.0))
    (padShape (layerType Signal) (padShapeType Ellipse) (shapeWidth 60.0) (shapeHeight 60.0))
    (padShape (layerType Plane) (padShapeType NoConnect)))
  (padStyleDef "Flat" (holeDiam 0.0) (startRange 1) (endRange 2)
    (padShape (layerNumRef 1) (padShapeType Rect) (shapeWidth 40.0) (shapeHeight 60.0))
    (padShape (layerNumRef 2) (padShapeType NoConnect))
    (padShape (layerType Signal) (padShapeType NoConnect))
    (padShape (layerType Plane) (padShapeType NoConnect)))
  (viaStyleDef "Via" (holeDiam 12.0) (startRange 1) (endRange 2)
    (viaShape (layerNumRef 1) (viaShapeType Ellipse) (shapeWidth 24.0) (shapeHeight 24.0))
    (viaShape (layerNumRef 2) (viaShapeType Ellipse) (shapeWidth 24.0) (shapeHeight 24.0))
    (viaShape (layerType Signal) (viaShapeType Ellipse) (shapeWidth 24.0) (shapeHeight 24.0))
    (viaShape (layerType Plane) (viaShapeType NoConnect)))
"#;

const PATTERNS: &str = r#"
  (patternDef "R1206_1" (originalName "R1206")
    (multiLayer (pad (padNum 1) (padStyleRef "Flat") (pt -60.0 0.0)) (pad (padNum 2) (padStyleRef "Flat") (pt 60.0 0.0)))
    (layerContents (layerNumRef 6) (line (pt -60.0 50.0) (pt 60.0 50.0) (width 8.0))
      (attr "RefDes" "" (pt 0.0 70.0) (isVisible True) (justify Center) (textStyleRef "(Default)"))))
  (patternDef "DIP6_1" (originalName "DIP6")
    (multiLayer
      (pad (padNum 1) (padStyleRef "Round") (pt 0.0 0.0)) (pad (padNum 2) (padStyleRef "Round") (pt 0.0 -100.0))
      (pad (padNum 3) (padStyleRef "Round") (pt 0.0 -200.0)) (pad (padNum 4) (padStyleRef "Round") (pt 300.0 -200.0))
      (pad (padNum 5) (padStyleRef "Round") (pt 300.0 -100.0)) (pad (padNum 6) (padStyleRef "Round") (pt 300.0 0.0)))
    (layerContents (layerNumRef 6) (arc (pt 150.0 50.0) (radius 20.0) (startAngle 180.0) (sweepAngle 180.0) (width 8.0))))
"#;

const PARTS: &str = r#"
  (compDef "DUAL_1" (originalName "DUAL")
    (compHeader (sourceLibrary "OWN.LIB") (numPins 6) (numParts 2) (refDesPrefix "U"))
    (compPin "1" (pinName "~A~") (partNum 1) (symPinNum 1) (pinType Input))
    (compPin "2" (pinName "Y") (partNum 1) (symPinNum 2) (pinType Output))
    (compPin "3" (pinName "GND") (partNum 0) (symPinNum 0) (pinType Power))
    (compPin "4" (pinName "~A~") (partNum 2) (symPinNum 1) (pinType Input))
    (compPin "5" (pinName "Y") (partNum 2) (symPinNum 2) (pinType Output))
    (compPin "6" (pinName "VCC") (partNum 0) (symPinNum 0) (pinType Power))
    (attachedSymbol (partNum 1) (altType Normal) (symbolName "GATE"))
    (attachedSymbol (partNum 2) (altType Normal) (symbolName "GATE"))
    (attachedPattern (patternNum 1) (patternName "DIP6") (numPads 6)
      (padPinMap (padNum 1) (compPinRef "1") (padNum 2) (compPinRef "2") (padNum 3) (compPinRef "3")
        (padNum 4) (compPinRef "4") (padNum 5) (compPinRef "5") (padNum 6) (compPinRef "6")))
    (attr "Description" "Two gates"))
  (compDef "RES_1" (originalName "RES")
    (compHeader (sourceLibrary "OWN.LIB") (numPins 2) (numParts 1) (refDesPrefix "R"))
    (compPin "A" (partNum 1) (symPinNum 1) (pinType Passive))
    (compPin "B" (partNum 1) (symPinNum 2) (pinType Passive))
    (attachedSymbol (partNum 1) (altType Normal) (symbolName "BOX"))
    (attachedPattern (patternNum 1) (patternName "R1206") (numPads 2)
      (padPinMap (padNum 1) (compPinRef "B") (padNum 2) (compPinRef "A"))))
"#;

const SYMBOLS: &str = r#"
  (symbolDef "GATE_1" (originalName "GATE")
    (pin (pinNum 1) (pt 0.0 0.0) (rotation 180.0) (pinLength 200.0) (pinDisplay (dispPinName True)))
    (pin (pinNum 2) (pt 300.0 0.0) (outsideEdgeStyle Dot))
    (line (pt 0.0 -100.0) (pt 0.0 100.0) (width 10.0))
    (triplePointArc (pt 0.0 0.0) (pt 0.0 -100.0) (pt 0.0 100.0) (width 10.0))
    (attr "RefDes" "" (pt 0.0 150.0) (isVisible True) (textStyleRef "(Default)")))
  (symbolDef "BOX_1" (originalName "BOX")
    (pin (pinNum 1) (pt 100.0 0.0) (rotation 180.0) (pinLength 100.0))
    (pin (pinNum 2) (pt 400.0 0.0) (pinLength 100.0))
    (line (pt 100.0 -50.0) (pt 400.0 -50.0)) (line (pt 100.0 50.0) (pt 400.0 50.0))
    (line (pt 100.0 -50.0) (pt 100.0 50.0)) (line (pt 400.0 -50.0) (pt 400.0 50.0)))
  (symbolDef "EARTH_1" (originalName "EARTH")
    (pin (pinNum 1) (pt 0.0 0.0) (rotation 90.0) (pinLength 100.0))
    (line (pt -50.0 0.0) (pt 50.0 0.0) (width 10.0)))
  (compDef "EARTH_1" (originalName "EARTH")
    (compHeader (numPins 1) (numParts 1) (compType Power) (refDesPrefix "GND"))
    (compPin "1" (pinName "GND") (partNum 1) (symPinNum 1) (pinType Power))
    (attachedSymbol (partNum 1) (altType Normal) (symbolName "EARTH")))
"#;

const LIST: &str = r#"
  (compInst "U1" (compRef "DUAL_1") (originalName "DUAL") (compValue "74X02") (patternName "DIP6"))
  (compInst "R1" (compRef "RES_1") (originalName "RES") (compValue "10k") (patternName "R1206"))
  (net "IN" (node "U1" "1") (node "R1" "B"))
  (net "NET00001" (node "U1" "2") (node "U1" "4"))
  (net "VCC" (node "U1" "6"))
"#;

fn board() -> String {
    format!(
        r#"{HEAD}(library "L" {STYLES} {PATTERNS} {PARTS})
(netlist "N" {LIST} (net "GND" (node "U1" "3") (node "R1" "A")))
(pcbDesign "D"
  (pcbDesignHeader (workspaceSize 5000.0 5000.0) (solderSwell 4.0) (pasteSwell 0.0))
  (layerDef "Top" (layerNum 1) (layerType Signal)) (layerDef "Bottom" (layerNum 2) (layerType Signal))
  (layerDef "Board" (layerNum 3) (layerType NonSignal)) (layerDef "Top Mask" (layerNum 4) (layerType NonSignal))
  (layerDef "Bot Mask" (layerNum 5) (layerType NonSignal)) (layerDef "Top Silk" (layerNum 6) (layerType NonSignal))
  (layerDef "Bot Silk" (layerNum 7) (layerType NonSignal))
  (multiLayer
    (pattern (patternRef "DIP6_1") (refDesRef "U1") (pt 1000.0 2000.0))
    (pattern (patternRef "R1206_1") (refDesRef "R1") (pt 2000.0 2000.0) (rotation 90.0) (isFlipped True))
    (via (viaStyleRef "Via") (pt 1500.0 2100.0) (netNameRef "IN")))
  (layerContents (layerNumRef 1)
    (line (pt 1000.0 2000.0) (pt 1500.0 2100.0) (width 10.0) (netNameRef "IN"))
    (arc (pt 1150.0 1700.0) (radius 50.0) (startAngle 0.0) (sweepAngle 90.0) (width 10.0)))
  (layerContents (layerNumRef 2)
    (line (pt 1500.0 2100.0) (pt 2000.0 1940.0) (width 10.0) (netNameRef "IN")))
  (layerContents (layerNumRef 3)
    (line (pt 500.0 1500.0) (pt 2500.0 1500.0) (width 5.0)) (line (pt 2500.0 1500.0) (pt 2500.0 2500.0) (width 5.0))
    (line (pt 2500.0 2500.0) (pt 500.0 2500.0) (width 5.0)) (line (pt 500.0 2500.0) (pt 500.0 1500.0) (width 5.0))))
"#
    )
}

fn schematic() -> String {
    format!(
        r#"{HEAD}(library "L" {STYLES} {PARTS} {SYMBOLS})
(netlist "N" {LIST} (compInst "GND1" (compRef "EARTH_1")) (net "GND" (node "U1" "3") (node "R1" "A") (node "GND1" "1")))
(schematicDesign "D"
  (schDesignHeader (workspaceSize 17000.0 11000.0)
    (designInfo (fieldSet "(Default)" (fieldDef "Title" "Two gates") (fieldDef "Revision" "B"))))
  (sheet "Gates" (sheetNum 1)
    (symbol (symbolRef "GATE_1") (refDesRef "U1") (partNum 1) (pt 2000.0 5000.0))
    (symbol (symbolRef "GATE_1") (refDesRef "U1") (partNum 2) (pt 4000.0 5000.0))
    (wire (line (pt 2600.0 5000.0) (pt 3800.0 5000.0) (width 10.0) (netNameRef "NET00001")))
    (wire (line (pt 1500.0 5000.0) (pt 1800.0 5000.0) (width 10.0) (netNameRef "IN")) (dispName True))
    (text (pt 1000.0 6000.0) "Upside down" (rotation 180.0) (textStyleRef "(Default)"))
    (field "Title" (pt 1000.0 1000.0) (textStyleRef "(Default)")))
  (sheet "Resistor" (sheetNum 2)
    (bus "ALL" (pt 1700.0 4000.0) (pt 1700.0 5000.0))
    (wire (line (pt 1800.0 4500.0) (pt 2000.0 4500.0) (endStyle LeftLead) (width 10.0) (netNameRef "IN")))
    (busEntry (busNameRef "ALL") (pt 1800.0 4500.0) (orient Left))
    (symbol (symbolRef "BOX_1") (refDesRef "R1") (partNum 1) (pt 2000.0 4000.0) (rotation 90.0) (isFlipped True))
    (wire (line (pt 2000.0 4000.0) (pt 2000.0 3500.0) (width 10.0) (netNameRef "GND")))
    (wire (line (pt 2500.0 3000.0) (pt 2000.0 3000.0) (width 10.0) (netNameRef "GND")))
    (port (pt 2500.0 3000.0) (portType RightAngle_Sgl_Horz) (netNameRef "GND"))
    (symbol (symbolRef "EARTH_1") (refDesRef "GND1") (partNum 1) (pt 2000.0 3400.0))
    (table (pt 0.0 0.0))))
"#
    )
}

fn said(i: &ecad_import::Import, level: Level, part: &str) -> bool {
    i.report.notes.iter().any(|n| n.level == level && (n.text.contains(part) || n.items.iter().any(|i| i.contains(part))))
}

#[test]
fn a_board() {
    let out = import("test", board().as_bytes()).unwrap();
    let b = out.board.as_ref().unwrap();
    let find = |r: &str| b.footprints.iter().find(|f| f.reference() == r).unwrap();
    let (u, r) = (find("U1"), find("R1"));
    assert_eq!((u.name.as_str(), u.pads.len(), u.fields[1].text.text.as_str()), ("DIP6", 6, "74X02"));
    assert_eq!(u.description, "Two gates");
    assert!(u.pads.iter().all(|p| p.kind == PadKind::ThroughHole && p.hole.is_some()));
    // Turned first and then mirrored from left to right, so pad 1 is below the middle.
    let pad = |n: &str| r.pads.iter().find(|p| p.number == n).unwrap();
    let on_board = |n: &str| r.global(pad(n).position) - r.position;
    let (a, b1) = (on_board("A"), on_board("B"));
    assert_eq!((a, b1), (pt(0, -1_524_000), pt(0, 1_524_000)));
    assert!(pad("A").layers.contains(Layer::B_CU) && !pad("A").layers.contains(Layer::F_CU));
    assert_eq!((b.nets[pad("A").net].as_str(), b.nets[pad("B").net].as_str()), ("GND", "IN"));
    assert_eq!((b.tracks.len(), b.vias.len()), (2, 1));
    // Copper without a net is a drawing.
    assert!(b.drawings.iter().any(|d| d.layers.contains(Layer::F_CU)));
    assert!(out.report.notes.iter().all(|n| n.level != Level::Lost), "{}", out.report);
}

#[test]
fn a_schematic() {
    let out = import("test", schematic().as_bytes()).unwrap();
    assert!(said(&out, Level::Info, "Checked: all 4 nets with their 7 pins"), "{}", out.report);
    assert!(said(&out, Level::Lost, "table (1)"), "{}", out.report);
    let s = out.schematic.as_ref().unwrap();
    let names: Vec<&str> = s.pages.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Gates", "Resistor"]);
    assert_eq!((s.pages[0].title.title.as_str(), s.pages[0].title.revision.as_str()), ("Two gates", "B"));
    assert_eq!(s.aliases, [("ALL".to_owned(), vec!["IN".to_owned()])]);

    let dual = s.symbols.iter().find(|s| s.name == "DUAL").unwrap();
    assert_eq!(dual.units, 3);
    let pins: Vec<_> = dual.items.iter().filter_map(|i| match &i.thing {
        SymbolThing::Pin(p) => Some((i.unit, p.number.as_str(), p.name.as_str(), p.kind, p.at, p.name_size > 0)),
        _ => None,
    }).collect();
    assert_eq!(pins[0], (1, "1", "~{A}", PinKind::Input, pt(-5_080_000, 0), true));
    // One that says no length is 300 mil long.
    assert_eq!(pins[1], (1, "2", "Y", PinKind::Output, pt(15_240_000, 0), false));
    assert_eq!(pins[4], (3, "3", "GND", PinKind::PowerIn, pt(0, 0), true));

    let [gates, resistor] = &s.pages[..] else { panic!() };
    let units: Vec<(&str, u32)> = gates.parts.iter().map(|p| (p.field("Reference"), p.unit)).collect();
    assert_eq!(units, [("U1", 1), ("U1", 2), ("U1", 3)]);
    assert!(gates.texts.iter().any(|t| t.text == "Two gates"));
    let earth = resistor.parts.iter().find(|p| s.symbols[p.symbol].power == Power::Global).unwrap();
    assert_eq!((earth.field("Reference"), earth.field("Value")), ("#PWR001", "GND"));
    let r = resistor.parts.iter().find(|p| p.field("Reference") == "R1").unwrap();
    assert_eq!((r.field("Value"), r.field("Footprint")), ("10k", "R1206"));
    assert_eq!(resistor.entries.len(), 1);
    let ground = resistor.labels.iter().find(|l| l.name == "GND").unwrap();
    assert_eq!(ground.kind, LabelKind::Global);
}

#[test]
fn both_together() {
    let (b, s) = (board(), schematic());
    let (own, other) = (names(b.as_bytes()).unwrap(), names(s.as_bytes()).unwrap());
    assert!(own.likeness(&other, false).is_some_and(|l| l > 1.9));
    for (one, two) in [(&b, &s), (&s, &b)] {
        let out = import_pair("test", one.as_bytes(), two.as_bytes()).unwrap();
        assert!(out.schematic.is_some() && out.board.is_some());
        assert!(!said(&out, Level::Changed, "differ"), "{}", out.report);
    }
    assert!(import_pair("test", b.as_bytes(), b.as_bytes()).is_none());
}

#[test]
fn a_library() {
    let text = format!(r#"{HEAD}(library "L" {STYLES} {PATTERNS} {PARTS} {SYMBOLS} (compAlias "TWIN" "DUAL_1"))"#);
    let out = import_library(text.as_bytes()).unwrap();
    let names: Vec<&str> = out.symbols.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["TWIN", "DUAL", "RES", "EARTH"]);
    let field = |s: usize, name: &str| out.symbols[s].fields.iter().find(|f| f.name == name).unwrap().value.clone();
    assert_eq!((field(1, "Footprint"), out.symbols[1].description.as_str()), ("DIP6".to_owned(), "Two gates"));
    let footprints: Vec<(&str, usize)> = out.board.footprints.iter().map(|f| (f.name.as_str(), f.pads.len())).collect();
    assert_eq!(footprints, [("R1206", 2), ("DIP6", 6)]);
    // Pads are called like the pins that the component gives them.
    assert_eq!(out.board.footprints[0].pads[0].number, "B");
    assert!(import("test", text.as_bytes()).is_none());
    assert!(trouble(text.as_bytes()).unwrap().contains("library"));
}

#[test]
fn damaged_files() {
    for text in [board(), schematic()] {
        let bytes = text.as_bytes();
        for cut in (HEAD.len()..bytes.len()).step_by(97) {
            assert!(import("test", &bytes[..cut]).is_none());
            assert!(trouble(&bytes[..cut]).is_some());
            // Without a few letters in the middle it says something else, but must not fail.
            let mut hole = bytes[..cut].to_vec();
            hole.extend(&bytes[(cut + 13).min(bytes.len())..]);
            drop(import("test", &hole));
        }
    }
    assert!(!is_one(b"(kicad_pcb (version 1))"));
    assert!(trouble(b"II\x02\x04 \xbc\x00\r\n\r\n;P-CAD 2006 Schematic").unwrap().contains("ASCII"));
    assert!(trouble(b"something else").is_none());
}
