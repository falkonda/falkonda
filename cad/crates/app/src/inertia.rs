//! How hard a part is to turn: its moments of inertia around its own centre of mass. They are worked out beside the window when somebody asks.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::{El, act, fmt, kv, link, value, wide};
use crate::theme::T;
use crate::work::Work;
use app_doc::tables::material;
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::kernel::Kernel;

/// Whether they are asked for, and what is known by the shape: products of two coordinates over the volume, xx, yy, zz, yz, zx, xy.
#[derive(Default)]
pub struct Turning { pub open: bool, known: Vec<(u64, Option<[f64; 6]>)>, run: bool }

/// Around X, Y and Z, and the three of the axes that a thing turns around without shaking, the smallest first. g mm².
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inertia { pub around: [f64; 3], pub own: [f64; 3] }

/// The three own values of a symmetric matrix, smallest first: a, b, c on the diagonal, d = yz, e = zx, f = xy.
fn own([a, b, c, d, e, f]: [f64; 6]) -> [f64; 3] {
    let m = (a + b + c) / 3.0;
    let p = (((a - m).powi(2) + (b - m).powi(2) + (c - m).powi(2) + 2.0 * (d * d + e * e + f * f)) / 6.0).sqrt();
    if p <= 1e-15 * m.abs() { return [m; 3]; }
    let (a, b, c, d, e, f) = ((a - m) / p, (b - m) / p, (c - m) / p, d / p, e / p, f / p);
    let r = ((a * (b * c - d * d) - f * (f * c - d * e) + e * (f * d - b * e)) / 2.0).clamp(-1.0, 1.0);
    let q = r.acos() / 3.0;
    let mut l = [0.0, 1.0, 2.0].map(|k| m + 2.0 * p * (q + k * std::f64::consts::TAU / 3.0).cos());
    l.sort_by(f64::total_cmp);
    l
}
impl Work {
    /// None as long as it is not worked out, or where nothing has a weight.
    pub fn inertia(&self) -> Option<Inertia> {
        let (_, _, c) = self.mass()?;
        let mut s = [0.0; 6];
        for b in self.shown.iter().filter(|b| !b.solid.body.sheet) {
            let k = self.turning.known.iter().find(|k| k.0 == b.seen.mesh.id)?.1?;
            let m = b.solid.body.mass().ok()?;
            let w = material(self.part.material_of(b.solid.id)).grams(1.0);
            let d: Vec3 = m.center - c;
            for (s, v) in s.iter_mut().zip(k.iter().zip([d.x * d.x, d.y * d.y, d.z * d.z, d.y * d.z, d.z * d.x, d.x * d.y]).map(|(k, o)| w * (k + m.volume * o))) { *s += v; }
        }
        let [xx, yy, zz, yz, zx, xy] = s;
        let around = [yy + zz, zz + xx, xx + yy];
        (around[0] > 0.0).then(|| Inertia { around, own: own([around[0], around[1], around[2], -yz, -zx, -xy]) })
    }
}
/// With a unit that keeps the number short.
pub fn written(v: f64) -> Said {
    let v = crate::trial::about5(v);
    if v >= 1e9 { say!("{} kg m²", fmt(v / 1e9, 4)) } else if v >= 1e6 { say!("{} kg mm²", wide_or(v / 1e3)) } else { say!("{} g mm²", wide_or(v)) }
}
fn wide_or(v: f64) -> String { if v >= 1000.0 { wide(v) } else { fmt(v, if v < 10.0 { 3 } else { 1 }) } }

impl App {
    /// Works out what is asked for and not known yet.
    pub fn inertia_tick(&mut self) {
        let Some(w) = self.here.and_then(|id| self.works.iter_mut().find(|w| w.id == id)) else { return };
        if !w.turning.open || w.turning.run || w.asm.is_some() { return; }
        let ids: Vec<u64> = w.shown.iter().map(|s| s.seen.mesh.id).collect();
        w.turning.known.retain(|k| ids.contains(&k.0));
        let Some((id, body)) = w.shown.iter().filter(|s| !s.solid.body.sheet).map(|s| (s.seen.mesh.id, &s.solid.body)).find(|(id, _)| !w.turning.known.iter().any(|k| k.0 == *id)).map(|(i, b)| (i, b.clone())) else { return };
        w.turning.run = true;
        let work = w.id;
        self.worker.quiet(move || {
            let r = Occt.squares(&body).ok();
            move |a: &mut App| { if let Some(w) = a.works.iter_mut().find(|w| w.id == work) { w.turning.run = false; w.turning.known.push((id, r)); } a.dirty = true; }
        });
    }
    pub fn inertia_busy(&self) -> bool { self.work().is_some_and(|w| w.turning.open && w.turning.run) }
}
/// The lines in the list of what a part weighs.
/// Opens and closes them. It stands beside the mass, so that it takes no room of its own while they are closed.
pub fn switch(t: T, w: &Work, name: impl ecad_say::Say) -> El {
    let open = w.turning.open;
    link(t, name, act(move |a| { if let Some(w) = a.work_mut() { w.turning.open = !open; } a.dirty = true; })).id("inertia").tip(say!("Moments of inertia"), "", say!("How much it resists being turned, around each axis"))
}
pub fn lines(t: T, w: &Work) -> Vec<El> {
    if !w.turning.open { return vec![]; }
    let mut l = vec![kv(t, say!("Moments of inertia"), switch(t, w, say!("Hide")))];
    let Some(i) = w.inertia() else {
        l.push(kv(t, "", value(t, if w.turning.known.iter().any(|k| k.1.is_none()) { say!("This shape can't be worked out") } else if w.mass().is_some_and(|m| m.1 <= 0.0) { say!("needs a material") } else { say!("is worked out …") })));
        return l;
    };
    for (n, v) in [say!("Around X"), say!("Around Y"), say!("Around Z")].into_iter().zip(i.around) { l.push(kv(t, &n, value(t, written(v))).tip(&n, "", say!("Through the centre of mass, along the axis of the part"))); }
    // a shape that is not even has axes of its own
    let mut s = i.around;
    s.sort_by(f64::total_cmp);
    if s.iter().zip(i.own).any(|(a, b)| (a - b).abs() > 1e-6 * a) { for (n, v) in [say!("Smallest of all"), say!("In between"), say!("Largest of all")].into_iter().zip(i.own) { l.push(kv(t, &n, value(t, written(v))).tip(&n, "", say!("Around its own axes, about which it turns without shaking"))); } }
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn own_values() {
        // turned by 30° around Z it still has the same three
        let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
        let (x, y) = (5.0, 11.0);
        let l = own([x * c * c + y * s * s, x * s * s + y * c * c, 7.0, 0.0, 0.0, (x - y) * c * s]);
        assert!(l.iter().zip([5.0, 7.0, 11.0]).all(|(a, b)| (a - b).abs() < 1e-12), "{l:?}");
        assert_eq!(own([3.0, 3.0, 3.0, 0.0, 0.0, 0.0]), [3.0; 3]);
    }
}
