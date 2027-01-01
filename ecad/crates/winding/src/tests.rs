use super::*;

pub fn coil(form: Form, turns: usize, layers: usize, inside: bool) -> Coil {
    let stack = Stack::usual(if layers < 2 { 2 } else { layers.next_multiple_of(2) });
    let bridge = (layers % 2 == 1).then_some(layers);
    Coil { form, turns, width: 0.3, gap: 0.2, layers: (0..layers).collect(), bridge, inside, hole: [0.6, 0.3], stack, sheet: None }
}

fn forms() -> Vec<(&'static str, Form)> {
    // The edge of a board with cut corners, and one with a step.
    let edge = vec![[-20.0, -12.0], [20.0, -12.0], [25.0, -7.0], [25.0, 12.0], [-25.0, 12.0], [-25.0, -7.0]];
    let step = vec![[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [20.0, 30.0], [20.0, 18.0], [0.0, 18.0]];
    vec![("round", Form::Round(20.0)), ("square", Form::rectangle([20.0, 20.0])), ("long", Form::rectangle([50.0, 30.0])), ("edge", Form::Sides(edge)), ("step", Form::Sides(step))]
}

#[test]
fn turns_keep_their_gap_and_stay_in_their_outline() {
    for (name, form) in forms() {
        for layers in 1..=6 {
            for inside in [false, true] {
                for hole in [[0.6, 0.3], [0.25, 0.1]] {
                    let c = Coil { hole, ..coil(form.clone(), 6, layers, inside) };
                    let d = draw(&c).unwrap_or_else(|| panic!("{name} {layers} {inside}"));
                    let size = d.size();
                    let said = form.size();
                    println!("{name} {layers} {inside} {hole:?}: {:.3} {size:.2?}", d.closest());
                    assert!(d.closest() > c.gap - 2e-3, "{name} {layers} {inside} {hole:?}: {}", d.closest());
                    assert!((0..2).all(|i| size[i] < said[i] + 1e-6), "{name} {layers} {inside}: {size:?} {said:?}");
                    assert_eq!(d.holes.iter().filter_map(|h| h.pad).collect::<Vec<_>>(), [1, 2]);
                }
            }
        }
    }
}

#[test]
fn the_current_goes_from_pad_to_pad_and_always_the_same_way_around() {
    for (name, form) in forms() {
        for layers in 1..=4 {
            let c = coil(form.clone(), 5, layers, layers == 2);
            let d = draw(&c).unwrap();
            // Follow the pieces from the first pad, changing layers at holes.
            let (mut at, mut left, mut on) = (d.holes[0].at, d.pieces.clone(), None);
            let near = |a: [f64; 2], b: [f64; 2]| crate::draw::far(a, b) < 1e-6;
            let mut around = 0.0;
            let middle = match name { "step" => [30.0, 9.0], _ => [0.0; 2] };
            while let Some(i) = left.iter().position(|p| p.ends().iter().any(|e| near(*e, at)) && (on == Some(p.layer()) || d.holes.iter().any(|h| near(h.at, at)))) {
                let p = left.swap_remove(i);
                on = Some(p.layer());
                let mut points = p.points();
                if crate::draw::far(points[0], at) > 1e-6 {
                    points.reverse();
                }
                for s in points.windows(2) {
                    let [a, b] = [0, 1].map(|k| [s[k][0] - middle[0], s[k][1] - middle[1]]);
                    around += (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]);
                }
                at = *points.last().unwrap();
            }
            assert!(left.is_empty(), "{name} {layers}: {} pieces hang loose", left.len());
            let pad = d.holes.iter().find(|h| h.pad == Some(2)).unwrap();
            assert!(crate::draw::far(at, pad.at) < 1e-6, "{name} {layers}");
            let turns = around / (2.0 * std::f64::consts::PI);
            assert!((turns - c.all_turns() as f64).abs() < 0.35, "{name} {layers}: {turns}");
        }
    }
}

#[test]
fn values_of_a_usual_coil() {
    for (name, form) in forms() {
        for layers in [1, 2, 4] {
            let c = coil(form.clone(), 8, layers, false);
            let start = std::time::Instant::now();
            let v = c.values(Work { amps: 0.3, ..Work::default() }).unwrap();
            println!("{name} {layers}: {:.3} uH (guess {:.3}), {:.2} ohm, Q {:.1}, {:.1} MHz, {:.0} K, {:?}", v.henries * 1e6, guess(&c).unwrap() * 1e6, v.ohms, v.quality, v.resonance / 1e6, v.warmer, start.elapsed());
        }
    }
}

#[test]
fn quick_values_are_close() {
    for hertz in [1e5, 2e6, 13.56e6] {
        for (turns, layers, width) in [(6, 1, 0.8), (10, 2, 0.3), (20, 2, 0.15)] {
            let c = Coil { width, ..coil(Form::Round(30.0), turns, layers, false) };
            let work = Work { hertz, ..Work::default() };
            let now = std::time::Instant::now();
            let quick = c.quick_values(work).unwrap();
            let (first, now) = (now.elapsed(), std::time::Instant::now());
            let fine = c.values(work).unwrap();
            let off = [quick.henries / fine.henries - 1.0, quick.ohms_there / fine.ohms_there - 1.0];
            println!("{hertz:e} {turns} x {layers}: {:+.2} % {:+.1} %, {first:?} {:?}", off[0] * 100.0, off[1] * 100.0, now.elapsed());
            assert!(off[0].abs() < 0.01 && off[1].abs() < 0.08);
        }
    }
}
