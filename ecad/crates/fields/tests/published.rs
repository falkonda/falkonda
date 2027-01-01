//! Coils that others built and measured, against ours. `cargo test -p ecad-fields --test published -- --nocapture`
//! shows all of them, also those we don't meet. Only figures are taken over, never pictures or text.
use ecad_fields::{Outline, Turn, Turns};
use std::f64::consts::PI;

struct Built {
    name: String,
    coil: Turns,
    /// Frequency and measured value, in µH and in ohm.
    henries: Option<(f64, f64)>,
    ohms: Option<(f64, f64)>,
}

/// Turns from the outside inwards on each of the heights. `inner` is none for a round coil with the same gap everywhere.
fn winding(round: bool, outer: [f64; 2], pitch: f64, width: f64, thickness: f64, turns: usize, heights: &[f64]) -> Turns {
    let all = heights.iter().flat_map(|&height| {
        (0..turns).map(move |k| {
            let [a, b] = outer.map(|d| 0.5 * (d - width) - k as f64 * pitch);
            let outline = if round { Outline::Ring(a) } else { Outline::Sides(vec![[a, -b], [a, b], [-a, b], [-a, -b]]) };
            Turn { outline, height, width, thickness, part: 1.0 }
        })
    });
    Turns { turns: all.collect(), ..Turns::default() }
}

fn built() -> Vec<Built> {
    let mut all = Vec::new();
    let mut add = |name: String, coil: Turns, henries: Option<(f64, f64)>, ohms: Option<(f64, f64)>| all.push(Built { name, coil, henries, ohms });
    // PMC9611510: seven round ones of 200 mm with wide gaps, at 2 MHz.
    for (i, (oz, turns, part, wide, r, l)) in [(2., 5, 0.16, 30., 0.344, 6.92), (2., 10, 0.08, 30., 1.591, 27.761), (2., 5, 0.09, 30., 0.584, 7.354), (2., 10, 0.04, 30., 2.286, 28.348), (4., 5, 0.16, 10., 0.751, 11.275), (4., 10, 0.07, 10., 3.067, 45.34), (4., 10, 0.07, 30., 1.096, 27.7)].into_iter().enumerate() {
        let w = part * wide;
        let coil = winding(true, [200.0; 2], (wide - w) / (turns as f64 - 1.0), w, 0.035 * oz, turns, &[0.0]);
        add(format!("loose {}", i + 1), coil, Some((2e6, l)), Some((2e6, r)));
    }
    // PMC13796052: pitch 1 mm, track 0.5 mm; the ohms of T1 and T4 at no frequency (T4 at the floor of the meter).
    for (name, turns, from, l, r) in [("T1", 10, 8.0, 2.9, Some(0.755)), ("T2", 8, 8.0, 1.9, None), ("T3", 6, 8.0, 1.09, None), ("T4", 3, 8.4, 0.34, Some(0.11))] {
        let coil = winding(true, [2.0 * (from + turns as f64 - 1.0) + 0.5; 2], 1.0, 0.5, 0.035, turns, &[0.0]);
        add(name.into(), coil, Some((1e6, l)), r.map(|r| (1e2, r)));
    }
    // PMC9101558: a square of 15.6 mm and 6.5 turns.
    let mut coil = winding(false, [15.6; 2], 0.8, 0.4, 0.017, 7, &[0.0]);
    coil.turns[6].part = 0.5;
    add("square 15.6".into(), coil, Some((1e6, 0.562)), Some((1e6, 0.6)));
    // Electronics 15 (2026) 1451: two layers, 35 + 25 µm copper. How the clearance lies is not said.
    for (name, turns, width, inner, l, dc) in [("26 mm, 10 + 10", 10, 1.0, 2.1, 2.8647, 0.2632), ("26 mm, 5 + 5", 5, 2.0, 2.0, 0.56198, 0.0612)] {
        let coil = winding(true, [26.0; 2], (0.5 * (26.0 - inner) - width) / (turns as f64 - 1.0), width, 0.06, turns, &[0.0, 1.55]);
        add(name.into(), coil, Some((2e6, l)), Some((1e2, dc)));
    }
    // arXiv 2507.12082, table III: windings of transformers, without a core.
    for (i, (outer, inner, w, far, turns, layers, l)) in [
        ([100., 100.], 44., 4., 1.6, 5, 2, 9.38), ([100., 100.], 42., 5., 1.6, 5, 4, 33.51), ([100., 100.], 42., 5., 1.6, 5, 2, 8.91),
        ([100., 100.], 42., 5., 3.2, 5, 2, 8.53), ([100., 163.], 31., 3., 0., 10, 1, 13.48), ([210., 294.], 101., 5., 1.5, 10, 2, 120.8),
        ([120., 160.], 33., 5., 0., 8, 1, 8.26), ([120., 160.], 33., 5., 1.6, 8, 2, 30.87), ([120., 160.], 33., 5., 1.6, 8, 3, 66.4),
        ([100., 165.], 38.2, 3., 0.45, 10, 4, 222.57),
    ].into_iter().enumerate() {
        let heights: Vec<f64> = (0..layers).map(|n| n as f64 * far).collect();
        let coil = winding(false, outer, (0.5 * (outer[0] - inner) - w) / (turns as f64 - 1.0), w, 0.035, turns, &heights);
        add(format!("rectangle {}", i + 1), coil, Some((1e5, l)), None);
    }
    // Electronics 13 (2024) 426, table 12. Left out: its two layers in series (20.85 µH). They would need a coupling above 1.
    add("pad of 90 mm".into(), winding(true, [90.0; 2], 3.0, 2.8, 0.07, 8, &[0.0]), Some((1e5, 5.25)), Some((1e5, 0.189)));
    // Electronics 11 (2022) 923, table 1. The ohms are three times those of 70 µm copper, ours and by hand.
    add("56 mm, 7 + 7".into(), winding(false, [56.0; 2], 3.175, 3.0, 0.07, 7, &[0.0, 0.27]), Some((1e3, 6.97)), Some((1e3, 0.37)));
    add("59 mm, 7 + 7".into(), winding(true, [59.0; 2], 3.175, 3.0, 0.07, 7, &[0.0, 0.27]), Some((1e3, 6.51)), Some((1e3, 0.34)));
    // Micromachines 14 (2023) 1221, squares at 13.56 MHz.
    add("implant, outside".into(), winding(false, [40.0; 2], 1.45, 1.3, 0.035, 8, &[0.0]), Some((13.56e6, 2.49)), Some((13.56e6, 1.80)));
    add("implant, inside".into(), winding(false, [10.0; 2], 0.45, 0.3, 0.035, 5, &[0.0]), Some((13.56e6, 0.33)), Some((13.56e6, 0.399)));
    // Energies 14 (2021) 5113, 6 mm across, at 6.78 MHz; tracks came out 0.13 mm wide.
    for (name, heights, l, r) in [("6 mm, 4 + 4", &[0.0, 0.67][..], 0.30731, 0.44429), ("6 mm, 4 x 4", &[0.0, 0.67, 3.04, 3.71][..], 0.69506, 0.91988)] {
        add(name.into(), winding(true, [5.98; 2], 0.3, 0.13, 0.07, 4, heights), Some((6.78e6, l)), Some((6.78e6, r)));
    }
    // Processes 12 (2024) 2148, tables 2 and 3, at 100 kHz. The paper doesn't say how large they are: 49.0 mm is what the
    // inductance of A0 says, the other ten and all ohms follow from it.
    for (name, layers, turns, w, s, l, r) in [
        ("A0", 2, 10, 0.8, 0.2, 21.065, 1.53), ("B1", 1, 10, 0.8, 0.2, 5.81, 0.734), ("B2", 3, 10, 0.8, 0.2, 47.07, 2.891), ("C1", 2, 12, 0.8, 0.2, 25.87, 1.677),
        ("C2", 2, 8, 0.8, 0.2, 16.055, 1.231), ("D1", 2, 10, 0.9, 0.2, 19.63, 1.287), ("D2", 2, 10, 0.7, 0.2, 22.895, 1.697), ("E1", 2, 10, 0.8, 0.1, 22.684, 1.514),
        ("E2", 2, 10, 0.8, 0.3, 19.686, 1.509), ("F1", 2, 10, 0.9, 0.1, 21.473, 1.354), ("F2", 2, 10, 0.7, 0.3, 21.349, 1.664),
    ] {
        let heights: &[f64] = [&[0.0][..], &[0.0, 1.0], &[0.0, 0.5, 1.0]][layers - 1];
        add(format!("49 mm, {name}"), winding(true, [49.0; 2], w + s, w, 0.035, turns, heights), Some((1e5, l)), Some((1e5, r)));
    }
    all
}

#[test]
fn coils_that_were_built_and_measured() {
    let (mut henries, mut with, mut both) = (0, 0, Vec::new());
    for b in built() {
        let l = b.henries.map(|(hertz, l)| b.coil.in_series(hertz).im / (2.0 * PI * hertz) * 1e6 / l - 1.0);
        let r = b.ohms.map(|(hertz, r)| b.coil.in_series(hertz).re / r - 1.0);
        let text = |v: Option<f64>| v.map_or("     -".into(), |v| format!("{:+5.1} %", v * 100.0));
        println!("{:<18} {}  {}", b.name, text(l), text(r));
        with += usize::from(l.is_some());
        let good = l.is_some_and(|l| l.abs() < 0.05);
        henries += usize::from(good);
        if good && r.is_some_and(|r| r.abs() < 0.1) {
            both.push(b.name);
        }
    }
    println!("{henries} of {with} within 5 % in inductance, {} also within 10 % in resistance", both.len());
    assert!(henries >= 33 && both.len() >= 12, "{henries} {both:?}");
}

/// PMC13796052: the same four spirals facing each other, 10 mm apart.
#[test]
fn pairs_that_were_built_and_measured() {
    let coil = |turns: usize, from: f64, height: f64| winding(true, [2.0 * (from + turns as f64 - 1.0) + 0.5; 2], 1.0, 0.5, 0.035, turns, &[height]);
    let t = [(10, 8.0), (8, 8.0), (6, 8.0), (3, 8.4)];
    let mut good = 0;
    for (a, b, nano) in [(0, 0, 730.0), (0, 1, 557.5), (1, 1, 402.5), (0, 2, 343.75), (1, 2, 285.0), (2, 2, 197.5), (0, 3, 182.08), (3, 3, 38.75)] {
        let (mut both, other) = (coil(t[a].0, t[a].1, 0.0), coil(t[b].0, t[b].1, 10.0));
        let n = both.turns.len();
        both.turns.extend(other.turns);
        let z = both.impedance(1e6);
        let m = z[..n].iter().flat_map(|row| &row[n..]).map(|v| v.im).sum::<f64>() / (2.0 * PI * 1e6) * 1e9;
        println!("T{}, T{}  {nano:6.1} nH measured, {m:6.1} ours, {:+5.1} %", a + 1, b + 1, (m / nano - 1.0) * 100.0);
        good += usize::from((m / nano - 1.0).abs() < 0.07);
    }
    assert!(good >= 6, "{good} of 8");
}
