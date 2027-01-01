//! Coils that others built and measured.
use ecad_fields::{Outline, Turn, Turns};
use std::f64::consts::PI;
use std::time::Instant;

fn round(radii: impl Iterator<Item = f64>, width: f64, thickness: f64) -> Turns {
    let turn = |r| Turn { outline: Outline::Ring(r), height: 0.0, width, thickness, part: 1.0 };
    Turns { turns: radii.map(turn).collect(), ..Turns::default() }
}

fn say(name: &str, c: &Turns, hertz: f64, henries: Option<f64>, ohms: Option<f64>) {
    let start = Instant::now();
    let z = c.in_series(hertz);
    let h = z.im / (2.0 * PI * hertz);
    let off = |v: f64, m: Option<f64>| m.map_or(String::from("-"), |m| format!("{:+.1} %", (v / m - 1.0) * 100.0));
    println!("{name} at {:.3} MHz: {:.4} uH {}, {:.4} ohm {}, {:?}", hertz / 1e6, h * 1e6, off(h * 1e6, henries), z.re, off(z.re, ohms), start.elapsed());
}

fn main() {
    for (i, (oz, turns, part, wide, r, l)) in [(2., 5, 0.16, 30., 0.344, 6.92), (2., 10, 0.08, 30., 1.591, 27.761), (2., 5, 0.09, 30., 0.584, 7.354), (2., 10, 0.04, 30., 2.286, 28.348), (4., 5, 0.16, 10., 0.751, 11.275), (4., 10, 0.07, 10., 3.067, 45.34), (4., 10, 0.07, 30., 1.096, 27.7)].into_iter().enumerate() {
        let w = part * wide;
        let pitch = (wide - w) / (turns as f64 - 1.0);
        let c = round((0..turns).map(|k| 100.0 - 0.5 * w - k as f64 * pitch), w, 0.035 * oz);
        say(&format!("Q{}", i + 1), &c, 2e6, Some(l), Some(r));
    }
    let t = |n: usize, r: f64| round((0..n).map(move |k| r + k as f64), 0.5, 0.035);
    for (name, c, l) in [("T1", t(10, 8.0), 2.9), ("T2", t(8, 8.0), 1.9), ("T3", t(6, 8.0), 1.09), ("T4", t(3, 8.4), 0.34)] {
        say(name, &c, 1e6, Some(l), None);
    }
    for (name, c, all) in [("T1", t(10, 8.0), [0.755, 2.38, 3.445, 4.955]), ("T4", t(3, 8.4), [0.11, 0.49, 0.71, 1.03])] {
        for (f, r) in [1e2, 6.78e6, 13.56e6, 27.12e6].into_iter().zip(all) {
            say(name, &c, f, None, Some(r));
        }
    }
    for f in [1e5, 1e6, 13.56e6] {
        say("primary", &round((0..22).map(|k| 30.0 - 0.205 - 1.32 * k as f64), 0.41, 0.035), f, Some(13.7), Some(43.0));
        say("secondary", &round((0..5).map(|k| 10.0 - 0.15 - 0.6 * k as f64), 0.3, 0.035), f, Some(0.97), Some(5.2));
    }
    let side = |k: usize| {
        let a = 7.6 - 0.8 * k as f64;
        Turn { outline: Outline::Sides(vec![[a, -a], [a, a], [-a, a], [-a, -a]]), height: 0.0, width: 0.4, thickness: 0.017, part: if k == 6 { 0.5 } else { 1.0 } }
    };
    say("spiral", &Turns { turns: (0..7).map(side).collect(), ..Turns::default() }, 1e6, Some(0.562), Some(0.6));
}
