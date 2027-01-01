//! The rules for shaking and falling held against published experiments, on boards that are worked out the same way as those of people.

use super::plate::{Hold, Plate, Stuff, Weight};
use super::rules::{Grip, SINE, WITH_LEAD, WITHOUT_LEAD, falls, swings};
use super::shake::{Shake, each, hardest, hit, swing};

const FR4: Stuff = Stuff { thick: 1.6, young: 19.0, poisson: 0.3, dense: 1950.0 };

/// The most in any direction below an area.
fn most(p: &Plate, at: [f64; 2], half: [f64; 2], f: impl Fn(&[f64]) -> f64) -> f64 {
    let turns = || (0..8).map(|k| f64::from(k) * std::f64::consts::PI / 8.0);
    p.below(at, half).into_iter().flat_map(|c| turns().map(move |a| (c, a))).map(|(c, a)| f(&each(p, c, a))).fold(0.0, f64::max)
}

fn corners(x: f64, y: f64) -> [[f64; 2]; 4] {
    [[-x, -y], [x, -y], [-x, y], [x, y]]
}

fn screws(at: &[[f64; 2]], radius: f64) -> Vec<Hold> {
    at.iter().map(|&at| Hold::Screw { at, radius }).collect()
}

/// The board of JESD22-B111 with parts of some grams on these places.
fn jedec(thick: f64, more: &[[f64; 2]], grams: f64, places: &[[f64; 2]]) -> Plate {
    let at: Vec<[f64; 2]> = corners(52.5, 35.5).into_iter().chain(more.iter().copied()).collect();
    let weights: Vec<Weight> = places.iter().map(|&at| Weight { at, half: [5.0; 2], grams }).collect();
    Plate::new([[-66.0, -38.5], [66.0, 38.5]], |_| true, Stuff { thick, ..FR4 }, &screws(&at, 3.0), &weights, 14).unwrap()
}

fn fifteen() -> Vec<[f64; 2]> {
    (0..15).map(|i| [f64::from(i % 5 - 2) * 22.0, f64::from(i / 5 - 1) * 20.0]).collect()
}

#[test]
fn a_board_swings_as_often_as_measured() {
    // Zhou, InterPACK 2009: 230 Hz and about 650 Hz. Muthuram, 0.8 mm with seven circuits: 188.5 Hz.
    let p = jedec(1.0, &[], 0.15, &fifteen());
    assert!((p.modes[0].hertz / 230.0 - 1.0).abs() < 0.1, "{}", p.modes[0].hertz);
    let p = jedec(0.8, &[], 0.55, &SEVEN);
    assert!((p.modes[0].hertz / 188.5 - 1.0).abs() < 0.2, "{}", p.modes[0].hertz);
    // JG-PP, 65 to 72 Hz.
    assert!((60.0..75.0).contains(&jgpp().modes[0].hertz), "{}", jgpp().modes[0].hertz);
}

const SEVEN: [[f64; 2]; 7] = [[0.0, 0.0], [44.0, 0.0], [-44.0, 0.0], [22.0, 20.0], [-22.0, 20.0], [22.0, -20.0], [-22.0, -20.0]];

/// The test board of JG-PP, 324 by 228 by 2.28 mm, whose short edges are held by card guides.
fn jgpp() -> Plate {
    let stuff = Stuff { thick: 2.28, young: 17.7, poisson: 0.39, dense: 2200.0 };
    let edge = |x: f64| Hold::Clamped { from: [x, -114.0], to: [x, 114.0] };
    Plate::new([[-162.0, -114.0], [162.0, 114.0]], |_| true, stuff, &[edge(-162.0), edge(162.0)], &[], 10).unwrap()
}

/// How much of its life such a joint loses in the steps of the test at JG-PP, in `minutes` of it.
fn steps(p: &Plate, solder: super::rules::Solder, factor: f64, minutes: f64) -> f64 {
    let mut left = minutes;
    [10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 28.0_f64].into_iter().map(|g| {
        let now = left.min(60.0);
        left -= now;
        let shake = Shake::Random(vec![(50.0, 0.07 * (g / 10.0).powi(2)), (1000.0, 0.07 * (g / 10.0).powi(2))]);
        let stretch = most(p, [0.0; 2], [13.5; 2], |e| swing(&p.modes, e, &shake, &|_| 16.7).stretch) * factor;
        now * 60.0 * p.modes[0].hertz / swings(solder, Grip::Balls, stretch, 2.28, 27.0)
    }).sum()
}

/// How many minutes until half of them are cracked.
fn minutes(p: &Plate, solder: super::rules::Solder, factor: f64) -> f64 {
    (1..=420).map(f64::from).find(|&m| steps(p, solder, factor, m) >= 1.0).unwrap_or(f64::INFINITY)
}

#[test]
fn shaking_as_published() {
    let mut all: Vec<(String, f64, f64)> = Vec::new();
    // Y. Zhou, University of Maryland 2008, chapter with the board of JG-PP: how much each place is stretched, and when
    // it failed. Those at less than 0.35 are left out: there, other ways to swing count, and their places aren't told.
    let p = jgpp();
    for (name, factor, told) in [("U55", 1.03, 27.0), ("U4", 1.0, 27.0), ("U43", 0.88, 20.0), ("U6", 0.70, 105.0)] {
        all.push((format!("JG-PP {name}, 27 mm"), minutes(&p, WITHOUT_LEAD, factor), told));
    }
    let lead = [("U55", 1.03, 140.0), ("U4", 1.0, 65.0), ("U5", 0.99, 80.0), ("U43", 0.88, 70.0), ("U6", 0.70, 230.0), ("U44", 0.69, 200.0), ("U21", 0.65, 300.0)];
    for (name, factor, told) in lead {
        all.push((format!("JG-PP {name}, with lead"), minutes(&p, WITH_LEAD, factor), told));
    }
    // V. Muthuram and others, Journal of Electronic Testing 40 (2024): 12 mm on 0.8 mm, 0.01 g²/Hz, damping 1.27 %.
    let p = jedec(0.8, &[], 0.55, &SEVEN);
    let s = most(&p, [0.0; 2], [6.0; 2], |e| swing(&p.modes, e, &Shake::Random(vec![(100.0, 0.01), (1000.0, 0.01)]), &|_| 39.4).stretch);
    all.push(("Muthuram, 12 mm on 0.8 mm".into(), swings(WITHOUT_LEAD, Grip::Balls, s, 0.8, 12.0) / 188.5 / 60.0, 42.83));
    // Chalmers 2023: 17 mm on 1.6 mm. They tell the stretch below a corner, which the circuit itself makes 1.65 times less
    // than it is without it: the same board worked out here against their gauges.
    for n in [1e5_f64, 1e6] {
        let random = (398.0 - 35.7 * n.log10()) * 1e-6 * 1.65;
        all.push((format!("Chalmers, random, {n:.0e}"), swings(WITHOUT_LEAD, Grip::Balls, random, 1.6, 17.0), n));
        let sine = (622.0 - 53.9 * n.log10()) * 1e-6 * 1.65 * SINE;
        all.push((format!("Chalmers, sine, {n:.0e}"), swings(WITHOUT_LEAD, Grip::Balls, sine, 1.6, 17.0), n));
    }
    // Y. Zhou: resistors on 1.5 mm that is clamped at two edges, 168 Hz. The stretch was measured with a sine and is worked
    // out from that for the random shake.
    let held = |x: f64| Hold::Clamped { from: [x, -50.0], to: [x, 50.0] };
    let p = Plate::new([[-77.0, -50.0], [77.0, 50.0]], |_| true, Stuff { thick: 1.5, young: 17.7, ..FR4 }, &[held(-77.0), held(77.0)], &[], 6).unwrap();
    let s = most(&p, [0.0; 2], [3.0, 2.0], |e| swing(&p.modes, e, &Shake::Random(vec![(10.0, 0.1), (500.0, 0.1)]), &|_| 16.0).stretch);
    let s = s * (p.modes[0].hertz / 168.0).powf(1.5);
    all.push(("Zhou 2512, random, minutes".into(), swings(WITHOUT_LEAD, Grip::Ends, s, 1.5, 6.3) / 168.0 / 60.0, 55.0));
    all.push(("Zhou 2512, with lead, random".into(), swings(WITH_LEAD, Grip::Ends, s, 1.5, 6.3) / 168.0 / 60.0, 310.0));
    for (name, long, micro, told) in [("2512", 6.3, 600.0, 1.37e7), ("2512", 6.3, 700.0, 2.22e6), ("1210", 3.2, 600.0, 5.73e7), ("1210", 3.2, 750.0, 8.07e6)] {
        all.push((format!("Zhou {name}, sine, {micro}"), swings(WITHOUT_LEAD, Grip::Ends, micro * 1e-6 * SINE, 1.5, long), told));
    }
    report(&all, 15, 2);
}

/// Prints how each comes out, and wants so many within a factor of two and not more than so many too long.
fn report(all: &[(String, f64, f64)], good: usize, long: usize) {
    for (what, n, told) in all {
        println!("{what:34} {n:10.4e} told {told:10.4e}  {:6.2}", n / told);
    }
    let ratio = |a: &&(String, f64, f64)| a.1 / a.2;
    let near = all.iter().filter(|a| (0.5..=2.0).contains(&ratio(a))).count();
    let over = all.iter().filter(|a| ratio(a) > 2.0).count();
    println!("{near} of {} within a factor of two, {over} too long", all.len());
    assert!(near >= good && over <= long);
}

#[test]
fn falls_as_published() {
    let mut all: Vec<(String, f64, f64)> = Vec::new();
    // F. Kraemer and others, EuroSimE 2010: 1500 g for 0.5 ms, N63.
    let six = jedec(1.0, &[[0.0, 35.5], [0.0, -35.5]], 0.15, &fifteen());
    let four = jedec(1.0, &[], 0.15, &fifteen());
    let of = |p: &Plate, x: f64, long: f64| {
        let moved = hit(&p.modes, 1500.0, 0.5, &|_| 7.0);
        let s = most(p, [x, 0.0], [5.0; 2], |e| hardest(&p.modes, e, &moved));
        falls(Grip::Balls, s, 1.0, long) / 0.9
    };
    let told = [
        ("VFBGA-60", 10.0, [Some(89.7), Some(141.4), Some(290.6), None]),
        ("VFBGA-90", 12.5, [Some(43.1), Some(58.4), Some(93.9), Some(69.5)]),
        ("TFBGA-60", 10.5, [Some(67.6), Some(112.8), Some(161.2), None]),
    ];
    for (name, long, told) in told {
        for (place, x, told) in [(8, 0.0, told[0]), (9, 22.0, told[1]), (7, -22.0, told[2]), (10, 44.0, told[3])] {
            let Some(told) = told else { continue };
            all.push((format!("{name}, 6 screws, place {place}"), of(&six, x, long), told));
        }
    }
    all.push(("TFBGA-60, 4 screws, place 8".into(), of(&four, 0.0, 10.5), 520.0));
    // University of Maryland: 17 mm on 1.65 mm, in the middle, with the most stretch that was measured.
    for (micro, told) in [(2700.0, 2.0), (2500.0, 5.0), (2460.0, 11.0), (2300.0, 3.0)] {
        all.push((format!("Maryland, 17 mm, {micro}"), falls(Grip::Balls, micro * 1e-6, 1.65, 17.0), told));
    }
    report(&all, 11, 1);
}

/// Calculations with solid elements of the same board, which were held against strain gauges (X. Fan, A. Ranouta, IEEE
/// Trans. CPMT 2, 2012, <https://doi.org/10.1109/TCPMT.2012.2204884>, figures 8 and 9). The board is stretched by 5,000
/// millionths 4 mm from a screw both ways, and by 3,100 beside the part in the middle. The stress of the corner part
/// falls by 37 % when the screw is 7 instead of 5 mm away, and farther out the one in the middle becomes the weaker one.
/// Nearer than 3 mm nothing was found to hold it against.
#[test]
fn beside_a_screw_the_board_is_stretched_as_much_as_elsewhere_calculated() {
    let p = jedec(1.0, &[], 0.15, &fifteen());
    let moved = hit(&p.modes, 1500.0, 0.5, &|_| 7.0);
    let corner = |away: f64| most(&p, [52.5 - away, 35.5 - away], [0.3; 2], |e| hardest(&p.modes, e, &moved));
    let middle = most(&p, [0.0; 2], [4.0; 2], |e| hardest(&p.modes, e, &moved));
    println!("{} {} {} {middle}", corner(4.0), corner(5.0), corner(7.0));
    assert!((corner(4.0) / 0.0050 - 1.0).abs() < 0.15 && (middle / 0.0031 - 1.0).abs() < 0.25, "{} {middle}", corner(4.0));
    assert!((0.2..0.4).contains(&(1.0 - corner(7.0) / corner(5.0))));
    assert!(corner(5.0) > middle && corner(12.0) < middle);
}
