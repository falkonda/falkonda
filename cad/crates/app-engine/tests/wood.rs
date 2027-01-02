//! Cabinets, drawers and boxes of wood, held against numbers worked out by hand, and every two boards against each other.
use app_doc::names::Body as Name;
use app_doc::steps::{Blend, Does, Mirror, Move, Simple};
use app_doc::wood::{Banding, Grain, Joinery, Odd, Bind, Bond, Cabinet, Chest, Doors, Floor, Lid, Rear};
use app_doc::Part;
use app_engine::boards::{self, Side};
use app_engine::{Built, Engine, Is, Order};
use kern_occt::Occt;
use kern_script::Kernel;
use kern_script::kernel::{BoolOp, Ctx};
use rayon::prelude::*;

fn of(d: Does) -> Part { let mut p = Part::new("Wood"); p.add(d); p }
/// Builds it and looks at each board and at every two of them. What is wrong comes back in words.
fn look(e: &Engine, p: &Part, what: &str) -> (Option<Built>, Vec<String>) {
    let b = e.build(p, &Order::default()).unwrap();
    let mut bad: Vec<String> = b.steps.iter().filter(|s| s.is != Is::Fine).map(|s| format!("{what}: step {} {:?}", s.id, s.is)).collect();
    bad.extend(b.bodies.par_iter().filter_map(|s| { let c = Occt.check(&s.body).unwrap(); (!c.is_empty()).then(|| format!("{what}: {}: {c:?}", b.boards[&s.id].name.english())) }).collect::<Vec<_>>());
    let all: Vec<_> = b.bodies.iter().map(|s| (s.id, &s.body, s.body.bounds().unwrap())).collect();
    let pairs: Vec<_> = (0..all.len()).flat_map(|i| (i + 1..all.len()).map(move |j| (i, j))).filter(|(i, j)| { let (p, q) = (&all[*i].2, &all[*j].2); let lo = p.min.max(q.min); let hi = p.max.min(q.max); (hi.x - lo.x).min(hi.y - lo.y).min(hi.z - lo.z) > 1e-4 }).collect();
    bad.extend(pairs.par_iter().filter_map(|(i, j)| {
        let cx = Ctx::new(1, Default::default());
        let names = format!("{what}: {} and {}", b.boards[&all[*i].0].name.english(), b.boards[&all[*j].0].name.english());
        match Occt.boolean(&cx, BoolOp::Intersection, &[all[*i].1], &[all[*j].1]) {
            Ok(l) => { let v: f64 = l.iter().map(|b| Occt.mass(b).unwrap().volume).sum(); (v > 1e-2).then(|| format!("{names} share {v:.3} mm³")) }
            Err(e) => Some(format!("{names}: {e:?}")),
        }
    }).collect::<Vec<_>>());
    println!("{what}: {} boards, {} pairs near, {:?}", all.len(), pairs.len(), b.steps.iter().flat_map(|s| &s.remarks).map(|r| &r.why).collect::<Vec<_>>());
    // every hole that was planned is found again in the finished shape, and no other
    for s in &b.bodies {
        let w = &b.boards[&s.id];
        let Some(q) = boards::read(&s.body, w) else { bad.push(format!("{what}: {} cannot be read", w.name.english())); continue };
        let strange: Vec<_> = q.holes.iter().filter(|h| h.what.is_none()).collect();
        if !strange.is_empty() || q.holes.len() != w.marks.len() { bad.push(format!("{what}: {} has {} holes, planned were {}. Strange: {strange:?}", w.name.english(), q.holes.len(), w.marks.len())); }
    }
    (Some(b), bad)
}
fn bond(how: &Bind) -> Bond { Bond { how: how.clone(), ..Default::default() } }
const ALL: [Bind; 6] = [Bind::Dowel, Bind::Screw, Bind::Finger, Bind::Groove, Bind::Dovetail, Bind::Glue];

#[test]
fn a_cabinet_goes_together_with_every_joint() {
    let e = Engine::default();
    let mut bad = vec![];
    for how in ALL { for (n, c) in [
        Cabinet::default(),
        Cabinet { cols: 2.0.into(), fixed: true, ..Default::default() },
        Cabinet { w: 1200.0.into(), cols: 3.0.into(), drawers: 1.0.into(), shelves: 1.0.into(), l: 560.0.into(), ..Default::default() },
        Cabinet { w: 450.0.into(), doors: Doors::None, drawers: 4.0.into(), shelves: 0.0.into(), rear: Rear::On, ..Default::default() },
    ].into_iter().enumerate() {
        let what = format!("{how:?} {n}");
        bad.extend(look(&e, &of(Does::Cabinet(Cabinet { bond: bond(&how), ..c })), &what).1);
    } }
    assert!(bad.is_empty(), "{bad:#?}");
}
#[test]
fn a_box_goes_together_with_every_joint() {
    let e = Engine::default();
    let mut bad = vec![];
    for how in ALL { for (n, c) in [
        Chest::default(),
        Chest { lid: Lid::Shut, ..Default::default() },
        Chest { floor: Floor::Groove, t: 12.0.into(), nx: 3.0.into(), ny: 2.0.into(), ..Default::default() },
        Chest { t: 12.0.into(), lid: Lid::Loose, inside: true, nx: 2.0.into(), ..Default::default() },
        Chest { t: 12.0.into(), bond: Bond { mill: 6.0.into(), ..Default::default() }, ..Default::default() },
        Chest { floor: Floor::None, t: 18.0.into(), h: 300.0.into(), ..Default::default() },
    ].into_iter().enumerate() {
        let what = format!("{how:?} {n}");
        let bond = Bond { how: how.clone(), ..c.bond.clone() };
        bad.extend(look(&e, &of(Does::Chest(Chest { bond, ..c })), &what).1);
    } }
    assert!(bad.is_empty(), "{bad:#?}");
}
#[track_caller]
fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} is not {b}"); }
fn size(l: &boards::Boards, name: &str) -> (usize, [f64; 2], [f64; 2]) { let r = l.rows.iter().find(|r| r.name() == name).unwrap_or_else(|| panic!("no {name} in {:?}", l.rows.iter().map(|r| r.name()).collect::<Vec<_>>())); let (a, b) = r.panel.raw(); (r.count(), [r.panel.l, r.panel.w].map(|v| (v * 1e6).round() / 1e6), [a, b].map(|v| (v * 1e6).round() / 1e6)) }

#[test]
fn the_cut_list_of_a_cabinet_is_right_by_hand() {
    let e = Engine::default();
    let p = of(Does::Cabinet(Cabinet::default()));
    let (b, bad) = look(&e, &p, "cabinet");
    assert!(bad.is_empty(), "{bad:#?}");
    let l = boards::list(&p, &b.unwrap());
    // 800 wide, 400 deep, 900 high, sheet of 18, back of 8 in grooves, band of 1 on what one sees
    assert_eq!(l.count(), 10);
    assert_eq!(size(&l, "Left side").1, [900.0, 400.0]);
    assert_eq!(size(&l, "Left side").2, [900.0, 399.0]);
    assert_eq!(size(&l, "Top"), (1, [764.0, 400.0], [764.0, 399.0]));
    // laid in with 1 mm of room on each side, 20 mm behind the front, 2 mm before the back, which begins 382 mm behind the front
    assert_eq!(size(&l, "Shelf 1, Shelf 2"), (2, [762.0, 360.0], [762.0, 359.0]));
    assert_eq!(size(&l, "Base"), (1, [764.0, 80.0], [764.0, 80.0]));
    // between the boards 764 × 784, and 7 mm in each groove
    assert_eq!(size(&l, "Back"), (1, [798.0, 778.0], [798.0, 778.0]));
    // 820 high and 400 wide for each, less a gap of 3 mm, and a band all around
    assert_eq!(size(&l, "Left door").2, [815.0, 395.0]);
    let s = l.sheets();
    near(s[0].area, (2.0 * 900.0 * 399.0 + 2.0 * 764.0 * 399.0 + 2.0 * 762.0 * 359.0 + 764.0 * 80.0 + 2.0 * 815.0 * 395.0) / 1e6);
    near(s[1].area, 798.0 * 778.0 / 1e6);
    assert_eq!((s.len(), s[0].count, s[0].t, s[1].count, s[1].t), (2, 9, 18.0, 1, 8.0));
    assert_eq!(l.bands().len(), 1);
    near(l.bands()[0].1, (2.0 * 900.0 + 2.0 * 764.0 + 2.0 * 762.0 + 4.0 * 817.0 + 4.0 * 397.0) / 1000.0);
    let fit = |n: &str| l.fits.iter().find(|f| f.name.starts_with(n)).map_or(0, |f| f.n);
    // two hinges for a door of 817 mm, four pins for each shelf
    assert_eq!((fit("Hinge"), fit("Plate"), fit("Shelf pin"), fit("Handle 128")), (4, 4, 8, 2));
    let door = &l.rows.iter().find(|r| r.name() == "Left door").unwrap().panel;
    let cups: Vec<_> = door.holes.iter().filter(|h| h.d == 35.0).collect();
    // it covers 16.5 mm of the side: 5.5 mm from its rim to the cup without a plate that is higher
    assert_eq!(cups.len(), 2);
    for c in cups { near(c.deep.unwrap(), 13.0); assert!((c.at.y - 23.0).abs() < 1e-6 || (c.at.y - (397.0 - 23.0)).abs() < 1e-6, "{:?}", c.at); }
    let side = &l.rows.iter().find(|r| r.name() == "Left side").unwrap().panel;
    // the holes for hinges and shelves are 37 mm behind the front, and multiples of 32 mm from each other
    assert_eq!(side.band, [0.0, 0.0, 1.0, 0.0]);
    let row: Vec<f64> = side.holes.iter().filter(|h| h.d == 5.0 && (h.at.y - 37.0).abs() < 1e-6).map(|h| h.at.x).collect();
    assert!(row.len() >= 8, "{row:?}");
    for w in &row { near(((w - row[0]) / 32.0).round() * 32.0, w - row[0]); }
    assert!(side.holes.iter().all(|h| h.side == Side::Top), "all from inside");
    // the back: 8 mm and a play of 0.2, 382 mm behind the front, 8 mm deep and a tenth more
    let g = &side.pockets[0];
    let (a, z) = g.reach();
    near(g.deep, 7.1); near(a.y, 381.9); near(z.y, 390.1);
    assert_eq!(side.pockets.len(), 1);
    assert!(l.csv(1).contains("Left side,top,") && l.csv(1).contains("through,,handle"));
}
#[test]
fn the_cut_list_of_a_drawer_is_right_by_hand() {
    let e = Engine::default();
    // 500 × 450 × 120 outside, sides of 12, a bottom of 6 in a groove
    let p = of(Does::Chest(Chest { w: 500.0.into(), l: 450.0.into(), h: 120.0.into(), t: 12.0.into(), thin: 6.0.into(), floor: Floor::Groove, bond: bond(&Bind::Dowel), ..Default::default() }));
    let (b, bad) = look(&e, &p, "drawer");
    assert!(bad.is_empty(), "{bad:#?}");
    let l = boards::list(&p, &b.unwrap());
    // both sides are the same board, one turned over; front and back too
    assert_eq!(size(&l, "Left side, Right side"), (2, [450.0, 120.0], [450.0, 120.0]));
    assert_eq!(size(&l, "Front, Back"), (2, [476.0, 120.0], [476.0, 120.0]));
    // the groove is 5.4 mm deep, and the bottom goes in half a millimetre less
    assert_eq!(size(&l, "Bottom"), (1, [476.0 + 9.8, 426.0 + 9.8], [485.8, 435.8]));
    near(l.sheets()[0].area, (2.0 * 450.0 * 120.0 + 2.0 * 476.0 * 120.0) / 1e6);
}
#[test]
fn the_cut_list_of_a_laser_box_is_right_by_hand() {
    let e = Engine::default();
    // 300 × 200 × 120 outside, sheet of 6, no play
    let p = of(Does::Chest(Chest { bond: Bond { how: Bind::Finger, play: 0.0.into(), ..Default::default() }, ..Default::default() }));
    let (b, bad) = look(&e, &p, "box");
    assert!(bad.is_empty(), "{bad:#?}");
    let b = b.unwrap();
    let l = boards::list(&p, &b);
    // with fingers each board reaches to the outside
    assert_eq!(size(&l, "Left side, Right side"), (2, [200.0, 120.0], [200.0, 120.0]));
    assert_eq!(size(&l, "Front, Back"), (2, [300.0, 120.0], [300.0, 120.0]));
    assert_eq!(size(&l, "Bottom"), (1, [300.0, 200.0], [300.0, 200.0]));
    assert!(l.rows.iter().all(|r| r.panel.pockets.is_empty() && r.panel.holes.is_empty() && !r.panel.leans), "a laser cuts all of it");
    // without play no wood is missing: the walls and the bottom fill all of it
    let all: f64 = b.bodies.iter().map(|s| Occt.mass(&s.body).unwrap().volume).sum();
    near(all, 300.0 * 200.0 * 120.0 - 288.0 * 188.0 * 114.0);
}

/// A board drawn by hand: a block from one corner to the other.
fn block(p: &mut Part, a: [f64; 3], b: [f64; 3]) -> Name {
    let n = p.add(Does::Simple(Simple { x: ((a[0] + b[0]) / 2.0).into(), y: ((a[1] + b[1]) / 2.0).into(), w: (b[0] - a[0]).into(), l: (b[1] - a[1]).into(), h: (b[2] - a[2]).into(), result: Blend::New, ..Default::default() }));
    let n = Name { step: n, piece: 0 };
    if a[2] != 0.0 { p.add(Does::Move(Move { bodies: vec![n], z: a[2].into(), ..Default::default() })); }
    n
}
/// Two uprights with a shelf between them, a plate on top, and a rail on edge below the shelf.
fn shelf(p: &mut Part) -> Vec<Name> {
    vec![block(p, [0.0, 0.0, 0.0], [18.0, 300.0, 600.0]), block(p, [482.0, 0.0, 0.0], [500.0, 300.0, 600.0]), block(p, [18.0, 0.0, 250.0], [482.0, 300.0, 268.0]), block(p, [0.0, 0.0, 600.0], [500.0, 300.0, 618.0]), block(p, [18.0, 100.0, 150.0], [482.0, 118.0, 250.0])]
}
#[test]
fn boards_drawn_by_hand_find_their_joints() {
    let e = Engine::default();
    let mut bad = vec![];
    for how in ALL {
        let mut p = Part::new("Shelf");
        let all = shelf(&mut p);
        let s = p.add(Does::Joinery(Joinery { bodies: all.clone(), bond: bond(&how), odd: vec![Odd { a: all[4], b: all[2], how: Bind::Screw }] }));
        let b = e.build(&p, &Order::default()).unwrap();
        let did = &b.step(s).unwrap().did;
        // the shelf on both uprights, both uprights under the top, the rail on both uprights and under the shelf
        assert_eq!(did.meets.len(), 7, "{how:?} {:?}", did.meets);
        assert_eq!(did.meets.iter().filter(|m| m.3 == app_wood::Bind::Screw).count(), if how == Bind::Screw { 7 } else { 1 });
        let (b, w) = look(&e, &p, &format!("{how:?}"));
        bad.extend(w);
        let l = boards::list(&p, &b.unwrap());
        assert_eq!(l.count(), 5);
        // an upright cut out of oak would be the same: what it is made of does not matter here
        if how == Bind::Dowel { assert_eq!(l.fits.iter().find(|f| f.name.starts_with("Dowel")).map(|f| f.n), Some(4 * 3 + 2 * 2), "{:?}", l.fits); }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
#[test]
fn boards_that_do_not_touch_say_so() {
    let e = Engine::default();
    let mut p = Part::new("Apart");
    let (a, b) = (block(&mut p, [0.0, 0.0, 0.0], [18.0, 300.0, 600.0]), block(&mut p, [20.0, 0.0, 0.0], [400.0, 300.0, 18.0]));
    let s = p.add(Does::Joinery(Joinery { bodies: vec![a, b], ..Default::default() }));
    let q = e.build(&p, &Order::default()).unwrap();
    assert!(matches!(&q.step(s).unwrap().is, Is::Fails(f) if f.why.contains("Move them until they touch")), "{:?}", q.step(s).unwrap().is);
    // one runs through the other: it says which
    let mut p = Part::new("Through");
    let (a, b, c) = (block(&mut p, [0.0, 0.0, 0.0], [18.0, 300.0, 600.0]), block(&mut p, [0.0, 0.0, 0.0], [400.0, 300.0, 18.0]), block(&mut p, [18.0, 0.0, 300.0], [400.0, 300.0, 318.0]));
    let s = p.add(Does::Joinery(Joinery { bodies: vec![a, b, c], ..Default::default() }));
    let q = e.build(&p, &Order::default()).unwrap();
    assert!(q.step(s).unwrap().remarks.iter().any(|r| r.why.contains("stand in each other")));
}
#[test]
fn a_band_makes_the_piece_smaller_and_copies_keep_all_of_it() {
    let e = Engine::default();
    let mut p = of(Does::Cabinet(Cabinet { band: 0.0.into(), ..Default::default() }));
    let b = e.build(&p, &Order::default()).unwrap();
    let door = b.boards.iter().find(|b| b.1.name == "Left door").map(|b| *b.0).unwrap();
    let solid = b.bodies.iter().find(|s| s.id == door).unwrap();
    let up = kern_occt::show::lies(&solid.body).unwrap().iter().zip(solid.faces.iter()).find(|(l, _)| matches!(l.sits, kern_occt::show::Sits::Plane { n, .. } if n.z > 0.9)).unwrap().1;
    p.add(Does::Banding(Banding { faces: vec![*up], t: 2.0.into() }));
    let (q, bad) = look(&e, &p, "band");
    assert!(bad.is_empty(), "{bad:#?}");
    let l = boards::list(&p, &q.unwrap());
    assert_eq!(size(&l, "Left door").2, [815.0, 397.0]);
    near(l.bands()[0].1, 0.397);
    // the whole cabinet once more beside it, seen in a mirror
    let all: Vec<Name> = b.bodies.iter().map(|b| b.id).collect();
    p.add(Does::Mirror(Mirror { bodies: all, join: false, ..Default::default() }));
    let (q, bad) = look(&e, &p, "mirror");
    assert!(bad.is_empty(), "{bad:#?}");
    let q = q.unwrap();
    let l = boards::list(&p, &q);
    assert_eq!((l.count(), q.boards.len()), (20, 20));
    assert_eq!(l.fits.iter().find(|f| f.name.starts_with("Dowel")).unwrap().n, 52);
    near(l.bands()[0].1, 2.0 * 0.397);
    // a left side seen in a mirror is a right side
    assert_eq!(size(&l, "Left side, Right side").0, 2);
}
#[test]
fn the_grain_can_be_turned() {
    let e = Engine::default();
    let mut p = of(Does::Cabinet(Cabinet::default()));
    let b = e.build(&p, &Order::default()).unwrap();
    let back = *b.boards.iter().find(|b| b.1.name == "Back").unwrap().0;
    p.bodies.entry(back).or_default().grain = Grain::Wide;
    let l = boards::list(&p, &b);
    assert_eq!(size(&l, "Back").1, [778.0, 798.0]);
}

/// Sizes that nobody chose. `WOOD_TRIES` takes more of them.
#[test]
fn whatever_is_asked_for_goes_together() {
    let n: u64 = std::env::var("WOOD_TRIES").ok().and_then(|v| v.parse().ok()).unwrap_or(30);
    let mut bad = vec![];
    let (mut fine, mut no) = (0, 0);
    for i in 0..n {
        let mut s = (i + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut r = |n: u64| { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s >> 20) % n };
        let bond = Bond { how: ALL[r(6) as usize].clone(), mill: [0.0, 0.0, 6.0][r(3) as usize].into(), play: [0.0, 0.1, 0.3][r(3) as usize].into(), stop: [0.0, 10.0][r(2) as usize].into(), ..Default::default() };
        let d = if r(2) == 0 {
            Does::Cabinet(Cabinet { w: (300.0 + r(1500) as f64).into(), l: (250.0 + r(450) as f64).into(), h: (350.0 + r(1900) as f64).into(), t: [15.0, 16.0, 18.0, 18.4, 22.0][r(5) as usize].into(), thin: [3.0, 5.0, 8.0][r(3) as usize].into(), bond, rear: [Rear::None, Rear::Groove, Rear::On][r(3) as usize].clone(), base: [0.0, 80.0, 100.0][r(3) as usize].into(),
                cols: (1.0 + r(3) as f64).into(), shelves: (r(5) as f64).into(), fixed: r(2) == 0, rows: r(2) == 0, doors: [Doors::Auto, Doors::None, Doors::One, Doors::Two][r(4) as usize].clone(), drawers: (r(3) as f64).into(), ..Default::default() })
        } else {
            Does::Chest(Chest { w: (60.0 + r(600) as f64).into(), l: (60.0 + r(500) as f64).into(), h: (40.0 + r(300) as f64).into(), inside: r(2) == 0, t: [3.0, 4.2, 6.0, 9.0, 12.0, 18.0][r(6) as usize].into(), thin: [3.0, 6.0][r(2) as usize].into(), bond, floor: [Floor::None, Floor::Same, Floor::Groove][r(3) as usize].clone(), lid: [Lid::None, Lid::Shut, Lid::Loose][r(3) as usize].clone(), nx: (1.0 + r(4) as f64).into(), ny: (1.0 + r(4) as f64).into(), ..Default::default() })
        };
        let what = format!("{i} {d:?}");
        let (b, w) = look(&Engine::default(), &of(d), &what);
        // a size that cannot be made says why
        if matches!(&b.as_ref().unwrap().steps[0].is, Is::Fails(f) if f.why != "It is empty" && !f.why.contains("board")) { no += 1; continue; }
        if w.is_empty() { fine += 1; }
        bad.extend(w);
    }
    println!("{fine} fine, {no} cannot be made");
    assert!(bad.is_empty(), "{} of {n}: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
}

/// A script that is copied has to make the part again; where it does not, that is said and never left to be found out.
#[test]
fn a_script_that_makes_another_part_is_found_out() {
    use app_engine::script::{amiss, write};
    let (e, mut p) = (Engine::default(), Part::new("t"));
    p.add(Does::Simple(Simple { w: 20.0.into(), l: 30.0.into(), h: 7.0.into(), ..Default::default() }));
    let was = e.build(&p, &Order::default()).unwrap();
    let old = write(&e, &p, &was);
    let odd = |s, b| amiss(s, b, &Default::default()).map(|s| s.english().to_string());
    assert_eq!(odd(&old, &was), None);
    p.add(Does::Simple(Simple { x: 10.0.into(), w: 4.0.into(), l: 4.0.into(), h: 9.0.into(), ..Default::default() }));
    let now = e.build(&p, &Order::default()).unwrap();
    assert!(odd(&old, &now).unwrap().contains("differs"));
    let mut gone = write(&e, &p, &now);
    gone.lines.remove(0);
    gone.lines.retain(|l| !l.text().starts_with("b=box"));
    assert!(odd(&gone, &now).unwrap().contains("stops at line"));
}
