//! The still piture that lies on the page until somebody clicks it, drawn by the processor so that it needs no
//! graphics card.

use crate::file::{Model, Paint};
use crate::view::View;
use ecad_paper::Picture;
use ecad_space::vector::{V, add, cross, dot, mul, normal, sub};
use rayon::prelude::*;

/// So many rows are drawn at once by one thread.
const BAND: usize = 64;
/// Points in each direction that become one.
const FINE: usize = 3;
/// From where the light comes, seen from the camera: from the left above behind it.
const LIGHT: V = [0.35, 0.6, -0.75];

struct Triangle {
    /// Across, down, and one over how far away.
    at: [V; 3],
    /// How bright each corner is, and how much it mirrors the light.
    light: [[f32; 2]; 3],
    paint: Paint,
}

/// The picture of a model, on this ground.
pub fn draw(model: &Model, view: &View, width: usize, height: usize, ground: [f32; 3]) -> Picture {
    let light = bright(model, view, width, height, ground);
    Picture { width, height, rgb: light.iter().flatten().map(|v| shown(*v)).collect() }
}

/// The same with nothing behind it: red, green, blue and opacity of each point.
pub fn draw_clear(model: &Model, view: &View, width: usize, height: usize) -> Vec<u8> {
    // What is seen through shows how it changes from one ground to the other.
    let [black, white] = [0.0, 1.0].map(|g| bright(model, view, width, height, [g; 3]));
    let point = |(b, w): (&[f32; 3], &[f32; 3])| {
        let opacity = (0..3).map(|i| 1.0 - (w[i] - b[i])).fold(0.0, f32::max).clamp(0.0, 1.0);
        let [red, green, blue] = b.map(|c| if opacity > 0.0 { shown(c / opacity) } else { 0 });
        [red, green, blue, (opacity * 255.0).round() as u8]
    };
    black.iter().zip(&white).flat_map(point).collect()
}

/// Where a point lies in a picture of this size.
pub fn on_picture(view: &View, [width, height]: [usize; 2], p: V) -> [f32; 2] {
    let [left, up, ahead] = view.axes();
    let far = height.min(width) as f32 / 2.0 / (view.angle.to_radians() / 2.0).tan();
    let d = sub(p, view.eye());
    let z = dot(d, ahead).max(1e-3);
    [width as f32 / 2.0 - dot(d, left) / z * far, height as f32 / 2.0 - dot(d, up) / z * far]
}

fn shown(light: f32) -> u8 {
    (light.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8
}

/// How much light comes from each point.
fn bright(model: &Model, view: &View, width: usize, height: usize, ground: [f32; 3]) -> Vec<[f32; 3]> {
    let (wide, high) = (width * FINE, height * FINE);
    let [left, up, ahead] = view.axes();
    let from = view.eye();
    let far = high.min(wide) as f32 / 2.0 / (view.angle.to_radians() / 2.0).tan();
    let light = normal(add(add(mul(left, LIGHT[0]), mul(up, LIGHT[1])), mul(ahead, LIGHT[2])));

    let shown: Vec<_> = model.shown().collect();
    let mut all: Vec<Triangle> = shown
        .par_iter()
        .flat_map_iter(|(node, place, skins)| {
            let both = node.both_sides;
            skins.iter().flat_map(move |s| {
                let project = move |p: V| {
                    let d = sub(place.point(p), from);
                    let z = dot(d, ahead).max(1e-3);
                    [wide as f32 / 2.0 - dot(d, left) / z * far, high as f32 / 2.0 - dot(d, up) / z * far, 1.0 / z]
                };
                s.triangles.iter().filter_map(move |t| {
                    let points = t.map(|i| place.point(s.points[i as usize]));
                    let own = cross(sub(points[1], points[0]), sub(points[2], points[0]));
                    let is_back = dot(own, sub(points[0], from)) > 0.0;
                    if is_back && !both {
                        return None;
                    }
                    let shade = |i: u32| {
                        let mut n = normal(place.direction(s.normals[i as usize]));
                        if dot(n, sub(place.point(s.points[i as usize]), from)) > 0.0 {
                            n = mul(n, -1.0);
                        }
                        let half = normal(sub(light, ahead));
                        [0.42 + 0.62 * dot(n, light).max(0.0), dot(n, half).max(0.0).powi(24) * 0.35 * s.paint.shine]
                    };
                    let at = t.map(|i| project(s.points[i as usize]));
                    let is_seen = |k: usize, most: f32| at.iter().any(|p| p[k] >= 0.0) && at.iter().any(|p| p[k] <= most);
                    (is_seen(0, wide as f32) && is_seen(1, high as f32)).then(|| Triangle { at, light: t.map(shade), paint: s.paint })
                })
            })
        })
        .collect();
    // What one sees through comes last.
    all.sort_by_key(|t| t.paint.opacity < 1.0);

    let ground = ground.map(|c| c.powf(2.2));
    let mut fine = vec![ground; wide * high];
    fine.par_chunks_mut(wide * BAND).enumerate().for_each(|(band, pixels)| {
        let top = band * BAND;
        let rows = pixels.len() / wide;
        let mut near = vec![0f32; pixels.len()];
        for t in &all {
            fill(t, wide, top, rows, pixels, &mut near);
        }
    });

    let point = |i: usize| {
        let (x, y) = (i % width, i / width);
        let mean = |c: usize| (0..FINE * FINE).map(|i| fine[(y * FINE + i / FINE) * wide + x * FINE + i % FINE][c]).sum::<f32>() / (FINE * FINE) as f32;
        [mean(0), mean(1), mean(2)]
    };
    (0..width * height).into_par_iter().map(point).collect()
}

fn fill(t: &Triangle, wide: usize, top: usize, rows: usize, pixels: &mut [[f32; 3]], near: &mut [f32]) {
    let [a, b, c] = t.at;
    let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if area.abs() < 1e-6 {
        return;
    }
    let least = |k: usize| a[k].min(b[k]).min(c[k]);
    let most = |k: usize| a[k].max(b[k]).max(c[k]);
    let first = (least(1) - 0.5).ceil().max(top as f32) as usize;
    let end = (most(1) + 0.5).ceil().clamp(0.0, (top + rows) as f32) as usize;
    let (from, to) = ((least(0) - 0.5).ceil().max(0.0) as usize, (most(0) + 0.5).ceil().clamp(0.0, wide as f32) as usize);
    let color = t.paint.color.map(|c| c.powf(2.2));
    for y in first..end {
        for x in from..to {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let v = ((px - a[0]) * (c[1] - a[1]) - (py - a[1]) * (c[0] - a[0])) / area;
            let w = ((b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])) / area;
            let u = 1.0 - v - w;
            if u < 0.0 || v < 0.0 || w < 0.0 {
                continue;
            }
            let i = (y - top) * wide + x;
            let depth = u * a[2] + v * b[2] + w * c[2];
            if depth <= near[i] {
                continue;
            }
            let mix = |k: usize| u * t.light[0][k] + v * t.light[1][k] + w * t.light[2][k];
            let (bright, mirror) = (mix(0), mix(1));
            let opacity = t.paint.opacity;
            for (k, own) in pixels[i].iter_mut().enumerate() {
                *own = *own * (1.0 - opacity) + (color[k] * bright + mirror) * opacity;
            }
            if opacity >= 1.0 {
                near[i] = depth;
            }
        }
    }
}
