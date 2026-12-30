/* SPDX-License-Identifier: Apache-2.0 */

//! What is to be drawn, as a value.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use crate::camera::Camera;
use crate::error::{Error, Result, within};
use crate::label::Label;
use crate::light::{Lamp, Surroundings};
use crate::material::Material;
use crate::place::{Bounds, Place, Vec3};
use crate::shape::Shape;

macro_rules! id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub(crate) u64);
    };
}
id!(/** A body of a scene. Never used twice, not even in another scene. */ BodyId);
id!(/** A material of a scene. Never used twice, not even in another scene. */ MaterialId);
id!(/** A lamp of a scene. Never used twice, not even in another scene. */ LampId);

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// What a length of 1 is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unit {
    Millimetre,
    Centimetre,
    Metre,
    Inch,
    /// This many metres.
    Other(f64),
}

impl Unit {
    pub fn metres(self) -> f64 {
        match self {
            Unit::Millimetre => 0.001,
            Unit::Centimetre => 0.01,
            Unit::Metre => 1.0,
            Unit::Inch => 0.0254,
            Unit::Other(metres) => metres,
        }
    }
}

/// A body: triangles, what they are made of, and where they are.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub shape: Shape,
    pub material: MaterialId,
    /// Faces of another material than the rest: the number of the face, and what it is made of.
    pub faces: Vec<(u32, MaterialId)>,
    /// Pictures on it, a later one over an earlier one.
    pub labels: Vec<Label>,
    pub place: Place,
    pub visible: bool,
}

impl Body {
    pub fn new(shape: Shape, material: MaterialId) -> Self {
        Body { shape, material, faces: Vec::new(), labels: Vec::new(), place: Place::ORIGIN, visible: true }
    }

    pub fn at(self, place: Place) -> Self {
        Body { place, ..self }
    }

    pub fn with_label(mut self, label: Label) -> Self {
        self.labels.push(label);
        self
    }

    pub fn with_face(mut self, face: u32, material: MaterialId) -> Self {
        self.faces.retain(|(other, _)| *other != face);
        self.faces.push((face, material));
        self
    }
}

pub(crate) struct Entry {
    pub body: Body,
    /// The box around it, once somebody asked.
    bounds: OnceLock<Bounds>,
}

impl Entry {
    fn new(body: Body) -> Arc<Self> {
        Arc::new(Entry { body, bounds: OnceLock::new() })
    }

    pub fn bounds(&self) -> &Bounds {
        self.bounds.get_or_init(|| self.body.shape.bounds_at(&self.body.place))
    }
}

/// What is to be drawn: bodies, materials, lamps, surroundings and a camera. z is up.
///
/// It is a plain value. Change it as you like, then give it to a [`View`](crate::View) or to [`render`](crate::render);
/// they take a copy, and a copy costs nothing: triangles and everything else are shared. What is wrong is refused at once,
/// and the scene stays as it was.
#[derive(Clone)]
pub struct Scene {
    unit: Unit,
    pub(crate) bodies: Arc<BTreeMap<BodyId, Arc<Entry>>>,
    pub(crate) materials: Arc<BTreeMap<MaterialId, Arc<Material>>>,
    pub(crate) lamps: Arc<BTreeMap<LampId, Lamp>>,
    pub(crate) surroundings: Arc<Surroundings>,
    camera: Camera,
}

impl Default for Scene {
    fn default() -> Self {
        Self::new(Unit::Millimetre).expect("this unit is right")
    }
}

impl Scene {
    /// Empty, in the softbox studio.
    pub fn new(unit: Unit) -> Result<Self> {
        within("the unit of length", unit.metres(), 1e-9, 1e9)?;
        Ok(Scene {
            unit,
            bodies: Default::default(),
            materials: Default::default(),
            lamps: Default::default(),
            surroundings: Default::default(),
            camera: Camera::default(),
        })
    }

    pub fn unit(&self) -> Unit {
        self.unit
    }

    /* Materials. */

    pub fn add_material(&mut self, material: Material) -> Result<MaterialId> {
        material.check()?;
        let id = MaterialId(next_id());
        Arc::make_mut(&mut self.materials).insert(id, Arc::new(material));
        Ok(id)
    }

    /// Changes a material for all bodies that have it. That is fast, whatever the size of the bodies is.
    pub fn set_material(&mut self, id: MaterialId, material: Material) -> Result<()> {
        material.check()?;
        let old = self.materials.get(&id).ok_or(Error::Unknown("material"))?;
        if **old != material {
            Arc::make_mut(&mut self.materials).insert(id, Arc::new(material));
        }
        Ok(())
    }

    pub fn remove_material(&mut self, id: MaterialId) -> Result<()> {
        if !self.materials.contains_key(&id) {
            return Err(Error::Unknown("material"));
        }
        let has = |body: &Body| body.material == id || body.faces.iter().any(|(_, material)| *material == id);
        if self.bodies.values().any(|entry| has(&entry.body)) {
            return Err(Error::InUse);
        }
        Arc::make_mut(&mut self.materials).remove(&id);
        Ok(())
    }

    pub fn material(&self, id: MaterialId) -> Option<&Material> {
        self.materials.get(&id).map(|material| &**material)
    }

    /* Bodies. */

    fn check_body(&self, body: &Body) -> Result<()> {
        body.place.check()?;
        body.labels.iter().try_for_each(Label::check)?;
        let mut materials = body.faces.iter().map(|(_, material)| *material).chain([body.material]);
        match materials.all(|material| self.materials.contains_key(&material)) {
            true => Ok(()),
            false => Err(Error::Unknown("material")),
        }
    }

    pub fn add(&mut self, body: Body) -> Result<BodyId> {
        self.check_body(&body)?;
        let id = BodyId(next_id());
        Arc::make_mut(&mut self.bodies).insert(id, Entry::new(body));
        Ok(id)
    }

    pub fn set_body(&mut self, id: BodyId, body: Body) -> Result<()> {
        self.check_body(&body)?;
        let old = self.bodies.get(&id).ok_or(Error::Unknown("body"))?;
        if old.body != body {
            Arc::make_mut(&mut self.bodies).insert(id, Entry::new(body));
        }
        Ok(())
    }

    /// Changes one thing of a body.
    fn change(&mut self, id: BodyId, change: impl FnOnce(&mut Body)) -> Result<()> {
        let mut body = self.body(id).ok_or(Error::Unknown("body"))?.clone();
        change(&mut body);
        self.set_body(id, body)
    }

    pub fn set_place(&mut self, id: BodyId, place: Place) -> Result<()> {
        self.change(id, |body| body.place = place)
    }

    pub fn set_shape(&mut self, id: BodyId, shape: Shape) -> Result<()> {
        self.change(id, |body| body.shape = shape)
    }

    pub fn set_visible(&mut self, id: BodyId, visible: bool) -> Result<()> {
        self.change(id, |body| body.visible = visible)
    }

    /// Of the whole body. Faces with a material of their own keep it.
    pub fn set_body_material(&mut self, id: BodyId, material: MaterialId) -> Result<()> {
        self.change(id, |body| body.material = material)
    }

    /// Of one face; `None` gives it that of the body again.
    pub fn set_face_material(&mut self, id: BodyId, face: u32, material: Option<MaterialId>) -> Result<()> {
        self.change(id, |body| {
            body.faces.retain(|(other, _)| *other != face);
            body.faces.extend(material.map(|material| (face, material)));
        })
    }

    pub fn remove(&mut self, id: BodyId) -> Result<()> {
        if !self.bodies.contains_key(&id) {
            return Err(Error::Unknown("body"));
        }
        Arc::make_mut(&mut self.bodies).remove(&id);
        Ok(())
    }

    pub fn body(&self, id: BodyId) -> Option<&Body> {
        self.bodies.get(&id).map(|entry| &entry.body)
    }

    /// In the order in which they were added.
    pub fn bodies(&self) -> impl Iterator<Item = (BodyId, &Body)> {
        self.bodies.iter().map(|(id, entry)| (*id, &entry.body))
    }

    /// The box around everything visible; `None` if there is nothing. For turned bodies it looks at all their points once.
    pub fn bounds(&self) -> Option<Bounds> {
        let mut bounds = Bounds::NOTHING;
        for entry in self.bodies.values().filter(|entry| entry.body.visible) {
            bounds.join(entry.bounds());
        }
        (!bounds.is_empty()).then_some(bounds)
    }

    /* Light. */

    pub fn add_lamp(&mut self, lamp: Lamp) -> Result<LampId> {
        lamp.check()?;
        let id = LampId(next_id());
        Arc::make_mut(&mut self.lamps).insert(id, lamp);
        Ok(id)
    }

    pub fn set_lamp(&mut self, id: LampId, lamp: Lamp) -> Result<()> {
        lamp.check()?;
        if !self.lamps.contains_key(&id) {
            return Err(Error::Unknown("lamp"));
        }
        Arc::make_mut(&mut self.lamps).insert(id, lamp);
        Ok(())
    }

    pub fn remove_lamp(&mut self, id: LampId) -> Result<()> {
        if !self.lamps.contains_key(&id) {
            return Err(Error::Unknown("lamp"));
        }
        Arc::make_mut(&mut self.lamps).remove(&id);
        Ok(())
    }

    pub fn lamp(&self, id: LampId) -> Option<&Lamp> {
        self.lamps.get(&id)
    }

    pub fn set_surroundings(&mut self, surroundings: Surroundings) -> Result<()> {
        surroundings.check()?;
        self.surroundings = Arc::new(surroundings);
        Ok(())
    }

    pub fn surroundings(&self) -> &Surroundings {
        &self.surroundings
    }

    /* Camera. */

    pub fn set_camera(&mut self, camera: Camera) -> Result<()> {
        camera.check()?;
        self.camera = camera;
        Ok(())
    }

    pub fn camera(&self) -> &Camera {
        &self.camera
    }

    /// Everything visible in the picture, seen from `side`: see [`Camera::fit`]. The lens stays as it is.
    pub fn fit_camera(&mut self, side: Vec3, aspect: f64) -> Result<()> {
        let Some(bounds) = self.bounds() else { return Ok(()) };
        let bodies = || self.bodies.values().map(|entry| &entry.body).filter(|body| body.visible);
        let mut points = |see: &mut dyn FnMut(Vec3)| {
            for body in bodies() {
                body.shape.each_point(&body.place, see);
            }
        };
        self.set_camera(Camera::fit_points(bounds, &mut points, side, self.camera.lens, aspect, 0.12))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle() -> Shape {
        Shape::from_parts(&[[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], &[], &[[0, 1, 2]], &[]).unwrap()
    }

    #[test]
    fn a_copy_is_free_and_stays_as_it_was() {
        let mut scene = Scene::default();
        let steel = scene.add_material(Material::steel()).unwrap();
        let a = scene.add(Body::new(triangle(), steel)).unwrap();
        let copy = scene.clone();
        assert!(Arc::ptr_eq(&copy.bodies, &scene.bodies));
        scene.set_place(a, Place::moved([5.0, 0.0, 0.0])).unwrap();
        assert_eq!(copy.bounds().unwrap().max, [1.0, 1.0, 0.0]);
        assert_eq!(scene.bounds().unwrap().max, [6.0, 1.0, 0.0]);
        assert_eq!(scene.body(a).unwrap().shape, copy.body(a).unwrap().shape);
        scene.set_visible(a, false).unwrap();
        assert_eq!(scene.bounds(), None);
    }

    #[test]
    fn what_is_wrong_changes_nothing() {
        let mut scene = Scene::default();
        let mut other = Scene::default();
        let steel = scene.add_material(Material::steel()).unwrap();
        let foreign = other.add_material(Material::steel()).unwrap();
        let a = scene.add(Body::new(triangle(), steel)).unwrap();
        assert_eq!(scene.add(Body::new(triangle(), foreign)), Err(Error::Unknown("material")));
        assert_eq!(scene.set_face_material(a, 0, Some(foreign)), Err(Error::Unknown("material")));
        assert!(scene.set_place(a, Place([[f64::NAN; 4]; 3])).is_err());
        assert_eq!(scene.remove_material(steel), Err(Error::InUse));
        assert!(scene.set_material(steel, Material { roughness: 7.0, ..Material::steel() }).is_err());
        assert_eq!(scene.body(a).unwrap().place, Place::ORIGIN);
        assert_eq!(scene.material(steel), Some(&Material::steel()));
        scene.remove(a).unwrap();
        assert_eq!(scene.remove(a), Err(Error::Unknown("body")));
        assert_eq!(scene.remove_material(steel), Ok(()));
        assert!(Scene::new(Unit::Other(0.0)).is_err() && Scene::new(Unit::Other(f64::NAN)).is_err());
    }
}
