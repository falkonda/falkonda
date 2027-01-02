//! Several parts on one plate: next to each other, in rows, as near to the middle as they go.
use crate::notes::spot;

/// Where the front left corner of each box goes. `gap` stays free between two of them, `rim` around all. None where they do not fit.
pub fn beside(size: &[[f64; 2]], gap: f64, rim: f64, plate: [f64; 3], keep: [f64; 2]) -> Option<Vec<[f64; 2]>> {
    let mut order: Vec<usize> = (0..size.len()).collect();
    order.sort_by(|a, b| size[*b][1].total_cmp(&size[*a][1]).then(a.cmp(b)));
    let least = size.iter().map(|s| s[0]).fold(0.0, f64::max);
    let most = (plate[0] - 2.0 * rim).min(size.iter().map(|s| s[0] + gap).sum());
    if size.is_empty() || least > plate[0] - 2.0 * rim + 1e-9 { return None; }
    (0..=60).filter_map(|k| {
        let wide = least + (most.max(least) - least) * f64::from(k) / 60.0 + 1e-9;
        let mut out = vec![[0.0; 2]; size.len()];
        let (mut x, mut y, mut deep, mut all) = (0.0, 0.0, 0.0f64, [0.0f64; 2]);
        for i in &order {
            let s = size[*i];
            if x > 0.0 && x + s[0] > wide { (x, y, deep) = (0.0, y + deep + gap, 0.0); }
            out[*i] = [x, y];
            (all, deep) = ([all[0].max(x + s[0]), all[1].max(y + s[1])], deep.max(s[1]));
            x += s[0] + gap;
        }
        let at = spot(all, rim, plate, keep)?;
        out.iter_mut().for_each(|o| for k in 0..2 { o[k] += at[k]; });
        Some((all[0].max(all[1]), out))
    }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|v| v.1)
}
/// So many of these fit, at most a hundred.
pub fn most(size: &[[f64; 2]], gap: f64, rim: f64, plate: [f64; 3], keep: [f64; 2]) -> usize {
    (1..=100).take_while(|n| beside(&size.repeat(*n), gap, rim, plate, keep).is_some()).last().unwrap_or(0)
}

#[test]
fn rows_on_a_plate() {
    let p = [250.0, 210.0, 220.0];
    let l = beside(&[[60.0, 40.0], [20.0, 10.0], [60.0, 40.0], [30.0, 30.0]], 5.0, 2.0, p, [0.0; 2]).unwrap();
    let s = [[60.0, 40.0], [20.0, 10.0], [60.0, 40.0], [30.0, 30.0]];
    for i in 0..4 { for j in 0..i { assert!((0..2).any(|k| l[i][k] >= l[j][k] + s[j][k] + 4.999 || l[j][k] >= l[i][k] + s[i][k] + 4.999), "{i} and {j} touch: {l:?}"); } }
    assert!(l.iter().zip(&s).all(|(a, b)| (0..2).all(|k| a[k] >= 2.0 && a[k] + b[k] <= p[k] - 2.0)));
    assert_eq!(most(&[[100.0, 100.0]], 5.0, 1.0, p, [0.0; 2]), 4);
    assert!(beside(&[[251.0, 10.0]], 5.0, 0.0, p, [0.0; 2]).is_none() && most(&[[251.0, 10.0]], 5.0, 0.0, p, [0.0; 2]) == 0);
}
