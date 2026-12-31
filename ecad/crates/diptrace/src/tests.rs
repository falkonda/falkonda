//! Small files, written by the same tables that the readers go by: two resistors, whose net SIG
//! goes from the second pin of the first to the first pin of the other.

use crate::{FileKind, import, import_library, import_pair, kind, names, trouble};
use ecad_geom::pt;
use ecad_import::board::Layer;
use ecad_import::{Import, Level};

/// A value that is not zero.
#[derive(Clone, Copy)]
enum Is {
    Yes,
    N(i64),
    S(&'static str),
}
use Is::{N, S, Yes};

struct Pen {
    out: Vec<u8>,
    wide: bool,
}

/// Millimetres.
const fn mm(v: f64) -> Is {
    N((v * 30_000.0 + if v < 0.0 { -0.5 } else { 0.5 }) as i64)
}

const NOT_SET: Is = N(-10_000_000);

impl Pen {
    fn new(word: &str, version: i64, wide: bool) -> Pen {
        let mut out = vec![word.len() as u8];
        out.extend(word.as_bytes());
        let mut pen = Pen { out, wide };
        pen.int(version);
        pen
    }

    fn int(&mut self, v: i64) {
        self.out.extend(&((v + 1_000_000) as u32).to_be_bytes()[1..]);
    }

    fn text(&mut self, t: &str) {
        if self.wide {
            self.out.extend((t.encode_utf16().count() as u16).to_be_bytes());
            self.out.extend(t.encode_utf16().flat_map(u16::to_be_bytes));
        } else {
            self.int(t.len() as i64);
            self.out.extend(t.as_bytes());
        }
    }

    /// The values of a row that are given, and zero for the others.
    fn row(&mut self, kinds: &str, given: &[(usize, Is)]) {
        let mut all = Vec::new();
        for word in kinds.split_whitespace() {
            let count = word[1..].parse().unwrap_or(1);
            all.extend(std::iter::repeat_n(word.as_bytes()[0], count));
        }
        assert!(given.iter().all(|g| g.0 < all.len()));
        for (i, kind) in all.into_iter().enumerate() {
            let own = given.iter().find(|g| g.0 == i).map(|g| g.1);
            let number = if let Some(N(v)) = own { v } else { 0 };
            match kind {
                b'b' => self.out.push(matches!(own, Some(Yes)) as u8),
                b'k' => self.out.push(number as u8),
                b'i' => self.int(number),
                b'r' => self.out.extend(((number + 1_000_000_000) as u32).to_be_bytes()),
                b's' => self.text(if let Some(S(t)) = own { t } else { "" }),
                b'c' => self.out.extend(&(number as u32).to_be_bytes()[1..]),
                _ => unreachable!(),
            }
        }
    }

    /// Lists with nothing in them.
    fn none(&mut self, count: usize) {
        (0..count).for_each(|_| self.int(0));
    }

    fn rows(&mut self, kinds: &str, all: &[&[(usize, Is)]]) {
        self.int(all.len() as i64);
        all.iter().for_each(|r| self.row(kinds, r));
    }

    fn tables(&mut self) {
        for _ in 0..6 {
            self.row("s r2 i2", &[]);
            self.none(1);
        }
    }
}

const SHAPE: &str = "i r6 b i s s b i r2 i2 r";

fn board() -> Vec<u8> {
    let mut p = Pen::new("DTBOARD", 41, true);
    p.row("r i2 s b r4", &[]);
    p.rows("r2 b", &[&[], &[(0, mm(30.0))], &[(0, mm(30.0)), (1, mm(20.0))], &[(1, mm(20.0))]]);
    p.row("b i2 r2 b r4 b3", &[]);
    p.rows("b i c s i3 r b", &[&[(3, S("Top"))], &[(1, N(1)), (3, S("Bottom"))]]);
    p.row("i6 s r2 b r2 b5 s2 b i2", &[]);
    p.none(2);
    p.row("b i", &[]);
    p.int(2);
    for (i, name) in ["R1", "R2"].into_iter().enumerate() {
        p.row("b2 i7 b i4 r4 b i b i r2 b2", &[(0, Yes)]);
        p.none(1);
        p.row("i2 r b s i", &[]);
        p.none(1);
        let x = mm(10.0 + 10.0 * i as f64);
        let place = [(4, x), (5, mm(5.0)), (14, S("RES")), (15, mm(5.0)), (16, mm(2.0)), (23, S("RES")), (24, S(name)), (25, S("1k"))];
        p.row("b4 r4 b r b2 i2 s r6 i2 s4", &place);
        p.int(4);
        for (id, number, x) in [(0, "", 0.0), (1, "1", -2.0), (2, "2", 2.0), (0, "", 0.0)] {
            let net = if (i, id) == (0, 2) || (i, id) == (1, 1) { 0 } else { -1 };
            let pad = [(1, N(id)), (2, N(net)), (3, mm(x)), (5, S(number)), (7, mm(1.6)), (8, mm(1.6)), (9, mm(0.8)), (10, mm(0.8))];
            p.row("b i2 r2 s2 r4 i b i b", if id > 0 { &pad } else { &[] });
            p.none(1);
            p.row("b i2", &[]);
            p.none(1);
            p.row("b5 r2 b", &[(5, NOT_SET), (6, NOT_SET)]);
        }
        // A line, a hole and one that was deleted.
        p.int(1);
        p.row(SHAPE, &[(0, N(1)), (1, N(-5_000)), (3, N(5_000)), (17, mm(0.2))]);
        p.none(1);
        p.rows("b r4 b", &[&[(0, Yes), (2, mm(3.0)), (3, mm(2.0)), (4, mm(1.0))], &[(2, mm(9.0)), (3, mm(2.0)), (4, mm(1.0))]]);
        p.none(1);
        p.row("s r9 b2", &[]);
    }
    p.none(1);
    p.int(1);
    p.row("b2 i5 r2 s r2 b8 i", &[(9, S("SIG"))]);
    p.rows("i2", &[&[(1, N(2))], &[(0, N(1)), (1, N(1))]]);
    p.int(1);
    p.row("i6 k2 b3 i2", &[]);
    let width = (4, mm(0.3));
    p.rows("r2 i2 r2 b i b i r i2 b", &[&[(0, mm(12.0)), (1, mm(5.0)), width], &[(0, mm(18.0)), (1, mm(5.0)), width]]);
    p.none(2);
    p.row("r6", &[(0, mm(297.0)), (1, mm(210.0))]);
    p.tables();
    p.row("b i3 s i b r3 i", &[]);
    p.none(1);
    p.out
}

const PINS: [(i64, i64, f64, &str); 2] = [(1, 0, -2.54, "1"), (2, 2, 2.54, "2")];

fn symbol_lines(p: &mut Pen) {
    p.int(1);
    p.row("b i3 c i s2 r", &[(0, Yes), (2, N(4)), (8, mm(0.25))]);
    p.rows("r2", &[&[(0, mm(-2.54)), (1, mm(-1.27))], &[(0, mm(2.54)), (1, mm(1.27))]]);
    p.row("b2 r2", &[]);
}

/// The pads of a pattern that is on no board, and one that was deleted. No pin has the last one, but
/// the part joins it with the second inside.
fn pads(p: &mut Pen, row: &str, end: &str, more: &dyn Fn(&mut Pen, i64)) {
    p.int(6);
    for (id, number, x) in [(0, "", 0.0), (1, "1", -2.0), (2, "2", 2.0), (4, "4", 4.0), (-1, "3", 9.0), (0, "", 0.0)] {
        // Libraries of patterns have the turn behind the place, or not at all.
        let first = usize::from(row == OLD_PAD);
        let at = i64::from(row != NEW_PAD) as usize;
        let form = if id == 1 { 2 } else { 0 };
        let pad = [(first, N(id)), (1 + first, mm(x)), (3 + at, S(number)), (5 + at, mm(1.6)), (6 + at, mm(1.6)), (7 + at, mm(0.8)), (11 + at, N(form))];
        p.row(row, if id != 0 { &pad } else { &[] });
        p.none(1);
        p.row(end, &[(6, NOT_SET), (7, NOT_SET)]);
        more(p, id);
    }
}

/// What a pattern holds in schematics and in libraries of parts.
const PATTERN: &str = "i b4 i2 r2 b r b i r4 i b r2 i";
const SIZE: [(usize, Is); 2] = [(13, mm(5.0)), (14, mm(2.0))];
const JOINED: &[(usize, Is)] = &[(0, N(4)), (1, N(2))];
const OLD_PAD: &str = "b i r2 s2 r4 i b i b";
const OLD_ALONE: &str = "i r2 b s2 r4 i b i b";
const NEW_PAD: &str = "i r2 s2 r4 i b i b";

fn line_and_holes(p: &mut Pen) {
    p.int(1);
    p.row(SHAPE, &[(0, N(1)), (1, N(-5_000)), (3, N(5_000)), (17, mm(0.2))]);
    p.none(1);
    p.rows("b r4 b", &[&[(0, Yes), (2, mm(3.0)), (3, mm(2.0)), (4, mm(1.0))], &[(2, mm(9.0)), (3, mm(2.0)), (4, mm(1.0))]]);
}

fn schematic() -> Vec<u8> {
    let mut p = Pen::new("DTSCHEM", 35, true);
    p.row("r i3", &[]);
    p.rows("s i", &[&[(0, S("Main"))]]);
    p.row("i5 b r2 s2 b r2", &[]);
    p.none(1);
    p.int(2);
    for (i, name) in ["R1", "R2"].into_iter().enumerate() {
        let x = mm(25.4 * i as f64 - 12.7);
        let own = [(0, Yes), (8, N(10 + i as i64)), (9, x), (11, mm(5.08)), (12, mm(2.54)), (13, S("RES")), (14, S(name)), (15, S("1k")), (16, S("R")), (17, S("RES"))];
        p.row("b2 i7 r4 s5 i2 b i2 s2 b i3 r4 s i", &own);
        p.none(1);
        p.row("i2 b r s i", &[]);
        p.none(1);
        p.row("s2 b2", &[]);
        p.int(2);
        for (id, way, x, number) in PINS {
            // Nets go by a number of their own, which is not their place in the list.
            let net = if (i, id) == (0, 2) || (i, id) == (1, 1) { 7 } else { -1 };
            let pin = [(0, Yes), (2, N(way)), (3, N(id)), (4, N(net)), (5, mm(x)), (7, mm(2.54)), (9, S(number)), (21, N(5))];
            p.row("b i4 r3 s2 b2 r4 i b2 s b i r2", &pin);
        }
        symbol_lines(&mut p);
        p.rows("i2", &[JOINED]);
        p.row(PATTERN, &SIZE);
        p.row("s r4 b", &[(0, S("RES"))]);
        p.none(2);
        pads(&mut p, OLD_PAD, "b6 r2", &|_, _| {});
        line_and_holes(&mut p);
        p.none(1);
        p.row("s r9 b2", &[]);
    }
    p.none(2);
    p.int(1);
    p.row("b4 i4 s r2 i b", &[(0, Yes), (6, N(7)), (8, S("SIG"))]);
    p.rows("i2", &[&[(0, N(10)), (1, N(1))], &[(0, N(11))]]);
    p.int(1);
    p.row("i12 b", &[]);
    p.rows("r2 i", &[&[(0, mm(-7.62))], &[(0, mm(7.62))]]);
    p.row("b i b i", &[]);
    p.row("b2 c", &[]);
    p.none(2);
    p.int(1);
    p.row("r6", &[(0, mm(297.0)), (1, mm(210.0))]);
    p.tables();
    p.row("b i3 s i b r2 i2 r2 i", &[]);
    p.none(1);
    p.out
}

fn parts() -> Vec<u8> {
    let mut p = Pen::new("DTELIB", 24, true);
    p.row("s2", &[(0, S("Own"))]);
    p.none(2);
    p.int(1);
    p.int(1);
    p.row("b i s i4 r2 s3 b", &[(0, Yes), (2, S("Part 1")), (7, mm(5.08)), (8, mm(2.54)), (9, S("RES")), (10, S("R"))]);
    p.rows("i2", &[JOINED]);
    p.row(PATTERN, &SIZE);
    p.row("s r4", &[(0, S("RES"))]);
    p.none(1);
    pads(&mut p, OLD_PAD, "b6 r2", &|_, _| {});
    line_and_holes(&mut p);
    p.none(3);
    p.row("s r9 b2 i2", &[(0, S("res.step"))]);
    p.row("s i", &[]);
    p.none(2);
    p.int(3);
    for (is_there, (id, way, x, number)) in [(Yes, PINS[0]), (Yes, PINS[1]), (N(0), (3, 2, 9.0, "3"))] {
        let pin = [(0, is_there), (2, N(way)), (3, N(id)), (4, mm(x)), (6, mm(2.54)), (8, S(number)), (17, N(5))];
        p.row("b i3 r3 s2 b r4 i b s i r2", &pin);
    }
    symbol_lines(&mut p);
    p.none(1);
    p.rows("s2 i", &[&[(0, S("Tolerance")), (1, S("1 %"))]]);
    p.row("i s", &[]);
    p.none(3);
    p.row("s2", &[(0, S("https://example.com/res.pdf")), (1, S("Example"))]);
    p.row("s i", &[]);
    p.none(1);
    p.out
}

fn patterns(version: i64) -> Vec<u8> {
    let mut p = Pen::new("DTCLIB", version, true);
    let is_new = version >= 21;
    p.row("i s2", &[(0, N(1))]);
    p.none(1);
    p.row("b4 r4 b r b i4 r2 i b r2 i", &[(4, mm(5.0)), (5, mm(2.0))]);
    p.none(1);
    let more = |p: &mut Pen, id: i64| {
        if is_new {
            // The first one has round corners, and its paste in two pieces.
            p.row("i r4", if id == 1 { &[(1, N(500_000))] } else { &[] });
        }
    };
    let extra = |p: &mut Pen, id: i64| {
        more(p, id);
        if is_new {
            p.none(1);
            p.row("r4", &[]);
            let half = [(0, mm(-0.5)), (1, mm(0.1)), (2, mm(0.5)), (3, mm(0.5))];
            let other = [(0, mm(-0.5)), (1, mm(-0.5)), (2, mm(0.5)), (3, mm(-0.1))];
            let both: [&[(usize, Is)]; 2] = [&half, &other];
            p.rows("r4", if id == 1 { &both } else { &[] });
            p.none(1);
        }
    };
    if is_new {
        p.row("r3", &[]);
        p.none(1);
        p.row("r4", &[]);
        p.none(2);
        p.row("i4 r2", &[]);
        pads(&mut p, NEW_PAD, "b2 i4 r2", &extra);
        p.int(1);
        p.row("i b i s b i r2 i r", &[(0, N(1)), (9, mm(0.2))]);
        p.rows("r2", &[&[(0, mm(-2.5))], &[(0, mm(2.5))]]);
        p.row("r i3 r", &[]);
        p.none(1);
        p.row("b i", &[]);
        p.rows("b r4 b i", &[&[(0, Yes), (2, mm(3.0)), (3, mm(2.0)), (4, mm(1.0))], &[(2, mm(9.0)), (3, mm(2.0)), (4, mm(1.0))]]);
    } else {
        pads(&mut p, OLD_ALONE, "b6 r2", &extra);
        line_and_holes(&mut p);
    }
    p.none(1);
    p.row("s", &[(0, S("RES"))]);
    p.row("s2 r2", &[(0, S("R"))]);
    if is_new {
        p.row("b2 i2 s3 b2 s", &[(4, S("A resistor"))]);
    }
    p.none(2);
    p.row("s r9 b2", &[]);
    if is_new {
        p.row("i r3 c i b i", &[]);
    } else {
        p.row("i2", &[]);
    }
    p.row("s", &[]);
    p.row("s i", &[]);
    p.none(3);
    if version >= 23 {
        p.row("b10", &[]);
    }
    p.out
}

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
    assert_eq!(kind(&data).map(|k| k.0), Some(FileKind::Board));
    let design = import("Test", &data).unwrap();
    check(&design);
    let board = design.board.unwrap();
    let names: Vec<&str> = board.footprints.iter().map(|f| f.reference()).collect();
    assert_eq!(names, ["R1", "R2"]);
    assert_eq!(board.nets, ["", "SIG"]);
    let [f, g] = &board.footprints[..] else { panic!() };
    assert_eq!(g.position - f.position, pt(10_000_000, 0));
    // The hole that was deleted is no longer there.
    let pads: Vec<_> = f.pads.iter().map(|p| (p.number.as_str(), p.position, p.net)).collect();
    assert_eq!(pads, [("1", pt(-2_000_000, 0), 0), ("2", pt(2_000_000, 0), 1), ("", pt(0, 3_000_000), 0)]);
    assert_eq!((g.pads[0].net, g.pads[1].net), (1, 0));
    let silk = f.drawings.iter().find(|d| d.layers.contains(Layer::F_SILK)).unwrap();
    assert_eq!(silk.width, 200_000);
    let [t] = &board.tracks[..] else { panic!() };
    assert_eq!((t.net, t.width, t.start - f.position), (1, 300_000, pt(2_000_000, 0)));
    assert_eq!(board.drawings.iter().filter(|d| d.layers.contains(Layer::EDGE)).count(), 4);
}

#[test]
fn a_schematic_comes_in_with_its_footprints() {
    let design = import("Test", &schematic()).unwrap();
    check(&design);
    let sheet = &design.schematic.as_ref().unwrap().pages[0];
    assert_eq!((sheet.parts.len(), sheet.wires.len()), (2, 1));
    let field = sheet.parts[0].fields.iter().find(|f| f.name == "Footprint").unwrap();
    assert_eq!(field.value, "Test:RES");
    let footprints = design.footprints.as_ref().unwrap();
    assert_eq!(footprints.footprints.len(), 1);
    assert_eq!(footprints.footprints[0].pads.len(), 4);
    assert_eq!(nets(&design), ["Net-(R2-Pad2): R2.2 R2.4", "SIG: R1.2 R1.4 R2.1"]);
}

#[test]
fn a_board_finds_its_schematic() {
    let (one, other) = (schematic(), board());
    assert!(names(&one).unwrap().likeness(&names(&other).unwrap(), false).is_some());
    let design = import_pair("Test", &other, &one).unwrap();
    check(&design);
    assert!(design.schematic.is_some() && design.board.is_some() && design.footprints.is_none());
    assert!(import_pair("Test", &one, &one).is_none());
}

#[test]
fn a_library_of_parts_comes_in() {
    let library = import_library(&parts()).unwrap();
    let [symbol] = &library.symbols[..] else { panic!() };
    let field = |name: &str| symbol.fields.iter().find(|f| f.name == name).map_or("", |f| &f.value);
    assert_eq!((symbol.name.as_str(), field("Reference"), field("Footprint")), ("RES", "R", "RES"));
    assert_eq!((field("Manufacturer"), field("Tolerance")), ("Example", "1 %"));
    let pins = symbol.items.iter().filter(|i| matches!(i.thing, ecad_import::schematic::SymbolThing::Pin(_)));
    assert_eq!(pins.count(), 3);
    assert_eq!(library.board.footprints.len(), 1);
    let lost: Vec<_> = library.report.notes.iter().map(|n| n.items.join(" ")).collect();
    assert_eq!(lost, ["res.step"]);
}

#[test]
fn old_and_new_libraries_of_footprints_say_the_same() {
    let old = import_library(&patterns(18)).unwrap();
    let new = import_library(&patterns(23)).unwrap();
    let (old, new) = (&old.board.footprints[0], &new.board.footprints[0]);
    assert_eq!(new.description, "A resistor");
    assert_eq!(old.drawings, new.drawings);
    let places = |f: &ecad_import::board::Footprint| -> Vec<_> { f.pads.iter().map(|p| (p.number.clone(), p.position)).collect() };
    assert_eq!(places(old), places(new));
    assert_eq!(places(old).len(), 4);
    assert_eq!(old.reference(), "R**");
}

#[test]
fn damaged_files_say_so() {
    for data in [board(), schematic(), parts(), patterns(18), patterns(23)] {
        assert_eq!(trouble(&data), None);
        for cut in (0..data.len()).step_by(7) {
            let _ = (import("Test", &data[..cut]), import_library(&data[..cut]), names(&data[..cut]));
        }
        assert!(trouble(&data[..data.len() / 2]).is_some_and(|t| t.contains("damaged")));
        // Any byte can be wrong.
        for at in (10..data.len()).step_by(5) {
            let mut data = data.clone();
            data[at] ^= 0x41;
            let _ = (import("Test", &data), import_library(&data));
        }
    }
    let xml = br#"<?xml version="1.0"?><Source Type="DipTrace-PCB" Version="4.3">"#;
    assert!(trouble(xml).is_some_and(|t| t.contains(".dip")));
    assert_eq!(trouble(b"something else"), None);
}
