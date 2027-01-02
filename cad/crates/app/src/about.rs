//! What a face or an edge is called, and which number drives it.
use ecad_say::{Said, say};
use crate::kit::fmt;
use crate::num::N;
use crate::work::{Sel, Work};
use app_doc::case::{Case, Kind};
use app_doc::app_sketch::{ConId, ConKind, Constraint, EntityId, Flank, PointId, Sketch};
use app_doc::names::{Edge, Face, Side};
use app_doc::metal::Form;
use app_doc::steps::{Blend, Does, Extrude, Fit, Grows, Head, Key, On, Outline, Revolve, Rib, Stands, To};
use app_doc::At;
use kern_math::Vec3;
use kern_occt::show::Sits;
use kern_script::kernel::EdgeKind;

/// A number that moves a face, and how much of it one millimetre along the face's direction is.
#[derive(Clone, Debug)]
pub struct Drive { pub n: N, pub gain: f64, pub say: Said }

/// The size of a sketch that says how large or how far away a line of it is.
fn size_of_line(w: &Work, sketch: u32, line: u32) -> Option<(Key, f64, Said)> {
    let s = w.part.step(sketch)?.sketch()?;
    let e = EntityId::new(line);
    let c = s.constraints().iter().filter(|c| !c.driven).find_map(|c| match c.kind {
        ConKind::Dia(x) if x == e => Some((c, 2.0, say!("Diameter"))), ConKind::Rad(x) if x == e => Some((c, 1.0, say!("Radius"))),
        _ => None,
    }).or_else(|| {
        // a straight wall: a distance between two parallel lines, or the length of a line square to it that ends on it
        let ends = |x: EntityId| -> Vec<PointId> { s.entity(x).map(|e| e.points().collect()).unwrap_or_default() };
        let mine = ends(e);
        s.constraints().iter().filter(|c| !c.driven).find_map(|c| match &c.kind {
            ConKind::Apart(a, b) if *a == e || *b == e => Some((c, 1.0, say!("Distance"))),
            ConKind::Gap(p, l) if *l == e || mine.contains(p) => Some((c, 1.0, say!("Distance"))),
            ConKind::Len(x) if *x != e && ends(*x).iter().any(|p| mine.contains(p)) => Some((c, 1.0, say!("Distance"))),
            ConKind::Dist { p, q, along: Some(_) } if mine.contains(p) != mine.contains(q) => Some((c, 1.0, say!("Distance"))),
            _ => None,
        })
    })?;
    let name = c.0.name.clone().filter(|n| !n.is_empty()).map_or(c.2, Said::name);
    Some((Key("size", c.0.id.number()), c.1, name))
}

/// The size that says most about a drawing: one that a parameter drives before all others, then one of the outline
/// itself before those of helper lines, then a length before a radius, and among equals the largest.
pub fn main_size(w: &Work, k: &Sketch) -> Option<ConId> {
    let real = |e: EntityId| k.drawn(e).is_some_and(|d| !d.help);
    let rank = |c: &Constraint| {
        let tied = c.text.as_deref().is_some_and(|t| w.part.params.iter().any(|p| p.id == t.trim()));
        let helps = |p: PointId| k.entities().iter().any(|d| d.help && d.what.points().any(|q| q == p));
        let own = c.kind.entities().any(real) || c.kind.entities().next().is_none() && !c.kind.points().any(helps);
        4 * tied as u8 + 2 * own as u8 + !matches!(c.kind, ConKind::Rad(_) | ConKind::Angle(..)) as u8
    };
    k.constraints().iter().filter(|c| c.kind.is_size() && !c.driven && !c.quiet).max_by(|a, b| rank(a).cmp(&rank(b)).then(a.value.total_cmp(&b.value))).map(|c| c.id)
}

/// The sketch a step pulls its shape from.
pub fn sketch_of(d: &Does) -> Option<u32> { match d { Does::Extrude(e) => Some(e.of), Does::Revolve(e) => Some(e.of), Does::Sweep(e) => (e.of != 0).then_some(e.of), Does::Project(e) => Some(e.of), Does::Rib(e) => Some(e.of), Does::Sheet(e) => (e.of != 0).then_some(e.of), Does::Loft(l) => l.through.first().copied(), Does::Plate(e) => (e.of != 0).then_some(e.of), Does::Fold(e) => Some(e.of), Does::Score(e) => (e.of != 0).then_some(e.of), _ => None } }

pub fn drive(w: &Work, f: &Face) -> Option<Drive> {
    let s = w.part.step(f.step)?;
    let own = |k: &'static str, gain: f64| -> Option<Drive> { s.numbers().iter().any(|n| n.0.0 == k).then(|| Drive { n: N::Doc(At::Step(f.step, Key::new(k))), gain, say: s.about(Key::new(k)).0 }) };
    // a cut goes the other way: its floor moves in when it gets deeper
    let deep = if s.cuts() { -1.0 } else { 1.0 };
    let pull = |to: &To| match to { To::Far => own("h", deep), To::Both => own("h", 2.0 * deep), To::Two(_) => own(if matches!(f.side, Side::Start(_)) { "h2" } else { "h" }, deep), _ => None };
    match (&s.does, f.side) {
        (Does::Extrude(e), Side::End(_)) => pull(&e.to).map(|mut d| { if !s.cuts() { d.say = say!("Thickness"); } d }),
        (Does::Extrude(e), Side::Start(_)) if matches!(e.to, To::Two(_)) => pull(&e.to),
        (Does::Extrude(e), Side::Start(_)) if !s.cuts() && matches!(e.to, To::Far) && e.result == Blend::Join => own("h", 0.0).map(|d| Drive { say: say!("Thickness"), ..d }),
        (Does::Simple(e), Side::End(_)) => pull(&e.to),
        (Does::Simple(e), Side::Start(_)) if !s.cuts() && matches!(e.to, To::Far) => own("h", 0.0),
        (Does::Simple(e), Side::Wall(_)) => match e.shape { Outline::Circle => own("d", 2.0), Outline::Rect => { let q = w.frame(&e.on)?; let n = w.find_face(f).map(|(b, i)| w.shown[b].seen.faces[i].out)?; if n.dot(q.x()).abs() > 0.99 { own("w", 2.0) } else if n.dot(q.y()).abs() > 0.99 { own("l", 2.0) } else { own("r", 0.0) } } Outline::Slot => own("d", 2.0) },
        // the sides of a wall set how thick it is, its ends come from the sketch
        (Does::Extrude(Extrude { thin: Some(_), stands, .. }) | Does::Revolve(Revolve { thin: Some(_), stands, .. }) | Does::Rib(Rib { grows: Grows::Down, stands, .. }), Side::Wall(l)) => match (Flank::read(l)?.1, stands) {
            (Flank::Start | Flank::End, _) => None,
            (_, Stands::Middle) => own("t", 2.0 * deep),
            (Flank::Left, Stands::In) | (Flank::Right, Stands::Out) => own("t", deep),
            _ => own("t", 0.0),
        },
        (Does::Extrude(_) | Does::Revolve(_), Side::Wall(l)) => { let of = sketch_of(&s.does)?; let l = w.part.step(of).and_then(|s| app_engine::repeat::origin(l, crate::sketch::many::repeats_of(s))).unwrap_or(l); if let Some(t) = app_engine::lettering::text_of(l) { return Some(Drive { n: N::Doc(At::Step(of, Key("tall", t))), gain: 0.0, say: say!("Letter height") }); } size_of_line(w, of, l).map(|(k, gain, say)| Drive { n: N::Doc(At::Step(of, k)), gain, say: up(&say) }) }
        (Does::Plate(e), Side::Wall(_)) if e.form == Form::Rect => { let q = w.frame(&e.on)?; let n = w.find_face(f).map(|(b, i)| w.shown[b].seen.faces[i].out)?; own(if n.dot(q.x()).abs() > 0.7 { "w" } else { "l" }, 2.0) }
        (Does::Plate(e), Side::Start(_) | Side::End(_)) => if e.form == Form::Path { own("wide", 2.0) } else { own("t", 0.0) },
        (Does::Plate(_), _) => own("t", 0.0),
        (Does::Flange(_), Side::Wall(3)) => own("h", 1.0),
        (Does::Flange(_), Side::Wall(1 | 5)) => own("r", 0.0).or_else(|| own("angle", 0.0)),
        (Does::Flange(_), _) => own("h", 0.0),
        (Does::Hem(_), _) => own("l", 0.0).or_else(|| own("d", 0.0)),
        (Does::Plastic(q), _) => q.sizes.iter().find(|s| q.keys().0.contains(&s.of.as_str())).and_then(|s| own(app_doc::plastic::key(&s.of), 0.0)),
        (Does::Fold(_), _) => own("jog", 0.0).or_else(|| own("angle", 0.0)),
        (Does::Rib(e), Side::Start(_) | Side::End(_)) if e.grows == Grows::Along => own("t", if e.stands == Stands::Middle { 2.0 } else { 1.0 }),
        (Does::Solid(_), _) => own("d", 2.0),
        (Does::Sweep(e), Side::Wall(1)) if e.wire.is_some() => own("d", 2.0),
        (Does::Hole(h), Side::Bore) if h.fit == Fit::Plain => own("d", -2.0),
        (Does::Hole(h), Side::Seat) if h.fit == Fit::Plain => own("seat", -2.0),
        (Does::Hole(h), Side::SeatFloor) if h.fit == Fit::Plain && h.head == Head::Sunk => own("deep", -1.0),
        (Does::Hole(h), Side::Tip) if h.h.is_some() => own("h", 0.0),
        (Does::Letters(_), Side::End(_)) => own("h", deep),
        (Does::Project(_), _) if f.copy != 0 => own("h", deep),
        (Does::Round(_) | Does::Chamfer(_), _) => own("r", 0.0),
        (Does::Shell(_), Side::Inside(_)) => own("t", 1.0),
        (Does::Draft(_), _) => own("angle", 0.0),
        (Does::Case(c), q) => match (f.copy, q) {
            (0, Side::Wall(5..)) => own("corner", 0.0), (0, Side::Wall(_)) => own("wall", 1.0), (0, Side::End(_)) => own("above", 1.0), (0, _) | (1, Side::Start(_)) => own("floor", if f.copy == 1 { 1.0 } else { 0.0 }),
            (1, _) => own("gap", -1.0), (2, Side::End(_)) => own("lid", 1.0),
            (3_000_000, Side::Wall(_)) => own("fan", -2.0),
            (n, Side::Wall(_)) if (64..1_000_000).contains(&n) => match n % 64 {
                0 => own("post", 2.0),
                4 | 5 => { let k = Key("room", if c.own.iter().any(|o| o.no == n / 64 && o.room.is_some()) { n / 64 } else { 0 }); Some(Drive { n: N::Doc(At::Step(f.step, k)), gain: -1.0, say: s.about(k).0 }) }
                6 if c.board.thing(n / 64).is_some_and(|t| t.kind == Kind::Light) => own("light", -2.0),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

pub fn up(s: impl Into<Said>) -> Said { s.into().large() }

fn looks(n: Vec3) -> Said { if n.z > 0.999 { say!("Top face") } else if n.z < -0.999 { say!("Bottom face") } else { say!("Side face") } }

/// Whether a round face goes all the way round, by itself or together with others that it was cut into.
pub fn goes_round(seen: &app_engine::shown::Seen, i: usize) -> bool {
    let Sits::Cylinder { o, axis, r } = seen.faces[i].sits else { return false };
    let hollow = seen.faces[i].hollow;
    let same: Vec<bool> = seen.faces.iter().map(|f| matches!(f.sits, Sits::Cylinder { o: p, axis: a, r: s } if f.hollow == hollow && (r - s).abs() < 1e-4 && a.cross(axis).norm() < 1e-6 && (p - o).cross(axis).norm() < 1e-4)).collect();
    let Some(e) = axis.any_perp() else { return false };
    let side = axis.cross(e);
    let mut all: Vec<f64> = seen.mesh.v.iter().filter(|v| same.get(v[6].to_bits() as usize).copied().unwrap_or(false)).map(|v| { let p = Vec3::new(v[0] as f64, v[1] as f64, v[2] as f64) - o; p.dot(side).atan2(p.dot(e)) }).collect();
    all.sort_by(f64::total_cmp);
    let (Some(a), Some(b)) = (all.first(), all.last()) else { return false };
    // the corners of a face stand close to each other all around it, but not across a gap
    all.windows(2).map(|w| w[1] - w[0]).fold(a + std::f64::consts::TAU - b, f64::max) < 0.8
}

pub fn face_name(w: &Work, f: &Face) -> Said {
    let found = w.find_face(f);
    let at = found.map(|(b, i)| &w.shown[b].seen.faces[i]);
    let (sits, out) = at.map_or((Sits::Other, Vec3::Z), |s| (s.sits, s.out));
    let round = |hollow: bool| match sits { Sits::Cylinder { .. } => if !found.is_some_and(|(b, i)| goes_round(&w.shown[b].seen, i)) { say!("Round side") } else if hollow { say!("Bore") } else { say!("Round face") }, Sits::Cone { .. } => say!("Cone"), Sits::Sphere { .. } => say!("Ball"), Sits::Torus { .. } => say!("Rounded face"), Sits::Plane { .. } => looks(out), Sits::Other => say!("Face") };
    let hollow = at.is_some_and(|s| s.hollow);
    if let Some(n) = w.beside_name(f.step) { return say!("Face of {n}"); }
    let Some(s) = w.part.step(f.step) else { return round(hollow) };
    let cut = s.cuts();
    match (&s.does, f.side) {
        (Does::Hole(h), Side::Bore) if h.fit != Fit::Plain => say!("{} hole", h.screw), (Does::Hole(h), Side::Seat | Side::SeatFloor) if h.fit != Fit::Plain => say!("{} head pocket", h.screw),
        (Does::Hole(_), Side::Bore) => say!("Bore"), (Does::Hole(_), Side::Piece(_)) => say!("Drill behind the thread"), (Does::Hole(_), Side::Seat) => say!("Seat"), (Does::Hole(_), Side::SeatFloor) => say!("Floor of the seat"), (Does::Hole(_), Side::Sink) => say!("Countersink"), (Does::Hole(_), _) => say!("Drill point"),
        (Does::Case(c), q) => case_face(c, f.copy, q).unwrap_or_else(|| round(hollow)),
        (Does::Round(_), _) => say!("Fillet"), (Does::Chamfer(_), _) => say!("Chamfer"),
        (Does::Letters(_), Side::End(_)) => if cut { say!("Floor of a letter") } else { say!("Top of a letter") }, (Does::Letters(_), _) => say!("Side of a letter"),
        (Does::Project(_), _) if f.copy != 0 => if cut { say!("Engraved floor") } else { say!("Raised face") }, (Does::Project(_), _) => say!("Side of the shape"),
        (_, Side::Wall(l)) if app_engine::lettering::is_letter(l) => say!("Side of a letter"),
        (_, Side::End(_)) if cut => say!("Pocket floor"), (_, Side::Wall(_)) if cut && matches!(sits, Sits::Plane { .. }) => say!("Pocket wall"),
        (Does::Flange(_) | Does::Hem(_) | Does::Fold(_), _) if matches!(sits, Sits::Cylinder { .. }) => say!("Bend"), (Does::Flange(_), Side::Wall(3)) => say!("End of the side"),
        (Does::Shell(_), Side::Inside(_)) => say!("Inner wall"), (Does::Split(_), _) => say!("Cut face"),
        // what was there before a later step took it away
        _ if found.is_none() => say!("Face of {}", s.name),
        _ => round(hollow),
    }
}

/// What a face of a case is there for. The numbers are those of `app-engine`, `run/case.rs`.
fn case_face(c: &Case, copy: u32, q: Side) -> Option<Said> {
    let (no, k) = (copy / 64, copy % 64);
    Some(match (copy, q) {
        (0, Side::Start(_)) => say!("Bottom"), (0, Side::End(_)) => say!("Upper edge"), (0, _) => say!("Outer wall"), (1, Side::Start(_)) => say!("Floor"), (1, _) => say!("Inner wall"),
        (2, Side::Start(_)) => say!("Inside of the lid"), (2, Side::End(_)) => say!("Top of the lid"), (2, _) => say!("Edge of the lid"), (3, _) => say!("Foot"), (4, _) => say!("Rounded edge"), (app_case::FAN, _) => say!("Opening for a fan"), (3_000_001.., _) => say!("Screw hole of the fan"), (2_000_000.., _) => say!("Slit for air"), (1_000_000.., _) => say!("Rail below the lid"),
        _ => {
            if let Some(p) = c.board.pegs.iter().find(|p| p.no == no) { return Some(match k { 0 => say!("Post under {}", p.id), 2 => say!("Post above {}", p.id), _ => say!("Screw hole {}", p.id) }); }
            let t = c.board.thing(no)?;
            let what = if t.name == "Part" { Said::name(t.id.clone()) } else { Said::from(t.name.clone()).then(Said::name(t.id.clone()), " ") };
            match (k, &t.kind) { (7, _) => say!("Button for {}", t.id), (8.., _) => say!("Screwdriver hole {}", t.id), (_, Kind::Light) => say!("Hole over {}", t.id), (_, Kind::Button) => say!("Hole for the button {}", t.id), _ => say!("Opening for {what}") }
        }
    })
}

/// The kind and the length of an edge.
pub fn edge_info(w: &Work, e: &Edge) -> Option<kern_script::kernel::EdgeInfo> { let (b, i) = w.find_edge(e)?; w.shown[b].solid.body.edges().ok()?.get(i).cloned() }
pub fn edge_name(w: &Work, e: &Edge) -> Said {
    match edge_info(w, e).map(|i| i.kind) { Some(EdgeKind::Circle { r, .. }) => say!("Round edge ⌀{}", fmt(2.0 * r, 2)), Some(EdgeKind::Line { .. }) => say!("Straight edge"), _ => say!("Edge") }
}
pub fn plane_name(w: &Work, o: &On) -> Said { match o { On::Top => say!("Top plane"), On::Front => say!("Front plane"), On::Right => say!("Right plane"), On::Plane(id) => w.part.step(*id).map_or(say!("Plane"), |s| Said::from(s.name.clone())), On::Face(f) => face_name(w, f) } }

/// What a point is, in words that tell it from the others.
pub fn spot_name(w: &Work, p: &app_doc::steps::Spot3) -> Said {
    use app_doc::steps::Spot3::*;
    let step = |id: &u32| w.part.step(*id).map_or(say!("a sketch that is gone"), |s| Said::name(s.name.clone()));
    match p {
        Zero => say!("Middle of the space"), Start(e) | End(e) => match edge_info(w, e).map(|i| i.kind) { Some(EdgeKind::Line { .. }) | None => say!("Corner"), _ => say!("End of an edge") }, Middle(_) => say!("Middle of an edge"), Centre(_) => say!("Middle of a round edge"),
        Face(f) => say!("Middle of {}", face_name(w, f).inside()),
        Dot((id, (_, which))) => say!("{} of {}", match which { 1 | 2 => say!("End of a line"), 3 => say!("Middle of a line"), _ => say!("Point") }, step(id)), Step(id) => step(id),
    }
}

pub fn name(w: &Work, s: &Sel) -> Said {
    match s {
        Sel::Face(f) => face_name(w, f), Sel::Edge(e) => edge_name(w, e), Sel::Step(id) => w.part.step(*id).map_or(Said::default(), |s| Said::from(s.name.clone())), Sel::Body(b) => w.body_name(*b), Sel::Plane(o) => plane_name(w, o),
        Sel::Spot(p) => spot_name(w, p),
        Sel::Shape(id, _) => w.part.step(*id).map_or(say!("Shape"), |s| say!("Shape of {}", s.name)), Sel::Line(id, _) => w.part.step(*id).map_or(say!("Line"), |s| say!("Line of {}", s.name)),
    }
}

/// Where the arrow on a face stands and where it leads. `None` for faces whose number does not move them that way.
pub fn arrow(w: &Work, f: &Face, at: Option<Vec3>) -> Option<(Vec3, Vec3, Drive)> {
    let d = drive(w, f).filter(|d| d.gain.abs() > 1e-9)?;
    let (b, i) = w.find_face(f)?;
    let s = &w.shown[b].seen.faces[i];
    let p = at.unwrap_or(s.spot);
    let (p, n) = match s.sits {
        // the place it was clicked, moved onto the face where that is now
        Sits::Plane { o, n } => (p - n * (p - o).dot(n), n),
        Sits::Cylinder { o, axis, r } => { let q = p - o; let c = o + axis * q.dot(axis); let u = (p - c).normalized()?; (c + u * r, if s.hollow { -u } else { u }) }
        Sits::Sphere { o, r } => { let u = (p - o).normalized()?; (o + u * r, u) }
        _ => return None,
    };
    Some((p, n, d))
}
