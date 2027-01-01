//! Joints that move in a film: worked out once for all scenes, then asked for any moment.
use ecad_say::{Said, say};
use app_doc::Body as Name;
use app_doc::app_joint::{Assembly, CompId, JointId, Leg, Place, Val};
use app_doc::reel::{Drive, Scene};
use kern_math::Transform;
use std::collections::HashMap;

/// So many places in a second are worked out; between them it goes straight.
const RATE: f64 = 30.0;
/// The steps of names from here on are the pieces of cables that bend: they never come apart.
pub const LINK: u32 = 1 << 30;
/// Tells where the pieces of cables stand, when the components stand like this. They are the same pieces every time.
pub type Links<'a> = &'a dyn Fn(&dyn Fn(CompId) -> Place) -> Vec<(Name, Place)>;

/// How bodies stand at each moment, against how they stand when the film begins.
#[derive(Clone, Debug, Default)]
pub struct Motion {
    /// The bodies that move at all, by their place in each row.
    who: HashMap<Name, usize>,
    /// For each scene its moments, evenly from the first to the last. One alone: nothing moves in it.
    rows: Vec<Vec<Vec<Place>>>,
    /// Back to the origin from where each one stands at the beginning.
    back: Vec<Transform>,
    /// The scene that cannot be as it is told, and why. It stands still there.
    pub trouble: Option<(usize, Said)>,
}

/// Gently, and without a jump of the speed.
fn swing(x: f64) -> f64 { let x = x.clamp(0.0, 1.0); x * x * x * (x * (6.0 * x - 15.0) + 10.0) }
fn times(d: &Drive, long: f64) -> (f64, f64) { let (a, b) = if d.until > d.from { (d.from, d.until) } else { (0.0, long) }; (a.clamp(0.0, long), b.clamp(0.0, long)) }
fn val(d: &Drive) -> Val { JointId::new(d.joint).val(d.value as u8) }

/// One scene, step by step. `mech` stands at its end afterwards.
fn scene(mech: &mut Assembly, s: &Scene, comps: &[CompId]) -> Result<Vec<HashMap<CompId, Place>>, Said> {
    let long = s.long();
    let shot = |m: &Assembly| comps.iter().map(|c| (*c, m.world(*c))).collect::<HashMap<_, _>>();
    let n = (long * RATE).ceil().max(1.0) as usize;
    let at = |i: usize| long * i as f64 / n as f64;
    // it is cut where one begins or ends, because only then it is known where the next one starts from
    let mut cuts: Vec<usize> = s.drives.iter().flat_map(|d| { let (a, b) = times(d, long); [(a / long * n as f64).round() as usize, (b / long * n as f64).round() as usize] }).chain([0, n]).collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut begins: Vec<Option<f64>> = vec![None; s.drives.len()];
    let mut out = vec![shot(mech)];
    for w in cuts.windows(2) {
        let now: Vec<(usize, f64, f64)> = s.drives.iter().enumerate().filter_map(|(k, d)| { let (a, b) = times(d, long); (b > a && a < at(w[1]) - 1e-9 && b > at(w[0]) + 1e-9).then_some((k, a, b)) }).collect();
        if now.is_empty() { let last = out[out.len() - 1].clone(); out.extend((w[0]..w[1]).map(|_| last.clone())); continue; }
        for (k, ..) in &now {
            if begins[*k].is_some() { continue; }
            let d = &s.drives[*k];
            let v = *mech.joint(val(d).joint).and_then(|j| j.values().get(d.value as usize)).ok_or(say!("A joint of this scene is not there any more."))?;
            // the whole way is refused, not the first bit of it that is too far
            if v.lo.is_some_and(|l| d.to < l) || v.hi.is_some_and(|h| d.to > h) { mech.go(val(d), d.to).map_err(|e| e.why)?; }
            begins[*k] = Some(v.now);
        }
        // the ends of the pieces lie a little beside the times that were asked for, so the last step is the whole way
        let legs: Vec<Leg> = (w[0] + 1..=w[1]).map(|i| Leg { to: now.iter().map(|&(k, a, b)| { let d = &s.drives[k]; let from = begins[k].unwrap_or(d.to); let x = (at(i) - a) / (b - a); (val(d), if x >= 1.0 - 0.5 / n as f64 { d.to } else { from + (d.to - from) * swing(x) }) }).collect(), seconds: long / n as f64, even: true }).collect();
        let t = mech.motion(&legs, RATE).map_err(|e| e.why)?;
        for i in 1..=legs.len() { t.show(mech, t.seconds() * i as f64 / legs.len() as f64); out.push(shot(mech)); }
    }
    Ok(out)
}

impl Motion {
    /// `who` tells to which component each body belongs.
    pub fn new(mech: &Assembly, who: &[(Name, CompId)], scenes: &[Scene]) -> Self { Self::with(mech, who, scenes, &|_| vec![]) }
    /// The same with cables between them.
    pub fn with(mech: &Assembly, who: &[(Name, CompId)], scenes: &[Scene], links: Links) -> Self {
        if scenes.iter().all(|s| s.drives.is_empty()) { return Self::default(); }
        let mut m = mech.clone();
        let mut comps: Vec<CompId> = mech.components().iter().map(|c| c.id).collect();
        comps.sort_unstable();
        comps.dedup();
        let mut rows: Vec<Vec<HashMap<CompId, Place>>> = vec![];
        let mut trouble = None;
        for (i, s) in scenes.iter().enumerate() {
            let still = |m: &Assembly| vec![comps.iter().map(|c| (*c, m.world(*c))).collect()];
            if s.drives.is_empty() { rows.push(still(&m)); continue; }
            let was = m.clone();
            match scene(&mut m, s, &comps) { Ok(r) => rows.push(r), Err(e) => { trouble.get_or_insert((i, e)); m = was; rows.push(still(&m)); } }
        }
        // only what moves is kept
        let stirs = |c: &CompId| rows.iter().flatten().any(|r| r[c] != rows[0][0][c]);
        let moving: Vec<CompId> = comps.iter().copied().filter(stirs).collect();
        let bent: Vec<Vec<Vec<(Name, Place)>>> = if moving.is_empty() { vec![] } else { rows.iter().map(|l| l.iter().map(|r| links(&|c| r.get(&c).copied().unwrap_or(Place::HOME))).collect()).collect() };
        let who: HashMap<Name, usize> = who.iter().filter_map(|(n, c)| Some((*n, moving.iter().position(|m| m == c)?))).collect();
        let back = moving.iter().map(|c| rows[0][0][c].transform().inverse()).collect();
        let rows = rows.iter().map(|l| l.iter().map(|r| moving.iter().map(|c| r[c]).collect()).collect()).collect();
        let mut out = Self { who, rows, back, trouble };
        if let Some(first) = bent.first().and_then(|l| l.first()) {
            for (i, (n, p)) in first.iter().enumerate() { out.who.insert(*n, moving.len() + i); out.back.push(p.transform().inverse()); }
            for (l, b) in out.rows.iter_mut().flatten().zip(bent.iter().flatten()) { l.extend(b.iter().map(|p| p.1)); }
        }
        out
    }
    /// How far a body has been moved at a time of a scene.
    pub fn at(&self, scene: usize, t: f64, long: f64, name: Name) -> Option<Transform> {
        let (k, row) = (*self.who.get(&name)?, self.rows.get(scene)?);
        let x = (t / long.max(1e-9)).clamp(0.0, 1.0) * (row.len() - 1) as f64;
        let i = (x.floor() as usize).min(row.len() - 1);
        let (a, b) = (row[i][k], row[(i + 1).min(row.len() - 1)][k]);
        Some(self.back[k].then(&between(a, b, x - i as f64).transform()))
    }
    pub fn is_empty(&self) -> bool { self.who.is_empty() }
}
/// A part of the way from `a` to `b`, which lie close together.
fn between(a: Place, b: Place, x: f64) -> Place {
    if x <= 1e-6 { return a; }
    let near: f64 = a.turn.iter().zip(&b.turn).map(|(p, q)| p * q).sum();
    let q: [f64; 4] = std::array::from_fn(|i| a.turn[i] * (1.0 - x) + b.turn[i] * if near < 0.0 { -x } else { x });
    let l = q.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
    Place { turn: q.map(|v| v / l), at: a.at.lerp(b.at, x) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_doc::app_joint::{Connector, Kind, Vec3};

    /// Two arms behind each other, each 100 long.
    fn arms() -> (Assembly, [(Name, CompId); 3], [u32; 2]) {
        let mut m = Assembly::new();
        let [a, b, c] = ["Base", "Upper", "Lower"].map(|n| m.part(n));
        m.set_ground(a, true).unwrap();
        let on = |c, x| Connector::along(c, Vec3::new(x, 0.0, 0.0), Vec3::Z);
        let j = m.add(Kind::Turning.between(on(a, 0.0), on(b, 0.0)).name("Shoulder").limits(-90.0, 90.0)).unwrap().id;
        let k = m.add(Kind::Turning.between(on(b, 100.0), on(c, 0.0)).name("Elbow")).unwrap().id;
        (m, [(Name { step: 1, piece: 0 }, a), (Name { step: 2, piece: 0 }, b), (Name { step: 3, piece: 0 }, c)], [j.number(), k.number()])
    }
    #[test]
    fn joints_move_one_after_the_other_and_stay() {
        let (m, who, [j, k]) = arms();
        let go = |joint, to, from, until| Drive { joint, to, from, until, ..Drive::default() };
        let scenes = [Scene { long: 2.0, drives: vec![go(j, 90.0, 0.0, 1.0), go(k, -90.0, 1.0, 2.0)], ..Scene::default() }, Scene { long: 1.0, ..Scene::default() }, Scene { long: 1.0, drives: vec![go(j, 0.0, 0.0, 0.0)], ..Scene::default() }];
        let f = Motion::new(&m, &who, &scenes);
        assert_eq!(f.trouble, None);
        assert!(f.at(0, 1.0, 2.0, who[0].0).is_none(), "the base stands still");
        let tip = |s: usize, t: f64| f.at(s, t, scenes[s].long, who[2].0).unwrap().point(Vec3::new(200.0, 0.0, 0.0));
        let near = |p: Vec3, x: f64, y: f64| assert!((p - Vec3::new(x, y, 0.0)).norm() < 1e-6, "{p:?}");
        near(tip(0, 0.0), 200.0, 0.0);
        near(tip(0, 0.5), 200.0 * 45f64.to_radians().cos(), 200.0 * 45f64.to_radians().sin());
        near(tip(0, 1.0), 0.0, 200.0);
        near(tip(0, 2.0), 100.0, 100.0);
        near(tip(1, 0.5), 100.0, 100.0);
        // the elbow keeps its angle while the shoulder goes back
        near(tip(2, 1.0), 100.0, -100.0);
        // between two moments it goes on evenly
        let (a, b, c) = (tip(0, 0.500), tip(0, 0.510), tip(0, 0.520));
        assert!((b - a).norm() > 0.5 && ((c - b).norm() / (b - a).norm() - 1.0).abs() < 0.05);
    }
    #[test]
    fn what_cannot_be_is_told_and_stands_still() {
        let (m, who, [j, _]) = arms();
        let s = [Scene { drives: vec![Drive { joint: j, to: 120.0, ..Drive::default() }], ..Scene::default() }];
        let f = Motion::new(&m, &who, &s);
        assert_eq!(f.trouble, Some((0, "120° is above its upper limit of 90°.".into())));
        assert!(f.is_empty());
    }
}
