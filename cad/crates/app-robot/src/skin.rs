//! Triangles: what the files of a robot hold, and the simple shapes around them.
use ecad_say::{Said, say};
use crate::{Heavy, MM, Robot};
use app_mesh::{Body, Kind, Mesh, Meshes};
use kern_math::Vec3;
use parry3d_f64::math::Vector;
use parry3d_f64::transformation::{try_convex_hull, vhacd::{VHACD, VHACDParameters}};
use std::path::Path;

/// The triangles of a file of a robot, in metres unless its scale says something else.
pub fn load(r: &Robot, file: &Path) -> Result<Meshes, Said> {
    let b = r.bytes(file)?;
    let end = file.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if end == "msh" { return msh(&b); }
    let kind = Kind::of(&end).ok_or_else(|| say!("files that end with .{end} are not known"))?;
    let mut m = app_mesh::read(kind, &b)?;
    // these say themselves how large they are, and come in millimetres then
    if m.unit.take().is_some() { for b in &mut m.bodies { for c in &mut b.mesh.corners { *c = *c / MM; } } }
    Ok(m)
}
/// The own format of MuJoCo.
fn msh(b: &[u8]) -> Result<Meshes, Said> {
    let n = |i: usize| b.get(4 * i..4 * i + 4).map(|v| i32::from_le_bytes([v[0], v[1], v[2], v[3]]));
    // its length follows from its first four numbers. Nothing is asked for that is not there
    let (Some(v), Some(m), Some(t), Some(f)) = (n(0), n(1), n(2), n(3)) else { return Err(say!("it is cut off")) };
    if [v, m, t, f].iter().any(|n| *n < 0) || 16 + 12 * (i64::from(v) + i64::from(m) + i64::from(f)) + 8 * i64::from(t) != b.len() as i64 { return Err(say!("it is damaged")); }
    let m = mjcf_rs::msh::parse(b).map_err(|e| e.to_string())?;
    let mesh = Mesh { corners: m.vertices.chunks_exact(3).map(|c| Vec3::new(c[0].into(), c[1].into(), c[2].into())).collect(), triangles: m.faces.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).filter(|t| t.iter().all(|c| (*c as i64) < i64::from(v))).collect() };
    if mesh.triangles.is_empty() { return Err(say!("there are no triangles in it")); }
    Ok(Meshes { bodies: vec![Body { mesh, ..Body::default() }], unit: None })
}

/// All bodies of a file as one, stretched.
pub fn one(m: &Meshes, scale: [f64; 3]) -> Mesh {
    let mut o = Mesh::default();
    let over = scale[0] * scale[1] * scale[2] < 0.0;
    for b in &m.bodies {
        let n = o.corners.len() as u32;
        o.corners.extend(b.mesh.corners.iter().map(|c| Vec3::new(c.x * scale[0], c.y * scale[1], c.z * scale[2])));
        o.triangles.extend(b.mesh.triangles.iter().map(|t| { let t = t.map(|c| c + n); if over { [t[0], t[2], t[1]] } else { t } }));
    }
    o
}
pub fn corners(m: &Mesh) -> impl Iterator<Item = [Vec3; 3]> { m.triangles.iter().map(|t| t.map(|c| m.corners[c as usize])) }
pub fn weigh(m: &Mesh, density: f64) -> Option<Heavy> { Heavy::of_triangles(corners(m), density) }

/// As a binary STL file, each number times `by`.
pub fn stl(m: &Mesh, by: f64) -> Vec<u8> {
    let mut b = vec![0u8; 80];
    b.extend((m.triangles.len() as u32).to_le_bytes());
    for t in corners(m) {
        let n = (t[1] - t[0]).cross(t[2] - t[0]).normalized().unwrap_or(Vec3::ZERO);
        for p in [n, t[0] * by, t[1] * by, t[2] * by] { for v in [p.x, p.y, p.z] { b.extend((v as f32).to_le_bytes()); } }
        b.extend([0, 0]);
    }
    b
}

fn away(p: &[Vec3]) -> Vec<Vector> { p.iter().map(|p| Vector::new(p.x, p.y, p.z)).collect() }
fn back((p, t): (Vec<Vector>, Vec<[u32; 3]>)) -> Mesh { Mesh { corners: p.iter().map(|p| Vec3::new(p.x, p.y, p.z)).collect(), triangles: t } }
/// What a rubber skin around all of it would be. None if it is flat.
pub fn hull(p: &[Vec3]) -> Option<Mesh> {
    // the same corner is in many triangles
    let mut p = p.to_vec();
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)).then(a.z.total_cmp(&b.z)));
    p.dedup();
    let m = back(try_convex_hull(&away(&p)).ok()?);
    (m.triangles.len() >= 4 && weigh(&m, 1.0).is_some()).then_some(m)
}
/// Several of them, that follow a hollow shape better than one does.
pub fn hulls(m: &Mesh, most: u32) -> Vec<Mesh> {
    let how = VHACDParameters { concavity: 0.01, resolution: 64, max_convex_hulls: most.max(1), ..VHACDParameters::default() };
    VHACD::decompose(&how, &away(&m.corners), &m.triangles, false).compute_convex_hulls(4).into_iter().map(back).filter(|m| m.triangles.len() >= 4).collect()
}
