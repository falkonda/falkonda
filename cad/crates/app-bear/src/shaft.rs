//! Shafts with steps: how they bend and twist under their loads, where they are weak, how fast they may turn, and a shape proposed from what
//! has to sit on them. A row of beams that also shear (Timoshenko), in two planes; the strength is that of `notch`.
use crate::line::{ring, second, solve};
use crate::notch::{Cut, Notch, Safe, safe};
use crate::stuff::Steel;
use std::f64::consts::PI;

/// A piece of the same width, with its bore; `round`: the radius where it meets the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece { pub long: f64, pub d: f64, pub bore: f64, pub round: f64 }
/// Something cut into it or pressed on it, at a place from its left end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark { pub at: f64, pub notch: Notch }
/// What acts on it at a place. Forces across in two directions, along it to the right; a twist around it; moments that bend it in both planes; and a
/// mass that hangs on it, in kg, for the speed at which it begins to whip.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load { pub at: f64, pub across: [f64; 2], pub along: f64, pub twist: f64, pub bend: [f64; 2], pub mass: f64 }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Support { pub at: f64, /** Takes what pushes along. */ pub along: bool }

#[derive(Clone, Debug, PartialEq)]
pub struct Shaft { pub pieces: Vec<Piece>, pub marks: Vec<Mark>, pub loads: Vec<Load>, pub supports: Vec<Support> }

/// How it is used.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Use {
    /// It turns under loads that stand still, so that each fibre is pulled and pushed. Otherwise the loads only come and go.
    pub turns: bool,
    /// How much of the twist swings: 0 steady, 0.5 on and off, 1 to and fro.
    pub swings: f64,
    /// Shocks all the time, and the most that comes once in a while, both as factors.
    pub shock: f64,
    pub peak: f64,
    pub rough: f64,
    /// It gives way to shearing too. Books leave that out.
    pub shears: bool,
}
impl Default for Use { fn default() -> Self { Self { turns: true, swings: 0.5, shock: 1.0, peak: 1.5, rough: 6.3, shears: true } } }

/// A place along it: what goes through, and how it lies.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point { pub at: f64, /** Bending in both planes, twist, along. */ pub bend: [f64; 2], pub twist: f64, pub along: f64, pub shear: [f64; 2], /** mm and radians out of its line. */ pub sag: [f64; 2], pub tilt: [f64; 2] }
impl Point {
    pub fn bends(&self) -> f64 { self.bend[0].hypot(self.bend[1]) }
    pub fn sags(&self) -> f64 { self.sag[0].hypot(self.sag[1]) }
    pub fn tilts(&self) -> f64 { self.tilt[0].hypot(self.tilt[1]) }
}
/// A place where it might break.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place { pub at: f64, pub d: f64, pub notch: Notch, pub safe: Safe, pub cut: Cut }
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub line: Vec<Point>,
    /// What each support takes: across in both planes, and along.
    pub holds: Vec<[f64; 3]>,
    pub places: Vec<Place>,
    /// Degrees between its two ends.
    pub twisted: f64,
    /// The speeds at which it whips, turns a minute, the slowest first.
    pub whips: Vec<f64>,
    pub mass: f64,
}

/// One way it bends: a node has a shift and a tilt.
struct Beam { at: Vec<f64>, stiff: Vec<Vec<f64>>, mass: Vec<Vec<f64>>, held: Vec<usize> }

impl Shaft {
    pub fn long(&self) -> f64 { self.pieces.iter().map(|p| p.long).sum() }
    /// The piece at a place; at a step the one to the right, or the left one where `left`.
    pub fn piece(&self, x: f64, left: bool) -> Piece {
        let mut z = 0.0;
        for p in &self.pieces { z += p.long; if x < z - 1e-9 || left && x < z + 1e-9 { return *p; } }
        self.pieces[self.pieces.len() - 1]
    }
    /// Where the pieces meet: the place, the piece left and right of it.
    pub fn steps(&self) -> Vec<(f64, Piece, Piece)> { let mut z = 0.0; self.pieces.windows(2).map(|w| { z += w[0].long; (z, w[0], w[1]) }).collect() }
    /// Something is wrong with what was said.
    pub fn fault(&self) -> Option<Fault> {
        let l = self.long();
        if self.pieces.is_empty() || self.pieces.iter().any(|p| !(p.long > 0.0 && p.d > 0.0 && p.bore >= 0.0 && p.bore < p.d)) { return Some(Fault::Shape); }
        if self.supports.iter().any(|s| s.at < -1e-9 || s.at > l + 1e-9) || self.loads.iter().any(|s| s.at < -1e-9 || s.at > l + 1e-9) { return Some(Fault::Outside); }
        let mut at: Vec<f64> = self.supports.iter().map(|s| s.at).collect();
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        if at.len() < 2 { return Some(Fault::Loose); }
        None
    }
    fn beam(&self, s: &Steel, u: &Use, fine: usize) -> Beam {
        let l = self.long();
        let mut at: Vec<f64> = vec![0.0, l];
        at.extend(self.steps().iter().map(|s| s.0));
        at.extend(self.loads.iter().map(|x| x.at).chain(self.supports.iter().map(|x| x.at)).chain(self.marks.iter().map(|x| x.at)).map(|x| x.clamp(0.0, l)));
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
        let most = l / fine.max(4) as f64;
        let mut all = vec![at[0]];
        for w in at.windows(2) { let n = ((w[1] - w[0]) / most).ceil().max(1.0) as usize; for i in 1..=n { all.push(w[0] + (w[1] - w[0]) * i as f64 / n as f64); } }
        let n = all.len() * 2;
        let (mut stiff, mut mass) = (vec![vec![0.0; n]; n], vec![vec![0.0; n]; n]);
        for (i, w) in all.windows(2).enumerate() {
            let h = w[1] - w[0];
            let p = self.piece(0.5 * (w[0] + w[1]), false);
            let ei = s.stiff * second(p.d, p.bore);
            let hollow = p.bore / p.d;
            // the share of a round section that carries a shearing force (Cowper)
            let m2 = hollow * hollow;
            let kappa = 6.0 * 1.3 * (1.0 + m2).powi(2) / ((7.0 + 6.0 * 0.3) * (1.0 + m2).powi(2) + (20.0 + 12.0 * 0.3) * m2);
            let phi = if u.shears { 12.0 * ei / (kappa * s.shear() * ring(p.d, p.bore) * h * h) } else { 0.0 };
            let k = ei / ((1.0 + phi) * h.powi(3));
            let ke = [[12.0, 6.0 * h, -12.0, 6.0 * h], [6.0 * h, (4.0 + phi) * h * h, -6.0 * h, (2.0 - phi) * h * h], [-12.0, -6.0 * h, 12.0, -6.0 * h], [6.0 * h, (2.0 - phi) * h * h, -6.0 * h, (4.0 + phi) * h * h]];
            // in tonnes, so that N, mm and s go together
            let m = s.dense * 1e-9 * ring(p.d, p.bore) * h / 420.0;
            let me = [[156.0, 22.0 * h, 54.0, -13.0 * h], [22.0 * h, 4.0 * h * h, 13.0 * h, -3.0 * h * h], [54.0, 13.0 * h, 156.0, -22.0 * h], [-13.0 * h, -3.0 * h * h, -22.0 * h, 4.0 * h * h]];
            for a in 0..4 { for b in 0..4 { stiff[2 * i + a][2 * i + b] += k * ke[a][b]; mass[2 * i + a][2 * i + b] += m * me[a][b]; } }
        }
        let near = |x: f64| (0..all.len()).min_by(|a, b| (all[*a] - x).abs().total_cmp(&(all[*b] - x).abs())).unwrap_or(0);
        for q in self.loads.iter().filter(|q| q.mass > 0.0) { let i = near(q.at) * 2; mass[i][i] += q.mass * 1e-3; }
        let held = self.supports.iter().map(|x| near(x.at) * 2).collect();
        Beam { at: all, stiff, mass, held }
    }
    /// How it bends under what acts on it.
    pub fn bend(&self, s: &Steel, u: &Use, fine: usize) -> Option<(Vec<Point>, Vec<[f64; 3]>)> {
        if self.fault().is_some() { return None; }
        let b = self.beam(s, u, fine);
        let n = b.stiff.len();
        let near = |x: f64| (0..b.at.len()).min_by(|p, q| (b.at[*p] - x).abs().total_cmp(&(b.at[*q] - x).abs())).unwrap_or(0);
        let mut line: Vec<Point> = b.at.iter().map(|x| Point { at: *x, ..Point::default() }).collect();
        let mut holds = vec![[0.0; 3]; self.supports.len()];
        let mut k = b.stiff.clone();
        for h in &b.held { k[*h].fill(0.0); k[*h][*h] = 1.0; }
        for plane in 0..2 {
            let mut f = vec![0.0; n];
            for q in &self.loads { let i = near(q.at) * 2; f[i] += q.across[plane]; f[i + 1] += q.bend[plane]; }
            let was = f.clone();
            for h in &b.held { f[*h] = 0.0; }
            let x = solve(k.clone(), f)?;
            for (i, p) in line.iter_mut().enumerate() { p.sag[plane] = x[2 * i]; p.tilt[plane] = x[2 * i + 1]; }
            for (j, h) in b.held.iter().enumerate() { holds[j][plane] = b.stiff[*h].iter().zip(&x).map(|(k, x)| k * x).sum::<f64>() - was[*h]; }
        }
        let along: f64 = self.loads.iter().map(|q| q.along).sum();
        let takers = self.supports.iter().filter(|s| s.along).count();
        for (h, s) in holds.iter_mut().zip(&self.supports) { if s.along { h[2] = -along / takers as f64; } }
        // what goes through by what lies left of it, just before and just after each place
        for p in &mut line {
            for q in self.loads.iter().filter(|q| q.at < p.at - 1e-7) { for i in 0..2 { p.bend[i] += q.across[i] * (p.at - q.at) - q.bend[i]; p.shear[i] += q.across[i]; } p.twist += q.twist; p.along -= q.along; }
            for (q, h) in self.supports.iter().zip(&holds).filter(|(q, _)| q.at < p.at - 1e-7) { for (i, h) in h.iter().take(2).enumerate() { p.bend[i] += h * (p.at - q.at); p.shear[i] += h; } p.along -= h[2]; }
        }
        Some((line, holds))
    }
    /// How a section is loaded: the larger of both sides of a place, as swing and middle.
    fn cut(&self, line: &[Point], x: f64, u: &Use) -> Cut {
        let i = line.iter().position(|p| (p.at - x).abs() < 1e-6).unwrap_or_else(|| (0..line.len()).min_by(|a, b| (line[*a].at - x).abs().total_cmp(&(line[*b].at - x).abs())).unwrap_or(0));
        let (p, q) = (line[i], line[(i + 1).min(line.len() - 1)]);
        let (m, t, n) = (p.bends().max(if i + 1 < line.len() && (q.at - x).abs() < 1e-6 { q.bends() } else { 0.0 }) * u.shock, p.twist.abs().max(q.twist.abs()) * u.shock, if p.along.abs() > q.along.abs() { p.along } else { q.along } * u.shock);
        Cut { along: (0.0, n), bend: if u.turns { (m, 0.0) } else { (m / 2.0, m / 2.0) }, twist: (t * u.swings.min(1.0), t * (1.0 - u.swings.min(1.0))) }
    }
    /// Everything about it.
    pub fn check(&self, s: &Steel, u: &Use) -> Option<Found> {
        let (line, holds) = self.bend(s, u, 60)?;
        let thick = self.pieces.iter().map(|p| p.d).fold(0.0, f64::max);
        let mut places: Vec<Place> = Vec::new();
        let mut put = |at: f64, d: f64, bore: f64, notch: Notch| { let cut = self.cut(&line, at, u); places.push(Place { at, d, notch, cut, safe: safe(s, &cut, d, bore, thick, notch, u.rough, u.peak / u.shock.max(1e-9)) }); };
        for (x, a, b) in self.steps() {
            let (thin, big) = if a.d < b.d { (a, b) } else { (b, a) };
            if big.d - thin.d > 1e-6 { put(x, thin.d, thin.bore.max(big.bore), Notch::Shoulder { r: a.round, big: big.d }); }
        }
        for m in &self.marks {
            let (l, r) = (self.piece(m.at, true), self.piece(m.at, false));
            let p = if l.d <= r.d { l } else { r };
            let d = match m.notch { Notch::Ring { deep, .. } | Notch::Round { deep, .. } => p.d - 2.0 * deep, _ => p.d };
            if d > p.bore { put(m.at, d, p.bore, m.notch); }
        }
        // and where a smooth piece has the most to bear
        let mut z = 0.0;
        for p in &self.pieces {
            if let Some(q) = line.iter().filter(|q| q.at >= z - 1e-9 && q.at <= z + p.long + 1e-9).max_by(|a, b| a.bends().total_cmp(&b.bends())) && (q.bends() > 0.0 || q.twist != 0.0) { put(q.at, p.d, p.bore, Notch::Smooth); }
            z += p.long;
        }
        places.sort_by(|a, b| a.safe.endless.min(a.safe.still).total_cmp(&b.safe.endless.min(b.safe.still)));
        let g = s.shear();
        let twisted = line.windows(2).map(|w| { let p = self.piece(0.5 * (w[0].at + w[1].at), false); w[1].twist * (w[1].at - w[0].at) / (g * 2.0 * second(p.d, p.bore)) }).sum::<f64>().to_degrees();
        let mass = self.pieces.iter().map(|p| ring(p.d, p.bore) * p.long * s.dense * 1e-6).sum();
        Some(Found { line, holds, places, twisted, whips: self.whips(s, u, 2), mass })
    }
    /// The speeds at which it whips, by turning the smallest answer of K·x = ω²·M·x out again and again.
    pub fn whips(&self, s: &Steel, u: &Use, count: usize) -> Vec<f64> {
        let b = self.beam(s, u, 24);
        let n = b.stiff.len();
        let mut k = b.stiff;
        for h in &b.held { for (i, row) in k.iter_mut().enumerate() { row[*h] = f64::from(u8::from(i == *h)); } k[*h].fill(0.0); k[*h][*h] = 1.0; }
        // the answers to every single force once, so that each turn is a sum
        let times = |m: &[Vec<f64>], x: &[f64]| m.iter().map(|r| r.iter().zip(x).map(|(a, b)| a * b).sum::<f64>()).collect::<Vec<_>>();
        let mut found: Vec<(f64, Vec<f64>)> = Vec::new();
        for c in 0..count {
            let mut x: Vec<f64> = (0..n).map(|i| if i % 2 == 0 { (1.0 + i as f64 * (1.3 + c as f64)).sin() + 0.3 } else { 0.0 }).collect();
            let mut w2 = 0.0;
            for _ in 0..40 {
                for (_, v) in &found { let p: f64 = times(&b.mass, v).iter().zip(&x).map(|(a, b)| a * b).sum(); for (x, v) in x.iter_mut().zip(v) { *x -= p * v; } }
                let mut f = times(&b.mass, &x);
                for h in &b.held { f[*h] = 0.0; }
                let Some(y) = solve(k.clone(), f.clone()) else { return Vec::new() };
                let my = times(&b.mass, &y);
                let (a, m): (f64, f64) = (y.iter().zip(&f).map(|(a, b)| a * b).sum(), y.iter().zip(&my).map(|(a, b)| a * b).sum());
                if m.is_nan() || m <= 0.0 { return Vec::new(); }
                let new = a / m;
                x = y.iter().map(|v| v / m.sqrt()).collect();
                let done = (new - w2).abs() < 1e-7 * new;
                w2 = new;
                if done { break; }
            }
            found.push((w2, x));
        }
        found.into_iter().map(|(w2, _)| w2.max(0.0).sqrt() * 30.0 / PI).collect()
    }
    pub fn at<'a>(&self, line: &'a [Point], x: f64) -> Option<&'a Point> { line.iter().min_by(|a, b| (a.at - x).abs().total_cmp(&(b.at - x).abs())) }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault { /** A piece without length or width. */ Shape, /** A load or a bearing beside the shaft. */ Outside, /** Fewer than two bearings. */ Loose }

/// What has to sit on a new shaft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sits { /** A rolling bearing. */ Bearing, /** A gear, a pulley or a lever, with a key. */ Keyed, /** The same, pressed on. */ Pressed, /** The end that goes into a coupling or a motor, with a key. */ End }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat { pub sits: Sits, pub at: f64, pub wide: f64, /** What acts there; its place is that of the seat. */ pub load: Load, /** How far it may tilt, in radians; 0: no matter. */ pub tilt: f64, /** It has to be exactly that wide; 0: proposed. */ pub d: f64, pub fixed: bool }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal { pub safe: f64, pub speed: f64, /** As far as it may sag, in parts of the distance between its bearings. */ pub sag: f64 }
impl Default for Goal { fn default() -> Self { Self { safe: 1.5, speed: 1500.0, sag: 1.0 / 3000.0 } } }

/// The widths of bearings' bores, and those of everything else (the usual ones of DIN 323).
pub const BORES: &[f64] = &[3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 12.0, 15.0, 17.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 55.0, 60.0, 65.0, 70.0, 75.0, 80.0, 85.0, 90.0, 95.0, 100.0];
const USUAL: &[f64] = &[3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 15.0, 16.0, 17.0, 18.0, 19.0, 20.0, 22.0, 24.0, 25.0, 28.0, 30.0, 32.0, 35.0, 38.0, 40.0, 42.0, 45.0, 48.0, 50.0, 52.0, 55.0, 58.0, 60.0, 63.0, 65.0, 70.0, 75.0, 80.0, 85.0, 90.0, 95.0, 100.0, 105.0, 110.0, 115.0, 120.0, 125.0, 130.0, 140.0, 150.0, 160.0];
/// The radius in a corner that the chamfer of a bearing or a hub clears.
pub fn corner(d: f64) -> f64 { match d { d if d <= 9.0 => 0.2, d if d <= 17.0 => 0.3, d if d <= 25.0 => 0.6, d if d <= 50.0 => 1.0, d if d <= 80.0 => 1.5, _ => 2.0 } }
/// How much wider the next piece has to be, so that what sits there has something to lean on.
pub fn lean(d: f64) -> f64 { (d * 1.12).max(d + 2.0 * corner(d) + 1.0).max(d + 1.0) }
fn up(list: &[f64], d: f64) -> f64 { list.iter().find(|x| **x >= d - 1e-9).copied().unwrap_or(d.ceil()) }

/// Which seat is the thickest: from it the shaft gets thinner to both ends, so that everything can be pushed on.
fn top(seats: &[Seat]) -> usize {
    let x = |s: &Seat| s.at;
    let (a, b) = (seats.iter().find(|s| s.sits == Sits::Bearing).map_or(0.0, x), seats.iter().rfind(|s| s.sits == Sits::Bearing).map_or(0.0, x));
    let inner: Vec<usize> = (0..seats.len()).filter(|i| seats[*i].sits != Sits::Bearing && seats[*i].at > a && seats[*i].at < b).collect();
    let force = |i: &usize| seats[*i].load.across[0].hypot(seats[*i].load.across[1]) * (seats[*i].at - a).min(b - seats[*i].at).max(0.0);
    inner.iter().copied().max_by(|p, q| force(p).total_cmp(&force(q))).unwrap_or_else(|| { let m = seats.iter().position(|s| s.at >= (a + b) / 2.0).unwrap_or(0); m.saturating_sub(1) })
}
/// A shaft with these widths for its seats: each seat reaches from the shoulder before it to its own end, and the thickest has a collar beside it.
pub fn shape(seats: &[Seat], d: &[f64]) -> Shaft {
    let n = seats.len();
    let t = top(seats);
    let (lo, hi) = (|i: usize| seats[i].at - seats[i].wide / 2.0, |i: usize| seats[i].at + seats[i].wide / 2.0);
    let start = lo(0);
    let mut pieces: Vec<Piece> = Vec::new();
    let mut z = start;
    let mut put = |to: f64, d: f64, z: &mut f64| { if to - *z > 1e-6 { match pieces.last_mut() { Some(p) if (p.d - d).abs() < 1e-9 => p.long += to - *z, _ => pieces.push(Piece { long: to - *z, d, bore: 0.0, round: 0.0 }) } *z = to; } };
    for (i, d) in d.iter().enumerate().take(t + 1) { put(hi(i), *d, &mut z); }
    if t + 1 < n { put(lo(t + 1), up(USUAL, lean(d[t].max(d[t + 1]))), &mut z); }
    for (i, d) in d.iter().enumerate().take(n).skip(t + 1) { put(if i + 1 < n { lo(i + 1) } else { hi(i) }, *d, &mut z); }
    for i in 1..pieces.len() { let thin = pieces[i - 1].d.min(pieces[i].d); pieces[i - 1].round = corner(thin).min((pieces[i - 1].d - pieces[i].d).abs() / 2.0); }
    let mut marks = Vec::new();
    for s in seats {
        let x = s.at - start;
        match s.sits {
            Sits::Keyed | Sits::End => marks.push(Mark { at: x, notch: Notch::Key { two: false } }),
            Sits::Pressed | Sits::Bearing => marks.push(Mark { at: x, notch: Notch::Press }),
        }
    }
    Shaft { pieces, marks, loads: seats.iter().filter(|s| s.load != Load { at: s.load.at, ..Load::default() }).map(|s| Load { at: s.at - start, ..s.load }).collect(), supports: seats.iter().filter(|s| s.sits == Sits::Bearing).map(|s| Support { at: s.at - start, along: s.fixed }).collect() }
}
/// What a shaft lacks: which seat, and how much wider it should get.
fn worst(seats: &[Seat], sh: &Shaft, s: &Steel, u: &Use, g: &Goal) -> Option<Vec<(usize, f64)>> {
    let (line, _) = sh.bend(s, u, 24)?;
    let thick = sh.pieces.iter().map(|p| p.d).fold(0.0, f64::max);
    let start = seats[0].at - seats[0].wide / 2.0;
    let near = |x: f64| (0..seats.len()).min_by(|a, b| (seats[*a].at - start - x).abs().total_cmp(&(seats[*b].at - start - x).abs())).unwrap_or(0);
    let mut grow: Vec<(usize, f64)> = Vec::new();
    let mut look = |at: f64, d: f64, n: Notch, who: usize| { let q = safe(s, &sh.cut(&line, at, u), d, 0.0, thick, n, u.rough, u.peak / u.shock.max(1e-9)); let f = (q.endless / g.safe).min(q.still / g.safe); if f < 1.0 { grow.push((who, f.powf(-1.0 / 3.0))); } };
    for (x, a, b) in sh.steps() {
        let (thin, big) = if a.d < b.d { (a, b) } else { (b, a) };
        // the seat whose end this is
        let who = (0..seats.len()).filter(|i| { let p = sh.piece(seats[*i].at - start, false); (p.d - thin.d).abs() < 1e-9 }).min_by(|p, q| (seats[*p].at - start - x).abs().total_cmp(&(seats[*q].at - start - x).abs())).unwrap_or_else(|| near(x));
        look(x, thin.d, Notch::Shoulder { r: a.round, big: big.d }, who);
    }
    for m in &sh.marks { look(m.at, sh.piece(m.at, false).d, m.notch, near(m.at)); }
    // stiffness: by the fourth power of the widths, all of them together
    let span = sh.supports.last().map_or(1.0, |s| s.at) - sh.supports.first().map_or(0.0, |s| s.at);
    let mut soft = 1.0f64;
    for (q, p) in seats.iter().filter_map(|q| sh.at(&line, q.at - start).map(|p| (q, p))) {
        if q.tilt > 0.0 { soft = soft.max(p.tilts() / q.tilt); }
        if q.sits != Sits::Bearing && g.sag > 0.0 { soft = soft.max(p.sags() / (g.sag * span.abs().max(1e-9))); }
    }
    if grow.is_empty() && soft <= 1.0 && g.speed > 0.0 && let Some(w) = sh.whips(s, u, 1).first() && *w < 1.25 * g.speed { soft = (1.25 * g.speed / w).powi(2); }
    if soft > 1.0 { for i in 0..seats.len() { grow.push((i, soft.powf(0.25).max(1.001))); } }
    Some(grow)
}
/// A shaft for what sits on it: thin at first, then thicker where it is weak, until it holds, stays straight enough and doesn't whip.
pub fn pick(seats: &[Seat], s: &Steel, u: &Use, g: &Goal) -> Option<Shaft> {
    if seats.iter().filter(|s| s.sits == Sits::Bearing).count() < 2 { return None; }
    let mut seats = seats.to_vec();
    seats.sort_by(|a, b| a.at.total_cmp(&b.at));
    let t = top(&seats);
    let twist = { let mut sum = 0.0f64; seats.iter().map(|q| { sum += q.load.twist; sum.abs() }).fold(0.0, f64::max) };
    let least = (16.0 * twist * u.shock * g.safe / (PI * s.twisted().min(s.yields / 3f64.sqrt()))).cbrt().max(3.0);
    let list = |q: &Seat| if q.sits == Sits::Bearing { BORES } else { USUAL };
    let settle = |d: &mut [f64]| {
        for (i, q) in seats.iter().enumerate() { d[i] = if q.d > 0.0 { q.d } else { up(list(q), d[i]) }; }
        for i in 1..=t { if seats[i].d <= 0.0 { d[i] = up(list(&seats[i]), d[i].max(lean(d[i - 1]))); } }
        for i in (t + 1..seats.len().saturating_sub(1)).rev() { if seats[i].d <= 0.0 { d[i] = up(list(&seats[i]), d[i].max(lean(d[i + 1]))); } }
    };
    let mut d = vec![least * 0.8; seats.len()];
    settle(&mut d);
    for _ in 0..80 {
        let sh = shape(&seats, &d);
        let grow = worst(&seats, &sh, s, u, g)?;
        if grow.is_empty() { return Some(sh); }
        let was = d.clone();
        for (i, f) in grow { let next = was[i] * f.min(1.5); let l = list(&seats[i]); d[i] = d[i].max(next.max(up(l, was[i] * 1.0001).min(next.max(was[i] + 0.01)))); }
        settle(&mut d);
        if d == was { return None; }
        if d.iter().any(|d| *d > 320.0) { return None; }
    }
    None
}
