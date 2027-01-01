//! Two and three boards in one case: a main board on posts, one on top of it in its plug, and one beside it with a cable.

mod common;

use common::set::*;
use common::*;
use ecad_board::Board;
use ecad_compute::Compute;
use ecad_bench::Settings;
use ecad_enclosure::{About, Case, Finding, Fitted, How, Level, Look, Packed, Seat, Setup, Shared, Warm, Works};
use ecad_intent::Intent;
use ecad_product::{By, Link, Member, Product, Whole};
use ecad_roles::Roles;
use ecad_rules::{NoShapes, Rules};
use ecad_together::Body;
use std::sync::Arc;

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

fn three(length_mm: f64) -> Set {
    let boards = vec![("main", main_board()), ("top", top_board()), ("side", side_board())];
    Set::new(boards, links(length_mm))
}

fn setup(change: impl FnOnce(&mut Setup)) -> Setup {
    let mut out = Setup::default();
    change(&mut out);
    out
}

fn bad(p: &Packed) -> Vec<String> {
    let of = |f: &&ecad_enclosure::Told| f.finding.level > Level::Note;
    p.findings.iter().filter(of).map(|f| format!("{:?} {}: {}", f.finding.level, f.board.map_or("-", |b| &p.name[b]), f.finding.title.english())).collect()
}

fn find<'a>(p: &'a Packed, about: About, text: &str) -> &'a Finding {
    let all = || p.findings.iter().map(|f| &f.finding);
    all().find(|f| f.about == about && f.title.contains(text)).unwrap_or_else(|| panic!("{text}: {:#?}", all().map(|f| &f.title).collect::<Vec<_>>()))
}


#[test]
fn three_boards_find_their_places() {
    let set = three(80.0);
    let case = case_of(&turned(case(RIGHT), [30.0, -10.0, 5.0]));
    let p = set.look(&case, &Setup::default());
    p.findings.iter().for_each(|f| println!("{:?} {:?} {:?} {}", f.board, f.finding.about, f.finding.level, f.finding.title.english()));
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
    assert_eq!(opening.level, Level::Wrong, "{}", opening.title.english());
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
    assert!(short.title.contains("it has 30 mm") && short.help.contains("50 mm"), "{} {}", short.title.english(), short.help.english());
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
    assert!(f.level == Level::Wrong && f.title.contains("mm are free before it"), "{:?} {}", f.level, f.title.english());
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
    assert!(f.level == Level::Note && f.title.starts_with("side "), "{:?} {}", f.level, f.title.english());
    // Where it is now its own plug has no opening.
    assert!(p.findings.iter().any(|f| f.board == Some(2) && f.finding.level == Level::Wrong && f.finding.title.contains("closed in front of J2")), "{:#?}", bad(&p));
}

#[test]
fn posts_that_end_below_a_board_are_found() {
    let (set, case) = (three(120.0), case_at_zero(RIGHT));
    let p = moved(&set, &case, 0, [0.0, 0.0, 0.8]);
    let f = find(&p, About::Place, "posts for main");
    assert!(f.level == Level::Wrong && f.title.contains("0.8 mm below"), "{}", f.title.english());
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
    let jack = part("Connector_BarrelJack:BarrelJack", "J1", [8.0, 20.0], 0.0, "F", [-5.0, -4.0, 5.0, 4.0], 8.0, "(property \"Value\" \"5V\" (at 0 0) (layer \"F.Fab\")) (pad \"1\" smd rect (at -3 0) (size 1.2 2.5) (layers \"F.Cu\") (net 1 \"N1\") (pintype \"passive\")) (pad \"2\" smd rect (at 3 0) (size 1.2 2.5) (layers \"F.Cu\") (net 2 \"N2\") (pintype \"passive\"))");
    let holes: Vec<String> = [[3.5, 3.5], [56.5, 3.5], [56.5, 36.5], [6.5, 36.5]].map(hole).to_vec();
    let main = [holes, vec![jack, stack("J2", "PinHeader", [30.0, 12.0]), resistor("R1", "470", [44.0, 30.0])]].concat();
    let top = vec![stack("J1", "PinSocket", [12.0, 7.0]), resistor("R1", ohms, [12.0, 17.0])];
    let read = |size: P2, parts: &[String]| Board::parse(fed(&text_of(size, parts))).unwrap();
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
    // Half a watt is too much for a board of 24 × 20 mm, and only that one is named.
    assert!(s.hot.iter().all(|f| f.board == Some(1)) && s.hot.len() == 1, "{:#?}", s.hot);
    assert!(s.all_findings().iter().any(|f| f.board == Some(1) && f.finding.title.starts_with("top itself")));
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
