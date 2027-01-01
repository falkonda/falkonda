//! The outlines of what is dark in a picture, between its points and not along them.

use crate::color::{Seen, darkness};
use crate::{As, Frame, How, Shapes};
use ecad_poly::{PolySet, Ring};
use ecad_project::Picture;
use rayon::prelude::*;
use std::collections::HashMap;

/// More points than this in one direction show nothing more on a board.
const MOST: usize = 1600;
/// The distance of the dots that make grey, and of the points that make colours, in mm.
const DOTS: f64 = 0.4;
const COLORS: f64 = 0.2;

/// Numbers in rows.
struct Field {
    width: usize,
    height: usize,
    all: Vec<f32>,
}

/// Red, green, blue and how much there is, of a picture brought to a size.
struct Points {
    width: usize,
    height: usize,
    all: Vec<([f32; 3], f32)>,
}

impl Points {
    fn of(p: &Picture, width: usize) -> Points {
        let (w, h) = (p.width as usize, p.height as usize);
        let width = width.max(2);
        let height = ((width * h) as f64 / w as f64).round().max(2.0) as usize;
        let pixels = p.pixels();
        let one = |x: usize, y: usize| {
            let at = (y * w + x) * 4;
            [0, 1, 2, 3].map(|i| f32::from(pixels[at + i]) / 255.0)
        };
        let point = |i: usize| {
            let (x, y) = (i % width, i / width);
            // The mean of all that become this one, or between four if there are fewer in the file.
            let span = |i: usize, many: usize, few: usize| (i as f64 * many as f64 / few as f64, (i + 1) as f64 * many as f64 / few as f64);
            let ((x0, x1), (y0, y1)) = (span(x, w, width), span(y, h, height));
            let mut sum = [0f32; 4];
            let mut add = |c: [f32; 4], part: f32| {
                (0..3).for_each(|i| sum[i] += c[i] * c[3] * part);
                sum[3] += c[3] * part;
            };
            let mut whole = 0.0;
            if x1 - x0 >= 1.0 {
                for v in y0 as usize..(y1.ceil() as usize).min(h) {
                    for u in x0 as usize..(x1.ceil() as usize).min(w) {
                        let part = |from: f64, to: f64, i: usize| (to.min(i as f64 + 1.0) - from.max(i as f64)).max(0.0);
                        let part = (part(x0, x1, u) * part(y0, y1, v)) as f32;
                        add(one(u, v), part);
                        whole += part;
                    }
                }
            } else {
                let (cx, cy) = ((x0 + x1) / 2.0 - 0.5, (y0 + y1) / 2.0 - 0.5);
                let near = |c: f64, n: usize| {
                    let c = c.clamp(0.0, n as f64 - 1.0);
                    let i = (c as usize).min(n.saturating_sub(2));
                    (i, (i + 1).min(n - 1), (c - i as f64) as f32)
                };
                let ((ua, ub, fu), (va, vb, fv)) = (near(cx, w), near(cy, h));
                for (u, v, part) in [(ua, va, (1.0 - fu) * (1.0 - fv)), (ub, va, fu * (1.0 - fv)), (ua, vb, (1.0 - fu) * fv), (ub, vb, fu * fv)] {
                    add(one(u, v), part);
                    whole += part;
                }
            }
            let there = sum[3].max(1e-6);
            ([sum[0] / there, sum[1] / there, sum[2] / there], (sum[3] / f32::max(whole, 1e-6)).min(1.0))
        };
        Points { width, height, all: (0..width * height).into_par_iter().map(point).collect() }
    }

    fn field(&self, value: impl Fn(usize, [f32; 3], f32) -> f32 + Sync) -> Field {
        let all = self.all.par_iter().enumerate().map(|(i, (color, there))| value(i, *color, *there)).collect();
        Field { width: self.width, height: self.height, all }
    }
}

pub fn shapes(p: &Picture, how: &How) -> Shapes {
    let mm = f64::from(how.width) / 1e6;
    if how.what == As::Colors {
        return colors(p, how, ((mm / COLORS) as usize).clamp(8, MOST));
    }
    // Dots need points between them, whatever the picture has.
    let width = if how.dots { ((mm / DOTS * 10.0) as usize).clamp(40, MOST) } else { (p.width as usize).clamp(2, MOST) };
    let points = Points::of(p, width);
    // Where there is nothing, nothing is drawn, whichever way round.
    let wanted = |color: [f32; 3], there: f32| {
        let dark = darkness(color);
        (if how.inverted { 1.0 - dark } else { dark }) * there
    };
    let edge = how.dark.map(|d| 1.0 - d.clamp(0.02, 0.98));
    let field = if how.dots {
        // A net of hills, turned by 45 degrees as in newspapers.
        let step = std::f64::consts::PI * std::f64::consts::SQRT_2 * mm / DOTS / width as f64;
        let shift = edge.unwrap_or(0.5) - 0.5;
        points.field(|i, color, there| {
            let (x, y) = ((i % width) as f64 * step, (i / width) as f64 * step);
            let hill = ((x + y) / std::f64::consts::SQRT_2).cos() * ((x - y) / std::f64::consts::SQRT_2).cos();
            wanted(color, there) - shift - (0.5 - 0.46 * hill as f32)
        })
    } else {
        let all = points.field(|_, color, there| wanted(color, there));
        let edge = edge.unwrap_or_else(|| between(&all.all));
        Field { all: all.all.iter().map(|v| v - edge).collect(), ..all }
    };
    let set = outlines(&field, how);
    match how.what {
        As::Print | As::Colors => Shapes { print: set, ..Shapes::default() },
        As::Copper => Shapes { copper: set, ..Shapes::default() },
        As::Bare => Shapes { copper: set.clone(), open: set, ..Shapes::default() },
        As::Open => Shapes { open: set, ..Shapes::default() },
    }
}

/// The value that parts dark from light best (Otsu 1979).
fn between(all: &[f32]) -> f32 {
    let mut count = [0f64; 256];
    all.iter().for_each(|v| count[(v.clamp(0.0, 1.0) * 255.0) as usize] += 1.0);
    let whole = all.len() as f64;
    let sum: f64 = count.iter().enumerate().map(|(i, c)| i as f64 * c).sum();
    let (mut below, mut sum_below) = (0.0, 0.0);
    let (mut best, mut from, mut to) = (-1.0, 127, 127);
    for (i, c) in count.iter().enumerate() {
        below += c;
        sum_below += i as f64 * c;
        let above = whole - below;
        if below == 0.0 || above == 0.0 {
            continue;
        }
        let apart = sum_below / below - (sum - sum_below) / above;
        let good = below * above * apart * apart;
        if good > best * (1.0 + 1e-9) {
            (best, from, to) = (good, i, i);
        } else if good >= best * (1.0 - 1e-9) {
            to = i;
        }
    }
    // All the same: dark if it is dark.
    if best <= 0.0 { 0.5 } else { ((from + to) as f32 / 2.0 + 0.5) / 255.0 }
}

/// Every place gets the look of the board that is closest to it. What that is off is made good beside it, so that from
/// afar the colours are right (Floyd and Steinberg 1976).
fn colors(p: &Picture, how: &How, width: usize) -> Shapes {
    // Drawings with a few flat colours keep their edges, photos get their shades from points.
    let points = Points::of(p, if how.dots { width } else { (p.width as usize).clamp(2, MOST) });
    let (w, h) = (points.width, points.height);
    let mut seen = vec![None; w * h];
    let mut off = vec![[0f32; 3]; (w + 2) * 2];
    for y in 0..h {
        let (now, next) = off.split_at_mut(w + 2);
        for x in 0..w {
            let (color, there) = points.all[y * w + x];
            if there < 0.5 {
                continue;
            }
            let wanted: [f32; 3] = if how.dots { std::array::from_fn(|i| (color[i] + now[x + 1][i]).clamp(-0.2, 1.2)) } else { color };
            let one = how.palette.closest(wanted.map(|c| c.clamp(0.0, 1.0)));
            seen[y * w + x] = Some(one);
            if how.dots {
                let got = how.palette.color(one);
                for i in 0..3 {
                    let rest = (wanted[i] - got[i]) / 16.0;
                    now[x + 2][i] += rest * 7.0;
                    next[x][i] += rest * 3.0;
                    next[x + 1][i] += rest * 5.0;
                    next[x + 2][i] += rest;
                }
            }
        }
        off.copy_within(w + 2.., 0);
        off[w + 2..].fill([0.0; 3]);
    }
    let area = |looks: &[Seen]| {
        let all = seen.iter().map(|s| if s.is_some_and(|s| looks.contains(&s)) { 0.5 } else { -0.5 }).collect();
        outlines(&Field { width: w, height: h, all }, how)
    };
    let sets: Vec<PolySet> = [&[Seen::Print][..], &[Seen::Bare, Seen::Covered], &[Seen::Bare, Seen::Board]].into_par_iter().map(area).collect();
    let mut sets = sets.into_iter();
    let mut next = || sets.next().unwrap_or_default();
    Shapes { print: next(), copper: next(), open: next(), edge: PolySet::new() }
}

/// Lines at height zero around all that is above it (marching squares).
fn outlines(f: &Field, how: &How) -> PolySet {
    let (w, h) = (f.width as i64, f.height as i64);
    // Outside of the picture lies nothing, and the line between runs just along its rim.
    let value = |x: i64, y: i64| {
        let v = f.all[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
        if x < 0 || y < 0 || x >= w || y >= h { -v.abs() } else { v }
    };
    // Each crossing lies on one side of the net: from a point to the right, or down.
    type Side = (i64, i64, bool);
    let mut next: HashMap<Side, Vec<Side>> = HashMap::new();
    let mut order = Vec::new();
    for y in -1..h {
        for x in -1..w {
            let corners = [value(x, y), value(x + 1, y), value(x + 1, y + 1), value(x, y + 1)];
            let mask = corners.iter().enumerate().map(|(i, v)| usize::from(*v > 0.0) << i).sum::<usize>();
            if mask == 0 || mask == 15 {
                continue;
            }
            let [top, right, bottom, left] = [(x, y, false), (x + 1, y, true), (x, y + 1, false), (x, y, true)];
            let mut join = |from: Side, to: Side| {
                next.entry(from).or_default().push(to);
                order.push(from);
            };
            // What is above lies to the right of each line.
            match mask {
                1 => join(left, top),
                2 => join(top, right),
                3 => join(left, right),
                4 => join(right, bottom),
                6 => join(top, bottom),
                7 => join(left, bottom),
                8 => join(bottom, left),
                9 => join(bottom, top),
                11 => join(bottom, right),
                12 => join(right, left),
                13 => join(right, top),
                14 => join(top, left),
                // Two corners across from each other: the middle says whether they are one.
                _ => {
                    let is_one = corners.iter().sum::<f32>() > 0.0;
                    let lines = match (mask, is_one) {
                        (5, true) => [(right, top), (left, bottom)],
                        (5, false) => [(left, top), (right, bottom)],
                        (_, true) => [(top, left), (bottom, right)],
                        (_, false) => [(top, right), (bottom, left)],
                    };
                    lines.into_iter().for_each(|(a, b)| join(a, b));
                }
            }
        }
    }
    let frame = Frame::new([w as f64, h as f64], how.width);
    let place = |(x, y, is_down): Side| {
        let (a, b) = (value(x, y), if is_down { value(x, y + 1) } else { value(x + 1, y) });
        let part = f64::from((a / (a - b)).clamp(0.02, 0.98));
        let (x, y) = (x as f64 + 0.5, y as f64 + 0.5);
        if is_down { frame.at(x, y + part) } else { frame.at(x + part, y) }
    };
    let mut rings: Vec<Ring> = Vec::new();
    for start in order {
        while let Some(to) = next.get_mut(&start).and_then(Vec::pop) {
            let (mut ring, mut at) = (vec![place(start)], to);
            while at != start {
                ring.push(place(at));
                let Some(to) = next.get_mut(&at).and_then(Vec::pop) else { break };
                at = to;
            }
            if ring.len() > 2 {
                rings.push(ring);
            }
        }
    }
    PolySet::filled(&rings, false)
}
