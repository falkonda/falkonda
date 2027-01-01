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
    let best = (0..N * N).max_by(|a, b| soft.v[*a].total_cmp(&soft.v[*b])).unwrap_or(0);
    let value = |i: usize| (i as f32 + 0.5) / N as f32 * 4.0 - 2.0;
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
    let dark = other(&|over, _| over < -0.35);
    let over = Gray { w, h, v: soft.v.par_iter().zip(&level.v).map(|(a, b)| a - b).collect() };
    let metal = metal(&pale, &over, &red, &blue, per_mm);

    // ---- Copper below the lacquer
    let hidden = lacquer.not().grown(1.6);
    let own = hidden.not().with(board, |a, b| a && b);
    let values = [bright, red, blue];
    let mix = best_mix(&values, &own, per_mm);
    let f = Gray { w, h, v: (0..w * h).into_par_iter().map(|i| (0..3).map(|k| values[k].v[i] * mix[k]).sum()).collect() };
    let weight = own.gray();
    let f = f.blurred_where(&weight, 0.8).0;
    let (wide, _) = f.blurred_where(&weight, per_mm * 0.45);
    let high = Gray { w, h, v: f.v.par_iter().zip(&wide.v).zip(&own.v).map(|((a, b), o)| if *o { a - b } else { 0.0 }).collect() };
    // The size of a step: twice what most points beside one are away from the middle.
    let size = Gray { w, h, v: high.v.par_iter().zip(&own.v).map(|(v, o)| if *o { v.abs() } else { f32::NAN }).collect() };
    let mut step = size.share(0.93) * 1.7;
    let mut value = Gray::new(w, h, 0.0);
    for round in 0..5 {
        let sure = |i: usize| {
            if round == 0 {
                (high.v[i].abs() > step * 0.25).then_some(high.v[i] > 0.0)
            } else {
                let v = value.v[i];
                (high.v[i].abs() > step * 0.18 && (high.v[i] > 0.0) == (v > 0.5)).then_some(v > 0.5)
            }
        };
        let found: Vec<Option<bool>> = (0..w * h).into_par_iter().map(|i| if own.v[i] { sure(i) } else { None }).collect();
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
        self::metal(&pale, &over, &values[1], &values[2], per_mm)
    };
    let print = pale.with(&metal, |a, b| a && !b);
    // What can't be seen is as the nearest thing that can.
    let near = nearest(&own);
    let copper = Gray {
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
    Seen { per_mm, metal, print, dark, copper, contrast: 1.0 / noise, is_dark, level }
}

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

/// What of all that is pale is metal. The rest is print: strokes that are thin, all of one colour, or that
/// lie right on copper without a gap around them.
fn metal(pale: &Mask, over: &Gray, red: &Gray, blue: &Gray, per_mm: f64) -> Mask {
    let (w, h) = (pale.w, pale.h);
    let depth = pale.depth();
    // What is this thin is surely print, and shows its colour.
    let thick = pale.opened(per_mm * 0.085).grown(1.0);
    let ink: Vec<usize> = (0..w * h).step_by(3).filter(|i| pale.v[*i] && !thick.v[*i] && depth.v[*i] > (per_mm * 0.035).max(1.5) as f32).collect();
    let has_ink = ink.len() > 200;
    let of_ink = |g: &Gray| median(ink.iter().map(|i| g.v[*i]).collect());
    let (ink_over, ink_red, ink_blue) = (of_ink(over), of_ink(red), of_ink(blue));
    let parts = pale.closed(per_mm * 0.03).spots(true);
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
    let sizes: Vec<(f64, f64)> = parts.all.iter().map(|s| (s.wide() as f64, s.high() as f64)).collect();
    // Pads this thin stand in rows, letters don't.
    let in_row = |n: usize| {
        let (a, s) = (sizes[n], &parts.all[n]);
        let like = |k: &usize| *k != n && (parts.all[*k].middle.0 - s.middle.0).hypot(parts.all[*k].middle.1 - s.middle.1) < per_mm * 1.1 && (sizes[*k].0 / a.0 - 1.0).abs() < 0.15 && (sizes[*k].1 / a.1 - 1.0).abs() < 0.15;
        (0..sizes.len()).filter(like).count() > 1
    };
    let is_metal: Vec<bool> = of
        .iter()
        .enumerate()
        .map(|(n, o)| {
            if n == 0 || o.count < 4.0 {
                return false;
            }
            let s = &parts.all[n - 1];
            let deep = f64::from(o.deep) / per_mm;
            if deep < 0.07 || deep < 0.125 && !in_row(n - 1) {
                return false;
            }
            let mean = o.over / o.count;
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
    let out = Mask { w, h, v: (0..w * h).into_par_iter().map(|i| is_metal[parts.of[i] as usize] && (pale.v[i])).collect() };
    out.cleaned(((per_mm * 0.15).powi(2) as usize).max(4))
}
