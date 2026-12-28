//! The sheet as SVG, in millimetres.

use crate::drawing::{Dash, Draw, Drawing, Layer, dash_scale};
use crate::trace::Trace;
use kern_math::Vec2;
use std::fmt::Write;

/// A number with four decimals at most.
pub(crate) fn short(v: f64) -> String {
    let i = (v * 1e4).round();
    if i == 0.0 || !i.is_finite() { "0".into() } else { let s = format!("{:.4}", i / 1e4); s.trim_end_matches('0').trim_end_matches('.').to_string() }
}

fn put(out: &mut String, c: char, p: Vec2) { let _ = write!(out, "{c}{} {}", short(p.x), short(p.y)); }

pub(crate) fn path(t: &Trace, out: &mut String) {
    let [a, _] = t.ends();
    let turn = |out: &mut String, rx: f64, ry: f64, lean: f64, sweep: f64| {
        // no arc says which way it goes when it is half of a turn or more, so it is cut
        let n = (sweep.abs() / 3.0).ceil().max(1.0) as usize;
        for i in 1..=n { let p = t.at(i as f64 / n as f64); let _ = write!(out, "A{} {} {} 0 {} {} {}", short(rx), short(ry), short(lean), u8::from(sweep > 0.0), short(p.x), short(p.y)); }
    };
    put(out, 'M', a);
    match t {
        Trace::Line { b, .. } => put(out, 'L', *b),
        Trace::Arc { r, sweep, .. } => turn(out, *r, *r, 0.0, *sweep),
        Trace::Ellipse { p, q, sweep, .. } => turn(out, p.norm(), q.norm(), p.y.atan2(p.x).to_degrees(), if p.cross(*q) > 0.0 { *sweep } else { -sweep }),
        Trace::Run(l) => for p in &l[1..] { put(out, 'L', *p); },
    }
}

pub(crate) fn escape(s: &str) -> String { s.chars().filter(|c| !c.is_control()).map(|c| match c { '&' => "&amp;".to_string(), '<' => "&lt;".into(), '>' => "&gt;".into(), '"' => "&quot;".into(), c => c.to_string() }).collect() }

pub(crate) fn name(l: Layer) -> &'static str {
    match l { Layer::Shade => "shade", Layer::Hatch => "hatch", Layer::Thin => "thin", Layer::Centre => "centre", Layer::Hidden => "hidden", Layer::Visible => "visible", Layer::Sizes => "sizes", Layer::Frame => "frame" }
}
pub(crate) const LAYERS: [Layer; 8] = [Layer::Shade, Layer::Hatch, Layer::Thin, Layer::Centre, Layer::Hidden, Layer::Visible, Layer::Sizes, Layer::Frame];

impl Drawing {
    /// The sheet as SVG in real size, one group for every sort of line. Letters are strokes, so that it looks the same everywhere.
    pub fn svg(&self) -> String {
        let mut out = String::with_capacity(self.items.len() * 80 + 400);
        let (w, h) = (short(self.w), short(self.h));
        let _ = write!(out, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n<title>{}</title>\n<rect width=\"{w}\" height=\"{h}\" fill=\"#fff\"/>\n", escape(&self.name));
        for layer in LAYERS {
            // lines of one pen in one path
            let (mut by, mut fills): (Vec<(f64, bool, String)>, String) = (vec![], String::new());
            for i in self.items.iter().filter(|i| i.layer == layer && i.is_finite()) {
                let mut pen = |w: f64, round: bool, d: &str| match by.iter_mut().find(|b| b.0 == w && b.1 == round) { Some(b) => b.2.push_str(d), None => by.push((w, round, d.to_string())) };
                let mut d = String::new();
                match &i.draw {
                    Draw::Line { trace, pen: w, dash } => { for p in dash.pieces(trace, dash_scale(*w, *dash)) { path(&p, &mut d); } pen(*w, *dash == Dash::None, &d); }
                    Draw::Text(t) => { for l in t.strokes() { path(&Trace::Run(l), &mut d); } pen(t.pen, true, &d); }
                    Draw::Fill { edge, color: [r, g, b] } => {
                        if edge.len() < 3 { continue; }
                        path(&Trace::Run(edge.clone()), &mut d);
                        // shaded triangles get a hair-line of their own colour, or the paper shines through between them
                        let line = if layer == Layer::Shade && edge.len() == 3 { format!(" stroke=\"#{r:02x}{g:02x}{b:02x}\" stroke-width=\".05\"") } else { String::new() };
                        let _ = writeln!(fills, "<path fill=\"#{r:02x}{g:02x}{b:02x}\"{line} d=\"{d}Z\"/>");
                    }
                }
            }
            if by.is_empty() && fills.is_empty() { continue; }
            let _ = writeln!(out, "<g id=\"{}\">", name(layer));
            out.push_str(&fills);
            for (w, round, d) in by { let _ = writeln!(out, "<path fill=\"none\" stroke=\"#000\" stroke-width=\"{}\" stroke-linecap=\"{}\" stroke-linejoin=\"round\" d=\"{d}\"/>", short(w), if round { "round" } else { "butt" }); }
            out.push_str("</g>\n");
        }
        out.push_str("</svg>\n");
        out
    }
}
