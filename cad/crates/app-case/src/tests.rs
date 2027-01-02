use super::*;
use app_doc::case::Peg;

fn part(no: u32, id: &str, x: f64, y: f64, w: f64, d: f64, h: f64) -> Thing { Thing { no, id: id.into(), name: "Part".into(), above: Some([x - w / 2.0, y - d / 2.0, x + w / 2.0, y + d / 2.0, h]), ..Thing::default() } }
/// The robot controller of the concept: 72 x 54, its USB socket in front, a tall capacitor.
pub(crate) fn board() -> Board {
    let mut usb = part(5, "J1", -15.0, -23.925, 8.94, 7.35, 3.26);
    (usb.name, usb.kind) = ("USB-C".into(), Kind::Plug);
    usb.mouth = Some(Mouth { look: Look::Front, at: -15.0, up: 1.63, over: 0.6, nose: [8.25, 2.4, 1.2], grip: Some([12.35, 6.5, 2.6]), reach: 0.5 });
    let mut wires = part(6, "J4", 32.0, -9.0, 8.0, 10.16, 10.0);
    (wires.name, wires.kind) = ("Screw terminal".into(), Kind::Plug);
    wires.mouth = Some(Mouth { look: Look::Right, at: -9.0, up: 3.7, over: 0.0, nose: [8.9, 5.0, 0.8], ..Mouth::default() });
    wires.turn = vec![[31.7, -11.54], [31.7, -6.46]];
    wires.below = Some([31.0, -12.0, 32.0, -6.0, 2.2]);
    let mut light = part(8, "D1", -18.8, -15.6, 2.0, 1.25, 0.8);
    light.kind = Kind::Light;
    let mut button = part(9, "S1", -25.5, -10.8, 6.0, 6.0, 5.0);
    button.kind = Kind::Button;
    let pegs = [(-32.0, -23.0), (32.0, -23.0), (32.0, 23.0), (-32.0, 23.0)].iter().enumerate().map(|(i, p)| Peg { no: i as u32 + 1, id: format!("H{}", i + 1), x: p.0, y: p.1, d: 3.2 }).collect();
    Board { name: "Robot controller".into(), w: 72.0, d: 54.0, t: 1.6, r: 3.0, pegs, things: vec![usb, wires, part(7, "C1", 19.5, -6.0, 10.0, 10.0, 16.0), light, button], ..Board::default() }
}
fn fit(c: &Case) -> Fit { Fit::of(&c.board, &Set::of(c, &Values::default()).unwrap()) }

#[test]
fn a_case_is_as_high_as_the_board_needs() {
    let m = fit(&Case { board: board().into(), corner: 5.0.into(), ..Case::default() });
    // the numbers of the concept: 2 floor, 4 below, 1.6 board, 16 capacitor, 1.5 air, 2 lid
    assert_eq!((m.size(), m.under, m.rim), ([78.0, 60.0, 27.1], 6.0, 25.1));
    assert!(m.good(), "{:#?}", m.checks);
    let s = m.screw.unwrap();
    assert_eq!((s.screw.name, s.long), ("M3", 25.0));
    assert!(s.bite >= s.least && s.bite <= s.deep, "{s:?}");
    assert_eq!((m.posts.len(), m.pins.len(), m.lid.len()), (4, 1, 4));
}

#[test]
fn a_plug_gets_a_thin_web_in_front_and_room_for_its_grip() {
    let m = fit(&Case { board: board().into(), ..Case::default() });
    let k = m.cut_of(5).unwrap();
    // 1 gap + 2 wall - 0.6 over = 2.4 to the outside, 0.5 may stay
    assert!((k.depth - 1.0).abs() < 0.95 && k.big.w() > 12.35 && k.nose.is_some_and(|n| n.w() < 9.2) || k.depth == 0.0 && k.big.w() > 12.35, "{k:?}");
    assert!((k.big.mid()[0] + 15.0).abs() < 1e-9);
    // on the right wall it runs along y
    assert!((m.cut_of(6).unwrap().big.mid()[0] + 9.0).abs() < 1e-9);
}

#[test]
fn every_fix_repairs_what_it_is_for() {
    let wrong: [(&str, f64); 5] = [("wall", 0.6), ("below", 1.0), ("corner", 14.0), ("room", 0.0), ("lid", 0.6)];
    for (k, v) in wrong {
        let mut c = Case { board: board().into(), ..Case::default() };
        put(&mut c, Key(k, 0), v);
        let m = fit(&c);
        assert!(m.checks.iter().any(|q| q.level != Level::Ok), "{k} {v} says nothing");
        for _ in 0..8 { let m = fit(&c); let Some(f) = m.checks.iter().filter(|q| q.level != Level::Ok).find_map(|q| q.fix.clone()) else { break }; for (k, v) in f.to { put(&mut c, k, v); } }
        let m = fit(&c);
        assert!(m.checks.iter().all(|q| q.level == Level::Ok), "{k} {v}: {:#?}", m.checks);
    }
}

#[test]
fn a_new_case_has_nothing_to_complain_about() {
    let mut b = board();
    b.things[1].below = Some([31.0, -12.0, 32.0, -6.0, 6.0]);
    b.things[0].mouth.as_mut().unwrap().over = 1.7;
    b.things[0].above.as_mut().unwrap()[1] = -28.7;
    let c = start(b);
    assert!(fit(&c).checks.iter().all(|q| q.level == Level::Ok), "{:#?}", fit(&c).checks);
    assert!(c.gap == Case::default().gap && c.below != Case::default().below);
    // only the wall in front of the plug that stands out steps back, and the board stays in its place between the others
    let m = fit(&c);
    let q = &c.board;
    assert_eq!(m.gaps, [28.7 - q.d / 2.0 + 0.2, 1.0, 1.0, 1.0].map(r3));
    assert!((m.yi + m.off[1] - q.d / 2.0 - m.gaps[0]).abs() < 2e-3 && (m.yi - m.off[1] - q.d / 2.0 - 1.0).abs() < 2e-3 && m.off[0] == 0.0);
    assert!((m.posts[0].y - q.pegs[0].y - m.off[1]).abs() < 1e-9 && m.checks.iter().any(|k| k.name.starts_with("Room for")));
}

#[test]
fn a_board_without_holes_lies_on_its_corners() {
    let mut b = board();
    b.pegs.clear();
    let m = fit(&start(b));
    assert!(m.screw.is_none() && m.posts.len() == 4 && m.posts.iter().all(|p| p.bore == 0.0));
    assert!(m.checks.iter().any(|c| c.level == Level::Warn && c.name.contains("no holes")));
}

#[test]
fn rails_keep_clear_of_everything() {
    let c = start(board());
    let m = fit(&c);
    assert!(m.rails.len() >= 4, "{:?}", m.rails);
    for r in &m.rails {
        assert!(r.w() > 0.0 && r.h() > 0.0 && r.x0 > -m.xi && r.x1 < m.xi && r.y0 > -m.yi && r.y1 < m.yi, "{r:?}");
        for p in &m.posts { assert!(r.hit(p.x, p.y, p.over.unwrap()) < 0.0, "{r:?} {p:?}"); }
        for q in &m.lid { let [x, y] = q.at.mid(); assert!(r.hit(x, y, q.at.w() / 2.0) < 0.0, "{r:?} {q:?}"); }
    }
}

#[test]
fn a_newer_board_is_told_in_words() {
    let (old, mut new) = (board(), board());
    new.things[0].mouth.as_mut().unwrap().at = -12.0;
    let a = new.things[0].above.as_mut().unwrap();
    (a[0], a[2]) = (a[0] + 3.0, a[2] + 3.0);
    new.things[2].above.as_mut().unwrap()[4] = 20.0;
    new.things.push(part(99, "U9", 0.0, 10.0, 4.0, 4.0, 1.0));
    new.things.remove(3);
    keep_numbers(&mut new, &old);
    assert_eq!((new.things[0].no, new.things.last().unwrap().no), (5, 10));
    let c = Set::of(&Case::default(), &Values::default()).unwrap();
    let d = changes(&old, &new, &c);
    let say: Vec<String> = d.board.iter().map(|c| format!("{} {}", c.name.english(), c.say.english())).collect();
    assert_eq!(say, ["USB-C J1 moved 3 mm to the right", "Part C1 is 4 mm taller", "Part U9 is new", "Part D1 is gone"]);
    let say: Vec<String> = d.case.iter().map(|c| format!("{} {}", c.name.english(), c.say.english())).collect();
    assert_eq!(say, ["Height 31.1 mm, was 27.1 mm", "Opening new or in another place for J1", "Openings 1 closed, their part is gone", "Screws M3 × 30, were M3 × 25"]);
    // the same board somewhere else in the drawing is the same board
    let mut far = board();
    far.from = [50.0, 20.0];
    assert!(changes(&old, &far, &c).none());
    // it grew to the right: its parts stay where they are in the file
    let mut wide = board();
    (wide.w, wide.from) = (82.0, [5.0, 0.0]);
    for t in &mut wide.things { for b in [&mut t.above, &mut t.below].into_iter().flatten() { b[0] -= 5.0; b[2] -= 5.0; } }
    for p in &mut wide.pegs { p.x -= 5.0; }
    assert_eq!(changes(&old, &wide, &c).board.len(), 1, "{:?}", changes(&old, &wide, &c).board);
}

#[test]
fn nothing_opens_above_live_parts() {
    let mut b = board();
    b.live = true;
    b.things[0].live = true;
    b.things[0].turn = vec![[-10.0, -14.0]];
    let c = start(b);
    let m = fit(&c);
    let say = |m: &Fit| m.checks[0].say.clone();
    assert!(!c.lights && !c.drive && m.checks[0].level == Level::Warn && m.checks[0].name.contains("mains"));
    assert!(say(&m).contains("opening at J1") && !say(&m).contains("lid") && say(&m).contains("qualified"), "{:?}", say(&m));
    // somebody can still ask for it, but never over the screws that are live
    let c = Case { lights: true, drive: true, ..c };
    let m = fit(&c);
    assert!(say(&m).contains("holes in the case") && !m.lid.iter().any(|q| matches!(q.over, Over::Driver(_)) && q.no == c.board.things[0].no), "{:?}", m.lid);
}

/// What the case asks of the sample board.
fn asks(f: impl Fn(&mut Case)) -> Result<Order, Said> {
    let mut c = Case { board: board().into(), ..Case::default() };
    f(&mut c);
    let s = Set::of(&c, &Values::default()).unwrap();
    order(&c.board, &s, &Fit::of(&c.board, &s))
}

#[test]
fn a_case_that_leads_says_what_the_board_has_to_change() {
    assert!(asks(|_| ()).unwrap().none());
    // the size it has already asks for nothing
    assert!(asks(|c| { (c.wide, c.deep, c.high) = (Some(78.0.into()), Some(60.0.into()), Some(27.1.into())); c.own_mut(5).along = Some(24.0.into()); }).unwrap().none());
    let o = asks(|c| { (c.wide, c.high) = (Some(90.0.into()), Some(21.1.into())); c.own_mut(5).along = Some(30.0.into()); }).unwrap();
    assert_eq!((o.size, o.tall), (Some([84.0, 54.0]), Some(10.0)));
    // 30 from the left of 90 is 15 left of the middle, where the board had it, and 27 from the left end of a board of 84
    assert!(o.plugs.is_empty(), "{:?}", o.plugs);
    assert_eq!(o.says.len(), 2, "{:?}", o.says);
    assert!(o.says[1].1.contains("C1 is taller"), "{:?}", o.says);
}

#[test]
fn a_plug_goes_along_its_wall_or_to_another_one() {
    let o = asks(|c| c.own_mut(5).along = Some(39.0.into())).unwrap();
    assert_eq!(o.plugs, [Move { no: 5, id: "J1".into(), to: Look::Front, along: Some(36.0), by: Some(15.0) }]);
    assert_eq!(o.says, [(Some(5), "USB-C J1 moves 15 mm to the right, seen from outside.".into())]);
    // from outside the left end of the right wall is in front, on the board one counts from the rear
    let o = asks(|c| c.own_mut(6).along = Some(20.0.into())).unwrap();
    assert_eq!((o.plugs[0].along, o.plugs[0].by), (Some(37.0), Some(1.0)));
    let o = asks(|c| c.own_mut(5).wall = Some(Look::Back)).unwrap();
    assert_eq!((o.plugs[0].to, o.plugs[0].along, o.says[0].1.english()), (Look::Back, None, "USB-C J1 goes to the rear side."));
}

#[test]
fn what_no_board_can_do_is_said_with_a_number_that_works() {
    assert!(asks(|c| c.wide = Some(8.0.into())).unwrap_err().contains("at least 11 mm wide"));
    assert!(asks(|c| c.high = Some(10.0.into())).unwrap_err().contains("at least"));
    assert!(asks(|c| c.own_mut(5).along = Some(1.0.into())).unwrap_err().contains("from 7.13 to 70.88 mm"), "{:?}", asks(|c| c.own_mut(5).along = Some(1.0.into())));
}

#[test]
fn the_board_that_was_asked_for_gives_the_case_that_was_wanted() {
    let mut c = Case { board: board().into(), ..Case::default() };
    (c.wide, c.deep) = (Some(90.0.into()), Some(70.0.into()));
    c.own_mut(5).along = Some(50.0.into());
    let s = Set::of(&c, &Values::default()).unwrap();
    let o = order(&c.board, &s, &Fit::of(&c.board, &s)).unwrap();
    let (mut b, [w, d]) = (board(), o.size.unwrap());
    let (x, y) = (o.plugs[0].along.unwrap() - w / 2.0 + 15.0, (54.0 - d) / 2.0);
    (b.w, b.d) = (w, d);
    let usb = &mut b.things[0];
    for q in usb.above.iter_mut() { q[0] += x; q[2] += x; q[1] += y; q[3] += y; }
    usb.mouth.as_mut().unwrap().at += x;
    let m = Fit::of(&b, &s);
    assert_eq!((m.size()[0], m.size()[1], along_now(&s, &m, 5)), (90.0, 70.0, Some(50.0)));
    assert!(order(&b, &s, &m).unwrap().none());
}

#[test]
fn pillars_make_room_for_the_holes_in_the_lid() {
    let cuts = |m: &Fit| m.checks.iter().any(|c| c.name.contains("cuts into the pillar"));
    let light = |b: &mut Board, x: f64, y: f64| for t in b.things.iter_mut().filter(|t| t.kind == Kind::Light) { t.above = Some([x - 1.0, y - 0.6, x + 1.0, y + 0.6, 0.8]); };
    // without screws, at every distance from a corner
    for far in 0..30 {
        let mut b = board();
        b.pegs.clear();
        let (x, y) = (32.0 - f64::from(far) * 0.2, 23.0 - f64::from(far) * 0.1);
        light(&mut b, x, y);
        let m = fit(&start(b));
        assert!(!cuts(&m), "{far}: {:?}", m.posts);
        assert!(m.posts.iter().filter(|p| p.over.is_some()).count() == 4, "{far}: {:?}", m.posts);
        for (p, q) in m.posts.iter().flat_map(|p| m.lid.iter().map(move |q| (p, q))) { if let Some(r) = p.over { assert!(q.at.hit(p.x, p.y, r) <= -HOLE_WEB + 2e-3, "{far}: {p:?} {q:?}"); } }
    }
    // a pillar with a screw gets thinner, but keeps its screw, and what cannot be is told
    let (mut b, wide) = (board(), fit(&start(board())).posts[2].over.unwrap());
    light(&mut b, 32.0 - wide - 1.6, 23.0);
    let m = fit(&start(b.clone()));
    assert!(!cuts(&m) && m.posts[2].over.unwrap() < wide && m.posts[2].bore > 0.0, "{:?}", m.posts[2]);
    light(&mut b, 32.0 - 4.2, 23.0);
    let m = fit(&start(b.clone()));
    assert!(!cuts(&m) && m.posts[2].over.is_some(), "{:?}", m.posts[2]);
    light(&mut b, 32.0 - 3.8, 23.0);
    let m = fit(&start(b));
    assert!(cuts(&m) && m.posts[2].over.is_some());
}

#[test]
fn slits_and_a_fan_stay_clear_of_everything() {
    let all = [Look::Front, Look::Right, Look::Back, Look::Left, Look::Up];
    for fan in all.into_iter().map(Some).chain([None]) { for size in [25.0, 40.0, 50.0, 80.0] { for high in [0.0, 30.0, 46.0] {
        let c = Case { board: board().into(), slits: all.to_vec(), fan, fan_size: size.into(), below: (4.0 + high).into(), ..Case::default() };
        let m = fit(&c);
        let what = format!("{fan:?} {size} {high}");
        assert!(all.iter().all(|l| m.slits.iter().any(|s| s.look == *l)) || fan.is_some(), "{what}: {:?}", m.checks);
        assert_eq!(m.slits.iter().map(|s| (s.look as u32, s.no)).collect::<std::collections::BTreeSet<_>>().len(), m.slits.len());
        let mut lid: Vec<Flat> = m.slits.iter().filter(|s| s.look == Look::Up).map(|s| s.at).collect();
        if let Some(f) = m.fan { let l: Vec<Flat> = std::iter::once(f.hole()).chain(f.screws()).collect(); if f.look == Look::Up { lid.extend(l); } else { for s in m.slits.iter().filter(|s| s.look == f.look) { for q in &l { assert!(apart(&s.at, q) >= 0.8, "{what}"); } } } }
        else if fan.is_some() { assert!(m.checks.iter().any(|q| q.level == Level::Bad && q.name.starts_with("No room for a fan")), "{what}"); }
        for (i, a) in lid.iter().enumerate() {
            for b in lid.iter().skip(i + 1).chain(m.lid.iter().map(|q| &q.at)) { assert!(apart(a, b) >= 0.8, "{what}: {a:?} {b:?}"); }
            for p in &m.posts { if let Some(r) = p.over { assert!(a.hit(p.x, p.y, r) <= -1.0, "{what}"); } }
            assert!(a.x0 > -m.xi + 1.4 && a.x1 < m.xi - 1.4 && a.y0 > -m.yi + 1.4 && a.y1 < m.yi - 1.4);
        }
        for s in m.slits.iter().filter(|s| s.look != Look::Up) { assert!(s.at.y0 >= 3.0 && s.at.y1 <= m.rail()); for k in m.cuts.iter().filter(|k| k.look == s.look) { assert!(apart(&s.at, &k.big) >= 0.8, "{what}"); } }
    } } }
    // a fan in the lid, and one that is too large gets a size that fits
    let mut c = Case { board: board().into(), fan: Some(Look::Up), fan_size: 120.0.into(), slits: vec![Look::Left], ..Case::default() };
    let m = fit(&c);
    assert!(m.fan.is_none());
    for (k, v) in m.checks.iter().find(|q| q.name.contains("fan")).and_then(|q| q.fix.clone()).unwrap().to { put(&mut c, k, v); }
    let m = fit(&c);
    assert!(m.fan.is_some_and(|f| f.size >= 25.0), "{:?}", m.checks);
}
/// Between two shapes, measured from the boxes inside of their roundings.
fn apart(a: &Flat, b: &Flat) -> f64 {
    let gap = |a0: f64, a1: f64, b0: f64, b1: f64| (b0 - a1).max(a0 - b1).max(0.0);
    gap(a.x0 + a.r, a.x1 - a.r, b.x0 + b.r, b.x1 - b.r).hypot(gap(a.y0 + a.r, a.y1 - a.r, b.y0 + b.r, b.y1 - b.r)) - a.r - b.r
}
