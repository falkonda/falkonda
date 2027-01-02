//! A film as pictures in time: where the camera stands, where each body is and what is said, for any moment of a [`Reel`](app_doc::reel::Reel).
use crate::apart::{Rough, Way, along, ways};
use crate::clip::Shown;
use crate::film::RATE;
use crate::letters::{Pen, Said};
use crate::motion::Motion;
use crate::{Stand, Thing, opening};
use app_doc::Body as Name;
use app_doc::pic::Pic;
use app_doc::reel::{Come, Cut, Drive, Eye, Pace, Place, Scene, Style};
use kern_math::{Aabb3, Transform, Vec3};
use ecad_say::{Said as Told};
use std::f64::consts::TAU;
use std::sync::Arc;

/// How long one picture melts into another, and how long it takes out of nothing, in seconds.
const MIX: f64 = 0.5;
const FADE: f64 = 0.7;
/// How much of the picture a part fills that is seen whole.
const FULL: f64 = 0.84;

/// What a film can say by itself about the part. All of it is measured, none of it made up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts { pub name: String, /** How large it is, in words. */ pub size: String, /** Such as "Aluminium, 182 g". */ pub made: String, /** So many bodies. */ pub bodies: usize, /** How its joints move, and how long that takes in seconds. Nothing: they stand still. */ pub goes: Vec<Drive>, pub goes_for: f64 }

/// The camera, against a point that it looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Aim { c: Vec3, /** Aside of it, to the right and up. */ aside: [f64; 2], yaw: f64, pitch: f64, h: f64, /** How far before the middle it is sharp. */ sharp: f64, blur: f64, near: f64 }

/// One picture of the film.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub scene: usize, pub stand: Stand,
    /// Half the height of what is seen, and where the camera stands: for a stage that shows the same.
    pub h: f64, pub yaw: f64, pub pitch: f64, pub target: Vec3,
    /// How far the light has gone around the part, as the camera does it when the part turns.
    pub turn: f64,
    /// How high the floor lies: under what is there, as it stands before anything moves. So one sees that a part is lifted.
    pub floor: Option<f64>,
    /// Where each of the things is, and whether it is there.
    pub places: Vec<(Transform, bool)>,
    /// Sharp around this place, by so many mm. Nothing: everywhere.
    pub sharp: Option<(Vec3, f64)>,
    pub said: Said, /** A clip stands there instead of the part. */ pub show: Option<Shown>,
    /// How much of the picture is there, the rest is the colour of the ground.
    pub there: f64,
    /// So much of the last picture of the scene before still lies over it.
    pub before: f64,
}

struct Group { name: Option<Name>, things: Vec<usize>, dots: Vec<Vec3>, middle: Vec3 }

/// A film that is ready to be asked for its pictures.
pub struct Plan { scenes: Vec<Scene>, aims: Vec<(Aim, Aim, f64)>, groups: Vec<Group>, ways: Vec<Way>, places: Vec<Transform>, motion: Arc<Motion>, lens: f64, middle: Vec3, out: bool, size: f64, wide: (u32, u32) }

fn soft(x: f64) -> f64 { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) }
fn swing(x: f64) -> f64 { let x = x.clamp(0.0, 1.0); x * x * x * (x * (6.0 * x - 15.0) + 10.0) }
fn mix(a: f64, b: f64, k: f64) -> f64 { a + (b - a) * k }
fn axes(yaw: f64, pitch: f64) -> [Vec3; 3] { let ((sy, cy), (sp, cp)) = (yaw.sin_cos(), pitch.sin_cos()); let (z, x) = (Vec3::new(cp * cy, cp * sy, sp), Vec3::new(-sy, cy, 0.0)); [x, z.cross(x), z] }
fn round_z(p: Vec3, about: Vec3, a: f64) -> Vec3 { let ((s, c), d) = (a.sin_cos(), p - about); about + Vec3::new(d.x * c - d.y * s, d.x * s + d.y * c, d.z) }

/// The way a body comes out of the others, in whole mm. What lies lowest goes up, for there is the ground below it.
pub fn way_out(things: &[Thing], name: Name) -> [f64; 3] {
    let mut names: Vec<Option<Name>> = vec![];
    for t in things { if !names.contains(&t.name) { names.push(t.name); } }
    let of: Vec<Vec<(&Rough, Transform)>> = names.iter().map(|n| things.iter().filter(|t| t.name == *n).map(|t| (&*t.rough, t.place)).collect()).collect();
    let w = names.iter().position(|n| *n == Some(name)).map_or(Vec3::ZERO, |i| ways(&of)[i].by);
    if w.norm() >= 1.0 { return [w.x, w.y, w.z].map(f64::round); }
    let b = Aabb3::from_points(things.iter().filter(|t| t.name == Some(name)).flat_map(|t| t.rough.dots(200, &t.place)));
    [0.0, 0.0, if b.is_empty() { 10.0 } else { (b.size().norm() * 0.6).round().max(1.0) }]
}

/// The scenes that are shown: those made by hand, those of a ready film, or one turn.
pub fn scenes(pic: &Pic, facts: &Facts) -> Vec<Scene> {
    if !pic.reel.scenes.is_empty() { return pic.reel.scenes.clone(); }
    match pic.reel.style { Some(s) if s != Style::Turntable => ready(s, facts), _ => { let mut l = ready(Style::Turntable, facts); if pic.film > 0 { l[0].long = f64::from(pic.film.min(60)); } l } }
}
/// A ready film for this very part.
pub fn ready(style: Style, f: &Facts) -> Vec<Scene> {
    let eye = |turn, tilt, zoom| Eye { turn, tilt, zoom, ..Eye::default() };
    let near = |turn, tilt, zoom| Eye { blur: 0.55, ..eye(turn, tilt, zoom) };
    let several = f.bodies > 1;
    let parts = if several { app_ui::tongue::shown(&ecad_say::say!("{n} part|{n} parts", n = f.bodies)) } else { String::new() };
    let mut l = match style {
        Style::Launch => {
            let mut l = vec![
                Scene { long: 3.2, from: near(-78.0, 13.0, 3.1), to: near(-60.0, 17.0, 2.7), pace: Pace::Even, cut: Cut::Fade, ..Scene::default() },
                Scene { long: 3.0, from: near(-24.0, 30.0, 2.5), to: near(-36.0, 24.0, 2.2), pace: Pace::Even, ..Scene::default() },
                Scene { long: 4.2, from: eye(-72.0, 14.0, 1.0), to: eye(-54.0, 20.0, 1.0), pace: Pace::Even, title: f.name.clone(), say: f.size.clone(), ..Scene::default() },
            ];
            if several { l.push(Scene { long: 4.6, from: eye(-54.0, 20.0, 1.0), to: eye(-40.0, 16.0, 1.0), cut: Cut::On, apart: [0.0, 1.0], say: parts, ..Scene::default() }); l.push(Scene { long: 3.4, from: eye(-40.0, 16.0, 1.0), to: eye(-50.0, 18.0, 1.0), cut: Cut::On, apart: [1.0, 0.0], ..Scene::default() }); }
            l.push(Scene { long: 3.6, from: eye(-44.0, 24.0, 1.0), to: eye(-56.0, 19.0, 1.0), cut: if several { Cut::Mix } else { Cut::Hard }, pace: Pace::Even, title: f.name.clone(), say: f.made.clone(), ..Scene::default() });
            l
        }
        Style::Catalogue => vec![
            Scene { long: 3.4, from: eye(-66.0, 28.0, 1.0), to: eye(-54.0, 24.0, 1.0), cut: Cut::Fade, title: f.name.clone(), say: f.size.clone(), ..Scene::default() },
            Scene { long: 2.6, from: near(-52.0, 30.0, 2.4), to: near(-42.0, 26.0, 2.5), cut: Cut::Mix, pace: Pace::Even, ..Scene::default() },
            Scene { long: 2.6, from: eye(-90.0, 62.0, 1.0), to: eye(-80.0, 54.0, 1.0), cut: Cut::Mix, pace: Pace::Even, ..Scene::default() },
            Scene { long: 5.0, from: eye(-58.0, 22.0, 1.0), to: eye(-58.0, 22.0, 1.0), cut: Cut::Mix, turn: 360.0, say: f.made.clone(), ..Scene::default() },
        ],
        Style::Apart => vec![
            Scene { long: 2.6, from: eye(-64.0, 20.0, 1.0), to: eye(-58.0, 20.0, 1.0), cut: Cut::Fade, title: f.name.clone(), say: f.size.clone(), ..Scene::default() },
            Scene { long: 4.4, from: eye(-58.0, 20.0, 1.0), to: eye(-44.0, 16.0, 1.0), cut: Cut::On, apart: [0.0, 1.0], ..Scene::default() },
            Scene { long: 3.2, from: eye(-44.0, 16.0, 1.0), to: eye(-34.0, 16.0, 1.0), cut: Cut::On, pace: Pace::Even, apart: [1.0, 1.0], say: parts, ..Scene::default() },
            Scene { long: 4.0, from: eye(-34.0, 16.0, 1.0), to: eye(-52.0, 21.0, 1.0), cut: Cut::On, apart: [1.0, 0.0], ..Scene::default() },
            Scene { long: 2.4, from: eye(-52.0, 21.0, 1.0), to: eye(-55.0, 21.0, 1.0), cut: Cut::On, title: f.name.clone(), say: f.made.clone(), ..Scene::default() },
        ],
        Style::Turntable => vec![Scene { long: 6.0, from: eye(-58.0, 24.0, 1.0), to: eye(-58.0, 24.0, 1.0), pace: Pace::Even, turn: 360.0, ..Scene::default() }],
        Style::Short => vec![
            Scene { long: 1.4, from: near(-70.0, 16.0, 2.8), to: near(-58.0, 20.0, 2.4), pace: Pace::Even, cut: Cut::Hard, ..Scene::default() },
            Scene { long: 1.6, from: near(-30.0, 34.0, 2.2), to: near(-42.0, 28.0, 1.9), pace: Pace::Even, ..Scene::default() },
            Scene { long: 2.6, from: eye(-90.0, 20.0, 1.0), to: eye(-54.0, 22.0, 1.0), title: f.name.clone(), say: f.size.clone(), apart: if several { [0.6, 0.0] } else { [0.0; 2] }, ..Scene::default() },
            Scene { long: 1.6, from: eye(-54.0, 22.0, 1.0), to: eye(-50.0, 22.0, 1.0), cut: Cut::On, title: f.name.clone(), say: f.size.clone(), ..Scene::default() },
        ],
    };
    // how it moves is shown once it has been seen whole, and it goes on from where the camera stands
    if !f.goes.is_empty() && f.goes_for > 0.0 && let Some(i) = l.iter().position(|s| !s.title.is_empty()) && style != Style::Turntable {
        let long = f.goes_for.clamp(1.0, 60.0);
        let k = long / f.goes_for;
        let to = l[i].to;
        l.insert(i + 1, Scene { long, from: to, to: Eye { turn: to.turn + 14.0, ..to }, pace: Pace::Even, cut: Cut::On, drives: f.goes.iter().map(|d| Drive { from: d.from * k, until: d.until * k, ..*d }).collect(), ..Scene::default() });
    }
    l
}
/// A film that goes round begins and ends without a break.
fn round(l: &[Scene]) -> bool { matches!(l, [s] if s.turn.rem_euclid(360.0) == 0.0 && s.turn != 0.0 && s.cut != Cut::Fade) }

impl Plan {
    /// `wide` is how large the film is, which decides where there is room for words.
    pub fn new(things: &[Thing], pic: &Pic, facts: &Facts, wide: (u32, u32)) -> Self { Self::moving(things, pic, facts, wide, Arc::default()) }
    /// The same with joints that move, as [`Motion`] has worked it out for [`scenes`].
    pub fn moving(things: &[Thing], pic: &Pic, facts: &Facts, wide: (u32, u32), motion: Arc<Motion>) -> Self {
        let scenes = scenes(pic, facts);
        let mut groups: Vec<Group> = vec![];
        for (i, t) in things.iter().enumerate() {
            // what has no name, such as a circuit board with all that is on it, stays together
            match groups.iter_mut().find(|g| g.name == t.name) { Some(g) => g.things.push(i), None => groups.push(Group { name: t.name, things: vec![i], dots: vec![], middle: Vec3::ZERO }) }
        }
        let most = (24_000 / groups.len().max(1)).clamp(60, 3000);
        for g in &mut groups {
            g.dots = g.things.iter().flat_map(|i| things[*i].rough.dots((most / g.things.len()).max(24), &things[*i].place)).collect();
            g.middle = Aabb3::from_points(g.dots.iter().copied()).center();
        }
        let of: Vec<Vec<(&Rough, Transform)>> = groups.iter().map(|g| g.things.iter().map(|i| (&*things[*i].rough, things[*i].place)).collect()).collect();
        let ways = if scenes.iter().any(|s| s.apart != [0.0; 2]) { ways(&of) } else { vec![Way { by: Vec3::ZERO, turn: 0.0 }; groups.len()] };
        let ways = ways.into_iter().zip(&groups).map(|(w, g)| if g.name.is_some_and(|n| n.step >= crate::motion::LINK && n.step < u32::MAX / 2) { Way { by: Vec3::ZERO, turn: 0.0 } } else { w }).collect::<Vec<_>>();
        let all = Aabb3::from_points(groups.iter().flat_map(|g| g.dots.iter().copied()));
        let (middle, size) = if all.is_empty() { (Vec3::ZERO, 1.0) } else { (all.center(), (all.size().norm() / 2.0).max(1e-3)) };
        let out = pic.reel.out && pic.reel.style != Some(Style::Turntable) && !round(&scenes);
        let mut p = Self { scenes, aims: vec![], groups, ways, places: things.iter().map(|t| t.place).collect(), motion, lens: pic.lens, middle, out, size, wide };
        for i in 0..p.scenes.len() {
            let s = p.scenes[i].clone();
            // behind a clip the camera goes on from where it stood before it
            if s.show.is_some() && let Some(l) = p.aims.last() { let l = l.1; p.aims.push((l, l, 0.0)); continue; }
            let mut from = p.aim(i, 0.0, &s.from);
            let to = p.aim(i, 1.0, &s.to);
            if s.cut == Cut::On && let Some(l) = p.aims.last() { from = l.1; }
            // the shorter way round
            let to = if s.cut == Cut::On { to } else { Aim { yaw: s.to.turn.to_radians(), ..to } };
            let bulge = p.bulge(i, &from, &to);
            p.aims.push((from, to, bulge));
        }
        p
    }
    pub fn scenes(&self) -> &[Scene] { &self.scenes }
    /// The scene whose joints cannot move as it says, and why.
    pub fn trouble(&self) -> Option<&(usize, Told)> { self.motion.trouble.as_ref() }
    /// In seconds.
    pub fn long(&self) -> f64 { self.scenes.iter().map(Scene::long).sum::<f64>().min(app_doc::reel::LONGEST) }
    /// So many of them the renderer makes, the others are clips.
    pub fn rendered(&self) -> usize { let l: f64 = self.scenes.iter().filter(|s| s.show.is_none()).map(Scene::long).sum(); ((l * f64::from(RATE)).round() as usize).min(self.pictures()) }
    pub fn pictures(&self) -> usize { (self.long() * f64::from(RATE)).round().max(1.0) as usize }
    /// When a scene begins.
    pub fn begins(&self, i: usize) -> f64 { self.scenes[..i.min(self.scenes.len())].iter().map(Scene::long).sum() }
    /// The scene at a time, and how far it is, in seconds.
    pub fn scene_at(&self, t: f64) -> (usize, f64) {
        let mut t = t.max(0.0);
        for (i, s) in self.scenes.iter().enumerate() { if t < s.long() - 1e-9 || i + 1 == self.scenes.len() { return (i, t.min(s.long())); } t -= s.long(); }
        (0, 0.0)
    }

    /// How far a group has been moved at a time of a scene.
    fn moved(&self, scene: usize, t: f64, g: usize) -> Transform {
        let mut out = Transform::IDENTITY;
        if let Some(p) = self.groups[g].name.and_then(|n| self.motion.at(scene, t, self.scenes[scene].long(), n)) { out = p; }
        let Some(name) = self.groups[g].name else { return out };
        for (i, s) in self.scenes[..=scene].iter().enumerate() {
            for m in s.moves.iter().filter(|m| m.body == name) {
                let (a, b) = if m.to > m.from { (m.from, m.to) } else { (0.0, s.long()) };
                let k = if i < scene { 1.0 } else { swing((t - a) / (b - a).max(1e-6)) };
                if k <= 0.0 { continue; }
                let v = |p: [f64; 3]| Vec3::new(p[0], p[1], p[2]);
                if m.turn != 0.0 && let Some(r) = Transform::rotation(m.at.map_or(self.groups[g].middle, v), v(m.axis), (m.turn * k).to_radians()) { out = out.then(&r); }
                out = out.then(&Transform::translation(v(m.by) * k));
            }
        }
        out
    }
    /// Where every group is: what was moved by hand, and how far it is all apart.
    fn state(&self, scene: usize, t: f64) -> Vec<(Transform, bool)> {
        let s = &self.scenes[scene];
        // it stands still for a moment before and after
        let k = if s.apart[0] == s.apart[1] { 0.0 } else { ((t / s.long() - 0.06) / 0.82).clamp(0.0, 1.0) };
        let x = mix(s.apart[0], s.apart[1], k);
        (0..self.groups.len()).map(|g| (self.moved(scene, t, g).then(&Transform::translation(self.ways[g].by * along(&self.ways[g], x))), self.groups[g].name.is_none_or(|n| !s.hide.contains(&n)))).collect()
    }
    fn dots(&self, scene: usize, t: f64) -> Vec<Vec3> { self.state(scene, t).iter().zip(&self.groups).filter(|(s, _)| s.1).flat_map(|((p, _), g)| g.dots.iter().map(|d| p.point(*d)).collect::<Vec<_>>()).collect() }

    /// The place with the most to see from here: many small shapes, near to the camera.
    fn spot(&self, dots: &[Vec3], z: Vec3) -> Vec3 {
        let cell = self.size * 0.24;
        let mut l: std::collections::BTreeMap<[i64; 3], (f64, Vec3)> = Default::default();
        for d in dots { let k = (*d - self.middle) / cell; let e = l.entry([k.x, k.y, k.z].map(|v| v.floor() as i64)).or_insert((0.0, Vec3::ZERO)); e.0 += 1.0; e.1 += *d; }
        let of = |e: &(f64, Vec3)| { let c = e.1 / e.0; e.0.sqrt() * (0.75 + ((c - self.middle) / self.size).dot(z)).max(0.02) };
        l.values().max_by(|a, b| of(a).total_cmp(&of(b))).map_or(self.middle, |e| e.1 / e.0)
    }
    fn aim(&self, scene: usize, at: f64, e: &Eye) -> Aim {
        let s = &self.scenes[scene];
        let dots = self.dots(scene, at * s.long());
        let (yaw, pitch) = (e.turn.to_radians(), e.tilt.clamp(-89.0, 90.0).to_radians());
        let zoom = e.zoom.clamp(0.2, 40.0);
        let b = Aabb3::from_points(dots.iter().copied());
        let center = if b.is_empty() { self.middle } else { b.center() };
        let tan = (opening(self.lens) / 2.0).tan();
        let aspect = f64::from(self.wide.0) / f64::from(self.wide.1);
        // a part that turns has to fit from all sides
        let sides = if s.turn.abs() > 20.0 { 24 } else { 1 };
        let about = if sides > 1 { Vec3::new(self.middle.x, self.middle.y, center.z) } else { center };
        let fit = |[x0, x1, y0, y1]: [f64; 4]| {
            let mut m = [f64::MIN; 4];
            for i in 0..sides {
                let [ex, ey, ez] = axes(yaw - s.turn.to_radians().clamp(-TAU, TAU) * f64::from(i) / f64::from(sides), pitch);
                for p in &dots {
                    let d = *p - about;
                    let (x, y, z) = (d.dot(ex) / aspect, d.dot(ey), d.dot(ez) * tan);
                    for (m, v) in m.iter_mut().zip([x + x1 * z, -x - x0 * z, y + y1 * z, -y - y0 * z]) { *m = m.max(v); }
                }
            }
            let h = ((m[0] + m[1]) / (x1 - x0)).max((m[2] + m[3]) / (y1 - y0)).max(self.size * 1e-3);
            // as near to the middle of the picture as there is room, and in the middle of what is left over above and below
            (h, [((m[0] - m[1]) / 2.0).clamp((m[0] - x1 * h).min(-m[1] - x0 * h), (m[0] - x1 * h).max(-m[1] - x0 * h)) * aspect, ((m[2] - y1 * h) + (-m[3] - y0 * h)) / 2.0])
        };
        let (free, above) = Pen::room(s, self.wide);
        let (h, aside) = if dots.is_empty() { (self.size, [0.0; 2]) } else if free + above == 0.0 || zoom > 1.3 { fit([-FULL, FULL, -FULL, FULL]) } else {
            // above the words, or beside them if that leaves it larger
            let over = fit(if above > 0.0 { [-FULL, FULL, -0.9, 1.0 - 2.0 * above] } else { [-FULL, FULL, -1.0 + 2.0 * free, 0.9] });
            if aspect > 1.2 && s.place != Place::Under { let beside = fit([-0.12, 0.92, -FULL, FULL]); if beside.0 < over.0 { beside } else { over } } else { over }
        };
        let [_, _, z] = axes(yaw, pitch);
        let look = e.look.map(|p| Vec3::new(p[0], p[1], p[2])).or_else(|| (zoom > 1.3 && !dots.is_empty()).then(|| { let mid = axes((s.from.turn + s.to.turn).to_radians() / 2.0, (s.from.tilt + s.to.tilt).to_radians() / 2.0); self.spot(&dots, mid[2]) }));
        let mut a = Aim { c: look.unwrap_or(about), aside: if look.is_some() { [0.0; 2] } else { aside }, yaw, pitch, h: h / zoom, sharp: 0.0, blur: e.blur.clamp(0.0, 1.0), near: zoom.max(1.0) };
        if a.blur > 0.0 {
            let [x, y, _] = axes(yaw, pitch);
            let on = a.c + x * a.aside[0] + y * a.aside[1];
            let front = dots.iter().filter(|p| { let d = **p - on; d.dot(x).abs().max(d.dot(y).abs()) < a.h * 0.3 }).map(|p| (*p - on).dot(z)).fold(f64::MIN, f64::max);
            a.sharp = if front == f64::MIN { 0.0 } else { front };
        }
        a
    }
    fn between(&self, a: &Aim, b: &Aim, k: f64, bulge: f64) -> Aim {
        let l = |p: f64, q: f64| mix(p, q, k);
        Aim { c: a.c + (b.c - a.c) * k, aside: [l(a.aside[0], b.aside[0]), l(a.aside[1], b.aside[1])], yaw: l(a.yaw, b.yaw), pitch: l(a.pitch, b.pitch), h: a.h * (b.h / a.h).powf(k) * (1.0 + bulge * (std::f64::consts::PI * k).sin()), sharp: l(a.sharp, b.sharp), blur: l(a.blur, b.blur), near: l(a.near, b.near) }
    }
    /// A part that is seen whole at both ends stays in the picture on the way: by how much the camera has to go back.
    fn bulge(&self, scene: usize, a: &Aim, b: &Aim) -> f64 {
        if a.near > 1.0 || b.near > 1.0 || self.scenes[scene].turn != 0.0 { return 0.0; }
        let (tan, aspect) = ((opening(self.lens) / 2.0).tan(), f64::from(self.wide.0) / f64::from(self.wide.1));
        let mut most = 0.0f64;
        for i in 1..8 {
            let x = f64::from(i) / 8.0;
            let q = self.between(a, b, self.pace(scene, x), 0.0);
            let [ex, ey, ez] = axes(q.yaw, q.pitch);
            let on = q.c + ex * q.aside[0] + ey * q.aside[1];
            let need = self.dots(scene, x * self.scenes[scene].long()).iter().map(|p| { let d = *p - on; d.dot(ez) * tan + (d.dot(ex).abs() / aspect).max(d.dot(ey).abs()) }).fold(0.0, f64::max);
            most = most.max((need * 1.04 / q.h - 1.0) / (std::f64::consts::PI * self.pace(scene, x)).sin().max(0.2));
        }
        most.min(3.0)
    }
    fn pace(&self, scene: usize, x: f64) -> f64 { match self.scenes[scene].pace { Pace::Soft => { let k = swing(x); k * 0.94 + x * 0.06 } Pace::Even => x } }

    /// The view that a camera has at the beginning or the end of a scene, said against the part. `h` is half the height of what it sees.
    pub fn eye(&self, scene: usize, end: bool, (yaw, pitch): (f64, f64), h: f64, target: Vec3) -> Eye {
        let old = &self.scenes[scene];
        let whole = Eye { turn: (yaw.to_degrees() * 10.0).round() / 10.0, tilt: (pitch.to_degrees() * 10.0).round() / 10.0, zoom: 1.0, look: None, blur: if end { old.to.blur } else { old.from.blur } };
        let a = self.aim(scene, if end { 1.0 } else { 0.0 }, &whole);
        let [x, y, _] = axes(a.yaw, a.pitch);
        let off = target - (a.c + x * a.aside[0] + y * a.aside[1]);
        let zoom = a.h / h.max(1e-9);
        // nearly all of it is all of it: then it stays so when the part changes
        if (0.94..1.06).contains(&zoom) && off.dot(x).hypot(off.dot(y)) < a.h * 0.06 { return whole; }
        let r = |v: f64| (v * 1e3).round() / 1e3;
        Eye { zoom: r(zoom), look: Some([r(target.x), r(target.y), r(target.z)]), ..whole }
    }

    pub fn at(&self, t: f64) -> Frame {
        let (i, t) = self.scene_at(t);
        let Some(s) = self.scenes.get(i) else { return Frame { scene: 0, stand: Stand { at: Vec3::Z, target: Vec3::ZERO, up: Vec3::Y }, h: 1.0, yaw: 0.0, pitch: 0.0, target: Vec3::ZERO, turn: 0.0, floor: None, places: self.places.iter().map(|p| (*p, true)).collect(), sharp: None, said: Said::default(), show: None, there: 1.0, before: 0.0 } };
        let (long, x) = (s.long(), t / s.long());
        let (a, b, bulge) = &self.aims[i];
        let mut q = self.between(a, b, self.pace(i, x), *bulge);
        // the camera goes the other way round, so the part turns counterclockwise as seen from above
        let turn = -(s.turn * if s.pace == Pace::Even { x } else { self.pace(i, x) }).to_radians();
        q.yaw += turn;
        q.c = round_z(q.c, self.middle, turn);
        let [ex, ey, ez] = axes(q.yaw, q.pitch);
        let target = q.c + ex * q.aside[0] + ey * q.aside[1];
        let stand = Stand { at: target + ez * (q.h / (opening(self.lens) / 2.0).tan()), target, up: ey };
        let sharp = (q.blur > 0.004).then(|| (target + ez * q.sharp, self.size * 1.6 * 0.045f64.powf(q.blur) / q.near.sqrt()));
        let mut places = vec![(Transform::IDENTITY, true); self.places.len()];
        let mut floor: Option<f64> = None;
        for (g, (p, seen)) in self.groups.iter().zip(self.state(i, t)) { if seen { floor = g.dots.iter().map(|d| d.z).chain(floor).reduce(f64::min); } for n in &g.things { places[*n] = (self.places[*n].then(&p), seen); } }
        // the same words in the next scene stay
        let same = |o: Option<&Scene>| o.is_some_and(|o| (&o.title, &o.say, o.place) == (&s.title, &s.say, s.place) && o.show.is_some() == s.show.is_some());
        let (early, late) = (i.checked_sub(1).is_some_and(|i| same(self.scenes.get(i))), same(self.scenes.get(i + 1)));
        let wait = if s.cut == Cut::Fade { 0.45 } else { 0.2 };
        // letters that come one by one, and words, do so by themselves
        let come = if early { 1.0 } else { match s.come { Come::Each | Come::Type => if t >= wait { 1.0 } else { 0.0 }, _ => soft((t - wait) / 0.55) } };
        let go = if late || i + 1 == self.scenes.len() { 1.0 } else { soft((long - t) / 0.35) };
        let said = Said { title: s.title.clone(), say: s.say.clone(), clear: if s.title.is_empty() && s.say.is_empty() { 0.0 } else { come.min(go) }, rise: if early { 0.0 } else { 1.0 - soft((t - wait) / 0.8) }, over: s.show.is_none() && (q.near > 1.3 || s.place == Place::Middle), clip: s.show.is_some(), come: s.come, place: s.place, since: if early { 1e3 } else { t - wait }, long: (long - wait).max(0.1) };
        let show = s.show.as_ref().map(|c| Shown { clip: c.clip.clone(), at: c.from.max(0.0) + t * c.speed.clamp(0.1, 16.0), near: mix(c.near[0], c.near[1], self.pace(i, x)), whole: c.whole });
        let mut there = if s.cut == Cut::Fade { soft(t / FADE.min(long)) } else { 1.0 };
        if self.out && i + 1 == self.scenes.len() { there = there.min(soft((long - t) / FADE.min(long))); }
        let before = if s.cut == Cut::Mix && i > 0 { 1.0 - soft((t + 1.0 / f64::from(RATE)) / MIX.min(long)) } else { 0.0 };
        Frame { scene: i, stand, h: q.h, yaw: q.yaw, pitch: q.pitch, target, turn, floor, places, sharp, said, show, there, before }
    }
}
/// The part as it stands in one picture of the film.
pub fn posed(things: &[Thing], f: &Frame) -> Vec<Thing> { things.iter().zip(&f.places).map(|(t, (p, seen))| Thing { place: *p, hide: !seen, ..t.clone() }).collect() }
/// What is chosen for the picture, with what this moment of the film has of its own.
pub fn tuned(pic: &Pic, f: &Frame) -> Pic { let mut p = pic.clone(); if let Some((at, deep)) = f.sharp { (p.sharp, p.deep) = (Some([at.x, at.y, at.z]), deep); } p }
