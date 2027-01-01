//! Files made here: two resistors and a gate, pages below, a board with all kinds of things.

use crate::{import, import_library, import_pair, is_one, is_part, names, trouble};
use ecad_geom::pt;
use ecad_import::board::{Board, PadKind, Stack};
use ecad_import::schematic::{Part, SymbolThing};
use ecad_import::{Import, Level};
use std::path::{Path, PathBuf};

/// Attributes of a part or a wire, none of them shown but the first.
fn said(all: &[&str]) -> String {
    let lines: String = all.iter().enumerate().map(|(i, a)| format!("T 0 0 5 10 {} 1 0 0 1\n{a}\n", u8::from(i == 0))).collect();
    format!("{{\n{lines}}}\n")
}

fn part(symbol: &str, at: (i32, i32), all: &[&str]) -> String {
    format!("C {} {} 1 0 0 {symbol}\n{}", at.0, at.1, if all.is_empty() { String::new() } else { said(all) })
}

fn wire(from: (i32, i32), to: (i32, i32), name: &str) -> String {
    let name = if name.is_empty() { String::new() } else { said(&[&format!("netname={name}")]) };
    format!("N {} {} {} {} 4\n{name}", from.0, from.1, to.0, to.1)
}

fn page(all: &[String]) -> String {
    format!("v 20130925 2\n{}", all.concat())
}

fn pin(from: (i32, i32), to: (i32, i32), number: u32, kind: &str) -> String {
    format!("P {} {} {} {} 1 0 0\n{}", from.0, from.1, to.0, to.1, said(&[&format!("pinnumber={number}"), &format!("pinseq={number}"), &format!("pinlabel=P{number}"), &format!("pintype={kind}")]))
}

/// Two gates in one package, with a supply that no drawing shows.
fn gates() -> String {
    let mut out = "v 20130925 2\nB 300 -100 700 600 3 0 0 0 -1 -1 0 -1 -1 -1 -1 -1\n".to_owned();
    out += &pin((0, 0), (300, 0), 1, "in");
    out += &pin((0, 400), (300, 400), 2, "in");
    out += &pin((1300, 200), (1000, 200), 3, "out");
    for a in ["refdes=U?", "device=GATES", "footprint=SO14", "slot=1", "numslots=2", "slotdef=1:1,2,3", "slotdef=2:4,5,6", "net=GND:7", "net=Vcc:14"] {
        out += &format!("T 300 600 8 10 0 0 0 0 1\n{a}\n");
    }
    out
}

/// R1 and R2 make half of it, and one gate after the other follows.
fn sheet() -> String {
    page(&[
        part("resistor-1.sym", (1000, 1000), &["refdes=R1", "value=1k", "footprint=0805"]),
        part("resistor-1.sym", (3000, 1000), &["refdes=R2", "value=2k", "footprint=0805"]),
        wire((1900, 1100), (3000, 1100), "mid"),
        wire((2500, 1100), (2500, 2000), ""),
        wire((2500, 2000), (5000, 2000), ""),
        part("own-gates.sym", (5000, 2000), &["refdes=U1", "slot=1"]),
        wire((6300, 2200), (7000, 2200), ""),
        part("own-gates.sym", (7000, 2200), &["refdes=U1", "slot=2"]),
        part("gnd-1.sym", (3800, 800), &[]),
        // Two that only cross are not joined.
        wire((2000, 1500), (2800, 1500), "other"),
    ])
}

/// A folder of its own for the files of one test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Folder {
        let f = std::env::temp_dir().join(format!("ecad-geda-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&f);
        std::fs::create_dir_all(&f).unwrap();
        files.iter().for_each(|(n, t)| std::fs::write(f.join(n), t).unwrap());
        Folder(f)
    }

    fn read(&self, name: &str) -> Import {
        let path = self.0.join(name);
        import(name, &std::fs::read(&path).unwrap(), Some(&path)).expect("a schematic")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn has(design: &Import, level: Level, start: &str) -> bool {
    design.report.notes.iter().any(|n| n.level == level && n.text.starts_with(start))
}

fn parts<'a>(design: &'a Import, name: &str) -> Vec<&'a Part> {
    design.schematic.iter().flat_map(|s| &s.pages).flat_map(|p| &p.parts).filter(|p| p.field("Reference") == name).collect()
}

fn net(design: &Import, part: &str, pin: &str) -> String {
    design.circuit().unwrap().net_of(part, pin).unwrap_or_else(|| panic!("no {part}.{pin}")).to_owned()
}

#[test]
fn units_and_hidden_supply() {
    let f = Folder::new("units", &[("amp.sch", &sheet()), ("own-gates.sym", &gates())]);
    let design = f.read("amp.sch");
    assert!(has(&design, Level::Info, "Checked: all"), "{}", design.report);
    assert!(!design.report.notes.iter().any(|n| n.level == Level::Lost), "{}", design.report);
    // Two gates and the supply that gEDA never draws.
    let mut units: Vec<u32> = parts(&design, "U1").iter().map(|p| p.unit).collect();
    units.sort_unstable();
    assert_eq!(units, [1, 2, 3]);
    assert_eq!((net(&design, "U1", "7"), net(&design, "U1", "14"), net(&design, "R2", "2")), ("GND".into(), "Vcc".into(), "GND".into()));
    assert!(net(&design, "R1", "2").ends_with("mid"));
    assert_eq!(net(&design, "R1", "2"), net(&design, "U1", "1"));
    assert_eq!(net(&design, "U1", "3"), net(&design, "U1", "4"));
    assert_eq!((parts(&design, "R1")[0].field("Value"), parts(&design, "R1")[0].field("Footprint").ends_with("0805")), ("1k", true));
}

#[test]
fn symbols_inside_the_page() {
    // Drawn where the part is, one grid step to the right.
    let inside = "C 5000 2000 1 0 0 EMBEDDEDtwo-pins.sym\n[\n".to_owned()
        + &pin((5000, 2000), (5300, 2000), 1, "pas")
        + &pin((6300, 2000), (6000, 2000), 2, "pas")
        + "]\n"
        + &said(&["refdes=X1"]);
    let text = page(&[inside, wire((6300, 2000), (7000, 2000), "out"), wire((4000, 2000), (5000, 2000), "in")]);
    let design = import("a.sch", text.as_bytes(), None).unwrap();
    assert!(net(&design, "X1", "1").ends_with("in") && net(&design, "X1", "2").ends_with("out"), "{}", design.report);
}

#[test]
fn a_symbol_that_nobody_has() {
    let text = page(&[
        part("nobody-has-this-7.sym", (5000, 2000), &["refdes=U7"]),
        part("resistor-1.sym", (3100, 2100), &["refdes=R1"]),
        part("resistor-1.sym", (3100, 2300), &["refdes=R2"]),
        part("resistor-1.sym", (7000, 2100), &["refdes=R3"]),
        wire((4000, 2200), (5000, 2200), ""),
        wire((4000, 2400), (5000, 2400), ""),
        wire((6500, 2200), (7000, 2200), ""),
    ]);
    let design = import("a.sch", text.as_bytes(), None).unwrap();
    let symbols = &design.schematic.as_ref().unwrap().symbols;
    let of = &symbols[parts(&design, "U7")[0].symbol];
    let pins = of.items.iter().filter(|i| matches!(i.thing, SymbolThing::Pin(_))).count();
    assert_eq!(pins, 3, "{}", design.report);
    assert!(design.report.notes.iter().any(|n| n.items.iter().any(|i| i.contains("nobody-has-this-7"))), "{}", design.report);
}

#[test]
fn pages_below() {
    let block = "v 20130925 2\nB 300 0 700 400 3 0 0 0 -1 -1 0 -1 -1 -1 -1 -1\n".to_owned()
        + &pin((0, 200), (300, 200), 1, "pas").replace("pinlabel=P1", "pinlabel=IN")
        + &pin((1300, 200), (1000, 200), 2, "pas").replace("pinlabel=P2", "pinlabel=OUT")
        + "T 300 500 8 10 0 0 0 0 1\nsource=half.sch\n";
    let port = "v 20130925 2\nL 0 100 200 100 3 0 0 0 -1 -1\n".to_owned() + &pin((400, 100), (200, 100), 1, "pas") + "T 0 200 8 10 0 0 0 0 1\ngraphical=0\nT 0 300 8 10 0 0 0 0 1\ndevice=IO\n";
    let half = page(&[
        part("own-port.sym", (0, 1000), &["refdes=IN"]),
        wire((400, 1100), (1000, 1100), ""),
        part("resistor-1.sym", (1000, 1000), &["refdes=R1", "value=1k"]),
        wire((1900, 1100), (2500, 1100), ""),
        "C 2900 1000 1 0 1 own-port.sym\n".to_owned() + &said(&["refdes=OUT"]),
    ]);
    let top = page(&[
        part("half.sym", (1000, 1000), &["refdes=S1"]),
        part("half.sym", (4000, 1000), &["refdes=S2"]),
        wire((2300, 1200), (4000, 1200), "mid"),
        wire((0, 1200), (1000, 1200), "first"),
        wire((5300, 1200), (6000, 1200), "last"),
    ]);
    let f = Folder::new("below", &[("top.sch", &top), ("half.sch", &half), ("half.sym", &block), ("own-port.sym", &port)]);
    let design = f.read("top.sch");
    let schematic = design.schematic.as_ref().unwrap();
    assert_eq!((schematic.pages.len(), schematic.uses().len()), (2, 3), "{}", design.report);
    // One resistor on each use of the page, one behind the other.
    let circuit = design.circuit().unwrap();
    let mut all: Vec<Vec<String>> = ["R1", "R2"].iter().map(|r| ["1", "2"].iter().map(|p| circuit.net_of(r, p).unwrap().trim_start_matches('/').to_owned()).collect()).collect();
    all.sort();
    assert_eq!(all, [["first", "mid"], ["mid", "last"]], "{}", design.report);
}

#[test]
fn buses_connect_nothing() {
    let text = page(&[
        part("resistor-1.sym", (1000, 1000), &["refdes=R1"]),
        part("resistor-1.sym", (1000, 2000), &["refdes=R2"]),
        wire((1900, 1100), (3000, 1100), ""),
        wire((1900, 2100), (3000, 2100), ""),
        "U 3000 500 3000 3000 10 0\n".to_owned(),
    ]);
    let design = import("a.sch", text.as_bytes(), None).unwrap();
    assert_ne!(net(&design, "R1", "2"), net(&design, "R2", "2"));
}

const BOARD: &str = r##"# made by hand
FileVersion[20091103]
PCB["Lamp" 200.00mil 10mm]
Grid[1000.0 0 0 0]
Thermal[0.5]
DRC[10.00mil 10.00mil 10.00mil 10.00mil 15.00mil 10.00mil]
Flags("nameonpcb")
Groups("1,c:2,s:3")
Styles["Signal,10.00mil,36.00mil,20.00mil,10.00mil"]
Element["" "0805" "R1" "1k" 5000 5000 -2000 -3000 0 100 ""]
(
	Pad[-393 -2755 393 -2755 2952 2000 3552 "1" "1" "square"]
	Pad[-393 2755 393 2755 2952 2000 3552 "2" "2" "square"]
	ElementLine [-1969 -3937 -1969 3937 800]
)
Element["" "0805" "R2" "2k" 15000 5000 -2000 -3000 0 100 ""]
(
	Pad[-393 -2755 393 -2755 2952 2000 3552 "1" "1" "square"]
	Pad[-393 2755 393 2755 2952 2000 3552 "2" "2" "square"]
)
Element["" "PLUG" "J1" "" 10000 25000 0 0 0 100 ""]
(
	Pin[0 0 6000 3000 6600 3000 "" "1" "square,thermal(1S)"]
	Pin[0 8000 12500 3000 13000 12500 "" "" "hole"]
)
Via[10000 5000 3600 2000 0 2000 "" ""]
Layer(1 "component")
(
	Line[5000 7755 10000 7755 1000 2000 "clearline"]
	Line[10000 7755 10000 5000 1000 2000 "clearline"]
)
Layer(2 "solder")
(
	Line[10000 5000 15000 5000 1000 2000 "clearline"]
	Line[15000 5000 15000 2245 1000 2000 "clearline"]
	Polygon("clearpoly")
	(
		[1000 15000] [19000 15000] [19000 38000] [1000 38000]
	)
)
Layer(3 "outline")
(
	Line[0 0 20000 0 1000 2000 ""]
	Line[20000 0 20000 39370 1000 2000 ""]
	Line[20000 39370 0 39370 1000 2000 ""]
	Line[0 39370 0 0 1000 2000 ""]
)
Layer(4 "silk")
(
)
Layer(5 "silk")
(
)
NetList()
(
	Net("mid" "Signal")
	(
		Connect("R1-2")
		Connect("R2-1")
	)
	Net("GND" "Signal")
	(
		Connect("R2-2")
		Connect("J1-1")
	)
)
"##;

fn pad_net(b: &Board, part: &str, number: &str) -> String {
    let p = b.footprints.iter().find(|f| f.reference() == part).unwrap().pads.iter().find(|p| p.number == number).unwrap();
    b.nets[p.net].clone()
}

#[test]
fn a_board() {
    let design = import("lamp.pcb", BOARD.as_bytes(), None).unwrap();
    let b = design.board.as_ref().unwrap();
    assert_eq!((b.footprints.len(), b.tracks.len(), b.vias.len(), b.zones.len()), (3, 4, 1, 1), "{}", design.report);
    // 1/100 mil here, mil there.
    let r = b.footprints.iter().find(|f| f.reference() == "R1").unwrap();
    let Stack::Same(copper) = &r.pads[0].copper else { panic!("different on each layer") };
    assert_eq!(copper.size, pt(949_452, 749_808));
    assert_eq!((pad_net(b, "R1", "2"), pad_net(b, "R2", "1"), pad_net(b, "J1", "1")), ("mid".into(), "mid".into(), "GND".into()));
    assert_eq!(b.nets[b.vias[0].net], "mid");
    assert_eq!(b.nets[b.zones[0].net], "GND");
    let plug = b.footprints.iter().find(|f| f.reference() == "J1").unwrap();
    assert!(plug.pads.iter().any(|p| p.kind == PadKind::Mechanical));
    let (x, y): (Vec<i32>, Vec<i32>) = b.edge().iter().flat_map(|s| [(s.a.x, s.a.y), (s.b.x, s.b.y)]).unzip();
    assert_eq!((x.iter().max().unwrap() - x.iter().min().unwrap(), y.iter().max().unwrap() - y.iter().min().unwrap()), (5_080_000, 9_999_980));
}

#[test]
fn both_halves() {
    let sheet = page(&[
        part("resistor-1.sym", (1000, 1000), &["refdes=R1", "value=1k", "footprint=0805"]),
        part("resistor-1.sym", (3000, 1000), &["refdes=R2", "value=2k", "footprint=0805"]),
        wire((1900, 1100), (3000, 1100), "mid"),
        part("gnd-1.sym", (3800, 800), &[]),
    ]);
    let (s, b) = (Path::new("lamp.sch"), Path::new("lamp.pcb"));
    assert!(names(sheet.as_bytes()).is_some() && names(BOARD.as_bytes()).is_some());
    for design in [import_pair("lamp", (sheet.as_bytes(), s), (BOARD.as_bytes(), b)), import_pair("lamp", (BOARD.as_bytes(), b), (sheet.as_bytes(), s))] {
        let design = design.unwrap();
        assert!(design.schematic.is_some() && design.board.is_some());
        // The plug is on the board only, which it says.
        assert!(design.report.notes.iter().any(|n| n.items.iter().any(|i| i.contains("J1"))), "{}", design.report);
    }
}

#[test]
fn libraries() {
    let start = BOARD.find("Element[").unwrap();
    let end = BOARD.find("Element[\"\" \"0805\" \"R2\"").unwrap();
    let footprint = &BOARD[start..end];
    assert!(is_part(footprint.as_bytes()) && !is_one(footprint.as_bytes()));
    let lib = import_library("own/0805.fp", footprint.as_bytes()).unwrap();
    assert_eq!((lib.board.footprints[0].name.as_str(), lib.board.footprints[0].pads.len()), ("0805", 2));
    let lib = import_library("own-gates.sym", gates().as_bytes()).unwrap();
    let pins = lib.symbols[0].items.iter().filter(|i| matches!(i.thing, SymbolThing::Pin(_))).count();
    assert_eq!((lib.symbols[0].units, pins), (3, 8));
    // A page is no symbol.
    assert!(import_library("a.sch", gates().as_bytes()).is_none());
}

#[test]
fn what_cannot_be_read() {
    assert!(!is_one(b"*PADS2000*") && !is_one(b"EESchema Schematic File Version 4") && import("a", b"v for victory", None).is_none());
    assert!(trouble(b"ha:pcb-rnd-board-v6 {").unwrap().contains("pcb-rnd"));
    assert!(trouble(BOARD.as_bytes()).is_none());
    assert!(trouble(&BOARD.as_bytes()[..BOARD.len() / 2]).unwrap().contains("damaged"));
    // A schematic that ends too early says so.
    let text = sheet();
    let short = import("a.sch", &text.as_bytes()[..text.len() * 2 / 3], None).unwrap();
    assert!(short.report.notes.iter().any(|n| n.level == Level::Lost && n.text.contains("damaged")), "{}", short.report);
    // Shortened anywhere or with any wrong byte: no panic.
    for good in [BOARD, &text] {
        for i in (0..good.len()).step_by(11) {
            let _ = import("a", &good.as_bytes()[..i], None);
            let mut wrong = good.as_bytes().to_vec();
            wrong[i] ^= 0x15;
            let _ = import("a", &wrong, None);
        }
    }
}
