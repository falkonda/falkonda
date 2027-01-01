//! A small still picture of the design, drawn by the processor. It shows while the page opens, and where no program may run in a page, as
//! in the preview of many mail programs.
use crate::pack::{Model, placed, unfolded};
use app_stage::cam::{Cam, corners};
use kern_math::{Aabb3, Transform, Vec3};

const SIZE: (usize, usize) = (560, 400);
/// So many points across become one.
const FINE: usize = 2;

/// Where everything stands at first.
pub fn places(m: &Model) -> Vec<Transform> {
    let a = app_joint::Assembly::from_text(&m.joints).ok();
    let world: Vec<Transform> = a.as_ref().map_or(vec![], |a| a.components().iter().map(|c| a.world(c.id).transform()).collect());
    m.stands.iter().map(|s| { let t = placed(&s.place).unwrap_or(Transform::IDENTITY); s.comp.and_then(|c| world.get(c as usize)).map_or(t, |w| t.then(w)) }).collect()
}
/// The picture as a PNG with nothing behind it.
pub fn png(m: &Model) -> Vec<u8> { let (w, h) = SIZE; packed(w, h, &draw(m, w, h)) }

/// Red, green, blue and how much of it there is, row by row from the top.
pub fn draw(m: &Model, w: usize, h: usize) -> Vec<[u8; 4]> {
    let at = places(m);
    let boxes: Vec<Aabb3> = m.forms.iter().map(|f| Aabb3::from_points(f.faces.iter().flat_map(|q| &q.at).map(|p| f.place(*p)))).collect();
    let all = m.stands.iter().zip(&at).filter(|(s, _)| !boxes[s.form as usize].is_empty()).fold(Aabb3::EMPTY, |b, (s, t)| b.union(Aabb3::from_points(corners(boxes[s.form as usize]).map(|p| t.point(p)))));
    let (wide, high) = (w * FINE, h * FINE);
    let e = Cam { yaw: m.yaw, pitch: m.pitch, ..Cam::default() }.fit(all, wide as f64, high as f64, [0.0; 4], 1.06).eye(wide as f64, high as f64, all);
    let mut deep = vec![f32::INFINITY; wide * high];
    let mut ink = vec![[0f32; 4]; wide * high];
    let (key, side) = ((e.z * 0.75 + e.x * 0.35 + e.y * 0.65).normalized().unwrap_or(Vec3::Z), (e.x - e.y * 0.2).normalized().unwrap_or(Vec3::X));
    // what one looks through comes last and is laid over the rest
    for glass in [false, true] { for (s, t) in m.stands.iter().zip(&at) {
        if m.looks[s.look as usize].clear != glass { continue; }
        let f = &m.forms[s.form as usize];
        for q in &f.faces {
            let l = &m.looks[q.look.unwrap_or(s.look) as usize];
            let c = l.color.map(|c| (f32::from(c) / 255.0).powf(2.2));
            let p: Vec<(f64, f64, f64)> = q.at.iter().map(|p| e.project(t.point(f.place(*p)))).collect();
            let light: Vec<f32> = q.out.iter().map(|n| { let n = t.direction(unfolded(*n)); let n = if n.dot(e.z) < 0.0 && f.open { -n } else { n }; (0.34 + 0.16 * n.z + 0.62 * n.dot(key).max(0.0) + 0.12 * n.dot(side).max(0.0)) as f32 }).collect();
            for g in &q.tri {
                let [a, b, c3] = g.map(|i| p[i as usize]);
                let k = g.map(|i| light[i as usize]);
                let area = (b.0 - a.0) * (c3.1 - a.1) - (b.1 - a.1) * (c3.0 - a.0);
                if area.abs() < 1e-9 || a.2 <= 0.0 || b.2 <= 0.0 || c3.2 <= 0.0 { continue; }
                let (x0, x1) = (a.0.min(b.0).min(c3.0).max(0.0) as usize, (a.0.max(b.0).max(c3.0).ceil().max(0.0) as usize).min(wide));
                let (y0, y1) = (a.1.min(b.1).min(c3.1).max(0.0) as usize, (a.1.max(b.1).max(c3.1).ceil().max(0.0) as usize).min(high));
                for y in y0..y1 { for x in x0..x1 {
                    let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                    let u = ((b.0 - px) * (c3.1 - py) - (b.1 - py) * (c3.0 - px)) / area;
                    let v = ((c3.0 - px) * (a.1 - py) - (c3.1 - py) * (a.0 - px)) / area;
                    let r = 1.0 - u - v;
                    if u < 0.0 || v < 0.0 || r < 0.0 { continue; }
                    let z = (u * a.2 + v * b.2 + r * c3.2) as f32;
                    let i = y * wide + x;
                    if z >= deep[i] { continue; }
                    let lit = k[0] * u as f32 + k[1] * v as f32 + k[2] * r as f32;
                    let to = c.map(|c| c * lit * 1.1);
                    if glass { let o = ink[i]; ink[i] = [o[0] * 0.75 + to[0] * 0.25, o[1] * 0.75 + to[1] * 0.25, o[2] * 0.75 + to[2] * 0.25, o[3] * 0.75 + 0.25]; }
                    else { deep[i] = z; ink[i] = [to[0], to[1], to[2], 1.0]; }
                } }
            }
        }
        for l in f.edges.iter().filter(|l| l.sharp) { for q in l.at.windows(2) {
            let (a, b) = (e.project(t.point(f.place(q[0]))), e.project(t.point(f.place(q[1]))));
            if a.2 <= 0.0 || b.2 <= 0.0 { continue; }
            let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil().clamp(1.0, 8000.0);
            for j in 0..=n as usize {
                let k = j as f64 / n;
                let (x, y, z) = (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k);
                if x < 0.0 || y < 0.0 || x >= wide as f64 || y >= high as f64 { continue; }
                let i = y as usize * wide + x as usize;
                if z as f32 <= deep[i] + (e.reach * 4e-3) as f32 { ink[i] = [0.02, 0.022, 0.026, 1.0]; }
            }
        } }
    } }
    (0..w * h).map(|i| {
        let (x, y) = (i % w * FINE, i / w * FINE);
        let mut s = [0f32; 4];
        for dy in 0..FINE { for dx in 0..FINE { let c = ink[(y + dy) * wide + x + dx]; for k in 0..4 { s[k] += c[k]; } } }
        let a = s[3] / (FINE * FINE) as f32;
        let c = |k: usize| if s[3] > 0.0 { ((s[k] / s[3]).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8 } else { 0 };
        [c(0), c(1), c(2), (a * 255.0).round() as u8]
    }).collect()
}

/// The few lines of PNG this needs.
pub fn packed(w: usize, h: usize, px: &[[u8; 4]]) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut put = |kind: &[u8], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let from = out.len();
        out.extend(kind);
        out.extend(data);
        let mut c = !0u32;
        for b in &out[from..] { c ^= u32::from(*b); for _ in 0..8 { c = if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 }; } }
        out.extend((!c).to_be_bytes());
    };
    let mut head = vec![];
    head.extend((w as u32).to_be_bytes());
    head.extend((h as u32).to_be_bytes());
    head.extend([8, 6, 0, 0, 0]);
    put(b"IHDR", &head);
    // each row tells how it differs from the one above
    let mut raw = Vec::with_capacity((w * 4 + 1) * h);
    for y in 0..h { raw.push(2); for x in 0..w { for k in 0..4 { raw.push(px[y * w + x][k].wrapping_sub(if y > 0 { px[(y - 1) * w + x][k] } else { 0 })); } } }
    put(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 9));
    put(b"IEND", &[]);
    out
}
