//! Small files of our own: a connector J1 of two symbols, whose pins are swapped on the board, and
//! a resistor R1. The net SIG goes from pin 1 of J1 to the first pin of R1.

use crate::{FileKind, import, import_pair, kind, library, names, trouble};
use ecad_geom::pt;
use ecad_import::board::Layer;
use ecad_import::schematic::{Symbol, SymbolThing};
use ecad_import::{Import, Level, Library};

const PARTS: &str = r#"
 (PARTS
  (PART PAR0 "PLUG" (PARTDEFINITION "PLUG"
    (GATEDEFINITION "A" "TWO" "" 2)
    (GATEDEFINITION "B" "ONE" "small" 1)
    (PARTDEFINITIONPIN 1 (PINNAME "L") (PINTERM "A" 1) (PINIDENTIFIER "2"))
    (PARTDEFINITIONPIN 2 (PINNAME "N") (PINTERM "A" 2) (PINIDENTIFIER "1"))
    (PARTDEFINITIONPIN 3 (PINNAME "PE") (PINTERM "B" 1) (PINIDENTIFIER "3"))
    (ATTR AT0 "PLUG3")))
  (PART PAR1 "R 1k" (PARTDEFINITION "R 1k"
    (GATEDEFINITION "A" "TWO" "" 2)
    (PARTDEFINITIONPIN 1 (PINTERM "A" 1) (PINIDENTIFIER "1"))
    (PARTDEFINITIONPIN 2 (PINTERM "A" 2) (PINIDENTIFIER "2"))
    (ATTR AT0 "R0603"))))"#;

const DRAWINGS: &str = r#"
 (LIBRARY
  (SYMDEF L0 "TWO" "" (PT 1000 2000)
   (FIGURE FIG0 LC0 NO_SHEET (OUTLINE (PT 128000 64500) (PT 382000 64500) (PT 382000 -60500) (PT 128000 -60500) (PT 128000 64500)))
   (FIGURE FIG1 LC0 NO_SHEET (OPENSHAPE (PT 1000 2000) (PT 128000 2000)))
   (FIGURE FIG2 LC0 NO_SHEET (OPENSHAPE (PT 509000 2000) (PT 382000 2000)))
   (TERMINAL 1 TC0 (PT 1000 2000))
   (TERMINAL 2 TC0 (PT 509000 2000)))
  (SYMDEF L1 "ONE" "small" (PT 0 0)
   (FIGURE FIG0 LC0 NO_SHEET (OPENSHAPE (PT 0 0) (PT 254000 0)))
   (TERMINAL 1 TC0 (PT 0 0))))"#;

const SCM_CODES: &str = r#"
 (ASSIGNMENTS (CODEDEFS
   (LINECODE LC0 "Line" 20000 (STYLE SOLID))
   (TEXTCODE TC1 "Text" 12700 144780 144780)
   (ROUTECODE W0 "Default" (SROUTEWIDTH 30000))
   (TERMINALCODE TC0 "Terminal" (CROSS 127000 0))
   (ATTRNAME AT0 "(PartDefinitionReferenceName)" (ATTROWNER PART_DEFINITION))))"#;

fn schematic() -> Vec<u8> {
    let nets = r#"
 (SCHEMATIC
  (SYMBOL SYM0 L0 SH0 (PT 2540000 5080000) (COMP "J1") (GATE "A") (PARTREF PAR0) (SYMPINNAME 1 "L") (SYMPINNAME 2 "N"))
  (SYMBOL SYM1 L1 SH0 (PT 2540000 3810000) (COMP "J1") (GATE "B") (PARTREF PAR0) (SYMPINNAME 1 "PE"))
  (SYMBOL SYM2 L0 SH0 (PT 5080000 5080000) (COMP "R1") (PARTREF PAR1))
  (NET N0 (NETCODE W0) (SIGNAME "SIG") (TERM P0 SYM0 2) (TERM P1 SYM2 1)
   (CONN P0 P1 W0 SH0 (PATH (PT 3048000 5080000) (PT 5080000 5080000))))
  (NET N1 (NETCODE W0) (SIGNUM 7) (TERM P0 SYM1 1) (TERM P1 SYM2 2)
   (CONN P0 P1 W0 SH0 (PATH (PT 2540000 3810000) (PT 5588000 3810000) (PT 5588000 5080000)))))"#;
    let head = "(CADSTARSCM (HEADER (FORMAT DESIGN 2 19))";
    let sheets = "(SHEETS (SHEET SH0 \"Main\"))";
    format!("{head}{SCM_CODES}{DRAWINGS}{PARTS}{sheets}{nets})").into_bytes()
}

const PCB_CODES: &str = r#"
 (ASSIGNMENTS
  (LAYERDEFS
   (LAYERSTACK LAY6 LAY7 LAY10)
   (LAYER LAY6 "Top Elec" (ELEC 1 (BIAS UNBIASED)))
   (LAYER LAY7 "Bottom Elec" (ELEC 2 (BIAS UNBIASED)))
   (LAYER LAY10 "Top silk" (NONELEC 1) (LASUBTYP LAYERSUBTYPE_SILKSCREEN)))
  (CODEDEFS
   (LINECODE LC0 "Line" 20000 (STYLE SOLID))
   (TEXTCODE TC1 "Text" 12700 144780 144780)
   (ROUTECODE W0 "Default" (ROUTEWIDTH 20000))
   (PADCODE PC0 "Round" (ROUND 160000) (DRILL 80000))
   (PADCODE PC1 "Flat" (RECTANGLE 100000 40000))
   (LAYERPAIR LP0 "All" 1 2)
   (VIACODE VC0 "Via" (ROUND 60000) (DRILL 30000))))"#;

const FOOTPRINTS: &str = r#"
 (LIBRARY
  (SYMDEF L0 "PLUG3" "" (PT 0 0)
   (FIGURE FIG0 LC0 LAY10 (OPENSHAPE (PT -200000 200000) (PT 800000 200000)))
   (PAD 1 (PT 0 0) PC0 THRU (PADIDENTIFIER "1"))
   (PAD 2 (PT 300000 0) PC0 THRU (PADIDENTIFIER "2"))
   (PAD 3 (PT 600000 0) PC0 THRU (PADIDENTIFIER "3")))
  (SYMDEF L1 "R0603" "" (PT 0 0)
   (PAD 1 (PT 0 0) PC1 TOP (PADIDENTIFIER "1"))
   (PAD 2 (PT 200000 0) PC1 TOP (PADIDENTIFIER "2"))))"#;

fn board() -> Vec<u8> {
    let layout = r#"
 (LAYOUT
  (BOARD BD0 LC0 (OUTLINE (PT 0 0) (PT 4000000 0) (PT 4000000 2000000) (PT 0 2000000) (PT 0 0)))
  (COMP COMP1 "J1" PAR0 L0 (PT 1000000 1000000))
  (COMP COMP2 "R1" PAR1 L1 (PT 3000000 1000000))
  (NET N0 (NETCODE W0) (SIGNAME "SIG") (PIN P0 COMP1 1) (PIN P1 COMP2 1)
   (CONN P0 P1 W0 (ROUTE LAY6 (PT 1000000 1000000) (ROUTEWIDTH 25000) (PT 3000000 1000000))))
  (NET N1 (NETCODE W0) (SIGNUM 7) (PIN P0 COMP1 3) (PIN P1 COMP2 2)))"#;
    let head = "(CADSTARPCB (HEADER (FORMAT LAYOUT 2 21))";
    format!("{head}{PCB_CODES}{FOOTPRINTS}{PARTS}{layout})").into_bytes()
}

fn symbols() -> Vec<u8> {
    format!("(CADSTARSCM (HEADER (FORMAT SYMBOL 2 14)){SCM_CODES}{DRAWINGS})").into_bytes()
}

fn footprints() -> Vec<u8> {
    format!("(CADSTARPCB (HEADER (FORMAT LIBRARY 2 21)){PCB_CODES}{FOOTPRINTS})").into_bytes()
}

const LIST: &str = "# FORMAT 32\r
+N0 'root' &\r
\r
.PLUG (4711) :2 ;A plug for the wall\r
PLUG3\r
*VALUE 10 A\r
*STM J\r
*PNM 1=\"A1\" 3=\"A3\"\r
*PLB 1=\"'RESET'\" 2=\"N\" &\r
3=\"PE\"\r
$!Maker (Example)\r
~\"Order number\" (X-1)\r
@Empty (-)\r
TWO\r
1.1!I 2.2!U\r
ONE (small)\r
3.1!P\r
/GND 4.0\r
\r
.\"NO DRAWING\" :1 ;\r
SOMETHING (else)\r
*STM U\r
*MXP 3\r
UNKNOWN\r
1.0 2.0 3.0\r
.END\r
";

/// Each net with its pins, as KiCad sees the schematic.
fn nets(design: &Import) -> Vec<String> {
    let mut all: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for c in design.circuit().unwrap().components {
        for t in c.terminals.iter().filter(|t| !t.net.starts_with("unconnected")) {
            all.entry(t.net.trim_start_matches('/').to_owned()).or_default().push(format!("{}.{}", c.reference, t.number));
        }
    }
    all.into_iter().map(|(net, pins)| format!("{net}: {}", pins.join(" "))).collect()
}

fn check(design: &Import) {
    let lost: Vec<_> = design.report.notes.iter().filter(|n| n.level == Level::Lost).collect();
    assert!(lost.is_empty(), "{lost:?}");
}

#[test]
fn a_board_comes_in() {
    let data = board();
    assert_eq!(kind(&data), Some(FileKind::Board));
    let design = import("Test", &data).unwrap();
    check(&design);
    let board = design.board.unwrap();
    let names: Vec<&str> = board.footprints.iter().map(|f| f.reference()).collect();
    assert_eq!(names, ["J1", "R1"]);
    let [j, r] = &board.footprints[..] else { panic!() };
    assert_eq!(r.position - j.position, pt(20_000_000, 0));
    // Pads have the names of the pins that they are: the first pad is that of N.
    let pads: Vec<_> = j.pads.iter().map(|p| (p.number.as_str(), p.position.x, board.nets[p.net as usize].as_str())).collect();
    assert_eq!(pads, [("N", 0, "SIG"), ("L", 3_000_000, ""), ("PE", 6_000_000, "$7")]);
    let [t] = &board.tracks[..] else { panic!() };
    assert_eq!((t.width, t.end - t.start), (250_000, pt(20_000_000, 0)));
    assert!(j.drawings.iter().any(|d| d.layers.contains(Layer::F_SILK) && d.width == 200_000));
}

#[test]
fn a_schematic_comes_in() {
    let design = import("Test", &schematic()).unwrap();
    check(&design);
    assert_eq!(nets(&design), ["Net-(J1-PadPE): J1.PE R1.2", "SIG: J1.N R1.1"]);
    let schematic = design.schematic.unwrap();
    assert_eq!(schematic.pages[0].parts.len(), 3);
    let plug = schematic.symbols.iter().find(|s| s.name == "PLUG").unwrap();
    assert_eq!(plug.units, 2);
}

#[test]
fn a_board_finds_its_schematic() {
    let (one, other) = (schematic(), board());
    assert!(names(&one).unwrap().likeness(&names(&other).unwrap(), false).is_some());
    let design = import_pair("Test", &other, &one).unwrap();
    check(&design);
    let same = "Checked: the schematic and the board agree on all";
    assert!(design.report.notes.iter().any(|n| n.text.starts_with(same)), "{:?}", design.report);
    assert!(import_pair("Test", &one, &one).is_none());
}

/// Pins as `unit number name`, and what else tells symbols apart.
fn pins(s: &Symbol) -> Vec<String> {
    let of = |i: &ecad_import::schematic::SymbolItem| match &i.thing {
        SymbolThing::Pin(p) => Some(format!("{} {} {}{}", i.unit, p.number, p.name, if p.hidden { " hidden" } else { "" })),
        _ => None,
    };
    s.items.iter().filter_map(of).collect()
}

fn check_library(library: &Library) {
    let find = |name: &str| library.symbols.iter().find(|s| s.name == name).unwrap();
    let plug = find("PLUG");
    assert_eq!(pins(plug), ["1 A1 ~{RESET}", "1 2 N", "2 A3 PE", "1 4 GND hidden"]);
    assert_eq!(plug.description, "A plug for the wall");
    let field = |name: &str| plug.fields.iter().find(|f| f.name == name).map(|f| f.value.as_str());
    let all = ["Reference", "Value", "Footprint", "Part Number", "Maker", "Order number", "Empty"].map(field);
    assert_eq!(all, [Some("J"), Some("10 A"), Some("PLUG3"), Some("4711"), Some("Example"), Some("X-1"), None]);
    // Its symbol is nowhere, so it gets a box.
    assert_eq!(pins(find("NO DRAWING")).len(), 3);
    let changed: Vec<_> = library.report.notes.iter().filter(|n| n.level == Level::Changed).map(|n| n.items.join(" ")).collect();
    assert_eq!(changed, ["NO DRAWING"]);
    let footprint = library.board.footprints.iter().find(|f| f.name == "PLUG3").unwrap();
    let pads: Vec<&str> = footprint.pads.iter().map(|p| p.number.as_str()).collect();
    assert_eq!(pads, ["A1", "2", "A3"]);
}

#[test]
fn three_files_make_one_library() {
    let (symbols, footprints) = (symbols(), footprints());
    let files = [("a/Shelf.lib", LIST.as_bytes()), ("a/scm.csa", &symbols), ("a/pcb.cpa", &footprints)];
    assert!(files.iter().all(|(name, data)| library::is_one(name, data)));
    let all = library::import(&files, None);
    // What no part of the list has stays in a library of its own file.
    let found: Vec<_> = all.iter().map(|(path, l)| (path.as_str(), l.symbols.len(), l.board.footprints.len())).collect();
    assert_eq!(found, [("a/Shelf.lib", 2, 1), ("a/pcb.cpa", 0, 1)]);
    check_library(&all[0].1);
    assert!(!library::is_whole(&files[..1], "a/Shelf.lib"));
    check_library(&library::import(&files, Some("a/Shelf.lib"))[0].1);
    check_library(&library::import_as_one(&files).unwrap());
}

#[test]
fn drawings_alone_are_a_library_too() {
    let symbols = symbols();
    let all = library::import(&[("scm.csa", &symbols)], None);
    let names: Vec<&str> = all[0].1.symbols.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["ONE (small)", "TWO"]);
}

#[test]
fn libraries_of_others_are_left_alone() {
    let others: [&[u8]; 4] = [
        b"EESchema-LIBRARY Version 2.4\n#encoding utf-8\n",
        b"* A model\n.SUBCKT OPA 1 2 3\nR1 1 2 1k\n.ENDS\n",
        b".model D1N4148 D(Is=2.5n)\n* more : 3\n",
        b"DTCLIB",
    ];
    assert!(others.iter().all(|o| !library::is_one("some.lib", o)));
}

#[test]
fn damaged_files_say_so() {
    for data in [board(), schematic(), symbols(), footprints(), LIST.as_bytes().to_vec()] {
        assert_eq!(trouble(&data), None);
        let read = |data: &[u8]| {
            let _ = (import("Test", data), names(data), trouble(data));
            let _ = library::import_as_one(&[("a.lib", data)]);
        };
        (0..data.len()).step_by(7).for_each(|cut| read(&data[..cut]));
        if kind(&data).is_some() {
            assert!(trouble(&data[..data.len() / 2]).is_some_and(|t| t.contains("damaged")));
        }
        for at in (10..data.len()).step_by(5) {
            let mut data = data.clone();
            data[at] ^= 0x11;
            read(&data);
        }
    }
}
