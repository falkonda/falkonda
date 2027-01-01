//! Reads what is printed beside parts.
//!
//! Print on boards is drawn with a pen or set in a plain face, and what matters are short names such as R12. So each
//! spot of print is laid over the strokes of the program's own letters, and the way names are built settles what the
//! form alone can not, such as O and 0.

use crate::pic::{Gray, Mask, Pic};
use rayon::prelude::*;
use std::sync::OnceLock;

/// A name that was read.
#[derive(Clone, Debug)]
pub struct Word {
    pub text: String,
    /// What stands there if it is not the name of a part.
    pub plain: String,
    pub back: bool,
    /// Its middle, seen from the front, in millimetres.
    pub at: (f64, f64),
    /// Along the line and across, in millimetres, before it is turned.
    pub size: (f64, f64),
    /// Counter-clockwise, as it is read from its own side.
    pub turn: f64,
    /// How far the letters are from what they should look like: 0 is the same, 0.05 is doubtful.
    pub off: f64,
    /// How much worse the next name would be.
    pub ahead: f64,
    /// Nothing else stands close to it that could be one more letter.
    pub is_whole: bool,
}

impl Word {
    /// Good enough to take without asking.
    pub fn is_sure(&self) -> bool {
        self.is_whole && self.off < 0.03 && self.ahead > 0.0015
    }
}

/// A letter as strokes in a box of height 1, each as points close together.
struct Form {
    c: char,
    wide: f64,
    points: Vec<(f64, f64)>,
}

const CAPITALS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";

/// How boards name parts, the usual ones first.
const USUAL: [&str; 52] = [
    "R", "C", "L", "D", "U", "Q", "J", "P", "Y", "X", "F", "K", "SW", "IC", "TP", "FB", "BT", "JP", "CN", "RN", "RV", "VR", "LED", "CON", "T", "S", "H", "M", "Z", "B", "E", "V", "W", "G", "XTAL", "MH", "FD", "FID", "LS",
    "MK", "BZ", "TR", "ZD", "CP", "RL", "PS", "BAT", "SP", "RP", "TH", "NT", "AE",
];

fn forms() -> &'static [Form] {
    static ALL: OnceLock<Vec<Form>> = OnceLock::new();
    ALL.get_or_init(|| {
        // Points along strokes, moved into their box.
        let form = |c: char, strokes: Vec<Vec<(f64, f64)>>| {
            let all = strokes.iter().flatten();
            let b = all.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
            let high = (b[3] - b[1]).max(1e-6);
            let mut points = Vec::new();
            for s in &strokes {
                for leg in s.windows(2) {
                    let (dx, dy) = (leg[1].0 - leg[0].0, leg[1].1 - leg[0].1);
                    let n = (dx.hypot(dy) / high * 28.0).ceil().max(1.0) as usize;
                    points.extend((0..=n).map(|k| {
                        let t = k as f64 / n as f64;
                        ((leg[0].0 + dx * t - b[0]) / high, (leg[0].1 + dy * t - b[1]) / high)
                    }));
                }
            }
            Form { c, wide: (b[2] - b[0]) / high, points }
        };
        let mut out: Vec<Form> = CAPITALS
            .chars()
            .chain(DIGITS.chars())
            .chain("kmnpuµVv+-./".chars().filter(|c| !CAPITALS.contains(*c)))
            .map(|c| form(c, ecad_text::font::get().glyph(c).strokes().map(|s| s.map(|p| (p.x, p.y)).collect()).collect()))
            .collect();
        // Other faces draw these in another way.
        out.push(form('1', vec![vec![(0.0, 0.22), (0.3, 0.0), (0.3, 1.0)]]));
        out.push(form('1', vec![vec![(0.0, 0.0), (0.0, 1.0)]]));
        out.push(form('I', vec![vec![(0.0, 0.0), (0.0, 1.0)]]));
        out.push(form('I', vec![vec![(0.0, 0.0), (0.4, 0.0)], vec![(0.2, 0.0), (0.2, 1.0)], vec![(0.0, 1.0), (0.4, 1.0)]]));
        out.push(form('4', vec![vec![(0.48, 1.0), (0.48, 0.0), (0.0, 0.7), (0.66, 0.7)]]));
        out.push(form('7', vec![vec![(0.0, 0.0), (0.62, 0.0), (0.22, 1.0)]]));
        out.push(form('J', vec![vec![(0.45, 0.0), (0.45, 0.75), (0.38, 0.93), (0.22, 1.0), (0.07, 0.93), (0.0, 0.75)]]));
        let round = |wide: f64| (0..=24).map(|k| (f64::from(k) * std::f64::consts::TAU / 24.0).sin_cos()).map(|(s, c)| (wide / 2.0 * (1.0 + s), 0.5 - 0.5 * c)).collect::<Vec<_>>();
        out.push(form('0', vec![round(0.62)]));
        out.push(form('0', vec![round(0.62), vec![(0.12, 0.8), (0.5, 0.2)]]));
        out.push(form('O', vec![round(0.85)]));
        out
    })
}

/// A spot of print as it stands in its line: `high` points high, its ink as places.
struct Sign {
    wide: f64,
    high: f64,
    pen: f64,
    ink: Vec<(f64, f64)>,
    /// From each point the way to the next ink, in a grid one wider on each side.
    far: Vec<f32>,
    grid: (usize, usize),
}

/// All signs are looked at in this height.
const HIGH: f64 = 26.0;
const RIM: usize = 3;

impl Sign {
    /// From places in points, with the line running to the right.
    fn of(places: &[(f64, f64)]) -> Sign {
        let b = places.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
        let high = b[3] - b[1] + 1.0;
        let k = HIGH / high;
        let (w, h) = (((b[2] - b[0] + 1.0) * k).round().max(1.0) as usize, HIGH as usize);
        // Of a large letter only some points are needed, a small one has gaps when it is made larger.
        let size = (w, h);
        let mut is = vec![false; w * h];
        let r = (k / 2.0).max(0.5);
        for p in places {
            let (x, y) = ((p.0 - b[0] + 0.5) * k, (p.1 - b[1] + 0.5) * k);
            for yy in (y - r).max(0.0) as usize..=((y + r - 1e-6) as usize).min(h - 1) {
                for xx in (x - r).max(0.0) as usize..=((x + r - 1e-6) as usize).min(w - 1) {
                    is[yy * w + xx] = true;
                }
            }
        }
        let ink: Vec<(f64, f64)> = (0..w * h).filter(|i| is[*i]).map(|i| ((i % w) as f64 + 0.5, (i / w) as f64 + 0.5)).collect();
        // A pen of width p that goes n far has n * p ink and a rim of 2 n.
        let on = |x: isize, y: isize| x >= 0 && y >= 0 && x < w as isize && y < h as isize && is[y as usize * w + x as usize];
        let rim = ink.iter().map(|p| [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().filter(|d| !on(p.0 as isize + d.0, p.1 as isize + d.1)).count()).sum::<usize>() as f64 * 0.85;
        let pen = (2.0 * ink.len() as f64 / rim.max(1.0)).clamp(1.0, HIGH / 3.0);
        let grid = (size.0 + 2 * RIM, size.1 + 2 * RIM);
        let edge: Vec<(f64, f64)> = ink.iter().copied().filter(|p| [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| !on(p.0 as isize + d.0, p.1 as isize + d.1))).collect();
        let far = (0..grid.0 * grid.1)
            .map(|i| {
                let (x, y) = ((i % grid.0) as isize - RIM as isize, (i / grid.0) as isize - RIM as isize);
                if on(x, y) { 0.0 } else { edge.iter().map(|p| (p.0 - x as f64 - 0.5).powi(2) + (p.1 - y as f64 - 0.5).powi(2)).fold(f64::MAX, f64::min).sqrt() as f32 }
            })
            .collect();
        Sign { wide: w as f64, high, pen, ink, far, grid }
    }

    /// How far it is from a letter, as a share of the height, when both are equally wide, and how wide both are.
    fn off(&self, form: &Form) -> Close {
        let half = self.pen / 2.0;
        let (w, h) = ((self.wide - self.pen).max(0.0), HIGH - self.pen);
        let natural = form.wide * h;
        let close = |off: f64| Close { c: form.c, off, wide: w / HIGH, usual: natural / HIGH };
        if w / HIGH > natural / HIGH * 1.3 + 0.1 || w / HIGH < natural / HIGH * 0.55 - 0.1 {
            return close(1.0);
        }
        let sx = if form.wide > 0.02 { w / form.wide } else { h };
        let points: Vec<(f64, f64)> = form.points.iter().map(|p| (half + p.0 * sx, half + p.1 * h)).collect();
        let empty = points.iter().map(|p| {
            let (x, y) = ((p.0 + RIM as f64).clamp(0.0, self.grid.0 as f64 - 1.0) as usize, (p.1 + RIM as f64).clamp(0.0, self.grid.1 as f64 - 1.0) as usize);
            f64::from(self.far[y * self.grid.0 + x]).min(6.0)
        }).sum::<f64>() / points.len() as f64;
        let more = self.ink.iter().map(|q| {
            let d = points.iter().map(|p| (p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).fold(f64::MAX, f64::min).sqrt();
            (d - half - 0.5).clamp(0.0, 6.0)
        }).sum::<f64>() / self.ink.len() as f64;
        close((empty + more) / HIGH)
    }

    fn all(&self) -> Vec<Close> {
        forms().iter().map(|f| self.off(f)).collect()
    }
}

/// A sign against a letter.
#[derive(Clone, Copy, Debug)]
struct Close {
    c: char,
    off: f64,
    wide: f64,
    usual: f64,
}

/// How wide letters are against the program's own.
const WIDTHS: [f64; 6] = [1.0, 0.9, 0.8, 0.7, 0.6, 1.15];

impl Close {
    /// Letters of one line are all equally wide or narrow.
    fn at(&self, width: f64) -> f64 {
        self.off + ((self.wide - self.usual * width).abs() - 0.03).max(0.0) * 0.25
    }
}

/// The signs of a line against all letters, at the width of letters that fits best.
fn even(signs: &[Vec<Close>]) -> Vec<Vec<(char, f64)>> {
    let at = |f: f64| signs.iter().map(|s| s.iter().map(|c| c.at(f)).fold(1.0, f64::min)).sum::<f64>() / signs.len().max(1) as f64 + (f - 1.0).abs() * 0.01;
    let f = WIDTHS.into_iter().min_by(|a, b| at(*a).total_cmp(&at(*b))).unwrap_or(1.0);
    signs.iter().map(|s| s.iter().map(|c| (c.c, c.at(f))).collect()).collect()
}

/// The best names for signs in a row, each with how far it is off: names of parts, and anything else.
fn names(signs: &[Vec<(char, f64)>]) -> (Option<(String, f64, f64)>, (String, f64)) {
    let n = signs.len();
    let best = |s: &[(char, f64)], of: &str| s.iter().filter(|c| of.contains(c.0)).min_by(|a, b| a.1.total_cmp(&b.1)).copied().unwrap_or(('?', 1.0));
    let of = |s: &[(char, f64)], c: char| s.iter().filter(|x| x.0 == c).map(|x| x.1).fold(1.0, f64::min);
    let mut all: Vec<(String, f64)> = Vec::new();
    for k in 1..=n.saturating_sub(1).min(4) {
        if n - k > 4 {
            continue;
        }
        let digits: Vec<(char, f64)> = signs[k..].iter().map(|s| best(s, DIGITS)).collect();
        // No part has the number 0 or one that begins with it, as long as there is more.
        if digits.len() > 1 && digits[0].0 == '0' {
            continue;
        }
        let tail: f64 = digits.iter().map(|d| d.1).sum();
        let number: String = digits.iter().map(|d| d.0).collect();
        for (rank, p) in USUAL.iter().enumerate().filter(|(_, p)| p.len() == k) {
            let head: f64 = p.chars().zip(signs).map(|(c, s)| of(s, c)).sum();
            all.push((format!("{p}{number}"), (head + tail) / n as f64 + 0.002 * p.len() as f64 + if rank < 24 { 0.0 } else { 0.006 }));
        }
        // Each digit the other way, to know how sure it is.
        for (i, s) in signs[k..].iter().enumerate() {
            let mut other = s.clone();
            other.retain(|c| DIGITS.contains(c.0) && c.0 != digits[i].0);
            other.sort_by(|a, b| a.1.total_cmp(&b.1));
            if let Some(o) = other.first() {
                let head = signs[..k].iter().map(|s| best(s, CAPITALS).1).sum::<f64>();
                let mut name: Vec<char> = signs[..k].iter().map(|s| best(s, CAPITALS).0).chain(digits.iter().map(|d| d.0)).collect();
                name[k + i] = o.0;
                all.push((name.into_iter().collect(), (head + tail - digits[i].1 + o.1) / n as f64 + 0.01));
            }
        }
    }
    all.sort_by(|a, b| a.1.total_cmp(&b.1));
    let first = all.first().cloned().map(|(t, off)| {
        let next = all.iter().find(|a| a.0 != t).map_or(1.0, |a| a.1);
        (t, off, next - off)
    });
    let plain: Vec<(char, f64)> = signs.iter().map(|s| s.iter().min_by(|a, b| a.1.total_cmp(&b.1)).copied().unwrap_or(('?', 1.0))).collect();
    (first, (plain.iter().map(|c| c.0).collect(), plain.iter().map(|c| c.1).sum::<f64>() / n.max(1) as f64))
}

/// Print as thin as it is drawn: what is as bright as its middle by more than half. In a picture that is not quite sharp
/// letters otherwise run into each other.
pub fn sharp(pic: &Pic, print: &Mask, lacquer: &Mask, per_mm: f64) -> Mask {
    let mean = |m: &Mask| {
        let (s, n) = pic.px.iter().zip(&m.v).filter(|p| *p.1).fold(([0.0f64; 3], 0.0), |(s, n), (p, _)| ([0, 1, 2].map(|k| s[k] + f64::from(p[k])), n + 1.0));
        s.map(|v| v / f64::max(n, 1.0))
    };
    let (white, ground) = (mean(print), mean(lacquer));
    let way = [0, 1, 2].map(|k| white[k] - ground[k]);
    let long = way.iter().map(|v| v * v).sum::<f64>().max(1e-9);
    let t = pic.channel(|p| ((0..3).map(|k| f64::from(p[k]) * way[k]).sum::<f64>() / long) as f32);
    // Light differs from place to place.
    let far = (per_mm * 0.6).max(4.0);
    let (low, _) = t.blurred_where(&lacquer.gray(), far);
    let on = Gray { w: t.w, h: t.h, v: t.v.iter().zip(&print.v).map(|(v, p)| if *p { *v } else { -9.0 }).collect() };
    let high = on.most((per_mm * 0.12).round().max(2.0) as usize);
    let (high, _) = high.blurred_where(&print.gray(), per_mm * 0.15);
    Mask { w: t.w, h: t.h, v: (0..t.v.len()).map(|i| print.v[i] && t.v[i] > low.v[i] + (high.v[i] - low.v[i]) * 0.58).collect() }
}

/// Names can stand so close that they look like one. Where each begins and ends.
fn several(signs: &[Vec<(char, f64)>]) -> Vec<std::ops::Range<usize>> {
    let n = signs.len();
    let one = names(signs).0.map_or(1.0, |o| o.1);
    if n < 4 || n > 16 || one < 0.02 {
        return vec![0..n];
    }
    let mut best = vec![(0.0, 0); n + 1];
    for j in 1..=n {
        best[j] = (j.saturating_sub(7)..j)
            .map(|i| (best[i].0 + 0.03 + names(&signs[i..j]).0.map_or(0.12, |o| o.1) * (j - i) as f64, i))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or((f64::MAX, 0));
    }
    if best[n].0 > one * n as f64 {
        return vec![0..n];
    }
    let (mut out, mut j) = (Vec::new(), n);
    while j > 0 {
        out.push(best[j].1..j);
        j = best[j].1;
    }
    out
}

/// Reads the print of one side. `print` is seen from the front, also that of the back. `metal` hides print.
pub fn read(print: &Mask, metal: &Mask, back: bool, per_mm: f64) -> Vec<Word> {
    let (w, h) = (print.w, print.h);
    let spots = print.spots(true);
    // As it is seen from its own side.
    let mut places: Vec<Vec<(f64, f64)>> = vec![Vec::new(); spots.all.len()];
    let fits = |n: usize| {
        let s = &spots.all[n];
        let (a, b) = (s.wide() as f64 / per_mm, s.high() as f64 / per_mm);
        a.max(b) > 0.45 && a.min(b) < 3.5 && a.max(b) < 9.0 && s.size > 8
    };
    for i in 0..w * h {
        if let Some(n) = (spots.of[i] as usize).checked_sub(1)
            && fits(n)
        {
            let x = (i % w) as f64;
            places[n].push((if back { w as f64 - 1.0 - x } else { x }, (i / w) as f64));
        }
    }
    places.retain(|p| !p.is_empty());
    let out: Vec<(Vec<usize>, Word)> = [0.0f64, 90.0, 45.0, 135.0]
        .into_par_iter()
        .flat_map_iter(|turn| lines(&places, turn).into_iter().map(move |l| (l, turn)))
        .flat_map_iter(|(line, turn)| {
            let places = &places;
            [turn, turn + 180.0].into_iter().flat_map(move |turn| {
                let (sin, cos) = turn.to_radians().sin_cos();
                // Counter-clockwise on the screen, where y goes down.
                let along = |p: &(f64, f64)| (p.0 * cos - p.1 * sin, p.0 * sin + p.1 * cos);
                let mut all: Vec<(usize, Cut)> = line.iter().flat_map(|n| apart(&places[*n].iter().map(along).collect::<Vec<_>>()).into_iter().map(move |c| (*n, c))).collect();
                all.sort_by(|a, b| a.1.1[0].total_cmp(&b.1.1[0]));
                let (from, all): (Vec<usize>, Vec<Cut>) = all.into_iter().unzip();
                if all.len() < 2 {
                    return Vec::new();
                }
                let signs = even(&all.iter().map(|a| a.2.clone()).collect::<Vec<_>>());
                several(&signs).into_iter().filter(|r| r.len() > 1).map(|r| {
                let (all, signs) = (&all[r.clone()], &signs[r.clone()]);
                let (name, plain) = names(signs);
                let b = all.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, (_, q, _)| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[2]), b[3].max(q[3])]);
                let (x, y) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
                let at = (x * cos + y * sin, y * cos - x * sin);
                let (text, off, ahead) = name.unwrap_or((String::new(), plain.1, 0.0));
                let mut line = from[r].to_vec();
                line.dedup();
                // Another spot at its ends, or a wide gap in it.
                let high = all.iter().map(|a| a.0.high).sum::<f64>() / all.len() as f64;
                let gap = all.windows(2).any(|w| w[1].1[0] - w[0].1[2] > high * 0.52);
                let more = places.iter().enumerate().filter(|(n, _)| !line.contains(n)).any(|(_, p)| p.iter().step_by(3).map(along).any(|q| {
                    q.1 > b[1] + high * 0.15 && q.1 < b[3] - high * 0.15 && q.0 > b[0] - high * 0.42 && q.0 < b[2] + high * 0.42
                })) || (3..8).any(|k| [b[0] - high * 0.05 * f64::from(k), b[2] + high * 0.05 * f64::from(k)].iter().any(|x| (2..9).any(|m| {
                    let y = b[1] + high * 0.1 * f64::from(m);
                    let (px, py) = (x * cos + y * sin, y * cos - x * sin);
                    metal.is(if back { w as f64 - 1.0 - px } else { px } as isize, py as isize)
                })));
                (line, Word {
                    text, plain: plain.0, back, turn, off, ahead, is_whole: !gap && !more,
                    at: ((if back { w as f64 - 1.0 - at.0 } else { at.0 } + 0.5) / per_mm, (at.1 + 0.5) / per_mm),
                    size: ((b[2] - b[0] + 1.0) / per_mm, all.iter().map(|a| a.0.high).sum::<f64>() / all.len() as f64 / per_mm),
                })
                }).collect::<Vec<_>>()
            })
        })
        .collect();
    // Nearly all names of a board are read from one or two directions. Which these are depends on how it was held.
    let good = |a: f64| out.iter().filter(|l| l.1.turn == a && l.1.off < 0.02 && l.1.ahead > 0.002 && l.1.text.len() > 2).count() as f64;
    let votes: Vec<(f64, f64)> = (0..8).map(|k| f64::from(k) * 45.0).map(|a| (a, good(a))).collect();
    let all = votes.iter().map(|v| v.1).sum::<f64>() + 4.0;
    let rare = |a: f64| {
        let usual = if a == 0.0 || a == 90.0 { 1.5 } else if a % 90.0 == 0.0 { 0.3 } else { 0.1 };
        0.02 * (1.0 - ((votes.iter().find(|v| v.0 == a).map_or(0.0, |v| v.1) + usual) / all * 4.0).min(1.0))
    };
    // Each spot belongs to one word: the one that fits best, longer ones first if they are as good.
    let worth = |l: &(Vec<usize>, Word)| l.1.off - 0.007 * l.1.text.len().min(5) as f64 + rare(l.1.turn);
    let worth: Vec<f64> = out.iter().map(worth).collect();
    let mut out: Vec<(f64, (Vec<usize>, Word))> = worth.into_iter().zip(out).collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut used = vec![false; places.len()];
    out.into_iter()
        .filter_map(|(_, (l, word))| {
            let free = l.iter().all(|n| !used[*n]);
            (free && word.off < 0.075).then(|| {
                l.iter().for_each(|n| used[*n] = true);
                word
            })
        })
        .collect()
}

/// A sign, where it is and how close it is to each letter.
type Cut = (Sign, [f64; 4], Vec<Close>);

/// The signs in one spot: usually one, but letters that touch have to be cut where little ink is.
fn apart(places: &[(f64, f64)]) -> Vec<Cut> {
    let around = |q: &[(f64, f64)]| q.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
    let b = around(places);
    let high = b[3] - b[1] + 1.0;
    let sign = |q: &[(f64, f64)]| {
        let s = Sign::of(q);
        let all = s.all();
        (s, around(q), all)
    };
    if (b[2] - b[0] + 1.0) < high * 0.86 {
        return vec![sign(places)];
    }
    let wide = (b[2] - b[0]) as usize + 1;
    let mut ink = vec![0usize; wide + 1];
    places.iter().for_each(|p| ink[(p.0 - b[0]) as usize] += 1);
    let mut cuts = vec![0];
    for x in 2..wide.saturating_sub(2) {
        let near = (x.saturating_sub((high * 0.06) as usize)..=x + (high * 0.06) as usize).filter_map(|k| ink.get(k)).min().copied().unwrap_or(0);
        if ink[x] == near && ink[x] as f64 * 2.0 < high * 1.1 && cuts.last().is_none_or(|l| x - l > (high * 0.08) as usize) {
            cuts.push(x);
        }
    }
    cuts.push(wide);
    // The way through the cuts that gives the best letters.
    let mut known: std::collections::HashMap<(usize, usize), Option<Vec<Close>>> = std::collections::HashMap::new();
    let mut most: Option<(f64, Vec<(f64, usize)>)> = None;
    for width in WIDTHS {
    let mut best: Vec<(f64, usize)> = vec![(0.0, 0)];
    for j in 1..cuts.len() {
        let mut here = (f64::MAX, 0);
        for i in 0..j {
            let w = (cuts[j] - cuts[i]) as f64 / high;
            if best[i].0 == f64::MAX || !(0.1..1.15).contains(&w) {
                continue;
            }
            let all = known.entry((i, j)).or_insert_with(|| {
                let q: Vec<(f64, f64)> = places.iter().copied().filter(|p| (cuts[i]..cuts[j]).contains(&((p.0 - b[0]) as usize))).collect();
                let r = around(&q);
                // As high as the others.
                (!q.is_empty() && r[3] - r[1] + 1.0 > high * 0.8).then(|| {
                    let mut all = sign(&q).2;
                    all.retain(|c| (c.c.is_ascii_uppercase() || c.c.is_ascii_digit()) && c.off < 0.15);
                    all
                })
            });
            let Some(all) = all else { continue };
            let off = all.iter().map(|c| c.at(width)).fold(1.0, f64::min);
            let cost = best[i].0 + (off + 0.012) * w.max(0.35);
            if cost < here.0 {
                here = (cost, i);
            }
        }
        best.push(here);
    }
    let cost = best.last().map_or(f64::MAX, |b| b.0) + (width - 1.0).abs() * 0.01;
    if cost < most.as_ref().map_or(1e9, |m| m.0) {
        most = Some((cost, best));
    }
    }
    let Some((_, best)) = most else { return vec![sign(places)] };
    let mut out = Vec::new();
    let mut j = cuts.len() - 1;
    while j > 0 {
        let i = best[j].1;
        out.push(sign(&places.iter().copied().filter(|p| (cuts[i]..cuts[j]).contains(&((p.0 - b[0]) as usize))).collect::<Vec<_>>()));
        j = i;
    }
    out.reverse();
    out
}

/// Spots that stand in a line of this direction, as high as each other and close together.
fn lines(places: &[Vec<(f64, f64)>], turn: f64) -> Vec<Vec<usize>> {
    let (sin, cos) = turn.to_radians().sin_cos();
    let mut all: Vec<(usize, [f64; 4])> = places.iter().enumerate().map(|(n, p)| {
        (n, p.iter().map(|p| (p.0 * cos - p.1 * sin, p.0 * sin + p.1 * cos)).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]))
    }).collect();
    all.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    let mut next: Vec<Option<usize>> = vec![None; all.len()];
    let mut has = vec![false; all.len()];
    for i in 0..all.len() {
        let a = all[i].1;
        let high = a[3] - a[1];
        for j in i + 1..all.len() {
            let b = all[j].1;
            let gap = b[0] - a[2];
            if gap > high * 0.75 {
                if b[0] - a[0] > high * 4.0 { break }
                continue;
            }
            let like = (b[3] - b[1]) / high.max(1.0);
            // A letter is not much wider than high.
            if gap < -high * 0.1 || !(0.83..1.2).contains(&like) || (a[1] - b[1]).abs() > high * 0.16 || (a[3] - b[3]).abs() > high * 0.16 || (b[2] - b[0]).max(a[2] - a[0]) > high * 6.0 || has[j] {
                continue;
            }
            (next[i], has[j]) = (Some(j), true);
            break;
        }
    }
    (0..all.len()).filter(|i| !has[*i] && (next[*i].is_some() || (1.05..6.0).contains(&((all[*i].1[2] - all[*i].1[0]) / (all[*i].1[3] - all[*i].1[1]).max(1.0))))).map(|mut i| {
        let mut line = vec![all[i].0];
        while let Some(j) = next[i] {
            line.push(all[j].0);
            i = j;
        }
        line
    }).filter(|l| l.len() <= 24).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_geom::Vec2;

    /// Names drawn with a pen come back, in each direction and from both sides.
    #[test]
    fn names_are_read() {
        for (text, turn) in [("R12", 0.0f64), ("C108", 90.0), ("U3", 180.0), ("SW50", 270.0), ("LED7", 0.0), ("D64", 45.0), ("Q9", 90.0)] {
            for back in [false, true] {
                let (w, h) = (240, 240);
                let mut ink: Vec<(Vec2, Vec2)> = Vec::new();
                let (sin, cos) = turn.to_radians().sin_cos();
                let mut x = -1.4;
                for c in text.chars() {
                    let g = ecad_text::font::get().glyph(c);
                    for s in g.strokes() {
                        let s: Vec<Vec2> = s.map(|p| {
                            let (a, b) = ((p.x + x) * 40.0, (p.y + 0.5) * 40.0);
                            let q = (a * cos + b * sin + 120.0, b * cos - a * sin + 120.0);
                            Vec2::new(if back { 239.0 - q.0 } else { q.0 }, q.1)
                        }).collect();
                        ink.extend(s.windows(2).map(|l| (l[0], l[1])));
                    }
                    x += g.width();
                }
                let mut m = Mask::new(w, h);
                for (i, v) in m.v.iter_mut().enumerate() {
                    let p = ((i % w) as f64, (i / w) as f64);
                    *v = ink.iter().any(|(a, b)| crate::pieces::to_line(p, (a.x, a.y), (b.x, b.y)).0 < 3.0);
                }
                let found = read(&m, &Mask::new(w, h), back, 40.0);
                assert_eq!(found.iter().map(|f| f.text.as_str()).collect::<Vec<_>>(), [text], "{turn} {back} {found:?}");
                assert_eq!(found[0].turn, turn);
            }
        }
    }
}
