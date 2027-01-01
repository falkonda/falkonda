//! Files made here, byte by byte: a board with a plane, two parts, a via and wires in the air, a second
//! board, and a part of the library.

use crate::{import, import_library, is_one, trouble};
use ecad_geom::pt;
use ecad_import::board::{Board, Copper, PadKind, PadShape, Stack};

const START: [u8; 4] = [6, 0x33, 0xaa, 0xff];

/// A thing: its 77 bytes, and what comes after them. Lengths are in millimetres.
#[derive(Clone)]
struct T {
    head: [u8; 77],
    text: Vec<u8>,
    groups: Vec<u32>,
    /// What follows the groups.
    rest: Vec<u8>,
    wires: Vec<u32>,
}

fn words(text: &[u8]) -> Vec<u8> {
    [&(text.len() as u32).to_le_bytes()[..], text].concat()
}

fn points(all: &[(f32, f32)]) -> Vec<u8> {
    let mut out = (all.len() as u32).to_le_bytes().to_vec();
    all.iter().for_each(|(x, y)| [x, y].iter().for_each(|v| out.extend((*v * 10_000.0).to_le_bytes())));
    out
}

impl T {
    fn new(kind: u8, layer: u8, at: (f32, f32), outer: f32, inner: f32) -> T {
        let mut head = [0; 77];
        head[0] = kind;
        for (i, v) in [at.0, at.1, outer, inner].into_iter().enumerate() {
            head[1 + 4 * i..5 + 4 * i].copy_from_slice(&(v * 10_000.0).to_le_bytes());
        }
        head[22] = layer;
        T { head, text: Vec::new(), groups: Vec::new(), rest: if kind == 5 { Vec::new() } else { points(&[]) }, wires: Vec::new() }
    }

    fn set(mut self, at: usize, value: u8) -> T {
        self.head[at] = value;
        self
    }

    fn long(mut self, at: usize, value: u32) -> T {
        self.head[at..at + 4].copy_from_slice(&value.to_le_bytes());
        self
    }

    /// Width of its line.
    fn wide(self, mm: f32) -> T {
        self.long(17, (mm * 10_000.0) as u32)
    }

    /// How far a plane stays away.
    fn apart(self, mm: f32) -> T {
        self.long(41, (mm * 10_000.0) as u32)
    }

    fn part(mut self, id: u16) -> T {
        self.head[28..30].copy_from_slice(&id.to_le_bytes());
        self
    }

    fn on(mut self, all: &[(f32, f32)]) -> T {
        self.rest = points(all);
        self
    }

    fn wire(mut self, to: u32) -> T {
        self.wires.push(to);
        self
    }

    fn hole(at: (f32, f32), outer: f32, inner: f32) -> T {
        T::new(2, 1, at, outer, inner).set(23, 1).set(57, 1).set(58, 1).apart(0.4)
    }

    fn flat(at: (f32, f32), size: (f32, f32)) -> T {
        let (x, y) = (size.0 / 2.0, size.1 / 2.0);
        let corners = [(at.0 - x, at.1 - y), (at.0 + x, at.1 - y), (at.0 + x, at.1 + y), (at.0 - x, at.1 + y)];
        T::new(8, 1, at, size.0, size.1).set(58, 1).apart(0.4).on(&corners)
    }

    /// `kind` 1 is a designator, 2 a value.
    fn words(kind: u8, at: (f32, f32), text: &[u8]) -> T {
        let mut t = T::new(7, 2, at, 1.0, 0.0).set(23, kind).set(40, 1);
        t.text = text.to_vec();
        if kind == 1 {
            t.rest.extend([0; 9]);
            t.rest.extend(0f64.to_le_bytes());
            t.rest.extend(words(b"R-0805"));
            t.rest.extend(words(b"thin film"));
            t.rest.push(0);
        }
        t
    }
}

fn things(all: &[T]) -> Vec<u8> {
    let mut out = (all.len() as u32).to_le_bytes().to_vec();
    for t in all {
        out.extend(t.head);
        out.extend(words(&t.text));
        out.extend(words(b""));
        out.extend((t.groups.len() as u32).to_le_bytes());
        t.groups.iter().for_each(|g| out.extend(g.to_le_bytes()));
        out.extend(&t.rest);
    }
    for t in all.iter().filter(|t| matches!(t.head[0], 2 | 8)) {
        out.extend((t.wires.len() as u32).to_le_bytes());
        t.wires.iter().for_each(|w| out.extend(w.to_le_bytes()));
    }
    out
}

fn board(name: &str, planes: &[usize], all: &[T]) -> Vec<u8> {
    let mut h = vec![0; 530];
    h[0] = name.len() as u8;
    h[1..=name.len()].copy_from_slice(name.as_bytes());
    h[35..39].copy_from_slice(&400_000u32.to_le_bytes());
    h[39..43].copy_from_slice(&300_000u32.to_le_bytes());
    planes.iter().for_each(|p| h[42 + p] = 1);
    h.extend(things(all));
    h
}

fn file(boards: &[Vec<u8>]) -> Vec<u8> {
    let mut out = START.to_vec();
    out.extend((boards.len() as u32).to_le_bytes());
    out.extend(boards.concat());
    out.extend([0; 4]);
    for text in ["Lamp", "Somebody", "Nobody Ltd"] {
        let mut field = [0; 101];
        field[0] = text.len() as u8;
        field[1..=text.len()].copy_from_slice(text.as_bytes());
        out.extend(field);
    }
    out.extend(words(b"First try"));
    out
}

/// A resistor with two flat pads, a plug with two holes, a via, and tracks from one to the other.
fn sample() -> Vec<T> {
    vec![
        T::flat((9.0, -10.0), (1.0, 1.5)).part(1),
        T::flat((11.0, -10.0), (1.0, 1.5)).part(1).wire(6),
        T::words(1, (9.0, -8.0), b"R1").part(1),
        T::words(2, (9.0, -12.5), b"10k").part(1),
        T::new(6, 1, (0.0, 0.0), 0.0, 0.0).wide(0.4).apart(0.4).on(&[(9.0, -10.0), (9.0, -15.0), (20.0, -15.0)]),
        T { groups: vec![7], ..T::hole((30.0, -10.0), 0.9, 0.5) },
        T { groups: vec![7], ..T::hole((30.0, -12.54), 0.9, 0.5) }.wire(1),
        T { groups: vec![7], ..T::new(6, 2, (0.0, 0.0), 0.0, 0.0).wide(0.2).on(&[(28.0, -8.0), (32.0, -8.0)]) },
        T::hole((20.0, -15.0), 0.4, 0.2),
        T::new(6, 3, (0.0, 0.0), 0.0, 0.0).wide(0.4).apart(0.4).on(&[(20.0, -15.0), (30.0, -10.0)]),
        // This one is joined with the plane below by four spokes.
        T::hole((20.0, -25.0), 1.0, 0.5).wide(0.5).set(50, 1).set(31, 0x55).set(32, 0x55),
        // Cut out of the plane.
        T::new(4, 3, (0.0, 0.0), 0.0, 0.0).set(52, 1).on(&[(33.0, -20.0), (37.0, -20.0), (37.0, -25.0), (33.0, -25.0)]),
        T::new(5, 2, (5.0, -20.0), 2.1, 1.9).long(17, 0).long(31, 90_000),
    ]
}

/// Where a place of the file is now, in 1/100 mm. The board lies in the middle of its sheet.
fn at(x: i32, y: i32) -> ecad_geom::Pt {
    pt(129_000_000 + x * 10_000, 90_000_000 + y * 10_000)
}

fn read(boards: &[Vec<u8>]) -> ecad_import::Import {
    import("lamp", &file(boards)).expect("a board")
}

fn has_copper(b: &Board, at: (i32, i32)) -> bool {
    b.zones.iter().flat_map(|z| &z.fills).any(|(_, ring)| ecad_poly::PolySet::from(ring.clone()).contains(self::at(at.0, at.1)))
}

fn same(s: &Stack) -> &Copper {
    let Stack::Same(c) = s else { panic!("different on each layer") };
    c
}

#[test]
fn parts_and_nets() {
    let all = read(&[board("Main", &[], &sample())]);
    let b = all.board.as_ref().unwrap();
    assert_eq!(all.name, "lamp");
    assert_eq!((b.title.company.as_str(), b.title.comments.as_slice()), ("Nobody Ltd", &["Somebody".to_owned(), "First try".to_owned()][..]));
    let r = b.footprints.iter().find(|f| f.reference() == "R1").unwrap();
    assert_eq!((r.fields[1].text.text.as_str(), r.name.as_str(), r.position), ("10k", "R-0805", at(1_000, 1_000)));
    assert_eq!(same(&r.pads[0].copper).size, pt(1_000_000, 1_500_000));
    assert_eq!(r.pads[0].position, pt(-1_000_000, 0));
    // The group with two pads is a part too, and the round pad without one stands alone.
    let two = b.footprints.iter().find(|f| f.pads.len() == 2 && f.pads[0].kind == PadKind::ThroughHole).unwrap();
    assert_eq!(two.drawings.len(), 1);
    assert_eq!(b.footprints.len(), 3);
    assert_eq!(b.vias.len(), 1);
    // Through the track on top, the via and the track below.
    assert_ne!(r.pads[0].net, 0);
    assert_eq!(r.pads[0].net, two.pads[0].net);
    // Only a wire in the air says that these two are one net.
    assert_ne!(r.pads[1].net, 0);
    assert_eq!(r.pads[1].net, two.pads[1].net);
    assert_ne!(r.pads[0].net, r.pads[1].net);
    // Without an outline the size of the board is one.
    let edge = b.edge();
    assert_eq!(edge.iter().map(|s| s.a.x.max(s.b.x)).max(), Some(at(4_000, 0).x));
    assert_eq!(edge.iter().map(|s| s.a.y.max(s.b.y)).max(), Some(at(0, 3_000).y));
}

#[test]
fn planes_keep_their_copper() {
    let all = read(&[board("Main", &[3], &sample())]);
    let b = all.board.as_ref().unwrap();
    let plane = b.zones.iter().find(|z| z.keepout.is_none()).unwrap();
    assert_eq!(b.nets[plane.net], "GND");
    assert_eq!(b.zones.iter().filter(|z| z.keepout.is_some()).count(), 1);
    assert!(has_copper(b, (1_000, 500)));
    // Next to the track and in the cut-out there is none, nor at the edge.
    assert!(!has_copper(b, (2_500, 1_290)));
    assert!(!has_copper(b, (3_500, 2_250)));
    assert!(!has_copper(b, (10, 500)));
    // The pad has a gap, but not where its spokes are.
    assert!(has_copper(b, (2_120, 2_500)));
    assert!(!has_copper(b, (2_085, 2_585)));
    let joined = b.footprints.iter().flat_map(|f| &f.pads).find(|p| p.thermal.is_some()).unwrap();
    assert_eq!(joined.net, plane.net);
}

#[test]
fn turned_pads_and_arcs() {
    // Twice as long as wide, at 45 degrees.
    let d = 0.8 / 2f32.sqrt();
    let long = T::hole((10.0, -10.0), 0.8, 0.4).set(23, 4).on(&[(10.0 - d, -10.0 - d), (10.0 + d, -10.0 + d)]);
    let mut slant = sample();
    slant.push(long);
    let all = read(&[board("", &[], &slant)]);
    let b = all.board.as_ref().unwrap();
    let pad = b.footprints.iter().flat_map(|f| &f.pads).find(|p| p.angle.0 != 0.0).unwrap();
    let copper = same(&pad.copper);
    assert_eq!((copper.shape.clone(), copper.size, pad.angle.0), (PadShape::Oval, pt(3_200_000, 1_600_000), 45.0));
    let arc = b.drawings.iter().find_map(|d| if let ecad_geom::Geometry::Arc(a) = &d.geometry { Some((*a, d.width)) } else { None }).unwrap();
    assert_eq!((arc.0.start, arc.0.end, arc.1), (at(700, 2_000), at(500, 1_800), 200_000));
}

#[test]
fn several_boards() {
    let all = read(&[board("One", &[], &sample()), board("Two", &[1], &sample())]);
    assert_eq!((all.name.as_str(), all.more.len(), all.more[0].name.as_str()), ("One", 1, "Two"));
    assert_eq!(all.more[0].board.as_ref().unwrap().zones.len(), 1);
}

#[test]
fn russian_letters() {
    let mut all = sample();
    let word = [0xcf, 0xeb, 0xe0, 0xf2, 0xe0, b' ', 0xef, 0xe8, 0xf2, 0xe0, 0xed, 0xe8, 0xff];
    all.push(T::words(0, (5.0, -5.0), &word));
    let b = read(&[board("", &[], &all)]).board.unwrap();
    assert_eq!(b.texts[0].text, "Плата питания");
}

#[test]
fn library_part() {
    let mut data = START.to_vec();
    data.extend(things(&sample()[..4]));
    let lib = import_library("own/R0805.LMK", &data).unwrap();
    assert_eq!((lib.board.footprints[0].name.as_str(), lib.board.footprints[0].pads.len()), ("R0805", 2));
    // It is no board, and says what to do with it.
    assert!(import_library("a.lay6", &data).is_none());
    assert!(trouble("R0805.lmk", &data).unwrap().contains("library"));
}

#[test]
fn what_cannot_be_read() {
    let good = file(&[board("", &[1, 3], &sample())]);
    assert!(is_one(&good) && trouble("a.lay6", &good).is_none());
    // Shortened in any place it gives an answer, and no wrong board.
    let end = good.len() - (4 + 3 * 101 + 4 + 9);
    for n in (0..end).step_by(7) {
        assert!(import("a", &good[..n]).is_none(), "{n}");
    }
    assert!(trouble("a.lay6", &good[..end - 1]).unwrap().contains("damaged"));
    let mut old = good.clone();
    old[0] = 5;
    assert!(trouble("a.lay", &old).unwrap().contains("Sprint-Layout 5"));
    // Any wrong byte: no panic.
    for i in (4..end).step_by(3) {
        let mut wrong = good.clone();
        wrong[i] ^= 0xff;
        let _ = import("a", &wrong);
    }
}
