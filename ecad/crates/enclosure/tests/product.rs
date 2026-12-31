//! Two and three boards in one case: a main board on posts, one on top of it in its plug, and one beside it with a cable.

mod common;

use common::*;
use ecad_board::Board;
use ecad_compute::Compute;
use ecad_enclosure::{About, Case, Finding, Fitted, How, Level, Packed, Setup};
use ecad_product::{By, Cable, End, Link, Member, Product, Whole};
use ecad_roles::Roles;
use ecad_together::Body;
use std::sync::Arc;

const LOW: f64 = FLOOR + POST;
/// Between the main board and the one in its plug: the bodies of a usual header and its socket.
const GAP: f64 = 11.04;
const HIGH: f64 = LOW + 1.6 + GAP + 1.6 + 6.0;
/// Where the board at the side begins.
const SIDE: f64 = 66.0;

fn part(lib: &str, name: &str, at: P2, turn: f64, side: &str, body: [f64; 4], high: f64, pads: &str) -> String {
    format!(
        "(footprint \"{lib}\" (layer \"{side}.Cu\") (at {} {} {turn}) (property \"Reference\" \"{name}\" (at 0 0) (layer \"{side}.Fab\")) \
         (property \"Height\" \"{high} mm\" (at 0 0) (layer \"{side}.Fab\")) \
         (fp_rect (start {} {}) (end {} {}) (stroke (width 0.1) (type solid)) (fill no) (layer \"{side}.Fab\")) {pads})",
        at[0], at[1], body[0], body[1], body[2], body[3]
    )
}

fn hole(at: P2) -> String {
    format!(
        "(footprint \"MountingHole:MountingHole_3.2mm_M3\" (layer \"F.Cu\") (at {} {}) (property \"Reference\" \"H{}\" (at 0 0) (layer \"F.Fab\")) \
         (pad \"\" np_thru_hole circle (at 0 0) (size 3.2 3.2) (drill 3.2) (layers \"*.Cu\" \"*.Mask\")))",
        at[0],
        at[1],
        (at[0] * 100.0 + at[1]) as i32
    )
}

/// A header or its socket with two rows of three pins, as KiCad draws them.
fn stack(name: &str, kind: &str, at: P2) -> String {
    let across = if kind == "PinHeader" { 2.54 } else { -2.54 };
    let pads: String = (0..6).map(|i| format!("(pad \"{}\" thru_hole circle (at {} {}) (size 1.7 1.7) (drill 1) (layers \"*.Cu\") (net {} \"N{0}\"))", i + 1, across * f64::from(i % 2), 2.54 * f64::from(i / 2), i + 1)).collect();
    let (left, right) = (across.min(0.0) - 1.27, across.max(0.0) + 1.27);
    part(&format!("Connector_{kind}_2.54mm:{kind}_2x03_P2.54mm_Vertical"), name, at, 0.0, "F", [left, -1.27, right, 6.35], if kind == "PinHeader" { 8.54 } else { 8.5 }, &pads)
}

/// A plug for a cable with four pins that opens upwards.
fn cabled(name: &str, at: P2) -> String {
    let pads: String = (0..4).map(|i| format!("(pad \"{}\" thru_hole circle (at {} 0) (size 1.2 1.2) (drill 0.7) (layers \"*.Cu\") (net {} \"N{0}\"))", i + 1, 2 * i, i + 1)).collect();
    part("Connector_JST:JST_PH_B4B-PH-K_1x04_P2.00mm_Vertical", name, at, 0.0, "F", [-1.95, -1.7, 7.95, 2.8], 6.0, &pads)
}

/// A socket at the edge of its board, which it opens over.
fn edge(lib: &str, name: &str, at: P2, turn: f64, [wide, deep, high]: P3) -> String {
    let pads = format!("(pad \"1\" smd rect (at -1 {0} {turn}) (size 1 1) (layers \"F.Cu\") (net 1 \"N1\")) (pad \"2\" smd rect (at 1 {0} {turn}) (size 1 1) (layers \"F.Cu\") (net 2 \"N2\"))", 0.6 - deep);
    part(lib, name, at, turn, "F", [-wide / 2.0, -deep, wide / 2.0, 0.0], high, &pads)
}

fn two(lib: &str, name: &str, at: P2, side: &str, [wide, deep, high]: P3) -> String {
    let pads = format!("(pad \"1\" smd rect (at -1 0) (size 1 1) (layers \"{side}.Cu\") (net 1 \"N1\")) (pad \"2\" smd rect (at 1 0) (size 1 1) (layers \"{side}.Cu\") (net 2 \"N2\"))");
    part(lib, name, at, 0.0, side, [-wide / 2.0, -deep / 2.0, wide / 2.0, deep / 2.0], high, &pads)
}

fn board_of([w, h]: P2, parts: &[String]) -> Board {
    let nets: String = (1..=6).map(|i| format!("(net {i} \"N{i}\")")).collect();
    Board::parse(format!(
        "(kicad_pcb (version 20240108) (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) (net 0 \"\") {nets} {} \
         (gr_rect (start 0 0) (end {w} {h}) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\")))",
        parts.concat()
    ))
    .unwrap()
}

/// `y` runs down on boards and up in the case, so 40 - y is where something is in the case.
fn main_board() -> Board {
    let holes = [[3.5, 3.5], [56.5, 3.5], [56.5, 36.5], [6.5, 36.5]].map(hole);
    let mut all = holes.to_vec();
    all.extend([
        edge("Own:USB_C_Receptacle_Horizontal", "J1", [0.0, 20.0], -90.0, [8.94, 7.3, 3.2]),
        stack("J2", "PinHeader", [30.0, 12.0]),
        cabled("J3", [44.0, 30.0]),
        two("LED_SMD:LED_Own", "D1", [14.0, 32.0], "F", [2.0, 1.25, 0.8]),
    ]);
    board_of([60.0, 40.0], &all)
}

fn top_board() -> Board {
    board_of([24.0, 20.0], &[stack("J1", "PinSocket", [12.0, 7.0]), two("LED_SMD:LED_Own", "D1", [4.0, 4.0], "B", [2.0, 1.25, 0.8])])
}

fn side_board() -> Board {
    let holes = [[3.5, 3.5], [21.5, 3.5], [21.5, 36.5]].map(hole);
    let mut all = holes.to_vec();
    all.extend([cabled("J1", [9.0, 30.0]), edge("Own:USB_A_Horizontal", "J2", [25.0, 20.0], 90.0, [13.1, 14.0, 5.7])]);
    board_of([25.0, 40.0], &all)
}

/// How far the posts of the board at the side are too short, whether something shuts the way between the boards, and
/// how large the openings are.
#[derive(Clone, Copy)]
struct Box_ {
    is_wide: bool,
    wall: bool,
    room: f64,
}

/// A closed box with posts for the boards and openings for their plugs.
fn case(b: Box_) -> Vec<(&'static str, ecad_solid::Solid)> {
    let wide = if b.is_wide { SIDE + 25.0 } else { 60.0 };
    let (low, x, y) = (-AIR - WALL, wide + AIR + WALL, 40.0 + AIR + WALL);
    let grey = [0.3; 3];
    let flat = |p: P2, z: f64| [p[0], p[1], z];
    let top = LOW + 1.6;
    let opening = |at: P2, size: P2, round: f64| Hole { at, size: size.map(|v| v + 2.0 * b.room), round: round + b.room };
    let usb = opening([20.0, top + 1.6], [12.35, 6.5], 2.6);
    let other = opening([20.0, top + 2.85], [16.0, 8.0], 1.5);
    let right: Vec<Hole> = if b.is_wide { vec![other] } else { vec![] };
    // The lamp on the board on top looks through the lid: 18 mm to the right of its left edge, if one looks at it from behind.
    let mut out = vec![
        ("floor", plate(&slab([low, low], [x, y]), &[], 0.0, FLOOR, flat, grey)),
        ("lid", plate(&slab([low, low], [x, y]), &[], HIGH, HIGH + WALL, flat, grey)),
        ("left wall", plate(&slab([low, FLOOR], [y, HIGH]), &[usb], low, -AIR, |p, x| [x, p[0], p[1]], grey)),
        ("right wall", plate(&slab([low, FLOOR], [y, HIGH]), &right, wide + AIR, x, |p, x| [x, p[0], p[1]], grey)),
        ("front wall", plate(&slab([-AIR, FLOOR], [wide + AIR, HIGH]), &[], low, -AIR, |p, y| [p[0], y, p[1]], grey)),
        ("back wall", plate(&slab([-AIR, FLOOR], [wide + AIR, HIGH]), &[], y - WALL, y, |p, y| [p[0], y, p[1]], grey)),
    ];
    let mut posts: Vec<P2> = [[3.5, 36.5], [56.5, 36.5], [56.5, 3.5], [6.5, 3.5]].to_vec();
    if b.is_wide {
        posts.extend([[3.5, 36.5], [21.5, 36.5], [21.5, 3.5]].map(|p| [p[0] + SIDE, p[1]]));
    }
    out.extend(posts.into_iter().map(|p| ("post", plate(&circle(p, 6.0), &[circle(p, 2.6)], FLOOR - 0.01, LOW, flat, grey))));
    if b.wall {
        out.push(("wall between", block([62.0, -AIR, FLOOR], [64.0, 40.0 + AIR, HIGH])));
    }
    out
}

struct Set {
    product: Product,
    members: Vec<Option<Arc<Member>>>,
    bodies: Vec<Option<Arc<Body>>>,
    roles: Vec<Roles>,
}

impl Set {
    fn new(boards: Vec<(&str, Board)>, links: Vec<Link>) -> Set {
        let mut product = Product::new("test");
        for (name, _) in &boards {
            product.add("/x/t.ecad_product".as_ref(), format!("/x/{name}.kicad_pro").as_ref(), None);
        }
        product.links = links;
        let members = boards.iter().map(|b| Some(Arc::new(Member::new(None, Some(&b.1))))).collect();
        let roles = boards.iter().map(|b| Roles::of(&b.1)).collect();
        let compute = Compute::new(Default::default());
        let bodies = boards.into_iter().map(|b| Some(Arc::new(Body::new(Arc::new(b.1), None, &compute)))).collect();
        Set { product, members, bodies, roles }
    }

    fn fitted(&self) -> Vec<Option<Fitted<'_>>> {
        self.bodies.iter().zip(&self.roles).map(|(b, r)| b.as_ref().map(|b| Fitted::new(&b.board, r, &b.space, &b.shelf))).collect()
    }

    fn look(&self, case: &Case, setup: &Setup) -> Packed {
        let whole = Whole::new(&self.product, self.members.clone());
        let start = std::time::Instant::now();
        let out = Packed::new(case.clone(), &whole, &self.bodies, &self.fitted(), setup).unwrap();
        println!("{:.1?}", start.elapsed());
        out
    }
}

fn link(a: &str, b: &str, by: By) -> Link {
    Link::new(End::parse(a).unwrap(), End::parse(b).unwrap(), by)
}

fn cable(length_mm: f64) -> By {
    By::Cable(Cable { length_mm, wire_mm2: Some(0.14) })
}

fn three(length_mm: f64) -> Set {
    let boards = vec![("main", main_board()), ("top", top_board()), ("side", side_board())];
    Set::new(boards, vec![link("main.J2", "top.J1", By::Plugged), link("main.J3", "side.J1", cable(length_mm))])
}

fn bad(p: &Packed) -> Vec<String> {
    let of = |f: &&ecad_enclosure::Told| f.finding.level > Level::Note;
    p.findings.iter().filter(of).map(|f| format!("{:?} {}: {}", f.finding.level, f.board.map_or("-", |b| &p.name[b]), f.finding.title)).collect()
}

fn find<'a>(p: &'a Packed, about: About, text: &str) -> &'a Finding {
    let all = || p.findings.iter().map(|f| &f.finding);
    all().find(|f| f.about == about && f.title.contains(text)).unwrap_or_else(|| panic!("{text}: {:#?}", all().map(|f| &f.title).collect::<Vec<_>>()))
}

const RIGHT: Box_ = Box_ { is_wide: true, wall: false, room: 0.4 };

#[test]
fn three_boards_find_their_places() {
    let set = three(80.0);
    let case = case_of(&turned(case(RIGHT), [30.0, -10.0, 5.0]));
    let p = set.look(&case, &Setup::default());
    p.findings.iter().for_each(|f| println!("{:?} {:?} {:?} {}", f.board, f.finding.about, f.finding.level, f.finding.title));
    let put: Vec<_> = p.boards.iter().map(|b| b.as_ref().unwrap()).collect();
    assert_eq!((put[0].how, put[1].how, put[2].how), (How::Holes(4, 4), How::Plugged, How::Holes(3, 3)));
    assert!(put.iter().all(|p| p.is_sure));
    // The middle of each board, turned as the case is.
    let want = |x: f64, y: f64, z: f64| [-y + 30.0, x - 10.0, z + 5.0];
    let near = |a: P3, b: P3| (0..3).all(|k| (a[k] - b[k]).abs() < 0.03);
    assert!(near(put[0].seat.origin, want(30.0, 20.0, LOW + 0.8)), "{:?}", put[0].seat);
    assert!(near(put[2].seat.origin, want(SIDE + 12.5, 20.0, LOW + 0.8)), "{:?}", put[2].seat);
    assert!((put[1].seat.origin[2] - (LOW + 1.6 + GAP + 0.8 + 5.0)).abs() < 0.03, "{:?}", put[1].seat);
    assert_eq!(bad(&p), [""; 0]);
    assert!(find(&p, About::Opening, "J1 (USB-C)").level == Level::Good);
    assert!(find(&p, About::Opening, "J2 (USB-A)").level == Level::Good);
    assert!(find(&p, About::Cable, "has room").level == Level::Good);
    // Plugs that go from board to board want no opening.
    assert!(!p.findings.iter().any(|f| f.finding.title.contains("J3")));
}
