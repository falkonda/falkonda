//! Collada, in which most robots of ROS keep what they look like. Read here and not by a crate: the one there is forgets a thing that is
//! put in twice, and which colour belongs to which triangles.
use ecad_say::{Said, say};
use crate::Mesh;
use crate::read::{Body, Meshes};
use kern_math::Vec3;
use std::collections::HashMap;

type N<'a, 'b> = roxmltree::Node<'a, 'b>;
/// Three rows of four numbers.
type M = [[f64; 4]; 3];
const ONE: M = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
fn times(a: &M, b: &M) -> M { std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum::<f64>() + if j == 3 { a[i][3] } else { 0.0 })) }
fn put(m: &M, p: Vec3) -> Vec3 { let r = |i: usize| m[i][0] * p.x + m[i][1] * p.y + m[i][2] * p.z + m[i][3]; Vec3::new(r(0), r(1), r(2)) }
fn det(m: &M) -> f64 { Vec3::new(m[0][0], m[1][0], m[2][0]).dot(Vec3::new(m[0][1], m[1][1], m[2][1]).cross(Vec3::new(m[0][2], m[1][2], m[2][2]))) }

fn named<'a, 'b>(n: N<'a, 'b>, name: &'static str) -> impl Iterator<Item = N<'a, 'b>> { n.children().filter(move |c| c.is_element() && c.tag_name().name() == name) }
fn kid<'a, 'b>(n: N<'a, 'b>, name: &'static str) -> Option<N<'a, 'b>> { named(n, name).next() }
fn deep<'a, 'b>(n: N<'a, 'b>, name: &'static str) -> Option<N<'a, 'b>> { n.descendants().find(|c| c.tag_name().name() == name) }
fn reals(n: N<'_, '_>) -> Vec<f64> { n.text().unwrap_or_default().split_whitespace().filter_map(|w| w.parse().ok()).collect() }
fn link<'a>(n: N<'a, '_>, k: &str) -> &'a str { n.attribute(k).unwrap_or_default().trim_start_matches('#') }

struct Doc<'a, 'b> { ids: HashMap<&'a str, N<'a, 'b>>, out: Vec<Body>, count: usize }

/// All in millimetres. Which way is up is not looked at: the robots of ROS, for which such files are made, don't either.
pub fn read(b: &[u8]) -> Result<Meshes, Said> {
    let s = String::from_utf8_lossy(b);
    let d = roxmltree::Document::parse_with_options(s.trim_start_matches('\u{feff}').trim_start(), roxmltree::ParsingOptions { allow_dtd: true, nodes_limit: u32::MAX, ..Default::default() }).map_err(|e| say!("it is damaged: {e}"))?;
    let top = d.root_element();
    if top.tag_name().name() != "COLLADA" { return Err(say!("it is no Collada file")); }
    let unit = kid(top, "asset").and_then(|a| kid(a, "unit")).and_then(|u| u.attribute("meter")?.trim().parse::<f64>().ok()).filter(|u| *u > 0.0 && u.is_finite()).unwrap_or(1.0) * 1000.0;
    let mut q = Doc { ids: top.descendants().filter_map(|n| Some((n.attribute("id")?, n))).collect(), out: vec![], count: 0 };
    let mut start = ONE;
    for (i, r) in start.iter_mut().enumerate() { r[i] = unit; }
    let shown = kid(top, "scene").and_then(|s| kid(s, "instance_visual_scene")).and_then(|i| q.ids.get(link(i, "url")).copied()).or_else(|| deep(top, "visual_scene"));
    match shown {
        Some(s) => for n in named(s, "node") { q.node(n, &start, 0)?; },
        // only shapes, and nobody says where
        None => for g in top.descendants().filter(|n| n.tag_name().name() == "geometry") { q.shape(g, &start, &HashMap::new())?; },
    }
    Ok(Meshes { bodies: q.out, unit: Some(unit) })
}

impl<'a, 'b> Doc<'a, 'b> {
    fn node(&mut self, n: N<'a, 'b>, m: &M, level: u32) -> Result<(), Said> {
        if level > 64 { return Err(say!("its parts lie in each other without an end")); }
        let mut m = *m;
        for t in n.children().filter(N::is_element) {
            let v = if matches!(t.tag_name().name(), "matrix" | "translate" | "rotate" | "scale") { reals(t) } else { continue };
            let by: M = match (t.tag_name().name(), &v[..]) {
                ("matrix", v) if v.len() == 16 => std::array::from_fn(|i| std::array::from_fn(|j| v[4 * i + j])),
                ("translate", &[x, y, z]) => [[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z]],
                ("scale", &[x, y, z]) => [[x, 0.0, 0.0, 0.0], [0.0, y, 0.0, 0.0], [0.0, 0.0, z, 0.0]],
                ("rotate", &[x, y, z, a]) => {
                    let Some(u) = Vec3::new(x, y, z).normalized() else { continue };
                    let (s, c) = a.to_radians().sin_cos();
                    let k = 1.0 - c;
                    [[c + u.x * u.x * k, u.x * u.y * k - u.z * s, u.x * u.z * k + u.y * s, 0.0], [u.y * u.x * k + u.z * s, c + u.y * u.y * k, u.y * u.z * k - u.x * s, 0.0], [u.z * u.x * k - u.y * s, u.z * u.y * k + u.x * s, c + u.z * u.z * k, 0.0]]
                }
                _ => continue,
            };
            m = times(&m, &by);
        }
        for t in n.children().filter(N::is_element) {
            match t.tag_name().name() {
                "node" => self.node(t, &m, level + 1)?,
                "instance_node" => if let Some(o) = self.ids.get(link(t, "url")).copied() { self.node(o, &m, level + 1)?; },
                "instance_geometry" | "instance_controller" => {
                    let mut to = self.ids.get(link(t, "url")).copied();
                    // a skin over bones: only what it is laid over
                    if let Some(s) = to.filter(|o| o.tag_name().name() == "controller").and_then(|o| deep(o, "skin")) { to = self.ids.get(link(s, "source")).copied(); }
                    let colors = t.descendants().filter(|n| n.tag_name().name() == "instance_material").filter_map(|i| Some((i.attribute("symbol")?, self.color(link(i, "target"))?))).collect();
                    if let Some(g) = to { self.shape(g, &m, &colors)?; }
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn color(&self, material: &str) -> Option<[u8; 3]> {
        let e = self.ids.get(link(kid(*self.ids.get(material)?, "instance_effect")?, "url"))?;
        let c = reals(kid(deep(*e, "diffuse")?, "color")?);
        if let [r, g, b, ..] = c[..] { Some([r, g, b].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)) } else { None }
    }
    fn shape(&mut self, g: N<'a, 'b>, m: &M, colors: &HashMap<&'a str, [u8; 3]>) -> Result<(), Said> {
        let Some(mesh) = kid(g, "mesh") else { return Ok(()) };
        // what is mirrored would be inside out
        let over = det(m) < 0.0;
        let mut found: Vec<Body> = vec![];
        let mut points: HashMap<&str, Vec<Vec3>> = HashMap::new();
        for t in mesh.children().filter(N::is_element) {
            let kind = t.tag_name().name();
            if !matches!(kind, "triangles" | "polylist" | "polygons" | "tristrips" | "trifans") { continue; }
            let inputs: Vec<(usize, &str, &str)> = named(t, "input").map(|i| (i.attribute("offset").and_then(|o| o.parse().ok()).unwrap_or(0), i.attribute("semantic").unwrap_or_default(), link(i, "source"))).collect();
            let Some(&(off, _, from)) = inputs.iter().find(|i| i.1 == "VERTEX") else { continue };
            let step = inputs.iter().map(|i| i.0).max().unwrap_or(0) + 1;
            let source = self.ids.get(from).and_then(|v| named(*v, "input").find(|i| i.attribute("semantic") == Some("POSITION"))).map_or(from, |i| link(i, "source"));
            if !points.contains_key(source) {
                let Some(s) = self.ids.get(source) else { continue };
                let v = kid(*s, "float_array").map(reals).unwrap_or_default();
                let wide = deep(*s, "accessor").and_then(|a| a.attribute("stride")?.parse::<usize>().ok()).unwrap_or(3).max(3);
                points.insert(source, v.chunks_exact(wide).map(|c| put(m, Vec3::new(c[0], c[1], c[2]))).collect());
            }
            let all = &points[source];
            let corners = |n: N<'_, '_>| -> Vec<u32> { n.text().unwrap_or_default().split_whitespace().skip(off).step_by(step).filter_map(|w| w.parse().ok()).collect() };
            let mut tri: Vec<[u32; 3]> = vec![];
            for p in named(t, "p") {
                let c = corners(p);
                let fan = |c: &[u32], tri: &mut Vec<[u32; 3]>| tri.extend((1..c.len().saturating_sub(1)).map(|i| [c[0], c[i], c[i + 1]]));
                match kind {
                    "triangles" => tri.extend(c.chunks_exact(3).map(|c| [c[0], c[1], c[2]])),
                    "polylist" => { let mut at = 0; for n in kid(t, "vcount").map(reals).unwrap_or_default() { let to = (at + n as usize).min(c.len()); fan(&c[at..to], &mut tri); at = to; } }
                    "tristrips" => tri.extend((2..c.len()).map(|i| if i % 2 == 0 { [c[i - 2], c[i - 1], c[i]] } else { [c[i - 1], c[i - 2], c[i]] })),
                    _ => fan(&c, &mut tri),
                }
            }
            self.count += tri.len();
            if self.count > 60_000_000 { return Err(say!("it is too large")); }
            if over { for t in &mut tri { t.swap(1, 2); } }
            let color = t.attribute("material").and_then(|s| colors.get(s).copied());
            let mut mesh = Mesh::default();
            let mut to: HashMap<u32, u32> = HashMap::new();
            for t in tri { if t.iter().any(|c| *c as usize >= all.len()) { continue; } mesh.triangles.push(t.map(|c| *to.entry(c).or_insert_with(|| { mesh.corners.push(all[c as usize]); mesh.corners.len() as u32 - 1 }))); }
            if mesh.triangles.is_empty() { continue; }
            // one thing of one colour stays one, however often its file begins anew
            match found.iter_mut().find(|b| b.color == color) {
                Some(b) => { let n = b.mesh.corners.len() as u32; b.mesh.corners.extend(mesh.corners); b.mesh.triangles.extend(mesh.triangles.into_iter().map(|t| t.map(|c| c + n))); }
                None => found.push(Body { name: g.attribute("name").or(g.attribute("id")).unwrap_or_default().into(), color, mesh }),
            }
        }
        self.out.extend(found);
        Ok(())
    }
}
