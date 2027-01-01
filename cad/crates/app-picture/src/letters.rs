//! The words of a film, laid over its pictures.
use app_doc::pic::{Ground, Pic};
use app_doc::reel::{Come, Place, Scene};
use app_ui::font::{Fonts, Type};

/// What is said in one picture, and how clearly it is there, 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Said { pub title: String, pub say: String, pub clear: f64, /** They still come up from below by this, 1 to 0. */ pub rise: f64, /** Something lies behind them. */ pub over: bool, /** A clip, which has any colours. */ pub clip: bool,
    pub come: Come, pub place: Place, /** They began to come so many seconds ago, */ pub since: f64, /** and have so many until they go. */ pub long: f64 }
impl Default for Said { fn default() -> Self { Self { title: String::new(), say: String::new(), clear: 0.0, rise: 0.0, over: false, clip: false, come: Come::Rise, place: Place::Low, since: 0.0, long: 3.0 } } }
/// How a letter stands in one picture: how clearly, and how far from its place.
type Stands<'a> = &'a dyn Fn(usize) -> (f32, f32);
const TITLE: u16 = 620;
const SAY: u16 = 400;
fn soft(x: f64) -> f64 { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) }
/// Quick at first, and then it settles.
fn settles(x: f64) -> f64 { 1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3) }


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
    fn write(&mut self, px: &mut [u8], (w, h): (usize, usize), text: &str, (size, weight): (f32, u16), at: (f32, f32), ink: [f32; 3], stands: Stands<'_>) {
        let line = self.fonts.line(text, Type::new(size).weight(weight));
        for g in &line.glyphs {
            let (clear, down) = stands(g.at as usize);
            if clear <= 0.0 { continue; }
            let (x, y) = (at.0 + g.x, at.1 + g.y + down);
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
    /// Puts them where they belong, as far as they have come.
    pub fn say(&mut self, px: &mut [u8], (w, h): (usize, usize), s: &Said, pic: &Pic) {
        if s.clear <= 0.0 || s.title.is_empty() && s.say.is_empty() { return; }
        let (big, small, back) = if pic.ground == Ground::Color {
            // the veil has the colour of the ground, so that one does not see it
            let c = pic.paint.map(|v| v as f32 * 255.0);
            if pic.dark() { ([248.0, 247.0, 245.0], c.map(|v| 205.0 + v * 0.15), c.map(|v| v * 0.55)) } else { ([22.0, 23.0, 26.0], c.map(|v| 40.0 + v * 0.12), c.map(|v| 255.0 - (255.0 - v) * 0.7)) }
        } else if pic.ground == Ground::Dark { ([244.0, 243.0, 240.0], [188.0, 190.0, 195.0], [6.0, 6.0, 8.0]) } else { ([22.0, 23.0, 26.0], [84.0, 87.0, 93.0], [252.0; 3]) };
        // a clip has any colours, and light words on something dark are read best on all of them
        let (big, small, back) = if s.clip { ([250.0, 250.0, 248.0], [226.0, 227.0, 230.0], [8.0, 8.0, 10.0]) } else { (big, small, back) };
        let (unit, clear) = (w.min(h) as f32, s.clear as f32);
        let mid = matches!(s.place, Place::Middle | Place::Under);
        let large = if s.place == Place::Middle { 1.45 } else { 1.0 };
        let (x, wide) = (w as f32 * 0.054, w as f32 * 0.892);
        let (title, ts) = self.set(&s.title, unit * 0.072 * large, TITLE, wide.min(unit * 1.15 * large));
        let (say, ss) = self.set(&s.say, unit * 0.040 * large, SAY, wide.min(unit * 1.05 * large));
        let grown = if s.come == Come::Grow { 1.0 + 0.16 * (1.0 - settles(s.since / 0.9)) as f32 } else { 1.0 };
        let (ts, ss) = (ts * grown, ss * grown);
        let tall = say.len() as f32 * ss * 1.32 + title.len() as f32 * ts * 1.1 + if say.is_empty() { 0.0 } else { ss * 0.22 };
        let low = h as f32 * if h > w { 0.90 } else { 0.925 };
        let foot = match s.place { Place::Low | Place::Under => low, Place::High => h as f32 - low + tall - ts.max(ss) * 0.22, Place::Middle => (h as f32 + tall) / 2.0 - ts.max(ss) * 0.22 } + if s.come == Come::Rise { s.rise as f32 * unit * 0.018 } else { 0.0 };
        // how far what lies behind them is from the ground they are made for: a shadow on white, a lit floor on dark
        let behind = { let x = if mid { ((w as f32 - unit * 0.7) / 2.0).max(0.0) } else { x }; let (x0, x1, y0, y1) = (x as usize, ((x + unit * 0.7) as usize).min(w), (foot - tall).max(0.0) as usize, (foot as usize).min(h)); let l: Vec<f32> = (y0..y1).step_by(4).flat_map(|y| (x0..x1).step_by(4).map(move |x| (y * w + x) * 4)).map(|i| (f32::from(px[i]) + f32::from(px[i + 1]) + f32::from(px[i + 2])) / 3.0).collect(); l.iter().sum::<f32>() / l.len().max(1) as f32 };
        let own = pic.paint_light() as f32 * 255.0;
        let need = if s.clip { (behind - 25.0) / 90.0 } else { match pic.ground { Ground::Color if pic.dark() => (behind - own.max(40.0)) / 90.0, Ground::Color => (own.min(238.0) - behind) / 110.0, Ground::Dark => (behind - 40.0) / 90.0, _ => (238.0 - behind) / 110.0 } }.clamp(0.0, 1.0);
        let veil = need.max(if s.over { 0.85 } else { 0.0 });
        if veil > 0.0 {
            // a soft veil, so that they can be read over it
            for y in 0..h {
                let at = y as f32;
                let k = match s.place {
                    Place::Low | Place::Under => { let from = (foot - tall * 1.9).max(0.0); (at - from) / (h as f32 - from) * 1.5 }
                    Place::High => { let to = (foot + tall * 0.9).min(h as f32); (to - at) / to * 1.5 }
                    Place::Middle => 1.0 - ((at - (foot - tall / 2.0)).abs() - tall * 0.55).max(0.0) / (tall * 0.9 + unit * 0.05),
                }.clamp(0.0, 1.0);
                if k <= 0.0 { continue; }
                let k = k * k * (3.0 - 2.0 * k) * 0.62 * veil * clear;
                for q in px[y * w * 4..(y + 1) * w * 4].chunks_exact_mut(4) { for (q, i) in q.iter_mut().zip(back) { *q = (f32::from(*q) * (1.0 - k) + i * k + 0.5) as u8; } }
            }
        }
        // what comes piece by piece is there after a bit more than half of the scene, however much it is
        let all = |f: fn(&str) -> usize| title.iter().chain(&say).map(|l| f(l)).sum::<usize>().max(1) as f64;
        let step = match s.come { Come::Each => (s.long * 0.6 / all(|l| l.split(' ').count())).min(0.3), Come::Type => (s.long * 0.6 / all(|l| l.chars().count())).min(0.05), _ => 0.0 };
        let mut so_far = 0;
        let mut stands: Vec<Vec<(f32, f32)>> = vec![];
        for l in title.iter().chain(&say) {
            stands.push((0..l.len() + 1).map(|at| {
                let before = || l.get(..at).unwrap_or_default();
                let of = |i: usize| (so_far + i) as f64 * step;
                match s.come {
                    Come::Each => { let k = soft((s.since - of(before().matches(' ').count())) / 0.32) as f32; (k, (1.0 - k) * unit * 0.014) }
                    Come::Type => (if s.since >= of(before().chars().count()) { 1.0 } else { 0.0 }, 0.0),
                    _ => (1.0, 0.0),
                }
            }).collect());
            so_far += if s.come == Come::Each { l.split(' ').count() } else { l.chars().count() };
        }
        let aside = if s.come == Come::Slide { (1.0 - settles(s.since / 0.8)) as f32 * -unit * 0.16 } else { 0.0 };
        let mut y = foot;
        for (i, l) in title.iter().chain(&say).enumerate().collect::<Vec<_>>().into_iter().rev() {
            let first = i < title.len();
            let (size, weight, ink) = if first { (ts, TITLE, big) } else { (ss, SAY, small) };
            if first && i + 1 == title.len() && !say.is_empty() { y -= ss * 0.22; }
            let x = if mid { (w as f32 - self.fonts.line(l, Type::new(size).weight(weight)).width) / 2.0 } else if first { x } else { x + ts * 0.03 };
            let k = &stands[i];
            self.write(px, (w, h), l, (size, weight), (x + aside, y), ink, &|at| { let (c, down) = k[at.min(l.len())]; (c * clear, down) });
            y -= size * if first { 1.1 } else { 1.32 };
        }
    }
    /// How much of the height they take from below and from above, so that the part keeps clear of them. In the middle they lie over it.
    pub fn room(s: &Scene, (w, h): (u32, u32)) -> (f64, f64) {
        let u = f64::from(w.min(h)) / f64::from(h);
        let (title, say) = (!s.title.is_empty(), !s.say.is_empty());
        if !title && !say { return (0.0, 0.0); }
        let much = 1.0 - if h > w { 0.90 } else { 0.925 } + u * (if title { 0.075 } else { 0.0 } + if say { 0.058 } else { 0.0 } + 0.02);
        match s.place { Place::Low | Place::Under => (much, 0.0), Place::High => (0.0, much), Place::Middle => (0.0, 0.0) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LETTERS: &[&[u8]] = &[include_bytes!("../../app/assets/fonts/UbuntuSans.ttf")];
    /// Where the ink is, as a part of the picture: from the left, from above, to the right, to below. And how much of it.
    fn ink(s: &Said, (w, h): (usize, usize)) -> ([f64; 4], f64) {
        let mut pen = Pen::new(LETTERS, &[]);
        let mut px = vec![0u8; w * h * 4];
        pen.say(&mut px, (w, h), s, &Pic { ground: Ground::Dark, ..Pic::default() });
        let (mut r, mut sum) = ([1.0f64, 1.0, 0.0, 0.0], 0.0);
        for (i, p) in px.chunks_exact(4).enumerate() { let v = f64::from(p[1]); sum += v / 255.0; if v > 60.0 { let (x, y) = ((i % w) as f64 / w as f64, (i / w) as f64 / h as f64); r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)]; } }
        (r, sum)
    }
    #[test]
    fn words_stand_where_they_should() {
        let s = |place| Said { title: "Gearbox".into(), say: "made of steel".into(), clear: 1.0, since: 99.0, long: 3.0, place, ..Said::default() };
        for size in [(640, 360), (360, 640)] {
            let ([x0, _, _, y1], _) = ink(&s(Place::Low), size);
            assert!((0.04..0.07).contains(&x0) && (0.88..0.95).contains(&y1), "{x0} {y1}");
            let ([x0, y0, ..], _) = ink(&s(Place::High), size);
            assert!((0.04..0.07).contains(&x0) && (0.05..0.13).contains(&y0), "{x0} {y0}");
            for p in [Place::Middle, Place::Under] {
                let ([x0, y0, x1, y1], _) = ink(&s(p), size);
                assert!((x0 + x1 - 1.0).abs() < 0.02, "{x0} {x1}");
                if p == Place::Middle { assert!((y0 + y1 - 1.0).abs() < 0.05, "{y0} {y1}"); } else { assert!((0.88..0.95).contains(&y1)); }
            }
        }
    }
    /// Whichever way they come: from nothing to everything, in time, and then all look the same.
    #[test]
    fn words_come_in_five_ways() {
        let s = |come, since: f64, clear| Said { title: "One two three".into(), say: "four five six".into(), clear, since, long: 3.0, come, ..Said::default() };
        let size = (640, 360);
        let done = ink(&s(Come::Rise, 9.0, 1.0), size);
        for c in [Come::Each, Come::Type, Come::Slide, Come::Grow] {
            let (at, sum) = ink(&s(c, 2.4, 1.0), size);
            assert!(at == done.0 && (sum - done.1).abs() < done.1 * 1e-3, "{c:?}: {sum} of {}", done.1);
        }
        for c in [Come::Each, Come::Type] {
            let l: Vec<f64> = (0..12).map(|i| ink(&s(c, f64::from(i) * 0.15, 1.0), size).1).collect();
            assert!(l[0] < done.1 * 0.15 && l.windows(2).all(|w| w[1] >= w[0] - 1e-6) && l[4] > l[1] && l[4] < done.1 * 0.9, "{c:?}: {l:?}");
        }
        assert!(ink(&s(Come::Slide, 0.2, 1.0), size).0[0] < done.0[0] - 0.01 && ink(&s(Come::Grow, 0.1, 1.0), size).0[2] > done.0[2] + 0.02);
    }
    #[test]
    fn long_words_fit_into_a_short_scene() {
        let many = "this is said by somebody who has very much to tell about it and does not stop so soon";
        let s = |since| Said { say: many.into(), clear: 1.0, since, long: 2.0, come: Come::Each, ..Said::default() };
        assert_eq!(ink(&s(1.6), (640, 360)), ink(&s(9.0), (640, 360)));
    }
}
