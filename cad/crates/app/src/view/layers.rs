//! The scale at the right edge: every layer as a bar as long as it takes, its height, and a grip that travels through them.
use ecad_say::say;
use super::V;
use crate::app::App;
use crate::kit::*;
use crate::num::{How, N};
use crate::plate::{Group, inks};
use crate::theme::*;
use app_ui::el::{Cursor, Phase, Put, Raw, col, draw, row, stack, text};
use app_ui::geom::{Pt, Rect, pt, rect};

pub const WIDE: f32 = 92.0;
/// Where the line stands, and the room above and below it.
const LINE: f32 = 40.0;
const ABOVE: f32 = 14.0;
const BELOW: f32 = 46.0;

/// The box on the stage.
fn place(room: Rect) -> Rect { let y = 110.0 + 38.0 + 8.0; rect(room.w - 12.0 - WIDE, y, WIDE, (room.h - y - 12.0).max(120.0)) }

pub fn scale(v: &V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let p = a.prints()?;
    let d = p.done.clone().filter(|d| !d.print.layers.is_empty() && p.compare.is_none() && !p.plain)?;
    let b = place(a.stage());
    let q = inks(t.dark);
    let (y0, y1) = (ABOVE, b.h - BELOW);
    let l = &d.print.layers;
    let high = d.print.height();
    let px = (y1 - y0) / high as f32;
    let y_of = move |z: f64| y1 - z as f32 * px;
    let (at, now) = (p.at.min(l.len() - 1), l[p.at.min(l.len() - 1)].z);
    let y = y_of(now);
    // ---- heights ----
    let unit = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0].into_iter().find(|u| *u as f32 * px >= 5.2).unwrap_or(100.0);
    let every = if unit as f32 * 10.0 * px > 74.0 { 5 } else { 10 };
    let mut s = stack().size(b.w, b.h);
    let marks = (high / unit + 1e-6) as usize;
    for i in (0..=marks).filter(|i| i % every == 0) {
        let (z, y2) = (i as f64 * unit, y_of(i as f64 * unit));
        if (y2 - y).abs() < 9.0 { continue; }
        s = s.kid(text(fmt(z, 1), size(12.0).even()).ink(t.ink3.fade(if z > now + 1e-6 { 0.5 } else { 1.0 })).abs(Some(LINE + 18.0), Some(y2 - 8.0), None, None));
    }
    let lit = p.lit;
    let told = say!("{} of {}, {} mm", at + 1, l.len(), fmt(now, 2));
    let bars = draw(move |b, n| {
        let (x, top) = (n.r.x + LINE, n.r.y);
        // where the layers are thinner than a line can be, one line stands for several of them
        let l = &d.print.layers;
        let gap = (y1 - y0) / l.len() as f32;
        let step = (1.5 / gap).ceil().max(1.0) as usize;
        let thick = (gap * step as f32 * 0.62).clamp(1.0, 3.0);
        for (k, some) in l.chunks(step).enumerate() {
            let i = k * step;
            let Some(j) = (i..i + some.len()).max_by(|a, b| l[*a].time.total_cmp(&l[*b].time)) else { continue };
            let y = top + y_of(some.iter().map(|l| l.z - l.h / 2.0).sum::<f64>() / some.len() as f64);
            let dim = if i > at { 0.26 } else { 1.0 };
            // the first layer goes slowly on purpose, so it can be longer than there is room
            let whole = (d.slowest as f32).max(d.shares[j].iter().sum::<f32>()).max(1e-6);
            let mut end = x - 4.0;
            for g in Group::ALL {
                let w = d.shares[j][g as usize] / whole * 31.0;
                if w <= 0.0 { continue; }
                b.fill(rect(end - w, y - thick / 2.0, w, thick), 0.0, q.of(g).fade(dim * if lit.is_some_and(|l| l != g) { 0.25 } else { 1.0 }));
                end -= w;
            }
        }
        for i in 0..=marks {
            let z = i as f64 * unit;
            let w = if i % 10 == 0 { 14.0 } else if i % 5 == 0 { 10.0 } else { 6.0 };
            b.fill(rect(x + 2.0, top + y_of(z) - 0.5, w, 1.0), 0.0, t.ink3.fade(if z > now + 1e-6 { 0.3 } else { 0.7 }));
        }
        b.fill(rect(x - 1.0, top + y0, 2.0, y1 - y0), 1.0, t.line);
        b.fill(rect(x - 1.0, top + y, 2.0, y1 - y), 1.0, t.ink2);
        b.fill(rect(n.r.x + 4.0, top + y - 0.75, n.r.w - 12.0, 1.5), 0.75, t.blue);
        let g = rect(x - 10.0, top + y - 7.0, 20.0, 14.0);
        b.shadow(g, 4.0, pt(0.0, 1.0), 4.0, t.shade[1]);
        b.panel(g, 4.0, t.field, 1.5, t.blue);
        for k in [-3.0, 0.0, 3.0] { b.fill(rect(x - 5.0, top + y + k - 0.5, 10.0, 1.0), 0.0, t.blue); }
    }).cover().id("layers").cursor(Cursor::Slide).raw(move |r, n| match r {
        Raw::Down(d) => Some(act(move |a| a.layer_pull(Phase::Start, d.at, pt(0.0, 0.0), n))),
        Raw::Drag(d) => Some(act(move |a| a.layer_pull(Phase::Move, d.at, d.by, n))),
        Raw::Up(d) => Some(act(move |a| a.layer_pull(Phase::End, d.at, pt(0.0, 0.0), n))),
        Raw::Wheel(_, by, m) => Some(act(move |a| { let s = if m.shift { 10.0 } else { 1.0 }; let at = a.prints().map_or(0.0, |p| p.at as f64); a.print_go(at - f64::from(by.signum()) * s, 1.0); })),
        _ => None,
    }).steps(|n| Some(act(move |a| { let at = a.prints().map_or(0.0, |p| p.at as f64); a.print_go(at + if n.abs() < 1.0 { n.signum() } else { n }, 1.0); }))).named(say!("Layer")).holds(told);
    let play = ib(t, if p.play.is_some() { "pause" } else { "play" }, p.play.is_some(), act(|a| a.print_play())).id("layer-play").tip(if p.play.is_some() { say!("Stop") } else { say!("Build it up") }, "Space", "").abs(Some(LINE - 16.0), None, None, Some(2.0));
    let s = s.kid(bars).kid(play).abs(Some(b.x), Some(b.y), None, None);
    let head = row().h(34.0).gap(6.0).pads(0.0, 10.0, 0.0, 10.0).round(R2).floats(t).solid().kid(text(say!("Layer"), mid()).ink(t.ink2)).kid(a.num(N::Own("print at"), "scale", How::Plain)).kid(text(say!("{} mm", fmt(now, 2)), small().even()).ink(t.ink3));
    let head = row().abs(None, Some((b.y + y - 17.0).max(8.0)), Some(12.0 + WIDE + 2.0), None).justify(Put::End).through().kid(head);
    Some(row().cover().through().kid(col().abs(Some(b.x), Some(b.y), None, None).size(b.w, b.h).round(R3).fill(t.float.fade(0.78)).ring(0.5, t.line)).kid(s).kid(head))
}

impl App {
    /// The grip of the scale is pulled. Far to the left of it every step is a tenth.
    pub fn layer_pull(&mut self, phase: Phase, at: Pt, by: Pt, r: Rect) {
        let Some(p) = &mut self.print else { return };
        let Some(d) = p.done.clone().filter(|d| !d.print.layers.is_empty()) else { return };
        let l = &d.print.layers;
        let (y0, y1) = (r.y + ABOVE, r.bottom() - BELOW);
        let each = l.len() as f64 / f64::from(y1 - y0);
        match phase {
            Phase::Start => { p.slide = None; if at.y > y1 + 10.0 { return; } }
            Phase::Move => {}
            _ => { p.slide = None; return; }
        }
        let far = at.x < r.x - 56.0;
        let to = match p.slide {
            Some(s) => s - f64::from(by.y) * each * if far { 0.1 } else { 1.0 },
            None if far => p.at as f64,
            None => { let z = f64::from((y1 - at.y) / (y1 - y0)).clamp(0.0, 1.0) * d.print.height(); l.iter().position(|l| l.z >= z - 1e-9).unwrap_or(l.len() - 1) as f64 }
        }.clamp(0.0, l.len() as f64 - 1.0);
        if far || p.slide.is_some() { p.slide = Some(to); }
        self.print_go(to, 1.0);
        self.print_code_here();
    }
}
