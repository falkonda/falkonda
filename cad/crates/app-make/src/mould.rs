//! Injection moulding: two halves of steel close around the part and open along one line. What they can't let go, what sticks, sinks or stays empty.
use crate::{About, Fix, Grade, Heat, Look, Point, Verdict, Way, mm};
use ecad_say::{Said, Word, say, word};
use kern_math::Vec3;
use kern_occt::show::Sits;
use kern_script::kernel::Bend;

/// A plastic and the walls it likes, in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resin { pub id: &'static str, pub name: &'static str, pub min: f64, pub max: f64 }
const fn r(id: &'static str, name: &'static str, min: f64, max: f64) -> Resin { Resin { id, name, min, max } }
/// The walls that Protolabs asks for, looked up on 31 December 2026.
pub const RESINS: [Resin; 10] = [r("abs", "ABS", 1.14, 3.56), r("pp", word!("Polypropylene (PP)"), 0.89, 3.81), r("pc", word!("Polycarbonate"), 1.02, 3.81), r("pa", word!("Nylon (PA)"), 0.76, 2.92), r("pom", word!("Acetal (POM)"), 0.76, 3.05), r("pe", word!("Polyethylene (PE)"), 0.76, 5.08), r("ps", word!("Polystyrene (PS)"), 0.89, 3.81), r("pbt", word!("Polyester (PBT)"), 0.64, 3.18), r("pmma", word!("Acrylic (PMMA)"), 0.64, 12.7), r("lcp", "LCP", 0.76, 3.05)];
pub fn resin(id: &str) -> &'static Resin { RESINS.iter().find(|r| r.id == id).unwrap_or(&RESINS[0]) }

/// Less than this on an upright side sticks, in degrees; and what is given to it.
const LEAST: f64 = 0.5;
const USUAL: f64 = 1.0;

/// Triangles that neither half lets go of when the mould opens along line `k`.
fn held(l: &Look, k: usize) -> Vec<bool> { (0..l.mid.len()).map(|t| !l.free[2 * k][t] && !l.free[2 * k + 1][t]).collect() }

/// Slides from the side for what is held when the mould opens along line `k`, as few as possible, and what they do not free either.
fn slides(l: &Look, k: usize, held: &[bool]) -> (Vec<usize>, Vec<usize>) {
    let mut left: Vec<usize> = (0..held.len()).filter(|t| held[*t]).collect();
    let all: f64 = left.iter().map(|t| l.size[*t]).sum();
    let mut from = vec![];
    while !left.is_empty() && from.len() < 4 {
        let gain = |w: usize| left.iter().filter(|t| l.free[w][**t]).map(|t| l.size[*t]).sum::<f64>();
        let Some((w, g)) = (0..l.ways.len()).filter(|w| l.ways[*w].dot(l.ways[2 * k]).abs() < 0.8).map(|w| (w, gain(w))).max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0))) else { break };
        if g < 0.02 * all { break; }
        left.retain(|t| !l.free[w][*t]);
        from.push(w);
    }
    (from, left)
}
/// The line along which the mould opens: the one that frees all with the fewest slides, and of equal ones the shortest way out.
fn line(l: &Look) -> usize {
    let size = |k: usize| { let (a, b) = l.reach(&(0..l.faces.len()).collect::<Vec<_>>(), l.ways[2 * k]); b - a };
    let cost: Vec<(f64, f64)> = (0..l.ways.len() / 2).map(|k| { let h = held(l, k); let sum = |t: &mut dyn Iterator<Item = usize>| t.map(|t| l.size[t]).sum::<f64>(); let all = sum(&mut (0..h.len()).filter(|t| h[*t])); if all < 0.002 * l.whole { return (all, size(k)); } let (s, left) = slides(l, k, &h); (all + 20.0 * sum(&mut left.into_iter()) + 0.05 * l.whole * s.len() as f64, size(k)) }).collect();
    let least = cost.iter().map(|c| c.0).fold(f64::INFINITY, f64::min) + 0.002 * l.whole;
    (0..cost.len()).filter(|k| cost[*k].0 <= least).min_by(|a, b| cost[*a].1.total_cmp(&cost[*b].1)).unwrap_or(0)
}

/// `pull` = the direction the mould opens in, if somebody chose one.
pub fn mould(l: &mut Look, of: &Resin, pull: Option<Vec3>) -> Verdict {
    let k = match pull { Some(d) => { let i = l.come(d); if i + 1 == l.ways.len() { l.come(-d); } i / 2 } None => line(l) };
    let mut v = Verdict::new(Way::Mould, l);
    let up = l.ways[2 * k];
    v.from = vec![up, -up];
    v.facts.push((say!("Opens along"), Said::measure(name(up))));

    // what holds on to the steel
    let mut held = held(l, k);
    let screwed: Vec<usize> = l.threads.iter().filter(|t| t.inside).flat_map(|t| t.faces.clone()).collect();
    if let Some(t) = l.threads.iter().find(|t| t.inside) { v.points.push(Point::new(Grade::Warn, About::Side, say!("A thread inside"), say!("The steel in it has to be screwed out of every part, which makes the mould dearer. A brass insert or a screw that cuts its own thread is usual.")).faces(screwed.clone()).at(l.faces[t.faces[0]].spot)); }
    for t in 0..held.len() { if held[t] && screwed.contains(&l.face(t)) { held[t] = false; } }
    let faces = l.marked(|t| held[t]);
    let on: Vec<usize> = faces.iter().map(|f| f.0).collect();
    for t in 0..held.len() { if held[t] && !on.contains(&l.face(t)) { held[t] = false; } }
    if !on.is_empty() {
        // a slide can come from the side: as few as possible
        let (slides, left) = slides(l, k, &held);
        let all: f64 = (0..held.len()).filter(|t| held[*t]).map(|t| l.size[t]).sum();
        let stuck: f64 = left.iter().map(|t| l.size[*t]).sum();
        let stays = stuck > 0.02 * all && stuck > 0.2;
        for t in 0..held.len() { if held[t] { v.heat[t] = Heat::Warn; } }
        if stays { for t in &left { v.heat[*t] = Heat::Bad; } }
        let bad: Vec<usize> = if stays { let mut b: Vec<usize> = left.iter().map(|t| l.face(*t)).collect(); b.sort_unstable(); b.dedup(); b } else { vec![] };
        let biggest = |f: &[usize]| (0..held.len()).filter(|t| held[*t] && f.contains(&l.face(*t))).max_by(|a, b| l.size[*a].total_cmp(&l.size[*b])).map(|t| l.mid[t]);
        if let (true, Some(at)) = (stays, biggest(&bad)) {
            v.points.push(Point::new(Grade::Bad, About::Undercut, say!("{n} face cannot leave the mould|{n} faces cannot leave the mould", n = bad.len()), say!("Steel would have to stand where the part is in the way, from every side. Open the shape towards one side, or make it of two parts.")).faces(bad).at(at));
        }
        if !slides.is_empty() && let Some(at) = biggest(&on) {
            v.points.push(Point::new(Grade::Warn, About::Side, if on.len() == 1 { say!("Undercuts on 1 face need {n} slide from the side|Undercuts on 1 face need {n} slides from the side", n = slides.len()) } else { say!("Undercuts on {faces} faces need {n} slide from the side|Undercuts on {faces} faces need {n} slides from the side", faces = on.len().to_string(), n = slides.len()) }, say!("The two halves alone would tear them off. A slide is a moving piece of steel, which makes the mould dearer. An opening below the undercut often saves it.")).faces(on.clone()).at(at));
            v.from.extend(slides.iter().map(|w| l.ways[*w]));
        }
    } else { v.points.push(Point::new(Grade::Good, About::Undercut, say!("Leaves the mould without slides"), Said::default())); }

    // what drags along the steel on its way out
    let lean = LEAST.to_radians().sin();
    let steep: Vec<usize> = (0..l.faces.len()).filter(|f| {
        if on.contains(f) || l.area[*f] < 1.0 { return false; }
        let (a, b) = l.reach(&[*f], up);
        if b - a < 0.5 { return false; }
        match l.faces[*f].sits {
            Sits::Plane { n, .. } => n.dot(up).abs() < lean,
            Sits::Cylinder { axis, .. } => axis.dot(up).abs() > 1.0 - 1e-6 && !l.trim[*f],
            Sits::Cone { axis, half, .. } => axis.dot(up).abs() > 1.0 - 1e-6 && half.sin().abs() < lean,
            _ => false,
        }
    }).collect();
    if steep.is_empty() { v.points.push(Point::new(Grade::Good, About::Draft, say!("Every side leans enough to slide out"), Said::default())); }
    else {
        let big = steep.iter().copied().max_by(|a, b| l.area[*a].total_cmp(&l.area[*b])).unwrap_or(0);
        v.points.push(Point::new(Grade::Warn, About::Draft, say!("{n} side stands upright without draft|{n} sides stand upright without draft", n = steep.len()), say!("Upright sides scrape along the steel and get scratched when the part is pushed out. 1° to 2° is usual, 3° and more for a rough surface.")).faces(steep.clone()).at(l.faces[big].spot).fix(lean_them(l, k, &steep)));
    }

    // walls: too thin to fill, too thick to cool
    let mut w: Vec<(f64, f64)> = (0..l.mid.len()).filter(|t| !l.trim[l.face(*t)]).filter_map(|t| Some((l.wall[t]?, l.size[t]))).collect();
    w.sort_by(|a, b| a.0.total_cmp(&b.0));
    let all: f64 = w.iter().map(|w| w.1).sum();
    let at = |share: f64| { let mut s = 0.0; w.iter().find(|w| { s += w.1; s >= share * all }).map_or(0.0, |w| w.0) };
    let usual = at(0.5);
    if usual > 0.0 { v.facts.push((say!("Usual wall"), Said::measure(mm(usual)))); }
    v.facts.push((say!("Wall for this plastic"), say!("{} to {}", of.min, mm(of.max))));
    if let Some(t) = l.thin && t.t < of.min - 1e-6 {
        // a small part is full before it gets cold: how far the plastic has to flow against how thick it is counts
        // the plastic comes in from the thicker sides, so what counts is the shorter way across
        let across = t.faces.iter().map(|f| { let mut s = [Vec3::X, Vec3::Y, Vec3::Z].map(|d| { let (a, b) = l.reach(&[*f], d); b - a }); s.sort_by(f64::total_cmp); s[1] }).fold(f64::INFINITY, f64::min);
        let grade = if t.t < 0.5 * of.min && across > 50.0 * t.t || t.t < 0.2 && !t.small() { Grade::Bad } else { Grade::Warn };
        v.points.push(Point::new(grade, About::Wall, say!("A wall is only {} thick", mm(t.t)), say!("{} gets stiff before it has filled a wall thinner than {}.", Word(of.name), mm(of.min))).faces(t.faces.to_vec()).at(t.at).fix(Some(Fix::Wall { faces: t.faces, t: (of.min * 10.0).ceil() / 10.0 })));
    }
    // half as much again as the usual wall leaves a dent
    let limit = if usual >= of.min { of.max.min(1.6 * usual) } else { of.max };
    let thick: Vec<usize> = (0..l.mid.len()).filter(|t| l.ball[*t] > 1.02 * limit).collect();
    let much: f64 = thick.iter().map(|t| l.size[*t]).sum();
    if much > 0.01 * l.whole {
        // how far it is from the middle to the skin counts, so the least of what was measured on such a face
        let (t, most) = thick.iter().map(|t| (*t, l.ball[*t])).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, 0.0));
        let block = usual > of.max;
        // measured with balls between triangles, which is good to a hundredth
        let most = if most >= 10.0 { most.round() } else { (most * 10.0).round() / 10.0 };
        let mut faces: Vec<usize> = thick.iter().map(|t| l.face(*t)).collect();
        faces.sort_unstable();
        faces.dedup();
        for t in &thick { v.heat[*t] = v.heat[*t].max(Heat::Warn); }
        let open = faces.iter().copied().filter(|f| matches!(l.faces[*f].sits, Sits::Plane { n, .. } if n.dot(up).abs() > 0.9999)).max_by(|a, b| l.area[*a].total_cmp(&l.area[*b]));
        let fix = open.filter(|_| block).map(|open| Fix::Shell { open, t: ((of.min + of.max) / 2.0 * 2.0).round() / 2.0 });
        let deep = if block { Grade::Bad } else { Grade::Warn };
        v.points.push(Point::new(deep, About::Thick, if block { say!("It is solid: up to {} thick", mm(most)) } else { say!("Some places are up to {} thick", mm(most)) }, say!("{} shrinks while it cools. More than {} leaves dents and hollows, and takes minutes in the mould. Hollow it out and stiffen it with ribs.", Word(of.name), mm(limit))).faces(faces).at(l.mid[t]).fix(fix));
    } else if usual > 0.0 && l.thin.is_none_or(|t| t.t >= of.min) { v.points.push(Point::new(Grade::Good, About::Wall, say!("Walls of about {} suit {}", mm(usual), Word(of.name)), Said::default())); }

    // corners inside, where the stress gathers
    let sharp: Vec<usize> = l.edges.iter().enumerate().filter(|(_, e)| e.bend == Bend::Concave && e.len > 1.0 && e.faces[0] != e.faces[1] && !e.faces.iter().any(|f| l.thread(*f))).map(|e| e.0).collect();
    if !sharp.is_empty() {
        let r = ((usual.min(of.max) * 0.5 * 10.0).round() / 10.0).max(0.3);
        let at = l.edges[sharp[0]].mid;
        v.points.push(Point::new(Grade::Warn, About::Corner, say!("{n} sharp corner inside|{n} sharp corners inside", n = sharp.len()), say!("Plastic flows badly around them, and the part breaks there first. Half a wall as radius is enough.")).edges(sharp.clone()).at(at).fix(Some(Fix::Fillet { edges: sharp, r })));
    }
    v.close(l)
}
/// What is open to one side only leans that way, and all others the other way: so a wall stays as thick as it is.
fn lean_them(l: &Look, k: usize, steep: &[usize]) -> Option<Fix> {
    let up = l.ways[2 * k];
    let free = |f: usize, w: usize| l.of(&[f]).filter(|t| l.free[w][*t]).map(|t| l.size[t]).sum::<f64>() > 0.9 * l.area[f];
    let (mut above, mut below, mut both) = (vec![], vec![], vec![]);
    for f in steep { match (free(*f, 2 * k), free(*f, 2 * k + 1)) { (true, false) => above.push(*f), (false, true) => below.push(*f), _ => both.push(*f) } }
    // what looks up out of the mould gets wider upwards, so its sides lean against the pull
    let size = |s: &[usize]| s.iter().map(|f| l.area[*f]).sum::<f64>();
    let open_above = size(&above) > size(&below);
    let pull = if open_above { -up } else { up };
    let (mut along, mut against) = if open_above { (below, above) } else { (above, below) };
    // an outer side that is hidden from one end by a rim leans with the others
    let hollow = |f: &usize| match l.faces[*f].sits { Sits::Cylinder { .. } | Sits::Cone { .. } => l.faces[*f].hollow, _ => l.far(l.faces[*f].spot + l.faces[*f].out * 0.01, l.faces[*f].out).is_some() };
    let (inner, outer): (Vec<usize>, Vec<usize>) = std::mem::take(&mut against).into_iter().partition(hollow);
    against = inner;
    along.extend(outer);
    along.extend(both);
    let from = (0..l.faces.len()).filter(|f| matches!(l.faces[*f].sits, Sits::Plane { n, .. } if n.dot(pull).abs() > 0.99999) && l.faces[*f].out.dot(pull) < 0.0).min_by(|a, b| l.faces[*a].spot.dot(pull).total_cmp(&l.faces[*b].spot.dot(pull)))?;
    Some(Fix::Draft { faces: [along, against], pull, deg: USUAL, from })
}
fn name(d: Vec3) -> String { for (a, n) in [(Vec3::X, "X"), (Vec3::Y, "Y"), (Vec3::Z, "Z")] { if d.dot(a).abs() > 0.9999 { return n.into(); } } format!("{:.2}, {:.2}, {:.2}", d.x, d.y, d.z) }
