//! What a body on its cells answers when it is moved or warmed: forces for movements, heat flows for temperatures.
//!
//! `C` is 3 for movements and 1 for temperatures. Nothing here is stored as one large matrix: every cell is worked out
//! when it is needed. Only the copy with straight functions, which helps to solve the whole, is written down.
use crate::blocks::{self, B, Ladder, Matrix, Smooth, Turns};
use crate::cells::{Cells, P, Spot, dot};
use crate::shape::{self, CUT, FULL, Four, Line};
use rayon::prelude::*;

/// What a material does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Law {
    /// Lamé's two numbers, N/mm².
    Elastic { lambda: f64, mu: f64 },
    /// W/(mm K)
    Heat { k: f64 },
}
impl Law {
    pub fn elastic(e: f64, nu: f64) -> Law { Law::Elastic { lambda: e * nu / (1.0 + nu) / (1.0 - 2.0 * nu), mu: e / 2.0 / (1.0 + nu) } }
    /// How stiff it is, as one number.
    pub fn size(self) -> f64 { match self { Law::Elastic { lambda, mu } => 2.0 * mu + lambda.min(2.0 * mu), Law::Heat { k } => k } }
    /// Stress or flow from the slopes of the field, `g[component][direction]`.
    #[inline(always)]
    pub fn flow<const C: usize>(self, g: &[P; C]) -> [P; C] {
        match self {
            Law::Heat { k } => g.map(|g| g.map(|v| v * k)),
            Law::Elastic { lambda, mu } => { let t = lambda * (0..C).map(|c| g[c][c]).sum::<f64>(); let mut s = [[0.0; 3]; C]; for a in 0..C { for b in 0..C { s[a][b] = mu * (g[a][b] + g[b][a]); } s[a][a] += t; } s }
        }
    }
}

/// One body: its cells, its material, and the number of its first node.
pub struct Body<'a> { pub cells: &'a Cells, pub law: Law, pub start: usize }

/// How a place is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grip { /** In all directions. */ All, /** It can slide along the surface. */ Slides, /** It can only slide along this direction, one long. */ Along(P), /** Two bodies that do not touch here now, but may: that nothing pushes there is asked for, so that touching and not touching go into each other without a step. */ Free }

/// A place where the field is given, or where two bodies are one.
#[derive(Clone, Debug)]
pub struct Bond { pub a: (u32, Spot), /** Body, element, place in the cell. */ pub b: Option<(u32, u32, P)>, pub grip: Grip, /** What it is held at; between two bodies, how far the first one is past the second. */ pub to: [f64; 3], /** How far down in the material: 1 unless the joint lets heat through badly, mm² K/W. */ pub gap: f64, /** How stiffly friction holds along the face, N/mm³. It is counted from `to`, too. */ pub drags: f64 }
/// A place where the air takes heat away: W/(mm² K).
pub struct Film { pub body: u32, pub spot: Spot, pub air: f64 }

/// How strongly a held place is held, and how strongly the fields of neighbouring cells are kept alike. Tried on the cases of
/// `tests/known.rs`: less makes the sums slow, more makes thin parts too stiff and the stress at the surface worse.
const PENALTY: f64 = 50.0;
const GHOST: f64 = 0.005;
/// Sums over a side of a cell of the products of the three functions.
const SIDE: [[f64; 3]; 3] = [[4.0 / 30.0, 2.0 / 30.0, -1.0 / 30.0], [2.0 / 30.0, 16.0 / 30.0, 2.0 / 30.0], [-1.0 / 30.0, 2.0 / 30.0, 4.0 / 30.0]];
const CORNERS: [usize; 8] = [0, 2, 6, 8, 18, 20, 24, 26];

pub struct System<'a, const C: usize> {
    pub bodies: Vec<Body<'a>>,
    pub bonds: Vec<Bond>,
    pub films: Vec<Film>,
    pub nodes: usize,
    /// Nodes whose value is given. Empty if there are none.
    pub pinned: Vec<bool>,
    cut: Line<CUT>,
    full: Line<FULL>,
    /// Elements by body, whole ones and cut ones, in pieces that one core does at once.
    jobs: Vec<Job>,
    patches: Vec<Patch>,
    strips: Vec<Strip>,
}
/// A place where two bodies meet without being one, as rows of numbers: what moves it, and what flows straight through it. How it is held can change
/// from one try to the next without anything being worked out again.
struct Strip { bond: u32, nodes: Vec<u32>, value: Vec<f64>, flow: Vec<P>, pull: f64 }
/// Many places of one element, or of two that are bound, written down as one matrix.
struct Patch { sides: Vec<(u32, u32)>, nodes: Vec<usize>, k: Vec<f64>, films: Vec<u32> }
/// From how many places on that pays.
const MANY: usize = 12;
struct Job { body: usize, what: What, list: Vec<u32>, lo: usize, hi: usize }
#[derive(Clone, Copy, PartialEq)]
enum What { Full, Cut, Seams, Bonds, Films, Patches, Strips }

/// The functions of an element that a place sees: node, value, slope per mm.
type Sees = Vec<(usize, f64, P)>;

impl<'a, const C: usize> System<'a, C> {
    pub fn new(bodies: Vec<(&'a Cells, Law)>, bonds: Vec<Bond>, films: Vec<Film>) -> System<'a, C> {
        let mut s = System { bodies: vec![], bonds, films, nodes: 0, pinned: vec![], cut: Line::new(), full: Line::new(), jobs: vec![], patches: vec![], strips: vec![] };
        for (cells, law) in bodies { s.bodies.push(Body { cells, law, start: s.nodes }); s.nodes += cells.nodes; }
        for (b, body) in s.bodies.iter().enumerate() {
            let e = &body.cells.elems;
            let mut add = |what: What, list: Vec<u32>, size: usize, of: &dyn Fn(u32) -> Vec<u32>| for part in list.chunks(size) {
                let (mut lo, mut hi) = (usize::MAX, 0);
                for i in part { for e in of(*i) { for n in &body.cells.elems[e as usize].node { lo = lo.min(*n as usize); hi = hi.max(*n as usize + 1); } } }
                s.jobs.push(Job { body: b, what, list: part.to_vec(), lo: lo + body.start, hi: hi + body.start });
            };
            let (cut, full): (Vec<u32>, Vec<u32>) = (0..e.len() as u32).partition(|i| e[*i as usize].cut.is_some());
            add(What::Full, full, 1024, &|e| vec![e]);
            add(What::Cut, cut, 256, &|e| vec![e]);
            add(What::Seams, (0..body.cells.seams.len() as u32).collect(), 1024, &|i| { let s = body.cells.seams[i as usize]; vec![s.0, s.1] });
        }
        // those of one cell together
        let (loose, mut order): (Vec<u32>, Vec<u32>) = (0..s.bonds.len() as u32).partition(|i| { let b = &s.bonds[*i as usize]; C == 3 && b.b.is_some() && matches!(b.grip, Grip::Slides | Grip::Free) });
        let strips: Vec<Strip> = loose.par_iter().map(|i| {
            let b = &s.bonds[*i as usize];
            let (p, pn, wa, wb, _) = s.pull(b);
            let n = b.a.1.normal;
            let mut o = Strip { bond: *i, nodes: Vec::with_capacity(54), value: Vec::with_capacity(54), flow: Vec::with_capacity(54), pull: p + pn };
            for (k, (sign, body, sees)) in s.sides(b, false).into_iter().enumerate() { let (law, w) = (s.bodies[body as usize].law, if k == 0 { wa } else { wb }); for (m, f, d) in sees {
                o.nodes.push(m as u32);
                o.value.push(sign * f);
                o.flow.push(std::array::from_fn(|c| { let mut e = [[0.0; 3]; C]; if c < C { e[c] = d; } let t = Self::through(law, &e, n); w * (0..C).map(|i| t[i] * n[i]).sum::<f64>() }));
            } }
            o
        }).collect();
        for part in (0..strips.len() as u32).collect::<Vec<_>>().chunks(256) {
            let all = || part.iter().flat_map(|p| strips[*p as usize].nodes.iter().map(|n| *n as usize));
            s.jobs.push(Job { body: 0, what: What::Strips, list: part.to_vec(), lo: all().min().unwrap(), hi: all().max().unwrap() + 1 });
        }
        s.strips = strips;
        let whose = |i: &u32| { let b = &s.bonds[*i as usize]; (b.a.0, b.a.1.elem, b.b.map(|b| (b.0, b.1))) };
        order.sort_by_key(whose);
        let mut air: Vec<u32> = (0..s.films.len() as u32).collect();
        let where_ = |i: &u32| { let f = &s.films[*i as usize]; (f.body, f.spot.elem) };
        air.sort_by_key(where_);
        let (many, few): (Vec<&[u32]>, Vec<&[u32]>) = order.chunk_by(|a, b| whose(a) == whose(b)).partition(|l| l.len() > MANY);
        let (much, little): (Vec<&[u32]>, Vec<&[u32]>) = air.chunk_by(|a, b| where_(a) == where_(b)).partition(|l| l.len() > MANY);
        let mut patches: Vec<Patch> = many.par_iter().map(|l| s.patch(l, &[])).collect();
        patches.extend(much.par_iter().map(|l| s.patch(&[], l)).collect::<Vec<_>>());
        for part in few.concat().chunks(512) { s.jobs.push(Job { body: 0, what: What::Bonds, list: part.to_vec(), lo: 0, hi: 0 }); }
        for part in little.concat().chunks(1024) { s.jobs.push(Job { body: 0, what: What::Films, list: part.to_vec(), lo: 0, hi: 0 }); }
        for part in (0..patches.len() as u32).collect::<Vec<_>>().chunks(64) {
            let all = || part.iter().flat_map(|p| patches[*p as usize].nodes.iter().copied());
            s.jobs.push(Job { body: 0, what: What::Patches, list: part.to_vec(), lo: all().min().unwrap(), hi: all().max().unwrap() + 1 });
        }
        s.patches = patches;
        for j in 0..s.jobs.len() {
            let (mut lo, mut hi) = (usize::MAX, 0);
            let mut take = |b: u32, e: u32| { let b = &s.bodies[b as usize]; for n in &b.cells.elems[e as usize].node { lo = lo.min(b.start + *n as usize); hi = hi.max(b.start + *n as usize + 1); } };
            match s.jobs[j].what {
                What::Bonds => for i in &s.jobs[j].list { let b = &s.bonds[*i as usize]; take(b.a.0, b.a.1.elem); if let Some(b) = &b.b { take(b.0, b.1); } },
                What::Films => for i in &s.jobs[j].list { let f = &s.films[*i as usize]; take(f.body, f.spot.elem); },
                _ => continue,
            }
            (s.jobs[j].lo, s.jobs[j].hi) = (lo, hi);
        }
        s
    }
    /// After the air of films has changed.
    pub fn refresh(&mut self) {
        let new: Vec<(usize, Patch)> = self.patches.par_iter().enumerate().filter(|(_, p)| !p.films.is_empty()).map(|(i, p)| (i, self.patch(&[], &p.films))).collect();
        for (i, p) in new { self.patches[i] = p; }
    }
    fn patch(&self, bonds: &[u32], films: &[u32]) -> Patch {
        let sides: Vec<(u32, u32)> = match (bonds.first(), films.first()) { (Some(b), _) => { let b = &self.bonds[*b as usize]; [Some((b.a.0, b.a.1.elem)), b.b.map(|b| (b.0, b.1))].into_iter().flatten().collect() } (_, Some(f)) => { let f = &self.films[*f as usize]; vec![(f.body, f.spot.elem)] } _ => vec![] };
        let nodes: Vec<usize> = sides.iter().flat_map(|(b, e)| { let b = &self.bodies[*b as usize]; b.cells.elems[*e as usize].node.iter().map(|n| b.start + *n as usize) }).collect();
        let n = nodes.len() * C;
        let mut k = vec![0.0; n * n];
        for i in bonds {
            let b = &self.bonds[*i as usize];
            let (p, pn, wa, wb, soft) = self.pull(b);
            let (normal, area) = (b.a.1.normal, b.a.1.area);
            let way = Self::out(b.grip, normal);
            // for each number at a node: how it opens the bond, what flows, and what it opens straight out
            let mut list: Vec<([f64; C], [f64; C], f64)> = Vec::with_capacity(n);
            for (s, (sign, body, sees)) in self.sides(b, false).into_iter().enumerate() { let law = self.bodies[body as usize].law; for (_, f, d) in sees { for c in 0..C {
                let (mut u, mut e) = ([0.0; C], [[0.0; 3]; C]);
                u[c] = sign * f; e[c] = d;
                let j = Self::held(b.grip, normal, u);
                list.push((j, Self::held(b.grip, normal, Self::through(law, &e, normal)).map(|v| v * if s == 0 { wa } else { wb }), (0..C).map(|i| j[i] * way[i]).sum()));
            } } }
            for (r, (ja, ta, na)) in list.iter().enumerate() {
                let l: [f64; C] = std::array::from_fn(|i| area * (p * ja[i] - ta[i]));
                let m: [f64; C] = std::array::from_fn(|i| -area * (ja[i] + soft * ta[i]));
                let o = area * pn * na;
                for (k, (jb, tb, nb)) in k[r * n..(r + 1) * n].iter_mut().zip(&list) { let mut v = o * nb; for i in 0..C { v += l[i] * jb[i] + m[i] * tb[i]; } *k += v; }
            }
            if b.drags > 0.0 {
                let u: Vec<([f64; C], usize)> = self.sides(b, false).into_iter().flat_map(|(sign, _, sees)| sees.into_iter().map(move |(_, f, _)| sign * f)).flat_map(|f| (0..C).map(move |c| (std::array::from_fn(|i| f * (f64::from(u8::from(i == c)) - normal[i] * normal[c])), c))).collect();
                for (r, (ja, _)) in u.iter().enumerate() { for (k, (jb, _)) in k[r * n..(r + 1) * n].iter_mut().zip(&u) { *k += area * b.drags * (0..C).map(|i| ja[i] * jb[i]).sum::<f64>(); } }
            }
        }
        for i in films { let f = &self.films[*i as usize]; let v = shape::all(f.spot.at).0; for a in 0..27 { for b in 0..27 { for c in 0..C { k[(a * C + c) * n + b * C + c] += v[a] * v[b] * f.air * f.spot.area; } } } }
        Patch { sides, nodes, k, films: films.to_vec() }
    }
    fn sees(&self, body: u32, elem: u32, at: P) -> Sees {
        let b = &self.bodies[body as usize];
        let (v, d) = shape::all(at);
        let e = &b.cells.elems[elem as usize];
        (0..27).map(|i| (b.start + e.node[i] as usize, v[i], std::array::from_fn(|c| d[i][c] / b.cells.h[c]))).collect()
    }
    /// The same with the eight straight functions of the corners.
    fn sees_straight(&self, body: u32, elem: u32, at: P) -> Sees {
        let b = &self.bodies[body as usize];
        let e = &b.cells.elems[elem as usize];
        CORNERS.iter().map(|&n| {
            let up = [n % 3 == 2, n / 3 % 3 == 2, n / 9 == 2];
            let f: P = std::array::from_fn(|c| if up[c] { at[c] } else { 1.0 - at[c] });
            let s: P = std::array::from_fn(|c| if up[c] { 1.0 } else { -1.0 } / b.cells.h[c]);
            (b.start + e.node[n] as usize, f[0] * f[1] * f[2], [s[0] * f[1] * f[2], f[0] * s[1] * f[2], f[0] * f[1] * s[2]])
        }).collect()
    }
    /// The value of a field at a place, and its slopes `[component][direction]`.
    pub fn at(&self, x: &[[f64; C]], body: u32, elem: u32, at: P) -> ([f64; C], [P; C]) {
        let (mut v, mut g) = ([0.0; C], [[0.0; 3]; C]);
        for (n, f, d) in self.sees(body, elem, at) { for c in 0..C { v[c] += f * x[n][c]; for k in 0..3 { g[c][k] += d[k] * x[n][c]; } } }
        (v, g)
    }
    /// How strongly a bond pulls, how much of the flow of each side counts, and the flow itself weighs.
    fn pull(&self, b: &Bond) -> (f64, f64, f64, f64, f64) {
        let along = |body: u32, n: P| { let h = self.bodies[body as usize].cells.h; 1.0 / (0..3).map(|c| n[c].abs() / h[c]).sum::<f64>() };
        let (la, ha) = (self.bodies[b.a.0 as usize].law, along(b.a.0, b.a.1.normal));
        let two = |l: Law| match l { Law::Elastic { lambda, mu } => (2.0 * mu, lambda), Law::Heat { k } => (k, 0.0) };
        let (a, al) = two(la);
        match &b.b {
            None => { let r = 1.0 / (1.0 + b.gap * PENALTY * a / ha); (PENALTY * a / ha * r, PENALTY * al / ha * r, r, 0.0, b.gap * r) }
            Some((o, _, _)) => {
                let (lb, hb) = (self.bodies[*o as usize].law, along(*o, b.a.1.normal));
                let (o, ol) = two(lb);
                let (sa, sb) = (la.size(), lb.size());
                let (wa, wb) = (sb / (sa + sb), sa / (sa + sb));
                let h = ha.min(hb);
                let p = PENALTY * 2.0 * (wa * a).min(wb * o).max(2.0 * a * o / (a + o) / 2.0) / h;
                let r = 1.0 / (1.0 + b.gap * p);
                (p * r, PENALTY * (wa * al + wb * ol) / h * r, wa * r, wb * r, b.gap * r)
            }
        }
    }
    /// How stiffly a bond between two bodies stops them from going into each other, N/mm³.
    pub fn stops(&self, b: &Bond) -> f64 { let q = self.pull(b); q.0 + q.1 }
    /// A little softer than a bond that holds in all directions: what sticks.
    pub fn sticks(&self, b: &Bond) -> f64 { self.pull(b).0 * 0.1 }
    /// The part of a value that a grip holds.
    #[inline(always)]
    fn held(grip: Grip, n: P, v: [f64; C]) -> [f64; C] {
        let along = |d: P| (0..C).map(|c| v[c] * d[c]).sum::<f64>();
        match grip {
            _ if C == 1 => v,
            Grip::All => v,
            Grip::Slides | Grip::Free => { let l = along(n); std::array::from_fn(|c| l * n[c]) }
            Grip::Along(d) => { let l = along(d); std::array::from_fn(|c| v[c] - l * d[c]) }
        }
    }
    /// What friction gives for a way along the face.
    #[inline(always)]
    fn across(k: f64, n: P, v: [f64; C]) -> [f64; C] { if k == 0.0 || C == 1 { return [0.0; C]; } let l: f64 = (0..C).map(|c| v[c] * n[c]).sum(); std::array::from_fn(|c| k * (v[c] - l * n[c])) }
    /// The direction out of the surface as far as a grip holds it.
    fn out(grip: Grip, n: P) -> [f64; C] { if C == 1 { [0.0; C] } else { Self::held(grip, n, std::array::from_fn(|c| n[c])) } }
    fn through(law: Law, g: &[P; C], n: P) -> [f64; C] { law.flow(g).map(|s| dot(s, n)) }

    /// A bond as its two sides see it: functions with sign, and how much of each side's flow counts.
    fn sides(&self, b: &Bond, straight: bool) -> Vec<(f64, u32, Sees)> {
        let look = |b, e, p| if straight { self.sees_straight(b, e, p) } else { self.sees(b, e, p) };
        let mut o = vec![(1.0, b.a.0, look(b.a.0, b.a.1.elem, b.a.1.at))];
        if let Some((body, e, p)) = b.b { o.push((-1.0, body, look(body, e, p))); }
        o
    }

    /// What the bonds need so that the field takes the value they name: goes into the right side.
    pub fn given(&self, out: &mut [[f64; C]]) {
        for b in &self.bonds {
            if b.to == [0.0; 3] || b.grip == Grip::Free { continue; }
            let (p, pn, wa, wb, _) = self.pull(b);
            let s = &b.a.1;
            let g = Self::held(b.grip, s.normal, std::array::from_fn(|c| b.to[c]));
            let o = Self::out(b.grip, s.normal);
            let along: f64 = (0..C).map(|c| g[c] * o[c]).sum();
            let k = Self::across(b.drags, s.normal, std::array::from_fn(|c| b.to[c]));
            for (i, (sign, body, sees)) in self.sides(b, false).into_iter().enumerate() { let (law, w) = (self.bodies[body as usize].law, if i == 0 { wa } else { wb }); for (n, f, d) in sees { for c in 0..C {
                let mut e = [[0.0; 3]; C];
                e[c] = d;
                let t = Self::through(law, &e, s.normal);
                out[n][c] += s.area * (sign * f * (p * g[c] + pn * along * o[c] + k[c]) - w * (0..C).map(|k| t[k] * g[k]).sum::<f64>());
            } } }
        }
    }
    /// What warmth changes at the bonds: `press` is the stress that warmth would make in a body that cannot grow.
    pub fn warmed(&self, press: &dyn Fn(usize, u32, P) -> f64, out: &mut [[f64; C]]) {
        for b in &self.bonds {
            let (_, _, wa, wb, _) = self.pull(b);
            let s = &b.a.1;
            let mut t = wa * press(b.a.0 as usize, s.elem, s.at);
            if let Some((o, e, at)) = b.b { t += wb * press(o as usize, e, at); }
            let way = Self::out(b.grip, s.normal);
            for (sign, _, sees) in self.sides(b, false) { for (n, f, _) in sees { for c in 0..C { out[n][c] -= sign * f * s.area * t * way[c]; } } }
        }
    }
    /// What a held place takes: the force or the heat that goes into the holder there, per mm². `press` as in [`System::warmed`].
    pub fn taken(&self, x: &[[f64; C]], b: &Bond, press: f64) -> [f64; C] {
        let (p, pn, wa, _, _) = self.pull(b);
        let s = &b.a.1;
        let (v, g) = self.at(x, b.a.0, s.elem, s.at);
        let off = Self::held(b.grip, s.normal, std::array::from_fn(|c| v[c] - b.to[c]));
        let t = Self::held(b.grip, s.normal, Self::through(self.bodies[b.a.0 as usize].law, &g, s.normal));
        let o = Self::out(b.grip, s.normal);
        let along: f64 = (0..C).map(|c| off[c] * o[c]).sum();
        std::array::from_fn(|c| p * off[c] + pn * along * o[c] - wa * (t[c] - press * o[c]))
    }

    /// What the first side of a bond between two bodies gives to the second, N/mm², if the bond held as `grip` says, and how far the first one is past the second.
    pub fn carried(&self, x: &[[f64; C]], b: &Bond, grip: Grip) -> ([f64; C], [f64; C]) {
        let (p, pn, wa, wb, _) = self.pull(b);
        let n = b.a.1.normal;
        let (mut jump, mut flow) = ([0.0; C], [0.0; C]);
        for (i, (sign, body, sees)) in self.sides(b, false).into_iter().enumerate() {
            let mut g = [[0.0; 3]; C];
            for (m, f, d) in sees { for c in 0..C { jump[c] += sign * f * x[m][c]; for k in 0..3 { g[c][k] += d[k] * x[m][c]; } } }
            let t = Self::through(self.bodies[body as usize].law, &g, n);
            for c in 0..C { flow[c] += if i == 0 { wa } else { wb } * t[c]; }
        }
        let off = Self::held(grip, n, std::array::from_fn(|c| jump[c] - b.to[c]));
        let o = Self::out(grip, n);
        let along: f64 = (0..C).map(|c| off[c] * o[c]).sum();
        let flow = Self::held(grip, n, flow);
        (std::array::from_fn(|c| p * off[c] + pn * along * o[c] - flow[c]), jump)
    }

    /// Elements of a job, four at a time.
    fn cells_of<const N: usize>(&self, job: &Job, line: &Line<N>, x: &[[f64; C]], out: &mut [[f64; C]]) {
        let body = &self.bodies[job.body];
        let cells = body.cells;
        let h = cells.h;
        let volume = cells.cell_volume();
        let points = N * N * N;
        let mut grads = vec![[[Four::default(); 3]; C]; points];
        let mut one = vec![[Four::default(); 3]; points];
        let whole: Vec<f64> = (0..points).map(|q| line.weight[q % N] * line.weight[q / N % N] * line.weight[q / N / N] * volume).collect();
        for four in job.list.chunks(4) {
            let mut u = [[Four::default(); 27]; C];
            for (l, e) in four.iter().enumerate() { let e = &cells.elems[*e as usize]; for i in 0..27 { let v = &x[body.start + e.node[i] as usize]; for c in 0..C { u[c][i].0[l] = v[c]; } } }
            for c in 0..C { shape::slopes(line, &u[c], &mut one); for q in 0..points { grads[q][c] = one[q]; } }
            for q in 0..points {
                let w = if job.what == What::Full { Four([whole[q]; 4]) } else { Four(std::array::from_fn(|l| four.get(l).map_or(0.0, |e| cells.weights[cells.elems[*e as usize].cut.unwrap() as usize][q] * volume))) };
                let mut g = grads[q];
                for c in 0..C { for k in 0..3 { g[c][k] = g[c][k] * (1.0 / h[k]); } }
                match body.law {
                    Law::Heat { k } => for c in 0..C { for d in 0..3 { grads[q][c][d] = g[c][d] * w * (k / h[d]); } },
                    Law::Elastic { lambda, mu } => {
                        let mut t = Four::default();
                        for c in 0..C { t += g[c][c]; }
                        let t = t * w * lambda;
                        for a in 0..C { for b in 0..3.min(C) { let mut s = (g[a][b] + g[b][a]) * w * mu; if a == b { s += t; } grads[q][a][b] = s * (1.0 / h[b]); } }
                    }
                }
            }
            for c in 0..C {
                for q in 0..points { one[q] = grads[q][c]; }
                let mut f = [Four::default(); 27];
                shape::gather(line, &one, &mut f);
                for (l, e) in four.iter().enumerate() { let e = &cells.elems[*e as usize]; for i in 0..27 { out[body.start + e.node[i] as usize - job.lo][c] += f[i].0[l]; } }
            }
        }
    }
    /// Nodes of the two sides of a seam as rows away from it: `[side][step][place on the seam]`.
    fn rows(axis: u8, k: usize, t: usize) -> usize { match axis { 0 => k + 3 * (t % 3) + 9 * (t / 3), 1 => t % 3 + 3 * k + 9 * (t / 3), _ => t + 9 * k } }
    fn seam_size(&self, body: &Body, axis: u8) -> f64 { GHOST * body.law.size() * body.cells.cell_volume() / body.cells.h[axis as usize].powi(2) }

    fn job(&self, job: &Job, x: &[[f64; C]]) -> Vec<[f64; C]> {

        let mut out = vec![[0.0; C]; job.hi - job.lo];
        match job.what {
            What::Full => self.cells_of(job, &self.full, x, &mut out),
            What::Cut => self.cells_of(job, &self.cut, x, &mut out),
            What::Seams => {
                // cells that are hardly inside must not flutter: the two fields beside a seam should be one smooth field
                const S: [[f64; 3]; 2] = [[1.0, -4.0, 3.0], [-3.0, 4.0, -1.0]];
                const BEND: [f64; 3] = [4.0, -8.0, 4.0];
                let body = &self.bodies[job.body];
                for i in &job.list {
                    let (a, b, axis) = body.cells.seams[*i as usize];
                    let nodes = [&body.cells.elems[a as usize].node, &body.cells.elems[b as usize].node];
                    let size = self.seam_size(body, axis);
                    let mut d = [[[0.0; C]; 9]; 2];
                    for (side, n) in nodes.iter().enumerate() { let sign = 1.0 - 2.0 * side as f64; for k in 0..3 { let (s, b) = (sign * S[side][k], sign * BEND[k]); for t in 0..9 { let v = &x[body.start + n[Self::rows(axis, k, t)] as usize]; for c in 0..C { d[0][t][c] += s * v[c]; d[1][t][c] += b * v[c]; } } } }
                    for (d, f) in d.iter_mut().zip([size * 2.0 / 3.0, size * 0.1]) {
                        let mut m = [[0.0; C]; 9];
                        for t in 0..9 { for o in 0..3 { let w = SIDE[t % 3][o]; for c in 0..C { m[t][c] += w * d[t / 3 * 3 + o][c]; } } }
                        *d = [[0.0; C]; 9];
                        for t in 0..9 { for o in 0..3 { let w = SIDE[t / 3][o] * f; for c in 0..C { d[t][c] += w * m[o * 3 + t % 3][c]; } } }
                    }
                    for (side, n) in nodes.iter().enumerate() { let sign = 1.0 - 2.0 * side as f64; for k in 0..3 { let (s, b) = (sign * S[side][k], sign * BEND[k]); for t in 0..9 { let o = &mut out[body.start + n[Self::rows(axis, k, t)] as usize - job.lo]; for c in 0..C { o[c] += s * d[0][t][c] + b * d[1][t][c]; } } } }
                }
            }
            What::Bonds => for i in &job.list {
                let b = &self.bonds[*i as usize];
                let n = b.a.1.normal;
                let (p, pn, wa, wb, soft) = self.pull(b);
                let sides = self.sides(b, false);
                let (mut jump, mut flow) = ([0.0; C], [0.0; C]);
                for (s, (sign, body, sees)) in sides.iter().enumerate() {
                    let mut g = [[0.0; 3]; C];
                    for (m, f, d) in sees { for c in 0..C { jump[c] += sign * f * x[*m][c]; for k in 0..3 { g[c][k] += d[k] * x[*m][c]; } } }
                    let t = Self::through(self.bodies[*body as usize].law, &g, n);
                    for c in 0..C { flow[c] += if s == 0 { wa } else { wb } * t[c]; }
                }
                let side = Self::across(b.drags, n, jump);
                let (jump, flow) = (Self::held(b.grip, n, jump), Self::held(b.grip, n, flow));
                let o = Self::out(b.grip, n);
                let along: f64 = (0..C).map(|c| jump[c] * o[c]).sum();
                let area = b.a.1.area;
                let force: [f64; C] = std::array::from_fn(|c| area * (p * jump[c] + pn * along * o[c] - flow[c] + side[c]));
                let back: [f64; C] = std::array::from_fn(|c| -area * (jump[c] + soft * flow[c]));
                let (force, back) = if b.grip == Grip::Free { ([0.0; C], flow.map(|v| -area * v / (p + pn))) } else { (force, back) };
                for (s, (sign, body, sees)) in sides.iter().enumerate() {
                    let w = if s == 0 { wa } else { wb };
                    let law = self.bodies[*body as usize].law;
                    // what the flow of each function gives: the same law, turned round
                    let mut e = [[0.0; 3]; C];
                    for c in 0..C { for k in 0..3 { e[c][k] = back[c] * n[k]; } }
                    let g = match law { Law::Heat { .. } => law.flow(&e), Law::Elastic { .. } => law.flow(&e) };
                    for (m, f, d) in sees { for c in 0..C { out[m - job.lo][c] += sign * f * force[c] + w * (0..3).map(|k| g[c][k] * d[k]).sum::<f64>(); } }
                }
            },
            What::Patches => for i in &job.list {
                let p = &self.patches[*i as usize];
                let n = p.nodes.len() * C;
                let v: Vec<f64> = p.nodes.iter().flat_map(|n| x[*n]).collect();
                // the same both ways round, so it goes by columns: those can be added many at a time
                let mut o = vec![0.0; n];
                for (k, v) in p.k.chunks_exact(4 * n).zip(v.chunks_exact(4)) { let (a, k) = k.split_at(n); let (b, k) = k.split_at(n); let (c, d) = k.split_at(n); for ((((o, a), b), c), d) in o.iter_mut().zip(a).zip(b).zip(c).zip(d) { *o += a * v[0] + b * v[1] + c * v[2] + d * v[3]; } }
                for r in n / 4 * 4..n { for (o, k) in o.iter_mut().zip(&p.k[r * n..(r + 1) * n]) { *o += k * v[r]; } }
                for (o, node) in o.chunks_exact(C).zip(&p.nodes) { for c in 0..C { out[node - job.lo][c] += o[c]; } }
            },

            What::Strips => for i in &job.list {
                let s = &self.strips[*i as usize];
                let b = &self.bonds[s.bond as usize];
                let (n, area) = (b.a.1.normal, b.a.1.area);
                let (mut jump, mut flow) = ([0.0; C], 0.0);
                for ((m, f), t) in s.nodes.iter().zip(&s.value).zip(&s.flow) { let v = &x[*m as usize]; for c in 0..C { jump[c] += f * v[c]; flow += t[c] * v[c]; } }
                let open: f64 = (0..C).map(|c| jump[c] * n[c]).sum();
                let (force, back) = if b.grip == Grip::Free { ([0.0; C], -area * flow / s.pull) } else { let side = Self::across(b.drags, n, jump); (std::array::from_fn(|c| area * ((s.pull * open - flow) * n[c] + side[c])), -area * open) };
                for ((m, f), t) in s.nodes.iter().zip(&s.value).zip(&s.flow) { let o = &mut out[*m as usize - job.lo]; for c in 0..C { o[c] += f * force[c] + back * t[c]; } }
            },
            What::Films => for i in &job.list {
                let f = &self.films[*i as usize];
                let sees = self.sees(f.body, f.spot.elem, f.spot.at);
                let mut v = [0.0; C];
                for (n, a, _) in &sees { for c in 0..C { v[c] += a * x[*n][c]; } }
                for (n, a, _) in &sees { for c in 0..C { out[n - job.lo][c] += a * f.air * f.spot.area * v[c]; } }
            },
        }
        out
    }

    /// The square block of every node.
    fn diagonal(&self) -> Vec<B<C, C>> {
        let parts: Vec<Vec<B<C, C>>> = self.jobs.par_iter().map(|j| {
            let mut o = vec![[[0.0; C]; C]; j.hi - j.lo];
            match j.what {
                What::Full | What::Cut => {
                    let body = &self.bodies[j.body];
                    let h = body.cells.h;
                    let volume = body.cells.cell_volume();
                    // products of slopes at the points, for each node
                    let n = if j.what == What::Full { FULL } else { CUT };
                    let at = |i: usize| if n == FULL { (self.full.at[i], self.full.weight[i]) } else { (self.cut.at[i], self.cut.weight[i]) };
                    let table: Vec<(f64, [P; 27])> = (0..n * n * n).map(|q| { let (x, y, z) = (at(q % n), at(q / n % n), at(q / n / n)); let d = shape::all([x.0, y.0, z.0]).1; (x.1 * y.1 * z.1, d.map(|d| std::array::from_fn(|c| d[c] / h[c]))) }).collect();
                    let mut full: Option<Vec<B<C, C>>> = None;
                    for e in &j.list {
                        let e = &body.cells.elems[*e as usize];
                        let block = |i: usize| {
                            let mut m = [[0.0; 3]; 3];
                            for (q, (w, d)) in table.iter().enumerate() { let w = e.cut.map_or(*w, |c| body.cells.weights[c as usize][q]) * volume; let d = &d[i]; for a in 0..3 { for b in 0..3 { m[a][b] += w * d[a] * d[b]; } } }
                            pair::<C>(body.law, &m)
                        };
                        if e.cut.is_none() { let f = full.get_or_insert_with(|| (0..27).map(block).collect()); for i in 0..27 { add(&mut o[body.start + e.node[i] as usize - j.lo], &f[i]); } }
                        else { for i in 0..27 { add(&mut o[body.start + e.node[i] as usize - j.lo], &block(i)); } }
                    }
                }
                What::Seams => {
                    let body = &self.bodies[j.body];
                    for i in &j.list {
                        let (a, b, axis) = body.cells.seams[*i as usize];
                        let size = self.seam_size(body, axis);
                        for (side, e) in [a, b].into_iter().enumerate() { for k in 0..3 {
                            let shared = k == if side == 0 { 2 } else { 0 };
                            // the shared nodes belong to both sides: they are done once, with both slopes
                            if shared && side == 1 { continue; }
                            let s = if shared { 6.0 } else { [[1.0, -4.0, 3.0], [-3.0, 4.0, -1.0]][side][k] };
                            let bend = if shared { 0.0 } else { [4.0, -8.0, 4.0][k] };
                            let f = size * (2.0 / 3.0 * s * s + 0.1 * bend * bend);
                            for t in 0..9 { let n = body.start + body.cells.elems[e as usize].node[Self::rows(axis, k, t)] as usize - j.lo; for c in 0..C { o[n][c][c] += f * SIDE[t % 3][t % 3] * SIDE[t / 3][t / 3]; } }
                        } }
                    }
                }
                What::Bonds => for i in &j.list { self.bond_blocks(&self.bonds[*i as usize], false, true, &mut |a, b, m| if a == b { add(&mut o[a - j.lo], m) }); },
                What::Strips => for i in &j.list {
                    let s = &self.strips[*i as usize];
                    let b = &self.bonds[s.bond as usize];
                    let (n, area) = (b.a.1.normal, b.a.1.area);
                    for ((m, f), t) in s.nodes.iter().zip(&s.value).zip(&s.flow) { let o = &mut o[*m as usize - j.lo]; for a in 0..C { for c in 0..C {
                        o[a][c] += area * if b.grip == Grip::Free { -t[a] * t[c] / s.pull } else { s.pull * f * f * n[a] * n[c] - t[a] * f * n[c] - f * n[a] * t[c] + b.drags * f * f * (f64::from(u8::from(a == c)) - n[a] * n[c]) };
                    } } }
                },
                What::Patches => for i in &j.list { let p = &self.patches[*i as usize]; let n = p.nodes.len() * C; for (r, node) in p.nodes.iter().enumerate() { for a in 0..C { for b in 0..C { o[node - j.lo][a][b] += p.k[(r * C + a) * n + r * C + b]; } } } },
                What::Films => for i in &j.list { let f = &self.films[*i as usize]; for (n, a, _) in self.sees(f.body, f.spot.elem, f.spot.at) { for c in 0..C { o[n - j.lo][c][c] += a * a * f.air * f.spot.area; } } },
            }
            o
        }).collect();
        let mut d = vec![[[0.0; C]; C]; self.nodes];
        for (j, p) in self.jobs.iter().zip(&parts) { for (k, m) in p.iter().enumerate() { add(&mut d[j.lo + k], m); } }
        d
    }
    /// All blocks of a bond, one for each pair of nodes.
    fn bond_blocks(&self, b: &Bond, straight: bool, only_same: bool, put: &mut dyn FnMut(usize, usize, &B<C, C>)) {
        let (p, pn, wa, wb, soft) = self.pull(b);
        let n = b.a.1.normal;
        let area = b.a.1.area;
        let way = Self::out(b.grip, n);
        // for every node and direction: how it opens the bond, and what flows
        let mut list: Vec<(usize, B<C, C>, B<C, C>, f64)> = vec![];
        for (s, (sign, body, sees)) in self.sides(b, straight).into_iter().enumerate() { let law = self.bodies[body as usize].law; for (m, f, d) in sees {
            let (mut j, mut t) = ([[0.0; C]; C], [[0.0; C]; C]);
            for c in 0..C { let (mut u, mut e) = ([0.0; C], [[0.0; 3]; C]); u[c] = sign * f; e[c] = d; j[c] = Self::held(b.grip, n, u); t[c] = Self::held(b.grip, n, Self::through(law, &e, n)).map(|v| v * if s == 0 { wa } else { wb }); }
            list.push((m, j, t, sign * f));
        } }
        for (m, ja, ta, fa) in &list { for (o, jb, tb, fb) in &list {
            if only_same && m != o { continue; }
            if b.grip == Grip::Free { let q = -area / (p + pn); let mut k = [[0.0; C]; C]; for a in 0..C { for c in 0..C { k[a][c] = q * (0..C).map(|i| ta[a][i] * tb[c][i]).sum::<f64>(); } } put(*m, *o, &k); continue; }
            let mut k = [[0.0; C]; C];
            for a in 0..C { for c in 0..C {
                let (mut v, mut na, mut nb) = (0.0, 0.0, 0.0);
                for i in 0..C { v += p * ja[a][i] * jb[c][i] - ta[a][i] * jb[c][i] - ja[a][i] * tb[c][i] - soft * ta[a][i] * tb[c][i]; na += ja[a][i] * way[i]; nb += jb[c][i] * way[i]; }
                k[a][c] = area * (v + pn * na * nb + if b.drags > 0.0 { b.drags * fa * fb * (f64::from(u8::from(a == c)) - n[a] * n[c]) } else { 0.0 });
            } }
            put(*m, *o, &k);
        } }
    }

    fn listed(&self, what: What) -> impl Iterator<Item = usize> + '_ { self.jobs.iter().filter(move |j| j.what == what).flat_map(|j| j.list.iter().map(|i| *i as usize)) }
    /// The copy with straight functions between the corners of the cells: its nodes, and its matrix.
    fn straight(&self) -> (Vec<u32>, Matrix<C, C>) {
        let mut id = vec![u32::MAX; self.nodes];
        for b in &self.bodies { for e in &b.cells.elems { for n in CORNERS { id[b.start + e.node[n] as usize] = 0; } } }
        let mut many = 0;
        for i in &mut id { if *i == 0 { *i = many; many += 1; } }
        // who meets whom
        let mut meets: Vec<Vec<u32>> = vec![vec![]; many as usize];
        let corners = |b: &Body, e: u32| CORNERS.map(|n| id[b.start + b.cells.elems[e as usize].node[n] as usize]);
        let mut meet = |a: &[u32], b: &[u32]| for i in a { for j in b { if !meets[*i as usize].contains(j) { meets[*i as usize].push(*j); } } };
        for b in &self.bodies {
            for e in 0..b.cells.elems.len() as u32 { let c = corners(b, e); meet(&c, &c); }
            for (x, y, _) in &b.cells.seams { let (x, y) = (corners(b, *x), corners(b, *y)); meet(&x, &y); meet(&y, &x); }
        }
        let mut last = (u32::MAX, u32::MAX, u32::MAX, u32::MAX);
        for b in &self.bonds { if let Some(o) = &b.b {
            let now = (b.a.0, b.a.1.elem, o.0, o.1);
            if now != last { let (x, y) = (corners(&self.bodies[b.a.0 as usize], b.a.1.elem), corners(&self.bodies[o.0 as usize], o.1)); meet(&x, &y); meet(&y, &x); last = now; }
        } }
        let mut m = Matrix::<C, C> { cols: many as usize, ptr: vec![0], col: vec![], val: vec![] };
        for mut l in meets { l.sort_unstable(); m.col.extend(&l); m.ptr.push(m.col.len()); }
        m.val = vec![[[0.0; C]; C]; m.col.len()];
        let (ptr, col) = (&m.ptr, &m.col);
        let spot = |r: usize, c: u32| ptr[r] + col[ptr[r]..ptr[r + 1]].binary_search(&c).unwrap();
        let mut val = std::mem::take(&mut m.val);
        let three = shape::gauss(3);
        // the weights of 5 points along a line as weights of 3
        let few: [[f64; CUT]; 3] = std::array::from_fn(|a| std::array::from_fn(|q| (0..3).filter(|b| *b != a).map(|b| (self.cut.at[q] - three[b].0) / (three[a].0 - three[b].0)).product()));
        for b in &self.bodies {
            let (h, volume) = (b.cells.h, b.cells.cell_volume());
            let table: Vec<[P; 8]> = (0..27).map(|q| { let x = [three[q % 3].0, three[q / 3 % 3].0, three[q / 9].0]; std::array::from_fn(|k| { let up = [k & 1 == 1, k >> 1 & 1 == 1, k >> 2 == 1]; let f: P = std::array::from_fn(|c| if up[c] { x[c] } else { 1.0 - x[c] }); let s: P = std::array::from_fn(|c| if up[c] { 1.0 } else { -1.0 } / h[c]); [s[0] * f[1] * f[2], f[0] * s[1] * f[2], f[0] * f[1] * s[2]] }) }).collect();
            let make = |w: &[f64; 27]| -> Box<[[B<C, C>; 8]; 8]> { let mut k = Box::new([[[[0.0; C]; C]; 8]; 8]); for i in 0..8 { for j in 0..8 { let mut m = [[0.0; 3]; 3]; for q in 0..27 { let (a, b) = (&table[q][i], &table[q][j]); for r in 0..3 { let v = w[q] * a[r]; for c in 0..3 { m[r][c] += v * b[c]; } } } k[i][j] = pair::<C>(b.law, &m); } } k };
            let whole = make(&std::array::from_fn(|q| three[q % 3].1 * three[q / 3 % 3].1 * three[q / 9].1 * volume));
            let all: Vec<u32> = (0..b.cells.elems.len() as u32).collect();
            for part in all.chunks(8192) {
                let ks: Vec<Option<Box<[[B<C, C>; 8]; 8]>>> = part.par_iter().map(|e| b.cells.elems[*e as usize].cut.map(|c| {
                    let w = &b.cells.weights[c as usize];
                    let (mut s, mut t, mut u) = ([0.0; 75], [0.0; 45], [0.0; 27]);
                    for z in 0..5 { for y in 0..5 { for a in 0..3 { for x in 0..5 { s[(z * 5 + y) * 3 + a] += few[a][x] * w[(z * 5 + y) * 5 + x]; } } } }
                    for z in 0..5 { for a in 0..3 { for y in 0..5 { for x in 0..3 { t[(z * 3 + a) * 3 + x] += few[a][y] * s[(z * 5 + y) * 3 + x]; } } } }
                    for a in 0..3 { for z in 0..5 { for i in 0..9 { u[a * 9 + i] += few[a][z] * t[z * 9 + i]; } } }
                    make(&u.map(|v| v * volume))
                })).collect();
                for (e, k) in part.iter().zip(&ks) { let k = k.as_ref().unwrap_or(&whole); let c = corners(b, *e); for i in 0..8 { for j in 0..8 { add(&mut val[spot(c[i] as usize, c[j])], &k[i][j]); } } }
            }
            for &(x, y, axis) in &b.cells.seams {
                let f = self.seam_size(b, axis) * 2.0 / 3.0;
                let (x, y) = (corners(b, x), corners(b, y));
                let bit = 1usize << axis;
                let flat = |i: usize| match axis { 0 => i >> 1, 1 => (i & 1) | (i >> 2) << 1, _ => i & 3 };
                let list: Vec<(u32, f64, usize)> = (0..8).map(|i| (x[i], if i & bit != 0 { 1.0 } else { -1.0 }, flat(i))).chain((0..8).map(|i| (y[i], if i & bit != 0 { -1.0 } else { 1.0 }, flat(i)))).collect();
                for p in &list { for q in &list {
                    let near = |a: usize, b: usize| if a == b { 1.0 / 3.0 } else { 1.0 / 6.0 };
                    let v = f * p.1 * q.1 * near(p.2 & 1, q.2 & 1) * near(p.2 >> 1, q.2 >> 1);
                    let m = &mut val[spot(p.0 as usize, q.0)];
                    for c in 0..C { m[c][c] += v; }
                } }
            }
        }
        // how much of each straight function is in each of the 27
        let mix: Vec<[f64; 8]> = (0..27usize).map(|n| CORNERS.map(|c| (0..3u32).map(|d| { let (a, b) = (n / 3usize.pow(d) % 3, c / 3usize.pow(d) % 3); if a == 1 { 0.5 } else { f64::from(u8::from(a == b)) } }).product())).collect();
        for p in &self.patches {
            let (many, n) = (p.nodes.len(), p.nodes.len() * C);
            let c: Vec<u32> = p.sides.iter().flat_map(|(b, e)| corners(&self.bodies[*b as usize], *e)).collect();
            for (i, ci) in c.iter().enumerate() { for (j, cj) in c.iter().enumerate() {
                let mut m = [[0.0; C]; C];
                for a in (0..27).filter(|a| mix[*a][i % 8] != 0.0) { for b in (0..27).filter(|b| mix[*b][j % 8] != 0.0) { let w = mix[a][i % 8] * mix[b][j % 8]; for r in 0..C { for q in 0..C { m[r][q] += w * p.k[((i / 8 * 27 + a) * C + r) * n + (j / 8 * 27 + b) * C + q]; } } } }
                add(&mut val[spot(*ci as usize, *cj)], &m);
            } }
            debug_assert!(many % 27 == 0);
        }
        for b in self.listed(What::Bonds).chain(self.listed(What::Strips).map(|i| self.strips[i].bond as usize)).map(|i| &self.bonds[i]) { self.bond_blocks(b, true, false, &mut |x, y, m| add(&mut val[spot(id[x] as usize, id[y])], m)); }
        for f in self.listed(What::Films).map(|i| &self.films[i]) { let s = self.sees_straight(f.body, f.spot.elem, f.spot.at); for a in &s { for b in &s { let m = &mut val[spot(id[a.0] as usize, id[b.0])]; for c in 0..C { m[c][c] += a.1 * b.1 * f.air * f.spot.area; } } } }
        m.val = val;
        (id, m)
    }

    /// Gets everything ready for solving. `stiff` says for a place how it moves in the ways that change no shape.
    pub fn ready<const K: usize>(&self, stiff: impl Fn(P) -> B<C, K>) -> Ready<C, K> {
        let mut diagonal = self.diagonal();
        let (id, mut m) = self.straight();
        let mut given = vec![false; m.rows()];
        for (n, p) in self.pinned.iter().enumerate() { if *p { diagonal[n] = one(1.0); if id[n] != u32::MAX { given[id[n] as usize] = true; } } }
        if !self.pinned.is_empty() { for r in 0..m.rows() { for i in m.ptr[r]..m.ptr[r + 1] { let c = m.col[i] as usize; if given[r] || given[c] { m.val[i] = if r == c { one(1.0) } else { [[0.0; C]; C] }; } } } }
        let smooth = Smooth::new(self, &diagonal);
        // every node lies between two, four or eight corners, or is one
        let mut from: Vec<Vec<u32>> = vec![vec![]; self.nodes];
        for b in &self.bodies { for e in &b.cells.elems { for i in 0..27 {
            let f = &mut from[b.start + e.node[i] as usize];
            if !f.is_empty() { continue; }
            let s = [i % 3, i / 3 % 3, i / 9];
            for c in CORNERS { let k = [c % 3, c / 3 % 3, c / 9]; if (0..3).all(|d| s[d] == 1 || s[d] == k[d]) { f.push(id[b.start + e.node[c] as usize]); } }
        } } }
        let mut up = Matrix::<C, C> { cols: m.rows(), ptr: vec![0], col: vec![], val: vec![] };
        for (n, f) in from.into_iter().enumerate() { let w = one(1.0 / f.len() as f64); if !self.pinned.get(n).is_some_and(|p| *p) { for c in f { if !given[c as usize] { up.col.push(c); up.val.push(w); } } } up.ptr.push(up.col.len()); }
        let mut ways = vec![[[0.0; K]; C]; m.rows()];
        for b in &self.bodies { for (i, p) in b.cells.places.iter().enumerate() { let k = id[b.start + i]; if k != u32::MAX && !given[k as usize] { ways[k as usize] = stiff(*p); } } }
        let down = up.turned();
        Ready { smooth, up, down, ladder: Ladder::new(m, ways) }
    }
}
fn one<const C: usize>(v: f64) -> B<C, C> { let mut o = [[0.0; C]; C]; for c in 0..C { o[c][c] = v; } o }
/// The block of two functions from the sums of the products of their slopes, `m[a][b]` for slope a of the one and b of the other.
#[inline]
fn pair<const C: usize>(law: Law, m: &[[f64; 3]; 3]) -> B<C, C> {
    let t = m[0][0] + m[1][1] + m[2][2];
    let mut o = [[0.0; C]; C];
    match law {
        Law::Heat { k } => for c in 0..C { o[c][c] = k * t; },
        Law::Elastic { lambda, mu } => for a in 0..C { for b in 0..C { o[a][b] = lambda * m[a][b] + mu * m[b][a]; } o[a][a] += mu * t; },
    }
    o
}
#[inline(always)]
fn add<const C: usize>(a: &mut B<C, C>, b: &B<C, C>) { for r in 0..C { for c in 0..C { a[r][c] += b[r][c]; } } }

impl<const C: usize> System<'_, C> {
    /// Forces for movements, also at nodes that are given.
    pub fn whole(&self, x: &[[f64; C]], out: &mut [[f64; C]]) {
        let parts: Vec<Vec<[f64; C]>> = self.jobs.par_iter().map(|j| self.job(j, x)).collect();
        const BIT: usize = 16384;
        out.par_chunks_mut(BIT).enumerate().for_each(|(b, out)| {
            out.fill([0.0; C]);
            let (lo, hi) = (b * BIT, b * BIT + out.len());
            for (j, p) in self.jobs.iter().zip(&parts) { let (a, z) = (j.lo.max(lo), j.hi.min(hi)); if a < z { for (o, v) in out[a - lo..z - lo].iter_mut().zip(&p[a - j.lo..z - j.lo]) { for c in 0..C { o[c] += v[c]; } } } }
        });
    }
}
/// The stress in a body as the points of its elements see it, for what a load does to its stiffness.
pub struct Squeeze(Vec<Vec<[Four; 6]>>);
impl System<'_, 3> {
    /// Forces for being sped up: `dense` is t/mm³ for each body.
    pub fn mass(&self, dense: &[f64], x: &[[f64; 3]], out: &mut [[f64; 3]]) {
        self.gathered(out, |j| {
            let body = &self.bodies[j.body];
            if dense[j.body] <= 0.0 { return None; }
            match j.what { What::Full => Some(self.heavy(j, &self.full, dense[j.body], body, x)), What::Cut => Some(self.heavy(j, &self.cut, dense[j.body], body, x)), _ => None }
        });
    }
    fn heavy<const N: usize>(&self, job: &Job, line: &Line<N>, dense: f64, body: &Body, x: &[[f64; 3]]) -> Vec<[f64; 3]> {
        let mut out = vec![[0.0; 3]; job.hi - job.lo];
        let cells = body.cells;
        let m = cells.cell_volume() * dense;
        let points = N * N * N;
        let whole: Vec<f64> = (0..points).map(|q| line.weight[q % N] * line.weight[q / N % N] * line.weight[q / N / N] * m).collect();
        let mut one = vec![Four::default(); points];
        for four in job.list.chunks(4) {
            let w: Vec<Four> = (0..points).map(|q| if job.what == What::Full { Four([whole[q]; 4]) } else { Four(std::array::from_fn(|l| four.get(l).map_or(0.0, |e| cells.weights[cells.elems[*e as usize].cut.unwrap() as usize][q] * m))) }).collect();
            for c in 0..3 {
                let mut u = [Four::default(); 27];
                for (l, e) in four.iter().enumerate() { let e = &cells.elems[*e as usize]; for i in 0..27 { u[i].0[l] = x[body.start + e.node[i] as usize][c]; } }
                shape::values(line, &u, &mut one);
                for q in 0..points { one[q] = one[q] * w[q]; }
                let f = shape::spread(line, &one);
                for (l, e) in four.iter().enumerate() { let e = &cells.elems[*e as usize]; for i in 0..27 { out[body.start + e.node[i] as usize - job.lo][c] += f[i].0[l]; } }
            }
        }
        out
    }
    /// Writes down the stress at all points: `stress` gets body, element and place in it, and gives xx, yy, zz, xy, yz, xz.
    pub fn squeeze(&self, stress: &(dyn Fn(usize, u32, P) -> [f64; 6] + Sync)) -> Squeeze {
        Squeeze(self.jobs.par_iter().map(|j| {
            let n = match j.what { What::Full => FULL, What::Cut => CUT, _ => return vec![] };
            let at = |i: usize| if n == FULL { self.full.at[i] } else { self.cut.at[i] };
            j.list.chunks(4).flat_map(|four| (0..n * n * n).map(|q| {
                let mut s = [Four::default(); 6];
                for (l, e) in four.iter().enumerate() { let t = stress(j.body, *e, [at(q % n), at(q / n % n), at(q / n / n)]); for c in 0..6 { s[c].0[l] = t[c]; } }
                s
            }).collect::<Vec<_>>()).collect()
        }).collect())
    }
    /// Forces that come from a stress turning with the material: what makes a pulled string stiff and a pressed ruler soft.
    pub fn turned(&self, s: &Squeeze, x: &[[f64; 3]], out: &mut [[f64; 3]]) {
        let all: Vec<Option<Vec<[f64; 3]>>> = self.jobs.par_iter().zip(&s.0).map(|(j, s)| match j.what { What::Full => Some(self.tight(j, &self.full, s, x)), What::Cut => Some(self.tight(j, &self.cut, s, x)), _ => None }).collect();
        self.joined(out, &all);
    }
    fn tight<const N: usize>(&self, job: &Job, line: &Line<N>, stress: &[[Four; 6]], x: &[[f64; 3]]) -> Vec<[f64; 3]> {
        let mut out = vec![[0.0; 3]; job.hi - job.lo];
        let body = &self.bodies[job.body];
        let cells = body.cells;
        let (h, m, points) = (cells.h, cells.cell_volume(), N * N * N);
        let whole: Vec<f64> = (0..points).map(|q| line.weight[q % N] * line.weight[q / N % N] * line.weight[q / N / N] * m).collect();
        let mut one = vec![[Four::default(); 3]; points];
        for (n, four) in job.list.chunks(4).enumerate() {
            let stress = &stress[n * points..(n + 1) * points];
            let w: Vec<Four> = (0..points).map(|q| if job.what == What::Full { Four([whole[q]; 4]) } else { Four(std::array::from_fn(|l| four.get(l).map_or(0.0, |e| cells.weights[cells.elems[*e as usize].cut.unwrap() as usize][q] * m))) }).collect();
            for c in 0..3 {
                let mut u = [Four::default(); 27];
                for (l, e) in four.iter().enumerate() { let e = &cells.elems[*e as usize]; for i in 0..27 { u[i].0[l] = x[body.start + e.node[i] as usize][c]; } }
                shape::slopes(line, &u, &mut one);
                for q in 0..points {
                    let (g, s, w) = ([one[q][0] * (1.0 / h[0]), one[q][1] * (1.0 / h[1]), one[q][2] * (1.0 / h[2])], &stress[q], w[q]);
                    one[q] = [(s[0] * g[0] + s[3] * g[1] + s[5] * g[2]) * w * (1.0 / h[0]), (s[3] * g[0] + s[1] * g[1] + s[4] * g[2]) * w * (1.0 / h[1]), (s[5] * g[0] + s[4] * g[1] + s[2] * g[2]) * w * (1.0 / h[2])];
                }
                let mut f = [Four::default(); 27];
                shape::gather(line, &one, &mut f);
                for (l, e) in four.iter().enumerate() { let e = &cells.elems[*e as usize]; for i in 0..27 { out[body.start + e.node[i] as usize - job.lo][c] += f[i].0[l]; } }
            }
        }
        out
    }
    fn gathered(&self, out: &mut [[f64; 3]], f: impl Fn(&Job) -> Option<Vec<[f64; 3]>> + Sync + Send) { let all: Vec<_> = self.jobs.par_iter().map(f).collect(); self.joined(out, &all); }
    fn joined(&self, out: &mut [[f64; 3]], parts: &[Option<Vec<[f64; 3]>>]) {
        const BIT: usize = 16384;
        out.par_chunks_mut(BIT).enumerate().for_each(|(b, out)| {
            out.fill([0.0; 3]);
            let (lo, hi) = (b * BIT, b * BIT + out.len());
            for (j, p) in self.jobs.iter().zip(parts) { let Some(p) = p else { continue }; let (a, z) = (j.lo.max(lo), j.hi.min(hi)); if a < z { for (o, v) in out[a - lo..z - lo].iter_mut().zip(&p[a - j.lo..z - j.lo]) { for c in 0..3 { o[c] += v[c]; } } } }
        });
        for (n, p) in self.pinned.iter().enumerate() { if *p { out[n] = [0.0; 3]; } }
    }
}
impl<const C: usize> Turns<C> for System<'_, C> {
    fn turn(&self, x: &[[f64; C]], out: &mut [[f64; C]]) {
        if self.pinned.is_empty() { return self.whole(x, out); }
        let y: Vec<[f64; C]> = x.iter().zip(&self.pinned).map(|(x, p)| if *p { [0.0; C] } else { *x }).collect();
        self.whole(&y, out);
        for ((o, x), p) in out.iter_mut().zip(x).zip(&self.pinned) { if *p { *o = *x; } }
    }
}

pub struct Ready<const C: usize, const K: usize> { smooth: Smooth<C>, up: Matrix<C, C>, down: Matrix<C, C>, ladder: Ladder<C, K> }
impl<const C: usize, const K: usize> Ready<C, K> {
    pub fn solve(&self, s: &System<C>, b: &[[f64; C]], x: &mut [[f64; C]], close: f64, most: usize, hear: &mut dyn FnMut(f64) -> bool) -> Option<usize> {
        blocks::solve(s, |r| blocks::cycle(s, &self.smooth, 3, &self.down, &self.up, r, |c| self.ladder.solve(c)), b, x, close, most, hear)
    }
    /// About what the movement is for these forces, in one go.
    pub fn guess(&self, s: &System<C>, b: &[[f64; C]]) -> Vec<[f64; C]> { blocks::cycle(s, &self.smooth, 3, &self.down, &self.up, b, |c| self.ladder.solve(c)) }
    pub fn sizes(&self) -> Vec<usize> { self.ladder.sizes() }
}
/// The six ways in which a stiff body moves.
pub fn rigid(p: P) -> B<3, 6> { [[1.0, 0.0, 0.0, 0.0, p[2], -p[1]], [0.0, 1.0, 0.0, -p[2], 0.0, p[0]], [0.0, 0.0, 1.0, p[1], -p[0], 0.0]] }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cells::made;

    fn turned(p: P) -> P { let (a, b) = (0.4f64, 0.7f64); let q = [p[0] * a.cos() - p[1] * a.sin(), p[0] * a.sin() + p[1] * a.cos(), p[2]]; [q[0], q[1] * b.cos() - q[2] * b.sin(), q[1] * b.sin() + q[2] * b.cos()] }
    /// The diagonal and the copy with straight functions are really those of the whole.
    #[test]
    fn all_ways_to_write_it_agree() {
        let s = made::moved(made::block([0.0; 3], [7.0, 3.0, 2.0]), turned);
        let o = made::moved(made::block([7.0, 0.0, 0.0], [10.0, 3.0, 2.0]), turned);
        let (c, d) = (Cells::new(&s, 1.3), Cells::new(&o, 0.9));
        let mut bonds: Vec<Bond> = c.spots(&s, &[0]).into_iter().map(|s| Bond { a: (0, s), b: None, grip: Grip::Slides, to: [0.0; 3], gap: 0.0, drags: 0.0 }).collect();
        for s in c.spots(&s, &[1]) { let (e, at) = d.find(s.place, s.normal.map(|v| -v)); bonds.push(Bond { a: (0, s), b: Some((1, e, at)), grip: Grip::All, to: [0.0; 3], gap: 1e-6, drags: 0.0 }); }
        let films = c.spots(&s, &[3]).into_iter().map(|s| Film { body: 0, spot: s, air: 50.0 }).collect();
        let sys = System::<3>::new(vec![(&c, Law::elastic(1000.0, 0.3)), (&d, Law::elastic(3000.0, 0.2))], bonds, films);
        let r = sys.ready(rigid);
        let diag = sys.diagonal();
        let mut x = vec![[0.0; 3]; sys.nodes];
        let mut y = x.clone();
        for n in (0..sys.nodes).step_by(37) { for k in 0..3 {
            x[n][k] = 1.0;
            sys.turn(&x, &mut y);
            for c in 0..3 { assert!((y[n][c] - diag[n][c][k]).abs() < 1e-7 * diag[n][k][k].abs(), "{n} {k} {c}: {} {}", y[n][c], diag[n][c][k]); }
            x[n][k] = 0.0;
        } }
        let (_, m) = sys.straight();
        let v: Vec<[f64; 3]> = (0..m.rows()).map(|i| std::array::from_fn(|c| ((i * 13 + c * 5) % 29) as f64 / 29.0 - 0.5)).collect();
        let mut a = v.clone();
        m.mul(&v, &mut a);
        r.up.mul(&v, &mut x);
        sys.turn(&x, &mut y);
        let mut b = v.clone();
        r.down.mul(&y, &mut b);
        let size = blocks::dot(&a, &a).sqrt();
        for (a, b) in a.iter().zip(&b) { for c in 0..3 { assert!((a[c] - b[c]).abs() < 1e-9 * size, "{} {}", a[c], b[c]); } }
    }
}
