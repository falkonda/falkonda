//! Which layer the lines of each group take, chosen before the first round.
//!
//! An engineer looks at the lines from one large chip to another as a whole: those that don't cross each other lie side by side
//! on one layer, the next ones on another, and each line has one via at each end. A router that lays one net after the other
//! puts each where there is room at that moment, and in the end the same lines are spread over all layers.

use crate::balls::Down;
use crate::task::Task;
use ecad_geom::{MM, Vec2};

/// What a line on an outer layer costs, in millimetres: parts stand there, and their pads. And what a via costs, and a ball between
/// others whose line should get out on its layer.
const OUTSIDE: f64 = 1.0;
const VIA: f64 = 3.0;
const DEEP: f64 = 20.0;
/// What it costs to cross another one on the same layer. One of them has to go around, or down and up again.
const CROSSING: f64 = 4.0;
/// What it is worth to lie on the same layer as another line of the group, for each part of the shorter one, and at most.
const TOGETHER: (f64, f64) = (0.05, 1.0);
const ROUNDS: usize = 30;

/// A line of a group, or two of a pair.
struct Line {
    nets: Vec<u32>,
    bus: usize,
    pieces: Vec<[Vec2; 2]>,
    length: f64,
    /// What its own vias cost on each layer.
    vias: Vec<f64>,
}

/// Gives each line of a group below a large chip its layer.
pub(crate) fn choose(task: &mut Task) {
    let last = task.layers.len() - 1;
    let layers: Vec<usize> = (0..=last).filter(|&l| task.prices[l] <= 1.0).collect();
    let lines = lines(task);
    if layers.len() < 2 || lines.len() < 2 {
        return;
    }
    // What two lines on the same layer cost together.
    let between = |a: &Line, b: &Line| {
        let count = a.pieces.iter().flat_map(|p| b.pieces.iter().map(move |q| (p, q))).filter(|(p, q)| do_cross(p, q)).count();
        let worth = if a.bus == b.bus { (TOGETHER.0 * a.length.min(b.length)).min(TOGETHER.1) } else { 0.0 };
        CROSSING * count as f64 - worth
    };
    let costs: Vec<Vec<f64>> = lines.iter().map(|a| lines.iter().map(|b| between(a, b)).collect()).collect();
    let mut of_line: Vec<Option<usize>> = vec![None; lines.len()];
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by(|&a, &b| lines[a].bus.cmp(&lines[b].bus).then(lines[b].length.total_cmp(&lines[a].length)).then(a.cmp(&b)));
    for _ in 0..ROUNDS {
        let mut is_same = true;
        for &i in &order {
            let cost = |l: usize| {
                let others: f64 = (0..lines.len()).filter(|&j| j != i && of_line[j] == Some(l)).map(|j| costs[i][j]).sum();
                others + lines[i].vias[l] + if l == 0 || l == last { OUTSIDE } else { 0.0 }
            };
            let best = layers.iter().copied().min_by(|&a, &b| cost(a).total_cmp(&cost(b)));
            if best != of_line[i] && of_line[i].is_none_or(|old| cost(best.unwrap()) < cost(old) - 1e-9) {
                (of_line[i], is_same) = (best, false);
            }
        }
        if is_same {
            break;
        }
    }
    if std::env::var("LOG").is_ok() {
        for (bus, nets) in task.buses.iter().enumerate() {
            let mut count = vec![0; last + 1];
            lines.iter().zip(&of_line).filter(|l| l.0.bus == bus).for_each(|l| count[l.1.unwrap()] += l.0.nets.len());
            eprintln!("group {bus} of {} lines on {count:?}", nets.len());
        }
    }
    for (line, layer) in lines.iter().zip(of_line) {
        line.nets.iter().for_each(|&n| task.nets[n as usize].lane = layer);
    }
}

fn lines(task: &Task) -> Vec<Line> {
    let mut out = Vec::new();
    for (bus, nets) in task.buses.iter().enumerate() {
        for &n in nets {
            let net = &task.nets[n as usize];
            let mate = net.partner.as_ref().map(|p| p.net);
            if net.goes_down == Down::Never || !net.dear.is_empty() || net.pins.len() < 2 || mate.is_some_and(|m| m < n && nets.contains(&m)) {
                continue;
            }
            let at: Vec<Vec2> = net.pins.iter().map(|&p| task.pins[p as usize].center).collect();
            let pieces = tree(&at);
            let length = pieces.iter().map(|[a, b]| (*b - *a).length()).sum::<f64>() / MM as f64;
            let vias = (0..task.layers.len()).map(|l| net.pins.iter().map(|&p| down(task, p, l)).sum()).collect();
            out.push(Line { nets: std::iter::once(n).chain(mate).collect(), bus, pieces, length, vias });
        }
    }
    out
}

/// The shortest straight pieces that join all points.
fn tree(at: &[Vec2]) -> Vec<[Vec2; 2]> {
    let mut left: Vec<(usize, usize)> = (1..at.len()).map(|i| (i, 0)).collect();
    let mut out = Vec::new();
    while let Some(k) = (0..left.len()).min_by(|&a, &b| {
        let long = |k: usize| (at[left[k].0] - at[left[k].1]).length();
        long(a).total_cmp(&long(b))
    }) {
        let (i, from) = left.swap_remove(k);
        out.push([at[from], at[i]]);
        for l in &mut left {
            if (at[l.0] - at[i]).length() < (at[l.0] - at[l.1]).length() {
                l.1 = i;
            }
        }
    }
    out
}

fn do_cross([a, b]: &[Vec2; 2], [c, d]: &[Vec2; 2]) -> bool {
    let side = |p: Vec2, q: Vec2, r: Vec2| {
        let (u, v) = (q - p, r - p);
        u.x * v.y - u.y * v.x
    };
    side(*a, *b, *c) * side(*a, *b, *d) < 0.0 && side(*c, *d, *a) * side(*c, *d, *b) < 0.0
}

/// What it costs to get from a pin to a layer.
fn down(task: &Task, pin: u32, layer: usize) -> f64 {
    let pin = &task.pins[pin as usize];
    let is_there = pin.copper.iter().any(|c| c.0 >> layer & 1 == 1);
    if !is_there { VIA } else if pin.is_deep { DEEP } else { 0.0 }
}
