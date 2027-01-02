//! Small prints that find out how a filament wants to be printed. Most of them change one thing with the height: the best level is the answer.
//! Two are measured with a caliper instead.
use crate::machines::{Filament, Printer};
use crate::settings::{Settings, Swap, Tune};
use crate::skin::Shape;
use ecad_say::{Said, say};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Trial { Heat, Strings, Corners, Flow, Holes }
impl Trial {
    pub const ALL: [Self; 5] = [Self::Heat, Self::Flow, Self::Strings, Self::Corners, Self::Holes];
    pub fn id(self) -> &'static str { match self { Self::Heat => "heat", Self::Strings => "strings", Self::Corners => "corners", Self::Flow => "flow", Self::Holes => "holes" } }
    pub fn name(self) -> Said { match self { Self::Heat => say!("Nozzle temperature"), Self::Strings => say!("Pull back"), Self::Corners => say!("Pressure in corners"), Self::Flow => say!("Amount of plastic"), Self::Holes => say!("Size of holes") } }
    pub fn say(self) -> Said { match self { Self::Heat => say!("A gate on every floor, each colder than the one below"), Self::Strings => say!("Two posts with strings between them"), Self::Corners => say!("A tower with sharp corners"), Self::Flow => say!("A box with walls of one strand"), Self::Holes => say!("A plate with six holes") } }
    /// What to look for when it is printed.
    pub fn ask(self) -> Said {
        match self {
            Self::Heat => say!("Which floor has the straightest bridge, no strings, and does not break by hand?"),
            Self::Strings => say!("Which is the lowest floor without strings between the posts?"),
            Self::Corners => say!("Which floor has corners that are sharp, neither bulging nor hollow?"),
            Self::Flow => say!("Measure a wall half way up with a caliper, on all four sides. How thick is it on average?"),
            Self::Holes => say!("Measure the hole marked 5 with a caliper. How wide is it?"),
        }
    }
    pub fn measured(self) -> bool { matches!(self, Self::Flow | Self::Holes) }
}

/// A test ready to slice: its skin, what it is printed with, and what each floor stands for, from the bottom.
#[derive(Clone, Debug)]
pub struct Tower { pub kind: Trial, pub points: Vec<[f32; 3]>, pub tri: Vec<[u32; 3]>, pub set: Settings, pub floors: Vec<f64> }
impl Tower { pub fn shape(&self) -> Shape<'_> { Shape { points: &self.points, tri: &self.tri } } }

#[derive(Default)]
struct Build { p: Vec<[f32; 3]>, t: Vec<[u32; 3]> }
impl Build {
    fn block(&mut self, a: [f64; 3], b: [f64; 3]) {
        let n = self.p.len() as u32;
        for k in 0..8 { self.p.push([0, 1, 2].map(|i| if k >> i & 1 == 1 { b[i] } else { a[i] } as f32)); }
        self.t.extend([[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]].map(|t| t.map(|i| i + n)));
    }
    /// A number on a face that looks to the front, in bars like those of a clock, 0.6 mm proud. `at` = its left lower corner, h = its height.
    fn digits(&mut self, s: &str, at: [f64; 3], h: f64) {
        let (w, b) = (h * 0.55, 0.9);
        let mut x = at[0];
        for c in s.chars() {
            if c == '.' { self.block([x - 0.3, at[1] - 0.6, at[2]], [x + 0.6, at[1] + 0.3, at[2] + b]); x += 1.5; continue; }
            // top, upper right, lower right, bottom, lower left, upper left, middle
            let on: [u8; 7] = match c { '0' => [1, 1, 1, 1, 1, 1, 0], '1' => [0, 1, 1, 0, 0, 0, 0], '2' => [1, 1, 0, 1, 1, 0, 1], '3' => [1, 1, 1, 1, 0, 0, 1], '4' => [0, 1, 1, 0, 0, 1, 1], '5' => [1, 0, 1, 1, 0, 1, 1], '6' => [1, 0, 1, 1, 1, 1, 1], '7' => [1, 1, 1, 0, 0, 0, 0], '8' => [1; 7], '9' => [1, 1, 1, 1, 0, 1, 1], _ => [0, 0, 0, 0, 0, 0, 1] };
            let m = h / 2.0;
            let bars = [[0.0, h - b, w, h], [w - b, m, w, h], [w - b, 0.0, w, m], [0.0, 0.0, w, b], [0.0, 0.0, b, m], [0.0, m, b, h], [0.0, m - b / 2.0, w, m + b / 2.0]];
            for (q, o) in bars.iter().zip(on) { if o == 1 { self.block([x + q[0], at[1] - 0.6, at[2] + q[1]], [x + q[2], at[1] + 0.3, at[2] + q[3]]); } }
            x += w + 0.9;
        }
    }
    /// A plate from corner to corner with round holes in a row, as triangles: middle and width of each, a strip of the plate for each.
    fn drilled(&mut self, size: [f64; 3], holes: &[(f64, f64)]) {
        let [_, d, h] = size;
        let n = 64usize;
        for (i, (c, w)) in holes.iter().enumerate() {
            let (x0, x1) = (if i == 0 { 0.0 } else { (holes[i - 1].0 + holes[i - 1].1 / 2.0 + c - w / 2.0) / 2.0 }, if i + 1 == holes.len() { size[0] } else { (c + w / 2.0 + holes[i + 1].0 - holes[i + 1].1 / 2.0) / 2.0 });
            let (cy, r) = (d / 2.0, w / 2.0);
            // rays from the middle to the rim of the strip, the corners among them
            let mut a: Vec<f64> = (0..n).map(|k| k as f64 / n as f64 * std::f64::consts::TAU).collect();
            a.extend([(x0, 0.0), (x1, 0.0), (x0, d), (x1, d)].map(|q: (f64, f64)| (q.1 - cy).atan2(q.0 - c).rem_euclid(std::f64::consts::TAU)));
            a.sort_by(f64::total_cmp);
            a.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
            let base = self.p.len() as u32;
            let m = a.len() as u32;
            for t in &a {
                let (s, k) = t.sin_cos();
                let fx = if k > 1e-12 { (x1 - c) / k } else if k < -1e-12 { (x0 - c) / k } else { f64::INFINITY };
                let fy = if s > 1e-12 { (d - cy) / s } else if s < -1e-12 { -cy / s } else { f64::INFINITY };
                let f = fx.min(fy);
                for z in [0.0, h] { self.p.push([(c + r * k) as f32, (cy + r * s) as f32, z as f32]); self.p.push([(c + f * k) as f32, (cy + f * s) as f32, z as f32]); }
            }
            for k in 0..m {
                let (a, b) = (base + 4 * k, base + 4 * ((k + 1) % m));
                // below, above, in the hole, outside
                self.t.extend([[a, b, b + 1], [a, b + 1, a + 1], [a + 2, b + 3, b + 2], [a + 2, a + 3, b + 3], [a, a + 2, b + 2], [a, b + 2, b], [a + 1, b + 1, b + 3], [a + 1, b + 3, a + 3]]);
            }
        }
    }
}

/// Makes a test for a printer and a filament. `base` = the settings for both.
pub fn trial(kind: Trial, on: &Printer, of: &Filament, base: &Settings) -> Tower {
    let mut b = Build::default();
    let mut set = Settings { layer: 0.2, support: false, vary: None, bands: vec![], zones: vec![], change: vec![], brim: 0.0, hole: 0.0, iron: false, tune: base.tune.iter().copied().filter(|t| t.0 <= 0.0).collect(), swap: Swap::Hand, ..base.clone() };
    let mut floors = vec![];
    match kind {
        Trial::Heat => {
            // hot at the bottom: what has cooled once is not warmed again
            let top = (of.nozzle + 15.0).min(on.hot[0]);
            floors = (0..7).map(|k| (top - 5.0 * f64::from(k)).round()).collect();
            b.block([0.0, 0.0, 0.0], [44.0, 12.0, 1.0]);
            for (k, t) in floors.iter().enumerate() {
                let z = 1.0 + 9.0 * k as f64;
                b.block([2.0, 2.0, z], [13.0, 10.0, z + 9.0]);
                b.block([35.0, 2.0, z], [42.0, 10.0, z + 9.0]);
                b.block([2.0, 2.0, z + 7.5], [42.0, 10.0, z + 9.0]);
                b.digits(&format!("{t:.0}"), [2.7, 2.0, z + 1.5], 5.0);
                set.tune.push((z, Tune::Nozzle(*t)));
            }
        }
        Trial::Strings => {
            let from = if base.pull > 2.0 { 1.0 } else { 0.0 };
            let step = if base.pull > 2.0 { 1.0 } else { 0.2 };
            floors = (0..8).map(|k| ((from + step * f64::from(k)) * 10.0).round() / 10.0).collect();
            b.block([0.0, 0.0, 0.0], [50.0, 12.0, 1.0]);
            for (k, t) in floors.iter().enumerate() {
                let z = 1.0 + 6.0 * k as f64;
                b.block([1.5, 2.0, z], [10.5, 9.0, z + 6.0]);
                b.block([42.0, 3.0, z], [47.0, 8.0, z + 6.0]);
                // a ledge parts the floors
                b.block([1.2, 1.7, z + 5.4], [10.8, 9.3, z + 6.0]);
                b.digits(&format!("{t:.1}"), [1.9, 2.0, z + 0.9], 4.0);
                set.tune.push((z, Tune::Pull(*t)));
            }
        }
        Trial::Corners => {
            let most = if base.pull > 2.0 { 1.0 } else { 0.1 };
            floors = (0..8).map(|k| (most * f64::from(k) / 7.0 * 1000.0).round() / 1000.0).collect();
            for (k, t) in floors.iter().enumerate() {
                let z = 6.0 * k as f64;
                b.block([0.0, 0.0, z], [40.0, 40.0, z + 6.0]);
                b.digits(&format!("{}", k + 1), [18.0, 0.0, z + 1.0], 4.0);
                set.tune.push((z, Tune::Press(*t)));
            }
            (set.walls, set.top, set.bottom, set.infill) = (2, 0, 2, 0.0);
        }
        Trial::Flow => { b.block([0.0; 3], [30.0, 30.0, 16.0]); (set.walls, set.top, set.bottom, set.infill, set.feed) = (1, 0, 3, 0.0, 1.0); }
        Trial::Holes => {
            let w = [3.0, 4.0, 5.0, 6.0, 8.0, 10.0];
            let mut x = 0.0;
            let holes: Vec<(f64, f64)> = w.iter().map(|w| { let c = x + 3.0 + w / 2.0; x = c + w / 2.0; (c, *w) }).collect();
            b.drilled([x + 3.0, 20.0, 5.0], &holes);
            for (c, w) in &holes { b.digits(&format!("{w:.0}"), [c - if *w > 9.0 { 2.5 } else { 1.1 }, 0.0, 0.8], 3.4); }
        }
    }
    Tower { kind, points: b.p, tri: b.t, set, floors }
}
/// What was learned: what of the filament or the printer changes, from the floor that was best (counted from 1) or from what was measured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Learned { Nozzle(f64), Pull(f64), Press(f64), /** Times as much plastic as before. */ Feed(f64), /** Holes are made wider by so much. */ Hole(f64) }
pub fn learn(t: &Tower, answer: f64) -> Option<Learned> {
    if t.kind.measured() {
        return match t.kind {
            Trial::Flow => { let f = t.set.width / answer; (0.7..1.4).contains(&f).then_some(Learned::Feed((f * 1000.0).round() / 1000.0)) }
            _ => { let d = 5.0 - answer; (-0.3..1.0).contains(&d).then_some(Learned::Hole((d.max(0.0) * 100.0).round() / 100.0)) }
        };
    }
    let v = *t.floors.get((answer.round() as usize).checked_sub(1)?)?;
    Some(match t.kind { Trial::Heat => Learned::Nozzle(v), Trial::Strings => Learned::Pull(v), _ => Learned::Press(v) })
}
