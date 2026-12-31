//! Two and three boards in one case: a main board on posts, one on top of it in its plug, and one beside it with a cable.

mod common;

use common::*;
use ecad_board::Board;
use ecad_compute::Compute;
use ecad_bench::Settings;
use ecad_enclosure::{About, Case, Finding, Fitted, How, Level, Look, Packed, Seat, Setup, Shared, Warm, Works};
use ecad_intent::Intent;
use ecad_product::{By, Cable, End, Link, Member, Product, Whole};
use ecad_roles::Roles;
use ecad_rules::{NoShapes, Rules};
use ecad_together::Body;
use std::sync::Arc;

const LOW: f64 = FLOOR + POST;
/// Between the main board and the one in its plug: the bodies of a usual header and its socket.
const GAP: f64 = 11.04;
const HIGH: f64 = LOW + 1.6 + GAP + 1.6 + 9.0;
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

fn text_of([w, h]: P2, parts: &[String]) -> String {
    let nets: String = (1..=6).map(|i| format!("(net {i} \"N{i}\")")).collect();
    format!(
        "(kicad_pcb (version 20240108) (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) (net 0 \"\") {nets} {} \
         (gr_rect (start 0 0) (end {w} {h}) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\")))",
        parts.concat()
    )
}

fn board_of(size: P2, parts: &[String]) -> Board {
    Board::parse(text_of(size, parts)).unwrap()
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

/// Whether there is room for the board at the side, whether something shuts the way to it, and how much larger the
/// openings are than what goes through.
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

fn setup(change: impl FnOnce(&mut Setup)) -> Setup {
    let mut out = Setup::default();
    change(&mut out);
    out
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
    assert!(!p.findings.iter().any(|f| f.finding.about == About::Opening && f.finding.title.contains("J3")));
}

fn case_at_zero(b: Box_) -> Case {
    case_of(&case(b))
}

/// The seat of a board after somebody moved it.
fn moved(set: &Set, case: &Case, board: usize, by: P3) -> Packed {
    let mut setup = Setup::default();
    let was = set.look(case, &setup);
    was.say_seat(&mut setup, board, was.boards[board].as_ref().unwrap().seat.moved(by));
    set.look(case, &setup)
}

#[test]
fn a_board_that_is_moved_takes_along_what_is_plugged_to_it() {
    let (set, case) = (three(120.0), case_at_zero(RIGHT));
    let was = set.look(&case, &Setup::default());
    let now = moved(&set, &case, 0, [0.0, 3.0, 0.0]);
    let at = |p: &Packed, b: usize| p.boards[b].as_ref().unwrap().seat.origin;
    let went: Vec<f64> = (0..3).map(|b| ((at(&now, b)[1] - at(&was, b)[1]) * 100.0).round() / 100.0).collect();
    assert_eq!(went, [3.0, 3.0, 0.0]);
    let opening = find(&now, About::Opening, "J1 (USB-C)");
    assert_eq!(opening.level, Level::Wrong, "{}", opening.title);
    // It now stands in the back wall, which the look says for the board alone too.
    assert!(now.findings.iter().any(|f| f.board == Some(0) && f.finding.about == About::Clash && f.finding.level == Level::Wrong));
    assert_eq!(find(&now, About::Opening, "J2 (USB-A)").level, Level::Good);
    // The other end moves as well if the board on top is taken.
    let other = moved(&set, &case, 1, [0.0, 3.0, 0.0]);
    assert!((0..3).all(|k| (at(&other, 0)[k] - at(&now, 0)[k]).abs() < 1e-6));
}

#[test]
fn cables_without_room_are_found() {
    let says = |set: &Set, b: Box_, text: &str| find(&set.look(&case_at_zero(b), &Setup::default()), About::Cable, text).clone();
    let short = says(&three(30.0), RIGHT, "too short");
    assert_eq!(short.level, Level::Wrong);
    // From plug to plug it is 31 mm straight, and it has to get out of both of them.
    assert!(short.title.contains("it has 30 mm") && short.help.contains("50 mm"), "{} {}", short.title, short.help);
    assert_eq!(says(&three(80.0), Box_ { wall: true, ..RIGHT }, "no way").level, Level::Wrong);
    assert!(says(&three(9000.0), RIGHT, "fill").level > Level::Note);
}

/// The other board is right over the plug of the cable.
#[test]
fn a_board_over_a_plug_leaves_the_cable_no_room() {
    let (set, case) = (three(120.0), case_at_zero(RIGHT));
    let mut setup = Setup::default();
    let was = set.look(&case, &setup);
    let seat = was.boards[0].as_ref().unwrap().seat;
    // 7.6 mm over the main board, whose plug is 6 mm high.
    was.say_seat(&mut setup, 2, seat.moved([20.0, 0.0, 9.2]));
    let p = set.look(&case, &setup);
    let f = find(&p, About::Cable, "main.J3");
    assert!(f.level == Level::Wrong && f.title.contains("mm are free before it"), "{:?} {}", f.level, f.title);
}

#[test]
fn a_board_in_front_of_a_lamp_is_named() {
    let (set, mut pieces) = (three(120.0), case(RIGHT));
    // The lamp of the main board is seen through the lid.
    let grey = [0.3; 3];
    let end = |v: f64| v + AIR + WALL;
    pieces[1].1 = plate(&slab([-AIR - WALL; 2], [end(SIDE + 25.0), end(40.0)]), &[circle([14.0, 8.0], 3.0)], HIGH, HIGH + WALL, |p, z| [p[0], p[1], z], grey);
    let case = case_of(&pieces);
    let was = set.look(&case, &Setup::default());
    assert_eq!(find(&was, About::Opening, "D1 (lamp) is seen").level, Level::Good);
    let mut setup = Setup::default();
    was.say_seat(&mut setup, 2, was.boards[0].as_ref().unwrap().seat.moved([-17.0, 0.0, 15.0]));
    let p = set.look(&case, &setup);
    let f = find(&p, About::Opening, "is in the way of D1");
    assert!(f.level == Level::Note && f.title.starts_with("side "), "{:?} {}", f.level, f.title);
    // It also hits the board on top, and the product says so.
    assert!(p.findings.iter().any(|f| f.finding.about == About::Boards && f.finding.level == Level::Wrong), "{:#?}", bad(&p));
}

#[test]
fn posts_that_end_below_a_board_are_found() {
    let (set, case) = (three(120.0), case_at_zero(RIGHT));
    let p = moved(&set, &case, 0, [0.0, 0.0, 0.8]);
    let f = find(&p, About::Place, "posts for main");
    assert!(f.level == Level::Wrong && f.title.contains("0.8 mm below"), "{}", f.title);
}

#[test]
fn a_board_that_is_not_in_this_case_is_left_out() {
    let (set, case) = (three(120.0), case_at_zero(RIGHT));
    let said = setup(|s| s.outside = vec!["side".to_owned()]);
    // It is kept beside the product.
    let kept = Setup::parse(&said.write()).unwrap();
    let p = set.look(&case, &kept);
    assert!(p.boards[2].is_none() && p.boards[0].is_some() && p.runs.is_empty());
    assert_eq!(find(&p, About::Place, "side is not in this case").level, Level::Note);
    assert!(!p.findings.iter().any(|f| f.board == Some(2) && f.finding.about != About::Place));
    // What is said goes by the name of a board, and with it.
    let mut setup = setup(|s| (s.outside, s.pads) = (vec!["side".to_owned()], vec!["side.J1".to_owned(), "sidecar.J1".to_owned()]));
    setup.rename("side", "wing");
    assert_eq!((&setup.outside[..], &setup.pads[..]), (&["wing".to_owned()][..], &["wing.J1".to_owned(), "sidecar.J1".to_owned()][..]));
}

#[test]
fn places_that_were_said_are_kept() {
    let (set, case) = (three(120.0), case_at_zero(RIGHT));
    let was = set.look(&case, &Setup::default());
    let mut setup = Setup::default();
    was.say_seat(&mut setup, 2, was.boards[2].as_ref().unwrap().seat.moved([0.0, 0.0, 2.5]));
    let read = Setup::parse(&setup.write()).unwrap();
    let (a, b_) = (set.look(&case, &setup), set.look(&case, &read));
    // It keeps micrometres.
    let far = |b: usize| [&a, &b_].map(|p| p.boards[b].as_ref().unwrap().seat.origin);
    assert!((0..3).all(|i| { let [x, y] = far(i); (0..3).all(|k| (x[k] - y[k]).abs() < 1e-3) }));
    assert_eq!((a.boards[2].as_ref().unwrap().how, a.boards[0].as_ref().unwrap().how), (How::Told, How::Holes(4, 4)));
}

/// One board alone gives the same as before: what is found, the place, and each number of the warmth.
#[test]
fn a_product_of_one_board_is_the_board_alone() {
    for off in [0.0, 1.5] {
        let mut all = openings();
        all[0].at[0] += off;
        let case = case_of(&turned(bodies(&all, 0.4), [12.0, 7.0, -3.0]));
        let device = Device::new(board());
        let fitted = device.fitted();
        let setup = Setup::default();
        let look = Look::new(case.clone(), &fitted, &setup).unwrap();
        let set = Set::new(vec![("only", board())], Vec::new());
        let p = set.look(&case, &setup);
        let put = p.boards[0].as_ref().unwrap();
        assert_eq!((put.seat, put.how, put.is_sure), (look.found.seat, look.found.how, look.found.is_sure));
        let mut own: Vec<Finding> = p.findings.iter().map(|f| f.finding.clone()).collect();
        let mut alone = look.findings.clone();
        let key = |f: &Finding| (std::cmp::Reverse(f.level), f.title.clone());
        own.sort_by_key(key);
        alone.sort_by_key(key);
        assert_eq!(own, alone);
        assert_eq!(p.meetings[0], look.meetings);

        let Some(part) = device.board.footprints.iter().position(|f| f.reference() == "SW1") else { panic!() };
        let settings = Settings { heat: vec![(part as u32, 1.5)], ..Settings::default() };
        let setup = Setup::default();
        let intent = intent(&device.board, &device.roles);
        let warm = Warm::of(&look, &fitted, &setup, &intent, settings.clone()).unwrap();
        let whole = Whole::new(&set.product, set.members.clone());
        let mine = set.fitted();
        let shared = Shared::new(&p, &whole, &[Some(Works { fitted: mine[0].as_ref().unwrap(), intent: &intent, settings })], &setup).unwrap();
        let one = shared.boards[0].as_ref().unwrap();
        assert_eq!((one.watts, &one.parts, one.board, one.around.air, one.around.touch), (warm.watts, &warm.parts, warm.board, warm.around.air, warm.around.touch));
        assert_eq!((shared.says(), shared.findings()), (warm.says(), warm.findings()));
    }
}

fn intent(board: &Board, roles: &Roles) -> Intent {
    Intent::of(board, roles, &Rules::load(board, &NoShapes))
}

fn warm(set: &Set, p: &Packed, settings: Vec<Settings>, setup: &Setup) -> Shared {
    let whole = Whole::new(&set.product, set.members.clone());
    let fitted = set.fitted();
    let intents: Vec<Intent> = set.bodies.iter().zip(&set.roles).map(|(b, r)| intent(&b.as_ref().unwrap().board, r)).collect();
    let works: Vec<Option<Works>> = fitted.iter().zip(&intents).zip(settings).map(|((f, intent), settings)| f.as_ref().map(|fitted| Works { fitted, intent, settings })).collect();
    let start = std::time::Instant::now();
    let out = Shared::new(p, &whole, &works, setup).unwrap();
    println!("warmth of {} boards: {:.1?}", works.len(), start.elapsed());
    out
}

/// Main board with a plug for power, and the resistor on the board on top takes 0.5 W out of its header.
fn powered(ohms: &str) -> Set {
    let named = |b: String| b.replace("\"N1\"", "\"+5V\"").replace("\"N2\"", "\"GND\"");
    let resistor = |name: &str, value: &str, at: P2| {
        let pad = |n: usize, x: f64| format!("(pad \"{n}\" smd rect (at {x} 0) (size 1.2 2.5) (layers \"F.Cu\") (net {n} \"N{n}\") (pintype \"passive\"))");
        part("Resistor_SMD:R_2512_6332Metric", name, at, 0.0, "F", [-3.2, -1.6, 3.2, 1.6], 0.6, &format!("{}{} (property \"Value\" \"{value}\" (at 0 0) (layer \"F.Fab\"))", pad(1, -3.0), pad(2, 3.0)))
    };
    let jack = part("Connector_BarrelJack:BarrelJack", "J1", [8.0, 20.0], 0.0, "F", [-5.0, -4.0, 5.0, 4.0], 8.0, "(property \"Value\" \"5V\" (at 0 0) (layer \"F.Fab\")) (pad \"1\" smd rect (at -3 0) (size 1.2 2.5) (layers \"F.Cu\") (net 1 \"N1\") (pintype \"passive\")) (pad \"2\" smd rect (at 3 0) (size 1.2 2.5) (layers \"F.Cu\") (net 2 \"N2\") (pintype \"passive\"))");
    let holes: Vec<String> = [[3.5, 3.5], [56.5, 3.5], [56.5, 36.5], [6.5, 36.5]].map(hole).to_vec();
    let main = [holes, vec![jack, stack("J2", "PinHeader", [30.0, 12.0]), resistor("R1", "470", [44.0, 30.0])]].concat();
    let top = vec![stack("J1", "PinSocket", [12.0, 7.0]), resistor("R1", ohms, [12.0, 17.0])];
    let read = |size: P2, parts: &[String]| Board::parse(named(text_of(size, parts))).unwrap();
    Set::new(vec![("main", read([60.0, 40.0], &main)), ("top", read([24.0, 20.0], &top))], vec![link("main.J2", "top.J1", By::Plugged)])
}

/// Two boards in one case: openings, what is in the way, and warmth from one to the other.
#[test]
fn a_board_warms_the_other_and_feeds_it() {
    let set = powered("47");
    let small = Box_ { is_wide: false, ..RIGHT };
    let case = case_at_zero(small);
    let p = set.look(&case, &Setup::default());
    assert_eq!(p.boards[1].as_ref().unwrap().how, How::Plugged);
    let s = warm(&set, &p, vec![Settings::default(); 2], &Setup::default());
    let [main, top] = [0, 1].map(|b| s.boards[b].as_ref().unwrap());
    println!("{:?}\nmain {} W {:?} {:?}, top {} W {:?} {:?}, air {} and {}", s.feeds, main.watts, main.board, main.parts, top.watts, top.board, top.parts, main.around.air, top.around.air);
    assert_eq!(s.feeds.len(), 1);
    let f = &s.feeds[0];
    assert_eq!((f.from, f.to, f.name.as_str()), (0, 1, "+5V"));
    // 5 V over 47 Ω.
    assert!((f.volts - 5.0).abs() < 0.1 && (f.amps - 0.106).abs() < 0.003, "{f:?}");
    assert!((top.watts - 0.53).abs() < 0.03 && main.watts < 0.1, "{} {}", top.watts, main.watts);
    assert!((top.others - main.watts).abs() < 0.02 * top.watts);
    // Both boards tell of the same air, and all that is made goes out.
    assert!((main.around.air - top.around.air).abs() < 0.12 * (top.around.air - top.outside), "{} {}", main.around.air, top.around.air);
    for w in [main, top] {
        assert!(((w.around.by_air + w.around.by_walls) / s.watts - 1.0).abs() < 0.03, "{} + {} of {}", w.around.by_air, w.around.by_walls, s.watts);
    }
    // The main board makes next to nothing by itself, but gets warmer from the one on top of it.
    let alone = warm(&powered("1M"), &p, vec![Settings::default(); 2], &Setup::default());
    let was = alone.boards[0].as_ref().unwrap();
    assert!(main.board[1] > was.board[1] + 2.0, "{} {}", main.board[1], was.board[1]);
}

/// Two boards that lie flat over each other in a case so thin that its edges don't matter, and only the lower one is
/// warm: all of it can be written down.
#[test]
fn two_flat_boards_as_by_hand() {
    const WIDE: f64 = 150.0;
    const GAP: f64 = 3.0;
    const THICK: f64 = 2.0;
    const WIND: f64 = 5.0;
    let watts = 5.0;
    // Its pad is as large as the board, so that all of it is equally warm.
    let pad = "(pad \"1\" smd rect (at 0 0) (size 148 148) (layers \"F.Cu\") (net 1 \"N1\"))";
    let part = part("Own:Plate", "U1", [75.0, 75.0], 0.0, "F", [-74.0, -74.0, 74.0, 74.0], 0.1, pad);
    let bare = || board_of([WIDE, WIDE], std::slice::from_ref(&part));
    let set = Set::new(vec![("low", bare()), ("high", bare())], Vec::new());
    let (x, z) = (WIDE / 2.0 + 1.0, 1.5 * GAP + 1.6);
    let lies = |p: P2, z: f64| [p[0], p[1], z];
    let grey = [0.3; 3];
    let side = |a: f64| slab([-a, -z], [a, z]);
    let o = x + THICK;
    let case = case_of(&[
        ("floor", plate(&slab([-o, -o], [o, o]), &[], -z - THICK, -z, lies, grey)),
        ("lid", plate(&slab([-o, -o], [o, o]), &[], z, z + THICK, lies, grey)),
        ("left", plate(&side(o), &[], -o, -x, |p, x| [x, p[0], p[1]], grey)),
        ("right", plate(&side(o), &[], x, o, |p, x| [x, p[0], p[1]], grey)),
        ("front", plate(&side(x), &[], -o, -x, |p, y| [p[0], y, p[1]], grey)),
        ("back", plate(&side(x), &[], x, o, |p, y| [p[0], y, p[1]], grey)),
    ]);
    let seat = |z: f64| Seat { axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], origin: [0.0, 0.0, z] };
    let far = GAP / 2.0 + 0.8;
    let mut setup = setup(|s| (s.boards, s.on_table) = (vec![("low".to_owned(), seat(-far)), ("high".to_owned(), seat(far))], false));
    setup.say_made_of("", "plastic");
    let p = set.look(&case, &setup);
    let own = |watts: f64| Settings { heat: if watts > 0.0 { vec![(0, watts)] } else { Vec::new() }, around: 20.0, wind: WIND, ..Settings::default() };
    let s = warm(&set, &p, vec![own(watts), own(0.0)], &setup);
    let [low, high] = [0, 1].map(|b| s.boards[b].as_ref().unwrap());
    let area = WIDE * WIDE * 1e-6;
    let (wide, tall) = (2.0 * o * 1e-3, 2.0 * (z + THICK) * 1e-3);
    let outside = wide * wide + 2.0 * wide * tall;
    let k = |c: f64| c + 273.15;
    let glow = |a: f64, b: f64| 5.67e-8 * (k(a).powi(2) + k(b).powi(2)) * (k(a) + k(b));
    let gap = |a: f64, b: f64| 1.0 / area / (0.0272 / (GAP * 1e-3) + glow(a, b) / (2.0 / 0.9 - 1.0));
    let wall = THICK * 1e-3 / 0.2 / area;
    // The wind takes what a plate along it gives, and the case glows as well.
    let film = |out: f64| 1.0 / outside / (3.9 * (WIND / wide).sqrt() + 0.9 * glow(out, 20.0));
    // Floor, lower board, upper board and lid. The walls count at their inner sides.
    let [mut floor, mut lower, mut upper, mut lid] = [30.0, 60.0, 50.0, 25.0];
    for _ in 0..500 {
        let down = gap(lower, floor) + wall + film(floor);
        let up = gap(lower, upper) + 1.6e-3 / 0.3 / area + gap(upper, lid) + wall + film(lid);
        let (goes_down, goes_up) = (watts * up / (up + down), watts * down / (up + down));
        let mix = |was: f64, is: f64| 0.5 * (was + is);
        (floor, lid) = (mix(floor, 20.0 + goes_down * (wall + film(floor))), mix(lid, 20.0 + goes_up * (wall + film(lid))));
        (lower, upper) = (mix(lower, floor + goes_down * gap(lower, floor)), mix(upper, lid + goes_up * gap(upper, lid)));
    }
    println!("by hand {lower:.1} and {upper:.1} °C, found {:?} and {:?}", low.board, high.board);
    for (name, found, hand) in [("lower", low.board[1], lower), ("upper", high.board[1], upper)] {
        assert!(((found - 20.0) / (hand - 20.0) - 1.0).abs() < 0.1, "{name}: {found} °C, by hand {hand} °C");
    }
}
