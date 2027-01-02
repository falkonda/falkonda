//! Cases on the real kernel: whole, printable, and every opening where its plug is.
use app_case::{Fit, Level, Set, start};
use app_doc::case::{Board, Case, Kind, Look, Mouth, Peg, Thing, Way};
use app_doc::steps::{Does, Head, Hole, On, Spot};
use app_doc::{Part, Values};
use app_engine::{Built, Engine, Is, Order};
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::Kernel;
mod common;

fn part(no: u32, id: &str, x: f64, y: f64, w: f64, d: f64, h: f64) -> Thing { Thing { no, id: id.into(), name: "Part".into(), above: Some([x - w / 2.0, y - d / 2.0, x + w / 2.0, y + d / 2.0, h]), ..Thing::default() } }
fn board() -> Board {
    let mut usb = part(5, "J1", -15.0, -23.925, 8.94, 7.35, 3.26);
    (usb.name, usb.kind) = ("USB-C".into(), Kind::Plug);
    usb.mouth = Some(Mouth { look: Look::Front, at: -15.0, up: 1.63, over: 0.6, nose: [8.25, 2.4, 1.2], grip: Some([12.35, 6.5, 2.6]), reach: 0.5 });
    let mut wires = part(6, "J4", 32.0, -9.0, 8.0, 10.16, 10.0);
    (wires.name, wires.kind) = ("Screw terminal".into(), Kind::Plug);
    wires.mouth = Some(Mouth { look: Look::Right, at: -9.0, up: 3.7, over: 0.0, nose: [8.9, 5.0, 0.8], ..Mouth::default() });
    wires.turn = vec![[31.7, -11.54], [31.7, -6.46]];
    let mut light = part(8, "D1", -18.8, -15.6, 2.0, 1.25, 0.8);
    light.kind = Kind::Light;
    let mut button = part(9, "S1", -25.5, -10.8, 6.0, 6.0, 5.0);
    button.kind = Kind::Button;
    let pegs = [(-32.0, -23.0), (32.0, -23.0), (32.0, 23.0), (-32.0, 23.0)].iter().enumerate().map(|(i, p)| Peg { no: i as u32 + 1, id: format!("H{}", i + 1), x: p.0, y: p.1, d: 3.2 }).collect();
    Board { name: "Robot controller".into(), w: 72.0, d: 54.0, t: 1.6, r: 3.0, pegs, things: vec![usb, wires, part(7, "C1", 19.5, -6.0, 10.0, 10.0, 16.0), light, button], ..Board::default() }
}
fn build(e: &Engine, c: &Case) -> (Built, Fit) {
    let mut p = Part::new("case");
    p.add(Does::Case(c.clone()));
    let b = e.build(&p, &Order::default()).unwrap();
    assert_eq!(b.steps[0].is, Is::Fine);
    for s in &b.bodies { let q = Occt.check(&s.body).unwrap(); assert!(q.is_empty(), "{:?}: {q:?}", s.id); }
    (b, Fit::of(&c.board, &Set::of(c, &Values::default()).unwrap()))
}
fn volume(b: &Built, i: usize) -> f64 { b.bodies[i].body.mass().unwrap().volume }
fn solid(b: &Built, i: usize, x: f64, y: f64, z: f64) -> bool { Occt.contains(&b.bodies[i].body, Vec3::new(x, y, z)).unwrap() }

#[test]
fn a_case_comes_out_in_pieces_that_fit() {
    let c = start(board());
    let (b, m) = build(&Engine::default(), &c);
    assert_eq!(b.bodies.len(), 3);
    let [x, y, z] = m.size();
    let (tub, lid) = (b.bodies[0].body.bounds().unwrap(), b.bodies[1].body.bounds().unwrap());
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-3, "{a} instead of {b}");
    near(tub.max.x - tub.min.x, x); near(tub.max.y - tub.min.y, y); near(tub.min.z, 0.0); near(tub.max.z, m.rim); near(lid.max.z, z); near(lid.min.z, m.air());
    // the USB socket looks through the front wall, the terminal through the right one; beside them is wall
    let up = m.top + 1.63;
    assert!(!solid(&b, 0, -15.0, -m.yo + 0.3, up) && !solid(&b, 0, -15.0, -m.yi - 0.1, up) && solid(&b, 0, 15.0, -m.yo + 0.3, up));
    assert!(!solid(&b, 0, m.xo - 0.3, -9.0, m.top + 3.7) && solid(&b, 0, m.xo - 0.3, 9.0, m.top + 3.7));
    // the posts carry the board and take the screws, which go through the lid
    let p = &m.posts[0];
    assert!(solid(&b, 0, p.x + p.r - 0.3, p.y, m.under - 0.3) && !solid(&b, 0, p.x, p.y, m.under - 0.3) && !solid(&b, 1, p.x, p.y, m.out - 0.3) && !solid(&b, 1, p.x, p.y, m.air() + 0.3) && solid(&b, 1, p.x + p.over.unwrap() - 0.3, p.y, m.air() + 0.3));
    assert!(!solid(&b, 1, -18.8, -15.6, m.out - 0.3) && !solid(&b, 1, 31.7, -6.46, m.out - 0.3));
    // no two pieces are in the same place
    for (i, j) in [(0, 1), (0, 2), (1, 2)] { let q = Occt.boolean(&kern_script::kernel::Ctx::new(0, Default::default()), kern_script::kernel::BoolOp::Intersection, &[&b.bodies[i].body], &[&b.bodies[j].body]).unwrap(); assert!(q.is_empty(), "{i} and {j} overlap"); }
}

/// The language has no case, so the script takes its pieces along as finished shapes, and work on them goes on.
#[test]
fn a_case_goes_into_the_script() {
    let e = Engine::default();
    let mut p = Part::new("case");
    p.add(Does::Case(start(board())));
    let b = e.build(&p, &Order::default()).unwrap();
    assert_eq!(common::said(&e, &p, &b).files.len(), 1);
    // a hole through the wall at the back
    let back = *b.bodies[0].faces.iter().max_by(|x, y| x.near[1].total_cmp(&y.near[1])).unwrap();
    p.add(Does::Hole(Hole { on: On::Face(back), spots: vec![Spot { x: 6.0.into(), y: 0.0.into() }], fit: app_doc::steps::Fit::Plain, head: Head::None, d: 3.0.into(), ..Default::default() }));
    let b = e.build(&p, &Order::default()).unwrap();
    assert_eq!(b.steps[1].is, Is::Fine);
    common::said(&e, &p, &b);
}

#[test]
fn faces_keep_their_names_when_the_board_changes() {
    let (e, mut c) = (Engine::default(), start(board()));
    let names = |b: &Built| b.bodies[0].faces.iter().map(|f| (f.copy, f.side)).collect::<std::collections::BTreeSet<_>>();
    let was = names(&build(&e, &c).0);
    assert_eq!(was.len(), build(&e, &c).0.bodies[0].faces.len(), "two faces have the same name");
    let mut b = board();
    b.things[0].mouth.as_mut().unwrap().at = -10.0;
    b.things[2].above.as_mut().unwrap()[4] = 22.0;
    c.board = b.into();
    assert_eq!(names(&build(&e, &c).0), was);
}

#[test]
fn it_holds_for_other_numbers_and_boards() {
    let e = Engine::default();
    let base = start(board());
    let mut last = 0.0;
    for (wall, corner, gap) in [(0.8, 0.5, 0.5), (2.0, 4.0, 1.0), (3.0, 9.0, 3.0), (5.0, 2.0, 1.0)] {
        let c = Case { wall: wall.into(), corner: corner.into(), gap: gap.into(), ..base.clone() };
        let (b, _) = build(&e, &c);
        assert!(volume(&b, 0) > last, "thicker walls need more plastic");
        last = volume(&b, 0);
    }
    // without holes, without parts, closed openings, a board as small as a stamp
    let bare = Board { w: 20.0, d: 15.0, t: 0.8, name: "stamp".into(), ..Board::default() };
    let (b, m) = build(&e, &start(bare));
    assert_eq!((b.bodies.len(), m.cuts.len()), (2, 0));
    let mut c = base;
    for no in [5, 6, 8, 9] { c.own_mut(no).way = Way::Closed; }
    let (b, m) = build(&e, &c);
    assert!(b.bodies.len() == 2 && m.cuts.is_empty() && m.lid.is_empty());
}

#[test]
fn what_does_not_fit_is_said_with_a_way_out() {
    let mut p = Part::new("case");
    let mut c = start(board());
    c.wall = 0.6.into();
    let id = p.add(Does::Case(c));
    let e = Engine::default();
    let said = |p: &Part| e.build(p, &Order::default()).unwrap().steps[0].remarks.clone();
    let r = said(&p);
    assert!(r[0].why.contains("too thin"), "{r:?}");
    r[0].fixes[0].apply(&mut p).unwrap();
    assert!(said(&p).is_empty(), "{:?}", said(&p));
    p.set_value(&app_doc::At::Step(id, app_doc::Key::new("wall")), 40.0).unwrap();
    let b = e.build(&p, &Order::default()).unwrap();
    let Is::Fails(f) = &b.steps[0].is else { panic!() };
    assert!(f.why.contains("0.4 to 10") && f.fixes.len() == 1, "{f:?}");
    let _ = Level::Ok;
}

/// Volume by hand: what the slits and the fan take away is exactly their area times the wall.
#[test]
fn slits_and_a_fan_are_cut_through_and_nothing_else() {
    let e = Engine::default();
    let c = Case { above: 30.0.into(), ..start(board()) };
    let (bare, _) = build(&e, &c);
    for fan in [Look::Back, Look::Up] {
        let t = std::time::Instant::now();
        let (b, m) = build(&e, &Case { slits: [&Look::WALLS[..], &[Look::Up]].concat(), fan: Some(fan), ..c.clone() });
        println!("{} slits in {:.1} s", m.slits.len(), t.elapsed().as_secs_f64());
        let f = m.fan.unwrap();
        let hole = std::f64::consts::PI / 4.0 * (f.hole().w().powi(2) + 4.0 * f.bore * f.bore);
        let (mut up, mut side) = (100.0 * m.open_area(Some(Look::Up)), 100.0 * Look::WALLS.iter().map(|l| m.open_area(Some(*l))).sum::<f64>());
        *if fan == Look::Up { &mut up } else { &mut side } += hole;
        for (i, want) in [(0, side * 2.0), (1, up * 2.0)] { let gone = volume(&bare, i) - volume(&b, i); assert!((gone - want).abs() < 1e-3 * want, "{fan:?} {i}: {gone} instead of {want}"); }
    }
}
