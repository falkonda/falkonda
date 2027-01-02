//! Sheet metal: cut from one flat piece and bent. Whether it is a sheet at all, and what a cutter or a press would trip over.
use crate::{About, Fix, Grade, Look, Point, Verdict, Way, mm};
use ecad_say::{Said, plain, say};
use app_doc::materials::Group;
use app_engine::metal::{Metal, Trouble, tightest, unfold};
use kern_math::Vec3;
use kern_occt::Body;
use kern_occt::show::Sits;
use kern_script::kernel::Bend;

/// Sheets that shops bend. Protolabs, looked up on 31 December 2026.
const THIN: f64 = 0.6;
const THICK: f64 = 6.4;

/// The part is a plate that is cut out, nothing bent: how thick, and its larger side.
fn plate(l: &Look) -> Option<(f64, usize)> {
    let f = (0..l.faces.len()).filter(|f| matches!(l.faces[*f].sits, Sits::Plane { .. })).max_by(|a, b| l.area[*a].total_cmp(&l.area[*b]))?;
    let Sits::Plane { n, .. } = l.faces[f].sits else { return None };
    let all: Vec<usize> = (0..l.faces.len()).collect();
    let (a, b) = l.reach(&all, n);
    let t = b - a;
    (t <= THICK && t < 0.2 * l.long() && l.volume > 0.9 * l.area[f] * t).then_some((t, f))
}
fn flat(mut v: Verdict, l: &Look, t: f64, base: usize) -> Verdict {
    let size = if let Sits::Plane { n, .. } = l.faces[base].sits { let x = n.cross(if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }).normalized().unwrap_or(Vec3::X); let all: Vec<usize> = (0..l.faces.len()).collect(); let s = |d: Vec3| { let (a, b) = l.reach(&all, d); b - a }; (s(x), s(n.cross(x))) } else { (0.0, 0.0) };
    v.facts.push((say!("Thickness"), Said::measure(mm(t))));
    v.facts.push((say!("Flat sheet"), Said::measure(plain!("{:.0} × {:.0} mm", size.0.max(size.1), size.0.min(size.1)))));
    if t < THIN { v.points.push(thin(t)); }
    let n = if let Sits::Plane { n, .. } = l.faces[base].sits { n } else { Vec3::Z };
    // what only goes in partway is cut by a mill afterwards
    let part: Vec<usize> = (0..l.faces.len()).filter(|f| l.area[*f] > 1.0 && matches!(l.faces[*f].sits, Sits::Plane { n: m, o } if m.dot(n) > 0.9999 && (o - l.faces[base].spot).dot(n) < -0.02 * t)).collect();
    if !part.is_empty() { v.points.push(Point::new(Grade::Warn, About::Deep, say!("{n} pocket goes not through|{n} pockets go not through", n = part.len()), say!("A laser cuts only right through. This has to be milled or engraved afterwards.")).faces(part.clone()).at(l.faces[part[0]].spot)); }
    // what is left between two openings, or an opening and the border: across the sheet, not through it
    let near = l.thin.filter(|w| w.t < t - 1e-6 && l.normal(w.faces[0], w.at).is_some_and(|m| m.dot(n).abs() < 0.1));
    if let Some(w) = near { v.points.push(Point::new(Grade::Warn, About::Edge, say!("Only {} of metal is left beside an opening", mm(w.t)), say!("Keep at least {}, as much as the sheet is thick, or it burns away or bends.", mm(t))).faces(w.faces.to_vec()).at(w.at).fix(Some(Fix::Wall { faces: w.faces, t }))); }
    holes(&mut v, l, t);
    if v.grade() == Grade::Good { v.points.push(Point::new(Grade::Good, About::Kind, say!("A flat plate, cut in one go"), Said::default())); }
    v.close(l)
}
fn thin(t: f64) -> Point { Point::new(Grade::Warn, About::Wall, say!("Only {} thick", mm(t)), say!("Below 0.6 mm sheets buckle, and few shops bend them.")) }
fn holes(v: &mut Verdict, l: &Look, t: f64) {
    let small: Vec<_> = l.bores.iter().filter(|b| 2.0 * b.r < t - 1e-6).collect();
    if let Some(b) = small.first() { v.points.push(Point::new(Grade::Warn, About::Hole, say!("{n} hole is smaller than the sheet is thick|{n} holes are smaller than the sheet is thick", n = small.len()), say!("A punch breaks and a laser melts such a hole shut. Make it {} or more, or have it drilled.", mm(t))).faces(small.iter().flat_map(|b| b.faces.clone()).collect()).at(b.o)); }
}
/// Equally thick everywhere, but its bends are plain corners.
fn edged(l: &Look, t: f64) -> bool {
    let on: f64 = (0..l.mid.len()).filter(|k| l.wall[*k].is_some_and(|w| (w - t).abs() < 0.02 * t)).map(|k| l.size[k]).sum();
    t <= THICK && (l.volume / (t * on / 2.0) - 1.0).abs() < 0.12 && l.edges.iter().any(|e| e.bend == Bend::Concave && e.len > 3.0 * t)
}

/// What a sheet is, where something is none.
fn flat_say() -> Said { say!("Sheet metal is a flat plate with straight bends, equally thick everywhere.") }

/// `of` is the metal it is made of; aluminium if nobody says. `known` are the thickness and the radius, where the part tells them.
pub fn sheet(body: &Body, l: &Look, of: Option<Group>, known: Option<Metal>) -> Verdict {
    let mut v = Verdict::new(Way::Sheet, l);
    let no = |mut v: Verdict, say: Said, why: Said| { v.points.push(Point::new(Grade::Bad, About::Kind, say, why)); v.close(l) };
    if let Some((t, base)) = plate(l) { return flat(v, l, t, base); }
    let Some(t) = known.as_ref().map(|m| m.t).or_else(|| Metal::guess(body)) else { return no(v, say!("This is no sheet"), flat_say()) };
    if t > THICK { return no(v, say!("It is {} thick, too thick for sheet metal", mm(t)), say!("Shops cut and bend up to about 6 mm. Milling or cutting from a plate fits better.")); }
    let metal = known.unwrap_or(Metal { t, r: t, ..Metal::default() });
    // its bends are plain corners: the flat sheet is known, but no press makes them like that
    let plain = |v: &mut Verdict| { let sharp: Vec<usize> = (0..l.edges.len()).filter(|e| l.edges[*e].bend == Bend::Concave && l.edges[*e].len > t).collect(); let at = sharp.first().map(|e| l.edges[*e].mid); let mut p = Point::new(Grade::Warn, About::Bend, say!("Its bends have no radius"), say!("It is a sheet of {}, but metal bends in a curve: usually {} inside and {} outside. “Convert to sheet” gives it one.", mm(t), mm(t), mm(2.0 * t))).edges(sharp); p.at = at; v.points.push(p); };
    let blank = match unfold(body, &metal, None) {
        Ok(b) => b,
        Err(f) if edged(l, t) => { let _ = f; v.facts.push((say!("Thickness"), Said::measure(mm(t)))); plain(&mut v); return v.close(l); }
        Err(f) => return no(v, say!("This is no sheet"), if f.why.is_empty() { flat_say() } else { f.why.into() }),
    };
    // laid flat it has to hold all of the material
    let full = blank.area * t;
    if blank.more || (full / l.volume - 1.0).abs() > 0.06 { return no(v, say!("Not all of it is a sheet of {}", mm(t)), say!("Some of the material stands out of the sheet. Weld or screw it on, or make it another way.")); }
    v.facts.push((say!("Thickness"), Said::measure(mm(t))));
    v.facts.push((say!("Flat sheet"), Said::measure(plain!("{:.0} × {:.0} mm", blank.size.x, blank.size.y))));
    v.facts.push((say!("Bends"), Said::measure(blank.bends.len().to_string())));
    if t < THIN { v.points.push(thin(t)); }

    let how = |_: usize| 1.0;
    let stands = blank.stands(&how);
    let place = |q: kern_math::Point2, bend: Option<usize>| {
        // the zone whose border comes closest
        let z = (0..blank.zones.len()).filter(|z| bend.is_none_or(|b| blank.zones[*z].bend == Some(b))).min_by(|a, b| { let d = |z: usize| blank.zones[z].rings.iter().flatten().map(|p| p.dist(q)).fold(f64::INFINITY, f64::min); d(*a).total_cmp(&d(*b)) })?;
        Some((blank.place(z, &stands[z], &how, q, 0.0), blank.zones[z].face))
    };
    let tight = tightest(of.unwrap_or(Group::Aluminium));
    let mut cares = blank.cares(tight);
    if blank.bends.iter().any(|b| b.r == 0.0) { plain(&mut v); cares.retain(|c| c.kind != Trouble::Tight || c.is > 0.0); }
    for kind in [Trouble::Over, Trouble::Tight, Trouble::Near, Trouble::Short, Trouble::Thin, Trouble::Form] {
        let all: Vec<_> = cares.iter().filter(|c| c.kind == kind).collect();
        let Some(worst) = all.iter().max_by(|a, b| (a.need - a.is).total_cmp(&(b.need - b.is))) else { continue };
        let mut faces: Vec<usize> = all.iter().filter_map(|c| c.bend).flat_map(|b| blank.bends[b].faces.clone()).collect();
        let spot = place(worst.at, if kind == Trouble::Tight { worst.bend } else { None });
        if faces.is_empty() { faces.extend(spot.map(|s| s.1)); }
        let (is, need) = (mm(worst.is), mm(worst.need));
        let (say, rest) = match kind {
            Trouble::Tight => (say!("A radius of {is} may crack"), say!("This metal wants at least {need}")),
            Trouble::Near if worst.is <= 0.0 => (say!("A bend runs through an opening, which will not stay in shape"), say!("Keep {need} between them")),
            Trouble::Near => (say!("An opening is {is} from a bend and will be pulled out of shape"), say!("Keep {need}")),
            Trouble::Short => (say!("A side is {is} long beside a bend"), say!("It has to reach across the tool, which takes {need}")),
            Trouble::Thin => (say!("Only {is} of metal is left beside an opening"), say!("Keep at least {need}")),
            Trouble::Form => (say!("A form is only {is} from a bend or an edge, so its tool has no room"), say!("Keep {need}")),
            Trouble::Over => (say!("Two pieces lie on each other in the flat sheet, so it cannot be cut from one piece"), Said::default()),
            Trouble::Table => (worst.say(), Said::default()),
        };
        let say = if all.len() > 1 { say.then(say!("({n} places)", n = all.len()), " ") } else { say };
        let about = match kind { Trouble::Tight | Trouble::Short => About::Bend, Trouble::Near => About::Hole, Trouble::Thin | Trouble::Form | Trouble::Table => About::Edge, Trouble::Over => About::Undercut };
        let fix = (kind == Trouble::Tight).then(|| Fix::Radius { faces: faces.clone(), r: (worst.need * 10.0 - 1e-6).ceil() / 10.0 });
        let mut p = Point::new(if kind == Trouble::Over { Grade::Bad } else { Grade::Warn }, about, say, rest).faces(faces).fix(fix);
        p.at = spot.map(|s| s.0);
        v.points.push(p);
    }
    holes(&mut v, l, t);
    if v.points.iter().all(|p| p.grade == Grade::Good) { v.points.push(Point::new(Grade::Good, About::Kind, if blank.bends.is_empty() { say!("A flat plate, cut in one go") } else { say!("Cut from one piece, then {n} bend|Cut from one piece, then {n} bends", n = blank.bends.len()) }, Said::default())); }
    v.close(l)
}
