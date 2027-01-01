//! Whole jobs from parts to files, measured by a second way that knows nothing of the first.
use app_nest::cut::{Bridges, Job, Kind, Machine, Note, Process, Stuff, bill, job};
use app_nest::file::{For, dxf, lines, svg};
use app_nest::*;
use kern_math::Vec2;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

fn v(x: f64, y: f64) -> Vec2 { Vec2::new(x, y) }
fn poly(l: &[(f64, f64)]) -> Ring { Ring::corners(&l.iter().map(|p| v(p.0, p.1)).collect::<Vec<_>>()) }
fn part(name: &str, outer: Ring, holes: Vec<Ring>, count: usize) -> Part { Part { name: name.into(), outer, holes, count, ..Default::default() } }
fn sheet(w: f64, h: f64) -> Stock { Stock { name: format!("{w} x {h}"), w, h, count: None, price: w * h * 4e-5, rest: false } }
/// What a workshop has in one job: brackets, flanges, washers, gussets, slotted plates, hooks.
fn parts(k: usize) -> Vec<Part> {
    let slot = |x: f64, y: f64, l: f64, r: f64| Ring(vec![(v(x, y - r), 0.0), (v(x + l, y - r), 1.0), (v(x + l, y + r), 0.0), (v(x, y + r), 1.0)]);
    let c = |x: f64, y: f64, r: f64| Ring::circle(v(x, y), r);
    let mut plate = part("plate", poly(&[(0.0, 0.0), (180.0, 0.0), (180.0, 90.0), (0.0, 90.0)]), vec![c(12.0, 12.0, 4.5), c(168.0, 12.0, 4.5), slot(60.0, 45.0, 60.0, 9.0)], 2 * k);
    plate.marks = vec![Way(vec![(v(20.0, 70.0), 0.0), (v(60.0, 70.0), 0.0)])];
    vec![
        plate,
        part("angle", poly(&[(0.0, 0.0), (120.0, 0.0), (120.0, 30.0), (30.0, 30.0), (30.0, 100.0), (0.0, 100.0)]), vec![c(15.0, 85.0, 5.0), c(105.0, 15.0, 5.0)], 4 * k),
        part("flange", c(0.0, 0.0, 75.0), vec![c(0.0, 0.0, 45.0), c(60.0, 0.0, 4.0), c(-60.0, 0.0, 4.0), c(0.0, 60.0, 4.0), c(0.0, -60.0, 4.0)], 2 * k),
        part("washer", c(0.0, 0.0, 12.0), vec![c(0.0, 0.0, 5.25)], 6 * k),
        part("gusset", poly(&[(0.0, 0.0), (80.0, 0.0), (0.0, 80.0)]), vec![], 4 * k),
        part("hook", Ring(vec![(v(0.0, 0.0), 0.0), (v(60.0, 0.0), 1.0), (v(60.0, 40.0), 0.0), (v(40.0, 40.0), 0.0), (v(40.0, 30.0), 0.0), (v(55.0, 30.0), -0.6), (v(55.0, 12.0), 0.0), (v(0.0, 12.0), 0.0)]), vec![], 2 * k),
    ]
}
fn run(a: &Ask, secs: f64) -> Nest { nest(a, &Watch { stop: &AtomicBool::new(false), time: Duration::from_secs_f64(secs), better: &|_| {}, hands: 3 }) }
fn ask(parts: Vec<Part>, stock: Vec<Stock>, gap: f64) -> Ask { Ask { parts, stock, gap, edge: 5.0, inside: true, seed: 7 } }

/// Every place on the outlines, close together, against every other part.
fn measured(n: &Nest, a: &Ask) {
    for (i, s) in n.sheets.iter().enumerate() {
        let k = &a.stock[s.stock];
        let all: Vec<(Ring, Vec<Ring>, Vec<Vec2>)> = s.spots.iter().map(|q| { let p = &a.parts[q.part]; let r = p.outer.put(&q.at); let mut l = vec![]; for p in r.pieces() { let n = (p.long() / 0.5).ceil() as usize; l.extend((0..n).map(|i| p.at(i as f64 / n as f64))); } (r, p.holes.iter().map(|h| h.put(&q.at)).collect(), l) }).collect();
        for (x, (_, _, l)) in all.iter().enumerate() {
            assert!(l.iter().all(|p| p.x > a.edge - 0.01 && p.y > a.edge - 0.01 && p.x < k.w - a.edge + 0.01 && p.y < k.h - a.edge + 0.01), "sheet {i}, part {x} at the edge");
            for (y, (r, holes, _)) in all.iter().enumerate() { if x == y { continue; }
                let b = r.bounds().grown(a.gap);
                for p in l.iter().filter(|p| b.holds(**p)) {
                    assert!(r.far(*p) > a.gap - 0.01, "sheet {i}: {x} is {} from {y}", r.far(*p));
                    assert!(!r.holds(*p) || holes.iter().any(|h| h.holds(*p) && h.far(*p) > a.gap - 0.01), "sheet {i}: {x} lies in {y}");
                }
            }
        }
    }
}
/// The cutter must never touch what is to stay, everything has to come loose, and nothing may be cut off before its inside is done.
fn cuts_well(n: &Nest, a: &Ask, sheet: usize, j: &Job, m: &Machine) {
    let s = &n.sheets[sheet];
    let solid: Vec<(Ring, Vec<Ring>)> = s.spots.iter().map(|q| { let p = &a.parts[q.part]; (p.outer.put(&q.at), p.holes.iter().map(|h| h.put(&q.at)).collect()) }).collect();
    let mut gone = vec![false; s.spots.len()];
    let mut last = Kind::Mark;
    for c in &j.cuts {
        assert!(c.kind != Kind::Mark || last == Kind::Mark, "engraving comes first");
        last = c.kind;
        if c.kind == Kind::Mark { continue; }
        if let Some(i) = c.spot {
            assert!(!gone[i], "a part is cut after it came loose");
            if c.kind == Kind::Outer {
                gone[i] = true;
                assert_eq!(j.cuts.iter().filter(|k| k.kind == Kind::Inner && k.spot == Some(i)).count() + j.notes.iter().filter(|k| matches!(k, Note::Shut { spot, .. } if *spot == i)).count(), solid[i].1.len());
            }
            // a guest is out before the part around it goes
            if c.kind == Kind::Outer { for (g, q) in s.spots.iter().enumerate() { if q.inside.is_some_and(|h| h.0 == i) { assert!(gone[g]); } } }
        }
        for r in &c.runs {
            let on_line = r.lead.0.is_empty();
            for p in r.whole().points(0.02) {
                for (i, (o, h)) in solid.iter().enumerate() {
                    if !o.bounds().grown(m.kerf).holds(p) { continue; }
                    let far = std::iter::once(o).chain(h).map(|r| r.far(p)).fold(f64::INFINITY, f64::min);
                    let stays = o.holds(p) && !h.iter().any(|h| h.holds(p));
                    assert!(far > 0.5 * m.kerf - 0.01 && !stays, "{:?} of {:?} cuts {far} from {i}, on the line: {on_line}", c.kind, c.spot);
                }
            }
        }
    }
    assert!(gone.iter().all(|g| *g));
}

#[test]
fn two_hundred_parts_do_not_touch() {
    let a = ask(parts(10), vec![sheet(1500.0, 1000.0)], 4.0);
    assert_eq!(a.parts.iter().map(|p| p.count).sum::<usize>(), 200);
    // The search goes on until its time is over, so a slow computer gets more of it. What it has to reach stays the same.
    let guests = |n: &Nest| n.sheets.iter().flat_map(|s| &s.spots).filter(|s| s.inside.is_some()).count();
    let good = |n: &Nest| n.sheets.len() == 1 && n.share(&a) > 0.64 && guests(n) >= 30;
    let n = [12.0, 30.0].into_iter().map(|secs| run(&a, secs)).find(good).unwrap_or_else(|| run(&a, 75.0));
    assert_eq!(wrong(&n, &a), vec![]);
    measured(&n, &a);
    assert!(n.left.is_empty() && n.parts() == 200);
    let guests = guests(&n);
    if let Ok(d) = std::env::var("LOOK") { for i in 0..n.sheets.len() { std::fs::write(format!("{d}/{i}.svg"), svg(&n, &a, i, &job(&n, &a, i, &Machine::usual(Process::Laser, Stuff::Steel, 3.0)), For::Machine).replace("0.1\"", "1\"")).unwrap(); } }
    println!("200 parts: {} sheets, {:.1} % used, {guests} in holes of others, last sheet to {:.0} mm", n.sheets.len(), 100.0 * n.share(&a), n.sheets.last().unwrap().used);
    assert!(good(&n));
    for (process, thick) in [(Process::Laser, 3.0), (Process::Plasma, 3.0), (Process::Water, 3.0)] {
        let m = Machine { bridges: Bridges::All, trim: true, kerf: if process == Process::Plasma { 1.5 } else { 0.3 }, ..Machine::usual(process, Stuff::Steel, thick) };
        let jobs: Vec<Job> = (0..n.sheets.len()).map(|i| job(&n, &a, i, &m)).collect();
        for (i, j) in jobs.iter().enumerate() { cuts_well(&n, &a, i, j, &m); }
        let on_line = jobs.iter().flat_map(|j| &j.notes).filter(|n| matches!(n, Note::OnLine { .. })).count();
        let b = bill(&n, &a, &jobs, &m);
        println!("{process:?}: {:.0} min, {} starts, {:.1} m cut, {:.1} m without cutting, {on_line} on the line, {b:?}", b.secs / 60.0, jobs.iter().map(|j| j.starts).sum::<usize>(), jobs.iter().map(|j| j.cut).sum::<f64>() / 1e3, jobs.iter().map(|j| j.travel).sum::<f64>() / 1e3);
        assert!(on_line == 0, "{on_line}");
        for (i, j) in jobs.iter().enumerate() { for w in [For::Shop, For::Machine] { files(&n, &a, i, j, w); } }
    }
}
fn files(n: &Nest, a: &Ask, i: usize, j: &Job, w: For) {
    let (d, s) = (dxf(n, a, i, j, w), svg(n, a, i, j, w));
    let l = lines(n, a, i, j, w);
    let count = |k: &str| d.matches(&format!("  0\r\n{k}\r\n")).count();
    assert_eq!(count("POLYLINE") + count("CIRCLE") + count("LINE"), l.len());
    assert_eq!(s.matches("<path").count(), l.len());
    assert!(d.trim_end().ends_with("EOF") && !s.contains("NaN") && !d.contains("NaN"));
    if w == For::Shop { let holes: usize = n.sheets[i].spots.iter().map(|q| a.parts[q.part].holes.len()).sum(); assert_eq!(l.iter().filter(|l| l.closed).count(), holes + n.sheets[i].spots.len()); }
}

#[test]
fn rests_go_first_and_sheets_run_out() {
    let rest = Stock { name: "rest".into(), w: 400.0, h: 300.0, count: Some(1), price: 0.0, rest: true };
    let a = ask(parts(1), vec![sheet(1000.0, 500.0), rest.clone()], 3.0);
    let n = run(&a, 2.0);
    assert!(wrong(&n, &a).is_empty() && n.left.is_empty());
    assert_eq!(n.sheets[0].stock, 1, "the piece that is left is used first");
    // only that piece: what does not fit is said, not dropped
    let a = ask(parts(2), vec![rest], 3.0);
    let n = run(&a, 2.0);
    assert!(wrong(&n, &a).is_empty() && !n.left.is_empty() && n.parts() > 5, "{n:?}");
    // a part larger than every sheet
    let a = ask(vec![part("long", Ring::rect(3000.0, 20.0), vec![], 2), part("short", Ring::rect(30.0, 20.0), vec![], 2)], vec![sheet(1000.0, 500.0)], 3.0);
    let n = run(&a, 0.5);
    assert!(wrong(&n, &a).is_empty() && n.left == vec![(0, 2)] && n.parts() == 2, "{n:?}");
}

#[test]
fn turns_are_kept() {
    for t in [Turn::Fixed, Turn::Half, Turn::Quarter] {
        let mut l = parts(1);
        for p in &mut l { p.turn = t; }
        let a = ask(l, vec![sheet(1000.0, 500.0)], 3.0);
        let n = run(&a, 1.0);
        assert!(wrong(&n, &a).is_empty() && n.left.is_empty());
        for q in n.sheets.iter().flat_map(|s| &s.spots) {
            let step = match t { Turn::Fixed => 360.0, Turn::Half => 180.0, _ => 90.0 };
            let w = q.at.turn.to_degrees().rem_euclid(step);
            assert!(!q.at.over && w.min(step - w) < 1e-3, "{t:?}: {w}");
        }
    }
}

#[test]
fn a_cheaper_sheet_is_taken() {
    let l = vec![part("tile", Ring::rect(190.0, 190.0), vec![], 5)];
    let a = ask(l, vec![Stock { price: 100.0, ..sheet(2000.0, 1000.0) }, Stock { price: 20.0, ..sheet(650.0, 450.0) }], 5.0);
    let n = run(&a, 1.0);
    assert!(wrong(&n, &a).is_empty() && n.price(&a) == 20.0, "{n:?}");
}

#[test]
fn it_answers_at_once_and_stops_when_told() {
    let a = ask(parts(5), vec![sheet(1500.0, 1000.0)], 4.0);
    let (stop, heard) = (AtomicBool::new(false), AtomicUsize::new(0));
    let from = Instant::now();
    let better = |n: &Nest| { assert!(wrong(n, &a).is_empty()); if heard.fetch_add(1, Ordering::Relaxed) == 2 { stop.store(true, Ordering::Relaxed); } };
    let n = nest(&a, &Watch { stop: &stop, time: Duration::from_secs(600), better: &better, hands: 2 });
    assert!(from.elapsed().as_secs() < 30 && n.parts() == 100, "{:?}", from.elapsed());
}

#[test]
fn small_holes_are_told_and_marked() {
    let l = vec![part("p", Ring::rect(100.0, 60.0), vec![Ring::circle(v(20.0, 20.0), 0.6), Ring::circle(v(50.0, 20.0), 2.0), Ring::circle(v(80.0, 30.0), 10.0)], 1), part("comb", poly(&[(0.0, 0.0), (80.0, 0.0), (80.0, 40.0), (41.0, 40.0), (41.0, 10.0), (40.0, 10.0), (40.0, 40.0), (0.0, 40.0)]), vec![], 1)];
    let a = ask(l, vec![sheet(300.0, 200.0)], 8.0);
    let n = run(&a, 0.3);
    let m = Machine::usual(Process::Plasma, Stuff::Steel, 6.0);
    let j = job(&n, &a, 0, &m);
    cuts_well(&n, &a, 0, &j, &m);
    let p = n.sheets[0].spots.iter().position(|s| s.part == 0).unwrap();
    assert!(j.notes.iter().any(|k| matches!(k, Note::Shut { spot, hole: 0, .. } if *spot == p)) && j.notes.iter().any(|k| matches!(k, Note::Tiny { hole: 1, .. })) && j.notes.contains(&Note::Narrow { spot: 1 - p }), "{:?}", j.notes);
    assert_eq!(j.cuts.iter().filter(|c| c.kind == Kind::Mark).count(), 2);
    // with a laser all of it can be cut
    let m = Machine::usual(Process::Laser, Stuff::Steel, 1.0);
    let j = job(&n, &a, 0, &m);
    cuts_well(&n, &a, 0, &j, &m);
    assert_eq!(j.notes, vec![]);
}
