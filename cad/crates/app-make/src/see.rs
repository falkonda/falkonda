//! The colours on the part: what the points are about, how thick it is, what a tool or a mould gets to, how tight it is inside.
use crate::{Heat, Look, Verdict, Way};
use app_stage::{Bent, Mesh};
use ecad_say::word;
use kern_math::Vec3;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum See { Points, Walls, Reach, Rounds }

/// How a place is got at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Reached { Free, /** From the other side of the mould. */ Other, /** With something special: a slide, a T-slot cutter, support. */ Special, Never }
impl Reached {
    /// Its place on the scale of colours. None of them lies on a line of the scale.
    pub fn shade(self) -> f32 { match self { Self::Free => 0.17, Self::Other => 0.33, Self::Special => 0.72, Self::Never => 0.95 } }
    pub fn name(self, way: Way) -> &'static str {
        match (way, self) {
            (Way::Mould, Self::Free) => word!("One half"), (Way::Mould, Self::Other) => word!("Other half"), (Way::Mould, Self::Special) => word!("Needs a slide"), (Way::Mould, Self::Never) => word!("Cannot leave"),
            (Way::Print, Self::Special) => word!("Overhangs"), (Way::Print, _) => word!("Holds itself up"),
            (_, Self::Special) => word!("Special cutter"), (_, Self::Never) => word!("No cutter gets there"), _ => word!("Cut straight"),
        }
    }
    pub fn all(way: Way) -> &'static [Reached] { match way { Way::Mould => &[Self::Free, Self::Other, Self::Special, Self::Never], Way::Print => &[Self::Free, Self::Special], _ => &[Self::Free, Self::Special, Self::Never] } }
}

/// The part in colours.
#[derive(Clone, Debug)]
pub struct Shown {
    pub mesh: Arc<Mesh>, pub bent: Arc<Bent>,
    /// For every triangle the number behind its colour, mm. None where there is none.
    pub mm: Vec<Option<f64>>, pub reached: Vec<Reached>,
    /// The number at the calm end of the scale.
    pub top: f64,
}

/// More than this from upright a print hangs in the air.
const STEEP: f64 = 0.7072;

/// `top` is the thickness that nobody has to think about any more.
pub fn see(l: &Look, v: &Verdict, what: See, top: f64) -> Shown {
    let n = l.mid.len();
    let mut mm = vec![None; n];
    let mut reached = vec![Reached::Free; n];
    let mut top = top;
    let shade: Vec<f32> = match what {
        See::Points => v.heat.iter().map(|h| match h { Heat::Fine => -1.0, Heat::Warn => Reached::Special.shade(), Heat::Bad => Reached::Never.shade() }).collect(),
        See::Walls => (0..n).map(|t| { let w = l.wall[t].unwrap_or(l.ball[t]); mm[t] = Some(w); 1.0 - (w / top).min(1.0) as f32 }).collect(),
        See::Rounds => {
            top = l.nooks.iter().map(|k| k.r).fold(1.0, f64::max).min(10.0).ceil();
            let mut of = vec![None; l.faces.len()];
            for k in &l.nooks { of[k.face] = Some(k.r); }
            (0..n).map(|t| { mm[t] = of[l.face(t)]; mm[t].map_or(-1.0, |r| 1.0 - (r / top).min(1.0) as f32) }).collect()
        }
        See::Reach => {
            let free: Vec<Option<&Vec<bool>>> = v.from.iter().map(|d| l.ways.iter().position(|w| w.dot(*d) > 0.99999).map(|i| &l.free[i])).collect();
            let on = |k: usize, t: usize| free.get(k).copied().flatten().is_some_and(|f| f[t]);
            let up = v.from.first().copied().unwrap_or(Vec3::Z);
            let low = l.mid.iter().map(|p| p.dot(up)).fold(f64::INFINITY, f64::min);
            for t in 0..n {
                reached[t] = match v.way {
                    Way::Print => if l.out[t].dot(up) < -STEEP && l.mid[t].dot(up) > low + 0.05 { Reached::Special } else { Reached::Free },
                    Way::Mould => if on(0, t) { Reached::Free } else if on(1, t) { Reached::Other } else { match v.heat[t] { Heat::Bad => Reached::Never, Heat::Warn => Reached::Special, Heat::Fine => Reached::Free } },
                    _ => if (0..free.len()).any(|k| on(k, t)) { Reached::Free } else { match v.heat[t] { Heat::Bad => Reached::Never, Heat::Warn => Reached::Special, Heat::Fine => Reached::Free } },
                };
            }
            reached.iter().map(|r| r.shade()).collect()
        }
    };
    let (mesh, corners) = apart(l);
    let bent = Bent::new(corners.iter().map(|t| [shade[*t as usize], 0.0, 0.0, 0.0]).collect(), vec![[0.0; 4]; mesh.edges.iter().map(|e| e.pts.len()).sum()]);
    Shown { mesh, bent: Arc::new(bent), mm, reached, top }
}
/// No triangle shares a corner with another one: a colour ends where its triangle ends. Says also which triangle a corner belongs to.
fn apart(l: &Look) -> (Arc<Mesh>, Vec<u32>) {
    let m = &l.mesh;
    let v = m.tri.iter().flatten().map(|i| m.v[*i as usize]).collect();
    let n = m.tri.len() as u32;
    (Arc::new(Mesh::new(v, (0..n).map(|t| [3 * t, 3 * t + 1, 3 * t + 2]).collect(), m.faces, m.edges.clone())), (0..3 * n).map(|c| c / 3).collect())
}
impl Shown {
    /// The triangle of a face that is closest to a place.
    pub fn under(&self, l: &Look, face: usize, at: Vec3) -> Option<usize> { l.of(&[face]).min_by(|a, b| l.mid[*a].dist(at).total_cmp(&l.mid[*b].dist(at))) }
}
impl Look {
    /// From where a place can be seen, as close as possible to `now` and to straight on.
    pub fn sight(&self, at: Vec3, out: Vec3, now: Vec3) -> Vec3 {
        let p = at + out * (0.02 + self.long() * 1e-4);
        let mut best = (f64::NEG_INFINITY, out);
        for x in -2i32..=2 { for y in -2i32..=2 { for z in -2i32..=2 {
            let Some(d) = Vec3::new(x.into(), y.into(), z.into()).normalized() else { continue };
            if x.abs().max(y.abs()).max(z.abs()) != 2 || d.dot(out) < 0.08 || !self.clear(p, d) { continue; }
            let s = d.dot(out).min(0.8) + 0.5 * d.dot(now) + 0.2 * d.z;
            if s > best.0 { best = (s, d); }
        } } }
        best.1
    }
}
