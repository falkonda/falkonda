//! Files made here: a filter, a block with its own symbol, an amplifier with a gate.

use crate::{below, import, import_library, is_one, is_symbol};
use ecad_import::schematic::{LabelKind, Part, SymbolThing};
use ecad_import::{Import, Level};

const FILTER: &str = r"Version 4
SHEET 1 880 680
WIRE 208 96 128 96
WIRE 336 96 288 96
WIRE 416 96 336 96
WIRE 128 128 128 96
WIRE 336 128 336 96
WIRE 128 256 128 208
WIRE 336 256 336 192
WIRE 336 256 128 256
FLAG 128 256 0
FLAG 416 96 out
IOPIN 416 96 Out
SYMBOL voltage 128 112 R0
SYMATTR InstName V1
SYMATTR Value PULSE(0 5 0 1n 1n 1 2)
SYMATTR SpiceLine Rser=1m
SYMBOL res 304 80 R90
WINDOW 0 0 56 VBottom 2
WINDOW 3 32 56 VTop 2
SYMATTR InstName R1
SYMATTR Value {R}
SYMBOL cap 320 128 R0
SYMATTR InstName C1
SYMATTR Value 1µ
TEXT 96 320 Left 2 !.tran 5m startup\n.step param R 1k 2k 1k
TEXT 96 360 Left 2 ;.op is only said
RECTANGLE Normal 480 300 64 40 2
";

/// The symbol of a page: a divider by two.
const HALF: &str = r"Version 4
SymbolType BLOCK
RECTANGLE Normal 64 32 -64 -32
WINDOW 0 0 -40 Bottom 2
PIN -64 0 LEFT 8
PINATTR PinName IN
PINATTR SpiceOrder 1
PIN 64 0 RIGHT 8
PINATTR PinName OUT
PINATTR SpiceOrder 2
";

const HALF_PAGE: &str = r"Version 4
SHEET 1 880 680
WIRE 112 96 48 96
WIRE 256 96 192 96
WIRE 256 128 256 96
WIRE 320 96 256 96
FLAG 48 96 in
IOPIN 48 96 In
FLAG 320 96 out
IOPIN 320 96 Out
FLAG 256 208 0
SYMBOL res 208 80 R90
SYMATTR InstName R1
SYMATTR Value 1k
SYMBOL res 240 112 R0
SYMATTR InstName R2
SYMATTR Value 1k
";

const TOP: &str = r"Version 4
SHEET 1 880 680
WIRE 64 96 0 96
WIRE 256 96 192 96
WIRE 448 96 384 96
FLAG 0 176 0
FLAG 448 96 end
SYMBOL voltage 0 80 R0
SYMATTR InstName V1
SYMATTR Value 10
SYMBOL half 128 96 R0
SYMATTR InstName X1
SYMBOL half 320 96 R0
SYMATTR InstName X2
TEXT 0 300 Left 2 !.op
";

fn none(_: &str) -> Option<Vec<u8>> {
    None
}

fn part<'a>(design: &'a Import, name: &str) -> &'a Part {
    let mut parts = design.schematic.as_ref().unwrap().pages.iter().flat_map(|p| &p.parts);
    parts.find(|p| p.field("Reference") == name).unwrap_or_else(|| panic!("no {name}"))
}

fn is_checked(design: &Import) -> bool {
    design.report.notes.iter().any(|n| n.text.starts_with("Checked: all"))
}

fn has(design: &Import, level: Level, start: &str) -> bool {
    design.report.notes.iter().any(|n| n.level == level && n.text.starts_with(start))
}

#[test]
fn a_filter() {
    assert!(is_one(FILTER.as_bytes()) && !is_symbol(FILTER.as_bytes()) && !is_one(b"*PADS2000*"));
    assert!(import("pads", b"*PADS2000*", &none).is_none());
    let design = import("filter", FILTER.as_bytes(), &none).unwrap();
    assert!(is_checked(&design), "{}", design.report);
    let page = &design.schematic.as_ref().unwrap().pages[0];
    let texts: Vec<&str> = page.texts.iter().map(|t| t.text.as_str()).collect();
    assert!(texts.iter().any(|t| *t == ".tran 5u 5m\n* .step param R 1k 2k 1k\n.param R=1k"), "{texts:?}");
    assert!(texts.contains(&"; .op is only said"));
    assert!(page.labels.iter().any(|l| l.name == "out" && l.kind == LabelKind::Global));
    // Values without anything else are what they are, and sources are not for the board.
    assert_eq!(part(&design, "C1").field("Value"), "1u");
    assert!(part(&design, "V1").not_on_board && !part(&design, "R1").not_on_board);
    assert_eq!(part(&design, "V1").field("Sim.Params"), r#"type="V" model="PULSE(0 5 0 1n 1n 1 2) Rser=1m""#);
    assert!(has(&design, Level::Lost, "Ways of LTspice to begin"));
    assert!(has(&design, Level::Changed, "Values that change step by step"));
}

#[test]
fn pages_below() {
    let files = |name: &str| match name.to_lowercase().as_str() {
        "half.asy" => Some(HALF.into()),
        "half.asc" => Some(HALF_PAGE.into()),
        _ => None,
    };
    assert_eq!(below(TOP.as_bytes(), &files), ["half.asc"]);
    let design = import("top", TOP.as_bytes(), &files).unwrap();
    let schematic = design.schematic.as_ref().unwrap();
    assert_eq!((schematic.pages.len(), schematic.uses().len()), (2, 3));
    assert!(is_checked(&design), "{}", design.report);
    // Each use of the page has its own parts.
    let mut names: Vec<&str> = schematic.pages[1].parts.iter().flat_map(|p| p.references.iter().map(|r| r.1.as_str())).filter(|r| r.starts_with('R')).collect();
    names.sort_unstable();
    assert_eq!(names, ["R1", "R2", "R3", "R4"]);
    // The source, the two boxes and nothing else.
    let circuit = design.circuit().unwrap();
    let net = |part: &str, pin: &str| circuit.net_of(part, pin).unwrap().to_owned();
    assert_eq!(net("R1", "1"), net("R2", "1"));
    assert_ne!(net("R1", "2"), net("R3", "2"));
    assert_eq!(net("R4", "1"), "end");
}

#[test]
fn chips_and_gates() {
    let text = r"Version 4
SHEET 1 880 680
WIRE 96 96 0 96
WIRE 96 128 48 128
WIRE 208 112 160 112
WIRE 208 200 208 112
WIRE 48 200 208 200
WIRE 48 200 48 128
FLAG 128 80 +V
FLAG 128 144 -V
FLAG 0 96 in
SYMBOL opamps\\LT1001 128 48 R0
SYMATTR InstName U1
SYMBOL Digital\\inv 300 100 R0
SYMATTR InstName A1
SYMATTR Value2 Td=10n Vhigh=5
SYMBOL npn 500 100 R0
SYMATTR InstName Q1
SYMATTR Value 2N3904
SYMBOL own\\thing 700 100 R0
SYMATTR InstName U9
WIRE 300 164 208 112
FLAG 364 164 not
WIRE 660 100 600 100
FLAG 600 100 there
TEXT 0 300 Left 2 !.lib nowhere.lib
";
    let design = import("chips", text.as_bytes(), &none).unwrap();
    assert!(has(&design, Level::Changed, "Symbols that are neither beside the file"));
    assert!(has(&design, Level::Changed, "Files with models that are not beside"));
    assert!(has(&design, Level::Changed, "Parts whose model comes with LTspice"));
    assert!(has(&design, Level::Changed, "Logic of LTspice"), "{}", design.report);
    let [(name, models)] = &design.files[..] else { panic!("one file with models") };
    let models = String::from_utf8_lossy(models);
    assert_eq!(name, "chips-models.lib");
    assert!(models.contains(".subckt logic_inv"), "{models}");
    assert!(part(&design, "A1").field("Sim.Params").contains("chips-models.lib"));
    let texts = &design.schematic.as_ref().unwrap().pages[0].texts;
    assert!(texts.iter().any(|t| t.text == "* .lib nowhere.lib"));
}

#[test]
fn models_come_along() {
    let files = |name: &str| (name == "own.lib").then(|| b".model BIG NPN(Bf=300)\n".to_vec());
    let text = "Version 4\nSHEET 1 880 680\nSYMBOL npn 0 0 R0\nSYMATTR InstName Q1\nSYMATTR Value BIG\nTEXT 0 200 Left 2 !.lib own.lib\nTEXT 0 240 Left 2 !K1 L1 L2 L3 .9\n";
    let design = import("own", text.as_bytes(), &files).unwrap();
    assert_eq!(design.files.len(), 1);
    assert_eq!(part(&design, "Q1").field("Sim.Pins"), "1=1 2=2 3=3");
    assert!(!has(&design, Level::Changed, "Parts whose model comes with LTspice"));
    let texts = &design.schematic.as_ref().unwrap().pages[0].texts;
    assert!(texts.iter().any(|t| t.text == "K1 L1 L2 .9\nK1_2 L1 L3 .9\nK1_3 L2 L3 .9"));
}

#[test]
fn a_symbol_for_the_library() {
    let library = import_library("half.asy", HALF.as_bytes()).unwrap();
    let pins = library.symbols[0].items.iter().filter_map(|i| match &i.thing {
        SymbolThing::Pin(p) => Some((p.name.as_str(), p.number.as_str())),
        _ => None,
    });
    let pins: Vec<_> = pins.collect();
    assert_eq!((library.symbols[0].name.as_str(), pins), ("half", vec![("IN", "1"), ("OUT", "2")]));
    assert!(import_library("half.asc", TOP.as_bytes()).is_none());
}
