//! What each point of a straightened picture is: bare metal, print, a hole, or lacquer with or without copper below.
//!
//! Lacquer is the hard part. Light falls unevenly and shadows lie on the board, but in logarithms light only adds a
//! slow change, while the step between lacquer over copper and lacquer over bare board stays the same everywhere.
//! So the steps are found first, then the light from both sides of each step, and then every point can be told.

use crate::pic::{Gray, Mask, Pic};
use crate::plane::solve;
use rayon::prelude::*;

/// A side of the board, point by point.
pub struct Seen {
    pub per_mm: f64,
    /// Metal without lacquer: pads, and openings over tracks.
    pub metal: Mask,
    /// Printed letters and lines. What is below can't be seen.
    pub print: Mask,
    /// Dark and round spots that may be holes.
    pub dark: Mask,
    pub lacquer: Mask,
    /// 1 for copper, 0 for none, between for what can't be told. Metal counts as 1.
    pub copper: Gray,
    /// How much brighter copper is than bare board, in logarithms, against the noise of both.
    pub contrast: f64,
    /// Copper is the darker one.
    pub is_dark: bool,
    /// How bright the lacquer is there, in logarithms.
    pub level: Gray,
}

const DIM: f32 = 0.03;

fn log(v: f32) -> f32 {
    (v.max(0.0) + DIM).ln()
}

/// The commonest colour of the board as two differences of logarithms: red and blue against green.
fn common(red: &Gray, blue: &Gray) -> (f32, f32) {
    const N: usize = 96;
    let place = |v: f32| (((v + 2.0) / 4.0 * N as f32) as isize).clamp(0, N as isize - 1) as usize;
    let mut count = Gray::new(N, N, 0.0);
    for (r, b) in red.v.iter().zip(&blue.v).step_by(3) {
        count.v[place(*b) * N + place(*r)] += 1.0;
    }
    let soft = count.blurred(2.0);
    let value = |i: usize| (i as f32 + 0.5) / N as f32 * 4.0 - 2.0;
    let most = |f: &dyn Fn(usize) -> bool| (0..N * N).filter(|i| f(*i)).max_by(|a, b| soft.v[*a].total_cmp(&soft.v[*b])).unwrap_or(0);
    // Large pads can cover more than the lacquer, but only lacquer has much colour.
    let (any, colored) = (most(&|_| true), most(&|i| value(i % N).hypot(value(i / N)) > 0.45));
    let best = if soft.v[colored] > soft.v[any] * 0.08 { colored } else { any };
    // The middle of what is near says it more finely.
    let (r0, b0) = (value(best % N), value(best / N));
    let (mut sr, mut sb, mut n) = (0.0f64, 0.0f64, 0.0f64);
    for (r, b) in red.v.iter().zip(&blue.v).step_by(3) {
        if (r - r0).hypot(b - b0) < 0.2 {
            sr += f64::from(*r);
            sb += f64::from(*b);
            n += 1.0;
        }
    }
    if n > 0.0 { ((sr / n) as f32, (sb / n) as f32) } else { (r0, b0) }
}

/// The mix of the three values in which real steps stand out most against the noise.
fn best_mix(v: &[Gray; 3], own: &Mask, per_mm: f64) -> [f32; 3] {
    let weight = own.gray();
    let wide: Vec<Gray> = v.iter().map(|g| g.blurred_where(&weight, per_mm * 0.6).0).collect();
    let fine: Vec<Gray> = v.iter().map(|g| g.blurred(1.2)).collect();
    let mut step = [[0.0f64; 3]; 3];
    let mut noise = [[0.0f64; 3]; 3];
    let w = own.w;
    let mut count = 0.0f64;
    for i in (w..own.v.len() - w).step_by(5).filter(|i| own.v[*i]) {
        let a = [0, 1, 2].map(|k| f64::from(fine[k].v[i] - wide[k].v[i]));
        // Points two apart along a row mostly lie on the same thing.
        let b = [0, 1, 2].map(|k| f64::from(v[k].v[i] - fine[k].v[i]));
        for r in 0..3 {
            for c in 0..3 {
                step[r][c] += a[r] * a[c];
                noise[r][c] += b[r] * b[c];
            }
        }
        count += 1.0;
    }
    if count < 100.0 {
        return [1.0, 0.0, 0.0];
    }
    for (r, row) in noise.iter_mut().enumerate() {
        row.iter_mut().for_each(|v| *v /= count);
        row[r] += 2e-5;
    }
    let mut mix = [1.0f64, 0.0, 0.0];
    for _ in 0..40 {
        let b = [0, 1, 2].map(|r| (0..3).map(|c| step[r][c] / count * mix[c]).sum::<f64>());
        let Some(next) = solve(noise, b) else { break };
        let long = next.iter().map(|v| v * v).sum::<f64>().sqrt();
        if long < 1e-12 {
            break;
        }
        mix = next.map(|v| v / long);
    }
    // Brighter is more, as long as nothing else is known.
    let sign = if mix[0] < 0.0 { -1.0 } else { 1.0 };
    mix.map(|v| (v * sign) as f32)
}

/// A slow change through the points that are known, everywhere.
fn spread(value: &Gray, weight: &Gray, per_mm: f64) -> Gray {
    let mut out = Gray::new(value.w, value.h, 0.0);
    let mut have = vec![0.0f32; value.v.len()];
    for size in [0.7, 1.6, 4.0, 10.0, 30.0] {
        let (v, near) = value.blurred_where(weight, size * per_mm);
        out.v.par_iter_mut().zip(have.par_iter_mut()).enumerate().for_each(|(i, (o, h))| {
            let more = ((near.v[i] * 25.0).min(1.0)) * (1.0 - *h);
            *o += v.v[i] * more;
            *h += more;
        });
    }
    out.v.par_iter_mut().zip(&have).for_each(|(o, h)| *o /= h.max(1e-6));
    out
}

fn median(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let i = v.len() / 2;
    *v.select_nth_unstable_by(i, f32::total_cmp).1
}

pub fn see(pic: &Pic, board: &Mask, per_mm: f64) -> Seen {
    let (w, h) = (pic.w, pic.h);
    let light = pic.light();
    let bright = Gray { w, h, v: light.v.par_iter().map(|v| log(*v)).collect() };
    let red = pic.channel(|p| log(p[0]) - log(p[1]));
    let blue = pic.channel(|p| log(p[2]) - log(p[1]));
    let (r0, b0) = common(&red, &blue);
    let strong = r0.hypot(b0);

    // ---- Lacquer, and what is none
    // 1 has the colour of the lacquer, 0 has none.
    let tint = Gray { w, h, v: red.v.par_iter().zip(&blue.v).map(|(r, b)| (r * r0 + b * b0) / (strong * strong).max(1e-3)).collect() }.blurred(0.7);
    let is_colored = strong > 0.3;
    let soft = bright.blurred(0.7);
    let mut lacquer = if is_colored {
        Mask { w, h, v: tint.v.par_iter().map(|t| *t > 0.5).collect() }
    } else {
        let usual = soft.share(0.5);
        Mask { w, h, v: soft.v.par_iter().map(|v| (v - usual).abs() < 0.9).collect() }
    };
    lacquer = lacquer.with(board, |a, b| a && b);
    let mut level = Gray::new(w, h, 0.0);
    for _ in 0..3 {
        level = spread(&soft, &lacquer.gray(), per_mm);
        lacquer = Mask {
            w,
            h,
            v: (0..w * h)
                .into_par_iter()
                .map(|i| {
                    let over = soft.v[i] - level.v[i];
                    board.v[i] && if is_colored { tint.v[i] > 0.5 && (-0.75..0.85).contains(&over) } else { (-0.45..0.45).contains(&over) }
                })
                .collect(),
        };
    }
    let other = |f: &(dyn Fn(f32, f32) -> bool + Sync)| Mask {
        w,
        h,
        v: (0..w * h).into_par_iter().map(|i| board.v[i] && !lacquer.v[i] && f(soft.v[i] - level.v[i], tint.v[i])).collect(),
    };
    let pale = other(&|over, tint| if is_colored { over > 0.1 || tint < 0.3 && over > -0.35 } else { over > 0.3 });
    let mut dark = other(&|over, _| over < -0.35);
    // Without colour and not bright either: dull metal if it is large, a hole if it is small.
    let pale = {
        let dim = other(&|over, tint| is_colored && tint < 0.3 && over < 0.02);
        let spots = dim.spots(true);
        let is_hole: Vec<bool> = spots.all.iter().map(|s| (s.wide().max(s.high()) as f64) < per_mm * 0.75 && s.size as f64 > (per_mm * 0.08).powi(2)).collect();
        let hole = |i: usize| spots.of[i] != 0 && is_hole[spots.of[i] as usize - 1];
        dark.v.par_iter_mut().enumerate().for_each(|(i, d)| *d |= hole(i));
        Mask { w, h, v: (0..w * h).into_par_iter().map(|i| pale.v[i] && !hole(i)).collect() }
    };
    let over = Gray { w, h, v: soft.v.par_iter().zip(&level.v).map(|(a, b)| a - b).collect() };
    let metal = metal(&pale, &lacquer, &over, &red, &blue, per_mm);

    // ---- Copper below the lacquer
    let hidden = lacquer.not().grown(1.6);
    let mut own = hidden.not().with(board, |a, b| a && b);
    let values = [bright, red, blue];
    let mix = best_mix(&values, &own, per_mm);
    let f = Gray { w, h, v: (0..w * h).into_par_iter().map(|i| (0..3).map(|k| values[k].v[i] * mix[k]).sum()).collect() };
    let weight = own.gray();
    let f = f.blurred_where(&weight, 0.8).0;
    let (wide, _) = f.blurred_where(&weight, per_mm * 0.45);
    let high = Gray { w, h, v: f.v.par_iter().zip(&wide.v).zip(&own.v).map(|((a, b), o)| if *o { a - b } else { 0.0 }).collect() };
    // The size of a step: twice what most points beside one are away from the middle.
    let size = Gray { w, h, v: high.v.par_iter().zip(&own.v).map(|(v, o)| if *o { v.abs() } else { f32::NAN }).collect() };
    // On boards with little copper most points are nowhere near a step, so only the strongest count.
    let mut step = (size.share(0.93) * 1.7).max(size.share(0.995) * 1.1);
    // Right beside metal and print their light spills over.
    let clear = own.shrunk(2.2);
    let mut value = Gray::new(w, h, 0.0);
    for round in 0..5 {
        // A step has a strong side and often a weak one beside it. Weak ones alone are noise.
        let strong = Mask { w, h, v: high.v.par_iter().zip(&clear.v).map(|(v, c)| *c && v.abs() > step * 0.34).collect() };
        let beside = strong.opened(1.1).grown(per_mm * 0.35);
        let sure = |i: usize| {
            let up = high.v[i] > 0.0;
            (beside.v[i] && high.v[i].abs() > step * 0.14 && (round == 0 || up == (value.v[i] > 0.5))).then_some(up)
        };
        let found: Vec<Option<bool>> = (0..w * h).into_par_iter().map(|i| if clear.v[i] { sure(i) } else { None }).collect();
        // Lonely points are noise. And where no step is near, all is as at the nearest step: another would show.
        let found = if round == 0 { found } else {
            let clean = |want: bool| {
                let m = Mask { w, h, v: found.par_iter().map(|f| *f == Some(want)).collect() };
                let s = m.spots(false);
                let least = ((per_mm * 0.12).powi(2) as usize).max(4);
                Mask { w, h, v: s.of.par_iter().map(|n| *n != 0 && s.all[*n as usize - 1].size >= least).collect() }
            };
            let (yes, no) = (clean(true), clean(false));
            let near = nearest(&yes.with(&no, |a, b| a || b));
            (0..w * h).into_par_iter().map(|i| if own.v[i] { near[i].map(|n| yes.v[n as usize]) } else { None }).collect()
        };
        let known = Gray { w, h, v: found.par_iter().map(|f| f32::from(u8::from(f.is_some()))).collect() };
        let base = Gray { w, h, v: found.par_iter().zip(&f.v).map(|(s, v)| if *s == Some(true) { v - step } else { *v }).collect() };
        let base = spread(&base, &known, per_mm);
        let pick = |want: bool| {
            let all: Vec<f32> = (0..w * h).step_by(7).filter(|i| found[*i] == Some(want)).map(|i| f.v[i] - base.v[i]).collect();
            median(all)
        };
        let (low, over) = (pick(false), pick(true));
        step = (over - low).max(1e-4);
        value = Gray { w, h, v: f.v.par_iter().zip(&base.v).map(|(v, b)| (v - b - low) / step).collect() };
    }
    let noise = {
        let all: Vec<f32> = (0..w * h).step_by(11).filter(|i| own.v[*i]).map(|i| (value.v[i] - if value.v[i] > 0.5 { 1.0 } else { 0.0 }).abs()).collect();
        f64::from(median(all)).max(0.01) * 1.48
    };

    // ---- Which of the two is copper: pads mostly stand in bare board
    let pads = metal.spots(true);
    let near = metal.grown(per_mm * 0.22).with(&metal.grown(per_mm * 0.08), |a, b| a && !b).with(&own, |a, b| a && b);
    let ring: Vec<f32> = (0..w * h).step_by(3).filter(|i| near.v[*i]).map(|i| value.v[i]).collect();
    let share = ring.iter().filter(|v| **v > 0.5).count() as f64 / ring.len().max(1) as f64;
    let is_dark = pads.all.len() > 3 && share > 0.68;
    if is_dark {
        value.v.par_iter_mut().for_each(|v| *v = 1.0 - *v);
    }
    value.v.par_iter_mut().for_each(|v| *v = v.clamp(-0.5, 1.5));

    // ---- Once more what is print: now the light is known, and with it the true colour of everything
    let metal = {
        let step = {
            let pick = |want: bool| median((0..w * h).step_by(7).filter(|i| own.v[*i] && (value.v[*i] > 0.5) == want).map(|i| values[0].v[i] - level.v[i]).collect());
            pick(true) - pick(false)
        };
        let base = Gray { w, h, v: values[0].v.par_iter().zip(&value.v).map(|(b, v)| if *v > 0.5 { b - step } else { *b }).collect() };
        let base = spread(&base, &weight, per_mm);
        let over = Gray { w, h, v: soft.v.par_iter().zip(&base.v).map(|(a, b)| a - b).collect() };
        let metal = self::metal(&pale, &lacquer, &over, &values[1], &values[2], per_mm);
        let bare = laminate(&metal, &over, &values[1], &values[2], per_mm);
        let left = metal.with(&bare, |a, b| a && !b);
        // Where it meets the lacquer both mix to something that looks like metal.
        let bare = if bare.count() > 0 { let solid = left.opened((per_mm * 0.05).max(1.5)); metal.with(&solid, |a, b| a && !b).with(&bare.grown(3.0), |a, b| a && b) } else { bare };
        value.v.par_iter_mut().zip(&bare.v).filter(|(_, b)| **b).for_each(|(v, _)| *v = 0.0);
        own = own.with(&bare, |a, b| a || b);
        metal.with(&bare, |a, b| a && !b)
    };
    let print = pale.with(&metal, |a, b| a && !b);
    // What can't be seen is as the nearest thing that can.
    let mut near = nearest(&own);
    // Lacquer so narrow between pads that their light covers it: would copper join them there, a track would show.
    let between = metal.closed(per_mm * 0.14);
    let slit: Vec<bool> = (0..w * h).into_par_iter().map(|i| {
        let far = near[i].map_or(f64::INFINITY, |n| ((i % w) as f64 - (n as usize % w) as f64).hypot((i / w) as f64 - (n as usize / w) as f64));
        between.v[i] && lacquer.v[i] && !own.v[i] && !metal.v[i] && far > 2.3
    }).collect();
    slit.iter().enumerate().filter(|(_, s)| **s).for_each(|(i, _)| {
        own.v[i] = true;
        value.v[i] = 0.3;
        near[i] = Some(i as u32);
    });
    let mut copper = Gray {
        w,
        h,
        v: (0..w * h)
            .into_par_iter()
            .map(|i| match () {
                () if !board.v[i] => 0.0,
                () if metal.v[i] => 1.0,
                () => near[i].map_or(0.0, |n| value.v[n as usize].clamp(0.0, 1.0)),
            })
            .collect(),
    };
    guess(&mut copper, &own, &metal, board, per_mm);
    let pieces = Mask { w, h, v: (0..w * h).into_par_iter().map(|i| copper.v[i] > 0.5).collect() }.spots(false).of;
    bridge(&mut copper, &pieces, &own, &metal, &print, &dark, per_mm);
    Seen { per_mm, metal, print, dark, lacquer, copper, contrast: 1.0 / noise, is_dark, level }
}

/// Below print, edges go on the shortest way: each hidden point again and again becomes what most points around it
/// are. Done with more and with less liking for copper, it also says how sure that is.
fn guess(copper: &mut Gray, own: &Mask, metal: &Mask, board: &Mask, per_mm: f64) {
    let (w, h) = (copper.w, copper.h);
    let r = (per_mm * 0.1).max(2.0);
    let edge = r.ceil() as isize;
    let around: Vec<(isize, isize)> = (-edge..=edge).flat_map(|y| (-edge..=edge).map(move |x| (x, y))).filter(|(x, y)| ((x * x + y * y) as f64) <= r * r).collect();
    let hidden: Vec<usize> = (0..w * h)
        .into_par_iter()
        .filter(|i| {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            board.v[*i] && !own.v[*i] && !metal.v[*i] && x >= edge && y >= edge && x + edge < w as isize && y + edge < h as isize
        })
        .collect();
    let first: Vec<u8> = copper.v.par_iter().map(|v| u8::from(*v > 0.5)).collect();
    let steps: Vec<isize> = around.iter().map(|(x, y)| y * w as isize + x).collect();
    const LIKING: [f32; 5] = [0.38, 0.44, 0.5, 0.56, 0.62];
    let all: Vec<Vec<u8>> = LIKING
        .par_iter()
        .map(|like| {
            let mut now = first.clone();
            let least = (around.len() as f32 * like).ceil() as u32;
            for _ in 0..30 {
                let next: Vec<u8> = hidden.par_iter().map(|i| u8::from(steps.iter().map(|s| u32::from(now[(*i as isize + s) as usize])).sum::<u32>() >= least)).collect();
                let moved = hidden.iter().zip(&next).filter(|(i, n)| std::mem::replace(&mut now[**i], **n) != **n).count();
                if moved < 20 {
                    break;
                }
            }
            hidden.iter().map(|i| now[*i]).collect()
        })
        .collect();
    for (n, i) in hidden.iter().enumerate() {
        let yes: u8 = all.iter().map(|a| a[n]).sum();
        copper.v[*i] = [0.1, 0.38, 0.46, 0.56, 0.66, 0.9][usize::from(yes)];
    }
}

/// Copper that goes below a stroke of print comes out on its other side.
fn bridge(copper: &mut Gray, pieces: &[u32], own: &Mask, metal: &Mask, print: &Mask, dark: &Mask, per_mm: f64) {
    let (w, h) = (copper.w, copper.h);
    // Further than this only a track goes that clearly ends at the print and begins again behind it.
    let (near, far) = ((per_mm * 0.45) as i32, (per_mm * 1.1) as i32);
    let found: Vec<(usize, f32)> = (0..w * h)
        .into_par_iter()
        .filter(|i| !own.v[*i] && !metal.v[*i] && copper.v[*i] < 0.7 && (print.v[*i] || copper.v[*i] > 0.0))
        .filter_map(|i| {
            let (x, y) = ((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
            // How far the first visible point is that way, and whether it is copper.
            let look = |a: f64| {
                let (sin, cos) = a.sin_cos();
                let mut was_print = false;
                for k in 1..=far {
                    let (px, py) = ((x + cos * f64::from(k)).floor() as isize, (y + sin * f64::from(k)).floor() as isize);
                    if px < 0 || py < 0 || px as usize >= w || py as usize >= h {
                        return None;
                    }
                    let j = py as usize * w + px as usize;
                    was_print |= print.v[j];
                    if own.v[j] || metal.v[j] {
                        return Some((k, copper.v[j] > 0.6, was_print));
                    }
                }
                None
            };
            // The same strip comes out again: it goes on, and is as wide to the left and the right as before.
            let value = |x: f64, y: f64| copper.at(x.floor() as isize, y.floor() as isize);
            let goes_on = |k: i32, a: f64| {
                let (sin, cos) = a.sin_cos();
                (1..=3).all(|n| {
                    let k = f64::from(k) + per_mm * 0.07 * f64::from(n);
                    value(x + cos * k, y + sin * k) > 0.55
                })
            };
            let wide = |k: i32, a: f64| {
                let (sin, cos) = a.sin_cos();
                let k = f64::from(k) + per_mm * 0.12;
                let (px, py) = (x + cos * k, y + sin * k);
                let is_pad = metal.is(px.floor() as isize, py.floor() as isize);
                let most = per_mm * 4.0;
                (is_pad, [-1.0, 1.0].map(|side| (1..most as i32).map(f64::from).find(|n| value(px - sin * side * n, py + cos * side * n) < 0.4).unwrap_or(most)))
            };
            // From 0 to 1, a half at the limit.
            let same = |one: (bool, [f64; 2]), two: (bool, [f64; 2])| {
                if one.1.iter().chain(&two.1).any(|v| *v > per_mm * 0.6) {
                    return 0.0;
                }
                let off = |a: f64, b: f64| (a - b).abs() / (per_mm * 0.07 + a.min(b) * 0.2);
                let narrow = |w: [f64; 2]| w[0] + w[1] < per_mm * 0.6;
                // What is left of the one is right of the other, as they look in opposite ways.
                let off = if one.0 && narrow(two.1) || two.0 && narrow(one.1) { 0.3 } else { off(one.1[0], two.1[1]).max(off(one.1[1], two.1[0])) };
                1.0 / (1.0 + off * off)
            };
            // A narrow strip that comes straight here and that nothing else leaves must go on below the print.
            let ends_here = |k: i32, a: f64| {
                let (sin, cos) = a.sin_cos();
                let (cx, cy) = (x + cos * f64::from(k), y + sin * f64::from(k));
                const N: usize = 48;
                let r = per_mm * 0.33;
                let piece = |x: f64, y: f64| if x < 0.0 || y < 0.0 || x as usize >= w || y as usize >= h { 0 } else { pieces[y as usize * w + x as usize] };
                let this = piece(cx, cy);
                let on: Vec<bool> = (0..N).map(|n| {
                    let (sin, cos) = (a + n as f64 * std::f64::consts::TAU / N as f64).sin_cos();
                    let (px, py) = (cx + r * cos, cy + r * sin);
                    this != 0 && piece(px, py) == this
                }).collect();
                let starts = (0..N).filter(|n| on[*n] && !on[(n + N - 1) % N]).count();
                // The rim of a hole is no strip.
                if (1..(per_mm * 0.45) as i32).any(|n| dark.is((cx + cos * f64::from(n)).floor() as isize, (cy + sin * f64::from(n)).floor() as isize)) {
                    return false;
                }
                // The one strip is where the line points to.
                starts == 1 && on.iter().filter(|v| **v).count() < N / 3 && (0..N / 9).any(|n| on[n] || on[(N - n) % N])
            };
            (0..24).filter_map(|n| {
                let a = f64::from(n) * std::f64::consts::PI / 24.0;
                let b = a + std::f64::consts::PI;
                let (one, two) = (look(a)?, look(b)?);
                let is_way = one.1 && two.1 && (one.2 || two.2) && one.0 + two.0 <= far;
                let piece = |k: i32, a: f64| {
                    let (px, py) = (x + a.cos() * f64::from(k), y + a.sin() * f64::from(k));
                    pieces[(py.floor() as usize).min(h - 1) * w + (px.floor() as usize).min(w - 1)]
                };
                let is_near = one.0 + two.0 <= near;
                (is_way && piece(one.0, a) != piece(two.0, b)).then(|| {
                    let same = same(wide(one.0, a), wide(two.0, b));
                    if !is_near {
                        return (same > 0.5 && goes_on(one.0, a) && goes_on(two.0, b) && ends_here(one.0, a) && ends_here(two.0, b)).then_some(0.5 + 0.5 * same);
                    }
                    Some(match (goes_on(one.0, a) && goes_on(two.0, b), ends_here(one.0, a), ends_here(two.0, b)) {
                        (true, true, true) => 0.7 + 0.3 * same,
                        (true, false, false) | (false, ..) => same * 0.4,
                        _ => 0.6 + 0.3 * same,
                    })
                }).flatten().map(|same| MAYBE_BELOW + (BELOW_PRINT - MAYBE_BELOW) * same as f32)
            }).max_by(f32::total_cmp).map(|v| (i, v))
        })
        .collect();
    found.into_iter().for_each(|(i, v)| copper.v[i] = copper.v[i].max(v));
}

/// How sure copper is that is only thought to go on below print.
const BELOW_PRINT: f32 = 0.64;
/// And where it may just as well be two pieces.
const MAYBE_BELOW: f32 = 0.36;

/// The nearest point of a mask for each point.
fn nearest(m: &Mask) -> Vec<Option<u32>> {
    let (w, h) = (m.w, m.h);
    let mut out: Vec<Option<u32>> = m.v.iter().enumerate().map(|(i, v)| v.then_some(i as u32)).collect();
    let far = |i: usize, n: u32| {
        let n = n as usize;
        let (dx, dy) = ((i % w) as i64 - (n % w) as i64, (i / w) as i64 - (n / w) as i64);
        dx * dx + dy * dy
    };
    // There and back twice over the picture, each point asking those before it.
    for round in 0..2 {
        for way in [1isize, -1] {
            let all = 0..h;
            let mut go = |y: usize| {
                for k in 0..w {
                    let x = if way == 1 { k } else { w - 1 - k };
                    let i = y * w + x;
                    if m.v[i] {
                        continue;
                    }
                    for (dx, dy) in [(-way, 0), (0, -way), (-way, -way), (way, -way), (way, 0)] {
                        let (nx, ny) = (x as isize + dx, y as isize + dy);
                        if nx < 0 || ny < 0 || nx as usize >= w || ny as usize >= h {
                            continue;
                        }
                        if let Some(n) = out[ny as usize * w + nx as usize]
                            && out[i].is_none_or(|o| far(i, n) < far(i, o))
                        {
                            out[i] = Some(n);
                        }
                    }
                }
            };
            if way == 1 { all.for_each(&mut go) } else { all.rev().for_each(&mut go) }
        }
        let _ = round;
    }
    out
}

/// A picture of what was seen, to look at.
pub fn picture(s: &Seen) -> Pic {
    let px = (0..s.copper.v.len())
        .into_par_iter()
        .map(|i| {
            let c = s.copper.v[i];
            match () {
                () if s.metal.v[i] => [1.0, 0.8, 0.2],
                () if s.print.v[i] => [0.75 + c * 0.25, 0.75, 0.95],
                () if s.dark.v[i] => [0.9, 0.1, 0.5],
                () => [0.05 + 0.6 * c, 0.1 + 0.2 * c, 0.25 * (1.0 - c)],
            }
        })
        .collect();
    Pic { w: s.copper.w, h: s.copper.h, px }
}

/// Openings in the lacquer can be larger than the pads in them. There the board itself shows: dull, and the colour of
/// straw.
fn laminate(metal: &Mask, over: &Gray, red: &Gray, blue: &Gray, per_mm: f64) -> Mask {
    let (w, h) = (metal.w, metal.h);
    let deep = metal.shrunk(1.5);
    let some: Vec<usize> = (0..w * h).step_by(5).filter(|i| deep.v[*i]).collect();
    if some.len() < 50 {
        return Mask::new(w, h);
    }
    // The brighter half is surely metal.
    let half = median(some.iter().map(|i| over.v[*i]).collect());
    let bright: Vec<usize> = some.iter().copied().filter(|i| over.v[*i] >= half).collect();
    let of = |g: &Gray| median(bright.iter().map(|i| g.v[*i]).collect());
    let (o, r, b) = (of(over), of(red), of(blue));
    let is_gold = b < -0.35;
    let (red, blue, over) = (red.blurred(0.8), blue.blurred(0.8), over.blurred(0.8));
    let found = Mask {
        w,
        h,
        v: (0..w * h)
            .into_par_iter()
            .map(|i| {
                let straw = (-0.15..0.5).contains(&red.v[i]) && (-1.1..-0.2).contains(&blue.v[i]);
                let apart = if is_gold { over.v[i] < o - 0.3 } else { blue.v[i] < b - 0.2 && (red.v[i] - r).abs() < 0.5 && over.v[i] < o };
                metal.v[i] && straw && apart && over.v[i] > 0.05
            })
            .collect(),
    };
    let found = found.opened(1.1).grown(0.8).with(metal, |a, b| a && b);
    let spots = found.spots(false);
    let least = ((per_mm * 0.1).powi(2) as usize).max(6);
    Mask { w, h, v: spots.of.par_iter().map(|n| *n != 0 && spots.all[*n as usize - 1].size >= least).collect() }
}

/// For each spot how much of the shape without dents around it it fills, and how much that fills of its box. The
/// first is nothing and stands for what is no spot.
fn full(parts: &crate::pic::Spots, w: usize, h: usize) -> Vec<(f64, f64)> {
    let mut edge: Vec<Vec<(f64, f64)>> = vec![Vec::new(); parts.all.len() + 1];
    for y in 0..h {
        let row = &parts.of[y * w..(y + 1) * w];
        for x in 0..w {
            let n = row[x];
            if n != 0 && (x == 0 || row[x - 1] != n) {
                edge[n as usize].extend([(x as f64, y as f64), (x as f64, y as f64 + 1.0)]);
            }
            if n != 0 && (x + 1 == w || row[x + 1] != n) {
                edge[n as usize].extend([(x as f64 + 1.0, y as f64), (x as f64 + 1.0, y as f64 + 1.0)]);
            }
        }
    }
    edge.into_par_iter().enumerate().map(|(n, e)| if n == 0 { (1.0, 1.0) } else {
        let hull = crate::find::hull(e);
        let area = (0..hull.len()).map(|i| (hull[i], hull[(i + 1) % hull.len()])).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum::<f64>().abs() / 2.0;
        (parts.all[n - 1].size as f64 / area.max(1.0), area / crate::find::box_area(&hull).max(1.0))
    }).collect()
}

/// What is drawn with a pen: a line of one width that turns or branches.
fn glyphs(pale: &Mask, per_mm: f64) -> Mask {
    let (w, h) = (pale.w, pale.h);
    let depth = pale.depth();
    let spots = pale.spots(true);
    let full = full(&spots, w, h);
    let mut deep = vec![0.0f32; spots.all.len()];
    let mut edge = vec![0usize; spots.all.len()];
    for y in 0..h {
        for x in 0..w {
            let n = spots.of[y * w + x] as usize;
            if n == 0 {
                continue;
            }
            deep[n - 1] = deep[n - 1].max(depth.v[y * w + x]);
            let (i, j) = (x as isize, y as isize);
            edge[n - 1] += [(i - 1, j), (i + 1, j), (i, j - 1), (i, j + 1)].into_iter().filter(|(x, y)| !pale.is(*x, *y)).count();
        }
    }
    let is_one: Vec<bool> = spots.all.iter().enumerate().map(|(n, s)| {
        // Steps of a slanted edge are longer than the edge.
        let round = edge[n] as f64 * std::f64::consts::FRAC_PI_4;
        let wide = 2.0 * s.size as f64 / round.max(1.0);
        let deep = f64::from(deep[n]);
        full[n + 1].0 < 0.78 && wide < per_mm * 0.5 && deep < wide * 0.75 && round > wide * 9.0
    }).collect();
    Mask { w, h, v: spots.of.par_iter().map(|n| *n != 0 && is_one[*n as usize - 1]).collect() }
}

/// What of all that is pale is metal. The rest is print: strokes that are thin, all of one colour, or that
/// lie right on copper without a gap around them.
fn metal(pale: &Mask, lacquer: &Mask, over: &Gray, red: &Gray, blue: &Gray, per_mm: f64) -> Mask {
    let (w, h) = (pale.w, pale.h);
    let depth = pale.depth();
    // What is this thin is surely print, and shows its colour.
    // Holes belong to their pads, or a ring would look like a stroke.
    let filled = {
        let gaps = pale.not().spots(false);
        let mut coated = vec![0usize; gaps.all.len()];
        gaps.of.iter().zip(&lacquer.v).filter(|(n, l)| **n != 0 && **l).for_each(|(n, _)| coated[*n as usize - 1] += 1);
        let is_hole: Vec<bool> = gaps.all.iter().zip(&coated).map(|(g, c)| (g.size as f64) < (per_mm * 6.5).powi(2) && c * 2 < g.size && g.x.0 > 0 && g.y.0 > 0 && g.x.1 + 1 < w && g.y.1 + 1 < h).collect();
        Mask { w, h, v: (0..w * h).into_par_iter().map(|i| pale.v[i] || gaps.of[i] != 0 && is_hole[gaps.of[i] as usize - 1]).collect() }
    };
    let glyphs = glyphs(&filled, per_mm);
    let thick = pale.opened(per_mm * 0.085).grown(1.0);
    let ink: Vec<usize> = (0..w * h).step_by(3).filter(|i| pale.v[*i] && !thick.v[*i] && depth.v[*i] > (per_mm * 0.035).max(1.5) as f32).collect();
    let has_ink = ink.len() > 200;
    let of_ink = |g: &Gray| median(ink.iter().map(|i| g.v[*i]).collect());
    let (ink_over, ink_red, ink_blue) = (of_ink(over), of_ink(red), of_ink(blue));
    // Strokes may run into pads: what is thicker than a stroke is looked at apart from it.
    let core = filled.opened(per_mm * 0.105).grown(per_mm * 0.03 + 1.0).with(pale, |a, b| a && b);
    let parts = {
        let mut a = core.spots(true);
        let b = pale.with(&core, |a, b| a && !b).closed(per_mm * 0.03).with(&core, |a, b| a && !b).spots(true);
        let n = a.all.len() as u32;
        a.of.par_iter_mut().zip(&b.of).filter(|(a, b)| **a == 0 && **b != 0).for_each(|(a, b)| *a = b + n);
        a.all.extend(b.all);
        a
    };
    // For each spot: points, deepest, sums of its values and of their squares.
    #[derive(Clone, Default)]
    struct Of {
        count: f64,
        deep: f32,
        over: f64,
        over2: f64,
        red: f64,
        blue: f64,
    }
    let mut of = vec![Of::default(); parts.all.len() + 1];
    for i in (0..w * h).filter(|i| parts.of[*i] != 0 && pale.v[*i]) {
        let o = &mut of[parts.of[i] as usize];
        o.deep = o.deep.max(depth.v[i]);
        if depth.v[i] > 1.5 {
            let v = f64::from(over.v[i]);
            o.count += 1.0;
            o.over += v;
            o.over2 += v * v;
            o.red += f64::from(red.v[i]);
            o.blue += f64::from(blue.v[i]);
        }
    }
    // How much of the shape without dents around it each spot fills, and how much that fills of its box. Letters fill
    // little, and no pad is a triangle.
    let full = full(&parts, w, h);
    let sizes: Vec<(f64, f64)> = parts.all.iter().map(|s| (s.wide() as f64, s.high() as f64)).collect();
    // Pads this thin stand in rows, letters don't.
    let mut in_glyph = vec![0usize; parts.all.len()];
    parts.of.iter().zip(&glyphs.v).filter(|(n, g)| **n != 0 && **g).for_each(|(n, _)| in_glyph[*n as usize - 1] += 1);
    let in_row = |n: usize| {
        let (a, s) = (sizes[n], &parts.all[n]);
        let like = |k: &usize| *k != n && (parts.all[*k].middle.0 - s.middle.0).hypot(parts.all[*k].middle.1 - s.middle.1) < per_mm * 1.1 && (sizes[*k].0 / a.0 - 1.0).abs() < 0.15 && (sizes[*k].1 / a.1 - 1.0).abs() < 0.15;
        (0..sizes.len()).filter(like).count() > 1
    };
    let mut is_metal: Vec<bool> = of
        .iter()
        .enumerate()
        .map(|(n, o)| {
            if n == 0 || o.count < 4.0 {
                return false;
            }
            let s = &parts.all[n - 1];
            let deep = f64::from(o.deep) / per_mm;
            if in_glyph[n - 1] * 2 > s.size {
                return false;
            }
            if deep < 0.07 || deep < 0.125 && !in_row(n - 1) || deep < 0.2 && full[n].0 < 0.62 || deep < 0.6 && (full[n].0 < 0.55 || full[n].1 < 0.74) {
                return false;
            }
            let mean = o.over / o.count;
            // Small and no brighter than the lacquer: a hole.
            if deep < 0.3 && mean < 0.02 {
                return false;
            }
            let wavy = (o.over2 / o.count - mean * mean).max(0.0).sqrt();
            // How many squares as wide as the stroke would cover it.
            let long = s.size as f64 / per_mm / per_mm / (4.0 * deep * deep);
            let mut print = 0.0;
            if has_ink {
                let apart = (mean - f64::from(ink_over)).abs() / 0.12
                    + ((o.red / o.count - f64::from(ink_red)).hypot(o.blue / o.count - f64::from(ink_blue))) / 0.10;
                print += (1.6 - apart).clamp(-2.0, 1.6);
                print += if wavy < 0.06 { 0.4 } else { -0.4 };
            }
            print += ((long - 4.0) / 4.0).clamp(-0.6, 2.5);
            print += ((0.13 - deep) / 0.04).clamp(-2.0, 1.0);
            print < 0.5
        })
        .collect();
    // Beside letters stands another letter.
    for _ in 0..3 {
        let deep = |n: usize| f64::from(of[n + 1].deep) / per_mm;
        let is_letter: Vec<bool> = (0..sizes.len()).map(|n| is_metal[n + 1] && (0.05..0.25).contains(&deep(n)) && !in_row(n) && {
            let (s, high) = (&parts.all[n], sizes[n].0.max(sizes[n].1));
            (0..sizes.len()).any(|k| {
                let t = &parts.all[k];
                let gap = |a: (usize, usize), b: (usize, usize)| (a.0.max(b.0) as f64 - a.1.min(b.1) as f64).max(0.0);
                k != n && !is_metal[k + 1] && of[k + 1].count > 20.0 && gap(s.x, t.x).hypot(gap(s.y, t.y)) < (high * 0.6).max(per_mm * 0.2)
                    && (if high < per_mm * 0.4 { 0.6..20.0 } else { 0.6..1.6 }).contains(&(sizes[k].0.max(sizes[k].1) / high)) && (deep(k) / deep(n) - 1.0).abs() < 0.3
            })
        }).collect();
        is_letter.iter().enumerate().filter(|(_, l)| **l).for_each(|(n, _)| is_metal[n + 1] = false);
    }
    let out = Mask { w, h, v: (0..w * h).into_par_iter().map(|i| is_metal[parts.of[i] as usize] && (pale.v[i])).collect() };
    out.cleaned(((per_mm * 0.15).powi(2) as usize).max(4))
}
