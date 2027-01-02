//! Which side goes down. Every side a part can stand on is really sliced with the settings of now, so the numbers beside it are those of
//! the print, not a guess.
use crate::notes::{fits, spot};
use crate::settings::{Kind, Settings};
use crate::skin::{AS_DRAWN, Place, Shape, Skin, cross, dot, length, placed};
use crate::work::{Watch, slice};
use ecad_say::{Said, say, word};
use std::collections::HashMap;

type V = [f64; 3];

/// One way to lay a part down, and what comes of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Side {
    /// Turns the part as it is drawn. Moves nothing.
    pub turn: Place, pub name: &'static str,
    /// Where it breaks most easily, and how strong it is along its length against a part without layers.
    pub weak: &'static str, pub strong: f64,
    pub high: f64, pub touch: f64, /** Seconds and grams, and how much of that is support. */ pub time: f64, pub grams: f64, pub support: f64,
    /// Fits the plate, turned on it if it has to be.
    pub fits: bool, /** Easily falls over. */ pub shaky: bool,
    /// The less the better.
    pub score: f64,
}
impl Side { pub fn is(&self, turn: &Place) -> bool { self.turn[8..11].iter().zip(&turn[8..11]).map(|(a, b)| a * b).sum::<f64>() > 0.9995 } }

/// The turn that brings this direction of the drawing down. The longest way across lies along the plate.
fn down(d: V, size: V) -> Place {
    let z = d.map(|v| 0.0 - v);
    if z[2] > 0.9999 { return AS_DRAWN; }
    let long = (0..3).filter(|k| z[*k].abs() < 0.9).max_by(|a, b| size[*a].total_cmp(&size[*b])).unwrap_or(0);
    let a: V = std::array::from_fn(|k| if k == long { 1.0 } else { 0.0 });
    let q = dot(a, z);
    let x: V = std::array::from_fn(|k| a[k] - z[k] * q);
    let l = length(x).max(1e-12);
    let x = x.map(|v| v / l);
    let y = cross(z, x);
    [x[0], x[1], x[2], 0.0, y[0], y[1], y[2], 0.0, z[0], z[1], z[2], 0.0].map(|v| if v.abs() < 1e-12 { 0.0 } else { v })
}

/// The part turned like this, turned further by some degrees on the plate, and put in its middle or beside the corner that has to stay free.
pub fn laid(s: Shape, turn: &Place, deg: f64, set: &Settings) -> Place {
    let (sin, cos) = if deg % 90.0 == 0.0 { [(0.0, 1.0), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)][(deg / 90.0).rem_euclid(4.0) as usize] } else { deg.to_radians().sin_cos() };
    let t = turn;
    let mut m = [0.0; 12];
    for k in 0..3 { m[k] = t[k] * cos - t[4 + k] * sin; m[4 + k] = t[k] * sin + t[4 + k] * cos; m[8 + k] = t[8 + k]; }
    let b = around(s, &m);
    let size = [b.1[0] - b.0[0], b.1[1] - b.0[1]];
    let at = spot(size, set.brim, set.plate, set.keep).unwrap_or([(set.plate[0] - size[0]) / 2.0, (set.plate[1] - size[1]) / 2.0]);
    m[3] = at[0] - b.0[0];
    m[7] = at[1] - b.0[1];
    m[11] = -b.0[2];
    if s.tri.is_empty() { AS_DRAWN } else { m }
}
/// The box around a part that was moved.
pub fn around(s: Shape, m: &Place) -> (V, V) {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for i in s.tri.iter().flatten() { let p = placed(m, s.points[*i as usize].map(f64::from)); for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } }
    if s.tri.is_empty() { ([0.0; 3], [0.0; 3]) } else { (lo, hi) }
}

/// Much longer than the longest way through the room of the printer, and of any a little larger.
pub fn giant(s: Shape, set: &Settings) -> bool {
    let (lo, hi) = around(s, &AS_DRAWN);
    (0..3).any(|k| hi[k] - lo[k] > 1.5 * length(set.plate))
}
/// Every side a part can lie on: as it is drawn, the six main ones, and large flat faces that nothing sticks out of.
pub fn turns(s: Shape) -> Vec<Place> {
    let (lo, hi) = around(s, &AS_DRAWN);
    let size: V = std::array::from_fn(|k| hi[k] - lo[k]);
    let at = |i: u32| s.points[i as usize].map(f64::from);
    // faces in one plane are one, however many triangles they have
    let mut flat: HashMap<[i64; 4], (V, f64)> = HashMap::new();
    for t in s.tri {
        let [a, b, c] = t.map(at);
        let n = cross([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        let l = length(n);
        if l < 1e-9 { continue; }
        let q = n.map(|v| v / l);
        let e = flat.entry([(q[0] * 400.0).round() as i64, (q[1] * 400.0).round() as i64, (q[2] * 400.0).round() as i64, (dot(q, a) * 10.0).round() as i64]).or_default();
        for k in 0..3 { e.0[k] += n[k]; }
        e.1 += l / 2.0;
    }
    let mut big: Vec<(V, f64)> = flat.into_values().map(|(n, a)| { let l = length(n).max(1e-12); (n.map(|v| v / l), a) }).filter(|f| f.1 > 15.0).collect();
    big.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal)));
    big.truncate(40);
    let main: [V; 6] = [[0.0, 0.0, -1.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
    let far = |d: V| s.tri.iter().flatten().map(|i| dot(at(*i), d)).fold(f64::NEG_INFINITY, f64::max);
    // how much of it lies on the plate
    let rests = |d: V| { let f = far(d); s.tri.iter().map(|t| t.map(at)).filter(|t| t.iter().all(|p| dot(*p, d) > f - 0.05)).map(|[a, b, c]| length(cross([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]])) / 2.0).sum::<f64>() };
    let most = main.iter().map(|d| rests(*d)).fold(big.first().map_or(0.0, |b| b.1), f64::max);
    let mut out: Vec<V> = main.into_iter().enumerate().filter(|(i, d)| *i == 0 || most < 1.0 || rests(*d) > (most * 0.02).clamp(1.0, 25.0)).map(|q| q.1).collect();
    let start = out.len();
    for (d, _) in big { if out.len() >= start + 6 { break; } if !out.iter().any(|e| dot(*e, d) > 0.9995) && rests(d) > 15.0 { out.push(d); } }
    out.into_iter().map(|d| down(d, size)).collect()
}

/// How far a part reaches along a direction, seen from its middle, and the shortest and longest of all those: told by where its skin lies.
struct Reach { c: [[f64; 3]; 3], least: f64, most: f64 }
impl Reach {
    fn new(s: Shape) -> Self {
        let (mut m, mut all, mut c) = ([0.0; 3], 0.0, [[0.0; 3]; 3]);
        let each = |f: &mut dyn FnMut(f64, V)| for t in s.tri { let [a, b, c] = t.map(|i| s.points[i as usize].map(f64::from)); let l = length(cross([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]])) / 6.0; for (p, q) in [(a, b), (b, c), (c, a)] { f(l, std::array::from_fn(|k| (p[k] + q[k]) / 2.0)); } };
        each(&mut |a, p| { all += a; for k in 0..3 { m[k] += a * p[k]; } });
        if all <= 0.0 { return Self { c, least: 1.0, most: 1.0 }; }
        let m = m.map(|v| v / all);
        each(&mut |a, p| for i in 0..3 { for j in 0..3 { c[i][j] += a / all * (p[i] - m[i]) * (p[j] - m[j]); } });
        // the three main lengths of a symmetrical table of numbers
        let q = (c[0][0] + c[1][1] + c[2][2]) / 3.0;
        let off = c[0][1].powi(2) + c[0][2].powi(2) + c[1][2].powi(2);
        let p = (((c[0][0] - q).powi(2) + (c[1][1] - q).powi(2) + (c[2][2] - q).powi(2) + 2.0 * off) / 6.0).sqrt();
        if p < 1e-9 { return Self { c, least: q.sqrt(), most: q.sqrt() }; }
        let b: [V; 3] = std::array::from_fn(|i| std::array::from_fn(|j| (c[i][j] - if i == j { q } else { 0.0 }) / p));
        let r = (dot(b[0], cross(b[1], b[2])) / 2.0).clamp(-1.0, 1.0).acos() / 3.0;
        let (a, z) = (q + 2.0 * p * r.cos(), q + 2.0 * p * (r + std::f64::consts::TAU / 3.0).cos());
        Self { c, least: z.max(0.0).sqrt(), most: a.max(1e-12).sqrt() }
    }
    fn along(&self, d: V) -> f64 { (0..3).map(|i| d[i] * dot(self.c[i], d)).sum::<f64>().max(0.0).sqrt() }
    /// Long or flat, so that it matters which way its layers lie.
    fn slim(&self) -> bool { self.most > 1.6 * self.least }
    /// 0 where the layers lie along the part, 1 where they lie across it.
    fn across(&self, z: V) -> f64 { if self.slim() { ((self.along(z) - self.least) / (self.most - self.least)).clamp(0.0, 1.0).powi(2) } else { 0.0 } }
    fn weak(&self, z: V) -> &'static str {
        let e = self.along(z);
        if !self.slim() { return word!("between its layers"); }
        if e > 0.93 * self.most { return word!("along its length"); }
        if e < self.least * 1.12 { return word!("through its thickness"); }
        // a main direction of the part is one it does not lean out of
        let q: V = std::array::from_fn(|i| dot(self.c[i], z) - e * e * z[i]);
        if length(q) < 0.08 * self.most * self.most { word!("across its width") } else { word!("at an angle") }
    }
}

/// What comes of one side. `z` = how well one layer of the filament holds on the next. None when it was stopped.
pub fn weigh(s: Shape, turn: &Place, set: &Settings, z: f64, watch: &Watch) -> Option<Side> {
    let place = laid(s, turn, 0.0, set);
    let p = slice(s, Some(&place), set, watch)?;
    let up = [turn[8], turn[9], turn[10]];
    let r = Reach::new(s);
    let (lo, hi) = around(s, &AS_DRAWN);
    let size: V = std::array::from_fn(|k| hi[k] - lo[k]);
    let most = size.iter().copied().fold(0.0, f64::max);
    let flat = size[2] < most * 0.5;
    let long = (0..3).max_by(|a, b| size[*a].total_cmp(&size[*b])).unwrap_or(0);
    let name = if up[2] > 0.999 { if flat { word!("Flat on its back") } else { word!("As it is drawn") } } else if up[2] < -0.999 { if flat { word!("Flat on its face") } else { word!("Upside down") } } else if up[long].abs() > 0.97 && r.slim() { word!("Standing on end") } else if up[2].abs() < 0.03 { word!("On its side") } else { word!("Tilted") };
    let high = p.hi[2] - p.lo[2];
    let skin = Skin::new(s, Some(&place), set.plate);
    let fits = high <= set.plate[2] && (0..180).step_by(3).any(|a| fits(std::slice::from_ref(&skin), a as f64, set));
    let strong = 1.0 - (1.0 - z) * r.across(up);
    // a high part needs a broad foot
    let need = (high * high / 36.0).max(25.0);
    let shaky = p.touch < need;
    let support = p.set.grams(p.sum(Kind::Support).vol);
    let score = p.time / 3600.0 + support * 0.06 + (1.0 - strong) * 4.0 + if shaky { 0.5 + 2.0 * (1.0 - p.touch / need) } else { 0.0 } + if fits { 0.0 } else { 50.0 };
    Some(Side { turn: *turn, name, weak: r.weak(up), strong, high, touch: p.touch, time: p.time, grams: p.grams(), support, fits, shaky, score })
}

/// The best side as far as it can be told without slicing: by what hangs, what touches the plate, how high it is and how its layers lie.
pub fn guess(s: Shape, set: &Settings, z: f64) -> Place {
    let r = Reach::new(s);
    let lean = -set.angle.to_radians().sin();
    let cost = |turn: &Place| {
        let (lo, hi) = around(s, &laid(s, turn, 0.0, set));
        let (high, low) = (hi[2] - lo[2], around(s, turn).0[2]);
        let (mut touch, mut below) = (0.0, 0.0);
        for t in s.tri {
            let [a, b, c] = t.map(|i| placed(turn, s.points[i as usize].map(f64::from)));
            let n = cross([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
            let l = length(n);
            if l < 1e-9 || n[2] >= 0.0 { continue; }
            if a[2].max(b[2]).max(c[2]) < low + 0.05 { touch += l / 2.0; } else if n[2] / l < lean { below += -n[2] / 2.0 * ((a[2] + b[2] + c[2]) / 3.0 - low); }
        }
        // a support is mostly air: its strands take about a fifth of the room under what hangs
        let hold = if set.support { set.grams(below * 0.2) * 0.1 } else { below / 2000.0 };
        let need = (high * high / 36.0).max(25.0);
        let fits = (0..180).step_by(15).any(|a| { let (lo, hi) = around(s, &laid(s, turn, f64::from(a), set)); (0..3).all(|k| hi[k] - lo[k] <= set.plate[k]) });
        hold + high * 0.008 + (1.0 - z) * r.across([turn[8], turn[9], turn[10]]) * 4.0 + if touch < need { 0.5 + 2.0 * (1.0 - touch / need) } else { 0.0 } + if fits { 0.0 } else { 50.0 } - if *turn == AS_DRAWN { 0.05 } else { 0.0 }
    };
    turns(s).into_iter().map(|t| (cost(&t), t)).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(AS_DRAWN, |q| q.1)
}

/// The best first. As it is drawn wins where another one is hardly better.
pub fn rank(all: &mut [Side]) { let v = |s: &Side| s.score - if s.is(&AS_DRAWN) { 0.03 + s.time / 3600.0 * 0.02 } else { 0.0 }; all.sort_by(|a, b| v(a).total_cmp(&v(b))); }
/// The best few to choose from, and the one that is chosen now. What comes to the same is there once.
pub fn few(all: &[Side], n: usize, now: &Place) -> Vec<usize> {
    let same = |a: &Side, b: &Side| (a.time / b.time.max(1.0) - 1.0).abs() < 0.01 && (a.support - b.support).abs() < 0.1 && (a.touch / b.touch.max(1.0) - 1.0).abs() < 0.02 && (a.strong - b.strong).abs() < 0.02;
    let mut out: Vec<usize> = vec![];
    for (i, s) in all.iter().enumerate() { if out.len() < n && !out.iter().any(|k| same(&all[*k], s)) { out.push(i); } }
    if let Some(i) = all.iter().position(|s| s.is(now)) && !out.contains(&i) { match out.iter().position(|k| same(&all[*k], &all[i])) { Some(k) => out[k] = i, None if out.len() < n => out.push(i), None => if let Some(l) = out.last_mut() { *l = i; } } }
    out
}
/// Why the first one is the best.
pub fn why(all: &[Side]) -> Said {
    let Some((best, rest)) = all.split_first() else { return Said::default() };
    if rest.is_empty() { return say!("It is the only side it can stand on."); }
    let mut l = vec![];
    if best.support < 0.3 && rest.iter().any(|s| s.support > 1.0) { l.push(say!("needs no support")); } else if rest.iter().any(|s| s.support > best.support + 2.0) && rest.iter().all(|s| best.support <= s.support + 0.5) { l.push(say!("needs the least support")); }
    if rest.iter().any(|s| s.time > best.time * 1.05) && rest.iter().all(|s| best.time <= s.time * 1.02) { l.push(say!("is done first")); }
    if rest.iter().any(|s| s.touch < best.touch * 0.9) && rest.iter().all(|s| best.touch >= s.touch * 0.999) { l.push(say!("holds best on the plate")); }
    if rest.iter().any(|s| s.strong < best.strong - 0.05) { l.push(say!("is strongest along the part")); }
    match &l[..] { [] if rest.iter().all(|s| (s.score - best.score).abs() < 0.1) => say!("All sides come to about the same"), [] => say!("has the best balance"), [a] => a.clone(), [a, b] => say!("{a} and {b}"), [a, b, c] => say!("{a}, {b} and {c}"), [a, b, c, d, ..] => say!("{a}, {b}, {c} and {d}") }.sentence()
}
