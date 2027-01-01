//! Where around the axis may the groove of a thread begin? Tries all places, with this kernel: `turns 20` in steps of 20
//! degrees. `turns sizes` cuts every size out of shafts and bores of many lengths, with the places the program tries.
use app_doc::names::Body as Name;
use app_doc::tables::SCREWS;
use app_engine::thread::{Winding, places};
use kern_math::{Frame, Point2, Vec3};
use kern_occt::Occt;
use kern_script::kernel::{BoolOp, Cancel, Ctx, Kernel, Profile, Seg2};
use rayon::prelude::*;

/// Every size as a shaft and as a nut, both hands, several lengths: which place works first, and what it takes away.
fn sizes() {
    let cx = Ctx::new(1, Cancel::new());
    let mut jobs = vec![];
    for s in &SCREWS { for hollow in [false, true] { for left in [false, true] { for l in [0.8, 1.37, 2.11, 3.0] { jobs.push((s, hollow, left, (s.d * l * 100.0).round() / 100.0)); } } } }
    let t = std::time::Instant::now();
    let all: Vec<_> = jobs.par_iter().map(|(s, hollow, left, h)| {
        let (r, crest) = (if *hollow { s.tap / 2.0 } else { s.d / 2.0 }, s.d / 2.0);
        let z = Vec3::Z;
        let x = if *hollow { z.any_perp().unwrap() } else { Vec3::X };
        let rod = |o: Vec3, r: f64, h: f64| Occt.extrude(&cx, &Profile { frame: Frame::new(o, z, x).unwrap(), outer: vec![Seg2::Circle { center: Point2::ZERO, r, ccw: true }], holes: vec![] }, z * h).unwrap();
        let body = if *hollow {
            let w = s.d * 2.0;
            let block = Occt.cuboid(&cx, &Frame::new(Vec3::new(-w / 2.0, -w / 2.0, 0.0), z, Vec3::X).unwrap(), Vec3::new(w, w, *h)).unwrap();
            Occt.boolean(&cx, BoolOp::Difference, &[&block], &[&rod(-z, r, h + 2.0)]).unwrap().remove(0)
        } else { rod(Vec3::ZERO, r, *h) };
        let was = Occt.mass(&body).unwrap().volume;
        let w = Winding { body: Name { step: 1, piece: 0 }, o: z * *h, d: -z, face: r, crest, root: crest - 0.613_434 * s.pitch, pitch: s.pitch, len: *h, left: *left, hollow: *hollow, turn: 0.0, open: (true, true), form: app_engine::thread::SCREW, lean: 0.0 };
        let hit = places(&w, w.around(w.o + x * r)).into_iter().enumerate().find_map(|(i, turn)| {
            let w = Winding { turn, ..w };
            let (p, path) = w.groove()?;
            let l = Occt.boolean(&cx, BoolOp::Difference, &[&body], &[&Occt.sweep(&cx, &p, &path).ok()?]).ok()?;
            if l.len() != 1 || !Occt.check(&l[0]).is_ok_and(|c| c.is_empty()) { return None; }
            let gone = was - Occt.mass(&l[0]).ok()?.volume;
            Some((i, gone / (w.takes(r) * h) - 1.0))
        });
        (format!("{} {} {}{h}", s.name, if *hollow { "nut" } else { "shaft" }, if *left { "left " } else { "" }), hit)
    }).collect();
    for (name, hit) in &all { match hit { None => println!("{name}: nothing works"), Some((i, off)) if *i > 0 || off.abs() > 3e-4 => println!("{name}: place {i}, takes {:+.5} % more", off * 100.0), _ => {} } }
    println!("{} of {} at the first place, {} not at all, {} s", all.iter().filter(|a| matches!(a.1, Some((0, _)))).count(), all.len(), all.iter().filter(|a| a.1.is_none()).count(), t.elapsed().as_secs());
}

fn main() {
    if std::env::args().nth(1).is_some_and(|a| a == "sizes") { return sizes(); }
    let cx = Ctx::new(1, Cancel::new());
    let step: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(20);
    let rod = |o: Vec3, z: Vec3, r: f64, h: f64| Occt.extrude(&cx, &Profile { frame: Frame::new(o, z, z.any_perp().unwrap()).unwrap(), outer: vec![Seg2::Circle { center: Point2::ZERO, r, ccw: true }], holes: vec![] }, z * h).unwrap();
    let base = Winding { body: Name { step: 1, piece: 0 }, o: Vec3::ZERO, d: Vec3::Z, face: 3.0, crest: 3.0, root: 3.0 - 0.613_434, pitch: 1.0, len: 12.0, left: false, hollow: false, turn: 0.0, open: (true, true), form: app_engine::thread::SCREW, lean: 0.0 };
    let mut jobs = vec![];
    for len in [12.0, 12.25, 12.5, 12.75] { for left in [false, true] { jobs.push((format!("shaft {len}{}", if left { " left" } else { "" }), rod(Vec3::ZERO, Vec3::Z, 3.0, len), Winding { len, left, ..base })); } }
    let cube = Occt.cuboid(&cx, &Frame::new(Vec3::ZERO, Vec3::Z, Vec3::X).unwrap(), Vec3::new(16.0, 16.0, 10.0));
    if let Ok(cube) = cube {
        let m = Occt.bounds(&cube).unwrap();
        let mid = (m.min + m.max) / 2.0;
        let hole = |deep: f64| Occt.boolean(&cx, BoolOp::Difference, &[&cube], &[&rod(Vec3::new(mid.x, mid.y, m.max.z - deep), Vec3::Z, 2.5, deep + 1.0)]).unwrap().remove(0);
        let nut = Winding { o: Vec3::new(mid.x, mid.y, m.max.z), d: -Vec3::Z, face: 2.5, hollow: true, ..base };
        let through = hole(11.0);
        for len in [10.0] { for left in [false, true] { jobs.push((format!("nut {len}{}", if left { " left" } else { "" }), through.clone(), Winding { len, left, ..nut })); } }
        let blind = hole(8.0);
        jobs.push(("blind 6 of 8".into(), blind.clone(), Winding { len: 6.0, open: (true, false), ..nut }));
        jobs.push(("blind 8 of 8".into(), blind, Winding { len: 8.0, open: (true, false), ..nut }));
    }
    let t0 = std::time::Instant::now();
    for (name, body, w) in &jobs {
        let t = std::time::Instant::now();
        let l: Vec<(usize, char)> = (0..360 / step).into_par_iter().map(|k| {
            let w = Winding { turn: (k * step) as f64, ..*w };
            let (p, path) = w.groove().unwrap();
            let c = match Occt.sweep(&cx, &p, &path) { Err(_) => 's', Ok(tool) => match Occt.boolean(&cx, BoolOp::Difference, &[body], &[&tool]) { Err(_) => '-', Ok(l) => if l.len() != 1 { 'n' } else if !Occt.check(&l[0]).is_ok_and(|c| c.is_empty()) { 'x' } else { '+' } } };
            (k * step, c)
        }).collect();
        println!("{name:16} {}   {} ms each of the {}", l.iter().map(|c| c.1).collect::<String>(), t.elapsed().as_millis() / l.len() as u128, l.len());
    }
    println!("{} s", t0.elapsed().as_secs());
}
