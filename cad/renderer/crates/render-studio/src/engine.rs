/* SPDX-License-Identifier: Apache-2.0 */

//! Keeps a scene of Cycles that fits the [`Plan`]. Of the next plan only what differs is changed, so that nothing is
//! built again that is as it was. Afterwards everything stands in the same order as in a scene made anew, and so the
//! picture is the same one too.

use std::collections::{HashMap, HashSet};

use render_kernel::types::*;
use render_math::*;
use render_scene::graph::Node as _;
use render_scene::scene::film::FILTER_BLACKMAN_HARRIS;
use render_scene::scene::geometry::{GeometryId, GeometryNode, geometry_tag_update};
use render_scene::scene::light::*;
use render_scene::scene::mesh::Mesh;
use render_scene::scene::object::{Object, ObjectManager, object_tag_update};
use render_scene::scene::pass::Pass;
use render_scene::scene::shader::Shader;
use render_scene::scene::{NodeId, Scene, SceneParams};
use render_scene::scene::geometry::GeometryManager;

use crate::error::{Error, Result};
use crate::plan::*;
use crate::scene::LampId;

/// How a picture is made, whatever is on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Quality {
    pub width: i32,
    pub height: i32,
    pub samples: i32,
    /// 0: every pixel gets all samples.
    pub noise: f32,
    /// Somebody is looking on and changes things.
    pub interactive: bool,
}

pub(crate) struct Engine {
    pub scene: Scene,
    plan: Option<Plan>,
    quality: Option<Quality>,
    shaders: HashMap<Owner, NodeId<Shader>>,
    /// Shaders that nothing has any more. Cycles cannot take them away, so they are used again.
    free_shaders: Vec<NodeId<Shader>>,
    geometry: HashMap<GeometryKey, GeometryId>,
    objects: HashMap<Owner, NodeId<Object>>,
}

/// Names of the passes.
pub(crate) const ALBEDO: &str = "albedo";
pub(crate) const NORMAL: &str = "normal";
pub(crate) const PLACES: &str = "places";

/// All lamps have the same shader.
const LAMP: Owner = Owner::Lamp(LampId(0));

pub(crate) fn transform(m: &Matrix) -> Transform {
    let [x, y, z] = m.map(|r| make_float4(r[0], r[1], r[2], r[3]));
    Transform { x, y, z }
}

impl Engine {
    /// `guides`: also the colours and directions of the surfaces, which noise removal needs.
    pub fn new(interactive: bool, guides: bool) -> Self {
        let params = SceneParams { bvh_static: !interactive, background: !interactive, ..Default::default() };
        let mut scene = Scene::new(params);
        scene.create_pass(Pass::new(PASS_COMBINED, "combined"));
        if guides {
            scene.create_pass(Pass::new(PASS_DENOISING_ALBEDO, ALBEDO));
            scene.create_pass(Pass::new(PASS_DENOISING_NORMAL, NORMAL));
        }
        scene.film.set_filter_type(FILTER_BLACKMAN_HARRIS);
        scene.film.set_filter_width(1.5);
        scene.film.set_use_sample_count(true);

        let integrator = &mut scene.integrator;
        integrator.set_max_bounce(12);
        integrator.set_max_diffuse_bounce(4);
        integrator.set_max_glossy_bounce(8);
        integrator.set_max_transmission_bounce(12);
        integrator.set_transparent_max_bounce(16);
        integrator.set_filter_glossy(0.5);
        if interactive {
            /* The first samples, of which there are few, look best with it. */
            integrator.set_sampling_pattern(SAMPLING_PATTERN_BLUE_NOISE_FIRST);
        }

        let shaders = HashMap::from([(Owner::Surroundings, scene.default_background)]);
        Engine {
            scene,
            plan: None,
            quality: None,
            shaders,
            free_shaders: Vec::new(),
            geometry: HashMap::new(),
            objects: HashMap::new(),
        }
    }

    /// From now on also where the points of the parts are that one sees.
    pub fn add_places(&mut self) {
        self.scene.create_pass(Pass::new(PASS_POSITION, PLACES));
    }

    pub fn camera(&self) -> Option<CameraPlan> {
        self.plan.as_ref().map(|plan| plan.camera)
    }

    pub fn update(&mut self, plan: Plan, quality: Quality) -> Result<()> {
        self.apply(plan, quality);
        self.scene.update().map_err(|error| Error::Unsupported(error.to_string()))?;
        /* Cycles goes on with a pink picture when it cannot read a file. */
        let warnings: Vec<String> = self.scene.warnings.drain(..).collect();
        if !warnings.is_empty() {
            return Err(Error::File(warnings.join("; ")));
        }
        Ok(())
    }

    /// The nodes of Cycles as the plan says.
    pub fn apply(&mut self, plan: Plan, quality: Quality) {
        let old = self.plan.take();
        self.apply_shaders(&plan, old.as_ref());
        self.apply_geometry(&plan, old.as_ref());
        self.apply_objects(&plan, old.as_ref());
        self.reorder(&plan);
        self.apply_settings(&plan, quality);
        self.plan = Some(plan);
        self.quality = Some(quality);
    }

    fn apply_shaders(&mut self, plan: &Plan, old: Option<&Plan>) {
        let before: HashMap<Owner, &ShaderPlan> =
            old.iter().flat_map(|old| &old.shaders).map(|(owner, shader)| (*owner, shader)).collect();
        for (owner, shader) in &plan.shaders {
            if before.get(owner) == Some(&shader) {
                continue;
            }
            let id = *self.shaders.entry(*owner).or_insert_with(|| {
                self.free_shaders.pop().unwrap_or_else(|| self.scene.create_shader(Shader::default()))
            });
            self.scene.shaders[id].set_graph(shader.graph());
            self.scene.shader_tag_update(id);
        }
        let used: HashSet<Owner> = plan.shaders.iter().map(|(owner, _)| *owner).collect();
        self.shaders.retain(|owner, id| {
            let keep = used.contains(owner);
            if !keep {
                self.free_shaders.push(*id);
            }
            keep
        });
    }

    fn apply_geometry(&mut self, plan: &Plan, old: Option<&Plan>) {
        let used: HashSet<&GeometryKey> = plan.geometry.iter().map(|(key, _)| key).collect();
        let mut gone: Vec<(GeometryKey, GeometryId)> =
            self.geometry.iter().filter(|(key, _)| !used.contains(key)).map(|(key, id)| (key.clone(), *id)).collect();
        gone.sort_unstable_by_key(|(_, id)| *id);
        for (key, _) in &gone {
            self.geometry.remove(key);
        }
        let before: HashMap<&GeometryKey, &GeometryPlan> =
            old.iter().flat_map(|old| &old.geometry).map(|(key, geometry)| (key, geometry)).collect();

        for (key, geometry) in &plan.geometry {
            if let Some(id) = self.geometry.get(key) {
                /* A mesh is what its key says. */
                if let (GeometryPlan::Lamp { lamp, strength }, Some(GeometryPlan::Lamp { lamp: l, strength: s })) =
                    (geometry, before.get(key))
                    && (lamp, strength) != (l, s)
                {
                    let id = *id;
                    if std::mem::discriminant(lamp) == std::mem::discriminant(l) {
                        set_lamp(&mut self.scene.geometry[id], lamp, *strength);
                        light_tag_update(&mut self.scene, id);
                    } else {
                        gone.push((key.clone(), id));
                        let new = self.new_lamp(lamp, *strength);
                        self.geometry.insert(key.clone(), new);
                    }
                }
                continue;
            }
            let id = match geometry {
                GeometryPlan::Mesh(mesh) => {
                    /* The same triangles with other materials: a mesh that is not needed any more has them, and its tree. */
                    let same = |key: &GeometryKey| matches!(key, GeometryKey::Mesh(shape, ..) if *shape == mesh.shape.data().id);
                    match gone.iter().position(|(key, _)| same(key)) {
                        Some(i) => {
                            let (_, id) = gone.swap_remove(i);
                            self.set_materials(id, mesh);
                            id
                        }
                        None => self.new_mesh(mesh),
                    }
                }
                GeometryPlan::Floor => self.new_floor(),
                GeometryPlan::Lamp { lamp, strength } => self.new_lamp(lamp, *strength),
            };
            self.geometry.insert(key.clone(), id);
        }

        /* Objects must not point at what is deleted. */
        for (_, id) in gone {
            let objects: Vec<_> = self.scene.objects.iter_ids().filter(|(_, o)| o.geometry == Some(id)).map(|(i, _)| i).collect();
            for object in objects {
                self.objects.retain(|_, other| *other != object);
                self.scene.delete_object(object);
            }
            self.scene.delete_geometry(id);
        }
    }

    fn apply_objects(&mut self, plan: &Plan, old: Option<&Plan>) {
        let before: HashMap<Owner, &ObjectPlan> =
            old.iter().flat_map(|old| &old.objects).map(|object| (object.owner, object)).collect();
        for object in &plan.objects {
            let geometry = self.geometry[&plan.geometry[object.geometry].0];
            let visibility = if object.visible_to_camera {
                PATH_RAY_VISIBILITY_OBJECT_ALL
            } else {
                PATH_RAY_VISIBILITY_ALL as u32 & !(PATH_RAY_VISIBILITY_CAMERA as u32)
            };
            match self.objects.get(&object.owner) {
                Some(id) => {
                    let node = &mut self.scene.objects[*id];
                    let same_place = before.get(&object.owner).is_some_and(|old| old.place == object.place);
                    let changed = !same_place
                        || node.geometry != Some(geometry)
                        || node.visibility != visibility
                        || node.is_shadow_catcher != object.only_shadow;
                    if !changed {
                        continue;
                    }
                    let other_geometry = node.geometry != Some(geometry);
                    node.set_geometry(Some(geometry));
                    node.set_tfm(transform(&object.place));
                    node.set_visibility(visibility);
                    node.set_is_shadow_catcher(object.only_shadow);
                    object_tag_update(&mut self.scene, *id);
                    if other_geometry {
                        ObjectManager::tag_update(&mut self.scene, ObjectManager::OBJECT_ADDED);
                    }
                    if self.scene.geometry[geometry].is_light() {
                        self.scene.light_manager.tag_update(LightManager::OBJECT_MANAGER);
                    }
                }
                None => {
                    let mut node = Object::default();
                    node.set_geometry(Some(geometry));
                    node.set_tfm(transform(&object.place));
                    node.set_visibility(visibility);
                    node.set_is_shadow_catcher(object.only_shadow);
                    self.objects.insert(object.owner, self.scene.create_object(node));
                }
            }
        }
        let used: HashSet<Owner> = plan.objects.iter().map(|object| object.owner).collect();
        let gone: Vec<Owner> = self.objects.keys().copied().filter(|owner| !used.contains(owner)).collect();
        for owner in gone {
            let id = self.objects.remove(&owner).expect("it was found just now");
            self.scene.delete_object(id);
        }
    }

    /// Trees, lamps and equal distances depend on the order.
    fn reorder(&mut self, plan: &Plan) {
        let geometry = plan.geometry.iter().map(|(key, _)| self.geometry[key]).collect();
        let objects = plan.objects.iter().map(|object| self.objects[&object.owner]).collect();
        let changed = self.scene.geometry.reorder(geometry) | self.scene.objects.reorder(objects);
        if changed {
            GeometryManager::tag_update(&mut self.scene, GeometryManager::GEOMETRY_ADDED | GeometryManager::GEOMETRY_REMOVED);
            ObjectManager::tag_update(&mut self.scene, ObjectManager::OBJECT_ADDED | ObjectManager::OBJECT_REMOVED);
        }
    }

    fn apply_settings(&mut self, plan: &Plan, quality: Quality) {
        let scene = &mut self.scene;
        let integrator = &mut scene.integrator;
        integrator.set_aa_samples(quality.samples);
        integrator.set_use_adaptive_sampling(quality.noise > 0.0);
        integrator.set_adaptive_threshold(quality.noise);

        scene.film.set_use_approximate_shadow_catcher(plan.only_shadow);
        scene.background.set_transparent(plan.clear);
        scene.background.set_transparent_glass(plan.clear);

        let camera = &mut scene.camera;
        camera.set_full_width(quality.width);
        camera.set_full_height(quality.height);
        camera.set_camera_type(if plan.camera.orthographic { CAMERA_ORTHOGRAPHIC } else { CAMERA_PERSPECTIVE });
        camera.set_fov(plan.camera.fov);
        camera.set_aperturesize(plan.camera.aperture);
        camera.set_focaldistance(plan.camera.focus);
        camera.set_farclip(plan.camera.far);
        camera.set_matrix(transform(&plan.camera.matrix));
        if camera.is_modified() {
            camera.need_flags_update = true;
            camera.compute_auto_viewplane();
        }
    }

    /// The shaders of a mesh, and which of them each triangle has.
    fn materials(&self, mesh: &MeshPlan) -> (Vec<NodeId<Shader>>, Vec<i32>) {
        let owner = |material| mesh.labelled.map_or(Owner::Material(material), |body| Owner::Labelled(body, material));
        let shader = |material| self.shaders[&owner(material)];
        let mut used = vec![shader(mesh.material)];
        let mut of_face = HashMap::new();
        for (face, material) in &mesh.faces {
            let id = shader(*material);
            let i = used.iter().position(|other| *other == id).unwrap_or_else(|| {
                used.push(id);
                used.len() - 1
            });
            of_face.insert(*face, i as i32);
        }
        let data = mesh.shape.data();
        let shaders = match of_face.is_empty() {
            true => vec![0; data.triangles.len()],
            false => data.faces.iter().map(|face| of_face.get(face).copied().unwrap_or(0)).collect(),
        };
        (used, shaders)
    }

    fn new_mesh(&mut self, plan: &MeshPlan) -> GeometryId {
        let data = plan.shape.data();
        let point = |p: &[f32; 3]| make_float3(p[0], p[1], p[2]);
        let mut mesh = Mesh::new();
        mesh.resize_mesh(data.points.len(), data.triangles.len());
        mesh.set_position(data.points.iter().map(|p| point(p).into()).collect());
        mesh.set_triangles(data.triangles.as_flattened().to_vec());
        mesh.set_smooth(vec![!data.normals.is_empty(); data.triangles.len()]);
        if !data.normals.is_empty() {
            let normals: Vec<PackedNormal> = data.normals.iter().map(|n| point(n).into()).collect();
            let sizes = mesh.element_sizes();
            mesh.geometry.attributes.add(ATTR_STD_VERTEX_NORMAL, &sizes).set_data(0, normals);
        }
        let (used, shaders) = self.materials(plan);
        mesh.geometry.set_used_shaders(used);
        mesh.set_shader(shaders);
        self.scene.create_geometry(mesh)
    }

    fn set_materials(&mut self, id: GeometryId, plan: &MeshPlan) {
        let (used, shaders) = self.materials(plan);
        let mesh = self.scene.geometry[id].as_mesh_mut().expect("this is a mesh");
        mesh.geometry.set_used_shaders(used);
        mesh.set_shader(shaders);
        /* Shaders are only compiled if something uses them. */
        self.scene.shader_manager.need_update = true;
        geometry_tag_update(&mut self.scene, id, false);
        self.scene.light_manager.tag_update(LightManager::EMISSIVE_MESH_MODIFIED | LightManager::MESH_NEED_REBUILD);
    }

    fn new_floor(&mut self) -> GeometryId {
        let mut mesh = Mesh::new();
        mesh.resize_mesh(4, 2);
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        mesh.set_position(corners.map(|(x, y)| make_float3(x, y, 0.0).into()).to_vec());
        mesh.set_triangles(vec![0, 1, 2, 0, 2, 3]);
        mesh.set_smooth(vec![false; 2]);
        mesh.set_shader(vec![0; 2]);
        mesh.geometry.set_used_shaders(vec![self.shaders[&Owner::Floor]]);
        self.scene.create_geometry(mesh)
    }

    fn new_lamp(&mut self, lamp: &LampPlan, strength: [f32; 3]) -> GeometryId {
        let mut node: GeometryNode = match lamp {
            LampPlan::Area { .. } => AreaLight::new().into(),
            LampPlan::Sun { .. } => SunLight::new().into(),
            LampPlan::Spot { .. } => SpotLight::new().into(),
            LampPlan::Point { .. } => PointLight::new().into(),
            LampPlan::Surroundings => BackgroundLight::new().into(),
        };
        let owner = if *lamp == LampPlan::Surroundings { Owner::Surroundings } else { LAMP };
        node.set_used_shaders(vec![self.shaders[&owner]]);
        set_lamp(&mut node, lamp, strength);
        self.scene.create_geometry(node)
    }
}

fn set_lamp(node: &mut GeometryNode, lamp: &LampPlan, strength: [f32; 3]) {
    match (&mut *node, *lamp) {
        (GeometryNode::AreaLight(light), LampPlan::Area { width, height, round }) => {
            light.set_sizeu(width);
            light.set_sizev(height);
            light.set_ellipse(round);
        }
        (GeometryNode::SunLight(light), LampPlan::Sun { size }) => light.set_angle(size),
        (GeometryNode::SpotLight(light), LampPlan::Spot { opening, soft, radius }) => {
            light.set_angle(opening);
            light.set_smooth(soft);
            light.point.set_radius(radius);
        }
        (GeometryNode::PointLight(light), LampPlan::Point { radius }) => light.set_radius(radius),
        (GeometryNode::BackgroundLight(_), LampPlan::Surroundings) => {}
        _ => unreachable!("a lamp of another kind is made anew"),
    }
    let light = node.as_light_mut().expect("this is a lamp");
    light.set_strength(make_float3(strength[0], strength[1], strength[2]));
    light.set_use_mis(true);
}
