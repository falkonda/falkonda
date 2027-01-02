//! Ways for air: slits in the walls and in the lid, and an opening for a fan with its four screws. Nobody says where they
//! go, they take the room that plugs, pillars and holes leave.
use super::{Fit, Flat, RAIL, Set, r3};
use app_doc::case::Look;

/// How wide a slit is, from one to the next, the longest and the shortest, and what stays between two in a row. Upright they print
/// without anything to hold them, and no finger gets through.
const WIDE: f64 = 2.0;
const PITCH: f64 = 4.0;
const LONG: f64 = 25.0;
const SHORT: f64 = 5.0;
const BRIDGE: f64 = 3.0;
const MOST: usize = 30;
/// Beside other openings.
const SIDE: f64 = 1.2;
/// The number of the piece that cuts the hole for a fan; its four screws follow. Written into files, so it stays.
pub const FAN: u32 = 3_000_000;
/// Usual fans: how wide, and how far their screws are from each other.
pub const FANS: [(f64, f64); 9] = [(25.0, 20.0), (30.0, 24.0), (35.0, 29.0), (40.0, 32.0), (50.0, 40.0), (60.0, 50.0), (80.0, 71.5), (92.0, 82.5), (120.0, 105.0)];

/// A slit, and its number within the case.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slit { pub look: Look, pub no: u32, pub at: Flat }
/// Where a fan is screwed on from outside. Places as on a wall, or on the lid seen from above.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blower { pub look: Look, pub size: f64, pub at: [f64; 2], /** From one screw to the next, and their holes. */ pub step: f64, pub bore: f64 }
impl Blower {
    pub fn hole(&self) -> Flat { let r = self.size / 2.0 - 1.0; Flat::at(self.at[0], self.at[1], [2.0 * r, 2.0 * r, r], 0.0) }
    pub fn screws(&self) -> [Flat; 4] { [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| Flat::at(self.at[0] + x * self.step / 2.0, self.at[1] + y * self.step / 2.0, [self.bore, self.bore, self.bore / 2.0], 0.0)) }
    fn new(look: Look, size: f64, at: [f64; 2]) -> Self {
        let step = FANS.iter().find(|f| (f.0 - size).abs() < 0.5).map_or(0.82 * size, |f| f.1);
        Self { look, size, at, step, bore: if size < 29.0 { 2.9 } else if size < 55.0 { 3.4 } else { 4.5 } }
    }
}
fn disc(x: f64, y: f64, r: f64) -> Flat { Flat::at(x, y, [2.0 * r, 2.0 * r, r], 0.0) }
fn grown(f: &Flat, d: f64) -> Flat { let [x, y] = f.mid(); Flat::at(x, y, [f.w(), f.h(), f.r], d) }

impl Fit {
    /// The part of a wall or of the lid that can be opened.
    fn field(&self, l: Look, c: &Set) -> Flat {
        if l == Look::Up { let m = super::PLAY + RAIL[0] + 0.8; return Flat { x0: m - self.xi, y0: m - self.yi, x1: self.xi - m, y1: self.yi - m, r: 0.0 }; }
        let w = self.flat(l) - 1.0;
        Flat { x0: -w, x1: w, y0: c.floor + 1.0, y1: self.rim - RAIL[1] - 0.6, r: 0.0 }
    }
    /// What is there already, as it is seen from outside.
    fn taken(&self, l: Look) -> Vec<Flat> {
        if l != Look::Up { return self.cuts.iter().filter(|q| q.look == l).map(|q| q.big).collect(); }
        let head = self.screw.map_or(0.0, |s| s.screw.cone / 2.0);
        self.posts.iter().filter_map(|p| Some(disc(p.x, p.y, if p.bore > 0.0 { p.over?.max(head) } else { p.over? }))).chain(self.lid.iter().map(|q| q.at)).chain(self.pins.iter().map(|p| disc(p.x, p.y, p.collar.map_or(p.r, |c| c.2)))).collect()
    }
    /// The place nearest to the middle where a fan can be screwed on.
    fn blower(&self, l: Look, size: f64, c: &Set) -> Option<Blower> {
        let (f, all) = (self.field(l, c), self.taken(l));
        let [mx, my] = f.mid();
        // its frame may stand out over the rails and the edge a little, its hole and its screws may not
        let one = Blower::new(l, size, [0.0; 2]);
        let half = (one.size / 2.0 - 1.0).max(one.step / 2.0 + one.bore / 2.0);
        let (a, b) = (f.w() / 2.0 - half, f.h() / 2.0 - half);
        if a < -1e-9 || b < -1e-9 { return None; }
        let (n, m) = ((a + 1e-9).floor() as i32, (b + 1e-9).floor() as i32);
        let mut at: Vec<(i32, i32)> = (-n..=n).flat_map(|x| (-m..=m).map(move |y| (x, y))).collect();
        at.sort_by_key(|(x, y)| (x * x + y * y, *x, *y));
        at.into_iter().map(|(x, y)| [mx + f64::from(x), my + f64::from(y)]).find(|p| {
            let box_ = Flat::at(p[0], p[1], [size, size, 1.0], 0.3);
            all.iter().all(|q| box_.x0 > q.x1 || box_.x1 < q.x0 || box_.y0 > q.y1 || box_.y1 < q.y0)
        }).map(|at| Blower { at: at.map(r3), ..one })
    }
    /// The largest usual fan that finds room there.
    pub fn fan_for(&self, l: Look, c: &Set) -> Option<f64> { FANS.iter().rev().map(|f| f.0).find(|s| self.blower(l, *s, c).is_some()) }

    pub(super) fn airs(&mut self, c: &Set) {
        self.fan = c.fan.and_then(|(l, s)| self.blower(l, s, c));
        for l in &c.slits { let mut s = self.slits_in(*l, c); self.slits.append(&mut s); }
    }
    fn slits_in(&self, l: Look, c: &Set) -> Vec<Slit> {
        let f = self.field(l, c);
        let mut all = self.taken(l);
        if let Some(b) = self.fan.filter(|b| b.look == l) { all.push(b.hole()); all.extend(b.screws()); }
        // in the lid they run along its shorter side
        let turned = l == Look::Up && f.w() < f.h();
        let turn = |q: Flat| if turned { Flat { x0: q.y0, x1: q.y1, y0: q.x0, y1: q.x1, r: q.r } } else { q };
        let f = turn(f);
        let all: Vec<Flat> = all.iter().map(|q| turn(grown(q, SIDE))).collect();
        if f.w() < WIDE { return vec![]; }
        let n = (((f.w() - WIDE) / PITCH + 1e-9).floor() as usize + 1).min(MOST);
        let first = f.mid()[0] - (n - 1) as f64 * PITCH / 2.0;
        let mut out = vec![];
        for i in 0..n {
            let x = first + i as f64 * PITCH;
            let mut free = vec![(f.y0, f.y1)];
            for q in &all {
                let d = (x - q.mid()[0]).abs() - WIDE / 2.0;
                if d >= q.w() / 2.0 { continue; }
                // beside something round there is more room
                let in_ = (d - (q.w() / 2.0 - q.r)).clamp(0.0, q.r);
                let half = q.h() / 2.0 - q.r + (q.r * q.r - in_ * in_).max(0.0).sqrt();
                let (lo, hi) = (q.mid()[1] - half, q.mid()[1] + half);
                free = free.iter().flat_map(|&(a, b)| [(a, b.min(lo)), (a.max(hi), b)]).filter(|(a, b)| b > a).collect();
            }
            let mut k = 0;
            for (a, b) in free.into_iter().filter(|(a, b)| b - a >= SHORT) {
                let m = ((b - a + BRIDGE) / (LONG + BRIDGE)).ceil().max(1.0);
                let long = (b - a - BRIDGE * (m - 1.0)) / m;
                for j in 0..m as u32 {
                    let y = a + f64::from(j) * (long + BRIDGE);
                    let q = turn(Flat { x0: x - WIDE / 2.0, x1: x + WIDE / 2.0, y0: y, y1: y + long, r: WIDE / 2.0 - 0.01 });
                    out.push(Slit { look: l, no: i as u32 * 100 + k, at: Flat { x0: r3(q.x0), x1: r3(q.x1), y0: r3(q.y0), y1: r3(q.y1), r: q.r } });
                    k += 1;
                }
            }
        }
        out
    }
    /// How far the slits are open, all of them together or those of one side, cm².
    pub fn open_area(&self, l: Option<Look>) -> f64 { self.slits.iter().filter(|s| l.is_none_or(|l| l == s.look)).map(|s| s.at.w() * s.at.h() - (4.0 - std::f64::consts::PI) * s.at.r * s.at.r).sum::<f64>() / 100.0 }
}
