//! Whether each cable of a product has room in the case: before its plugs, where it has to bend, on its way from one
//! board to the other, and for all of its length.
//!
//! The way is looked for in the free air of the [`Grid`], as thick as the cable is, and then drawn straight wherever
//! nothing is between.

use crate::grid::{Air, Grid};
use crate::look::{About, Finding};
use crate::meet::Level;
use crate::tree::{P, Tree, add, along, length, mul, sub, unit};
use crate::want::mm;
use ecad_product::family::{WIRES, across, family};
use ecad_product::{Whole, wires};
use ecad_together::{Mouth, Stood};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// The way of a cable.
#[derive(Clone, PartialEq, Debug)]
pub struct Run {
    /// Its number among the links of the product.
    pub link: usize,
    /// From plug to plug, in the coordinates of the case.
    pub way: Vec<P>,
    /// How long that is, in millimetres.
    pub long: f64,
    /// How thick the cable is there.
    pub thick: f64,
    /// It is too short or pulled tight, and should be this long.
    pub wants: Option<f64>,
}

/// How tightly wires may bend, by how thick they are: a bundle to its inner side three times, one wire twice. (NASA
/// Workmanship Standards, book 12, section 12.01.)
const BENDS: f64 = 3.0;
const BENDS_ONE: f64 = 2.0;
/// This much shorter than its way, a cable is pulled tight.
const TIGHT: f64 = 1.05;
/// Of the air in a case, no more than this can be filled with loose wires by somebody who also has to close the lid.
const FILLS: f64 = 0.35;
/// Wires in a heap leave as much air between them.
const HEAP: f64 = 2.0;

/// How a cable is made.
struct Cable {
    wires: usize,
    /// One wire with its plastic.
    one: f64,
    /// All of them in a round bundle, or how thick a flat cable is.
    thick: f64,
    is_flat: bool,
}

impl Cable {
    fn of(whole: &Whole, link: usize) -> Option<Cable> {
        let seen = &whole.links[link];
        let ends = seen.ends?;
        let count = seen.wires.iter().filter(|w| w.pins.iter().all(Option::is_some)).count().max(1);
        let copper = whole.product.links[link].cable()?.wire_mm2.or_else(|| wires::used(whole, link).and_then(|u| u.wire)).unwrap_or(WIRES[1].0);
        let one = across(copper);
        let is_flat = ends.iter().filter_map(|e| family(whole.part(*e)?)).any(|f| f.name.contains("ribbon") || f.name.contains("flat"));
        // Round things leave room between them. Two lie beside each other.
        let thick = match count {
            _ if is_flat => 1.0,
            1 => one,
            2 => 2.0 * one,
            n => 1.2 * one * (n as f64).sqrt(),
        };
        Some(Cable { wires: count, one, thick, is_flat })
    }
}

/// How far the plug of a cable sticks out of the one on the board, in millimetres: what usual housings do.
fn sticks(whole: &Whole, end: (usize, usize)) -> f64 {
    let name = whole.part(end).and_then(family).map_or("", |f| f.name);
    match name {
        // Housings of single wires are 14 mm long.
        "pin header" => 8.0,
        "ribbon cable 2.54 mm" => 6.0,
        "JST PH" | "JST SH" | "JST GH" | "JST ZH" | "Molex PicoBlade" => 2.0,
        "screw terminal" | "flat flexible cable" => 0.0,
        "USB" => 20.0,
        _ => 3.0,
    }
}

/// Air from the plug of a cable to what is before it, over the whole width of the plug.
fn ahead(tree: &Tree, m: &Mouth) -> f64 {
    let [u, v, out] = m.axes.map(|a| a.map(f64::from));
    let from = along(m.at.map(f64::from), out, f64::from(m.reach) + 0.3);
    let wide = m.pins.iter().fold([0.0f64; 2], |w, p| [w[0].max(f64::from(p.1[0].abs())), w[1].max(f64::from(p.1[1].abs()))]);
    let at = |i: i32, j: i32| add(from, add(mul(u, f64::from(i) * wide[0] / 2.0), mul(v, f64::from(j) * wide[1] / 2.0)));
    let far = |p: P| tree.first(p, out, 1e3).map_or(f64::INFINITY, |h| h.far + 0.3);
    (-2..=2).flat_map(|i| (-1..=1).map(move |j| (i, j))).map(|(i, j)| far(at(i, 2 * j))).fold(f64::INFINITY, f64::min)
}

/// The way of each cable whose boards are both in the case, and what is wrong with it. `tree` holds the case with all
/// boards, and `grid` cuts it up around some places in the air inside.
pub(crate) fn runs(whole: &Whole, stood: &Stood, tree: &Tree, grid: impl Fn(&[P]) -> Grid) -> (Vec<Run>, Vec<Finding>) {
    let (mut out, mut told) = (Vec::new(), Vec::new());
    struct Hung<'a> {
        link: usize,
        cable: Cable,
        mouths: &'a [Mouth; 2],
        ends: [P; 2],
        title: String,
        long: f64,
    }
    let mut all: Vec<Hung> = Vec::new();
    for (link, own) in whole.product.links.iter().enumerate() {
        let Some(is) = own.cable() else { continue };
        let title = own.title();
        let mut say = |level, title: String, help: String, at: P| told.push(Finding { about: About::Cable, level, title, help, footprint: None, at, meeting: None });
        let (Some(cable), Some(mouths)) = (Cable::of(whole, link), stood.mouths[link].as_ref()) else {
            say(Level::Note, format!("The cable {title} was not checked: only one of its plugs is in the case"), String::new(), [0.0; 3]);
            continue;
        };
        let ends = whole.links[link].ends.unwrap_or_default();
        let sticks = ends.map(|e| sticks(whole, e));
        let tips: [P; 2] = std::array::from_fn(|k| along(mouths[k].at.map(f64::from), mouths[k].axes[2].map(f64::from), f64::from(mouths[k].reach)));
        let bend = if cable.wires > 1 && !cable.is_flat { BENDS * cable.thick } else { BENDS_ONE * cable.one }.min(25.0);
        for k in 0..2 {
            let (free, end) = (ahead(tree, &mouths[k]), &own.ends[k]);
            let (needs, least) = (sticks[k] + bend + cable.thick, sticks[k] + BENDS_ONE * cable.one + cable.one);
            if free < sticks[k] {
                say(
                    Level::Wrong,
                    format!("The plug of the cable has no room at {end}: {} are free before it, and it sticks out by about {}", mm(tenth(free)), mm(sticks[k])),
                    "Turn the plug to the side, move it, or make more room there".to_owned(),
                    tips[k],
                );
            } else if free < needs {
                // Loose wires can also bend one by one, which is tighter than all of them as a bundle.
                let level = match free {
                    f if f < least => Level::Wrong,
                    f if f < (least + needs) / 2.0 => Level::Doubt,
                    _ => Level::Note,
                };
                say(
                    level,
                    format!("The cable has to bend hard at {end}: {} are free before the plug, and it wants {}", mm(tenth(free)), mm(needs.ceil())),
                    format!("Its bundle is about {} thick. Take a plug that opens to the side, or make more room before it", mm(tenth(cable.thick))),
                    tips[k],
                );
            }
        }
        let ends: [P; 2] = std::array::from_fn(|k| {
            let out = mouths[k].axes[2].map(f64::from);
            along(tips[k], out, (sticks[k] + 0.5 * cable.thick + 0.5).min(0.6 * ahead(tree, &mouths[k])))
        });
        all.push(Hung { link, cable, mouths, ends, title, long: is.length_mm });
    }
    if all.is_empty() {
        return (out, told);
    }
    let grid = grid(&all.iter().flat_map(|h| h.ends).collect::<Vec<_>>());
    let inside = grid.air.iter().filter(|a| **a == Air::Inside).count() as f64 * grid.step.powi(3);
    let mut heap = 0.0;
    for h in &all {
        let mut say = |level, title: String, help: String, at: P| told.push(Finding { about: About::Cable, level, title, help, footprint: None, at, meeting: None });
        let c = &h.cable;
        // As a bundle, and if that doesn't go, with its wires beside each other.
        let as_bundle = way(&grid, h.ends, c.thick / 2.0);
        let is_narrow = as_bundle.is_none();
        let Some(found) = as_bundle.or_else(|| way(&grid, h.ends, c.one / 2.0)) else {
            say(
                Level::Wrong,
                format!("There is no way through the case for the cable {}", h.title),
                format!("Not even one wire of {} gets from one plug to the other. Make an opening in what is between them", mm(tenth(c.one))),
                h.ends[0],
            );
            continue;
        };
        if is_narrow {
            // How thick it could be.
            let (mut low, mut high) = (c.one, c.thick);
            for _ in 0..5 {
                let half = (low + high) / 2.0;
                if way(&grid, h.ends, half / 2.0).is_some() { low = half } else { high = half }
            }
            let at = narrowest(&grid, &found);
            say(
                Level::Doubt,
                format!("The cable {} is too thick for the narrowest place on its way: about {}, and there are {}", h.title, mm(tenth(c.thick)), mm(tenth(low))),
                "Its wires have to lie beside each other there. Leave them loose, or make more room".to_owned(),
                at,
            );
        }
        let tips: [P; 2] = std::array::from_fn(|k| along(h.mouths[k].at.map(f64::from), h.mouths[k].axes[2].map(f64::from), f64::from(h.mouths[k].reach)));
        let mut points = vec![tips[0]];
        points.extend(straightened(&grid, tree, &found, if is_narrow { c.one } else { c.thick } / 2.0));
        points.push(tips[1]);
        let long: f64 = points.windows(2).map(|w| length(sub(w[1], w[0]))).sum();
        let middle = points[points.len() / 2];
        let wants = 10.0 * ((long * 1.1 + 5.0) / 10.0).ceil();
        if h.long < long {
            say(
                Level::Wrong,
                format!("The cable {} is too short: it has {}, and its shortest way through the case is {}", h.title, mm(h.long), mm(long.ceil())),
                format!("Make it {} long, or bring the plugs closer together", mm(wants)),
                middle,
            );
        } else if h.long < long * TIGHT {
            say(
                Level::Doubt,
                format!("The cable {} is pulled tight: it has {}, and its shortest way is {}", h.title, mm(h.long), mm(long.ceil())),
                format!("Make it {} long, so that the plugs can be put in before the case is closed", mm(wants)),
                middle,
            );
        } else {
            say(Level::Good, format!("The cable {} has room: its way is {} long, and it has {}", h.title, mm(long.ceil()), mm(h.long)), String::new(), middle);
        }
        heap += HEAP * c.wires as f64 * std::f64::consts::FRAC_PI_4 * c.one * c.one * h.long;
        out.push(Run { link: h.link, way: points, long, thick: c.thick, wants: (h.long < long * TIGHT).then_some(wants) });
    }
    if inside > 1.0 && heap > FILLS * inside {
        let title = format!("The cables fill {:.0} % of the free air in the case", (100.0 * heap / inside).min(999.0));
        let level = if heap > inside { Level::Wrong } else { Level::Doubt };
        told.push(Finding { about: About::Cable, level, title, help: "Make them shorter, or take thinner wires".to_owned(), footprint: None, at: all[0].ends[0], meeting: None });
    }
    (out, told)
}

fn tenth(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// The place on a way with the least air around it. Not right at its ends, where the plugs are.
fn narrowest(grid: &Grid, way: &[usize]) -> P {
    let inner = &way[way.len() / 10..way.len() - way.len() / 10];
    let least = inner.iter().min_by(|a, b| grid.free[**a].total_cmp(&grid.free[**b]));
    grid.middle(*least.unwrap_or(&way[0]))
}

/// The shortest way over cubes that have so much air around them. The ends lie before plugs, where there is less.
fn way(grid: &Grid, [from, to]: [P; 2], radius: f64) -> Option<Vec<usize>> {
    // Cubes are known to half their size.
    let least = radius.max(0.6 * grid.step) - 0.5 * grid.step;
    // Through a wide opening it could go outside and in again, where nobody wants it.
    let is_inside = [from, to].iter().all(|p| grid.air_near(*p) == Air::Inside);
    let fits = |i: usize| f64::from(grid.free[i]) > least.max(1e-3) && (!is_inside || grid.air[i] == Air::Inside);
    const NEAR: f64 = 8.0;
    let near = |p: P| -> Vec<(usize, f64)> {
        let around = (NEAR.max(2.0 * radius + 2.0) / grid.step).ceil() as i32;
        let mut out = Vec::new();
        for n in 0..(2 * around + 1).pow(3) {
            let w = 2 * around + 1;
            let d = [n % w - around, n / w % w - around, n / w / w - around].map(f64::from);
            let Some(i) = grid.at(std::array::from_fn(|k| p[k] + d[k] * grid.step)) else { continue };
            let far = length(sub(grid.middle(i), p));
            if fits(i) && far <= f64::from(around) * grid.step {
                out.push((i, far));
            }
        }
        // Only the nearest, and what is about as near.
        let first = out.iter().map(|o| o.1).fold(f64::INFINITY, f64::min);
        out.retain(|o| o.1 <= first + 1.5 * grid.step);
        out
    };
    let ends = near(to);
    if ends.is_empty() {
        return None;
    }
    let mut far = vec![f32::INFINITY; grid.free.len()];
    let mut back = vec![u32::MAX; grid.free.len()];
    let mut open: BinaryHeap<(Reverse<u64>, usize)> = BinaryHeap::new();
    // What is left at least, so that few cubes are looked at. In whole micrometres, which can be put in order.
    let key = |far: f64, i: usize| Reverse(((far + 0.999 * (length(sub(grid.middle(i), to)) - ends[0].1 - 2.0 * grid.step).max(0.0)) * 1e3) as u64);
    for (i, d) in near(from) {
        far[i] = d as f32;
        open.push((key(d, i), i));
    }
    let [w, h, d] = grid.count;
    while let Some((k, i)) = open.pop() {
        let own = f64::from(far[i]);
        if key(own, i).0 < k.0 {
            continue;
        }
        if ends.iter().any(|e| e.0 == i) {
            let mut out = vec![i];
            let mut at = i;
            while back[at] != u32::MAX {
                at = back[at] as usize;
                out.push(at);
            }
            out.reverse();
            return Some(out);
        }
        let at = [i % w, i / w % h, i / w / h];
        for n in (0..27).filter(|n| *n != 13) {
            let step = [n % 3, n / 3 % 3, n / 9];
            let next = [at[0] + step[0], at[1] + step[1], at[2] + step[2]];
            if (0..3).any(|k| next[k] == 0 || next[k] > [w, h, d][k]) {
                continue;
            }
            let j = grid.index(next.map(|v| v - 1));
            if !fits(j) {
                continue;
            }
            let long = own + grid.step * (step.iter().filter(|s| **s != 1).count() as f64).sqrt();
            if (long as f32) < far[j] - 1e-4 {
                (far[j], back[j]) = (long as f32, i as u32);
                open.push((key(long, j), j));
            }
        }
    }
    None
}

/// The same without the stairs of the cubes: from each place straight to the last one that it sees.
fn straightened(grid: &Grid, tree: &Tree, way: &[usize], radius: f64) -> Vec<P> {
    let sees = |a: P, b: P| {
        let (far, to) = (length(sub(b, a)), unit(sub(b, a)));
        if far > 1e-6 && tree.first(a, to, far).is_some() {
            return false;
        }
        let steps = (far / (0.5 * grid.step)).ceil() as usize;
        (0..=steps).all(|n| {
            let p = along(a, to, far * n as f64 / steps.max(1) as f64);
            grid.at(p).is_some_and(|i| f64::from(grid.free[i]) > radius.max(0.6 * grid.step) - 0.75 * grid.step)
        })
    };
    let points: Vec<P> = way.iter().map(|i| grid.middle(*i)).collect();
    let mut out = vec![points[0]];
    let mut at = 0;
    while at + 1 < points.len() {
        // Halving finds a far one quickly, though not always the farthest.
        let (mut low, mut high) = (at + 1, points.len());
        while high - low > 1 {
            let half = (low + high) / 2;
            if sees(points[at], points[half]) { low = half } else { high = half }
        }
        out.push(points[low]);
        at = low;
    }
    out
}
