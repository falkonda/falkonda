//! The picture as points, and as a drawing that stays sharp.

use crate::{Drawing, Line, Seen};
use rayon::prelude::*;
use std::fmt::Write;

/// As an SVG file with the picture of the board inside.
pub fn svg(d: &Drawing, seen: &Seen, title: &str) -> Result<String, png::EncodingError> {
    let escape = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let ([w, h], [x, y], [bw, bh]) = (d.size, d.board, seen.size);
    let mut out = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" role=\"img\">\n{}\n", crate::MARK);
    let _ = writeln!(out, "<title>{}</title>\n<desc>{}</desc>", escape(title), escape(&d.words.join("; ")));
    let picture = ecad_paper::base64(&file(seen.rgba, seen.size)?);
    let _ = writeln!(out, "<image x=\"{x}\" y=\"{y}\" width=\"{bw}\" height=\"{bh}\" href=\"data:image/png;base64,{picture}\"/>");
    out.push_str("<g fill=\"none\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\n");
    for l in &d.lines {
        let [r, g, b] = l.color;
        let points: Vec<String> = l.points.iter().map(|p| format!("{:.1},{:.1}", p[0], p[1])).collect();
        let _ = writeln!(out, "<polyline points=\"{}\" stroke=\"#{r:02x}{g:02x}{b:02x}\" stroke-width=\"{:.1}\"/>", points.join(" "), l.width);
    }
    out.push_str("</g>\n</svg>\n");
    Ok(out)
}

/// As a PNG file. `ground` is red, green and blue behind it, or nothing for a clear one.
pub fn png(d: &Drawing, seen: &Seen, ground: Option<[f32; 3]>) -> Result<Vec<u8>, png::EncodingError> {
    let [wide, high] = d.size;
    let ground = ground.map_or([0.0; 4], |[r, g, b]| [r, g, b, 1.0]);
    let mut points = vec![ground; wide * high];
    let [left, top] = d.board.map(|v| v as usize);
    for (y, row) in seen.rgba.chunks_exact(seen.size[0] * 4).enumerate() {
        for (x, p) in row.as_chunks::<4>().0.iter().enumerate() {
            let [r, g, b, a] = p.map(|v| f32::from(v) / 255.0);
            over(&mut points[(top + y) * wide + left + x], [r, g, b], a);
        }
    }
    // Each row by itself, with the lines in their order.
    points.par_chunks_mut(wide).enumerate().for_each(|(y, row)| {
        for l in &d.lines {
            let half = l.width / 2.0;
            let middle = y as f32 + 0.5;
            let is_near = |k: usize, v: f32, more: f32| l.points.iter().any(|p| p[k] - more < v) && l.points.iter().any(|p| p[k] + more > v);
            if is_near(1, middle, half + 1.0) {
                stroke(l, half, middle, row);
            }
        }
    });
    let bytes: Vec<u8> = points.iter().flatten().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).collect();
    file(&bytes, d.size)
}

fn stroke(l: &Line, half: f32, y: f32, row: &mut [[f32; 4]]) {
    let span = l.points.iter().fold([f32::MAX, f32::MIN], |r, p| [r[0].min(p[0]), r[1].max(p[0])]);
    let from = (span[0] - half - 1.0).floor().max(0.0) as usize;
    let to = ((span[1] + half + 1.0).ceil().max(0.0) as usize).min(row.len());
    let color = l.color.map(|c| f32::from(c) / 255.0);
    for (x, point) in row.iter_mut().enumerate().take(to).skip(from) {
        let p = [x as f32 + 0.5, y];
        let far = l.points.windows(2).map(|w| distance(p, w[0], w[1])).fold(f32::MAX, f32::min);
        let covered = (half + 0.5 - far).clamp(0.0, 1.0);
        if covered > 0.0 {
            over(point, color, covered);
        }
    }
}

fn distance(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (along, to) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let long = along[0] * along[0] + along[1] * along[1];
    let t = if long > 0.0 { ((to[0] * along[0] + to[1] * along[1]) / long).clamp(0.0, 1.0) } else { 0.0 };
    (to[0] - along[0] * t).hypot(to[1] - along[1] * t)
}

/// A colour over what is there, which may be clear.
fn over(under: &mut [f32; 4], color: [f32; 3], opacity: f32) {
    let all = opacity + under[3] * (1.0 - opacity);
    if all > 0.0 {
        for (u, c) in under.iter_mut().zip(color) {
            *u = (c * opacity + *u * (all - opacity)) / all;
        }
    }
    under[3] = all;
}

fn file(rgba: &[u8], size: [usize; 2]) -> Result<Vec<u8>, png::EncodingError> {
    let mut out = Vec::new();
    let mut file = png::Encoder::new(&mut out, size[0] as u32, size[1] as u32);
    file.set_color(png::ColorType::Rgba);
    file.set_depth(png::BitDepth::Eight);
    file.add_text_chunk("Software".to_owned(), "Falkonda".to_owned())?;
    file.write_header()?.write_image_data(rgba)?;
    Ok(out)
}
