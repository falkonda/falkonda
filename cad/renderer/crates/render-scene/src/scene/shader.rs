/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/shader.h` and `scene/shader.cpp`: materials, and what the kernel knows about each of them.
//!
//! The original goes through `scene->shaders` itself. Here the functions work on one shader or on all shaders the caller
//! hands over, and say what else has to be done ([`ShaderChanges`]).

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;

use render_kernel::data_template::KernelFilm;
use render_kernel::features::*;
use render_kernel::svm::types::*;
use render_kernel::types::*;
use render_math::*;

use super::attribute::AttributeRequestSet;
use super::shader_graph::*;
use super::shader_nodes::*;
use super::shader_tables::table_thin_film_cmf;
use super::svm::{self, SVMUsage, ShaderScene, Summary};
use crate::graph::{Type, UString, node_define, node_enum};
use crate::util::murmurhash::{util_hash_to_float, util_murmur_hash3};

pub type VolumeSampling = i32;
pub const VOLUME_SAMPLING_DISTANCE: VolumeSampling = 0;
pub const VOLUME_SAMPLING_EQUIANGULAR: VolumeSampling = 1;
pub const VOLUME_SAMPLING_MULTIPLE_IMPORTANCE: VolumeSampling = 2;

pub type VolumeInterpolation = i32;
pub const VOLUME_INTERPOLATION_LINEAR: VolumeInterpolation = 0;
pub const VOLUME_INTERPOLATION_CUBIC: VolumeInterpolation = 1;

pub type DisplacementMethod = i32;
pub const DISPLACE_BUMP: DisplacementMethod = 0;
pub const DISPLACE_TRUE: DisplacementMethod = 1;
pub const DISPLACE_BOTH: DisplacementMethod = 2;

node_enum! {
    static EMISSION_SAMPLING_METHOD:
        "none" => EMISSION_SAMPLING_NONE,
        "auto" => EMISSION_SAMPLING_AUTO,
        "front" => EMISSION_SAMPLING_FRONT,
        "back" => EMISSION_SAMPLING_BACK,
        "front_back" => EMISSION_SAMPLING_FRONT_BACK
}

node_enum! {
    static VOLUME_SAMPLING_METHOD:
        "distance" => VOLUME_SAMPLING_DISTANCE,
        "equiangular" => VOLUME_SAMPLING_EQUIANGULAR,
        "multiple_importance" => VOLUME_SAMPLING_MULTIPLE_IMPORTANCE
}

node_enum! {
    static VOLUME_INTERPOLATION_METHOD:
        "linear" => VOLUME_INTERPOLATION_LINEAR, "cubic" => VOLUME_INTERPOLATION_CUBIC
}

node_enum! {
    static DISPLACEMENT_METHOD: "bump" => DISPLACE_BUMP, "true" => DISPLACE_TRUE, "both" => DISPLACE_BOTH
}

node_define! {
    /// Shader describing the appearance of a Mesh, Light or Background.
    ///
    /// While there is only a single shader graph, it has three outputs: surface,
    /// volume and displacement, that the shader manager will compile and execute
    /// separately.
    pub struct Shader: "shader" {
        SOCKET_ENUM(emission_sampling_method: EmissionSampling, "Emission Sampling Method", EMISSION_SAMPLING_METHOD,
            EMISSION_SAMPLING_AUTO);

        SOCKET_BOOLEAN(use_transparent_shadow, "Use Transparent Shadow", true);
        SOCKET_BOOLEAN(use_bump_map_correction, "Bump Map Correction", true);

        SOCKET_ENUM(volume_sampling_method: VolumeSampling, "Volume Sampling Method", VOLUME_SAMPLING_METHOD,
            VOLUME_SAMPLING_MULTIPLE_IMPORTANCE);
        SOCKET_ENUM(volume_interpolation_method: VolumeInterpolation, "Volume Interpolation Method",
            VOLUME_INTERPOLATION_METHOD, VOLUME_INTERPOLATION_LINEAR);

        SOCKET_FLOAT(volume_step_rate, "Volume Step Rate", 1.0);

        SOCKET_ENUM(displacement_method: DisplacementMethod, "Displacement Method", DISPLACEMENT_METHOD, DISPLACE_BUMP);

        SOCKET_INT(pass_id, "Pass ID", 0);
    }
    fields {
        /// shader graph
        graph: Option<ShaderGraph> = None,
        /// The graph as it was before `finalize`, which depends on the displacement method and the places of the AOV passes, and
        /// drops nodes without effect, whose attributes count. (Not in the original: there a change needs a new graph.)
        given_graph: Option<Box<ShaderGraph>> = None,

        prev_volume_step_rate: f32 = 0.0,
        prev_has_surface_shadow_transparency: bool = false,

        /* synchronization */
        need_update_uvs: bool = true,
        need_update_attribute: bool = true,
        need_update_displacement: bool = true,
        need_update_shadow_transparency: bool = true,
        shadow_transparency_needs_realloc: bool = true,

        /// If the shader has only volume components, the surface is assumed to
        /// be transparent.
        /// However, graph optimization might remove the volume subgraph, but
        /// since the user connected something to the volume output the surface
        /// should still be transparent.
        /// Therefore, has_volume_connected stores whether some volume sub-tree
        /// was connected before optimization.
        has_volume_connected: bool = false,

        /* information about shader after compiling */
        has_surface: bool = false,
        has_surface_transparent: bool = false,
        has_surface_raytrace: bool = false,
        has_volume: bool = false,
        has_displacement: bool = false,
        has_surface_bssrdf: bool = false,
        has_bump_from_surface: bool = false,
        has_bump_from_displacement: bool = false,
        has_bssrdf_bump: bool = false,
        has_surface_spatial_varying: bool = false,
        has_volume_spatial_varying: bool = false,
        has_volume_attribute_dependency: bool = false,
        has_light_path_node: bool = false,
        has_aov_output_node: bool = false,
        has_time_dependency: bool = false,
        has_dispersion: bool = false,

        emission_estimate: Float3 = zero_float3(),
        emission_sampling: EmissionSampling = EMISSION_SAMPLING_NONE,
        emission_is_constant: bool = true,

        /* requested mesh attributes */
        attributes: AttributeRequestSet = AttributeRequestSet::new(),
        global_attributes: AttributeRequestSet = AttributeRequestSet::new(),

        /// determined before compiling
        id: u32 = u32::MAX,
    }
}

/// What [`Shader::tag_update`] found: the scene has to tell its managers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShaderChanges {
    /// The shader was a light: `LightManager::SHADER_MODIFIED`. (For the background's shader see `Shader::tag_update` of
    /// the original as well.)
    pub emission: bool,
    /// `GeometryManager::SHADER_DISPLACEMENT_MODIFIED` and `object_manager->need_flags_update`
    pub displacement: bool,
    /// `GeometryManager::SHADER_ATTRIBUTE_MODIFIED`
    pub attributes: bool,
    /// `need_flags_update` of geometry and objects, `volume_manager->need_update_step_size`
    pub volume_step_rate: bool,
}

/// What [`ShaderManager::device_update_pre`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VolumeChanges {
    /// `KernelIntegrator::use_volumes`
    pub has_volumes: bool,
    /// A shader got a volume or lost it: `need_flags_update` of geometry and objects, `need_update_step_size`.
    pub has_volume_changed: bool,
    /// Numbers of the shaders for `VolumeManager::tag_update`.
    pub shaders: Vec<u32>,
}

/// Estimate of the light that comes out of `output`, and whether it is the same everywhere.
fn output_estimate_emission(
    graph: &ShaderGraph,
    output: Option<OutputRef>,
    is_constant: &mut bool,
) -> Float3 {
    /* Only supports a few nodes for now, not arbitrary shader graphs. */
    let Some(output) = output else {
        return zero_float3();
    };
    let node = graph.node(output.parent);
    let class = &node.class;
    let input = |name| graph.input(node.id, name);

    let is_principled = class.downcast_ref::<PrincipledBsdfNode>().is_some();
    let is_openpbr = class.downcast_ref::<OpenPBRBsdfNode>().is_some();
    if is_principled
        || is_openpbr
        || class.downcast_ref::<EmissionNode>().is_some()
        || class.downcast_ref::<BackgroundNode>().is_some()
    {
        /* Emission and Background node. */
        let color_in = input(if is_principled || is_openpbr {
            "Emission Color"
        } else {
            "Color"
        });
        let strength_in = input(if is_principled {
            "Emission Strength"
        } else if is_openpbr {
            "Emission Luminance"
        } else {
            "Strength"
        });

        if is_principled || is_openpbr {
            /* Too many parameters (coat, sheen, alpha) influence Emission for the Principled and OpenPBR
             * BSDF. */
            *is_constant = false;
        }

        let mut estimate = one_float3();

        if graph.link(color_in).is_some() {
            *is_constant = false;
        } else {
            estimate *= graph.get_float3(color_in);
        }

        if graph.link(strength_in).is_some() {
            *is_constant = false;
            estimate *= output_estimate_emission(graph, graph.link(strength_in), is_constant);
        } else {
            estimate *= graph.get_float(strength_in);
        }

        return estimate;
    }
    if class.downcast_ref::<LightFalloffNode>().is_some()
        || class.downcast_ref::<IESLightNode>().is_some()
    {
        /* Get strength from Light Falloff and IES texture node. */
        let strength_in = input("Strength");
        *is_constant = false;

        return if graph.link(strength_in).is_some() {
            output_estimate_emission(graph, graph.link(strength_in), is_constant)
        } else {
            make_float3_f(graph.get_float(strength_in))
        };
    }
    if class.downcast_ref::<AddClosureNode>().is_some() {
        /* Add Closure. */
        let estimate1 = output_estimate_emission(graph, graph.link(input("Closure1")), is_constant);
        let estimate2 = output_estimate_emission(graph, graph.link(input("Closure2")), is_constant);

        return estimate1 + estimate2;
    }
    if class.downcast_ref::<MixClosureNode>().is_some() {
        /* Mix Closure. */
        let fac_in = input("Fac");
        let estimate1 = output_estimate_emission(graph, graph.link(input("Closure1")), is_constant);
        let estimate2 = output_estimate_emission(graph, graph.link(input("Closure2")), is_constant);

        if graph.link(fac_in).is_some() {
            *is_constant = false;
            return estimate1 + estimate2;
        }

        let fac = graph.get_float(fac_in);
        return (1.0 - fac) * estimate1 + fac * estimate2;
    }

    /* Other nodes, for which all we can determine is if it has emission or not. */
    let has_emission = class.has_surface_emission(node);
    let mut estimate;

    if graph.out_socket(output).type_() == Type::CLOSURE {
        if has_emission {
            estimate = one_float3();
            *is_constant = false;
        } else {
            estimate = zero_float3();
        }

        for i in &node.inputs {
            if i.type_() == Type::CLOSURE && i.link.is_some() {
                estimate += output_estimate_emission(graph, i.link, is_constant);
            }
        }
    } else {
        estimate = one_float3();
        *is_constant = false;
    }

    estimate
}

impl Shader {
    /// A shader with a name. It has no graph yet.
    pub fn named(name: &str) -> Self {
        let mut shader = Shader::default();
        shader.node.name = name.into();
        shader
    }

    pub fn graph(&self) -> &ShaderGraph {
        self.graph.as_ref().expect("a shader with a graph")
    }

    /// The graph as it was given. [`graph`](Self::graph) is what `finalize` has made of it.
    pub fn given_graph(&self) -> &ShaderGraph {
        self.given_graph.as_deref().unwrap_or(self.graph())
    }

    /// `reference_count() != 0`: whether anything in the scene uses the shader. Others are compiled to nothing.
    pub fn is_used(&self) -> bool {
        self.node.ref_count != 0
    }

    /// Estimate emission of this shader based on the shader graph. This works only in very simple
    /// cases. But it helps improve light importance sampling in common cases.
    ///
    /// If the emission is fully constant, sets `emission_is_constant`, so that shader evaluation can be skipped
    /// entirely for a light.
    pub fn estimate_emission(&mut self) {
        let graph = self.graph.as_ref().expect("a shader with a graph");

        /* If the shader has AOVs, they need to be evaluated, so we can't skip the shader. */
        self.emission_is_constant = !graph
            .nodes()
            .any(|n| n.special_type() == ShaderNodeSpecialType::OutputAov);

        let surf = graph.link(graph.input(ShaderGraph::OUTPUT, "Surface"));
        self.emission_estimate =
            output_estimate_emission(graph, surf, &mut self.emission_is_constant);

        if is_zero(self.emission_estimate) {
            self.emission_sampling = EMISSION_SAMPLING_NONE;
        } else if self.emission_sampling_method == EMISSION_SAMPLING_AUTO {
            /* Automatically disable MIS when emission is low, to avoid weakly emitting
             * using a lot of memory in the light tree and potentially wasting samples
             * where indirect light samples are sufficient.
             * Possible optimization: estimate front and back emission separately. */

            /* Lower importance of emission nodes from automatic value/color to shader conversion, as these
             * are likely used for previewing and can be slow to build a light tree for on dense meshes. */
            let mut scale = 1.0;
            if surf
                .and_then(|s| graph.get::<EmissionNode>(s.parent))
                .is_some_and(|n| n.from_auto_conversion)
            {
                scale = 0.1;
            }

            self.emission_sampling = if reduce_max(fabs(self.emission_estimate * scale)) > 0.5 {
                EMISSION_SAMPLING_FRONT_BACK
            } else {
                EMISSION_SAMPLING_NONE
            };
        } else {
            self.emission_sampling = self.emission_sampling_method;
        }
    }

    pub fn set_graph(&mut self, mut graph: ShaderGraph) {
        /* do this here already so that we can detect if mesh or object attributes
         * are needed, since the node attribute callbacks check if their sockets
         * are connected but proxy nodes should not count */
        graph.remove_proxy_nodes();

        /* A copy of a graph that was compiled: its pictures belong to the other shader. */
        let ids: Vec<usize> = graph.nodes().map(|node| node.id).collect();
        for id in ids {
            forget_image(&mut graph, id);
        }

        if self.displacement_method != DISPLACE_BUMP {
            graph.compute_displacement_hash();

            /* update geometry if displacement changed */
            if self.graph.as_ref().map_or("", |g| &g.displacement_hash) != graph.displacement_hash {
                self.need_update_displacement = true;
            }
        }

        /* Store info here before graph optimization to make sure that
         * nodes that get optimized away still count. */
        self.has_volume_connected = graph.has_volume_connected();

        /* assign graph */
        self.graph = Some(graph);
        self.given_graph = None;
    }

    pub fn has_surface_shadow_transparency(&self) -> bool {
        self.use_transparent_shadow
            && self
                .graph()
                .nodes()
                .any(|node| node.class.has_surface_transparent(node))
    }

    fn shader_use(&self) -> ShaderUse {
        ShaderUse {
            has_surface: self.has_surface,
            has_displacement: self.has_displacement,
            has_volume_connected: self.has_volume_connected,
        }
    }

    pub fn tag_update(&mut self) -> ShaderChanges {
        let mut changes = ShaderChanges::default();

        /* Finalize the graph again. */
        if let Some(given) = self.given_graph.take() {
            self.graph = Some(*given);
        }

        /* update tag */
        crate::graph::Node::tag_modified(self);

        /* if the shader previously was emissive, update light distribution,
         * if the new shader is emissive, a light manager update tag will be
         * done in the shader manager device update. */
        changes.emission = self.emission_sampling != EMISSION_SAMPLING_NONE;

        /* quick detection of which kind of shaders we have to avoid loading
         * e.g. surface attributes when there is only a volume shader. this could
         * be more fine grained but it's better than nothing */
        let graph = self.graph.as_mut().expect("a shader with a graph");
        self.has_surface |= graph.output_node().is_linked("Surface");
        self.has_displacement |= graph.output_node().is_linked("Displacement");

        if !self.has_surface && !self.has_volume_connected {
            /* If we need to output surface AOVs, add a Transparent BSDF so that the
             * surface shader runs. */
            let has_aov = graph.nodes().any(|node| {
                node.special_type() == ShaderNodeSpecialType::OutputAov
                    && node.inputs.iter().any(|i| i.link.is_some())
            });
            if has_aov {
                let transparent = graph.create_node(TransparentBsdfNode::default());
                graph.connect(
                    graph.output(transparent, "BSDF"),
                    graph.input(ShaderGraph::OUTPUT, "Surface"),
                );
                self.has_surface = true;
            }
        }

        /* get requested attributes. this could be optimized by pruning unused
         * nodes here already, but that's the job of the shader manager currently,
         * and may not be so great for interactive rendering where you temporarily
         * disconnect a node */
        let mut attributes = AttributeRequestSet::new();
        let mut global_attributes = AttributeRequestSet::new();
        let shader_use = self.shader_use();
        for node in self.graph().nodes() {
            node.class.attributes(node, shader_use, &mut attributes);
            node.class
                .global_attributes(node, shader_use, &mut global_attributes);
        }

        if self.has_displacement {
            if self.displacement_method == DISPLACE_BOTH {
                attributes.add(ATTR_STD_POSITION_UNDISPLACED);
                attributes.add(ATTR_STD_NORMAL_UNDISPLACED);
            }
            if self.displacement_method_is_modified() {
                self.need_update_displacement = true;
                changes.displacement = true;
            }
        }

        /* compare if the attributes changed, mesh manager will check
         * need_update_attribute, update the relevant meshes and clear it. */
        if attributes.modified(&self.attributes)
            || global_attributes.modified(&self.global_attributes)
        {
            self.need_update_attribute = true;
            changes.attributes = true;
        }
        self.attributes = attributes;
        self.global_attributes = global_attributes;

        if self.prev_has_surface_shadow_transparency != self.has_surface_shadow_transparency() {
            self.prev_has_surface_shadow_transparency = !self.prev_has_surface_shadow_transparency;
            self.shadow_transparency_needs_realloc = true;
        }

        self.need_update_shadow_transparency = self.prev_has_surface_shadow_transparency;

        if self.volume_step_rate != self.prev_volume_step_rate {
            changes.volume_step_rate = true;
            self.prev_volume_step_rate = self.volume_step_rate;
        }

        changes
    }

    pub fn need_update_geometry(&self) -> bool {
        self.need_update_uvs || self.need_update_attribute || self.need_update_displacement
    }

    /// The part of `ShaderManager::device_update_pre` for one shader: simplifies the graph and finds out what is in it.
    /// Returns whether the shader had a volume before.
    fn finalize_graph(&mut self, scene: &dyn GraphScene) -> bool {
        let graph = self.graph.as_mut().expect("a shader with a graph");
        if !graph.finalized {
            self.given_graph = Some(Box::new(graph.clone()));
        }
        let output = graph.output_node();
        self.has_bump_from_displacement = self.displacement_method != DISPLACE_TRUE
            && output.is_linked("Surface")
            && output.is_linked("Displacement");
        self.has_bssrdf_bump = self.has_bump_from_displacement;

        graph.finalize(
            scene,
            self.has_bump_from_displacement,
            self.displacement_method == DISPLACE_BOTH,
        );

        let output = graph.output_node();
        self.has_surface = output.is_linked("Surface");
        self.has_surface_transparent = false;
        self.has_surface_raytrace = false;
        self.has_surface_bssrdf = false;
        self.has_surface_spatial_varying = false;

        /* Detect volume changes after finalize, which may remove the volume output. */
        let prev_has_volume = self.has_volume;
        self.has_volume = output.is_linked("Volume");

        self.has_volume_spatial_varying = false;
        self.has_volume_attribute_dependency = false;
        self.has_displacement = output.is_linked("Displacement");
        self.has_bump_from_surface = false;
        self.has_dispersion = false;

        /* Determine both properties. */
        let has = |special_type| {
            graph
                .nodes()
                .any(|node| node.special_type() == special_type)
        };
        /* TODO: check if the light path node is linked to the volume output. */
        self.has_light_path_node = has(ShaderNodeSpecialType::LightPath);
        self.has_aov_output_node = has(ShaderNodeSpecialType::OutputAov);
        self.has_time_dependency = has(ShaderNodeSpecialType::SceneTime);

        prev_has_volume
    }

    /// What the kernel gets, after compiling: one element of the array `shaders`.
    pub fn kernel_shader(&self) -> KernelShader {
        let mut flag = match self.emission_sampling {
            EMISSION_SAMPLING_FRONT => SD_MIS_FRONT,
            EMISSION_SAMPLING_BACK => SD_MIS_BACK,
            EMISSION_SAMPLING_FRONT_BACK => SD_MIS_FRONT | SD_MIS_BACK,
            _ => 0,
        };
        let mut set = |condition: bool, value: ShaderDataFlag| {
            if condition {
                flag |= value;
            }
        };

        set(!is_zero(self.emission_estimate), SD_HAS_EMISSION);
        set(
            self.has_surface_transparent && self.use_transparent_shadow,
            SD_HAS_TRANSPARENT_SHADOW,
        );
        set(self.has_surface_raytrace, SD_HAS_RAYTRACE);
        /* TODO: this could check more fine grained, to skip useless volumes enclosed inside an
         * opaque bsdf. */
        set(self.has_volume, SD_HAS_VOLUME | SD_HAS_TRANSPARENT_SHADOW);
        /* in this case we can assume transparent surface */
        set(
            self.has_volume_connected && !self.has_surface,
            SD_HAS_ONLY_VOLUME,
        );
        set(
            self.has_volume && self.has_volume_spatial_varying,
            SD_HETEROGENEOUS_VOLUME,
        );
        set(
            self.has_volume_attribute_dependency,
            SD_NEED_VOLUME_ATTRIBUTES,
        );
        set(self.has_bssrdf_bump, SD_HAS_BSSRDF_BUMP);
        set(
            self.volume_sampling_method == VOLUME_SAMPLING_EQUIANGULAR,
            SD_VOLUME_EQUIANGULAR,
        );
        set(
            self.volume_sampling_method == VOLUME_SAMPLING_MULTIPLE_IMPORTANCE,
            SD_VOLUME_MIS,
        );
        set(
            self.volume_interpolation_method == VOLUME_INTERPOLATION_CUBIC,
            SD_VOLUME_CUBIC,
        );
        set(
            self.has_bump_from_displacement,
            SD_HAS_BUMP_FROM_DISPLACEMENT,
        );
        set(self.has_bump_from_surface, SD_HAS_BUMP_FROM_SURFACE);
        set(
            self.displacement_method != DISPLACE_BUMP,
            SD_HAS_DISPLACEMENT,
        );
        set(self.use_bump_map_correction, SD_USE_BUMP_MAP_CORRECTION);

        /* constant emission check */
        set(self.emission_is_constant, SD_HAS_CONSTANT_EMISSION);

        set(self.has_light_path_node, SD_HAS_LIGHT_PATH_NODE);
        set(self.has_dispersion, SD_REQUIRES_WAVELENGTH);

        /* regular shader */
        KernelShader {
            flags: flag as i32,
            pass_id: self.pass_id,
            constant_emission: [
                self.emission_estimate.x,
                self.emission_estimate.y,
                self.emission_estimate.z,
            ],
            cryptomatte_id: util_hash_to_float(util_murmur_hash3(self.node.name.as_bytes(), 0)),
            ..Default::default()
        }
    }
}

/// The shaders that every scene has besides its own, in this order (`ShaderManager::add_default`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultShader {
    Surface,
    Volume,
    Light,
    Background,
    Empty,
    Gsplat,
}

impl DefaultShader {
    pub const ALL: [DefaultShader; 6] = [
        DefaultShader::Surface,
        DefaultShader::Volume,
        DefaultShader::Light,
        DefaultShader::Background,
        DefaultShader::Empty,
        DefaultShader::Gsplat,
    ];

    /// Makes the shader. All but the one for volumes count as used from the beginning (`reference_count` 1).
    pub fn create(self) -> Shader {
        let mut graph = ShaderGraph::new();
        let output = |graph: &ShaderGraph, name| graph.input(ShaderGraph::OUTPUT, name);
        let name = match self {
            DefaultShader::Surface => {
                let bsdf = graph.create_node(PrincipledBsdfNode::default());
                graph.connect(graph.output(bsdf, "BSDF"), output(&graph, "Surface"));
                "default_surface"
            }
            DefaultShader::Volume => {
                let principled = graph.create_node(PrincipledVolumeNode::new());
                graph.connect(graph.output(principled, "Volume"), output(&graph, "Volume"));
                "default_volume"
            }
            DefaultShader::Light => {
                let emission = graph.create_node(EmissionNode {
                    color: make_float3(0.8, 0.8, 0.8),
                    strength: 0.0,
                    ..Default::default()
                });
                graph.connect(
                    graph.output(emission, "Emission"),
                    output(&graph, "Surface"),
                );
                "default_light"
            }
            DefaultShader::Background => "default_background",
            DefaultShader::Empty => "default_empty",
            DefaultShader::Gsplat => {
                let attribute = graph.create_node(AttributeNode {
                    attribute: "radiance".into(),
                    ..Default::default()
                });
                let emission = graph.create_node(EmissionNode {
                    strength: 1.0,
                    ..Default::default()
                });
                graph.connect(
                    graph.output(attribute, "Color"),
                    graph.input(emission, "Color"),
                );
                graph.connect(
                    graph.output(emission, "Emission"),
                    output(&graph, "Surface"),
                );
                "default_gsplat"
            }
        };
        let mut shader = Shader::named(name);
        shader.set_graph(graph);
        shader.node.ref_count = (self != DefaultShader::Volume) as i32;
        shader.tag_update();
        shader
    }
}

/// Shader Manager
///
/// Compiles the shaders and holds what they have in common: numbers of attributes, colour space, tables.
pub struct ShaderManager {
    /// `need_update`
    pub need_update: bool,
    unique_attribute_id: HashMap<UString, u64>,

    pub xyz_to_r: Float3,
    pub xyz_to_g: Float3,
    pub xyz_to_b: Float3,
    pub rgb_to_y: Float3,
    pub white_xyz: Float3,
    pub rec709_to_r: Float3,
    pub rec709_to_g: Float3,
    pub rec709_to_b: Float3,
    /// `scene_linear_interop_id == "lin_rec709_scene"`
    pub is_rec709: bool,
    /// For `KernelTables::thin_film_table`.
    pub thin_film_table: Vec<f32>,
}

impl Default for ShaderManager {
    /// The working space is linear Rec.709, as without a colour configuration.
    fn default() -> Self {
        ShaderManager::new(get_xyz_to_rec709(), true)
    }
}

/// `ColorSpaceManager::get_xyz_to_rec709`
pub fn get_xyz_to_rec709() -> Transform {
    /* Default to ITU-BT.709 in case no appropriate transform found.
     * Note XYZ here is defined as having a D65 white point.
     *
     * Dumped from OpenColorIO so it matches those transforms exactly, same as
     * XYZ_TO_REC709 in Blender. */
    make_transform(
        3.2409699, -1.5373832, -0.4986108, 0.0, -0.9692436, 1.8759675, 0.0415551, 0.0, 0.0556301,
        -0.2039770, 1.0569715, 0.0,
    )
}

impl ShaderManager {
    /// `xyz_to_rgb`: from XYZ to the colour space the renderer works in. `is_rec709`: that is linear Rec.709.
    pub fn new(xyz_to_rgb: Transform, is_rec709: bool) -> Self {
        let xyz = |v: Float4| make_float3(v.x, v.y, v.z);

        /* init_xyz_transforms */
        let rec709_to_rgb = if is_rec709 {
            transform_identity()
        } else {
            xyz_to_rgb * transform_inverse(get_xyz_to_rec709())
        };
        let rgb_to_xyz = transform_inverse(xyz_to_rgb);

        ShaderManager {
            need_update: true,
            unique_attribute_id: HashMap::new(),
            xyz_to_r: xyz(xyz_to_rgb.x),
            xyz_to_g: xyz(xyz_to_rgb.y),
            xyz_to_b: xyz(xyz_to_rgb.z),
            rgb_to_y: xyz(rgb_to_xyz.y),
            white_xyz: transform_direction(&rgb_to_xyz, one_float3()),
            rec709_to_r: xyz(rec709_to_rgb.x),
            rec709_to_g: xyz(rec709_to_rgb.y),
            rec709_to_b: xyz(rec709_to_rgb.z),
            is_rec709,
            thin_film_table: compute_thin_film_table(&xyz_to_rgb),
        }
    }

    /// get globally unique id for a type of attribute
    pub fn get_attribute_id_name(&mut self, name: &UString) -> u64 {
        /* get a unique id for each name, for SVM attribute lookup */
        let next = ATTR_STD_NUM as u64 + self.unique_attribute_id.len() as u64;
        *self.unique_attribute_id.entry(name.clone()).or_insert(next)
    }

    pub fn get_attribute_id(std: AttributeStandard) -> u64 {
        std as u64
    }

    /// get shader id for mesh faces
    pub fn get_shader_id(shader: &Shader, smooth: bool) -> u32 {
        /* get a shader id to pass to the kernel */
        let mut id = shader.id;

        /* smooth flag */
        if smooth {
            id |= SHADER_SMOOTH_NORMAL as u32;
        }

        /* default flags */
        id | SHADER_CAST_SHADOW as u32
    }

    /// This optimizes the shader graphs, but does not update anything for the kernel yet. After this we'll know the kernel
    /// features actually used. The shaders are numbered in the order they come in.
    pub fn device_update_pre<'a>(
        &self,
        shaders: impl IntoIterator<Item = &'a mut Shader>,
        get_aov_offset: &dyn Fn(&str) -> Option<(i32, bool)>,
    ) -> VolumeChanges {
        let scene = ManagerScene {
            manager: self,
            get_aov_offset,
        };
        let mut changes = VolumeChanges::default();
        for (id, shader) in shaders.into_iter().enumerate() {
            shader.id = id as u32;
            if crate::graph::Node::is_modified(shader) {
                let prev_has_volume = shader.finalize_graph(&scene);
                changes.has_volume_changed |= shader.has_volume != prev_has_volume;
                if shader.has_volume || prev_has_volume {
                    changes.shaders.push(shader.id);
                }
            }
            changes.has_volumes |= shader.is_used() && shader.has_volume;
        }
        changes
    }

    /// Compiles one shader. `background`: it is the shader of the background.
    pub fn compile(
        &mut self,
        shader: &mut Shader,
        background: bool,
        scene: &mut dyn ShaderScene,
        svm_usage: &mut SVMUsage,
    ) -> (Vec<i32>, Summary) {
        svm::compile(shader, background, scene, self, svm_usage)
    }

    /// The colour space, for the kernel. The part of `ShaderManager::device_update_common` about the film.
    pub fn update_film(&self, kfilm: &mut KernelFilm) {
        /* color space, needs to be here because e.g. displacement shaders could depend on it */
        kfilm.xyz_to_r = make_float4_3(self.xyz_to_r, 1.0);
        kfilm.xyz_to_g = make_float4_3(self.xyz_to_g, 1.0);
        kfilm.xyz_to_b = make_float4_3(self.xyz_to_b, 1.0);
        kfilm.rgb_to_y = make_float4_3(self.rgb_to_y, 1.0);
        kfilm.white_xyz = make_float4_3(self.white_xyz, 1.0);
        kfilm.rec709_to_r = make_float4_3(self.rec709_to_r, 1.0);
        kfilm.rec709_to_g = make_float4_3(self.rec709_to_g, 1.0);
        kfilm.rec709_to_b = make_float4_3(self.rec709_to_b, 1.0);
        kfilm.is_rec709 = self.is_rec709 as _;
    }

    fn get_graph_kernel_features(graph: &ShaderGraph) -> u64 {
        let mut kernel_features = 0;

        for node in graph.nodes() {
            kernel_features |= node.class.get_feature(node);
            if node.special_type() == ShaderNodeSpecialType::Closure
                && CLOSURE_IS_VOLUME(node.class.get_closure_type())
            {
                kernel_features |= KERNEL_FEATURE_NODE_VOLUME;
            }
            if node.class.has_surface_bssrdf(node) {
                kernel_features |= KERNEL_FEATURE_SUBSURFACE;
            }
            if node.class.has_surface_transparent(node) {
                kernel_features |= KERNEL_FEATURE_TRANSPARENT;
            }
        }

        kernel_features
    }

    /// Selective nodes compilation.
    pub fn get_kernel_features<'a>(shaders: impl IntoIterator<Item = &'a Shader>) -> u64 {
        let mut kernel_features = KERNEL_FEATURE_NODE_BSDF | KERNEL_FEATURE_NODE_EMISSION;
        for shader in shaders {
            if !shader.is_used() {
                continue;
            }

            /* Gather requested features from all the nodes from the graph nodes. */
            kernel_features |= Self::get_graph_kernel_features(shader.graph());
            if shader.graph().output_node().is_linked("Displacement") {
                kernel_features |= KERNEL_FEATURE_NODE_BUMP;
                if shader.displacement_method == DISPLACE_BOTH {
                    kernel_features |= KERNEL_FEATURE_NODE_BUMP_STATE;
                }
            }
            /* On top of volume nodes, also check if we need volume sampling because
             * e.g. an Emission node would slip through the KERNEL_FEATURE_NODE_VOLUME check */
            if shader.has_volume_connected {
                kernel_features |= KERNEL_FEATURE_VOLUME;
            }
        }

        kernel_features
    }

    pub fn linear_rgb_to_gray(&self, c: Float3) -> f32 {
        dot(c, self.rgb_to_y)
    }

    pub fn rec709_to_scene_linear(&self, c: Float3) -> Float3 {
        to_local(c, self.rec709_to_r, self.rec709_to_g, self.rec709_to_b)
    }

    pub fn get_cryptomatte_materials<'a>(shaders: impl IntoIterator<Item = &'a Shader>) -> String {
        let mut manifest = "{".to_string();
        let mut materials = BTreeSet::new();
        for shader in shaders {
            let name = &shader.node.name;
            if materials.insert(name.clone()) {
                let cryptomatte_id = util_murmur_hash3(name.as_bytes(), 0);
                write!(manifest, "\"{name}\":\"{cryptomatte_id:08x}\",").unwrap();
            }
        }
        manifest.pop();
        manifest.push('}');
        manifest
    }
}

/// What simplifying a graph needs, from the manager and the list of passes (`Film::get_aov_offset`).
pub struct ManagerScene<'a> {
    pub manager: &'a ShaderManager,
    pub get_aov_offset: &'a dyn Fn(&str) -> Option<(i32, bool)>,
}

impl GraphScene for ManagerScene<'_> {
    fn linear_rgb_to_gray(&self, c: Float3) -> f32 {
        self.manager.linear_rgb_to_gray(c)
    }
    fn rec709_to_scene_linear(&self, c: Float3) -> Float3 {
        self.manager.rec709_to_scene_linear(c)
    }
    fn get_aov_offset(&self, name: &str) -> Option<(i32, bool)> {
        (self.get_aov_offset)(name)
    }
}

/// `ShaderManager::compute_thin_film_table`
fn compute_thin_film_table(xyz_to_rgb: &Transform) -> Vec<f32> {
    /* Our implementation of Thin Film Fresnel is based on
     * "A Practical Extension to Microfacet Theory for the Modeling of Varying Iridescence"
     * by Laurent Belcour and Pascal Barla
     * (https://belcour.github.io/blog/research/publication/2017/05/01/brdf-thin-film.html).
     *
     * The idea there is that for a naive implementation of Thin Film interference, you'd compute
     * the reflectivity for a given wavelength using Airy summation, and then numerically integrate
     * the product of this reflectivity function and the Color Matching Functions of the colorspace
     * you're working in to obtain the RGB (or XYZ) values.
     * However, this integration would require too many evaluations to be practical.
     * Therefore, they reformulate the computation as a rapidly converging series involving the
     * Fourier transform of the CMFs.
     *
     * Specifically, we need to:
     * - Compute the RGB CMFs from the XYZ CMFs using the working color space's XYZ-to-RGB matrix
     * - Resample the RGB CMFs to be parametrized by frequency instead of wavelength as usual
     * - Compute the FFT of the CMFs
     * - Store the result as a LUT
     * - Look up the values for each channel at runtime based on the optical path difference and
     *   phase shift.
     *
     * Computing an FFT here would be annoying, so we'd like to precompute it, but we only know
     * the XYZ-to-RGB matrix at runtime. Luckily, both resampling and FFT are linear operations,
     * so we can precompute the FFT of the resampled XYZ CMFs and then multiply each entry with
     * the XYZ-to-RGB matrix to get the RGB LUT.
     *
     * That's what this function does: We load the precomputed values, convert to RGB, normalize
     * the result to make the DC term equal to 1, and then store that into the final table that's
     * used by the kernel.
     */
    let cmf = table_thin_film_cmf();
    assert!(cmf.len() == 6 * THIN_FILM_TABLE_SIZE);
    let mut thin_film_table = vec![0.0; 6 * THIN_FILM_TABLE_SIZE];

    let mut normalization = zero_float3();
    for (i, table_row) in cmf.chunks_exact(6).enumerate() {
        /* Load precomputed resampled Fourier-transformed XYZ CMFs. */
        let xyzReal = make_float3(table_row[0], table_row[1], table_row[2]);
        let xyzImag = make_float3(table_row[3], table_row[4], table_row[5]);

        /* Linearly combine precomputed data to produce the RGB equivalents. Works since both
         * resampling and Fourier transformation are linear operations. */
        let rgbReal = transform_direction(xyz_to_rgb, xyzReal);
        let rgbImag = transform_direction(xyz_to_rgb, xyzImag);

        /* We normalize all entries by the first element. Since that is the DC component, it normalizes
         * the CMF (in non-Fourier space) to an area of 1. */
        if i == 0 {
            normalization = 1.0 / rgbReal;
        }

        /* Store in lookup table. */
        thin_film_table[i] = rgbReal.x * normalization.x;
        thin_film_table[i + THIN_FILM_TABLE_SIZE] = rgbReal.y * normalization.y;
        thin_film_table[i + 2 * THIN_FILM_TABLE_SIZE] = rgbReal.z * normalization.z;
        thin_film_table[i + 3 * THIN_FILM_TABLE_SIZE] = rgbImag.x * normalization.x;
        thin_film_table[i + 4 * THIN_FILM_TABLE_SIZE] = rgbImag.y * normalization.y;
        thin_film_table[i + 5 * THIN_FILM_TABLE_SIZE] = rgbImag.z * normalization.z;
    }
    thin_film_table
}
