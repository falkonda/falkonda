//! A small circuit that is nearly straight: what one change does to a reading, and what noise does.
//!
//! Each node is a voltage, and each source or amplifier adds the current out of it as one more unknown. Node 0 is
//! ground. The same equations hold at rest and at any frequency. Turned round, one solution tells what every
//! disturbance anywhere does to the reading.

use super::formula::Law;
use ecad_sim::Complex;
use std::f64::consts::TAU;

/// What an amplifier multiplies by at rest, if nothing tells it.
pub(crate) const OPEN: f64 = 1e6;
/// Keeps nodes that lead nowhere at ground, in siemens.
const LEAK: f64 = 1e-15;

#[derive(Clone, Debug)]
pub(crate) enum Item {
    Ohms { ends: [usize; 2], ohms: f64 },
    Farads { ends: [usize; 2], farads: f64 },
    Henries { ends: [usize; 2], henries: f64, ohms: f64 },
    /// Plus and minus.
    Volts { ends: [usize; 2], volts: f64 },
    /// Goes through it from the first to the second.
    Amps { ends: [usize; 2], amps: f64 },
    /// Plus, minus, output. `gain` is at rest, `speed` where nothing of it is left, in hertz.
    Amplifier { ends: [usize; 3], gain: f64, speed: f64, offset: f64 },
    /// A chip that holds a voltage at `out` above `low` by a formula, and follows after `late` seconds.
    Law { out: usize, low: usize, law: Law, late: f64, offset: f64 },
    /// A chip that lets a current by a formula flow from the first to the second.
    Flow { ends: [usize; 2], law: Law, offset: f64 },
}

impl Item {
    /// Whether its current is an unknown of its own.
    fn has_branch(&self) -> bool {
        matches!(self, Item::Volts { .. } | Item::Amplifier { .. } | Item::Law { .. } | Item::Henries { .. })
    }
}

#[derive(Clone, Default, Debug)]
pub(crate) struct Mesh {
    /// With ground.
    pub nodes: usize,
    pub items: Vec<Item>,
}

/// The voltages of all nodes, then the currents out of all sources.
#[derive(Clone, Default, Debug)]
pub(crate) struct Rest {
    all: Vec<f64>,
    /// The place of each item's own current among them.
    branch: Vec<usize>,
}

impl Rest {
    pub fn volts(&self, node: usize) -> f64 {
        self.all[node]
    }

    /// The current out of a source or output.
    pub fn amps(&self, item: usize) -> f64 {
        self.all[self.branch[item]]
    }
}

/// What a reading looks at: the voltage between two nodes, for one between two others, if there are any.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Looks {
    pub plus: usize,
    pub minus: usize,
    pub against: Option<[usize; 2]>,
    /// Another voltage that it is held against, if it isn't on the board.
    pub own: f64,
}

impl Looks {
    pub fn full(&self, rest: &Rest) -> f64 {
        self.against.map_or(self.own, |[a, b]| (rest.volts(a) - rest.volts(b)) * self.own)
    }

    /// The reading as a part of the whole range.
    pub fn read(&self, rest: &Rest) -> f64 {
        (rest.volts(self.plus) - rest.volts(self.minus)) / self.full(rest)
    }
}

struct Matrix {
    size: usize,
    at: Vec<Complex>,
}

impl Matrix {
    fn new(size: usize) -> Matrix {
        Matrix { size, at: vec![Complex::default(); size * size] }
    }

    fn add(&mut self, row: usize, column: usize, value: Complex) {
        if row > 0 && column > 0 {
            self.at[row * self.size + column] += value;
        }
    }

    fn turned(&self) -> Matrix {
        let n = self.size;
        Matrix { size: n, at: (0..n * n).map(|i| self.at[i % n * n + i / n]).collect() }
    }

    /// Row and column 0 are ground and stay 0.
    fn solve(mut self, mut right: Vec<Complex>) -> Option<Vec<Complex>> {
        let n = self.size;
        for k in 1..n {
            let best = (k..n).max_by(|&a, &b| self.at[a * n + k].magnitude().total_cmp(&self.at[b * n + k].magnitude()))?;
            if self.at[best * n + k].magnitude() < 1e-30 {
                return None;
            }
            if best != k {
                (0..n).for_each(|c| self.at.swap(k * n + c, best * n + c));
                right.swap(k, best);
            }
            for row in k + 1..n {
                let part = self.at[row * n + k] / self.at[k * n + k];
                if part == Complex::default() {
                    continue;
                }
                for c in k..n {
                    let above = self.at[k * n + c];
                    self.at[row * n + c] -= part * above;
                }
                let above = right[k];
                right[row] -= part * above;
            }
        }
        for k in (1..n).rev() {
            let sum = (k + 1..n).fold(right[k], |s, c| s - self.at[k * n + c] * right[c]);
            right[k] = sum / self.at[k * n + k];
        }
        Some(right)
    }
}

/// How strongly each disturbance reaches the reading at one frequency.
pub(crate) struct Reach {
    all: Vec<Complex>,
    branch: Vec<usize>,
}

impl Reach {
    /// For an ampere through something from one node to another.
    pub fn of_amps(&self, [from, to]: [usize; 2]) -> f64 {
        (self.all[to] - self.all[from]).magnitude()
    }

    /// The same at rest, with its sign.
    pub fn amps(&self, [from, to]: [usize; 2]) -> f64 {
        self.all[to].re - self.all[from].re
    }

    /// For a volt more in a source or at an amplifier, at rest and with its sign.
    pub fn volts(&self, item: usize) -> f64 {
        self.all[self.branch[item]].re
    }

    /// For a volt more at the input of an amplifier, or in a source.
    pub fn of_volts(&self, item: usize) -> f64 {
        self.all[self.branch[item]].magnitude()
    }
}

impl Mesh {
    pub fn node(&mut self) -> usize {
        self.nodes = self.nodes.max(1) + 1;
        self.nodes - 1
    }

    pub fn add(&mut self, item: Item) -> usize {
        self.items.push(item);
        self.items.len() - 1
    }

    /// Whether nothing leads the current of an input away from a node.
    pub fn is_open(&self, node: usize) -> bool {
        let mut all = vec![node];
        let mut k = 0;
        while k < all.len() {
            let n = all[k];
            if n == 0 {
                return false;
            }
            for i in &self.items {
                match i {
                    Item::Ohms { ends: [a, b], .. } | Item::Henries { ends: [a, b], .. } if (*a == n || *b == n) && !all.contains(&(a + b - n)) => all.push(a + b - n),
                    Item::Volts { ends: [a, b], .. } if *a == n || *b == n => return false,
                    Item::Amplifier { ends: [.., out], .. } | Item::Law { out, .. } if *out == n => return false,
                    _ => {}
                }
            }
            k += 1;
        }
        true
    }

    fn branches(&self) -> (Vec<usize>, usize) {
        let mut next = self.nodes.max(1);
        let mut place = |i: &Item| {
            next += usize::from(i.has_branch());
            if i.has_branch() { next - 1 } else { 0 }
        };
        let all = self.items.iter().map(&mut place).collect();
        (all, next)
    }

    /// The equations at a frequency, and what stands on their right side at rest. Formulas are straight lines
    /// through where they are in `near`.
    fn equations(&self, hertz: f64, near: &Rest, branch: &[usize], size: usize) -> (Matrix, Vec<Complex>) {
        let mut m = Matrix::new(size);
        let mut right = vec![Complex::default(); size];
        let one = Complex::new(1.0, 0.0);
        let turning = |x: f64| Complex::new(0.0, TAU * hertz * x);
        let leads = |m: &mut Matrix, [a, b]: [usize; 2], y: Complex| {
            m.add(a, a, y);
            m.add(b, b, y);
            m.add(a, b, -y);
            m.add(b, a, -y);
        };
        (1..self.nodes).for_each(|n| m.add(n, n, LEAK.into()));
        for (item, &own) in self.items.iter().zip(branch) {
            match item {
                Item::Ohms { ends, ohms } => leads(&mut m, *ends, (1.0 / ohms.max(1e-9)).into()),
                Item::Farads { ends, farads } => leads(&mut m, *ends, turning(*farads)),
                Item::Henries { ends: [a, b], henries, ohms } => {
                    m.add(*a, own, one);
                    m.add(*b, own, -one);
                    m.add(own, *a, one);
                    m.add(own, *b, -one);
                    m.add(own, own, -(Complex::from(*ohms) + turning(*henries)));
                }
                Item::Volts { ends: [a, b], volts } => {
                    m.add(*a, own, -one);
                    m.add(*b, own, one);
                    m.add(own, *a, one);
                    m.add(own, *b, -one);
                    right[own] = (*volts).into();
                }
                Item::Amps { ends: [a, b], amps } => {
                    right[*a] -= (*amps).into();
                    right[*b] += (*amps).into();
                }
                Item::Amplifier { ends: [plus, minus, out], gain, speed, offset } => {
                    // What is missing at its inputs is what comes out, divided by what it multiplies by.
                    m.add(*out, own, -one);
                    m.add(own, *plus, -one);
                    m.add(own, *minus, one);
                    m.add(own, *out, Complex::new(1.0 / gain, hertz / speed));
                    right[own] = (*offset).into();
                }
                Item::Law { out, low, law, late, offset } => {
                    m.add(*out, own, -one);
                    let after = one / (one + turning(*late));
                    m.add(own, *out, one);
                    m.add(own, *low, -one);
                    let volts = |n: usize| near.all.get(n).copied().unwrap_or(0.0);
                    let at = |i: usize| volts(branch[i]);
                    let (value, slopes) = law.line(&volts, &at);
                    let mut rest = value + offset;
                    for (place, slope) in slopes {
                        let (column, here) = match place {
                            super::formula::Place::Node(n) => (n, volts(n)),
                            super::formula::Place::Amps(i) => (branch[i], at(i)),
                        };
                        m.add(own, column, -(after * slope.into()));
                        rest -= slope * here;
                    }
                    right[own] = rest.into();
                }
                Item::Flow { ends: [a, b], law, offset } => {
                    let volts = |n: usize| near.all.get(n).copied().unwrap_or(0.0);
                    let at = |i: usize| volts(branch[i]);
                    let (value, slopes) = law.line(&volts, &at);
                    let mut rest = value + offset;
                    for (place, slope) in slopes {
                        let (column, here) = match place {
                            super::formula::Place::Node(n) => (n, volts(n)),
                            super::formula::Place::Amps(i) => (branch[i], at(i)),
                        };
                        m.add(*a, column, slope.into());
                        m.add(*b, column, (-slope).into());
                        rest -= slope * here;
                    }
                    right[*a] -= rest.into();
                    right[*b] += rest.into();
                }
            }
        }
        right[0] = Complex::default();
        (m, right)
    }

    /// Where everything comes to rest.
    pub fn rest(&self) -> Option<Rest> {
        let (branch, size) = self.branches();
        let mut rest = Rest { all: vec![0.0; size], branch };
        let bends = self.items.iter().any(|i| matches!(i, Item::Law { .. } | Item::Flow { .. }));
        for _ in 0..if bends { 40 } else { 1 } {
            let (m, right) = self.equations(0.0, &rest, &rest.branch, size);
            let next: Vec<f64> = m.solve(right)?.iter().map(|v| v.re).collect();
            let moved = next.iter().zip(&rest.all).map(|(a, b)| (a - b).abs() / (1e-6 + a.abs())).fold(0.0, f64::max);
            rest.all = next;
            if moved < 1e-10 {
                break;
            }
        }
        rest.all.iter().all(|v| v.is_finite()).then_some(rest)
    }

    /// How disturbances at a frequency get to a reading, as a part of its whole range.
    pub fn reach(&self, hertz: f64, rest: &Rest, looks: &Looks) -> Option<Reach> {
        let size = rest.all.len();
        let (m, _) = self.equations(hertz, rest, &rest.branch, size);
        let mut right = vec![Complex::default(); size];
        let full = looks.full(rest);
        right[looks.plus] += (1.0 / full).into();
        right[looks.minus] -= (1.0 / full).into();
        if let Some([a, b]) = looks.against {
            let read = looks.read(rest) * looks.own / full;
            right[a] -= read.into();
            right[b] += read.into();
        }
        right[0] = Complex::default();
        Some(Reach { all: m.turned().solve(right)?, branch: rest.branch.clone() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looks(plus: usize) -> Looks {
        Looks { plus, minus: 0, against: None, own: 1.0 }
    }

    /// Two resistors, then an amplifier by 11 that gets slower.
    #[test]
    fn amplifiers_and_resistors_do_what_books_say() {
        let mut m = Mesh::default();
        let [a, b, minus, out] = [(); 4].map(|()| m.node());
        let source = m.add(Item::Volts { ends: [a, 0], volts: 1.0 });
        m.add(Item::Ohms { ends: [a, b], ohms: 9e3 });
        m.add(Item::Ohms { ends: [b, 0], ohms: 1e3 });
        let amplifier = m.add(Item::Amplifier { ends: [b, minus, out], gain: 1e6, speed: 1e6, offset: 1e-3 });
        m.add(Item::Ohms { ends: [out, minus], ohms: 1e4 });
        m.add(Item::Ohms { ends: [minus, 0], ohms: 1e3 });
        let rest = m.rest().unwrap();
        assert!((rest.volts(out) - 11.0 * 0.101).abs() < 1e-4, "{}", rest.volts(out));
        assert!((rest.amps(source) - 1e-4).abs() < 1e-9, "{}", rest.amps(source));
        let slow = m.reach(1.0, &rest, &looks(out)).unwrap();
        assert!((slow.of_volts(source) - 1.1).abs() < 1e-3, "{}", slow.of_volts(source));
        assert!((slow.of_volts(amplifier) - 11.0).abs() < 1e-3);
        assert!((slow.of_amps([0, b]) - 9900.0).abs() < 1.0);
        let fast = m.reach(1e6 / 11.0, &rest, &looks(out)).unwrap();
        assert!((fast.of_volts(amplifier) - 11.0 / 2f64.sqrt()).abs() < 0.05);
    }

    /// What is held against the same supply that feeds it doesn't see that supply.
    #[test]
    fn a_shared_supply_cancels() {
        let mut m = Mesh::default();
        let [supply, mid] = [(); 2].map(|()| m.node());
        let source = m.add(Item::Volts { ends: [supply, 0], volts: 3.3 });
        m.add(Item::Ohms { ends: [supply, mid], ohms: 1e4 });
        m.add(Item::Ohms { ends: [mid, 0], ohms: 1e4 });
        m.add(Item::Farads { ends: [mid, 0], farads: 1e-7 });
        let rest = m.rest().unwrap();
        let looks = Looks { plus: mid, minus: 0, against: Some([supply, 0]), own: 1.0 };
        assert!((looks.read(&rest) - 0.5).abs() < 1e-9);
        assert!(m.reach(1.0, &rest, &looks).unwrap().of_volts(source) < 1e-3);
        // The capacitor holds the middle where it is, but not the supply.
        assert!((m.reach(1e6, &rest, &looks).unwrap().of_volts(source) - 0.5 / 3.3).abs() < 1e-3);
    }
}
