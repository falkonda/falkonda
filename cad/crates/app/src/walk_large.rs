//! Assemblies of thousands of parts at the desk: what opening, turning, pointing, picking, moving and saving take.
//! `cargo test --release -p app --lib walk_large::measure -- --ignored --nocapture`, with nothing beside it. `MANY=100,1000,10000` says how
//! many parts, `HOW` how they are put together, `CARD=folder` also draws them and keeps the picture there, `KEEP=folder` keeps the projects it makes, so that the next run opens the same ones.
use crate::walk::Desk;
use app_doc::Part;
use app_doc::app_joint::{Connector, Kind, Place, Vec3};
use app_doc::assembly::{Assembly, Comp, Of};
use app_doc::norms::Norm;
use app_doc::steps::*;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub fn ms(t: Instant) -> f64 { t.elapsed().as_secs_f64() * 1e3 }

/// So many different parts: screws, nuts, washers, and plates, bars and pots of ever other sizes, as in a machine.
fn kinds(n: usize) -> Vec<Part> {
    (0..n).map(|i| {
        let mut p = Part::new(&format!("Part {}", i + 1));
        let (k, s) = (i % 6, f64::from(i as u32 / 6));
        match k {
            0 => { let l = [10.0, 12.0, 16.0, 20.0, 25.0, 30.0][i / 6 % 6]; p.add(Does::Norm(Norm { size: "M5".into(), len: l.into(), ..Default::default() })); }
            1 => { p.add(Does::Simple(Simple { shape: Outline::Circle, d: (12.0 + s).into(), h: 2.0.into(), ..Default::default() })); hole(&mut p, 2.0, 5.5, &[(0.0, 0.0)]); }
            2 => { p.add(Does::Simple(Simple { w: (30.0 + s).into(), l: 24.0.into(), h: 3.0.into(), r: 3.0.into(), ..Default::default() })); hole(&mut p, 3.0, 5.0, &[(-9.0, -7.0), (9.0, -7.0), (-9.0, 7.0), (9.0, 7.0), (0.0, 0.0)]); }
            3 => { p.add(Does::Simple(Simple { shape: Outline::Circle, d: (8.0 + s).into(), h: 25.0.into(), ..Default::default() })); }
            4 => { p.add(Does::Simple(Simple { w: 8.0.into(), l: 8.0.into(), h: (20.0 + s).into(), ..Default::default() })); }
            _ => { p.add(Does::Simple(Simple { shape: Outline::Circle, d: (26.0 + s).into(), h: 18.0.into(), ..Default::default() })); hole(&mut p, 18.0, 18.0, &[(0.0, 0.0)]); }
        }
        p
    }).collect()
}
fn hole(p: &mut Part, z: f64, d: f64, at: &[(f64, f64)]) {
    let top = p.add(Does::Plane(Plane { d: z.into(), ..Default::default() }));
    p.add(Does::Hole(Hole { on: On::Plane(top), fit: Fit::Plain, d: d.into(), spots: at.iter().map(|(x, y)| Spot { x: (*x).into(), y: (*y).into(), ..Default::default() }).collect(), ..Default::default() }));
}
/// A block of `n` things, each `gap` from the next.
fn spot(i: usize, n: usize, gap: f64) -> Vec3 { let s = (n as f64).cbrt().ceil() as usize; Vec3::new((i % s) as f64 * gap, (i / s % s) as f64 * gap, (i / s / s) as f64 * gap) }

/// How the parts are put together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How { /** In firm groups of 100, and ten more that hang on hinges. */ Groups, /** Everything beside each other in one long list. */ Flat, /** Assemblies of 50 that are there many times. */ Nested }

/// Puts an assembly of `n` parts on the desk.
pub fn put(d: &mut Desk, n: usize, how: How) {
    let app = &mut d.s.f.app;
    let ids: Vec<u32> = kinds(60).into_iter().map(|p| app.add_work(p)).collect();
    let part = |i: usize| Comp { of: Of::Part(ids[i * 7 % ids.len()]), ..Comp::default() };
    let mut doc = Assembly::new("Large");
    let within = |doc: &mut Assembly, from: usize, many: usize, sets: usize| {
        for i in 0..many {
            let group = (sets > 0 && i % 100 == 0).then(|| { let g = doc.mech.part(format!("Group {}", i / 100 + 1)); doc.mech.set_hollow(g, true).unwrap(); doc.mech.set_ground(g, true).unwrap(); doc.mech.set_place(g, Place { at: spot(i / 100, many.div_ceil(100), 200.0), ..Place::HOME }).unwrap(); doc.comps.insert(g.number(), Comp::default()); g });
            let c = doc.mech.part(format!("Thing {}", from + i + 1));
            doc.comps.insert(c.number(), part(from + i));
            if sets > 0 { let g = group.unwrap_or_else(|| doc.mech.components().iter().rev().find(|c| c.hollow).unwrap().id); doc.mech.nest(c, Some(g)).unwrap(); } else { doc.mech.set_ground(c, true).unwrap(); }
            doc.mech.set_place(c, Place { at: if sets > 0 { spot(i % 100, 100, 38.0) } else { spot(i, many, 38.0) }, ..Place::HOME }).unwrap();
        }
    };
    match how {
        How::Flat => within(&mut doc, 0, n, 0),
        How::Groups => {
            within(&mut doc, 0, n, 1);
            let g = doc.mech.components()[0].id;
            for i in 0..10 {
                let c = doc.insert("Lever", part(4), Place { at: Vec3::new(f64::from(i) * 30.0, -60.0, 0.0), ..Place::HOME });
                let at = Vec3::new(f64::from(i) * 30.0, -60.0, 0.0);
                doc.mech.tie(Kind::Turning.between(Connector::new(g, at, Vec3::Y, Vec3::X), Connector::new(c, Vec3::ZERO, Vec3::Y, Vec3::X)).flip(false).start(0.0)).unwrap();
            }
        }
        How::Nested => {
            let mut inner = Assembly::new("Module");
            within(&mut inner, 0, 50, 0);
            let id = app.add_assembly(inner);
            for i in 0..n / 50 { let c = doc.mech.part(format!("Module {}", i + 1)); doc.comps.insert(c.number(), Comp { of: Of::Assembly(id), ..Comp::default() }); doc.mech.set_ground(c, true).unwrap(); doc.mech.set_place(c, Place { at: spot(i, n / 50, 170.0), ..Place::HOME }).unwrap(); }
        }
    }
    let id = app.add_assembly(doc);
    app.go(Some(id));
    app.file.touch(app.clock);
}
/// The project with it, made once.
fn made(dir: &Path, n: usize, how: How) -> PathBuf {
    let p = dir.join(format!("large-{n}-{how:?}.cad"));
    if !p.exists() {
        let mut d = Desk::empty(&format!("make-{n}-{how:?}"));
        put(&mut d, n, how);
        let new = d.app().project();
        std::fs::write(&p, new.write()).unwrap();
    }
    p
}

struct Row { what: &'static str, usual: f64, worst: f64 }
/// Each hand together with the frame that shows it.
fn each(d: &mut Desk, out: &mut Vec<Row>, what: &'static str, n: usize, mut does: impl FnMut(&mut Desk, usize)) {
    let mut l: Vec<f64> = vec![];
    let from = Instant::now();
    let mut parts = [0.0; 3];
    for i in 0..n {
        let t = Instant::now();
        does(d, i);
        parts[0] += ms(t);
        let _ = d.s.f.tick();
        parts[1] += ms(t);
        d.s.f.view();
        parts[2] += ms(t);
        l.push(ms(t));
        if from.elapsed().as_secs() > 20 { break; }
    }
    let k = l.len() as f64;
    if std::env::var("LOUD").is_ok() { eprintln!("    {what}: the hand {:.2}, time {:.2}, the view {:.2}", parts[0] / k, (parts[1] - parts[0]) / k, (parts[2] - parts[1]) / k); }
    l.sort_by(f64::total_cmp);
    told(what, l[l.len() / 2]);
    out.push(Row { what, usual: l[l.len() / 2], worst: l[l.len() - 1] });
}
/// `LOUD=1` says at once what is done, to see where it stays.
fn told(what: &str, ms: f64) { if std::env::var("LOUD").is_ok() { eprintln!("    {what}: {ms:.2}"); } }
fn once(d: &mut Desk, out: &mut Vec<Row>, what: &'static str, does: impl FnOnce(&mut Desk)) { let t = Instant::now(); does(d); told(what, ms(t)); out.push(Row { what, usual: ms(t), worst: d.s.held[0] * 1e3 }); d.s.held = [0.0; 2]; }

/// Of a long list only the rows in sight are made, and still every row is found, scrolled to and as high as it was.
#[test]
fn a_long_list_makes_what_is_in_sight() {
    let key = |c: app_doc::app_joint::CompId| app_ui::el::key(("comp", c.number()));
    let left = app_ui::el::key("left");
    let mut d = Desk::empty("large-list");
    put(&mut d, 900, How::Flat);
    d.go("wait 1500; key Shift F; wait 1500");
    let all: Vec<_> = d.app().mech().unwrap().components().iter().map(|c| c.id).collect();
    let made = |d: &Desk| all.iter().filter(|c| d.s.f.ui.rect(key(**c)).is_some()).count();
    assert!((20..120).contains(&made(&d)), "{} rows", made(&d));
    assert!(d.s.f.ui.rect(key(all[0])).is_some() && d.s.f.ui.rect(key(all[899])).is_none());
    // as high as if all of them were there
    let first = d.s.f.ui.rect(key(all[0])).unwrap();
    let inside = d.s.f.ui.tree.n.iter().find(|n| n.key == left).unwrap().inside;
    assert!(inside > 900.0 * 32.0 && inside < 900.0 * 32.0 + 500.0, "{inside}");
    // the wheel goes through all of it, and each row stands where it belongs
    d.s.f.moved(app_ui::geom::pt(first.mid().x, first.mid().y));
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..90 {
        d.s.f.wheel(400.0);
        let _ = d.s.f.tick();
        let at = d.s.f.ui.scrolls[&left];
        for (i, c) in all.iter().enumerate() { if let Some(r) = d.s.f.ui.rect(key(*c)) { assert!((r.y - (first.y + i as f32 * 32.0 - at)).abs() < 0.6, "row {i} at {} with {at}", r.y); if r.y > 100.0 && r.bottom() < d.s.size.h as f32 { seen.insert(i); } } }
    }
    assert!(seen.len() > 880 && seen.contains(&899), "{}", seen.len());
    // what is clicked on the stage is brought into sight in the list, from either end
    for at in [0.0, 1e9] {
        d.s.f.ui.scrolls.insert(left, at);
        d.s.f.app.dirty = true;
        d.go("wait 100; key Esc; wait 100");
        let b = d.s.f.ui.rect(left).unwrap();
        let c = all[450];
        d.s.f.app.asm_pick_on_stage(Some(crate::asm::On::Comp(c)), false);
        d.go("wait 300");
        let r = d.s.f.ui.rect(key(c)).expect("its row is not made");
        assert!(r.y >= b.y && r.bottom() <= b.bottom(), "{r:?} in {b:?}");
    }
}

/// Who pulls at something that cannot go that way has changed nothing, and the program does not wait for the end of it for ever.
#[test]
fn a_pull_in_vain_is_over_when_it_is_let_go() {
    let mut d = Desk::empty("large-vain");
    put(&mut d, 10, How::Groups);
    d.go("wait 1500");
    let (c, at) = { let m = d.app().mech().unwrap(); let c = m.components().last().unwrap().id; (c, m.world(c).at + Vec3::new(0.0, -4.0, 15.0)) };
    { let w = d.s.f.app.work_mut().unwrap(); (w.scene.cam.t, w.scene.cam.h, w.own_view) = (at, 60.0, false); w.moved = true; }
    d.go("wait 300");
    let p = d.on(at.x, at.y, at.z);
    let steps = d.app().work().unwrap().past.depth();
    d.s.f.moved(p);
    d.s.f.down(0);
    assert!(d.app().asm().unwrap().pull.as_ref().is_some_and(|q| q.comp == c), "it was not taken hold of");
    // its own hinge is where it is held, so it stays
    d.s.f.app.asm_mut().unwrap().doc.mech.set_ground(c, true).unwrap();
    for i in 1..5 { d.s.f.moved(app_ui::geom::pt(p.x + i as f32 * 9.0, p.y)); }
    d.s.f.release(0);
    assert!(d.app().asm().unwrap().pull.is_none() && !d.app().work().unwrap().past.is_open(), "it still goes on");
    d.go("wait 300");
    assert!(d.app().asm().unwrap().check.done);
    assert_eq!(d.app().work().unwrap().past.depth(), steps);
}

#[test]
#[ignore = "measures, and wants the computer for itself"]
fn measure() {
    let many: Vec<usize> = std::env::var("MANY").unwrap_or_else(|_| "100,1000,10000".into()).split(',').map(|n| n.parse().unwrap()).collect();
    let only = std::env::var("HOW").unwrap_or_default();
    let dir = std::env::var("KEEP").map_or_else(|_| std::env::temp_dir().join(format!("cad-large-{}", std::process::id())), PathBuf::from);
    std::fs::create_dir_all(&dir).unwrap();
    for how in [How::Groups, How::Flat, How::Nested] { if !only.is_empty() && only != format!("{how:?}") { continue; } for &n in &many {
        let p = made(&dir, n, how);
        println!("\n{n} parts, {how:?}, {:.1} MB", std::fs::metadata(&p).unwrap().len() as f64 / 1e6);
        let mut d = Desk::empty(&format!("large-{n}-{how:?}"));
        let mut l = vec![];
        let t = Instant::now();
        d.s.f.app.open_path(p);
        // until all of it stands on the stage
        let mut whole = 0.0;
        while whole == 0.0 {
            if let Some(o) = d.s.f.app.worker.wait(2) { d.s.f.app.got(o); }
            let b = Instant::now(); let _ = d.s.f.tick(); d.s.f.view(); d.s.held[0] = d.s.held[0].max(b.elapsed().as_secs_f64());
            if d.app().asm().is_some_and(|a| a.pieces.len() >= n) && d.app().shapes_ready() { whole = ms(t); }
            assert!(t.elapsed().as_secs() < 600, "it never opens");
        }
        l.push(Row { what: "opened, all parts seen", usual: whole, worst: d.s.held[0] * 1e3 });
        d.s.held = [0.0; 2];
        d.s.rest().unwrap();
        l.push(Row { what: "opened, all at rest", usual: ms(t), worst: d.s.held[0] * 1e3 });
        d.s.held = [0.0; 2];
        let (w, h) = (d.s.size.w as f32, d.s.size.h as f32);
        let at = |x: f32, y: f32| app_ui::geom::pt(w * x, h * y);
        d.go("key Shift F; wait 1000");
        each(&mut d, &mut l, "time goes by", 60, |d, _| d.s.f.ahead += 16.0);
        each(&mut d, &mut l, "pointer moves", 90, |d, i| d.s.f.moved(at(0.35 + i as f32 * 0.003, 0.4 + (i % 9) as f32 * 0.013)));
        each(&mut d, &mut l, "view turns", 60, |d, i| { if i == 0 { d.s.f.down(1); } d.s.f.moved(at(0.5 + i as f32 * 0.002, 0.5 + i as f32 * 0.001)); });
        d.s.f.release(1);
        d.go("wait 500");
        let on = (0..400).map(|i| at(0.3 + (i % 20) as f32 * 0.02, 0.3 + (i / 20) as f32 * 0.02)).find(|p| d.app().work().unwrap().comp_under(*p).is_some()).expect("nothing is seen");
        once(&mut d, &mut l, "click a part", |d| { d.go(&format!("click {} {}", on.x, on.y)); });
        assert_eq!(d.app().asm().unwrap().sel.len(), 1, "nothing was hit");
        once(&mut d, &mut l, "until it rests", |d| { d.go("wait 100"); });
        once(&mut d, &mut l, "let go of it", |d| { d.go("key Esc"); });
        d.go("wait 100");
        each(&mut d, &mut l, "list scrolled", 30, |d, i| { d.s.f.moved(at(0.05, 0.6)); d.s.f.wheel(if i % 2 == 0 { -400.0 } else { 390.0 }); });
        once(&mut d, &mut l, "one hidden", |d| { let c = d.app().mech().unwrap().components().last().unwrap().id; d.s.f.app.show_comp(c); let _ = d.s.f.tick(); d.s.f.view(); });
        d.go("wait 100");
        once(&mut d, &mut l, "undone", |d| { d.go("key Ctrl Z"); });
        d.go("wait 100");
        // the last one is pulled, if anything holds it so that it can move
        if how == How::Groups {
            let (c, at) = { let m = d.app().mech().unwrap(); let c = m.components().last().unwrap().id; (c, m.world(c).at + Vec3::new(0.0, -4.0, 15.0)) };
            { let w = d.s.f.app.work_mut().unwrap(); (w.scene.cam.t, w.scene.cam.h, w.own_view) = (at, 60.0, false); w.moved = true; }
            d.go("wait 300");
            let p = d.on(at.x, at.y, at.z);
            // wherever it is seen
            let p = (0..400).map(|i| app_ui::geom::pt(p.x + ((i % 20) - 10) as f32 * 12.0, p.y + ((i / 20) - 10) as f32 * 12.0)).find(|q| d.app().work().unwrap().comp_under(*q).is_some_and(|u| u.0 == c)).unwrap_or(p);
            d.s.f.moved(p);
            d.s.f.down(0);
            let holds = d.app().asm().unwrap().pull.is_some();
            each(&mut d, &mut l, "part pulled", 40, |d, i| d.s.f.moved(app_ui::geom::pt(p.x + i as f32 * 2.0, p.y + i as f32)));
            d.s.f.release(0);
            if !holds { println!("  the lever was not hit"); }
            d.go("wait 100");
        }
        once(&mut d, &mut l, "saved", |d| { d.s.f.app.file.touch(0.0); d.s.f.app.save_all(); });
        let of = |k: Option<usize>| { let it = d.app().work().unwrap().scene.items.iter().map(|i| match k.and_then(|k| i.mesh.far[k].get()) { Some(m) if !m.tri.is_empty() => m, _ => &*i.mesh }); it.fold((0, 0), |s, m| (s.0 + m.tri.len(), s.1 + m.edges.iter().map(|e| e.pts.len() - 1).sum::<usize>())) };
        println!("  triangles and pieces of lines: {:?}, simpler {:?}, far away {:?}", of(None), of(Some(0)), of(Some(1)));
        for r in &l { println!("  {:<24} {:9.2} ms  worst standstill {:9.2} ms", r.what, r.usual, r.worst); }
        if let Ok(p) = std::env::var("CARD") { d.go(&format!("wait 300; key F6; wait 800; shot {p}/{n}-{how:?}.png; time")); }
    } }
    if std::env::var("KEEP").is_err() { std::fs::remove_dir_all(&dir).ok(); }
}
