//! What expressions remember: integrals, delays and transfer functions. Each gives a voltage.

use super::formula::Follower;
use super::{Device, Setup};
use crate::matrix::{Complex, Entry};
use crate::state::{Goal, Phase, Sim, SmallSignal, State};
use ecad_spice::{Element, Formula};
use std::collections::VecDeque;

/// An expression in the equation of a node.
#[derive(Clone)]
struct Input {
    follower: Follower,
    entries: Vec<Entry>,
    row: usize,
}

impl Input {
    fn new(setup: &mut Setup, formula: &Formula, row: usize) -> Input {
        let follower = Follower::new(setup, formula);
        let entries = follower.inputs.iter().map(|&input| setup.entries.at(row, input)).collect();
        Input { follower, entries, row }
    }

    /// Takes so many times the expression from the left side of the equation.
    fn load(&mut self, sim: &mut Sim, factor: f64) {
        self.follower.follow(sim);
        for (&entry, slope) in self.entries.iter().zip(&self.follower.slopes) {
            sim.matrix[entry] -= factor * slope;
        }
        sim.right[self.row] += factor * self.follower.offset();
    }

    fn load_small(&self, sim: &Sim, small: &mut SmallSignal, factor: Complex) {
        let omega = small.omega;
        self.follower.small(sim, small.frequency, |at, still, moving| {
            small.matrix[self.entries[at]] -= factor * Complex::new(still, omega * moving);
        });
    }
}

/// The integral of an expression over time (`idt`, `sdt`).
#[derive(Clone)]
pub struct Integral {
    node: usize,
    own: Entry,
    input: Input,
    start: f64,
    /// Where this is above one half, the integral begins anew.
    reset: Option<Input>,
    state: State,
}

impl Integral {
    pub fn new(
        setup: &mut Setup,
        element: &Element,
        input: &Formula,
        start: f64,
        reset: Option<&Formula>,
    ) -> Integral {
        let node = element.nodes[0];
        Integral {
            node,
            own: setup.entries.at(node, node),
            input: Input::new(setup, input, node),
            start,
            reset: reset.map(|reset| Input::new(setup, reset, node)),
            state: setup.charge(),
        }
    }
}

impl Device for Integral {
    fn load(&mut self, sim: &mut Sim) {
        let is_reset = self.reset.as_mut().is_some_and(|reset| {
            reset.follower.follow(sim);
            reset.follower.value > 0.5
        });
        if sim.goal != Goal::Transient || is_reset {
            sim.matrix[self.own] += 1.0;
            sim.right[self.node] += self.start;
            if sim.goal == Goal::Transient {
                sim.charge(self.state, self.start);
                *sim.now(self.state + 1) = 0.0;
            }
            return;
        }
        let value = if sim.takes_initial() { self.start } else { sim.x[self.node] };
        let rate = sim.charge(self.state, value);
        sim.matrix[self.own] += sim.ag[0];
        sim.right[self.node] -= rate - sim.ag[0] * value;
        self.input.load(sim, 1.0);
    }

    fn load_small(&self, sim: &Sim, small: &mut SmallSignal) {
        small.add(self.own, 0.0, 1.0);
        self.input.load_small(sim, small, Complex::from(1.0));
    }

    fn current(&self, _: &Sim, _: usize) -> f64 {
        0.0
    }

    fn small_current(&self, _: &Sim, _: &SmallSignal, _: &[Complex], _: usize) -> Complex {
        Complex::default()
    }
}

/// An expression as it was a while ago (`delay`).
#[derive(Clone)]
pub struct Delay {
    node: usize,
    own: Entry,
    input: Input,
    /// How long ago.
    by: Input,
    past: VecDeque<(f64, f64)>,
}

impl Delay {
    pub fn new(setup: &mut Setup, element: &Element, input: &Formula, by: &Formula) -> Delay {
        let node = element.nodes[0];
        Delay {
            node,
            own: setup.entries.at(node, node),
            input: Input::new(setup, input, node),
            by: Input::new(setup, by, node),
            past: VecDeque::new(),
        }
    }

    fn delay(&self) -> f64 {
        self.by.follower.value.max(0.0)
    }

    /// When a bend at the point before the last one comes out.
    fn bend(&self, points: [(f64, f64); 3]) -> Option<f64> {
        let [(t1, a), (t2, b), (t3, c)] = points;
        let (before, after) = ((b - a) / (t2 - t1), (c - b) / (t3 - t2));
        let bends = (after - before).abs() > before.abs().max(after.abs()) + 1.0;
        bends.then(|| t2 + self.delay())
    }
}

impl Device for Delay {
    fn load(&mut self, sim: &mut Sim) {
        sim.matrix[self.own] += 1.0;
        self.by.follower.follow(sim);
        if sim.goal != Goal::Transient {
            self.input.load(sim, 1.0);
            return;
        }
        if sim.phase == Phase::First && self.past.is_empty() {
            self.input.follower.follow(sim);
            self.past.push_back((0.0, self.input.follower.value));
        }
        let wanted = sim.time - self.delay();
        let &(last, value) = self.past.back().expect("the first moment is there");
        if wanted > last && sim.time > last {
            // The moment lies within the present step.
            let part = (wanted - last) / (sim.time - last);
            self.input.load(sim, part);
            sim.right[self.node] += (1.0 - part) * value;
            return;
        }
        let after = self.past.partition_point(|(time, _)| *time < wanted);
        let value = match after {
            0 => self.past[0].1,
            _ => {
                let ((t1, a), (t2, b)) = (self.past[after - 1], self.past[after.min(self.past.len() - 1)]);
                if t2 > t1 { a + (b - a) * (wanted - t1) / (t2 - t1) } else { b }
            }
        };
        sim.right[self.node] += value;
    }

    fn load_small(&self, sim: &Sim, small: &mut SmallSignal) {
        small.add(self.own, 1.0, 0.0);
        let turned = Complex::polar(1.0, -(small.omega * self.delay()).to_degrees());
        self.input.load_small(sim, small, turned);
    }

    fn accept(&mut self, sim: &mut Sim) {
        let (time, count) = (sim.time, self.past.len());
        if sim.goal != Goal::Transient || count == 0 || time <= self.past[count - 1].0 {
            return;
        }
        self.input.follower.follow(sim);
        self.past.push_back((time, self.input.follower.value));
        if count >= 2
            && let Some(at) = self.bend([self.past[count - 2], self.past[count - 1], self.past[count]])
            && at > time
        {
            sim.breaks.add(at, time);
        }
        // Keep one point before the oldest time that may still be asked for.
        while self.past.len() > 2 && self.past[1].0 < time - 2.0 * self.delay() {
            self.past.pop_front();
        }
    }

    fn current(&self, _: &Sim, _: usize) -> f64 {
        0.0
    }

    fn small_current(&self, _: &Sim, _: &SmallSignal, _: &[Complex], _: usize) -> Complex {
        Complex::default()
    }
}

/// A transfer function: one polynomial of `s` over another (LAPLACE).
///
/// The unknown `x` with `below * x = input` and its rates of change are unknowns of their own, each by
/// a speed smaller, so that all have about the same size. The result is `above * x`.
#[derive(Clone)]
pub struct Transfer {
    own: Entry,
    /// `x`, then its rates of change.
    inner: Vec<usize>,
    /// The factors for the result and for the input, at this speed.
    above: Vec<f64>,
    below: Vec<f64>,
    speed: f64,
    /// Entries of the unknowns in the equation of the result and in the last one.
    result: Vec<Entry>,
    last: Vec<Entry>,
    /// For each unknown but the last: its own entry and that of the next one, in its equation.
    links: Vec<[Entry; 2]>,
    input: Input,
    states: Vec<State>,
}

impl Transfer {
    pub fn new(
        setup: &mut Setup,
        element: &Element,
        input: &Formula,
        above: &[f64],
        below: &[f64],
    ) -> Transfer {
        let node = element.nodes[0];
        let order = above.len().max(below.len()) - 1;
        // The middle of all speeds at which something happens.
        let first = below.iter().position(|&factor| factor != 0.0).unwrap_or(0);
        let last = below.len() - 1;
        let speed = match last > first {
            true => (below[first] / below[last]).abs().powf(1.0 / (last - first) as f64),
            false => 1.0,
        };
        let sized = |factors: &[f64]| -> Vec<f64> {
            let all = factors.iter().copied().chain(std::iter::repeat(0.0)).take(order + 1);
            all.enumerate().map(|(at, factor)| factor * speed.powi(at as i32)).collect()
        };
        let (mut above, mut below) = (sized(above), sized(below));
        // Both by the same number, so that the equation is about one.
        let largest = below.iter().fold(0.0f64, |most, factor| most.max(factor.abs()));
        for factor in above.iter_mut().chain(&mut below) {
            *factor /= largest;
        }
        let inner: Vec<usize> =
            (0..=order).map(|at| setup.inner_node(element, &format!("s{at}"))).collect();
        let row = inner[order];
        let states = (0..order).map(|_| setup.charge()).collect();
        let input = Input::new(setup, input, row);
        let entries = &mut setup.entries;
        let links = inner.windows(2);
        Transfer {
            own: entries.at(node, node),
            result: inner.iter().map(|&at| entries.at(node, at)).collect(),
            last: inner.iter().map(|&at| entries.at(row, at)).collect(),
            links: links.map(|at| [at[0], at[1]].map(|column| entries.at(at[0], column))).collect(),
            inner,
            above,
            below,
            speed,
            input,
            states,
        }
    }

    /// The equations without the rates of change and the input, by entry and factor.
    fn factors(&self) -> impl Iterator<Item = (Entry, f64)> {
        let result = self.result.iter().zip(&self.above).map(|(&entry, factor)| (entry, -factor));
        let last = self.last.iter().zip(&self.below).map(|(&entry, factor)| (entry, *factor));
        let links = self.links.iter().map(|&[_, next]| (next, -1.0));
        [(self.own, 1.0)].into_iter().chain(result).chain(last).chain(links)
    }

    /// What integrates has no value at rest without a small loss.
    fn loss(&self) -> Option<(Entry, f64)> {
        let [own, _] = *self.links.first()?;
        (self.below[0] == 0.0).then_some((own, 1e-12))
    }
}

impl Device for Transfer {
    fn load(&mut self, sim: &mut Sim) {
        for (entry, factor) in self.factors().chain(self.loss()) {
            sim.matrix[entry] += factor;
        }
        self.input.load(sim, 1.0);
        if sim.is_dc() {
            return;
        }
        let slope = sim.ag[0] / self.speed;
        for (at, &state) in self.states.iter().enumerate() {
            let value = sim.x[self.inner[at]];
            let rate = sim.charge(state, value / self.speed);
            sim.matrix[self.links[at][0]] += slope;
            sim.right[self.inner[at]] -= rate - slope * value;
        }
    }

    fn load_small(&self, sim: &Sim, small: &mut SmallSignal) {
        for (entry, factor) in self.factors().chain(self.loss()) {
            small.add(entry, factor, 0.0);
        }
        for [own, _] in &self.links {
            small.add(*own, 0.0, 1.0 / self.speed);
        }
        self.input.load_small(sim, small, Complex::from(1.0));
    }

    fn current(&self, _: &Sim, _: usize) -> f64 {
        0.0
    }

    fn small_current(&self, _: &Sim, _: &SmallSignal, _: &[Complex], _: usize) -> Complex {
        Complex::default()
    }
}
