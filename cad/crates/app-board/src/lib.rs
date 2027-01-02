//! A circuit board of KiCad for the case around it: what is where on it ([`app_doc::case::Board`]), and how it looks with
//! its real parts. Falkonda reads the file and finds the models; what a part means for a case is decided here.
pub mod harness;
pub mod live;
pub mod product;
pub mod runner;
mod plug;
mod rim;

use app_doc::case::{Board, Peg, Thing};
use ecad_say::{Said, say};
use app_doc::circuit::{Circuit, Rim};
use app_stage::Surface;
use app_stage::mesh::{EdgeLine, Mesh, corner};
use ecad_board::{Board as File, Footprint, Geometry, Layer, PadKind};
use ecad_space::{Finder, Shelf, Source, Space};
use kern_math::{Point3, Vec3};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Arc;

/// The colour of the material inside of a board.
pub const CORE: [f32; 3] = [0.55, 0.55, 0.38];
/// How the files of KiCad end.
pub const END: &str = "kicad_pcb";

/// A board that was read. The upper side of the board is at height zero.
#[derive(Clone)]
pub struct Read {
    pub board: Board, pub looks: Vec<(Arc<Mesh>, Surface)>,
    /// Its true outline, and then every hole that is cut out of it.
    pub rims: Vec<Rim>,
    /// All looks that have gaps in one, the number of the look as the number of the face: together they are whole again, as the
    /// top, the walls and the underside of the board are. Only for cutting them open.
    pub loose: Arc<Loose>,
    /** What could not be read as it should. */ pub notes: Vec<Said>,
}

/// See [`Read::loose`]; `of` says for each look whether it is in there.
pub struct Loose { pub mesh: Mesh, pub of: Vec<bool> }
impl Default for Loose { fn default() -> Self { Self { mesh: Mesh::empty(), of: vec![] } } }

/// Boxes around what stands out above and below the board, and the points of the part for whoever wants to look closer.
#[derive(Default)]
struct Body { points: Vec<([f64; 3], bool)>, guess: bool, there: bool }
impl Body {
    fn around(&self, keep: impl Fn(&[f64; 3]) -> bool) -> Option<[f64; 6]> {
        self.points.iter().map(|p| p.0).filter(keep).fold(None, |b: Option<[f64; 6]>, p| Some(match b { None => [p[0], p[1], p[2], p[0], p[1], p[2]], Some(b) => [b[0].min(p[0]), b[1].min(p[1]), b[2].min(p[2]), b[3].max(p[0]), b[4].max(p[1]), b[5].max(p[2])] }))
    }
}

fn r3(v: f64) -> f64 { let v = (v * 1e3).round() / 1e3; if v == 0.0 { 0.0 } else { v } }

/// Changes when the file does. Cheap enough to ask every few seconds.
pub fn stamp(p: &Path) -> Option<String> { let m = std::fs::metadata(p).ok()?; Some(format!("{}-{}", m.len(), m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis())) }

/// Why a board cannot be read, for people who do not know what is in the file. The same words as where boards are opened.
fn unread(e: &ecad_board::ReadError) -> Said {
    use ecad_board::ReadError as No;
    use ecad_sexpr::ErrorKind as Kind;
    match e {
        No::File(e) if e.kind() == std::io::ErrorKind::PermissionDenied => say!("you may not read it"),
        No::Syntax(e) => match e.kind {
            Kind::Empty => say!("the file is empty"),
            Kind::ExpectedList => say!("it is not a circuit board"),
            Kind::UnclosedList | Kind::UnterminatedString => say!("its end is missing, as if it was not copied or saved completely"),
            _ => e.to_string().into(),
        },
        No::NotABoard(_) => say!("there is no board in it"),
        _ => e.to_string().into(),
    }
}

/// Reads a board. `keep` is a folder for models that took long to read.
pub fn read(path: &Path, keep: Option<&Path>) -> Result<Read, Said> {
    let stamp = stamp(path).ok_or(say!("The file is not there"))?;
    let file = File::open(path).map_err(|e| unread(&e))?;
    let mut finder = Finder::new(ecad_library::Places::of_user(path.parent().unwrap_or(Path::new("."))));
    let space = Space::new(&file, &mut finder);
    let mut shelf = Shelf::new(keep.map(Path::to_path_buf), ecad_compute::Compute::new(Default::default()), || {});
    shelf.fetch(&file, &space);
    shelf.finish();
    let mut notes = vec![];
    if !space.body.has_outline { notes.push(say!("The board has no closed outline. A box around everything on it is used instead.")); }
    let half = space.body.thickness as f64 / 2.0;
    let mut paint = Paint::default();
    paint.board(&space, half);

    let mut bodies: Vec<Body> = file.footprints.iter().map(|_| Body::default()).collect();
    for q in space.parts.iter().filter(|q| !q.is_left_out) {
        let Some(s) = q.source.as_ref().and_then(|s| shelf.get(s)).flatten() else { continue };
        let b = &mut bodies[q.footprint as usize];
        (b.there, b.guess) = (true, b.guess | (q.is_guess || matches!(q.source, Some(Source::Made(..))) && q.is_guess));
        for k in &s.pieces {
            let p: Vec<[f64; 3]> = k.points.iter().map(|p| { let p = q.place.point(*p); [p[0] as f64, p[1] as f64, p[2] as f64 - half] }).collect();
            let n: Vec<Vec3> = k.normals.iter().map(|n| { let d = q.place.direction(*n); Vec3::new(d[0] as f64, d[1] as f64, d[2] as f64).normalized().unwrap_or(Vec3::Z) }).collect();
            b.points.extend(p.iter().map(|p| (*p, k.material.metal)));
            paint.put(Surface { color: k.material.color, metal: if k.material.metal { 0.8 } else { 0.0 }, rough: k.material.roughness }, &p, &n, &k.triangles);
        }
    }

    let [lo, hi] = space.body.bounds.map(|p| p.map(|v| v as f64));
    // Zero is the middle of the outline already, unless a box stands in for it.
    let (w, d, t) = (r3(hi[0] - lo[0]), r3(hi[1] - lo[1]), r3(space.body.thickness as f64));
    let mut board = Board { name: path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned()), file: path.to_string_lossy().into_owned(), stamp, w, d, t, from: [r3(space.origin.x as f64 * 1e-6), r3(space.origin.y as f64 * 1e-6)], ..Board::default() };
    (board.r, board.odd) = corners(&space, w, d);
    let mains = ecad_isolation::circuits(&file, &ecad_roles::Roles::of(&file));
    board.live = mains.mains().is_some();
    let at = |p: ecad_geom::Pt| { let q = space.at(p); [q[0] as f64, q[1] as f64] };
    let mut no = 0;
    for (f, b) in file.footprints.iter().zip(&bodies) {
        no += 1;
        if let Some((p, d)) = screw_hole(f) { let [x, y] = at(p); board.pegs.push(Peg { no, id: name(f, no), x: r3(x), y: r3(y), d: r3(d) }); if !b.there { continue; } }
        if !b.there || f.has_attribute("dnp") { continue; }
        let above = b.around(|p| p[2] > 0.05).map(|b| [r3(b[0]), r3(b[1]), r3(b[3]), r3(b[4]), r3(b[5])]);
        let below = b.around(|p| p[2] < -t - 0.05).map(|b| [r3(b[0]), r3(b[1]), r3(b[3]), r3(b[4]), r3(-b[2] - t)]);
        if above.is_none() && below.is_none() { continue; }
        let live = f.pads.iter().any(|p| mains.is_mains(p.net));
        let mut thing = Thing { no, id: name(f, no), above, below, guess: b.guess, live, ..Thing::default() };
        plug::look(&mut thing, f, b, &board, &f.pads.iter().map(|p| at(p.position)).collect::<Vec<_>>());
        board.things.push(thing);
    }
    // Some boards have their screw holes drawn into the outline instead.
    if board.pegs.is_empty() {
        for s in &file.shapes { if s.layers.contains(Layer::EDGE) && let Geometry::Circle { center, radius } = &s.geometry { let r = *radius as f64 * 1e-6; if (1.0..=3.2).contains(&r) { no += 1; let [x, y] = at(*center); let id = format!("H{}", board.pegs.len() + 1); board.pegs.push(Peg { no, id, x: r3(x), y: r3(y), d: r3(2.0 * r) }); } } }
    }
    settle(&mut board);
    let l: Vec<&str> = board.things.iter().filter(|t| t.guess).map(|t| &t.id[..]).collect();
    match &l[..] { [] => {} [a] => notes.push(say!("No 3D model was found for {a}. Its height is a guess.")), [a, b] => notes.push(say!("No 3D models were found for {a} and {b}. Their heights are a guess.")), [a, b, r @ ..] => notes.push(say!("No 3D models were found for {a}, {b} and {n} more. Their heights are a guess.", n = r.len())) }
    let looks = paint.done();
    let loose = Arc::new(loose(&looks));
    let rims = outline(&space);
    Ok(Read { board, looks, rims, loose, notes })
}

/// Numbers from 1 without gaps, holes and parts in the order of their names, whatever the order in the file.
fn settle(b: &mut Board) {
    b.pegs.sort_by_key(|p| order(&p.id));
    b.things.sort_by_key(|t| order(&t.id));
    let mut n = 0;
    for p in &mut b.pegs { n += 1; p.no = n; }
    for t in &mut b.things { n += 1; t.no = n; }
}
/// `R2` before `R10`.
fn order(s: &str) -> (String, u64, String) { let i = s.find(|c: char| c.is_ascii_digit()).unwrap_or(s.len()); let j = s[i..].find(|c: char| !c.is_ascii_digit()).map_or(s.len(), |j| i + j); (s[..i].into(), s[i..j].parse().unwrap_or(0), s[j..].into()) }
fn name(f: &Footprint, no: u32) -> String { let r = f.reference().trim(); if r.is_empty() || r.starts_with("REF") { ecad_say::plain!("No. {no}") } else { r.into() } }

/// The hole of a footprint that only holds a screw.
fn screw_hole(f: &Footprint) -> Option<(ecad_geom::Pt, f64)> {
    let lib = f.lib_id.to_uppercase();
    let named = lib.contains("MOUNT") && lib.contains("HOLE") || lib.contains("MOUNTINGHOLE");
    let mut holes = f.pads.iter().filter_map(|p| { let d = p.drill?; Some((p.position, d.size.x.max(d.size.y) as f64 * 1e-6, p.kind == PadKind::Mechanical)) });
    let big = holes.clone().max_by(|a, b| a.1.total_cmp(&b.1))?;
    let alone = holes.all(|h| h.0 == big.0 || h.1 < 0.5 * big.1) && f.pads.iter().filter(|p| p.drill.is_none()).count() == 0;
    ((named || alone && big.2) && (1.8..=6.6).contains(&big.1)).then_some((big.0, big.1))
}

/// How round the corners of the outline are, and whether it is something else than a box with round corners.
fn corners(s: &Space, w: f64, d: f64) -> (f64, bool) {
    let f = &s.body.face;
    let area: f64 = f.triangles.iter().map(|t| { let [a, b, c] = t.map(|i| f.points[i as usize].map(|v| v as f64)); 0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() }).sum();
    let holes: f64 = s.body.holes.iter().filter(|h| h.in_outline).map(|h| std::f64::consts::PI * (h.radius as f64).powi(2)).sum();
    // four corners of radius r take (4 - pi) r^2 away
    let r = ((w * d - area - holes).max(0.0) / (4.0 - std::f64::consts::PI)).sqrt();
    // where the diagonal of a corner meets a rounding of that size
    let reach = f.points.iter().map(|p| (p[0].abs() as f64 - w / 2.0) + (p[1].abs() as f64 - d / 2.0)).fold(f64::MIN, f64::max);
    let is = -reach / (2.0 - std::f64::consts::SQRT_2);
    (r3((is * 100.0).round() / 100.0).max(0.0), (r - is).abs() > 0.35 || is > 0.45 * w.min(d))
}

fn loose(l: &[(Arc<Mesh>, Surface)]) -> Loose {
    let of: Vec<bool> = l.iter().map(|l| !l.0.closed()).collect();
    let (mut v, mut tri) = (vec![], vec![]);
    for (i, (m, _)) in l.iter().enumerate().filter(|l| of[l.0]) {
        let from = v.len() as u32;
        v.extend(m.v.iter().map(|c| { let mut c = *c; c[6] = f32::from_bits(i as u32); c }));
        tri.extend(m.tri.iter().map(|t| t.map(|k| k + from)));
    }
    Loose { mesh: Mesh::new(v, tri, l.len(), vec![]), of }
}

/// The lines around a flat piece and around the holes in it: the sides that only one triangle has.
fn rims(tri: &[[u32; 3]], at: impl Fn(u32) -> Point3) -> Vec<EdgeLine> {
    let all: HashSet<[u32; 2]> = tri.iter().flat_map(|t| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]]).collect();
    let mut next: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for [a, b] in all.iter().filter(|e| !all.contains(&[e[1], e[0]])) { next.entry(*a).or_default().push(*b); }
    let mut out = vec![];
    while let Some(from) = next.keys().next().copied() {
        let (mut l, mut i) = (vec![at(from)], from);
        while let Some(n) = next.get_mut(&i).and_then(Vec::pop) { if next[&i].is_empty() { next.remove(&i); } l.push(at(n)); i = n; if i == from { break; } }
        if l.len() > 2 { out.push(EdgeLine { pts: l, sharp: true, faces: [0, 0] }); }
    }
    out
}

/// Everything of one colour becomes one mesh.
#[derive(Default)]
struct Paint(Vec<(Surface, Vec<[f32; 7]>, Vec<[u32; 3]>, Vec<EdgeLine>)>);
impl Paint {
    fn put(&mut self, s: Surface, p: &[[f64; 3]], n: &[Vec3], t: &[[u32; 3]]) {
        let i = self.0.iter().position(|a| a.0 == s).unwrap_or_else(|| { self.0.push((s, vec![], vec![], vec![])); self.0.len() - 1 });
        let (_, v, tri, _) = &mut self.0[i];
        let from = v.len() as u32;
        v.extend(p.iter().zip(n).map(|(p, n)| corner(Point3::new(p[0], p[1], p[2]), *n, 0)));
        tri.extend(t.iter().map(|t| t.map(|i| i + from)));
    }
    fn lines(&mut self, s: Surface, l: Vec<EdgeLine>) { if let Some(a) = self.0.iter_mut().find(|a| a.0 == s) { a.3.extend(l); } }
    fn board(&mut self, s: &Space, half: f64) {
        let b = &s.body;
        for (i, z, n) in [(0, 0.0, Vec3::Z), (1, -2.0 * half, -Vec3::Z)] {
            let p: Vec<[f64; 3]> = b.face.points.iter().map(|p| [p[0] as f64, p[1] as f64, z]).collect();
            let t: Vec<[u32; 3]> = b.face.triangles.iter().map(|t| if i == 0 { *t } else { [t[0], t[2], t[1]] }).collect();
            let c = s.look.mask[i];
            let look = Surface { color: [c[0], c[1], c[2]], metal: 0.0, rough: 0.45 };
            self.put(look, &p, &vec![n; p.len()], &t);
            self.lines(look, rims(&t, |i| { let p = p[i as usize]; Point3::new(p[0], p[1], p[2]) }));
        }
        for (m, color, metal) in [(&b.walls, CORE, 0.0), (&b.plating, [0.80, 0.68, 0.36], 0.8)] {
            let p: Vec<[f64; 3]> = m.points.iter().map(|p| [p[0] as f64, p[1] as f64, p[2] as f64 - half]).collect();
            let n: Vec<Vec3> = m.normals.iter().map(|n| Vec3::new(n[0] as f64, n[1] as f64, n[2] as f64)).collect();
            self.put(Surface { color, metal, rough: 0.7 }, &p, &n, &m.triangles);
        }
        // holes that the outline knows nothing of are dark plugs, just higher than the board, so that a cut shows them too
        let dark = Surface { color: [0.09, 0.09, 0.10], metal: 0.0, rough: 0.9 };
        for h in b.holes.iter().filter(|h| !h.in_outline && h.radius > 0.4) {
            const N: u32 = 32;
            let ring = |z: f64| -> Vec<[f64; 3]> { (0..N).map(|i| { let a = f64::from(i) / f64::from(N) * std::f64::consts::TAU; [h.middle[0] as f64 + h.radius as f64 * a.cos(), h.middle[1] as f64 + h.radius as f64 * a.sin(), z] }).collect() };
            let (top, low) = (ring(0.02), ring(-2.0 * half - 0.02));
            for (p, up) in [(&top, true), (&low, false)] {
                let t: Vec<[u32; 3]> = (1..N - 1).map(|i| if up { [0, i, i + 1] } else { [0, i + 1, i] }).collect();
                self.put(dark, p, &vec![if up { Vec3::Z } else { -Vec3::Z }; p.len()], &t);
                self.lines(dark, rims(&t, |i| { let p = p[i as usize]; Point3::new(p[0], p[1], p[2]) }));
            }
            let p: Vec<[f64; 3]> = top.iter().chain(&low).copied().collect();
            let n: Vec<Vec3> = p.iter().map(|p| Vec3::new(p[0] - h.middle[0] as f64, p[1] - h.middle[1] as f64, 0.0).normalized().unwrap_or(Vec3::X)).collect();
            let t: Vec<[u32; 3]> = (0..N).flat_map(|i| { let j = (i + 1) % N; [[i, N + i, N + j], [i, N + j, j]] }).collect();
            self.put(dark, &p, &n, &t);
        }
    }
    fn done(self) -> Vec<(Arc<Mesh>, Surface)> { self.0.into_iter().filter(|a| !a.2.is_empty()).map(|(s, v, t, l)| (Arc::new(Mesh::new(v, t, 1, l)), s)).collect() }
}

/// The outline and what is cut out of it, the largest first.
fn outline(s: &Space) -> Vec<Rim> {
    let f = &s.body.face;
    let mut l: Vec<(f64, Rim)> = rims(&f.triangles, |i| { let p = f.points[i as usize]; Point3::new(p[0] as f64, p[1] as f64, 0.0) }).into_iter().map(|l| {
        let p: Vec<[f64; 2]> = l.pts[..l.pts.len() - 1].iter().map(|p| [p.x, p.y]).collect();
        let area: f64 = (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); (a[0] * b[1] - a[1] * b[0]) / 2.0 }).sum();
        (area.abs(), rim::rim(&p))
    }).filter(|l| l.1.at.len() > 1 && l.0 > 0.01).collect();
    l.sort_by(|a, b| b.0.total_cmp(&a.0));
    l.into_iter().map(|l| l.1).collect()
}
impl Read { pub fn circuit(&self) -> Circuit { Circuit { board: Arc::new(self.board.clone()), rims: self.rims.clone() } } }
