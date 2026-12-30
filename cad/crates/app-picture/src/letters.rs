//! The words of a film, laid over its pictures.
use app_doc::pic::{Ground, Pic};
use app_ui::font::{Fonts, Type};

/// What is said in one picture, and how clearly it is there, 0 to 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said { pub title: String, pub say: String, pub clear: f64, /** They still come up from below by this, 1 to 0. */ pub rise: f64, /** The part lies behind them. */ pub over: bool }

pub struct Pen { fonts: Fonts }
impl Pen {
    /// `fonts` are the files that the program brings along, `names` how they are called.
    pub fn new(fonts: &[&'static [u8]], names: &[&str]) -> Self { Self { fonts: Fonts::new(fonts, names, &[]) } }

    /// Lines that are at most `wide`, broken between words. What does not fit into two gets smaller.
    fn set(&mut self, text: &str, mut size: f32, weight: u16, wide: f32) -> (Vec<String>, f32) {
        loop {
            let t = Type::new(size).weight(weight);
            let mut l: Vec<String> = vec![];
            for w in text.split_whitespace() {
                let longer = l.last().map(|q| format!("{q} {w}"));
                match longer { Some(q) if self.fonts.line(&q, t).width <= wide => { if let Some(x) = l.last_mut() { *x = q; } } _ => l.push(w.into()) }
            }
            if l.len() <= 2 && l.iter().all(|q| self.fonts.line(q, t).width <= wide) || size < 9.0 { return (l, size); }
            size *= 0.93;
        }
    }
    fn write(&mut self, px: &mut [u8], (w, h): (usize, usize), text: &str, (size, weight): (f32, u16), at: (f32, f32), ink: [f32; 3], clear: f32) {
        let line = self.fonts.line(text, Type::new(size).weight(weight));
        for g in &line.glyphs {
            let (x, y) = (at.0 + g.x, at.1 + g.y);
            let Some((m, left, top)) = self.fonts.picture(g.font, g.id, size, weight, x.fract()) else { continue };
            // up and down it stands between two rows while it rises
            let (x0, y0, f) = (x.floor() as i64 + i64::from(left), y.floor() as i64 + i64::from(top), y.fract());
            for r in 0..=m.h {
                let py = y0 + r as i64;
                if py < 0 || py >= h as i64 { continue; }
                for c in 0..m.w {
                    let pxx = x0 + c as i64;
                    if pxx < 0 || pxx >= w as i64 { continue; }
                    let of = |r: usize| if r < m.h { f32::from(m.px[r * m.w + c]) } else { 0.0 };
                    let k = (of(r) * (1.0 - f) + if r > 0 { of(r - 1) * f } else { 0.0 }) / 255.0 * clear;
                    if k <= 0.0 { continue; }
                    let q = &mut px[(py as usize * w + pxx as usize) * 4..][..3];
                    for (q, i) in q.iter_mut().zip(ink) { *q = (f32::from(*q) * (1.0 - k) + i * k + 0.5) as u8; }
                }
            }
        }
    }
    /// Puts them at the bottom left.
    pub fn say(&mut self, px: &mut [u8], (w, h): (usize, usize), s: &Said, pic: &Pic) {
        if s.clear <= 0.0 || s.title.is_empty() && s.say.is_empty() { return; }
        let (big, small, back) = if pic.ground == Ground::Color {
            // the veil has the colour of the ground, so that one does not see it
            let c = pic.paint.map(|v| v as f32 * 255.0);
            if pic.dark() { ([248.0, 247.0, 245.0], c.map(|v| 205.0 + v * 0.15), c.map(|v| v * 0.55)) } else { ([22.0, 23.0, 26.0], c.map(|v| 40.0 + v * 0.12), c.map(|v| 255.0 - (255.0 - v) * 0.7)) }
        } else if pic.ground == Ground::Dark { ([244.0, 243.0, 240.0], [188.0, 190.0, 195.0], [6.0, 6.0, 8.0]) } else { ([22.0, 23.0, 26.0], [84.0, 87.0, 93.0], [252.0; 3]) };
        let (unit, clear) = (w.min(h) as f32, s.clear as f32);
        let (x, wide) = (w as f32 * 0.054, w as f32 * 0.892);
        let (title, ts) = self.set(&s.title, unit * 0.072, 620, wide.min(unit * 1.15));
        let (say, ss) = self.set(&s.say, unit * 0.040, 400, wide.min(unit * 1.05));
        let foot = h as f32 * if h > w { 0.90 } else { 0.925 } + s.rise as f32 * unit * 0.018;
        let tall = say.len() as f32 * ss * 1.32 + title.len() as f32 * ts * 1.1;
        // how far what lies behind them is from the ground they are made for: a shadow on white, a lit floor on dark
        let behind = { let (x0, x1, y0, y1) = (x as usize, ((x + unit * 0.7) as usize).min(w), (foot - tall).max(0.0) as usize, (foot as usize).min(h)); let l: Vec<f32> = (y0..y1).step_by(4).flat_map(|y| (x0..x1).step_by(4).map(move |x| (y * w + x) * 4)).map(|i| (f32::from(px[i]) + f32::from(px[i + 1]) + f32::from(px[i + 2])) / 3.0).collect(); l.iter().sum::<f32>() / l.len().max(1) as f32 };
        let own = pic.paint_light() as f32 * 255.0;
        let need = match pic.ground { Ground::Color if pic.dark() => (behind - own.max(40.0)) / 90.0, Ground::Color => (own.min(238.0) - behind) / 110.0, Ground::Dark => (behind - 40.0) / 90.0, _ => (238.0 - behind) / 110.0 }.clamp(0.0, 1.0);
        let veil = need.max(if s.over { 0.85 } else { 0.0 });
        if veil > 0.0 {
            // a soft veil, so that they can be read over it
            let from = (h as f32 - (h as f32 - foot) - tall * 1.9).max(0.0);
            for y in from as usize..h {
                let k = ((y as f32 - from) / (h as f32 - from) * 1.5).min(1.0);
                let k = k * k * (3.0 - 2.0 * k) * 0.62 * veil * clear;
                for q in px[y * w * 4..(y + 1) * w * 4].chunks_exact_mut(4) { for (q, i) in q.iter_mut().zip(back) { *q = (f32::from(*q) * (1.0 - k) + i * k + 0.5) as u8; } }
            }
        }
        let mut y = foot;
        for l in say.iter().rev() { self.write(px, (w, h), l, (ss, 400), (x + ts * 0.03, y), small, clear); y -= ss * 1.32; }
        if !say.is_empty() { y -= ss * 0.22; }
        for l in title.iter().rev() { self.write(px, (w, h), l, (ts, 620), (x, y), big, clear); y -= ts * 1.1; }
    }
    /// How much of the height they take from below, so that the part keeps clear of them.
    pub fn room(has_title: bool, has_say: bool, (w, h): (u32, u32)) -> f64 {
        let u = f64::from(w.min(h)) / f64::from(h);
        if !has_title && !has_say { return 0.0; }
        1.0 - if h > w { 0.90 } else { 0.925 } + u * (if has_title { 0.075 } else { 0.0 } + if has_say { 0.058 } else { 0.0 } + 0.02)
    }
}
