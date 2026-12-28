/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/scene.h` and `scene/scene.cpp`, and of the part of `scene/shader.cpp` and `scene/svm.cpp` that changes the
//! whole scene (`ShaderManager::device_update_pre`, `device_update_post`, `Shader::tag_update`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use render_kernel::features::*;
use render_kernel::pod::{cast_slice, cast_slice_mut};
use render_kernel::types::*;
use render_kernel::types_image::{EXTENSION_EXTEND, INTERPOLATION_LINEAR};
use render_math::*;

use super::background::{Background, BackgroundShader};
use super::camera::Camera;
use super::devicescene::DeviceScene;
use super::film::Film;
use super::geometry::{AttributeNeeds, GeometryId, GeometryManager, GeometryNode};
use super::image::{ImageHandle, ImageLoader, ImageManager, ImageParams, SkyLoader};
use super::integrator::*;
use super::light::LightManager;
use super::node_list::{NodeId, NodeList};
use super::object::{Object, ObjectManager};
use super::particles::{ParticleSystem, ParticleSystemManager};
use super::pass::*;
use super::scene_attributes::SceneAttributes;
use super::shader::{DISPLACE_BUMP, DefaultShader, Shader, ShaderChanges, ShaderManager};
use super::shader_graph::ShaderNode;
use super::shader_nodes::*;
use super::shader_tables::bsdf_tables;
use super::svm::{SVMUsage, ShaderImageParams, ShaderScene, ShaderSkyParams, join_svm_nodes};
use super::tables::{LookupTables, TABLE_OFFSET_INVALID};
use super::volume::VolumeManager;
use crate::graph::{Node, UString};
use crate::util::colorspace::ColorSpaceConfig;

/// Why a scene cannot be rendered, for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneError(String);

impl SceneError {
    pub fn new(what: impl Into<String>) -> Self {
        SceneError(what.into())
    }

    /// Something the original can do and this program cannot.
    pub fn unsupported(what: impl fmt::Display) -> Self {
        SceneError(format!("not supported: {what}"))
    }
}

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SceneError {}

/// What moves, and what for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionType {
    MOTION_NONE = 0,
    MOTION_PASS,
    MOTION_BLUR,
    MOTION_PASS_INTERACTIVE,
}

/// Scene Parameters
#[derive(Clone, Debug, PartialEq)]
pub struct SceneParams {
    /// `bvh_type == BVH_TYPE_STATIC`: objects that are used once are turned into world space, which renders faster. The
    /// other way, moving an object does not build its tree again. Only for scenes that are drawn once: the meshes stay
    /// where they are when their object moves later.
    pub bvh_static: bool,
    pub use_bvh_spatial_split: bool,
    pub num_bvh_time_steps: i32,
    /// Images are made smaller by this factor, rounded to a power of two.
    pub texture_resolution: f32,
    /// Largest width and height of images; 0: any.
    pub texture_limit: i32,
    /// What images without a stated colour space hold.
    pub colorspaces: ColorSpaceConfig,
    /// A final picture, and not one that somebody works on.
    pub background: bool,
}

impl Default for SceneParams {
    fn default() -> Self {
        SceneParams {
            bvh_static: false,
            use_bvh_spatial_split: false,
            num_bvh_time_steps: 0,
            texture_resolution: 1.0,
            texture_limit: 0,
            colorspaces: ColorSpaceConfig::Builtin,
            background: true,
        }
    }
}

/// What a shader holds in the managers.
#[derive(Default)]
struct ShaderUses {
    images: Vec<ImageHandle>,
    ies: Vec<i32>,
}

/// Scene
///
/// The nodes are changed directly, but the managers have to be told: `create_*` and `delete_*` do it, after other changes
/// call [`shader_tag_update`](Scene::shader_tag_update), [`geometry_tag_update`](super::geometry::geometry_tag_update),
/// [`object_tag_update`](super::object::object_tag_update) or [`light_tag_update`](super::light::light_tag_update).
pub struct Scene {
    /// Optional name. Is used for logging and reporting.
    pub name: String,

    /// Maps from Light group names to their pass ID.
    pub lightgroups: BTreeMap<UString, i32>,

    /* data */
    pub lookup_tables: LookupTables,

    pub camera: Camera,
    pub film: Film,
    pub background: Background,
    pub integrator: Integrator,
    pub scene_attribute: SceneAttributes,

    /* data lists */
    pub shaders: NodeList<Shader>,
    pub passes: Vec<Pass>,
    pub particle_systems: NodeList<ParticleSystem>,
    pub geometry: NodeList<GeometryNode>,
    pub objects: NodeList<Object>,

    /* data managers */
    pub image_manager: ImageManager,
    pub light_manager: LightManager,
    pub shader_manager: ShaderManager,
    pub geometry_manager: GeometryManager,
    pub object_manager: ObjectManager,
    pub particle_system_manager: ParticleSystemManager,
    pub volume_manager: VolumeManager,

    /* default shaders */
    pub default_surface: NodeId<Shader>,
    pub default_volume: NodeId<Shader>,
    pub default_light: NodeId<Shader>,
    pub default_background: NodeId<Shader>,
    pub default_empty: NodeId<Shader>,
    pub default_gsplat: NodeId<Shader>,

    /// What the kernel reads.
    pub dscene: DeviceScene,

    /* parameters */
    pub params: SceneParams,

    /// Things the user should know that do not stop the picture. The caller empties it.
    pub warnings: Vec<String>,

    shader_uses: HashMap<NodeId<Shader>, ShaderUses>,
    /// `ShaderManager::bsdf_tables` and `thin_film_table_offset_`
    shader_table_offsets: Vec<usize>,

    /// Maximum number of closure during session lifetime.
    max_closure_global: i32,

    has_shadow_catcher_: bool,
    shadow_catcher_modified_: bool,
    has_volume_modified_: bool,
    /// The passes for AOVs that the shaders know, colours first.
    prev_aov_passes: Vec<(UString, PassType)>,
}

impl Scene {
    pub fn new(params: SceneParams) -> Self {
        let mut shaders = NodeList::new();
        let [surface, volume, light, background, empty, gsplat] =
            DefaultShader::ALL.map(|shader| shaders.push(shader.create()));

        Scene {
            name: String::new(),
            lightgroups: BTreeMap::new(),
            lookup_tables: LookupTables::default(),
            camera: Camera::new(),
            film: Film::default(),
            background: Background::default(),
            integrator: Integrator::default(),
            scene_attribute: SceneAttributes::default(),
            shaders,
            /* Film::add_default */
            passes: vec![Pass { r#type: PASS_COMBINED, ..Pass::default() }],
            particle_systems: NodeList::new(),
            geometry: NodeList::new(),
            objects: NodeList::new(),
            image_manager: ImageManager::new(&params),
            light_manager: LightManager::default(),
            shader_manager: ShaderManager::default(),
            geometry_manager: GeometryManager::default(),
            object_manager: ObjectManager::default(),
            particle_system_manager: ParticleSystemManager::default(),
            volume_manager: VolumeManager::default(),
            default_surface: surface,
            default_volume: volume,
            default_light: light,
            default_background: background,
            default_empty: empty,
            default_gsplat: gsplat,
            dscene: DeviceScene::default(),
            params,
            warnings: Vec::new(),
            shader_uses: HashMap::new(),
            shader_table_offsets: Vec::new(),
            max_closure_global: 1,
            has_shadow_catcher_: false,
            shadow_catcher_modified_: true,
            has_volume_modified_: true,
            prev_aov_passes: Vec::new(),
        }
    }

    /// Makes the arrays of the kernel fit the scene.
    pub fn device_update(&mut self) -> Result<(), SceneError> {
        self.check()?;
        self.update_reference_counts();
        self.tag_dependent();

        /* The order of updates is important, because there's dependencies between
         * the different managers, using data computed by previous managers. */

        let lightgroups = Film::lightgroups(&self.passes, self.integrator.use_denoise);
        if self.lightgroups != lightgroups {
            self.lightgroups = lightgroups;
            self.light_manager.tag_update(LightManager::LIGHT_MODIFIED);
            ObjectManager::tag_update(self, ObjectManager::OBJECT_MODIFIED);
            self.background.tag_modified();
        }
        if self.film.exposure_is_modified() {
            self.integrator.tag_modified();
        }

        /* In the original the program that changes the scene has to tell the managers. */
        Integrator::tag_update(self, Integrator::UPDATE_NONE);
        if self.integrator.use_light_tree_is_modified() {
            self.light_manager.tag_update(LightManager::UPDATE_ALL);
        }
        if self.background.visibility_is_modified() {
            self.light_manager.tag_update(LightManager::LIGHT_MODIFIED);
        }
        if self.background.shader_is_modified() || self.background.use_shader_is_modified() {
            self.light_manager.tag_update(LightManager::SHADER_MODIFIED);
            self.light_manager.need_update_background = true;
            /* A shader is compiled in another way for the background. */
            self.shader_manager.need_update = true;
        }

        /* Compile shaders and get information about features they used. */
        self.shader_device_update_pre();

        /* Passes. After shader manager as this depends on the shaders. */
        Film::update_passes(self);

        /* Update kernel features. After shaders and passes since those affect features. */
        self.update_kernel_features();

        if VolumeManager::lacks_background_light(self) {
            let what = "the background has a volume: this needs a background light that has the same shader";
            return Err(SceneError::unsupported(what));
        }

        self.shader_device_update_post()?;
        LightManager::device_update_ies(self);

        let shader = &self.shaders[self.background_shader()];
        let background_shader = BackgroundShader {
            shader_id: ShaderManager::get_shader_id(shader, false),
            has_volume: shader.has_volume,
            is_empty: shader.graph().nodes().count() <= 1,
        };
        self.background.device_update(&mut self.dscene, background_shader, &self.lightgroups);

        self.scene_attribute.device_update(&mut self.dscene);

        /* Camera will be used by adaptive subdivision, so do early. */
        let need_motion = self.need_motion();
        self.camera.device_update(need_motion, &mut self.dscene, &mut self.lookup_tables)?;

        GeometryManager::device_update_preprocess(self);

        /* Update objects after geometry preprocessing. */
        ObjectManager::device_update(self);

        self.particle_system_manager.device_update(&mut self.dscene, &self.particle_systems);

        /* Camera and shaders must be ready here for adaptive subdivision and displacement. */
        GeometryManager::device_update(self)?;

        /* Update object flags with final geometry. */
        ObjectManager::device_update_flags(self, true);

        /* Update BVH primitive objects with final geometry. */
        ObjectManager::device_update_prim_offsets(self);

        /* Images last. Some images may have been loaded early for displacement already at this point. */
        let images = self.image_manager.device_update(&mut self.dscene, &self.params);
        self.warnings.append(&mut self.image_manager.warnings);
        images?;

        /* Evaluate volume shader to build volume octrees. */
        VolumeManager::device_update(self);

        let geometry = &self.geometry;
        let volume_bounds =
            self.objects.iter().filter(|object| geometry[object.geometry_id()].has_volume).map(|object| object.bounds);
        self.camera.device_update_volume(volume_bounds, &mut self.dscene);

        self.lookup_tables.device_update(&mut self.dscene);

        /* Light manager needs shaders and final meshes for triangles in light tree. */
        let lights = LightManager::device_update(self);
        self.warnings.append(&mut self.light_manager.warnings);
        lights?;

        let integrator_scene = IntegratorScene {
            transparent_shadows: self.has_transparent_shadows(),
            has_shadow_catcher: self.has_shadow_catcher(),
            exposure: self.film.exposure,
        };
        self.integrator.device_update(&mut self.dscene, integrator_scene)?;

        self.film.device_update(&mut self.dscene, &mut self.lookup_tables, &self.passes, need_motion);

        /* Update lookup tables a second time for film tables. */
        self.lookup_tables.device_update(&mut self.dscene);

        self.dscene.data.volume_stack_size = self.get_volume_stack_size() as u32;

        if self.need_motion() == MotionType::MOTION_PASS_INTERACTIVE {
            /* Swap current camera/object/vertex positions to previous positions for next frame. */
            self.camera.update_interactive_motion();
            ObjectManager::update_interactive_motion(self);
            GeometryManager::update_interactive_motion(self);
        }
        Ok(())
    }

    /// What decides which attributes geometry needs, besides its own shaders.
    pub fn attribute_needs(&self) -> AttributeNeeds<'_> {
        AttributeNeeds {
            shaders: &self.shaders,
            uv_pass: Pass::contains(&self.passes, PASS_UV),
            motion: self.need_motion() != MotionType::MOTION_NONE,
        }
    }

    /// References to nodes that are not there. (In the original that is memory of somebody else.)
    fn check(&self) -> Result<(), SceneError> {
        for object in self.objects.iter() {
            let bad = |what: &str| Err(SceneError::new(format!("object \"{}\": {what}", object.name())));
            match object.geometry {
                None => return bad("it has no geometry"),
                Some(id) if self.geometry.get(id).is_none() => return bad("its geometry is no longer in the scene"),
                Some(_) => {}
            }
            if object.particle_system.is_some_and(|id| self.particle_systems.get(id).is_none()) {
                return bad("its particle system is no longer in the scene");
            }
        }
        for geometry in self.geometry.iter() {
            if geometry.used_shaders.iter().any(|id| self.shaders.get(*id).is_none()) {
                return Err(SceneError::new(format!("\"{}\" has a shader that is not in the scene", geometry.node().name())));
            }
            /* With more the numbers of the pixels no longer fit into those of the kernel. */
            if let GeometryNode::BackgroundLight(light) = geometry
                && !(0..=u16::MAX as i32).contains(&light.map_resolution)
            {
                let (name, resolution) = (geometry.node().name(), light.map_resolution);
                return Err(SceneError::new(format!("light \"{name}\": map_resolution {resolution} is not from 0 to 65535")));
            }
        }
        if self.background.shader.is_some_and(|id| self.shaders.get(id).is_none()) {
            return Err(SceneError::new("the shader of the background is not in the scene"));
        }
        for shader in self.shaders.iter() {
            for node in shader.graph().nodes() {
                /* The tables of this sky start at 1, in front of them the original reads memory of somebody else. */
                if let Some(sky) = node.class.downcast_ref::<SkyTextureNode>()
                    && sky.sky_type == render_kernel::svm::types::NODE_SKY_HOSEK
                    && !(sky.turbidity >= 1.0)
                {
                    let (name, turbidity) = (shader.name(), sky.turbidity);
                    let what = format!("shader \"{name}\": a Hosek/Wilkie sky needs a turbidity from 1 to 10, not {turbidity}");
                    return Err(SceneError::new(what));
                }
            }
        }
        Ok(())
    }

    /// Counts how often every shader is used, in place of the setters of the original. A shader that was not used before
    /// has to be compiled again, because it was skipped (`Shader::tag_used`).
    fn update_reference_counts(&mut self) {
        let mut counts: HashMap<NodeId<Shader>, i32> = HashMap::new();
        for id in [
            /* No default reference for the volume to avoid compiling volume kernels if there are no
             * actual volumes in the scene */
            self.default_surface,
            self.default_light,
            self.default_background,
            self.default_empty,
            self.default_gsplat,
        ] {
            counts.insert(id, 1);
        }
        let used = self.geometry.iter().flat_map(|geometry| &geometry.used_shaders).chain(&self.background.shader);
        for id in used {
            *counts.entry(*id).or_default() += 1;
        }
        for (id, shader) in self.shaders.iter_ids_mut() {
            let count = counts.get(&id).copied().unwrap_or(0);
            if shader.node.ref_count == 0 && count != 0 {
                shader.tag_modified();
                self.shader_manager.need_update = true;
            }
            shader.node.ref_count = count;
        }
    }

    /// What was calculated with shaders that read the time, particles, or the place of the camera or of objects has to be
    /// calculated again when these change: displacement, the light of lamps and the background, and the greatest densities of
    /// volumes. (The original leaves the time to the program that changes the scene, and forgets the others.)
    fn tag_dependent(&mut self) {
        if self.scene_attribute.is_modified() {
            for id in self.shaders.ids() {
                if self.shaders[id].has_time_dependency {
                    self.shaders[id].need_update_displacement = true;
                    let mut changes = self.shaders[id].tag_update();
                    changes.displacement |= self.shaders[id].has_displacement;
                    self.shader_apply_changes(id, changes);
                }
            }
        }

        let particles = self.particle_system_manager.need_update();
        if particles {
            for (id, _) in self.objects.iter_ids().filter(|(_, object)| object.particle_system.is_some()) {
                self.volume_manager.tag_update_object(id);
            }
        }

        /* Displacement is calculated for one of the objects that share a mesh, and that can be another one now. */
        let others = self.object_manager.has_other_objects();
        let (mut moved, mut changed) = (HashSet::new(), HashSet::new());
        for object in self.objects.iter().filter(|object| object.is_modified()) {
            let shaders = object.geometry.iter().flat_map(|id| &self.geometry[*id].used_shaders);
            changed.extend(shaders.clone().copied());
            if object.tfm_is_modified() {
                moved.extend(shaders.copied());
            }
        }
        let camera = self.camera.is_modified();
        let mut displaced = false;
        for (id, shader) in self.shaders.iter_ids_mut() {
            if camera && shader.has_volume && shader.graph().reads("Volume").camera {
                self.volume_manager.tag_update_shader(id);
            }
            if shader.has_displacement && shader.displacement_method != DISPLACE_BUMP {
                let reads = shader.graph().reads("Displacement");
                if reads.camera && camera
                    || reads.place && (others || moved.contains(&id))
                    || reads.object && (others || changed.contains(&id))
                    || reads.particles && particles
                {
                    shader.need_update_displacement = true;
                    displaced = true;
                }
            }
        }
        if displaced {
            GeometryManager::tag_update(self, GeometryManager::SHADER_DISPLACEMENT_MODIFIED);
            self.object_manager.need_flags_update = true;
        }
    }

    /// `Shader::tag_update`: to be called after changing a shader, or its graph.
    pub fn shader_tag_update(&mut self, id: NodeId<Shader>) {
        let changes = self.shaders[id].tag_update();
        self.shader_apply_changes(id, changes);
    }

    /// Tells the managers what [`Shader::tag_update`] found.
    pub fn shader_apply_changes(&mut self, id: NodeId<Shader>, changes: ShaderChanges) {
        self.shader_manager.need_update = true;

        if changes.emission {
            self.light_manager.tag_update(LightManager::SHADER_MODIFIED);
        }

        /* Special handle of background MIS light for now: for some reason it
         * has use_mis set to false. We are quite close to release now, so
         * better to be safe.
         */
        if id == self.background_shader() {
            self.light_manager.need_update_background = true;
            if LightManager::has_background_light(self) {
                self.light_manager.tag_update(LightManager::SHADER_MODIFIED);
            }

            /* Background::tag_update: Tag as modified to update the KernelBackground visibility information.
             * We only tag the use_shader socket as modified as it is related to the shader
             * and to avoid doing unnecessary updates anywhere else. */
            self.background.tag_use_shader_modified();
        }

        if changes.displacement {
            GeometryManager::tag_update(self, GeometryManager::SHADER_DISPLACEMENT_MODIFIED);
            self.object_manager.need_flags_update = true;
        }
        if changes.attributes {
            GeometryManager::tag_update(self, GeometryManager::SHADER_ATTRIBUTE_MODIFIED);
        }
        if changes.volume_step_rate {
            self.geometry_manager.need_flags_update = true;
            self.object_manager.need_flags_update = true;
        }
    }

    /// `ShaderManager::device_update_pre`
    fn shader_device_update_pre(&mut self) {
        /* The nodes that write AOVs know the places of their passes. (The original counts on new graphs for the shaders.) */
        let is_aov = |pass: &&Pass| pass.r#type == PASS_AOV_COLOR || pass.r#type == PASS_AOV_VALUE;
        let mut aov_passes: Vec<_> = self.passes.iter().filter(is_aov).map(|pass| (pass.name.clone(), pass.r#type)).collect();
        aov_passes.sort_by_key(|(_, type_)| *type_);
        if self.prev_aov_passes != aov_passes {
            self.prev_aov_passes = aov_passes;
            for id in self.shaders.ids() {
                if self.shaders[id].given_graph.as_ref().is_some_and(|graph| graph.has_aov_output()) {
                    self.shader_tag_update(id);
                }
            }
        }

        /* Which tiles of a picture are loaded depends on the meshes. (The original keeps those of the first time.) */
        if self.params.background && self.geometry_manager.need_update() {
            for shader in self.shaders.iter_mut() {
                let graph = shader.graph.as_mut().expect("a shader with a graph");
                let has_tiles = |node: &&ShaderNode| {
                    node.class.downcast_ref::<ImageTextureNode>().is_some_and(|node| !node.tiles.is_empty() && node.image.is_some())
                };
                let with_tiles: Vec<usize> = graph.nodes().filter(has_tiles).map(|node| node.id).collect();
                self.shader_manager.need_update |= !with_tiles.is_empty();
                for node in with_tiles {
                    forget_image(graph, node);
                }
            }
        }

        /* This optimizes the shader graphs, but does not update anything on the device yet.
         * After this we'll know the kernel features actually used, to load the kernels. */
        if !self.shader_manager.need_update {
            return;
        }

        let passes = &self.passes;
        let get_aov_offset = |name: &str| Film::get_aov_offset(passes, name);
        let changes = self.shader_manager.device_update_pre(self.shaders.iter_mut(), &get_aov_offset);

        if changes.has_volume_changed {
            self.geometry_manager.need_flags_update = true;
            self.object_manager.need_flags_update = true;
        }

        for number in changes.shaders {
            self.volume_manager.tag_update_shader(self.shaders.id_at(number as usize));
        }

        /* Set this early as it is needed by volume rendering passes. */
        let kintegrator = &mut self.dscene.data.integrator;
        if (kintegrator.use_volumes != 0) != changes.has_volumes {
            self.has_volume_modified_ = true;
            kintegrator.use_volumes = changes.has_volumes as i32;
            self.camera.need_flags_update = true;
        }
    }

    /// `SVMShaderManager::device_update_specific`
    fn shader_device_update_post(&mut self) -> Result<(), SceneError> {
        if !self.shader_manager.need_update {
            return Ok(());
        }

        /* device_free_common */
        for mut offset in self.shader_table_offsets.drain(..) {
            self.lookup_tables.remove_table(&mut offset);
        }

        /* Build all shaders. */
        let background = self.background_shader();
        let mut svm_usage: SVMUsage = [false; _];
        let mut compiled = Vec::with_capacity(self.shaders.len());
        let mut errors = Vec::new();
        for id in self.shaders.ids() {
            let mut shader = self.shaders.take(id);
            let mut parts = SceneForShaders {
                image_manager: &mut self.image_manager,
                light_manager: &mut self.light_manager,
                geometry: &self.geometry,
                shader: id,
                /* During interactive renders, all tiles are loaded. */
                all_tiles: !self.params.background,
                uses: ShaderUses::default(),
            };
            let (nodes, summary) =
                self.shader_manager.compile(&mut shader, id == background, &mut parts, &mut svm_usage);
            let new_uses = parts.uses;
            errors.extend(summary.errors);
            compiled.push((shader.id, nodes));

            self.keep_shader_uses(id, &shader, new_uses);

            shader.clear_modified();
            if shader.emission_sampling != EMISSION_SAMPLING_NONE {
                self.light_manager.tag_update(LightManager::SHADER_COMPILED);
            }
            self.shaders.put(id, shader);
        }
        self.warnings.append(&mut self.image_manager.warnings);
        self.warnings.append(&mut self.light_manager.warnings);
        if !errors.is_empty() {
            return Err(SceneError::new(errors.join("\n")));
        }

        self.dscene.svm_nodes.steal_data(cast_slice(&join_svm_nodes(&compiled)).to_vec());
        let usage: &mut [i32] = cast_slice_mut(std::slice::from_mut(&mut self.dscene.data.svm_usage));
        for (usage, used) in usage.iter_mut().zip(svm_usage) {
            *usage |= used as i32;
        }

        self.shader_device_update_common();
        self.shader_manager.need_update = false;
        Ok(())
    }

    /// Lets go of images and light profiles that a shader no longer has. The nodes remember their images between compiles,
    /// so that not all of those in use are new.
    fn keep_shader_uses(&mut self, id: NodeId<Shader>, shader: &Shader, mut new: ShaderUses) {
        let mut kernel_ids = BTreeSet::new();
        for node in shader.graph().nodes() {
            let image = None
                .or(node.class.downcast_ref::<ImageTextureNode>().and_then(|node| node.image))
                .or(node.class.downcast_ref::<EnvironmentTextureNode>().and_then(|node| node.image))
                .or(node.class.downcast_ref::<SkyTextureNode>().and_then(|node| node.image));
            kernel_ids.extend(image.map(|image| image.kernel_id));
        }

        let old = self.shader_uses.remove(&id).unwrap_or_default();
        new.images.splice(..0, old.images);
        /* Each once. */
        new.images.retain(|image| kernel_ids.remove(&image.kernel_id()));

        for slot in old.ies {
            self.light_manager.remove_ies(slot);
        }
        self.shader_uses.insert(id, new);
    }

    /// Whether a shader in use lets light through its shadow. The original asks shaders that nothing uses as well when only
    /// shaders have changed, which costs time and changes no picture.
    fn has_transparent_shadows(&self) -> bool {
        /* keep this in sync with SD_HAS_TRANSPARENT_SHADOW in shader.rs */
        self.shaders.iter().any(|shader| {
            shader.is_used() && (shader.has_surface_transparent && shader.use_transparent_shadow || shader.has_volume)
        })
    }

    /// `ShaderManager::device_update_common`
    fn shader_device_update_common(&mut self) {
        let transparent_shadows = self.has_transparent_shadows();
        let dscene = &mut self.dscene;
        dscene.shaders.steal_data(self.shaders.iter().map(|shader| shader.kernel_shader()).collect());

        /* lookup tables */
        for (name, table) in bsdf_tables() {
            let offset = self.lookup_tables.add_table(dscene, &table);
            self.shader_table_offsets.push(offset);
            let ktables = &mut dscene.data.tables;
            let field = match name {
                "ggx_E" => &mut ktables.ggx_E,
                "ggx_Eavg" => &mut ktables.ggx_Eavg,
                "ggx_glass_E" => &mut ktables.ggx_glass_E,
                "ggx_glass_Eavg" => &mut ktables.ggx_glass_Eavg,
                "ggx_glass_inv_E" => &mut ktables.ggx_glass_inv_E,
                "ggx_glass_inv_Eavg" => &mut ktables.ggx_glass_inv_Eavg,
                "sheen_ltc" => &mut ktables.sheen_ltc,
                "ggx_gen_schlick_ior_s" => &mut ktables.ggx_gen_schlick_ior_s,
                "ggx_gen_schlick_s" => &mut ktables.ggx_gen_schlick_s,
                _ => unreachable!("no place for the table {name}"),
            };
            *field = offset as i32;
        }
        let offset = self.lookup_tables.add_table(dscene, &self.shader_manager.thin_film_table);
        self.shader_table_offsets.push(offset);
        debug_assert!(offset != TABLE_OFFSET_INVALID);
        dscene.data.tables.thin_film_table = offset as i32;

        /* integrator */
        dscene.data.integrator.transparent_shadows = transparent_shadows as i32;

        /* film */
        let kfilm = &mut dscene.data.film;
        let manager = &self.shader_manager;
        /* color space, needs to be here because e.g. displacement shaders could depend on it */
        kfilm.xyz_to_r = make_float4_3(manager.xyz_to_r, 1.0);
        kfilm.xyz_to_g = make_float4_3(manager.xyz_to_g, 1.0);
        kfilm.xyz_to_b = make_float4_3(manager.xyz_to_b, 1.0);
        kfilm.rgb_to_y = make_float4_3(manager.rgb_to_y, 1.0);
        kfilm.white_xyz = make_float4_3(manager.white_xyz, 1.0);
        kfilm.rec709_to_r = make_float4_3(manager.rec709_to_r, 1.0);
        kfilm.rec709_to_g = make_float4_3(manager.rec709_to_g, 1.0);
        kfilm.rec709_to_b = make_float4_3(manager.rec709_to_b, 1.0);
        kfilm.is_rec709 = manager.is_rec709 as i32;
    }

    /// The images of a shader, after it was compiled.
    pub fn shader_images(&self, shader: NodeId<Shader>) -> &[ImageHandle] {
        self.shader_uses.get(&shader).map_or(&[], |uses| &uses.images)
    }

    /// The image with this number for the kernel.
    pub fn shader_image(&self, shader: NodeId<Shader>, kernel_id: i32) -> Option<&ImageHandle> {
        self.shader_images(shader).iter().find(|image| image.kernel_id() == kernel_id)
    }

    /// `Background::get_shader`
    pub fn background_shader(&self) -> NodeId<Shader> {
        if self.background.use_shader {
            self.background.shader.unwrap_or(self.default_background)
        } else {
            self.default_empty
        }
    }

    pub fn need_motion(&self) -> MotionType {
        let integrator = &self.integrator;
        if integrator.motion_blur {
            return MotionType::MOTION_BLUR;
        }
        let denoiser_motion_passes = DENOISER_PASS_BACKWARD_MOTION | DENOISER_PASS_SPECULAR_MOTION;
        let denoiser_motion = integrator.use_denoise && integrator.denoiser_passes & denoiser_motion_passes != 0;
        if denoiser_motion
            || Pass::contains(&self.passes, PASS_MOTION)
            || Pass::contains(&self.passes, PASS_DENOISING_BACKWARD_MOTION)
            || Pass::contains(&self.passes, PASS_DENOISING_SPECULAR_MOTION)
        {
            return if self.params.background { MotionType::MOTION_PASS } else { MotionType::MOTION_PASS_INTERACTIVE };
        }
        MotionType::MOTION_NONE
    }

    pub fn motion_shutter_time(&self) -> f32 {
        match self.need_motion() {
            MotionType::MOTION_PASS | MotionType::MOTION_PASS_INTERACTIVE => 2.0,
            _ => self.camera.shuttertime,
        }
    }

    pub fn need_update(&self) -> bool {
        self.need_reset(true) || self.film.is_modified()
    }

    fn need_data_update(&self) -> bool {
        self.background.is_modified()
            || self.image_manager.need_update()
            || self.object_manager.need_update()
            || self.geometry_manager.need_update()
            || self.light_manager.need_update()
            || self.lookup_tables.need_update()
            || self.integrator.need_update()
            || self.shader_manager.need_update
            || self.particle_system_manager.need_update()
            || self.film.is_modified()
            || self.scene_attribute.is_modified()
    }

    /// Whether the picture has to be started again.
    pub fn need_reset(&self, check_camera: bool) -> bool {
        self.need_data_update() || check_camera && self.camera.is_modified()
    }

    /// Everything is written again with the next update.
    pub fn tag_update_all(&mut self) {
        self.camera.tag_modified();
        self.film.tag_modified();
        self.background.tag_modified();
        Integrator::tag_update(self, Integrator::UPDATE_ALL);
        self.scene_attribute.tag_modified();
        self.shader_manager.need_update = true;
        ObjectManager::tag_update(self, ObjectManager::UPDATE_ALL);
        GeometryManager::tag_update(self, GeometryManager::UPDATE_ALL);
        self.light_manager.tag_update(LightManager::UPDATE_ALL);
        self.particle_system_manager.tag_update();
    }

    fn update_kernel_features(&mut self) {
        if !self.need_update() {
            return;
        }

        /* These features are not being tweaked as often as shaders,
         * so could be done selective magic for the viewport as well. */
        let mut kernel_features = ShaderManager::get_kernel_features(self.shaders.iter());

        let use_motion = self.need_motion() == MotionType::MOTION_BLUR;
        kernel_features |= KERNEL_FEATURE_PATH_TRACING;

        /* Figure out whether the scene will use shader ray-trace we need at least
         * one caustic light, one caustic caster and one caustic receiver to use
         * and enable the MNEE code path. */
        let mut has_caustics_receiver = false;
        let mut has_caustics_caster = false;
        let mut has_caustics_light = false;

        for object in self.objects.iter() {
            if object.is_caustics_caster {
                has_caustics_caster = true;
            } else if object.is_caustics_receiver {
                has_caustics_receiver = true;
            }
            let geom = &self.geometry[object.geometry_id()];
            if use_motion && (object.use_motion() || geom.use_motion_blur) {
                kernel_features |= KERNEL_FEATURE_OBJECT_MOTION;
            }
            if object.is_shadow_catcher && !geom.is_light() {
                kernel_features |= KERNEL_FEATURE_SHADOW_CATCHER;
            }
            if geom.as_light().is_some_and(|light| light.use_caustics) {
                has_caustics_light = true;
            }
            if object.has_light_linking() {
                kernel_features |= KERNEL_FEATURE_LIGHT_LINKING;
            }
            if object.has_shadow_linking() {
                kernel_features |= KERNEL_FEATURE_SHADOW_LINKING;
            }
        }

        let use_caustics = has_caustics_caster && has_caustics_receiver && has_caustics_light;
        if use_caustics {
            kernel_features |= KERNEL_FEATURE_MNEE;
        }

        kernel_features |= Film::get_kernel_features(&self.passes);
        kernel_features |= self.integrator.get_kernel_features();

        /* Currently viewport render is faster with higher max_closures, needs
         * investigating. */
        let max_closures = if self.params.background { self.get_max_closure_count() } else { MAX_CLOSURE as i32 };

        let data = &mut self.dscene.data;
        data.integrator.use_caustics = use_caustics as i32;
        data.kernel_features = kernel_features;
        data.max_closures = max_closures as u32;
        data.max_shaders = self.shaders.len() as u32;
    }

    /// Update if needed. Says whether there was something to do.
    pub fn update(&mut self) -> Result<bool, SceneError> {
        if !self.need_update() {
            return Ok(false);
        }
        self.device_update()?;
        Ok(true)
    }

    /// Another size of the picture, or the next small step of the camera inside a pixel. Says whether anything changed.
    pub fn update_camera_resolution(&mut self, width: i32, height: i32) -> Result<bool, SceneError> {
        let mut update_data = false;

        if self.camera.set_screen_size(width, height) {
            let need_motion = self.need_motion();
            self.camera.device_update(need_motion, &mut self.dscene, &mut self.lookup_tables)?;
            update_data = true;
        }

        if self.integrator.use_pixel_jitter {
            self.integrator.tag_use_pixel_jitter_modified();
            let integrator_scene = IntegratorScene {
                transparent_shadows: self.dscene.data.integrator.transparent_shadows != 0,
                has_shadow_catcher: self.has_shadow_catcher(),
                exposure: self.film.exposure,
            };
            self.integrator.device_update(&mut self.dscene, integrator_scene)?;
            update_data = true;
        }

        Ok(update_data)
    }

    /// Get maximum number of closures to be used in kernel.
    fn get_max_closure_count(&mut self) -> i32 {
        let used = self.shaders.iter().filter(|shader| shader.is_used());
        let max_closures = used.map(|shader| shader.graph().get_num_closures()).max().unwrap_or(0);
        /* This is usually harmless as more complex shader tend to get many
         * closures discarded due to mixing or low weights. We need to limit
         * to MAX_CLOSURE as this is hardcoded in CPU/mega kernels, and it
         * avoids excessive memory usage for split kernels. */
        self.max_closure_global = self.max_closure_global.max(max_closures).min(MAX_CLOSURE as i32);
        self.max_closure_global
    }

    /// Get size of a volume stack needed to render this scene.
    fn get_volume_stack_size(&self) -> i32 {
        /* Space for background volume and terminator.
         * Don't do optional here because camera ray initialization expects that there
         * is space for at least those elements (avoiding extra condition to check if
         * there is actual volume or not).
         */
        let mut volume_stack_size = 2;

        /* Quick non-expensive check. Can over-estimate maximum possible nested level,
         * but does not require expensive calculation during pre-processing. */
        let mut has_volume_object = false;
        for object in self.objects.iter().filter(|object| self.geometry[object.geometry_id()].has_volume) {
            /* Object intersects another volume, assume it's possible to go deeper in
             * the stack. */
            /* TODO(sergey): This might count nesting twice (A intersects B and B
             * intersects A), but can't think of a computationally cheap algorithm.
             * Dividing my 2 doesn't work because of Venn diagram example with 3
             * circles. */
            /* Allocate space for at least one volume object. */
            if object.intersects_volume || !has_volume_object {
                volume_stack_size += 1;
            }

            has_volume_object = true;

            if volume_stack_size == MAX_VOLUME_STACK_SIZE as i32 {
                break;
            }
        }

        volume_stack_size.min(MAX_VOLUME_STACK_SIZE as i32)
    }

    pub fn has_shadow_catcher(&mut self) -> bool {
        if self.shadow_catcher_modified_ {
            /* Shadow catcher flags on lights only controls effect on other objects, it's
             * not catching shadows itself. This is on by default, so ignore to avoid
             * performance impact when there is no actual shadow catcher. */
            self.has_shadow_catcher_ = self
                .objects
                .iter()
                .any(|object| object.is_shadow_catcher && !self.geometry[object.geometry_id()].is_light());
            self.shadow_catcher_modified_ = false;
        }
        self.has_shadow_catcher_
    }

    pub fn tag_shadow_catcher_modified(&mut self) {
        self.shadow_catcher_modified_ = true;
    }

    pub fn has_volume(&mut self) -> bool {
        self.has_volume_modified_ = false;
        self.dscene.data.integrator.use_volumes != 0
    }

    pub fn has_volume_modified(&self) -> bool {
        self.has_volume_modified_
    }

    /// Check if we need MIS for any lights in the scene.
    pub fn use_light_mis(&self) -> bool {
        self.objects.iter().any(|object| {
            let geometry = &self.geometry[object.geometry_id()];
            geometry
                .as_light()
                .is_some_and(|light| light.is_enabled && light.use_mis && geometry.is_traceable_light())
        })
    }

    /* Create and delete nodes in the scene, and tag the managers. */

    pub fn create_geometry(&mut self, node: impl Into<GeometryNode>) -> GeometryId {
        let node = node.into();
        let is_light = node.is_light();
        let id = self.geometry.push(node);
        if is_light {
            self.light_manager.tag_update(LightManager::LIGHT_ADDED);
        } else {
            GeometryManager::tag_update(self, GeometryManager::GEOMETRY_ADDED);
        }
        id
    }

    pub fn create_object(&mut self, node: Object) -> NodeId<Object> {
        let id = self.objects.push(node);
        self.shadow_catcher_modified_ = true;
        ObjectManager::tag_update(self, ObjectManager::OBJECT_ADDED);
        id
    }

    pub fn create_particle_system(&mut self, node: ParticleSystem) -> NodeId<ParticleSystem> {
        self.particle_system_manager.tag_update();
        ObjectManager::tag_update(self, ObjectManager::PARTICLE_MODIFIED);
        self.particle_systems.push(node)
    }

    /// It needs a graph and [`shader_tag_update`](Scene::shader_tag_update) before the next update.
    pub fn create_shader(&mut self, node: Shader) -> NodeId<Shader> {
        self.shader_manager.need_update = true;
        self.shaders.push(node)
    }

    pub fn create_pass(&mut self, node: Pass) {
        self.passes.push(node);
        self.film.tag_modified();
    }

    /// Objects with this geometry have to go as well.
    pub fn delete_geometry(&mut self, id: GeometryId) {
        let Some(node) = self.geometry.erase_by_swap(id) else { return };
        self.volume_manager.tag_update_geometry(id, &self.objects);
        if node.is_light() {
            self.light_manager.tag_update(LightManager::LIGHT_REMOVED);
        } else {
            GeometryManager::tag_update(self, GeometryManager::GEOMETRY_REMOVED);
        }
    }

    pub fn delete_object(&mut self, id: NodeId<Object>) {
        if self.objects.erase_by_swap(id).is_some() {
            self.volume_manager.tag_update_object(id);
            self.shadow_catcher_modified_ = true;
            ObjectManager::tag_update(self, ObjectManager::OBJECT_REMOVED);
        }
    }

    pub fn delete_particle_system(&mut self, id: NodeId<ParticleSystem>) {
        if self.particle_systems.erase_by_swap(id).is_some() {
            self.particle_system_manager.tag_update();
            /* The places of the other particles are others now. */
            ObjectManager::tag_update(self, ObjectManager::PARTICLE_MODIFIED);
        }
    }

    /// Takes away the passes for which `keep` is false.
    pub fn retain_passes(&mut self, keep: impl FnMut(&Pass) -> bool) {
        self.passes.retain(keep);
        self.film.tag_modified();
    }
}

/// What the shader compiler sees of the scene.
struct SceneForShaders<'a> {
    image_manager: &'a mut ImageManager,
    light_manager: &'a mut LightManager,
    geometry: &'a NodeList<GeometryNode>,
    /// The shader that is compiled.
    shader: NodeId<Shader>,
    all_tiles: bool,
    /// What it asked for.
    uses: ShaderUses,
}

impl SceneForShaders<'_> {
    fn add(&mut self, handle: ImageHandle) -> ShaderImage {
        let metadata = handle.metadata(self.image_manager);
        let image = ShaderImage {
            kernel_id: handle.kernel_id(),
            is_compressible_as_srgb: metadata.is_compressible_as_srgb,
            need_derivatives: metadata.has_tiles_and_mipmaps && self.use_texture_cache(),
        };
        self.uses.images.push(handle);
        image
    }
}

impl ShaderScene for SceneForShaders<'_> {
    fn add_image(&mut self, filename: &UString, params: &ShaderImageParams, tiles: Option<&[i32]>) -> ShaderImage {
        let params = ImageParams {
            animated: params.animated,
            interpolation: params.interpolation,
            extension_s: params.extension,
            extension_t: params.extension,
            alpha_type: params.alpha_type,
            colorspace: params.colorspace.clone(),
            ..Default::default()
        };
        let handle = match tiles {
            Some(tiles) => self.image_manager.add_image_tiles(filename, &params, tiles),
            None => self.image_manager.add_image(filename, &params),
        };
        self.add(handle)
    }

    fn add_sky(&mut self, params: &ShaderSkyParams) -> ShaderImage {
        let loader = SkyLoader {
            multiple_scattering: params.multiple_scattering,
            sun_elevation: params.sun_elevation,
            altitude: params.altitude,
            air_density: params.air_density,
            aerosol_density: params.aerosol_density,
            ozone_density: params.ozone_density,
        };
        /* Sky texture image parameters */
        let impar = ImageParams {
            interpolation: INTERPOLATION_LINEAR,
            extension_s: EXTENSION_EXTEND,
            extension_t: EXTENSION_EXTEND,
            ..Default::default()
        };
        let handle = self.image_manager.add_image_loader(ImageLoader::Sky(loader), &impar, true);
        self.add(handle)
    }

    fn add_ies_from_file(&mut self, filename: &UString) -> i32 {
        let slot = self.light_manager.add_ies_from_file(filename);
        self.uses.ies.push(slot);
        slot
    }

    fn add_ies(&mut self, content: &UString) -> i32 {
        let slot = self.light_manager.add_ies(content.as_bytes(), None);
        self.uses.ies.push(slot);
        slot
    }

    fn colorspaces(&self) -> ColorSpaceConfig {
        self.image_manager.colorspaces()
    }

    /// As in the original, which then adds the tiles once more without those that no mesh needs.
    fn use_texture_cache(&self) -> bool {
        true
    }

    fn all_udim_tiled(&mut self, image: &ShaderImage) -> bool {
        let handle = self.uses.images.iter().rfind(|handle| handle.kernel_id() == image.kernel_id);
        handle.expect("an image that was added").all_udim_tiled(self.image_manager)
    }

    fn used_uv_tiles(&mut self, _shader: u32, attribute: &UString) -> Option<BTreeSet<i32>> {
        if self.all_tiles {
            return None;
        }
        let mut tiles = BTreeSet::new();
        for geom in self.geometry.iter().filter(|geom| geom.used_shaders.contains(&self.shader)) {
            if let Some(mesh) = geom.as_mesh() {
                mesh.get_uv_tiles(attribute, &mut tiles);
            }
        }
        Some(tiles)
    }
}
