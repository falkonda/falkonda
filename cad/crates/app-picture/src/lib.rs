//! A part in real light: turns what is chosen for a picture into lamps, ground, surfaces and a camera for the renderer.
//! Knows neither the window nor the kernel.
pub mod apart;
pub mod base;
pub mod clip;
pub mod film;
pub mod label;
pub mod letters;
pub mod looks;
pub mod motion;
pub mod photo;
pub mod reel;
pub mod skin;
pub mod sound;
pub mod studio;

pub use render_studio::{self as studio_render, Activity, Bench, CardState, card_state, cleaning_time, use_card, Error, Look, Picture, Progress, Render, Settings, View, ViewOptions, render_with};

use app_doc::pic::{Art, Coat, Label, Pic, Wear};
use app_doc::{Body as Name, Face};
use kern_math::{Point3, Transform, Vec3};
use render_studio::{Body, BodyId, Camera, Focus, LabelPicture, LampId, Lens, MaterialId, Material, Place, Scene, Shape, Unit};
use std::sync::Arc;

/// What a body is made of, as long as nothing else is chosen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stuff { Coat(Coat), /** Painted: a colour of the screen, 0 to 1. */ Paint([f32; 3]), /** As it stands on the stage: colour, metal, roughness. */ Plain([f32; 3], f32, f32) }

impl From<Wear> for Stuff { fn from(w: Wear) -> Self { match w { Wear::Coat(c) => Stuff::Coat(c), Wear::Paint(c) => Stuff::Paint(c.map(|v| f32::from(v) / 255.0)) } } }

/// A body that stands in the picture.
#[derive(Clone)]
pub struct Thing {
    /// Which mesh it is, so that nothing is built again that is still the same.
    pub id: u64,
    pub shape: Shape,
    pub place: Transform,
    /// None for what is no body of the part, a circuit board for example: it keeps its look.
    pub name: Option<Name>,
    pub stuff: Stuff,
    /// Somebody gave it this colour or material, or the file it came from did.
    pub own: bool,
    /// Faces that look different from the rest of it, by their numbers.
    pub skins: Arc<Vec<(u32, Wear)>>,
    /// The names of its faces, in their order.
    pub faces: Arc<Vec<Face>>,
    /// Faces that a workshop keeps out of the bath: bores and seats.
    pub bare: Arc<Vec<u32>>,
    /// Its triangles once more, to find out how things come apart and where there is much to see.
    pub rough: Arc<apart::Rough>,
    /// Not in the picture.
    pub hide: bool,
}

/// The shape for the renderer. None if there is nothing solid in it.
pub fn shape(corners: &[[f32; 7]], triangles: &[[u32; 3]]) -> Option<Shape> { Shape::new(corners, triangles).ok() }

/// Where the camera stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand { pub at: Point3, pub target: Point3, pub up: Vec3 }

/// Half the height of film, against the focal length.
const FILM: f64 = 12.0;
/// From the lower to the upper edge of the picture, in radians.
pub fn opening(lens: f64) -> f64 { 2.0 * (FILM / lens.clamp(8.0, 1000.0)).atan() }

/// What is on the ring of the lens so that `deep` mm are sharp around a point that is `far` mm away. A point counts as sharp
/// as long as it is smaller than a thousandth of the picture.
fn ring(lens: f64, deep: f64, far: f64) -> f64 { (deep * lens * lens / (2.0 * 0.024 * far * far)).clamp(0.01, 1e6) }

pub fn camera(pic: &Pic, s: Stand) -> Camera {
    let focus = (pic.deep > 0.0).then(|| {
        let point = pic.sharp.map_or(s.target, |p| Point3::new(p[0], p[1], p[2]));
        let back = (s.at - s.target).normalized().unwrap_or(Vec3::Z);
        Focus { point: v(point), f_stop: ring(pic.lens, pic.deep, (s.at - point).dot(back).max(1.0)) }
    });
    Camera { eye: v(s.at), target: v(s.target), up: v(s.up), lens: Lens::Perspective { opening: opening(pic.lens) }, focus }
}

fn v(p: Vec3) -> [f64; 3] { [p.x, p.y, p.z] }

fn place(t: &Transform) -> Place {
    let (o, x, y, z) = (t.point(Point3::ZERO), t.point(Vec3::X), t.point(Vec3::Y), t.point(Vec3::Z));
    let (x, y, z) = (x - o, y - o, z - o);
    Place([[x.x, y.x, z.x, o.x], [x.y, y.y, z.y, o.y], [x.z, y.z, z.z, o.z]])
}

/// One body in the scene, and the materials that belong to it: they stay, only what they are changes. That is what makes a
/// new surface quick.
struct Slot { thing: u64, id: BodyId, skin: MaterialId, bare: MaterialId, own: Vec<(u32, MaterialId)>, /** What lies on it. */ labels: Vec<Label> }

/// The scene as it goes to the renderer. Kept, so that only what has changed is done again.
pub struct Set { /** How high the floor lies, unless something reaches below it. Nothing: under the lowest body. */ pub floor: Option<f64>, scene: Scene, slots: Vec<Slot>, lamps: Vec<LampId>, /** The pictures of labels, unpacked: a new one counts as a change. */ arts: Vec<(Arc<Art>, Arc<LabelPicture>)>, /** How far the light has gone around the part, in radians. */ pub turn: f64 }

impl Default for Set { fn default() -> Self { Self { scene: Scene::new(Unit::Millimetre).expect("the unit is right"), slots: vec![], lamps: vec![], arts: vec![], turn: 0.0, floor: None } } }

impl Thing {
    /// What it shows in this picture: all of it, and the faces that look different. What is chosen for this picture alone comes first, then
    /// what the design says. One surface lies over that only where somebody asked for it.
    pub fn shows(&self, pic: &Pic) -> (Stuff, Vec<(u32, Stuff)>) {
        let coat = self.name.filter(|_| !matches!(self.stuff, Stuff::Plain(..))).and_then(|n| pic.on(&n, self.own));
        let mut own: Vec<(u32, Stuff)> = if pic.faces.is_empty() || self.name.is_none() { vec![] } else { self.faces.iter().enumerate().filter_map(|(i, f)| Some((i as u32, Stuff::Coat(*pic.faces.get(f)?)))).collect() };
        if !pic.covers() { let n = own.len(); own.extend(self.skins.iter().filter(|q| !own[..n].iter().any(|o| o.0 == q.0)).map(|q| (q.0, q.1.into())).collect::<Vec<_>>()); }
        (coat.map_or(self.stuff, Stuff::Coat), own)
    }
}

impl Set {
    pub fn scene(&self) -> &Scene { &self.scene }

    /// Everything as it is now.
    pub fn update(&mut self, things: &[Thing], pic: &Pic, stand: Stand) -> render_studio::Result<&Scene> {
        if self.slots.len() != things.len() || self.slots.iter().zip(things).any(|(s, t)| s.thing != t.id) {
            for s in self.slots.drain(..) {
                self.scene.remove(s.id)?;
                for m in [s.skin, s.bare].into_iter().chain(s.own.into_iter().map(|o| o.1)) { self.scene.remove_material(m)?; }
            }
            for t in things {
                let (skin, bare) = (self.scene.add_material(Material::default())?, self.scene.add_material(Material::default())?);
                let mut body = Body::new(t.shape.clone(), skin);
                body.faces = t.bare.iter().map(|f| (*f, bare)).collect();
                self.slots.push(Slot { thing: t.id, id: self.scene.add(body)?, skin, bare, own: vec![], labels: vec![] });
            }
        }
        for (s, t) in self.slots.iter_mut().zip(things) {
            let look = skin::Look::of(t);
            let (stuff, own) = t.shows(pic);
            let main = look.stuff(stuff);
            let bath = if let Stuff::Coat(c) = stuff { Some(c) } else { None }.filter(|c| c.skin.bath() && pic.bare);
            self.scene.set_material(s.bare, bath.map_or_else(|| main.clone(), |c| look.under(c)))?;
            self.scene.set_material(s.skin, main)?;

            let mut body = self.scene.body(s.id).ok_or(Error::Unknown("body"))?.clone();
            if !own.iter().map(|o| o.0).eq(s.own.iter().map(|o| o.0)) {
                let old = std::mem::take(&mut s.own);
                for (f, _) in &own { s.own.push((*f, self.scene.add_material(Material::default())?)); }
                body.faces = t.bare.iter().filter(|f| !own.iter().any(|o| o.0 == **f)).map(|f| (*f, s.bare)).chain(s.own.iter().copied()).collect();
                self.scene.set_body(s.id, body.clone())?;
                for (_, m) in old { self.scene.remove_material(m)?; }
            }
            for ((_, m), (_, c)) in s.own.iter().zip(&own) { self.scene.set_material(*m, look.stuff(*c))?; }
            let mine: Vec<Label> = pic.labels.iter().filter(|l| t.name == Some(l.body)).cloned().collect();
            if s.labels != mine {
                body.labels.clear();
                for l in &mine {
                    let known = self.arts.iter().find(|a| a.0 == l.art).map(|a| a.1.clone());
                    let art = match known { Some(a) => a, None => { let a = label::picture(&l.art).map_err(Error::File)?; self.arts.push((l.art.clone(), a.clone())); a } };
                    body.labels.push(label::lay(l, t, art));
                }
                self.scene.set_body(s.id, body.clone())?;
                s.labels = mine;
            }
            let p = place(&t.place);
            if body.place != p { self.scene.set_place(s.id, p)?; }
            if body.visible == t.hide { self.scene.set_visible(s.id, !t.hide)?; }
        }
        studio::light(&mut self.scene, &mut self.lamps, pic, self.turn, self.floor)?;
        self.scene.set_camera(camera(pic, stand))?;
        Ok(&self.scene)
    }
}

/// Where no noise can be seen any more, a file gets no more light. With 256 samples and 0.03 the sample link took 14.5 s instead
/// of 42.8 on white and 9.9 instead of 33.6 on grey, and differed by 0.7 of 255 on average (4 cores, 480 x 270).
pub fn noise(samples: u32) -> f64 { if samples > 256 { 0.005 } else if samples > 64 { 0.03 } else { 0.06 } }

/// A picture as it is shown and saved: red, green, blue and alpha, not multiplied with it. White paper is white however bright
/// the light is, so it is laid below at the end. Mixed like a page does it that has the see-through picture on white.
pub fn finished(p: &Picture, pic: &app_doc::pic::Pic) -> Vec<u8> {
    let mut px = p.srgb().to_vec();
    if pic.paper() { for q in px.chunks_exact_mut(4) { let a = u32::from(q[3]); for c in &mut q[..3] { *c = ((u32::from(*c) * a + 255 * (255 - a) + 127) / 255) as u8; } q[3] = 255; } }
    if !pic.see_through() { for q in px.chunks_exact_mut(4) { q[3] = 255; } }
    px
}
