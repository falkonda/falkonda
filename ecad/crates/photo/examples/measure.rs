//! How much of known boards comes back from photos of them.
//!
//! `measure [scan] [blue|...] [gold] [turns=N] [keep=FOLDER] BOARD...` draws the photos first.
//! `measure real BOARD FRONT BACK [WIDTH]` takes real ones.
use ecad_board::Board;
use ecad_geom::Rect;
use ecad_photo::pic::Pic;
use ecad_photo::plane::Plane;
use ecad_photo::questions::Ask;
use ecad_photo::studio::{Dye, Metal, Shot, photo, subject};
use ecad_photo::whole::{Said, Whole, read};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// A pad of the real board: its net, where it is in millimetres from the corner, and on which sides.
struct Pad {
    net: String,
    name: String,
    at: (f64, f64),
    sides: [bool; 2],
}

struct Truth {
    edge: Rect,
    layers: Vec<ecad_gerber::nets::Islands>,
    holes: Vec<ecad_geom::Pt>,
    sizes: Vec<i32>,
}

fn truth(board: &Board) -> (Vec<Pad>, Truth) {
    use ecad_gerber::model::What;
    use ecad_gerber::names::{Level, Role};
    let set = ecad_gerber::compare::of_board(board, "board");
    // What counts is the copper that is there: boards can have connections that nobody laid yet.
    let bare: Vec<Vec<_>> = set.copper().map(|s| s.plot.objects.iter().cloned().map(|mut o| {
        o.tag.net = None;
        o
    }).collect()).collect();
    let joints: Vec<_> = set.bores.iter().flat_map(|b| &b.drills.holes).filter(|h| h.plated != Some(false))
        .map(|h| ecad_gerber::nets::Joint { at: ecad_gerber::set::middle(h), size: h.size, from: 0, to: bare.len() - 1 }).collect();
    let real = ecad_gerber::nets::find(&bare, &joints, &[]);
    let edge = ecad_gerber::edge::find(&set, None).area.bounds();
    let mut all: BTreeMap<(String, i32, i32), Pad> = BTreeMap::new();
    for (s, real) in set.copper().zip(&real.objects) {
        let side = match s.role {
            Some(Role::Copper(Level::Front)) => 0,
            Some(Role::Copper(Level::Back)) => 1,
            _ => continue,
        };
        for (o, real) in s.plot.objects.iter().zip(real) {
            let (What::Flash(at, _), Some((part, pad)), Some(net)) = (&o.what, &o.tag.pad, &o.tag.net) else { continue };
            if net.is_empty() {
                continue;
            }
            let mm = |v: i32, from: i32| f64::from(v - from) / 1e6;
            let p = all.entry((format!("{part}.{pad}"), at.x, at.y)).or_insert_with(|| Pad {
                net: if *real == 0 { format!("{net} {part}.{pad} alone {}", at.x) } else { format!("{net} {real}") },
                name: format!("{part}.{pad}"),
                at: (mm(at.x, edge.min.x), mm(at.y, edge.min.y)),
                sides: [false; 2],
            });
            p.sides[side] = true;
        }
    }
    let holes = joints.iter().map(|j| j.at).collect();
    let sizes = joints.iter().map(|j| j.size).collect();
    (all.into_values().collect(), Truth { edge, layers: bare.iter().map(|l| ecad_gerber::nets::Islands::new(l)).collect(), holes, sizes })
}

/// The shortest way through copper between two pads, told by the holes it takes and its narrowest places.
fn way(w: &Whole, t: &Truth, a: (f64, f64), b: (f64, f64), pa: &Pad, pb: &Pad) -> String {
    let layers = w.copper();
    let (wide, size) = (w.w, w.w * w.h);
    let side = |p: &Pad| usize::from(!p.sides[0]);
    let start = side(pa) * size + a.1 as usize * wide + a.0 as usize;
    let end = side(pb) * size + b.1 as usize * wide + b.0 as usize;
    let mut hop: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for j in &w.joints {
        let around: Vec<usize> = (0..2).flat_map(|l| (0..24).map(move |k| {
            let (sin, cos) = (f64::from(k) * 0.2618).sin_cos();
            l * size + (j.y + (j.r + 1.5) * sin) as usize * wide + (j.x + (j.r + 1.5) * cos) as usize
        })).filter(|i| *i < layers.len() * size).collect();
        around.iter().for_each(|i| hop.entry(*i).or_default().extend(&around));
    }
    let mut from = vec![u32::MAX; size * layers.len()];
    // The way whose weakest place is strongest.
    let value = |i: usize| (layers[i / size].v[i % size] * 1000.0) as u32;
    let mut best = vec![0u32; size * layers.len()];
    let mut next = std::collections::BinaryHeap::from([(1000u32, std::cmp::Reverse(0u32), start)]);
    (from[start], best[start]) = (start as u32, 1000);
    while let Some((least, std::cmp::Reverse(steps), i)) = next.pop() {
        if i == end { break; }
        if least < best[i] { continue; }
        let p = i % size;
        let near = [(p % wide > 0).then(|| i - 1), (p % wide + 1 < wide).then(|| i + 1), (p >= wide).then(|| i - wide), (p + wide < size).then(|| i + wide)];
        for n in near.into_iter().flatten().chain(hop.get(&i).into_iter().flatten().copied()) {
            let l = least.min(value(n));
            if l > best[n] && layers[n / size].v[n % size] > 0.5 {
                (from[n], best[n]) = (i as u32, l);
                next.push((l, std::cmp::Reverse(steps + 1), n));
            }
        }
    }
    if from[end] == u32::MAX { return "no way".into(); }
    let mut path = vec![end];
    while let Some(l) = path.last().copied().filter(|l| *l != start) { path.push(from[l] as usize); }
    let mm = |i: usize| format!("{}({:.1}, {:.1})", ["front ", "back "][i / size], (i % size % wide) as f64 / w.per_mm, (i % size / wide) as f64 / w.per_mm);
    let (sx, sy) = (f64::from(t.edge.max.x - t.edge.min.x) / w.w as f64, f64::from(t.edge.max.y - t.edge.min.y) / w.h as f64);
    let real = |i: usize| t.layers[i / size].at(ecad_geom::pt(t.edge.min.x + ((i % size % wide) as f64 * sx) as i32, t.edge.min.y + ((i % size / wide) as f64 * sy) as i32));
    let mut told = Vec::new();
    let mut last = None;
    for i in path.iter().rev() {
        let Some(now) = real(*i) else { continue };
        if let Some((n, j)) = last
            && (n, j / size) != (now, i / size)
        {
            if j / size == i / size {
                // The weakest place on the way is where a question would be.
                let near = path.iter().filter(|q| (**q / size == i / size) && ((**q % size % wide) as f64 - (i % size % wide) as f64).hypot((**q % size / wide) as f64 - (i % size / wide) as f64) < w.per_mm * 0.5);
                let weak = near.map(|q| layers[q / size].v[q % size]).fold(1.0, f32::min);
                let hidden = w.sides[i / size].seen.print.v[i % size];
                told.push(format!("bridge {} weakest {weak:.2}{}", mm(*i), if hidden { " under print" } else { "" }));
            } else if !t.holes.iter().any(|h| {
                let p = ((f64::from(h.x - t.edge.min.x)) / sx, f64::from(h.y - t.edge.min.y) / sy);
                (p.0 - (i % size % wide) as f64).hypot(p.1 - (i % size / wide) as f64) < w.per_mm * 0.8
            }) {
                told.push(format!("no hole {}", mm(*i)));
            }
        }
        last = Some((now, *i));
    }
    told.truncate(5);
    told.join(" ")
}

/// Where the real copper between two pads of one net is missing in what came back.
fn gap(w: &Whole, t: &Truth, a: (f64, f64), b: (f64, f64), pa: &Pad, pb: &Pad) -> String {
    let layers = w.copper();
    let (wide, size) = (w.w, w.w * w.h);
    let side = |p: &Pad| usize::from(!p.sides[0]);
    let start = side(pa) * size + a.1 as usize * wide + a.0 as usize;
    let end = side(pb) * size + b.1 as usize * wide + b.0 as usize;
    let (sx, sy) = (f64::from(t.edge.max.x - t.edge.min.x) / w.w as f64, f64::from(t.edge.max.y - t.edge.min.y) / w.h as f64);
    let real = |i: usize| t.layers[i / size].at(ecad_geom::pt(t.edge.min.x + ((i % size % wide) as f64 * sx) as i32, t.edge.min.y + ((i % size / wide) as f64 * sy) as i32));
    let mut hop: BTreeMap<usize, Vec<(usize, bool)>> = BTreeMap::new();
    for h in &t.holes {
        let (x, y) = (f64::from(h.x - t.edge.min.x) / sx, f64::from(h.y - t.edge.min.y) / sy);
        let known = w.joints.iter().any(|j| (j.x - x).hypot(j.y - y) < w.per_mm * 0.15);
        let around: Vec<usize> = (0..2).flat_map(|l| (0..240).map(move |k| {
            let (sin, cos) = (f64::from(k) * 0.2618).sin_cos();
            let r = w.per_mm * 0.1 * f64::from(k / 24);
            l * size + (y + r * sin) as usize * wide + (x + r * cos) as usize
        })).filter(|i| *i < layers.len() * size).collect();
        let here = around.iter().copied().find(|i| *i < size && real(*i).is_some()).zip(around.iter().copied().find(|i| *i >= size && real(*i).is_some()));
        if let Some((a, b)) = here {
            hop.entry(a).or_default().push((b, known));
            hop.entry(b).or_default().push((a, known));
        }
    }
    let mut from = vec![u32::MAX; size * layers.len()];
    let mut cost = vec![u32::MAX; size * layers.len()];
    let mut is_real: Vec<Option<bool>> = vec![None; size * layers.len()];
    let mut next = std::collections::VecDeque::from([start]);
    (from[start], cost[start]) = (start as u32, 0);
    while let Some(i) = next.pop_front() {
        if i == end { break; }
        let p = i % size;
        let near = [(p % wide > 0).then(|| i - 1), (p % wide + 1 < wide).then(|| i + 1), (p >= wide).then(|| i - wide), (p + wide < size).then(|| i + wide)];
        for (n, known) in near.into_iter().flatten().map(|n| (n, true)).chain(hop.get(&i).into_iter().flatten().copied()) {
            if !*is_real[n].get_or_insert_with(|| real(n).is_some()) { continue; }
            let more = u32::from(layers[n / size].v[n % size] <= 0.5) + if known { 0 } else { 10 };
            if cost[i] + more < cost[n] {
                cost[n] = cost[i] + more;
                from[n] = i as u32;
                if more == 0 { next.push_front(n) } else { next.push_back(n) }
            }
        }
    }
    if from[end] == u32::MAX { return "no way".into(); }
    let mut path = vec![end];
    while let Some(l) = path.last().copied().filter(|l| *l != start) { path.push(from[l] as usize); }
    let mm = |i: usize| format!("{}({:.1}, {:.1})", ["front ", "back "][i / size], (i % size % wide) as f64 / w.per_mm, (i % size / wide) as f64 / w.per_mm);
    let mut told: Vec<String> = Vec::new();
    let mut was = false;
    for p in path.windows(2) {
        let now = layers[p[0] / size].v[p[0] % size] <= 0.5;
        if now && !was {
            let s = &w.sides[p[0] / size].seen;
            told.push(format!("{} value {:.2}{}", mm(p[0]), layers[p[0] / size].v[p[0] % size], if s.print.v[p[0] % size] { " under print" } else { "" }));
        }
        was = now;
        if p[0] / size != p[1] / size && cost[p[0]] - cost[p[1]] > 9 { told.push(format!("no hole {}", mm(p[0]))); }
    }
    told.truncate(5);
    told.join(" ")
}

#[derive(Default, Clone, Copy, Debug)]
struct Score {
    links: usize,
    right: usize,
    wrong: usize,
    doubts: usize,
    /// Links that are missing or wrong where a question is asked.
    pads: usize,
    lost: usize,
}

/// Each net with n pads is n - 1 links. Nets that came back in k pieces miss k - 1 of them, and each piece that
/// holds pads of k nets has k - 1 links too many.
fn score(w: &Whole, t: &Truth, pads: &[Pad], place: &dyn Fn((f64, f64)) -> (f64, f64), tell: bool) -> Score {
    let layers = w.copper();
    let found = |p: &Pad| {
        let (x, y) = place(p.at);
        (0..layers.len()).filter(|s| p.sides[*s]).find_map(|s| w.nets.at(&layers, s, x, y, w.per_mm * 0.25))
    };
    let mut of: BTreeMap<&str, Vec<(Option<u32>, &Pad)>> = BTreeMap::new();
    let mut back: BTreeMap<u32, BTreeMap<&str, Vec<&Pad>>> = BTreeMap::new();
    let mut out = Score { doubts: w.nets.doubts.len(), pads: pads.len(), ..Score::default() };
    for p in pads {
        let n = found(p);
        out.lost += usize::from(n.is_none());
        of.entry(&p.net).or_default().push((n, p));
        if let Some(n) = n {
            back.entry(n).or_default().entry(&p.net).or_default().push(p);
        }
    }
    for (net, all) in &of {
        let pieces = all.iter().filter_map(|p| p.0).collect::<BTreeSet<_>>().len() + all.iter().filter(|p| p.0.is_none()).count();
        out.links += all.len() - 1;
        out.right += all.len() - pieces;
        if tell && pieces > 1 {
            let mut groups: BTreeMap<Option<u32>, Vec<String>> = BTreeMap::new();
            all.iter().for_each(|(n, p)| groups.entry(*n).or_default().push(format!("{} ({:.1}, {:.1})", p.name, p.at.0, p.at.1)));
            let mut g: Vec<_> = groups.into_values().collect();
            g.sort_by_key(|g| std::cmp::Reverse(g.len()));
            let at = |n: Option<u32>| all.iter().find(|p| p.0 == n).expect("one").1;
            let most = all.iter().map(|p| p.0).filter(Option::is_some).max_by_key(|n| all.iter().filter(|p| p.0 == *n).count()).flatten();
            let rest: BTreeSet<Option<u32>> = all.iter().map(|p| p.0).filter(|n| *n != most && n.is_some()).collect();
            for other in rest.iter().take(4) {
                let (a, b) = (at(most), at(*other));
                println!("      gap {} to {}: {}", a.name, b.name, gap(w, t, place(a.at), place(b.at), a, b));
            }
            println!("    {net} in {pieces} pieces: {}", g[1..].iter().take(6).map(|g| g[..g.len().min(4)].join(" ")).collect::<Vec<_>>().join(" | "));
        }
    }
    for nets in back.values() {
        out.wrong += nets.len() - 1;
        if tell && nets.len() > 1 {
            println!("    one piece: {}", nets.iter().take(8).map(|(n, p)| format!("{n} {} ({:.1}, {:.1})", p[0].name, p[0].at.0, p[0].at.1)).collect::<Vec<_>>().join(" | "));
            let all: Vec<&Pad> = nets.values().map(|p| p[0]).collect();
            for other in all[1..].iter().take(6) {
                println!("      {} to {}: {}", all[0].name, other.name, way(w, t, place(all[0].at), place(other.at), all[0], other));
            }
        }
    }
    out
}

/// How many of the real parts were found with all their pads, and how many of their pins have the right number.
/// The same as [`score`] for the board file that was made: what its copper really joins.
fn made(path: &str, folder: &str, w: Whole, pads: &[Pad], scale: (f64, f64), true_board: &Board) {
    let name = Path::new(path).file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let time = std::time::Instant::now();
    let found = ecad_photo::design::made(&name, w, &[]);
    let written = found.import.write();
    let folder = Path::new(folder).join(&name);
    std::fs::create_dir_all(&folder).expect("a folder");
    written.save(&folder).expect("files");
    let board = Board::open(&folder.join(format!("{name}.kicad_pcb"))).expect("our own board");
    let (_, real) = truth(&board);
    // What is seen and not in the file is purple, what is only in the file is cyan.
    let size = (f64::from(real.edge.max.x - real.edge.min.x), f64::from(real.edge.max.y - real.edge.min.y));
    for (side, s) in found.whole.sides.iter().enumerate().filter(|_| std::env::var("PICS").is_ok()) {
        let (ww, hh) = (found.whole.w, found.whole.h);
        let px: Vec<[f32; 3]> = (0..ww * hh).map(|i| {
            let (x, y) = ((i % ww) as f64 + 0.5, (i / ww) as f64 + 0.5);
            let q = ecad_geom::pt(real.edge.min.x + (x / ww as f64 * size.0) as i32, real.edge.min.y + (y / hh as f64 * size.1) as i32);
            let n = real.layers[side].at(q);
            let hole = found.whole.joints.iter().any(|j| (j.x - x).hypot(j.y - y) < j.r + 1.5);
            match (s.seen.copper.v[i] > 0.5, n) {
                _ if hole => [0.0, 0.0, 0.0],
                (true, None) => [1.0, 0.0, 1.0],
                (false, Some(_)) => [0.0, 1.0, 1.0],
                (true, Some(n)) => { let h = (n * 7919 % 255) as f32 / 255.0; [0.25 + h * 0.4, 0.3 + (h * 3.0).fract() * 0.4, 0.2 + (h * 7.0).fract() * 0.3] }
                _ => [0.05, 0.05, 0.05],
            }
        }).collect();
        std::fs::write(folder.join(format!("{side}.png")), Pic { w: ww, h: hh, px }.png()).expect("a file");
    }
    let mut of: BTreeMap<&str, BTreeMap<String, usize>> = BTreeMap::new();
    let mut back: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
    let mut off = 0;
    // Islands of both sides, as one where a hole joins them.
    let first = real.layers[0].all.polygons.len();
    let mut root: Vec<usize> = (0..first + real.layers[1].all.polygons.len()).collect();
    fn top(root: &[usize], mut i: usize) -> usize {
        while root[i] != i {
            i = root[i];
        }
        i
    }
    for (at, size) in real.holes.iter().zip(&real.sizes) {
        if let (Some(a), Some(b)) = (real.layers[0].around(*at, *size), real.layers[1].around(*at, *size)) {
            let (a, b) = (top(&root, a), top(&root, b + first));
            root[a] = b;
        }
    }
    let mut told: BTreeMap<(&str, usize), Vec<String>> = BTreeMap::new();
    for p in pads {
        let at = ecad_geom::pt(real.edge.min.x + (p.at.0 * scale.0 * 1e6) as i32, real.edge.min.y + (p.at.1 * scale.1 * 1e6) as i32);
        // Beside the hole, if there is one.
        let net = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)].iter().flat_map(|d| [0, 300_000, 600_000].map(|r| at + ecad_geom::pt(d.0 * r, d.1 * r)))
            .find_map(|q| (0..2).filter(|s| p.sides[*s]).find_map(|s| real.layers[s].at(q).map(|n| top(&root, n + s * first))));
        let key = match net {
            Some(n) => {
                back.entry(n).or_default().insert(&p.net);
                told.entry((&p.net, n)).or_default().push(format!("{} ({:.1}, {:.1})", p.name, p.at.0, p.at.1));
                n.to_string()
            }
            None => {
                off += 1;
                format!("none {}", p.name)
            }
        };
        *of.entry(&p.net).or_default().entry(key).or_default() += 1;
    }
    let links: usize = of.values().map(|v| v.values().sum::<usize>() - 1).sum();
    let missed: usize = of.values().map(|v| v.len() - 1).sum();
    let wrong: usize = back.values().map(|v| v.len() - 1).sum();
    for (net, v) in of.iter().filter(|(_, v)| v.len() > 1 && std::env::var("GAPS").is_ok()) {
        println!("    apart: {net}: {}", v.keys().filter_map(|k| told.get(&(*net, k.parse().ok()?))).map(|v| v[..v.len().min(3)].join(" ")).collect::<Vec<_>>().join(" | "));
    }
    // The name of the part on whose pads most pads of the real one lie.
    let (mut right, mut sure, mut bad, mut asked, mut none) = (0, 0, Vec::new(), Vec::new(), 0);
    for f in &true_board.footprints {
        let Some(t) = f.texts.iter().find(|t| t.visible && t.field.as_deref() == Some("Reference") && t.layer.name().ends_with("SilkS")) else { continue };
        let mut hits: BTreeMap<usize, usize> = BTreeMap::new();
        for p in pads.iter().filter(|p| p.name.rsplit_once('.').is_some_and(|n| n.0 == f.reference())) {
            let at = (p.at.0 * scale.0, p.at.1 * scale.1);
            let near = (0..found.pieces.pads.len()).map(|n| (n, (found.pieces.pads[n].at.0 - at.0).hypot(found.pieces.pads[n].at.1 - at.1))).min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((n, _)) = near.filter(|n| n.1 < 0.5)
                && let Some(k) = found.parts.iter().position(|q| q.pads.iter().any(|(i, _)| *i == n))
            {
                *hits.entry(k).or_default() += 1;
            }
        }
        match hits.iter().max_by_key(|h| h.1).map(|(k, _)| found.labels.get(k)) {
            Some(Some(l)) if l.text == t.text => { right += 1; sure += usize::from(l.is_sure); }
            Some(Some(l)) if l.is_sure => bad.push(format!("{} as {}", t.text, l.text)),
            Some(Some(l)) => asked.push(format!("{} as {}", t.text, l.text)),
            _ => none += 1,
        }
    }
    println!("  parts: names {right} right ({sure} sure), {} wrong and sure, {} wrong and unsure, {none} none | {} | {}", bad.len(), asked.len(), bad.join(", "), asked.join(", "));
    println!("  in the board file: {} of {links} connections right ({:.1} %), {wrong} too many, {off} pads without copper ({:.1?})", links - missed, 100.0 * (links - missed) as f64 / links.max(1) as f64, time.elapsed());
}

/// What somebody with the board in hand says to a question about copper.
fn truly(t: &Truth, w: &Whole, q: &ecad_photo::questions::Question) -> ecad_photo::questions::Answer {
    let (sx, sy) = (f64::from(t.edge.max.x - t.edge.min.x) / w.w as f64 * w.per_mm, f64::from(t.edge.max.y - t.edge.min.y) / w.h as f64 * w.per_mm);
    // Islands of both sides, as one where a hole joins them.
    let first = t.layers[0].all.polygons.len();
    let mut root: Vec<usize> = (0..first + t.layers[1].all.polygons.len()).collect();
    fn top(root: &[usize], mut i: usize) -> usize {
        while root[i] != i { i = root[i]; }
        i
    }
    for (at, size) in t.holes.iter().zip(&t.sizes) {
        if let (Some(a), Some(b)) = (t.layers[0].around(*at, *size), t.layers[1].around(*at, *size)) {
            let (a, b) = (top(&root, a), top(&root, b + first));
            root[a] = b;
        }
    }
    let net = |(back, at): (bool, (f64, f64))| [0.0, 0.1, 0.3, 0.5, 0.8].iter().find_map(|r| (0..8).find_map(|k| {
        let (sin, cos) = (f64::from(k) * 0.7854).sin_cos();
        let p = ecad_geom::pt(t.edge.min.x + ((at.0 + r * cos) * sx) as i32, t.edge.min.y + ((at.1 + r * sin) * sy) as i32);
        t.layers[usize::from(back)].at(p).map(|n| top(&root, n + usize::from(back) * first))
    }));
    let Ask::Joined { pads, .. } = &q.ask else { unreachable!() };
    q.say(net(pads[0]).is_some() && net(pads[0]) == net(pads[1])).expect("yes or no")
}

/// How many of the printed names of parts are read right.
fn letters(board: &Board, edge: Rect, w: &Whole, scale: (f64, f64)) {
    let time = std::time::Instant::now();
    let inks: Vec<_> = w.sides.iter().map(|s| ecad_photo::letters::sharp(&s.pic, &s.seen.print, &s.seen.lacquer, w.per_mm)).collect();
    let words: Vec<_> = inks.iter().enumerate().flat_map(|(n, s)| ecad_photo::letters::read(s, &w.sides[n].seen.metal, n == 1, w.per_mm)).collect();
    let took = time.elapsed();
    if let Ok(folder) = std::env::var("PRINT") {
        for (n, s) in inks.iter().enumerate() {
            let m = if n == 1 { Pic { w: w.w, h: w.h, px: s.v.iter().map(|v| [f32::from(u8::from(*v)); 3]).collect() }.mirrored() } else { Pic { w: w.w, h: w.h, px: s.v.iter().map(|v| [f32::from(u8::from(*v)); 3]).collect() } };
            std::fs::write(format!("{folder}/print{n}.png"), m.png()).expect("a file");
        }
    }
    let (mut right, mut sure, mut wrong, mut asked, mut none) = (0, 0, 0, 0, Vec::new());
    let mut told = Vec::new();
    for f in &board.footprints {
        for t in f.texts.iter().filter(|t| t.visible && t.field.as_deref() == Some("Reference") && (t.layer.name() == "F.SilkS" || t.layer.name() == "B.SilkS")) {
            let at = (f64::from(t.position.x - edge.min.x) / 1e6 * scale.0, f64::from(t.position.y - edge.min.y) / 1e6 * scale.1);
            let back = t.layer.name() == "B.SilkS";
            let near = words.iter().filter(|o| o.back == back).map(|o| ((o.at.0 - at.0).hypot(o.at.1 - at.1), o)).filter(|o| o.0 < 1.0).min_by(|a, b| a.0.total_cmp(&b.0));
            match near {
                Some((_, o)) if o.text == t.text => { right += 1; sure += usize::from(o.is_sure()) }
                Some((_, o)) => {
                    if o.is_sure() { wrong += 1 } else { asked += 1 }
                    told.push(format!("{}{} read {}/{} off {:.3} ahead {:.3} {:.0}° at ({:.1}, {:.1})", if o.is_sure() { "SURE " } else { "" }, t.text, o.text, o.plain, o.off, o.ahead, o.turn, at.0, at.1));
                }
                None => none.push(format!("{} ({:.1}, {:.1}) {:.1}", t.text, at.0, at.1, f64::from(t.size.y) / 1e6)),
            }
        }
    }
    println!("  names: {right} right ({sure} of them sure), {wrong} wrong, {asked} unsure and wrong, {} not read, {} words ({took:.1?})", none.len(), words.len());
    println!("    names wrong: {}", told.join("; "));
    println!("    names not read: {}", none.join(", "));
    if std::env::var("WORDS").is_ok() { println!("    words: {}", words.iter().map(|o| format!("{}/{} {:.3} ({:.1}, {:.1}){}", o.text, o.plain, o.off, o.at.0, o.at.1, if o.back { " back" } else { "" })).collect::<Vec<_>>().join(", ")) }
}

fn parts(board: &Board, truth: &[Pad], w: &Whole, shapes: &[ecad_photo::parts::Shape], scale: (f64, f64), tell: bool) {
    let time = std::time::Instant::now();
    let pieces = ecad_photo::pieces::find(w);
    let first = time.elapsed();
    let found = ecad_photo::parts::find(&pieces, shapes);
    println!("  {} pads, {} vias, {} holes, {} tracks, {} areas ({first:.1?}); {} parts ({:.1?})", pieces.pads.len(), pieces.vias.len(), pieces.holes.len(), pieces.tracks.len(), pieces.areas.len(), found.len(), time.elapsed() - first);
    let mut of: BTreeMap<usize, (usize, &str)> = BTreeMap::new();
    for (n, p) in found.iter().enumerate() {
        p.pads.iter().for_each(|(i, name)| _ = of.insert(*i, (n, name)));
    }
    // The board's own places against those from the corner.
    let edge = board.footprints.iter().flat_map(|f| f.pads.iter().map(move |p| (f, p))).find_map(|(f, p)| {
        let same = truth.iter().filter(|t| t.name == format!("{}.{}", f.reference(), p.number)).collect::<Vec<_>>();
        (same.len() == 1).then(|| (f64::from(p.position.x) / 1e6 - same[0].at.0, f64::from(p.position.y) / 1e6 - same[0].at.1))
    }).unwrap_or_default();
    let (mut all, mut whole, mut pins, mut right, mut same) = (0, 0, 0, 0, 0);
    if std::env::var("PADS").is_ok() { println!("edge {edge:?} scale {scale:?}; first pads {:?}", pieces.pads.iter().take(4).map(|p| p.at).collect::<Vec<_>>()); }
    for f in &board.footprints {
        let Some(shape) = ecad_photo::parts::Shape::of(&f.lib_id, f) else { continue };
        let mut hits: BTreeMap<Option<usize>, Vec<(&str, &str)>> = BTreeMap::new();
        for p in &shape.pads {
            let at = ((p.at.0 - edge.0) * scale.0, (p.at.1 - edge.1) * scale.1);
            if std::env::var("PADS").is_ok_and(|v| v == f.reference()) {
                println!("      {} at {at:.2?}", p.number);
                for q in pieces.pads.iter().filter(|q| (q.at.0 - at.0).hypot(q.at.1 - at.1) < 0.5) {
                    println!("      {} real ({:.2}, {:.2}) {:.2} x {:.2} at {:.0}° hole {:.2?}: seen ({:.2}, {:.2}) {:.2} x {:.2} at {:.0}° {:?} hole {:.2?} {:?}", p.number, at.0, at.1, p.size.0, p.size.1, p.angle, p.hole, q.at.0, q.at.1, q.size.0, q.size.1, q.angle, q.form, q.hole, q.sides);
                }
            }
            let near = (0..pieces.pads.len()).map(|n| (n, (pieces.pads[n].at.0 - at.0).hypot(pieces.pads[n].at.1 - at.1))).min_by(|a, b| a.1.total_cmp(&b.1));
            let hit = near.filter(|n| n.1 < 0.4).and_then(|n| of.get(&n.0));
            hits.entry(hit.map(|h| h.0)).or_default().push((&p.number, hit.map_or("", |h| h.1)));
        }
        all += 1;
        pins += shape.pads.len();
        let best = hits.iter().filter(|(k, _)| k.is_some()).max_by_key(|(_, v)| v.len());
        let Some((Some(n), v)) = best else {
            if tell { println!("    {} {} ({} pads): nothing", f.reference(), f.lib_id, shape.pads.len()) }
            continue;
        };
        let is_whole = v.len() == shape.pads.len() && found[*n].pads.len() == v.len();
        // Parts with two equal pads and numbers either way.
        let good = v.iter().filter(|(a, b)| a == b).count();
        let name = f.lib_id.rsplit(':').next().unwrap_or_default();
        let named = std::iter::once(&found[*n].id).chain(&found[*n].alike).any(|i| i.rsplit(':').next() == Some(name));
        whole += usize::from(is_whole);
        right += if v.len() == 2 && found[*n].turns { 2 } else { good };
        same += usize::from(named);
        let even = v.len() == 2 && shape.pads[0].size == shape.pads[1].size;
        if tell && (!is_whole || good < v.len() && !even) {
            let p = &found[*n];
            println!("    {} {} ({} pads): {} of {} in {} ({} pads, {:.0}°, gain {:.2}, print {:.2?}, turns {}), {good} numbers right", f.reference(), f.lib_id, shape.pads.len(), v.len(), shape.pads.len(), p.id, p.pads.len(), p.angle, p.gain, p.print, p.turns);
        }
    }
    println!("  parts: {whole} of {all} with just their pads, {same} by name, {right} of {pins} pins numbered right");
}

fn main() {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let has = |w: &str| all.iter().any(|a| a == w);
    let value = |w: &str| all.iter().find_map(|a| a.strip_prefix(w).map(str::to_owned));
    let tell = has("tell");
    let keep = value("keep=");
    if has("real") {
        let files: Vec<&String> = all.iter().filter(|a| !["real", "tell"].contains(&a.as_str()) && !a.contains('=')).collect();
        let board = Board::open(Path::new(files[0])).expect("a board");
        let (pads, real) = truth(&board);
        let edge = real.edge;
        let pic = |p: &str| Pic::read(&std::fs::read(p).expect("a file")).expect("a picture");
        let (front, back) = (pic(files[1]), pic(files[2]));
        let wide = (edge.max.x - edge.min.x) as f64 / 1e6;
        let high = (edge.max.y - edge.min.y) as f64 / 1e6;
        let w = read(&front, Some(&back), &Said { width: (!has("nosize")).then_some(wide), ..Said::default() }).expect("a board");
        report(files[0], &w, keep.as_deref());
        let (sx, sy) = (w.w as f64 / wide, w.h as f64 / high);
        // The photo can lie with any side up.
        let best = [0.0, 180.0].map(|t| {
            let m = Plane::moved(-wide / 2.0, -high / 2.0).then(&Plane::turned(t)).then(&Plane::moved(wide / 2.0, high / 2.0)).then(&Plane::scaled(sx, sy));
            (score(&w, &real, &pads, &|p| m.at(p), false), m)
        });
        let (s, m) = best.into_iter().max_by_key(|(s, _)| s.right as i64 - s.wrong as i64).expect("two");
        score(&w, &real, &pads, &|p| m.at(p), tell);
        println!("  {}", line(&s));
        return;
    }
    let mut shot = if has("scan") { Shot::scan() } else { Shot::default() };
    for (name, dye) in [("blue", Dye::Blue), ("red", Dye::Red), ("black", Dye::Black), ("white", Dye::White), ("purple", Dye::Purple)] {
        if has(name) {
            shot.dye = dye;
        }
    }
    if has("gold") {
        shot.metal = Metal::Gold;
    }
    let shapes = if has("parts") { ecad_photo::parts::shapes() } else { Vec::new() };
    let turns: u64 = value("turns=").and_then(|v| v.parse().ok()).unwrap_or(1);
    let mut sum = Score::default();
    let shots = std::path::PathBuf::from(value("shots=").unwrap_or_else(|| "/tmp/shots".into()));
    for path in all.iter().filter(|a| a.ends_with(".kicad_pcb")) {
        let board = Board::open(Path::new(path)).expect("a board");
        let set = ecad_gerber::compare::of_board(&board, "board");
        let (pads, real) = truth(&board);
        let edge = real.edge;
        let (wide, high) = ((edge.max.x - edge.min.x) as f64 / 1e6, (edge.max.y - edge.min.y) as f64 / 1e6);
        let fine = (shot.size as f64 / wide.max(high)).clamp(15.0, 50.0);
        for t in 0..turns {
            let own = [shot.varied(t * 2 + 11), shot.varied(t * 2 + 12)];
            let pics = [false, true].map(|b| {
                let s = &own[usize::from(b)];
                // As a file has it. Drawing takes long, so they are kept.
                let name = format!("{}-{:?}-{:?}-{}-{}.jpg", Path::new(path).file_stem().unwrap_or_default().to_string_lossy(), s.dye, s.metal, if has("scan") { "scan" } else { "photo" }, s.seed);
                let file = shots.join(name);
                if !file.exists() {
                    std::fs::create_dir_all(&shots).expect("a folder");
                    std::fs::write(&file, photo(&subject(&set, b, fine, s), s).0.jpeg(s.quality)).expect("a file");
                }
                Pic::read(&std::fs::read(&file).expect("a file")).expect("a picture")
            });
            let time = std::time::Instant::now();
            let mut w = match read(&pics[0], Some(&pics[1]), &Said { width: (!has("nosize")).then_some(wide), ..Said::default() }) {
                Ok(w) => w,
                Err(e) => {
                    println!("{path}: {e}");
                    continue;
                }
            };
            report(path, &w, keep.as_deref());
            if has("dots") {
                w.sides.iter().enumerate().for_each(|(i, s)| s.dots.iter().for_each(|d| println!("    {i} {:.2} {:.2} r {:.2} {} {:.2}", d.x / w.per_mm, d.y / w.per_mm, d.r / w.per_mm, d.in_pad, d.sure)));
            }
            let off: Vec<String> = (0..2).map(|b| {
                let real = ecad_photo::studio::corners(&set, fine, &own[b]);
                let scale = ecad_photo::flat::sides(&real).0 / wide;
                real.iter().zip(&w.corners[b]).map(|(r, f)| format!("{:.2}", (r.0 - f.0).hypot(r.1 - f.1) / scale)).collect::<Vec<_>>().join(" ")
            }).collect();
            println!("  corners off by {} | {} mm", off[0], off[1]);
            let (sx, sy, per_mm) = (w.w as f64 / wide, w.h as f64 / high, w.per_mm);
            if has("parts") {
                parts(&board, &pads, &w, &shapes, (sx / w.per_mm, sy / w.per_mm), has("tellparts"));
            }
            if has("letters") {
                letters(&board, edge, &w, (sx / w.per_mm, sy / w.per_mm));
            }
            let s = score(&w, &real, &pads, &|p| (p.0 * sx, p.1 * sy), tell);
            println!("  {wide:.1} x {high:.1} mm, {} ({:.1} s)", line(&s), time.elapsed().as_secs_f64());
            if has("answer") {
                // Somebody who looks at the board answers all questions about copper.
                let mut answers = Vec::new();
                let mut found = ecad_photo::design::made("board", w, &[]);
                for round in 1..=2 {
                    let new: Vec<_> = ecad_photo::questions::open(&found, &answers).iter().filter(|q| matches!(q.ask, Ask::Joined { .. })).map(|q| truly(&real, &found.whole, q)).collect();
                    if new.is_empty() { break; }
                    if has("tellanswers") { print!("{}", ecad_photo::questions::written(&new)) }
                    let n = new.len();
                    new.into_iter().for_each(|a| ecad_photo::questions::add(&mut answers, a));
                    found = found.again(&answers);
                    let s = score(&found.whole, &real, &pads, &|p| (p.0 * sx, p.1 * sy), false);
                    println!("  after {n} answers in round {round}: {}", line(&s));
                }
                w = found.whole;
                if tell { println!("  ---- after all"); score(&w, &real, &pads, &|p| (p.0 * sx, p.1 * sy), true); }
            }
            if let Some(folder) = value("made=") {
                made(path, &folder, w, &pads, (sx / per_mm, sy / per_mm), &board);
            }
            for (a, b) in [(&mut sum.links, s.links), (&mut sum.right, s.right), (&mut sum.wrong, s.wrong), (&mut sum.doubts, s.doubts), (&mut sum.pads, s.pads), (&mut sum.lost, s.lost)] {
                *a += b;
            }
        }
    }
    println!("all: {}", line(&sum));
}

fn line(s: &Score) -> String {
    format!(
        "{} pads, {} not found; {} of {} connections right ({:.1} %), {} too many, {} asked about",
        s.pads,
        s.lost,
        s.right,
        s.links,
        100.0 * s.right as f64 / s.links.max(1) as f64,
        s.wrong,
        s.doubts
    )
}

fn report(path: &str, w: &Whole, keep: Option<&str>) {
    let name = Path::new(path).file_stem().unwrap_or_default().to_string_lossy();
    println!(
        "{name}: {} x {} points, {:.1} per mm, size {:?}, dots {:?}, {} holes, contrast {:.1?}, laid {:?}",
        w.w,
        w.h,
        w.per_mm,
        w.size_from,
        w.sides.iter().map(|s| s.dots.len()).collect::<Vec<_>>(),
        w.joints.len(),
        w.sides.iter().map(|s| (s.seen.contrast, s.seen.is_dark)).collect::<Vec<_>>(),
        w.laid.as_ref().map(|m| (m.pairs.len(), (m.share * 100.0).round(), (m.off / w.per_mm * 1000.0).round(), m.quarters)),
    );
    if let Some(folder) = keep {
        std::fs::create_dir_all(folder).expect("a folder");
        for (i, s) in w.sides.iter().enumerate() {
            let mut p = ecad_photo::see::picture(&s.seen);
            for j in &w.joints {
                for k in 0..200 {
                    let (sin, cos) = (f64::from(k) * 0.0314).sin_cos();
                    let (x, y) = ((j.x + j.r * cos) as usize, (j.y + j.r * sin) as usize);
                    if x < p.w && y < p.h {
                        p.px[y * p.w + x] = [0.0, 1.0, 0.3];
                    }
                }
            }
            std::fs::write(Path::new(folder).join(format!("{name}-{i}.png")), p.png()).expect("a file");
            std::fs::write(Path::new(folder).join(format!("{name}-{i}.jpg")), s.pic.jpeg(85)).expect("a file");
        }
    }
}
