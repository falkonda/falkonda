//! Finds the brightness of a picture by itself, as the library does: the mean of the logarithms of the brightness of squares
//! of 16 pixels, brought to a middle grey.

use crate::cpu::threads::for_each;
use crate::filter::Image;
use crate::lanes::{Lanes, Machine, run};

/// Side of the squares; a picture is cut into as few squares as are at most this large.
const BIN: usize = 16;
/// Squares that are darker do not count.
const DARKEST: f32 = 1e-8;
const MIDDLE_GREY: f32 = 0.18;

/// The factor that brings the picture to a middle brightness; 1 if all of it is black.
pub fn automatic(machine: Machine, picture: &Image, threads: usize) -> f32 {
    let (rows, columns) = (picture.height.div_ceil(BIN), picture.width.div_ceil(BIN));
    let mut logs = vec![None; rows * columns];
    for_each(threads, logs.chunks_mut(columns).enumerate(), || (), |_, (row, logs)| {
        let ys = row * picture.height / rows..(row + 1) * picture.height / rows;
        for (column, log) in logs.iter_mut().enumerate() {
            let xs = column * picture.width / columns..(column + 1) * picture.width / columns;
            let mean = run!(machine, luminance(
                picture: &Image<'_> = picture,
                ys: std::ops::Range<usize> = ys.clone(),
                xs: std::ops::Range<usize> = xs,
            ) -> f32);
            *log = (mean > DARKEST).then(|| mean.log2());
        }
    });
    let (sum, count) = tree_sum(&logs, columns, 0..rows, 0..columns);
    if count == 0 { 1.0 } else { MIDDLE_GREY / (sum / count as f32).exp2() }
}

/// Mean luminance of a rectangle. Eight sums, one for each column counted by 8, are added at the end.
#[inline(always)]
fn luminance<L: Lanes>(l: L, picture: &Image, ys: std::ops::Range<usize>, xs: std::ops::Range<usize>) -> f32 {
    let count = (ys.len() * xs.len()) as f32;
    let clean = |x| l.min(l.max(x, l.splat(0.0)), l.splat(f32::MAX));
    let mut sums = l.splat(0.0);
    for y in ys {
        for x in xs.clone().step_by(8) {
            /* What lies outside is black and adds nothing. */
            let mut colors = [[0.0; 8]; 3];
            for lane in 0..(xs.end - x).min(8) {
                let pixel = picture.pixel(x + lane, y);
                for channel in 0..3 {
                    colors[channel][lane] = pixel[channel];
                }
            }
            let [r, g, b] = colors.map(|c| clean(l.load(&c)));
            let sum = l.mul(l.splat(0.715160012), g);
            let sum = l.mul_add(l.splat(0.212670997), r, sum);
            let sum = l.mul_add(l.splat(0.0721689984), b, sum);
            sums = l.add(sums, sum);
        }
    }
    let mut s = [0.0; 8];
    l.store(sums, &mut s);
    (((s[0] + s[1]) + (s[2] + s[3])) + ((s[4] + s[5]) + (s[6] + s[7]))) / count
}

/// Sum and number of the logarithms, added in the order of the library: the longer side is halved until one square is left.
fn tree_sum(
    logs: &[Option<f32>],
    columns: usize,
    ys: std::ops::Range<usize>,
    xs: std::ops::Range<usize>,
) -> (f32, usize) {
    if ys.len() <= 1 && xs.len() <= 1 {
        return logs[ys.start * columns + xs.start].map_or((0.0, 0), |log| (0.0 + log, 1));
    }
    let (left, right) = if ys.len() < xs.len() {
        let middle = xs.start + xs.len() / 2;
        (
            tree_sum(logs, columns, ys.clone(), xs.start..middle),
            tree_sum(logs, columns, ys, middle..xs.end),
        )
    } else {
        let middle = ys.start + ys.len() / 2;
        (
            tree_sum(logs, columns, ys.start..middle, xs.clone()),
            tree_sum(logs, columns, middle..ys.end, xs),
        )
    };
    (left.0 + right.0, left.1 + right.1)
}
