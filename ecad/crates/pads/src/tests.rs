//! Small designs and libraries in every way that PADS saves them. All of them say the same: two
//! resistors, whose net SIG goes from the second pin of the first to the first pin of the other.

use crate::library;
use ecad_import::{Import, Level};
use std::fmt::Write;

const SCHEMATIC: &str = r#"*PADS-LOGIC-V9.0* DESIGN EXPORT FILE FROM PADS LOGIC

*SCH*        GENERAL PARAMETERS OF THE SCHEMATIC DESIGN

UNITS        0
SHEET SIZE   A

*SHT*   1 Main -1 $$$NONE

*CAEDECAL*   ITEMS

RES 0 0 100 10 100 10 2 1 0 2 0
TIMESTAMP 2026.01.01.00.00.00
"Regular Arial"
"Regular Arial"
0 100 0 0 100 10 "Regular Arial"
REF-DES
0 -200 0 0 100 10 "Regular Arial"
PART-TYPE
CLOSED 5 10 0 -1
-100 -50
100 -50
100 50
-100 50
-100 -50
T-300 0 0 0 0 0 0 0 0 0 0 0 PIN
P-520 0 0 2 -80 0 0 2 0
T300 0 0 2 0 0 0 0 0 0 0 0 PIN
P-520 0 0 2 -80 0 0 2 0

*PARTTYPE*   ITEMS

RES1K RES 1 0 0 0
TIMESTAMP 2026.01.01.00.00.00
GATE 1 2 0
RES
1 1 L 
2 1 L 

*PART*       ITEMS

R1 RES1K 2000 5000 0 0 100 10 100 10 2 0 0 0 0 0
"Regular Arial"
"Regular Arial"
0 100 0 0 100 10 0 "Regular Arial"
Ref.Des.
0 -200 0 0 100 10 0 "Regular Arial"
Part Type
R2 RES1K 4000 5000 0 0 100 10 100 10 2 0 0 0 0 0
"Regular Arial"
"Regular Arial"
0 100 0 0 100 10 0 "Regular Arial"
Ref.Des.
0 -200 0 0 100 10 0 "Regular Arial"
Part Type

*CONNECTION*

*SIGNAL* SIG 0 0
R1.2 R2.1 2 0
2300 5000
3700 5000

*END*
"#;

const BOARD: &str = "\
!PADS-POWERPCB-V9.5-METRIC! DESIGN DATABASE ASCII FILE 1.0

*PCB*        GENERAL PARAMETERS OF THE PCB DESIGN

UNITS        1
MAXIMUMLAYER 2

*PARTDECAL*  ITEMS

R0603            M 0 0  0 2 1 0 0
T-0.8 0 -0.8 0 1
T0.8 0 0.8 0 2
PAD 0 3
-2 0.9 S 0
-1 0 R
0 0 R

*PARTTYPE*   ITEMS

RES1K R0603 RES  1   0   0     0 Y
G 0 2
1.0.U. 2.0.U.

*PART*       ITEMS

R1 RES1K 10 10 0 U N 0 -1 0 -1 0
R2 RES1K 20 10 0 U N 0 -1 0 -1 0

*ROUTE*      ITEMS

*SIGNAL* SIG 0 0
R1.2 R2.1
10.8 10 1 0.2 1280
19.2 10 65 0.2 768

*END*
";

const KINDS: &str = "\
*PADS-LIBRARY-PART-TYPES-V9*

RES1K R0603 I RES 2 1 0 0 0
TIMESTAMP 2026.01.01.00.00.00
\"Description\" A resistor
\"Geometry.Height\" 0.5mm
GATE 1 2 0
RES
1 1 L 
2 1 L 

*END*
";

const FOOTPRINTS: &str = "\
*PADS-LIBRARY-PCB-DECALS-V9*

R0603 M 0 0 0 2 1 0 2 1 0
TIMESTAMP 2026.01.01.00.00.00
0 1.2 0 0 1 0.15 1 1 34 \"Regular \"
REF-DES
0 -1.2 0 0 1 0.15 1 1 34 \"Regular \"
PART-TYPE
CLOSED 5 0.05 20 -1
-1.5 -0.8
1.5 -0.8
1.5 0.8
-1.5 0.8
-1.5 -0.8
T-0.8 0 -0.8 0 1
T0.8 0 0.8 0 2
PAD 0 3 P 0
-2 0.9 RF 0.1 90 1 0
-1 0 R
0 0 R

*END*
";

const DRAWINGS: &str = "\
*PADS-LIBRARY-SCH-DECALS-V9*

RES 0 0 100 10 100 10 2 1 0 2 0
TIMESTAMP 2026.01.01.00.00.00
\"Default Font\"
\"Default Font\"
0 100 0 0 100 10
REF-DES
0 -200 0 0 100 10
PART-TYPE
CLOSED 5 10 0 -1
-100 -50
100 -50
100 50
-100 50
-100 -50
T-300 0 0 0 0 0 0 0 0 0 0 0 PIN
P-520 0 0 2 -80 0 0 2 0
T300 0 0 2 0 0 0 0 0 0 0 0 PIN
P-520 0 0 2 -80 0 0 2 0

*END*
";

/// A record, filled in by the places of its bytes.
struct Row(Vec<u8>);

impl Row {
    fn new(size: usize) -> Row {
        Row(vec![0; size])
    }

    fn put(mut self, at: usize, bytes: &[u8]) -> Row {
        self.0[at..at + bytes.len()].copy_from_slice(bytes);
        self
    }

    fn text(self, at: usize, text: &str) -> Row {
        self.put(at, text.as_bytes())
    }

    /// Numbers of four bytes from this one on.
    fn ints(self, i: usize, all: &[i32]) -> Row {
        self.put(4 * i, &all.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>())
    }

    /// Numbers of two bytes.
    fn shorts(self, i: usize, all: &[i16]) -> Row {
        self.put(2 * i, &all.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>())
    }
}

type List = (Vec<u8>, usize);

fn list(rows: Vec<Row>) -> List {
    let size = rows.first().map_or(1, |r| r.0.len());
    (rows.into_iter().flat_map(|r| r.0).collect(), size)
}

/// Lengths of a board file for hundredths of a millimetre.
fn units(hundredths: i32) -> i32 {
    hundredths * 15_000
}

/// The board as PADS Layout saves it.
fn board_file() -> Vec<u8> {
    const COUNT: usize = 70;
    let at = |x: i32, y: i32| [units(x), units(y)];
    let none = [-1; 31];
    let mut lists: Vec<List> = vec![(Vec::new(), 1); COUNT];
    let layer = |name: &str, kind: i32| Row::new(140).ints(0, &[0x40, 0, kind]).text(12, name);
    let part = |name: &str, x: i32| {
        let r = Row::new(88).text(0, name).ints(4, &at(x, 1000)).ints(13, &[-1]);
        r.ints(18, &[0, 0])
    };
    lists[3] = list(vec![Row::new(2_500).ints(1, &[2])]);
    // Round and through all layers, 0.9 mm wide with a hole of 0.4 mm.
    lists[4] = list(vec![Row::new(60).ints(0, &[units(90), units(40)]).put(28, &[0xfe, 2, 0, 0])]);
    // A text on its own, and copper that has its net where others have their first text.
    let text = Row::new(72).ints(0, &[units(100), units(10)]).ints(2, &at(500, 600)).put(58, &[2, 0, 1]);
    lists[8] = list(vec![text]);
    lists[9] = (b"Hi\0".to_vec(), 1);
    lists[10] = list(vec![
        Row::new(100).ints(11, &at(300, 300)).ints(18, &[0, 0, 0, 0, 0, 1, 3]),
    ]);
    lists[11] = list(vec![Row::new(20).ints(1, &[3]).put(8, &[4, 1])]);
    lists[12] = list([(0, 0), (50, 0), (0, 50)].map(|c| Row::new(12).ints(0, &at(c.0, c.1)).ints(2, &[-1])).into());
    lists[14] = list(vec![
        Row::new(96).text(0, "R0603").ints(11, &[0]).ints(17, &[0, 2, -1, -1]).ints(22, &[1]),
        Row::new(96).text(0, "STANDARDVIA").ints(11, &[0]).ints(17, &[2, 1, -1, -1]).ints(22, &[1, 1]),
    ]);
    lists[15] = list(vec![
        Row::new(36).ints(0, &at(-80, 0)).text(20, "1"),
        Row::new(36).ints(0, &at(80, 0)).text(20, "2"),
    ]);
    lists[16] = list(vec![Row::new(8)]);
    lists[17] = list(vec![
        Row::new(208).text(0, "RES1K").ints(14, &none).ints(14, &[0, 0]).ints(45, &[0, 0]).ints(50, &[1]),
    ]);
    lists[18] = list(vec![Row::new(4).put(0, &[2])]);
    lists[19] = list(vec![Row::new(60).put(1, b"U1"), Row::new(60).put(1, b"U2")]);
    lists[22] = list(vec![part("R1", 1000), part("R2", 2000)]);
    lists[23] = list(vec![Row::new(140).text(32, "SIG").ints(4, &[1]).ints(7, &[0])]);
    lists[24] = list(vec![Row::new(52).ints(6, &[0, 1, 2, 1])]);
    // A via of the net, with a flag that says nothing about what it is.
    let via = Row::new(64).ints(0, &at(1500, 1000)).ints(6, &[14 << 24 | 1, 23 << 24]).put(32, &[0x22]);
    lists[60] = list(vec![via]);
    lists[69] = list(vec![layer("", 0), layer("Top", 1), layer("Bottom", 1)]);

    let mut out = vec![0x00, 0xff, 0x27, 0x20, 0, 0];
    for (i, (data, size)) in lists.iter().enumerate() {
        let count = if i == 1 { COUNT } else { data.len() / size };
        let row = [0, count as i32, data.len() as i32, 0];
        out.extend(Row::new(16).ints(0, &row).0);
    }
    lists.iter().for_each(|l| out.extend(&l.0));
    out
}

/// The table of some lists, and the lists. Those before `own` are about the table.
fn lists_file(lists: &[List], own: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, (data, size)) in lists.iter().enumerate() {
        let count = if i < own { lists.len() } else { data.len() / size };
        let row = Row::new(28).ints(1, &[count as i32, data.len() as i32]);
        out.extend(row.ints(6, &[*size as i32]).0);
    }
    lists.iter().for_each(|l| out.extend(&l.0));
    out
}

/// The schematic as PADS Logic saves it. Its lengths are in 2 mils, from the middle of the sheet.
fn schematic_file() -> Vec<u8> {
    let page = |x: i16, y: i16| [x / 2 - 16_000, y / 2 - 16_000];
    let letters = |t: &str| (t.as_bytes().to_vec(), 1);
    let drawing = |name: &str, first: &[i32]| {
        let r = Row::new(68).text(0, name).put(41, &[6]).ints(12, first);
        r.shorts(21, &[(name == "RES") as i16]).shorts(33, &[-1])
    };
    let symbol = |name: &str, pins: i16| {
        let r = Row::new(108).text(0, name).shorts(21, &[pins, 0]).shorts(26, &[-1]);
        r.shorts(44, &[100; 4]).put(96, &[10; 4])
    };
    let pin = |x: i16, angle: u8| Row::new(26).shorts(0, &[1, x, 0]).put(22, &[angle]);
    let kind_pin = |number: &str| Row::new(22).text(4, number).put(20, &[1, b'L']);
    let part = |i: i16, name: &str, x: i16| {
        let r = Row::new(136).shorts(10, &[2 * i]).shorts(14, &[i]).shorts(16, &page(x, 5000));
        r.shorts(37, &[0, 2]).shorts(40, &[100; 4]).text(94, name)
    };
    let corner = |x: i16, y: i16| Row::new(6).shorts(0, &[x, y, -1]);

    let mut sheet: Vec<List> = vec![(Vec::new(), 1); 24];
    sheet[3] = list(vec![drawing("RES", &[0, 0]), drawing("PIN", &[1, 0])]);
    sheet[4] = list(vec![Row::new(10).put(0, &[1, 0xff]).shorts(1, &[5, 10])]);
    let corners = [(-50, -25), (50, -25), (50, 25), (-50, 25), (-50, -25)];
    sheet[5] = list(corners.map(|c| corner(c.0, c.1)).into());
    sheet[7] = list(vec![symbol("RES", 2), symbol("PIN", 0)]);
    sheet[8] = list(vec![pin(-150, 0), pin(150, 2)]);
    sheet[9] = list(vec![Row::new(76).text(0, "RES1K").text(72, "RES").shorts(34, &[1])]);
    sheet[10] = list(vec![Row::new(12).shorts(0, &[0, -1, -1, -1, 2])]);
    sheet[11] = list(vec![kind_pin("1"), kind_pin("2")]);
    sheet[14] = letters("\0");
    sheet[15] = list(vec![part(0, "R1", 2000), part(1, "R2", 4000)]);
    sheet[16] = list((0..4).map(|_| Row::new(8)).collect());
    sheet[21] = list(vec![Row::new(36).shorts(6, &[1, 2]).put(35, &[2])]);
    let way = |x: i16| Row::new(8).shorts(2, &page(x, 5000));
    sheet[22] = list(vec![way(2300), way(3700)]);
    let sheet = lists_file(&sheet, 0);

    let mut whole: Vec<List> = vec![(Vec::new(), 1); 21];
    whole[3] = letters("R\0RES1K\0");
    whole[4] = list(vec![Row::new(48).text(14, "Main")]);
    whole[6] = list(vec![Row::new(400)]);
    whole[8] = list([0, 2, 0, 2].map(|at| Row::new(4).ints(0, &[at])).into());
    whole[9] = list(vec![Row::new(72).ints(2, &[-1]).text(24, "SIG")]);
    whole[20] = list(vec![Row::new(36).text(4, "Arial")]);
    let long: usize = 8 + whole.len() * 28 + whole.iter().map(|l| l.0.len()).sum::<usize>();
    whole[4].0[..4].copy_from_slice(&(long as i32).to_le_bytes());

    let head = [0x00, 0xfe, 0x0d, 0, 0, 0, 0, 0];
    [&head[..], &lists_file(&whole, 2), &sheet].concat()
}

/// A library as PADS saves it.
fn library_file(records: &[(&str, Vec<u8>)]) -> Vec<u8> {
    const ROOM: usize = 4;
    let mut out = Row::new(24).shorts(0, &[6]).ints(1, &[ROOM as i32, records.len() as i32]).0;
    let mut at = 0;
    for (name, data) in records {
        out.extend(Row::new(64).ints(1, &[at as i32, data.len() as i32]).text(20, name).0);
        at += data.len();
    }
    out.resize(24 + 64 * ROOM, 0);
    records.iter().for_each(|r| out.extend(&r.1));
    out
}

fn footprint_file() -> Vec<u8> {
    let pin = |x: i32, name: &str| Row::new(32).ints(0, &[units(x), 0]).text(16, name).0;
    let row = |layer: i16, size: i32, shape: u8| {
        Row::new(24).ints(0, &[units(size)]).shorts(8, &[layer]).put(18, &[shape]).0
    };
    let corner = |x: i32, y: i32| Row::new(12).ints(0, &[units(x), units(y)]).shorts(4, &[-1]).0;
    let square = [(-150, -80), (150, -80), (150, 80), (-150, 80), (-150, -80)];
    let record = [
        Row::new(52).text(0, "R0603").put(41, b"M").shorts(21, &[2, 1, 1]).0,
        [pin(-80, "1"), pin(80, "2")].concat(),
        Row::new(20).put(2, &[3]).0,
        [row(-2, 90, 3), row(-1, 0, 2), row(0, 0, 2)].concat(),
        b"Maker\x01Nobody\0".to_vec(),
        // The drawing: one line around it.
        Row::new(60).shorts(28, &[1]).0,
        Row::new(12).ints(0, &[units(5)]).shorts(2, &[20, 5, -1]).put(10, &[1]).0,
        square.map(|c| corner(c.0, c.1)).concat(),
    ];
    library_file(&[("R0603", record.concat())])
}

fn kind_file() -> Vec<u8> {
    let pin = |n: &str| Row::new(24).ints(0, &[-1]).put(7, b"L").text(8, n).0;
    let head = Row::new(186).text(0, "RES1K").shorts(24, &[1]).shorts(26, &[1]).text(54, "RES");
    let gate = Row::new(4).shorts(0, &[2]).0;
    let name = Row::new(41).text(0, "R0603").0;
    library_file(&[("RES1K", [head.0, gate, pin("1"), pin("2"), name].concat())])
}

/// Every part with the nets of its pins, as KiCad sees the schematic, and the pads of the board.
fn nets(design: &Import) -> String {
    let mut out = String::new();
    for c in design.circuit().expect("it is whole").components {
        let _ = write!(out, "{}:", c.reference);
        for t in c.terminals.iter().filter(|t| !t.net.starts_with("unconnected")) {
            let _ = write!(out, " {}={}", t.number, t.net.trim_start_matches('/'));
        }
        out += "; ";
    }
    out
}

fn notes(design: &Import, level: Level) -> Vec<String> {
    design.report.notes.iter().filter(|n| n.level == level).map(|n| String::from(n.said())).collect()
}

fn field<'a>(symbol: &'a ecad_import::schematic::Symbol, name: &str) -> &'a str {
    symbol.fields.iter().find(|f| f.name == name).map_or("", |f| &f.value)
}

fn size(pad: &ecad_import::board::Pad) -> ecad_geom::Pt {
    use ecad_import::board::Stack::*;
    match &pad.copper {
        Same(c) | FrontInnerBack { front: c, .. } => c.size,
        Custom(all) => all[0].1.size,
    }
}

const NETS: &str = "R1: 2=SIG; R2: 1=SIG; ";

#[test]
fn schematics_are_the_same_as_text_and_as_pads_saves_them() {
    for data in [SCHEMATIC.as_bytes().to_vec(), schematic_file()] {
        assert!(crate::is_one(&data) && crate::trouble(&data).is_none());
        let design = crate::import("Main", &data).unwrap();
        assert_eq!(nets(&design), NETS);
        assert!(notes(&design, Level::Lost).is_empty(), "{}", design.report);
    }
}

#[test]
fn boards_are_the_same_as_text_and_as_pads_saves_them() {
    for data in [BOARD.as_bytes().to_vec(), board_file()] {
        assert!(crate::is_one(&data) && crate::trouble(&data).is_none());
        let board = crate::import("Main", &data).unwrap().board.unwrap();
        let mut pads = Vec::new();
        for f in &board.footprints {
            let net = |p: &ecad_import::board::Pad| board.nets[p.net].clone();
            let own = f.pads.iter().map(|p| (f.reference(), p.number.as_str(), net(p)));
            pads.extend(own.map(|(r, n, net)| format!("{r}.{n}={net}")));
        }
        assert_eq!(pads, ["R1.1=", "R1.2=SIG", "R2.1=SIG", "R2.2="]);
        let [a, b] = [0, 1].map(|i| board.footprints[i].position);
        assert_eq!((b.x - a.x, b.y - a.y), (10_000_000, 0));
    }
}

#[test]
fn texts_belong_to_a_drawing_only_if_it_counts_them() {
    let design = crate::binary::read(&board_file()).unwrap();
    let texts: Vec<_> = design.texts.iter().map(|t| (t.text.as_str(), t.at.x, t.at.y)).collect();
    assert_eq!(texts, [("Hi", 5_000_000.0, 6_000_000.0)]);
    let [copper] = &design.items[..] else { panic!("{} drawings", design.items.len()) };
    assert!(copper.texts.is_empty());
    assert_eq!((copper.net.as_deref(), copper.pieces.len()), (Some("SIG"), 1));
}

#[test]
fn vias_with_other_flags_are_vias() {
    let design = crate::binary::read(&board_file()).unwrap();
    let points: Vec<_> = design.nets[0].routes.iter().flatten().collect();
    let [via] = points[..] else { panic!("{} points", points.len()) };
    assert_eq!((via.via.as_deref(), via.at.x, via.at.y), (Some("STANDARDVIA"), 15_000_000.0, 10_000_000.0));
}

#[test]
fn a_schematic_finds_its_board() {
    for (sheet, board) in [
        (SCHEMATIC.as_bytes().to_vec(), BOARD.as_bytes().to_vec()),
        (schematic_file(), board_file()),
    ] {
        let [one, other] = [&sheet, &board].map(|d| crate::names(d).unwrap());
        assert!(one.likeness(&other, false).is_some() && !one.is_same(&other));
        assert!(one.is_same(&crate::names(SCHEMATIC.as_bytes()).unwrap()));
        // Whichever is opened first.
        for (a, b) in [(&sheet, &board), (&board, &sheet)] {
            let design = crate::import_pair("Main", a, b).unwrap();
            assert_eq!(nets(&design), NETS);
            assert_eq!(design.board.as_ref().unwrap().footprints.len(), 2);
            let all = design.report.to_string();
            assert!(all.contains("agree on all"), "{all}");
        }
        assert!(crate::import_pair("Main", &sheet, &sheet).is_none());
    }
}

#[test]
fn pins_of_libraries_lead_to_the_symbol() {
    let ways = |right: &str| {
        let text = DRAWINGS.replace("T300 0 0 2", right);
        let (all, odd) = crate::logic::library::drawings(text.as_bytes());
        assert_eq!(odd, 0);
        let pins = all["RES"].pins.iter().map(|p| p.stand.turn(ecad_geom::pt(1, 0)));
        pins.map(|w| (w.x, w.y)).collect::<Vec<_>>()
    };
    // Mirrored is a 2 for left and right in the files of PADS, and a 4 for above and below.
    assert_eq!(ways("T300 0 0 2"), [(1, 0), (-1, 0)]);
    assert_eq!(ways("T0 300 90 4"), [(1, 0), (0, -1)]);
    // Some count from 1, as schematics do.
    assert_eq!(ways("T300 0 0 1"), [(1, 0), (-1, 0)]);
}

#[test]
fn a_library_is_made_of_several_files() {
    let files = [
        ("lib/Common.p", KINDS.as_bytes()),
        ("lib/COMMON.d", FOOTPRINTS.as_bytes()),
        ("lib/common.c", DRAWINGS.as_bytes()),
    ];
    let all = library::import(&files, None);
    assert_eq!(all.len(), 1);
    let (path, one) = &all[0];
    assert_eq!((path.as_str(), one.symbols.len(), one.board.footprints.len()), ("lib/Common.p", 1, 1));
    let (symbol, footprint) = (&one.symbols[0], &one.board.footprints[0]);
    assert_eq!((symbol.name.as_str(), field(symbol, "Footprint")), ("RES1K", "R0603"));
    assert_eq!(field(symbol, "Description"), "A resistor");
    assert_eq!(footprint.pads.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["1", "2"]);
    // Its longer side is along Y.
    assert_eq!((size(&footprint.pads[0]), footprint.pads[0].angle.0), (ecad_geom::pt(1_000_000, 900_000), 90.0));
    assert!(one.report.notes.is_empty(), "{}", one.report);
    assert!(library::is_whole(&files, "lib/common.d"));
}

#[test]
fn a_library_takes_what_it_needs_from_others_in_its_folder() {
    let files = [
        ("a/Parts.p", KINDS.as_bytes()),
        ("a/Shapes.d", FOOTPRINTS.as_bytes()),
        ("a/Symbols.c", DRAWINGS.as_bytes()),
        ("b/Shapes.d", b"*PADS-LIBRARY-PCB-DECALS-V9*\n\n*END*\n"),
    ];
    assert!(!library::is_whole(&files, "a/Parts.p"));
    let one = library::import(&files, Some("a/Parts.p")).pop().unwrap().1;
    assert_eq!((one.symbols.len(), one.board.footprints.len()), (1, 1));
    assert!(one.report.notes.is_empty(), "{}", one.report);
    // Alone, the symbol is a box and the report says what is missing.
    let one = library::import(&files[..1], None).pop().unwrap().1;
    assert_eq!((one.symbols.len(), one.board.footprints.len()), (1, 0));
    assert!(one.report.to_string().contains("plain box"), "{}", one.report);
}

#[test]
fn libraries_as_pads_saves_them() {
    let (kinds, footprints) = (kind_file(), footprint_file());
    let files = [("Common.pt9", &kinds[..]), ("Common.pd9", &footprints[..])];
    let one = library::import(&files, None).pop().unwrap().1;
    assert_eq!((one.symbols.len(), one.board.footprints.len()), (1, 1));
    assert_eq!(field(&one.symbols[0], "Footprint"), "R0603");
    let pads = &one.board.footprints[0].pads;
    assert_eq!((pads.len(), pads[1].position, size(&pads[1]).x), (2, ecad_geom::pt(800_000, 0), 900_000));
    assert!(!one.report.to_string().contains("could not"), "{}", one.report);
}

#[test]
fn programs_and_texts_are_no_libraries() {
    for (name, data) in [
        ("main.c", &b"int main(void) { return 0; }"[..]),
        ("main.d", b"main.o: main.c"),
        ("notes.txt", b"*PADS* are nice"),
        ("a.pd9", b"\x06\0\0\0"),
        ("board.asc", BOARD.as_bytes()),
        ("sheet.txt", SCHEMATIC.as_bytes()),
    ] {
        assert!(!library::is_one(name, data), "{name}");
        assert!(library::import(&[(name, data)], None).is_empty(), "{name}");
    }
}

#[test]
fn files_that_cannot_be_read_say_why() {
    let mut board = board_file();
    board[2] = 0x12;
    let mut sheet = schematic_file();
    sheet[2] = 9;
    let cut = &board_file()[..900];
    let all = [(&board[..], "version 2012"), (&sheet, "version 9"), (cut, "damaged")];
    for (data, why) in all {
        assert!(crate::import("Main", data).is_none());
        let text = crate::trouble(data).unwrap();
        assert!(text.contains(why) && text.contains("File > Export"), "{text:?}");
    }
}

/// Files that end too early or have wrong bytes must not stop the program.
#[test]
fn damaged_files() {
    let try_all = |name: &str, whole: &[u8]| {
        let read = |data: &[u8]| {
            let _ = (crate::import("Main", data), crate::names(data), crate::trouble(data));
            library::import(&[(name, data)], None);
        };
        let step = (whole.len() / 300).max(1);
        for at in (0..whole.len()).step_by(step) {
            read(&whole[..at]);
        }
        let mut data = whole.to_vec();
        // What is nought in between is rarely looked at.
        let places = (0..whole.len()).filter(|i| whole[*i] != 0 || i % step == 0);
        for at in places {
            for value in [0, 0x7f, 0xff, whole[at].wrapping_add(1)] {
                data[at] = value;
                read(&data);
            }
            data[at] = whole[at];
        }
    };
    let all = [
        ("a.pcb", board_file()),
        ("a.sch", schematic_file()),
        ("a.pd9", footprint_file()),
        ("a.pt9", kind_file()),
        ("a.asc", BOARD.into()),
        ("a.txt", SCHEMATIC.into()),
        ("a.p", KINDS.into()),
        ("a.d", FOOTPRINTS.into()),
        ("a.c", DRAWINGS.into()),
    ];
    std::thread::scope(|s| {
        for (name, data) in &all {
            s.spawn(move || try_all(name, data));
        }
    });
}
