/* SPDX-License-Identifier: Apache-2.0 */

//! From a scene to a list of what Cycles needs for it: shaders, geometry, objects, camera, settings, all in metres. It
//! depends on nothing but the scene and the size of the picture, so the same scene always gives the same list, whatever was
//! drawn before. The engine compares two lists to find out what has changed.

use std::sync::Arc;

use render_scene::scene::shader_graph::ShaderGraph;

use crate::camera::{Lens, SENSOR};
use crate::error::{Error, Result};
use crate::label::Label;
use crate::light::*;
use crate::material::Material;
use crate::place::*;
use crate::scene::{BodyId, LampId, MaterialId, Scene};
use crate::shaders::{self, Around};
use crate::shape::Shape;
use crate::studio::studio;

/// Who something belongs to. This stays the same from one picture to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Owner {
    Material(MaterialId),
    /// A material under the labels of this body.
    Labelled(BodyId, MaterialId),
    Body(BodyId),
    Floor,
    Lamp(LampId),
    StudioLamp(usize),
    Surroundings,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ShaderPlan {
    Material { material: Arc<Material>, labels: Vec<Label>, metres: f64 },
    Floor { color: [f64; 3], roughness: f64, reflect: f64, middle: Vec3, fade: (f64, f64) },
    Lamp,
    Surroundings { light: Around, strength: f64, seen: Option<[f64; 3]> },
}

impl ShaderPlan {
    pub fn graph(&self) -> ShaderGraph {
        match self {
            ShaderPlan::Material { material, labels, metres } => shaders::material(material, labels, *metres),
            ShaderPlan::Floor { color, roughness, reflect, middle, fade } => {
                shaders::floor(*color, *roughness, *reflect, *middle, *fade)
            }
            ShaderPlan::Lamp => shaders::lamp(),
            ShaderPlan::Surroundings { light, strength, seen } => shaders::surroundings(light, *strength, *seen),
        }
    }
}

/// Triangles with the materials on them. In Cycles they belong together: only bodies with the same of both share them.
#[derive(Clone, Debug)]
pub(crate) struct MeshPlan {
    pub shape: Shape,
    /// The body, if it has labels: it has shaders of its own then.
    pub labelled: Option<BodyId>,
    pub material: MaterialId,
    /// In the order of the faces, each once, and only those of another material than the rest.
    pub faces: Vec<(u32, MaterialId)>,
}

/// To find it again.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum GeometryKey {
    Mesh(u64, Option<BodyId>, MaterialId, Vec<(u32, MaterialId)>),
    Floor,
    Lamp(Owner),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LampPlan {
    Area { width: f32, height: f32, round: bool },
    Sun { size: f32 },
    Spot { opening: f32, soft: f32, radius: f32 },
    Point { radius: f32 },
    Surroundings,
}

#[derive(Clone, Debug)]
pub(crate) enum GeometryPlan {
    Mesh(MeshPlan),
    /// A square from -1 to 1.
    Floor,
    Lamp { lamp: LampPlan, strength: [f32; 3] },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ObjectPlan {
    pub owner: Owner,
    /// Place in `Plan::geometry`.
    pub geometry: usize,
    pub place: Matrix,
    pub visible_to_camera: bool,
    pub only_shadow: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CameraPlan {
    pub matrix: Matrix,
    pub orthographic: bool,
    pub fov: f32,
    pub aperture: f32,
    pub focus: f32,
    pub far: f32,
}

#[derive(Clone, Debug)]
pub(crate) struct Plan {
    pub shaders: Vec<(Owner, ShaderPlan)>,
    pub geometry: Vec<(GeometryKey, GeometryPlan)>,
    pub objects: Vec<ObjectPlan>,
    pub camera: CameraPlan,
    /// Nothing is behind the parts.
    pub clear: bool,
    pub only_shadow: bool,
}

/// Three rows of four numbers; the last of each row is the place.
pub(crate) type Matrix = [[f32; 4]; 3];

fn columns(x: Vec3, y: Vec3, z: Vec3, place: Vec3) -> Matrix {
    std::array::from_fn(|k| [x[k], y[k], z[k], place[k]].map(|v| v as f32))
}

/// Lamps shine against their z axis.
fn shine(place: Vec3, toward: Vec3) -> Matrix {
    let z = scale(unit(toward).unwrap_or([0.0, 0.0, -1.0]), -1.0);
    let x = across(z);
    columns(x, cross(z, x), z, place)
}

fn turned(p: Vec3, angle: f64) -> Vec3 {
    let (s, c) = angle.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]]
}

/// How far the floor goes, counted in the radius of the parts: whole up to the first, gone from the second.
const FLOOR: (f64, f64) = (3.5, 13.0);

impl Plan {
    pub fn new(scene: &Scene, width: i32, height: i32) -> Result<Plan> {
        let metres = scene.unit().metres();
        let mut shaders: Vec<(Owner, ShaderPlan)> = Vec::new();
        let mut geometry: Vec<(GeometryKey, GeometryPlan)> = Vec::new();
        let mut objects = Vec::new();

        /* Bodies. */
        let mut found = std::collections::HashMap::new();
        let mut used = std::collections::BTreeMap::new();
        for (id, entry) in scene.bodies.iter().filter(|(_, entry)| entry.body.visible) {
            let body = &entry.body;
            let mut faces: Vec<_> = body.faces.iter().copied().filter(|(_, material)| *material != body.material).collect();
            faces.sort_unstable();
            faces.dedup_by_key(|(face, _)| *face);
            let labelled = (!body.labels.is_empty()).then_some(*id);
            let owner = |material| labelled.map_or(Owner::Material(material), |body| Owner::Labelled(body, material));
            for material in faces.iter().map(|(_, material)| *material).chain([body.material]) {
                used.insert(owner(material), (material, &body.labels));
            }
            let key = GeometryKey::Mesh(body.shape.data().id, labelled, body.material, faces.clone());
            let geometry = *found.entry(key.clone()).or_insert_with(|| {
                let mesh = MeshPlan { shape: body.shape.clone(), labelled, material: body.material, faces };
                geometry.push((key, GeometryPlan::Mesh(mesh)));
                geometry.len() - 1
            });
            let place = body.place.then(Place::scaled(metres)).0;
            objects.push(ObjectPlan {
                owner: Owner::Body(*id),
                geometry,
                place: place.map(|row| row.map(|v| v as f32)),
                visible_to_camera: true,
                only_shadow: false,
            });
        }
        for (owner, (id, labels)) in used {
            let material = scene.materials.get(&id).ok_or(Error::Unknown("material"))?.clone();
            shaders.push((owner, ShaderPlan::Material { material, labels: labels.clone(), metres }));
        }

        /* The ball around the parts, in metres. */
        let bounds = scene.bounds().unwrap_or(Bounds { min: [-0.1 / metres; 3], max: [0.1 / metres; 3] });
        let middle = scale(bounds.center(), metres);
        let radius = (bounds.radius() * metres).max(1e-6);
        let ground = scene.surroundings.floor_height.map_or(bounds.min[2], |height| height.min(bounds.min[2])) * metres;

        /* Surroundings. */
        let around = &*scene.surroundings;
        let set = studio(&around.light);
        let floor = match around.floor {
            Floor::None => None,
            Floor::Own => Some(set.as_ref().map_or(([0.5; 3], 0.6), |set| (set.floor, set.floor_roughness))),
            Floor::Color { color, roughness } => Some((color, roughness)),
            Floor::Shadow => Some(([0.5; 3], 1.0)),
        };
        let only_shadow = around.floor == Floor::Shadow;
        if let Some((color, roughness)) = floor {
            /* A shadow has no reflections beside it. */
            let reflect = if only_shadow { 0.0 } else { 0.5 };
            let place = [middle[0], middle[1], ground];
            let fade = (FLOOR.0 * radius, FLOOR.1 * radius);
            shaders.push((Owner::Floor, ShaderPlan::Floor { color, roughness, reflect, middle: place, fade }));
            geometry.push((GeometryKey::Floor, GeometryPlan::Floor));
            let size = fade.1;
            objects.push(ObjectPlan {
                owner: Owner::Floor,
                geometry: geometry.len() - 1,
                place: columns([size, 0.0, 0.0], [0.0, size, 0.0], [0.0, 0.0, 1.0], place),
                visible_to_camera: true,
                only_shadow,
            });
        }

        /* Lamps. */
        let mut lamp = |owner: Owner, lamp: LampPlan, strength: Vec3, place: Matrix| {
            let strength = strength.map(|v| v as f32);
            geometry.push((GeometryKey::Lamp(owner), GeometryPlan::Lamp { lamp, strength }));
            objects.push(ObjectPlan {
                owner,
                geometry: geometry.len() - 1,
                place,
                visible_to_camera: false,
                /* Lamps have to say that they light a floor of which only the shadow is seen. */
                only_shadow: true,
            });
        };
        for (i, light) in set.iter().flat_map(|set| &set.lamps).enumerate() {
            let place = turned(light.place, around.turn);
            let toward = sub(turned(light.target, around.turn), place);
            let (width, height) = (light.size.0 * radius, light.size.1 * radius);
            lamp(
                Owner::StudioLamp(i),
                LampPlan::Area { width: width as f32, height: height as f32, round: light.round },
                scale(light.color, light.power * around.strength * radius * radius),
                shine(add(middle, scale(place, radius)), toward),
            );
        }
        for (id, light) in scene.lamps.iter() {
            let to = |place: Vec3| scale(place, metres);
            let size = |v: f64| (v * metres) as f32;
            let (kind, power, place) = match light.kind {
                LampKind::Area { place, target, width, height, round, power } => {
                    let kind = LampPlan::Area { width: size(width), height: size(height), round };
                    (kind, power, shine(to(place), sub(target, place)))
                }
                LampKind::Sun { toward, size, strength } => {
                    (LampPlan::Sun { size: size as f32 }, strength, shine([0.0; 3], toward))
                }
                LampKind::Spot { place, target, opening, soft, radius, power } => {
                    let kind = LampPlan::Spot { opening: opening as f32, soft: soft as f32, radius: size(radius) };
                    (kind, power, shine(to(place), sub(target, place)))
                }
                LampKind::Point { place, radius, power } => {
                    (LampPlan::Point { radius: size(radius) }, power, shine(to(place), [0.0, 0.0, -1.0]))
                }
            };
            lamp(Owner::Lamp(*id), kind, scale(light.color, power), place);
        }
        shaders.push((Owner::Lamp(LampId(0)), ShaderPlan::Lamp));

        /* What is far away. It is a lamp too, so that bright spots of a picture are found. */
        lamp(Owner::Surroundings, LampPlan::Surroundings, [1.0; 3], columns([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]));
        let (strength, own) = match &set {
            Some(set) => (set.around_strength, Some(scale(set.backdrop, around.strength))),
            None => (1.0, None),
        };
        let light = match set {
            Some(set) => set.around,
            None => match &around.light {
                Light::Sky { height, sun, haze } => {
                    Around::Sky { elevation: *height, turn: around.turn, sun: *sun, haze: *haze }
                }
                Light::Picture(file) => {
                    let file = file.to_str().ok_or_else(|| Error::File(format!("{} has no readable name", file.display())))?;
                    Around::Picture { file: file.to_string(), turn: around.turn }
                }
                Light::Color(color) => Around::Color(*color),
                Light::Softbox | Light::Dark | Light::Daylight => unreachable!("these are studios"),
            },
        };
        let strength = strength * around.strength * if matches!(light, Around::Sky { .. }) { SKY } else { 1.0 };
        let seen = match around.backdrop {
            Backdrop::Own => own,
            Backdrop::Color(color) => Some(color),
            Backdrop::Clear => None,
        };
        shaders.push((Owner::Surroundings, ShaderPlan::Surroundings { light, strength, seen }));

        let camera = camera(scene, middle, radius, width as f64 / height as f64);
        let clear = around.backdrop == Backdrop::Clear;
        Ok(Plan { shaders, geometry, objects, camera, clear, only_shadow })
    }
}

/// The sky has its real brightness, far too much for a camera that is set for a room.
const SKY: f64 = 0.12;

fn camera(scene: &Scene, middle: Vec3, radius: f64, aspect: f64) -> CameraPlan {
    let metres = scene.unit().metres();
    let camera = scene.camera();
    let [x, y, back] = camera.axes();
    let ahead = scale(back, -1.0);
    let mut eye = scale(camera.eye, metres);
    match camera.lens {
        Lens::Perspective { opening } => {
            let tan = (opening * 0.5).tan();
            /* Cycles takes the opening of the shorter side. */
            let fov = 2.0 * (tan * aspect.min(1.0)).atan();
            let (aperture, focus) = camera.focus.map_or((0.0, 1.0), |focus| {
                let distance = dot(sub(scale(focus.point, metres), eye), ahead);
                (SENSOR * 0.5 / tan / focus.f_stop * 0.5, distance)
            });
            let away = length(sub(eye, middle)) + 20.0 * radius;
            CameraPlan {
                matrix: columns(x, y, ahead, eye),
                orthographic: false,
                fov: fov as f32,
                aperture: aperture as f32,
                focus: focus as f32,
                far: (away * 10.0).max(1e5) as f32,
            }
        }
        Lens::Orthographic { height } => {
            /* So far back that everything is in front of it, the floor too. */
            let behind = 20.0 * radius - dot(sub(eye, middle), back);
            if behind > 0.0 {
                eye = add(eye, scale(back, behind));
            }
            /* The picture goes from -1 to 1 on its shorter side. */
            let half = height * metres * 0.5 * aspect.min(1.0);
            let (aperture, focus) = camera.focus.map_or((0.0, 1.0), |focus| {
                /* The blur of a lens of 85 mm at the distance of the camera from what it looks at. */
                let distance = length(sub(camera.eye, camera.target)) * metres;
                let angle = 0.085 / focus.f_stop * 0.5 / distance;
                let ahead = dot(sub(scale(focus.point, metres), eye), ahead).max(1e-9);
                (angle * ahead / half, ahead)
            });
            CameraPlan {
                matrix: columns(scale(x, half), scale(y, half), ahead, eye),
                orthographic: true,
                fov: 1.0,
                aperture: aperture as f32,
                focus: focus as f32,
                far: (behind.max(0.0) + 100.0 * radius).max(1e5) as f32,
            }
        }
    }
}
