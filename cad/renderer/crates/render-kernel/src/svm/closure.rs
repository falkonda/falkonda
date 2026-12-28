/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/closure.h`.
//!
//! Hair closures are not ported. `support::unsupported` refuses scenes with them before the
//! render; the machine stops with a message if one is reached all the same.

use render_math::*;

use crate::closure::alloc::*;
use crate::closure::bsdf::*;
use crate::closure::bsdf_ashikhmin_shirley::*;
use crate::closure::bsdf_ashikhmin_velvet::*;
use crate::closure::bsdf_diffuse::*;
use crate::closure::bsdf_microfacet::*;
use crate::closure::bsdf_oren_nayar::*;
use crate::closure::bsdf_ray_portal::*;
use crate::closure::bsdf_sheen::*;
use crate::closure::bsdf_toon::*;
use crate::closure::bsdf_transparent::*;
use crate::closure::bsdf_util::*;
use crate::closure::bssrdf::*;
use crate::closure::emissive::*;
use crate::closure::openpbr_util::*;
use crate::closure::volume::*;
use crate::closure::volume_draine::*;
use crate::closure::volume_fournier_forand::*;
use crate::closure::volume_henyey_greenstein::*;
use crate::closure::volume_rayleigh::*;
use crate::closure::volume_util::*;
use crate::constants::CLOSURE_EPS;
use crate::features::*;
use crate::geom::attribute::*;
use crate::geom::object::*;
use crate::geom::primitive::*;
use crate::globals::KernelGlobals;
use crate::svm::math_util::svm_math_blackbody_color_rec709;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::types::*;
use crate::util::colorspace::*;

/* Closure Nodes */

pub fn words<T>() -> i32 {
    (size_of::<T>() / size_of::<u32>()) as i32
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_closure_bsdf_skip(offset: i32, type_: ClosureType) -> i32 {
    offset
        + match type_ {
            CLOSURE_BSDF_PRINCIPLED_ID => words::<SVMNodePrincipledBsdfData>(),
            CLOSURE_BSDF_HAIR_CHIANG_ID | CLOSURE_BSDF_HAIR_HUANG_ID => words::<SVMNodePrincipledHairBsdfData>(),
            CLOSURE_BSDF_PHYSICAL_CONDUCTOR | CLOSURE_BSDF_F82_CONDUCTOR => words::<SVMNodeMetallicBsdfData>(),
            CLOSURE_BSDF_DIFFUSE_ID | CLOSURE_BSDF_OREN_NAYAR_ID | CLOSURE_BSDF_BURLEY_ID => {
                words::<SVMNodeDiffuseBsdfData>()
            }
            CLOSURE_BSDF_SHEEN_ID
            | CLOSURE_BSDF_ASHIKHMIN_VELVET_ID
            | CLOSURE_BSDF_TRANSLUCENT_ID
            | CLOSURE_BSDF_TRANSPARENT_ID => words::<SVMNodeSimpleBsdfData>(),
            CLOSURE_BSDF_RAY_PORTAL_ID => words::<SVMNodeRayPortalBsdfData>(),
            CLOSURE_BSDF_MICROFACET_GGX_ID
            | CLOSURE_BSDF_MICROFACET_BECKMANN_ID
            | CLOSURE_BSDF_ASHIKHMIN_SHIRLEY_ID
            | CLOSURE_BSDF_MICROFACET_MULTI_GGX_ID => words::<SVMNodeGlossyBsdfData>(),
            CLOSURE_BSDF_MICROFACET_GGX_REFRACTION_ID | CLOSURE_BSDF_MICROFACET_BECKMANN_REFRACTION_ID => {
                words::<SVMNodeRefractionBsdfData>()
            }
            CLOSURE_BSDF_MICROFACET_GGX_GLASS_ID
            | CLOSURE_BSDF_MICROFACET_BECKMANN_GLASS_ID
            | CLOSURE_BSDF_MICROFACET_MULTI_GGX_GLASS_ID => words::<SVMNodeGlassBsdfData>(),
            CLOSURE_BSDF_GLOSSY_TOON_ID | CLOSURE_BSDF_DIFFUSE_TOON_ID => words::<SVMNodeToonBsdfData>(),
            CLOSURE_BSDF_HAIR_REFLECTION_ID | CLOSURE_BSDF_HAIR_TRANSMISSION_ID => words::<SVMNodeHairBsdfData>(),
            CLOSURE_BSSRDF_BURLEY_ID
            | CLOSURE_BSSRDF_RANDOM_WALK_ID
            | CLOSURE_BSSRDF_RANDOM_WALK_LEGACY_ID
            | CLOSURE_BSSRDF_RANDOM_WALK_SKIN_ID => words::<SVMNodeBssrdfData>(),
            CLOSURE_BSDF_OPEN_PBR_ID => words::<SVMNodeOpenPBRBsdfData>(),
            _ => words::<SVMNodeSimpleBsdfData>(),
        }
}

/* Compute emission attenuated by coat and sheen for Principled BSDF, and return the weight of the
 * layers after emission. */
#[allow(clippy::too_many_arguments)]
fn principled_bsdf_emission(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &SVMStack,
    data: &SVMNodePrincipledBsdfData,
    N: Float3,
    ray_visibility: PathRayVisibility,
    path_flag: u32,
    mix_weight: f32,
) -> Spectrum {
    /* We're ignoring closure_weight here since it's always 1 for the Principled BSDF, so there's no
     * point in setting it. */
    let mut weight = make_spectrum(mix_weight);

    /* Before any actual shader components, apply transparency. */
    let alpha = saturatef(stack_load(stack, data.alpha));
    if alpha < 1.0 {
        bsdf_transparent_setup(sd, weight * (1.0 - alpha), path_flag);
        weight *= alpha;
    }

    /* First layer: Sheen */
    let coat_weight = fmaxf(stack_load(stack, data.coat_weight), 0.0);
    let sheen_weight = fmaxf(stack_load(stack, data.sheen_weight), 0.0);
    if sheen_weight > CLOSURE_WEIGHT_CUTOFF {
        let sheen_tint = rgb_to_spectrum(max(stack_load::<Float3, _>(stack, data.sheen_tint), zero_float3()));
        let sheen_roughness = saturatef(stack_load(stack, data.sheen_roughness));
        let coat_normal = safe_normalize_fallback(stack_load_float3_default(stack, data.coat_normal_offset, N), sd.N);

        let sheen_N = safe_normalize(mix(N, coat_normal, saturatef(coat_weight)));
        let closure_weight = sheen_weight * weight;
        let albedo = bsdf_sheen_setup(kg, sd, closure_weight, rgb_to_spectrum(sheen_tint), sheen_N, sheen_roughness);

        /* Attenuate lower layers */
        weight = closure_layering_weight(albedo, weight);
    }

    /* Second layer: Coat */
    if coat_weight > CLOSURE_WEIGHT_CUTOFF {
        let coat = Coat {
            tint: rgb_to_spectrum(max(stack_load::<Float3, _>(stack, data.coat_tint), zero_float3())),
            ior: fmaxf(stack_load(stack, data.coat_ior), 1.0),
            N: safe_normalize_fallback(stack_load_float3_default(stack, data.coat_normal_offset, N), sd.N),
            roughness: saturatef(stack_load(stack, data.coat_roughness)),
            weight: coat_weight,
            darkening: 0.0,
            T: zero_float3(),
            anisotropy: 0.0,
        };

        let albedo = bsdf_coat_setup(kg, sd, ray_visibility, &coat, weight);
        weight = closure_layering_weight(albedo, weight);
    }

    /* Emission (attenuated by sheen and coat) */
    let emission =
        rgb_to_spectrum(stack_load(stack, data.emission_color)) * stack_load::<f32, _>(stack, data.emission_strength);
    if !is_zero(emission) {
        emission_setup(sd, emission * weight);
    }

    weight
}

/* Compute emission attenuated by coat and sheen for OpenPBR BSDF, and return the weight of the
 * layers after emission. */
#[allow(clippy::too_many_arguments)]
fn openpbr_bsdf_emission(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &SVMStack,
    data: &SVMNodeOpenPBRBsdfData,
    coat: &Coat,
    N: Float3,
    ray_visibility: PathRayVisibility,
    path_flag: u32,
    mix_weight: f32,
) -> Spectrum {
    let mut weight = make_spectrum(mix_weight);

    /* Before any actual shader components, apply transparency. */
    let geometry_opacity = saturatef(stack_load(stack, data.geometry_opacity));
    if geometry_opacity < 1.0 {
        bsdf_transparent_setup(sd, weight * (1.0 - geometry_opacity), path_flag);
        weight *= geometry_opacity;
    }

    /* First layer: Fuzz */
    let fuzz_weight = saturatef(stack_load(stack, data.fuzz_weight));
    if fuzz_weight > CLOSURE_WEIGHT_CUTOFF {
        let fuzz_tint = rgb_to_spectrum(saturate(stack_load::<Float3, _>(stack, data.fuzz_color)));
        let fuzz_roughness = saturatef(stack_load(stack, data.fuzz_roughness));

        let fuzz_N = safe_normalize(mix(N, coat.N, coat.weight));
        let closure_weight = fuzz_weight * weight;
        let albedo = bsdf_sheen_setup(kg, sd, closure_weight, fuzz_tint, fuzz_N, fuzz_roughness);

        /* Attenuate lower layers */
        weight = closure_layering_weight(albedo, weight);
    }

    /* Second layer: Coat */
    if coat.weight > 0.0 {
        let albedo = bsdf_coat_setup(kg, sd, ray_visibility, coat, weight);
        /* Attenuate lower layers */
        weight = closure_layering_weight(albedo, weight);
    }

    /* Emission (attenuated by fuzz and coat) */
    let emission_luminance = fmaxf(stack_load(stack, data.emission_luminance), 0.0);
    let emission_color = max(stack_load::<Float3, _>(stack, data.emission_color), zero_float3());
    let emission = emission_color * emission_luminance;
    if !is_zero(emission) {
        emission_setup(sd, rgb_to_spectrum(emission) * weight);
    }

    weight
}

/// `stack_load_float3_default(stack, normal_offset, sd->N)`, made to a unit vector.
fn closure_normal(sd: &ShaderData, stack: &SVMStack, normal_offset: SVMStackOffset) -> Float3 {
    let N = stack_load_float3_default(stack, normal_offset, sd.N);
    safe_normalize_fallback(N, sd.N)
}

/// `reflective_caustics` and `refractive_caustics`: caustics are allowed, or the ray is not a diffuse one.
fn caustics(kg: &KernelGlobals, ray_visibility: PathRayVisibility) -> (bool, bool) {
    let not_diffuse = (ray_visibility & PATH_RAY_VISIBILITY_DIFFUSE) == 0;
    (
        kg.data.integrator.caustics_reflective != 0 || not_diffuse,
        kg.data.integrator.caustics_refractive != 0 || not_diffuse,
    )
}

/// The parameters of a microfacet closure before its setup function fills in the rest. The Beckmann ones leave
/// `energy_scale` unset in the original, nothing reads it there.
fn microfacet(alpha_x: f32, alpha_y: f32, ior: f32, T: Float3) -> MicrofacetBsdf {
    MicrofacetBsdf {
        alpha_x,
        alpha_y,
        ior,
        energy_scale: 0.0,
        fresnel_type: MicrofacetFresnel::NONE,
        fresnel: FRESNEL_NONE,
        T,
    }
}

#[allow(clippy::too_many_arguments)]
fn svm_node_closure_principled(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &SVMStack,
    data: &SVMNodePrincipledBsdfData,
    ray_visibility: PathRayVisibility,
    path_flag: u32,
    mix_weight: f32,
) {
    let black = zero_spectrum();
    let white = one_spectrum();

    let N = closure_normal(sd, stack, data.normal_offset);

    let mut weight = principled_bsdf_emission(kg, sd, stack, data, N, ray_visibility, path_flag, mix_weight);

    let base_color = rgb_to_spectrum(max(stack_load::<Float3, _>(stack, data.base_color), zero_float3()));
    let clamped_base_color = min(base_color, white);
    let ior = fmaxf(stack_load(stack, data.ior), 1e-5);
    let roughness = saturatef(stack_load(stack, data.roughness));
    let valid_reflection_N = maybe_ensure_valid_specular_reflection(sd, N);

    let anisotropic = saturatef(stack_load(stack, data.anisotropic));
    let distribution = data.distribution;
    let specular_tint = rgb_to_spectrum(max(stack_load::<Float3, _>(stack, data.specular_tint), zero_float3()));

    let thinfilm = FresnelThinFilm {
        thickness: stack_load(stack, data.thin_film_thickness),
        ior: fmaxf(stack_load(stack, data.thin_film_ior), 1e-5),
        weight: 1.0,
    };

    let mut alpha_x = sqr(roughness);
    let mut alpha_y = sqr(roughness);
    let mut T = zero_float3();
    if anisotropic > 0.0 && stack_valid(data.tangent_offset) {
        T = stack_load_float3(stack, data.tangent_offset);
        let aspect = sqrtf(1.0 - anisotropic * 0.9);
        alpha_x /= aspect;
        alpha_y *= aspect;
        let anisotropic_rotation: f32 = stack_load(stack, data.anisotropic_rotation);
        if anisotropic_rotation != 0.0 {
            T = rotate_around_axis(T, N, anisotropic_rotation * M_2PI_F);
        }
    }

    let (reflective_caustics, refractive_caustics) = caustics(kg, ray_visibility);
    let is_multiggx = distribution == CLOSURE_BSDF_MICROFACET_MULTI_GGX_GLASS_ID;
    let wi = sd.wi;

    /* Metallic component */
    let metallic = saturatef(stack_load(stack, data.metallic));
    if metallic > CLOSURE_WEIGHT_CUTOFF {
        if reflective_caustics
            && let Some(bsdf) = bsdf_alloc(sd, metallic * weight)
            && let Some(fresnel) = closure_alloc_extra(sd)
        {
            let sc = &mut sd.closure[bsdf];
            sc.N = valid_reflection_N;
            sc.set(&microfacet(alpha_x, alpha_y, 1.0, T));

            let f82 = min(specular_tint, white);
            let film = FresnelF82Tint { f0: clamped_base_color, thin_film: thinfilm, b: black };

            /* setup bsdf */
            sd.runtime_flag |= bsdf_microfacet_ggx_setup(sc);
            bsdf_microfacet_setup_fresnel_f82_tint(kg, sd, bsdf, wi, fresnel, &film, f82, is_multiggx);
        }

        /* Attenuate other components */
        weight *= 1.0 - metallic;
    }

    let thin_wall = stack_load::<i32, _>(stack, data.thin_wall) != 0;

    /* Transmission component */
    let transmission_weight = saturatef(stack_load(stack, data.transmission_weight));
    if transmission_weight > CLOSURE_WEIGHT_CUTOFF {
        if reflective_caustics || refractive_caustics {
            if thin_wall {
                bsdf_thin_glass_setup(
                    kg,
                    sd,
                    reflective_caustics,
                    refractive_caustics,
                    MicrofacetFresnel::GENERALIZED_SCHLICK,
                    FresnelCoeff { reflectance: specular_tint, transmittance: clamped_base_color },
                    transmission_weight * weight,
                    valid_reflection_N,
                    sqr(roughness),
                    ior,
                    thinfilm,
                    ray_visibility,
                    path_flag,
                );
            } else if let Some(bsdf) = bsdf_alloc(sd, transmission_weight * weight)
                && let Some(fresnel) = closure_alloc_extra(sd)
            {
                let backfacing = (sd.runtime_flag & SR_BACKFACING) != 0;

                let dispersion_scale = saturatef(stack_load(stack, data.transmission_dispersion_scale));
                let abbe_number = fmaxf(stack_load(stack, data.transmission_dispersion_abbe_number), CLOSURE_EPS);
                let inv_abbe = dispersion_scale / abbe_number;
                let bsdf_ior = bsdf_glass_ior(sd, if backfacing { 1.0 / ior } else { ior }, inv_abbe);

                let sc = &mut sd.closure[bsdf];
                sc.N = valid_reflection_N;
                sc.set(&microfacet(alpha_x, alpha_y, bsdf_ior, T));

                let mut schlick = generalized_schlick_setup(
                    ior,
                    reflective_caustics,
                    refractive_caustics,
                    specular_tint,
                    sqrt(clamped_base_color),
                    thinfilm,
                );
                if backfacing {
                    adjust_thin_film_ior_at_backface(&mut schlick.thin_film.ior, bsdf_ior);
                }

                /* setup bsdf */
                sd.runtime_flag |= bsdf_microfacet_ggx_glass_setup(sc);
                bsdf_microfacet_setup_fresnel_generalized_schlick(kg, sd, bsdf, wi, fresnel, &schlick, is_multiggx);
            }
        }

        /* Attenuate other components */
        weight *= 1.0 - transmission_weight;
    }

    /* Apply IOR adjustment */
    let specular_ior_level = max(stack_load::<f32, _>(stack, data.specular_ior_level), 0.0);
    let mut eta = ior;
    let mut f0 = F0_from_ior(eta);
    if specular_ior_level != 0.5 {
        f0 *= 2.0 * specular_ior_level;
        eta = ior_from_F0(f0);
        if ior < 1.0 {
            eta = 1.0 / eta;
        }
    }

    /* Specular component */
    if reflective_caustics
        && (eta != 1.0 || thinfilm.valid())
        && let Some(bsdf) = bsdf_alloc(sd, weight)
        && let Some(fresnel) = closure_alloc_extra(sd)
    {
        let sc = &mut sd.closure[bsdf];
        sc.N = valid_reflection_N;
        sc.set(&microfacet(alpha_x, alpha_y, eta, T));

        let schlick = FresnelGeneralizedSchlick {
            f0: f0 * specular_tint,
            f90: white,
            exponent: -eta,
            tint: FresnelCoeff { reflectance: white, transmittance: black },
            thin_film: thinfilm,
        };

        /* setup bsdf */
        sd.runtime_flag |= bsdf_microfacet_ggx_setup(sc);
        bsdf_microfacet_setup_fresnel_generalized_schlick(kg, sd, bsdf, wi, fresnel, &schlick, is_multiggx);

        /* Attenuate lower layers */
        let albedo = closure_layer_albedo(kg, sd, &sd.closure[bsdf]);
        weight = closure_layering_weight(albedo, weight);
    }

    /* Diffuse/Subsurface component */
    let subsurface_weight = saturatef(stack_load(stack, data.subsurface_weight));
    if subsurface_weight > CLOSURE_WEIGHT_CUTOFF {
        let anisotropy: f32 = stack_load(stack, data.subsurface_anisotropy);
        let closure_weight = clamped_base_color * subsurface_weight * weight;
        if thin_wall {
            let diffuse_roughness = saturatef(stack_load(stack, data.diffuse_roughness));
            bsdf_thin_subsurface_setup(sd, N, closure_weight, anisotropy, diffuse_roughness, clamped_base_color);
        } else {
            let subsurface_method = data.subsurface_method;
            if let Some(bssrdf) = bssrdf_alloc(sd, closure_weight) {
                let subsurface_radius: Float3 = stack_load(stack, data.subsurface_radius);
                let subsurface_scale: f32 = stack_load(stack, data.subsurface_scale);

                let mut params = Bssrdf {
                    radius: rgb_to_spectrum(max(subsurface_radius * subsurface_scale, zero_float3())),
                    albedo: clamped_base_color,
                    alpha: sqr(roughness),
                    /* IOR is clamped to [1.01..3.8] inside bssrdf_setup */
                    ior: eta,
                    /* Anisotropy is clamped to a valid range inside bssrdf_setup. */
                    anisotropy,
                };
                if subsurface_method == CLOSURE_BSSRDF_RANDOM_WALK_SKIN_ID {
                    params.ior = stack_load(stack, data.subsurface_ior);
                }

                sd.closure[bssrdf].N = maybe_ensure_valid_specular_reflection(sd, N);
                sd.closure[bssrdf].set(&params);

                /* setup bsdf */
                sd.runtime_flag |= bssrdf_setup(sd, bssrdf, path_flag, subsurface_method);
            }
        }
    }

    let diffuse_roughness = saturatef(stack_load(stack, data.diffuse_roughness));
    let diffuse_weight = base_color * (1.0 - subsurface_weight) * weight;
    if diffuse_roughness_is_almost_zero(diffuse_roughness) {
        bsdf_diffuse_setup(sd, N, diffuse_weight);
    } else {
        bsdf_oren_nayar_setup(sd, N, diffuse_weight, diffuse_roughness, base_color);
    }
}

#[allow(clippy::too_many_arguments)]
fn svm_node_closure_openpbr(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &SVMStack,
    data: &SVMNodeOpenPBRBsdfData,
    ray_visibility: PathRayVisibility,
    path_flag: u32,
    mix_weight: f32,
) {
    let black = zero_spectrum();
    let white = one_spectrum();

    let N = openpbr_geometry_normal(sd, data, stack);
    let coat = openpbr_coat(data, stack, N);

    let mut weight = openpbr_bsdf_emission(kg, sd, stack, data, &coat, N, ray_visibility, path_flag, mix_weight);

    let is_multiggx = true;
    let thin_film = openpbr_thinfilm(data, stack);
    let thin_wall = stack_load::<i32, _>(stack, data.geometry_thin_walled) != 0;

    let base = openpbr_base(data, stack);
    let transmission = openpbr_transmission(data, stack);
    let specular = openpbr_specular(data, stack, &coat);
    let subsurface = openpbr_subsurface(data, stack);

    let wi = sd.wi;
    weight *= openpbr_coat_darkening(data, stack, N, wi, &base, &coat, &transmission, &specular, &subsurface);

    let mut geometry_tangent = zero_float3();
    let specular_alpha = openpbr_specular_roughness(data, stack, &mut geometry_tangent, specular.roughness, &coat);

    let valid_reflection_N = maybe_ensure_valid_specular_reflection(sd, N);

    let (reflective_caustics, refractive_caustics) = caustics(kg, ray_visibility);

    /* Metallic component */
    if base.metalness > 0.0 {
        /* NOTE: OpenPBR v1.1 mentioned that specular_weight can go above 1 for modulating the
         * IOR, but it was not clear enough about the metal case. v1.2 explicitly said that this
         * also applies to metal, but it's not very practical, so just clamp for now. */
        if reflective_caustics
            && let Some(bsdf) = bsdf_alloc(sd, min(specular.weight, 1.0) * base.metalness * weight)
            && let Some(fresnel) = closure_alloc_extra(sd)
        {
            let sc = &mut sd.closure[bsdf];
            sc.N = valid_reflection_N;
            sc.set(&microfacet(specular_alpha.x, specular_alpha.y, 1.0, geometry_tangent));

            let f82 = min(specular.color, white);
            let film = FresnelF82Tint { f0: rgb_to_spectrum(base.color), thin_film, b: black };

            /* setup bsdf */
            sd.runtime_flag |= bsdf_microfacet_ggx_setup(sc);
            bsdf_microfacet_setup_fresnel_f82_tint(kg, sd, bsdf, wi, fresnel, &film, f82, is_multiggx);
        }

        /* Attenuate other components */
        weight *= 1.0 - base.metalness;
    }

    /* Translucent Component*/
    if transmission.weight > 0.0 {
        if reflective_caustics || refractive_caustics {
            let transmission_color = saturate(stack_load::<Float3, _>(stack, data.transmission_color));
            if thin_wall {
                bsdf_thin_glass_setup(
                    kg,
                    sd,
                    reflective_caustics,
                    refractive_caustics,
                    MicrofacetFresnel::DIELECTRIC_TINT,
                    FresnelCoeff { reflectance: specular.color, transmittance: transmission_color },
                    transmission.weight * weight,
                    valid_reflection_N,
                    sqr(specular.roughness),
                    specular.ior,
                    thin_film,
                    ray_visibility,
                    path_flag,
                );
            } else if let Some(bsdf) = bsdf_alloc(sd, weight * transmission.weight) {
                let backfacing = (sd.runtime_flag & SR_BACKFACING) != 0;
                let glass_ior = if backfacing { 1.0 / specular.ior } else { specular.ior };

                let dispersion_scale = saturatef(stack_load(stack, data.transmission_dispersion_scale));
                let abbe_number = fmaxf(stack_load(stack, data.transmission_dispersion_abbe_number), CLOSURE_EPS);
                let inv_abbe = dispersion_scale / abbe_number;
                let bsdf_ior = bsdf_glass_ior(sd, glass_ior, inv_abbe);

                let sc = &mut sd.closure[bsdf];
                sc.N = valid_reflection_N;
                sc.set(&microfacet(specular_alpha.x, specular_alpha.y, bsdf_ior, geometry_tangent));

                let specular_tint = if backfacing { white } else { specular.color };

                if let Some(fresnel) = closure_alloc_extra(sd) {
                    let mut tint = FresnelDielectricTint {
                        thin_film,
                        tint: FresnelCoeff { reflectance: specular_tint, transmittance: transmission_color },
                    };
                    if backfacing {
                        adjust_thin_film_ior_at_backface(&mut tint.thin_film.ior, glass_ior);
                    }
                    bsdf_dielectric_tint_setup(
                        kg,
                        sd,
                        bsdf,
                        fresnel,
                        &tint,
                        reflective_caustics,
                        refractive_caustics,
                        false,
                        true,
                    );
                }
            }
        }

        /* Attenuate other components */
        weight *= 1.0 - transmission.weight;
    }

    /* Specular Component */
    if reflective_caustics
        && (specular.ior != 1.0 || thin_film.valid())
        && let Some(bsdf) = bsdf_alloc(sd, weight)
        && let Some(fresnel) = closure_alloc_extra(sd)
    {
        let sc = &mut sd.closure[bsdf];
        sc.N = valid_reflection_N;
        sc.set(&microfacet(specular_alpha.x, specular_alpha.y, specular.ior, geometry_tangent));

        let tint = FresnelDielectricTint {
            thin_film,
            tint: FresnelCoeff { reflectance: specular.color, transmittance: black },
        };
        bsdf_dielectric_tint_setup(kg, sd, bsdf, fresnel, &tint, reflective_caustics, refractive_caustics, false, true);

        /* Attenuate lower layers */
        let albedo = closure_layer_albedo(kg, sd, &sd.closure[bsdf]);
        weight = closure_layering_weight(albedo, weight);
    }

    /* Subsurface Scattering Component */
    if subsurface.weight > 0.0 {
        let closure_weight = subsurface.weight * subsurface.color * weight;
        if thin_wall {
            bsdf_thin_subsurface_setup(sd, N, closure_weight, subsurface.anisotropy, base.roughness, subsurface.color);
        } else {
            let subsurface_method = CLOSURE_BSSRDF_RANDOM_WALK_ID;
            if let Some(bssrdf) = bssrdf_alloc(sd, closure_weight) {
                sd.closure[bssrdf].N = maybe_ensure_valid_specular_reflection(sd, N);
                sd.closure[bssrdf].set(&Bssrdf {
                    radius: subsurface.radius,
                    albedo: subsurface.color,
                    /* TODO (OpenPBR): We need to double check with the OpenPBR community
                     * how the BSSRDF slab is defined exactly. E.g., MaterialX defines it as a
                     * Lambertian transmissive surface with an interior volume. */
                    alpha: 1.0, // To match with the OSL code path
                    ior: 1.4,   // To match with the OSL code path
                    anisotropy: subsurface.anisotropy,
                });

                /* setup bsdf */
                sd.runtime_flag |= bssrdf_setup(sd, bssrdf, path_flag, subsurface_method);
            }
        }
    }

    if base.weight > 0.0 {
        /* Diffuse Component*/
        let base_spectrum_color = rgb_to_spectrum(base.color);
        let diffuse_weight = base_spectrum_color * (1.0 - subsurface.weight) * weight;
        if diffuse_roughness_is_almost_zero(base.roughness) {
            bsdf_diffuse_setup(sd, N, diffuse_weight);
        } else {
            bsdf_oren_nayar_setup(sd, N, diffuse_weight, base.roughness, base_spectrum_color);
        }
    }
}

fn svm_node_closure_metallic(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &SVMStack,
    cdata: &SVMNodeMetallicBsdfData,
    type_: ClosureType,
    mix_weight: f32,
) {
    let Some(bsdf) = bsdf_alloc(sd, rgb_to_spectrum(make_float3_f(mix_weight))) else {
        return;
    };

    let N = closure_normal(sd, stack, cdata.normal_offset);
    let valid_reflection_N = maybe_ensure_valid_specular_reflection(sd, N);
    let anisotropy = saturatef(stack_load(stack, cdata.anisotropy));
    let roughness = saturatef(stack_load(stack, cdata.roughness));
    let mut alpha_x = sqr(roughness);
    let mut alpha_y = sqr(roughness);
    let mut T = zero_float3();
    if anisotropy > 0.0 && stack_valid(cdata.tangent_offset) {
        T = stack_load_float3(stack, cdata.tangent_offset);
        let aspect = sqrtf(1.0 - anisotropy * 0.9);
        alpha_x /= aspect;
        alpha_y *= aspect;
        let anisotropic_rotation: f32 = stack_load(stack, cdata.rotation);
        if anisotropic_rotation != 0.0 {
            T = rotate_around_axis(T, N, anisotropic_rotation * M_2PI_F);
        }
    }

    let sc = &mut sd.closure[bsdf];
    sc.N = valid_reflection_N;
    sc.set(&microfacet(alpha_x, alpha_y, 1.0, T));

    let thin_film_thickness = fmaxf(stack_load(stack, cdata.thin_film_thickness), 1e-5);
    let thin_film_ior = fmaxf(stack_load(stack, cdata.thin_film_ior), 1e-5);
    let thin_film = FresnelThinFilm { thickness: thin_film_thickness, ior: thin_film_ior, weight: 1.0 };

    let distribution = cdata.distribution;
    /* Setup BSDF */
    if distribution == CLOSURE_BSDF_MICROFACET_BECKMANN_ID {
        sd.runtime_flag |= bsdf_microfacet_beckmann_setup(sc);
    } else {
        sd.runtime_flag |= bsdf_microfacet_ggx_setup(sc);
    }

    let is_multiggx = distribution == CLOSURE_BSDF_MICROFACET_MULTI_GGX_ID;
    let wi = sd.wi;

    let Some(fresnel) = closure_alloc_extra(sd) else {
        return;
    };

    if type_ == CLOSURE_BSDF_PHYSICAL_CONDUCTOR {
        let n = max(stack_load::<Float3, _>(stack, cdata.base_ior), zero_float3());
        let k = max(stack_load::<Float3, _>(stack, cdata.edge_tint_k), zero_float3());

        let conductor =
            FresnelConductor { thin_film, ior: ComplexSpectrum { re: rgb_to_spectrum(n), im: rgb_to_spectrum(k) } };
        bsdf_microfacet_setup_fresnel_conductor(kg, sd, bsdf, wi, fresnel, &conductor, is_multiggx);
    } else {
        let color = saturate(stack_load::<Float3, _>(stack, cdata.base_ior));
        let tint = saturate(stack_load::<Float3, _>(stack, cdata.edge_tint_k));

        let f82 = rgb_to_spectrum(tint);
        let film = FresnelF82Tint { thin_film, f0: rgb_to_spectrum(color), b: zero_spectrum() };
        bsdf_microfacet_setup_fresnel_f82_tint(kg, sd, bsdf, wi, fresnel, &film, f82, is_multiggx);
    }
}

/// The tangent and the roughness along and across it, for glossy and glass closures.
fn anisotropic_roughness(
    stack: &SVMStack,
    tangent_offset: SVMStackOffset,
    anisotropy: f32,
    rotation: SVMInputFloat,
    N: Float3,
    roughness: f32,
) -> (Float3, f32, f32) {
    if !stack_valid(tangent_offset) || fabsf(anisotropy) <= 1e-4 {
        /* Isotropic case. */
        return (zero_float3(), roughness, roughness);
    }

    let mut T = stack_load_float3(stack, tangent_offset);

    /* Rotate tangent. */
    let rotation: f32 = stack_load(stack, rotation);
    if rotation != 0.0 {
        T = rotate_around_axis(T, N, rotation * M_2PI_F);
    }

    if anisotropy < 0.0 {
        (T, roughness / (1.0 + anisotropy), roughness * (1.0 + anisotropy))
    } else {
        (T, roughness * (1.0 - anisotropy), roughness / (1.0 - anisotropy))
    }
}

fn svm_node_closure_glossy(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &SVMStack,
    bsdf_data: &SVMNodeGlossyBsdfData,
    type_: ClosureType,
    weight: Spectrum,
) {
    let N = closure_normal(sd, stack, bsdf_data.normal_offset);

    let Some(bsdf) = bsdf_alloc(sd, weight) else {
        return;
    };

    let roughness = sqr(saturatef(stack_load(stack, bsdf_data.roughness)));

    let bsdf_N = maybe_ensure_valid_specular_reflection(sd, N);

    /* compute roughness */
    let anisotropy = clamp(stack_load::<f32, _>(stack, bsdf_data.anisotropy), -0.99, 0.99);
    let (T, alpha_x, alpha_y) =
        anisotropic_roughness(stack, bsdf_data.tangent_offset, anisotropy, bsdf_data.rotation, bsdf_N, roughness);

    let sc = &mut sd.closure[bsdf];
    sc.N = bsdf_N;
    sc.set(&microfacet(alpha_x, alpha_y, 1.0, T));

    /* setup bsdf */
    if type_ == CLOSURE_BSDF_MICROFACET_BECKMANN_ID {
        sd.runtime_flag |= bsdf_microfacet_beckmann_setup(sc);
    } else if type_ == CLOSURE_BSDF_ASHIKHMIN_SHIRLEY_ID {
        sd.runtime_flag |= bsdf_ashikhmin_shirley_setup(sc);
    } else {
        sd.runtime_flag |= bsdf_microfacet_ggx_setup(sc);
        if type_ == CLOSURE_BSDF_MICROFACET_MULTI_GGX_ID {
            let color = max(rgb_to_spectrum(stack_load(stack, bsdf_data.color)), zero_spectrum());
            let wi = sd.wi;
            bsdf_microfacet_setup_fresnel_constant(kg, sd, bsdf, wi, color);
        }
    }
}

fn svm_node_closure_refraction(
    sd: &mut ShaderData,
    stack: &SVMStack,
    bsdf_data: &SVMNodeRefractionBsdfData,
    type_: ClosureType,
    weight: Spectrum,
) {
    let N = closure_normal(sd, stack, bsdf_data.normal_offset);

    let Some(bsdf) = bsdf_alloc(sd, weight) else {
        return;
    };

    let bsdf_N = maybe_ensure_valid_specular_reflection(sd, N);

    let mut eta = fmaxf(stack_load(stack, bsdf_data.ior), 1e-5);
    eta = if (sd.runtime_flag & SR_BACKFACING) != 0 { 1.0 / eta } else { eta };

    /* setup bsdf */
    let roughness = sqr(stack_load::<f32, _>(stack, bsdf_data.roughness));

    let sc = &mut sd.closure[bsdf];
    sc.N = bsdf_N;
    sc.set(&microfacet(roughness, roughness, eta, zero_float3()));

    if type_ == CLOSURE_BSDF_MICROFACET_BECKMANN_REFRACTION_ID {
        sd.runtime_flag |= bsdf_microfacet_beckmann_refraction_setup(sc);
    } else {
        sd.runtime_flag |= bsdf_microfacet_ggx_refraction_setup(sc);
    }
}

fn svm_node_closure_glass(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &SVMStack,
    bsdf_data: &SVMNodeGlassBsdfData,
    type_: ClosureType,
    (reflective_caustics, refractive_caustics): (bool, bool),
    mix_weight: f32,
) {
    let N = closure_normal(sd, stack, bsdf_data.normal_offset);

    let thinfilm_thickness: f32 = stack_load(stack, bsdf_data.thin_film_thickness);
    let thinfilm_ior = fmaxf(stack_load(stack, bsdf_data.thin_film_ior), 1e-5);

    if let Some(bsdf) = bsdf_alloc(sd, make_spectrum(mix_weight))
        && let Some(fresnel) = closure_alloc_extra(sd)
    {
        let bsdf_N = maybe_ensure_valid_specular_reflection(sd, N);

        let anisotropy = clamp(stack_load::<f32, _>(stack, bsdf_data.anisotropy), -0.99, 0.99);
        let roughness = sqr(saturatef(stack_load(stack, bsdf_data.roughness)));
        let (T, alpha_x, alpha_y) =
            anisotropic_roughness(stack, bsdf_data.tangent_offset, anisotropy, bsdf_data.rotation, bsdf_N, roughness);

        let backfacing = (sd.runtime_flag & SR_BACKFACING) != 0;
        let ior = fmaxf(stack_load(stack, bsdf_data.ior), 1e-5);

        let sc = &mut sd.closure[bsdf];
        sc.N = bsdf_N;
        sc.set(&microfacet(alpha_x, alpha_y, if backfacing { 1.0 / ior } else { ior }, T));

        let color = max(rgb_to_spectrum(stack_load(stack, bsdf_data.color)), zero_spectrum());
        let schlick = FresnelGeneralizedSchlick {
            f0: make_float3_f(F0_from_ior(ior)),
            f90: one_spectrum(),
            exponent: -ior,
            tint: FresnelCoeff {
                reflectance: reflective_caustics as i32 as f32 * color,
                transmittance: refractive_caustics as i32 as f32 * color,
            },
            thin_film: FresnelThinFilm {
                thickness: thinfilm_thickness,
                ior: if backfacing { thinfilm_ior / ior } else { thinfilm_ior },
                weight: 1.0,
            },
        };

        /* setup bsdf */
        if type_ == CLOSURE_BSDF_MICROFACET_BECKMANN_GLASS_ID {
            sd.runtime_flag |= bsdf_microfacet_beckmann_glass_setup(sc);
        } else {
            sd.runtime_flag |= bsdf_microfacet_ggx_glass_setup(sc);
        }
        let is_multiggx = type_ == CLOSURE_BSDF_MICROFACET_MULTI_GGX_GLASS_ID;
        let wi = sd.wi;
        bsdf_microfacet_setup_fresnel_generalized_schlick(kg, sd, bsdf, wi, fresnel, &schlick, is_multiggx);
    }
}

#[allow(clippy::too_many_arguments)]
#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_closure_bsdf<const NODE_FEATURE_MASK: u64, const TYPE: ShaderType>(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &SVMStack,
    closure_weight: Spectrum,
    node: &SVMNodeClosureBsdf,
    ray_visibility: PathRayVisibility,
    path_flag: u32,
    mut offset: i32,
) -> i32 {
    let type_ = node.closure_type;

    let mix_weight = stack_load_float_default(stack, node.mix_weight_offset, 1.0);

    /* Only compute BSDF for surfaces, transparent variable is shared with volume extinction. */
    if TYPE != SHADER_TYPE_SURFACE {
        return svm_node_closure_bsdf_skip(offset, type_);
    }

    if mix_weight == 0.0 {
        return svm_node_closure_bsdf_skip(offset, type_);
    }

    if node_feature(NODE_FEATURE_MASK, KERNEL_FEATURE_NODE_BSDF) {
    } else if node_feature(NODE_FEATURE_MASK, KERNEL_FEATURE_NODE_EMISSION) {
        match type_ {
            CLOSURE_BSDF_PRINCIPLED_ID => {
                let data: &SVMNodePrincipledBsdfData = svm_node_get(kg, &mut offset);
                let N = closure_normal(sd, stack, data.normal_offset);
                principled_bsdf_emission(kg, sd, stack, data, N, ray_visibility, path_flag, mix_weight);
            }
            CLOSURE_BSDF_OPEN_PBR_ID => {
                let data: &SVMNodeOpenPBRBsdfData = svm_node_get(kg, &mut offset);
                let N = openpbr_geometry_normal(sd, data, stack);
                let coat = openpbr_coat(data, stack, N);
                openpbr_bsdf_emission(kg, sd, stack, data, &coat, N, ray_visibility, path_flag, mix_weight);
            }
            /* Only principled and OpenPBR BSDF can have emission. */
            _ => return svm_node_closure_bsdf_skip(offset, type_),
        }
        return offset;
    } else {
        return svm_node_closure_bsdf_skip(offset, type_);
    }

    match type_ {
        CLOSURE_BSDF_PRINCIPLED_ID => {
            let data: &SVMNodePrincipledBsdfData = svm_node_get(kg, &mut offset);
            svm_node_closure_principled(kg, sd, stack, data, ray_visibility, path_flag, mix_weight);
        }
        CLOSURE_BSDF_OPEN_PBR_ID => {
            let data: &SVMNodeOpenPBRBsdfData = svm_node_get(kg, &mut offset);
            svm_node_closure_openpbr(kg, sd, stack, data, ray_visibility, path_flag, mix_weight);
        }
        CLOSURE_BSDF_DIFFUSE_ID => {
            let bsdf_data: &SVMNodeDiffuseBsdfData = svm_node_get(kg, &mut offset);
            let N = closure_normal(sd, stack, bsdf_data.normal_offset);
            let weight = closure_weight * mix_weight;
            let roughness: f32 = stack_load(stack, bsdf_data.roughness);
            if diffuse_roughness_is_almost_zero(roughness) {
                bsdf_diffuse_setup(sd, N, weight);
            } else {
                let color = saturate(rgb_to_spectrum(stack_load(stack, bsdf_data.color)));
                bsdf_oren_nayar_setup(sd, N, weight, roughness, color);
            }
        }
        CLOSURE_BSDF_TRANSLUCENT_ID => {
            let bsdf_data: &SVMNodeSimpleBsdfData = svm_node_get(kg, &mut offset);
            let N = closure_normal(sd, stack, bsdf_data.normal_offset);
            let weight = closure_weight * mix_weight;
            /* FIXME(weizhen): `maybe_ensure_valid_specular_reflection` should only be applied to glossy
             * closures, applying to translucent closure seems to be a mistake. */
            let N = maybe_ensure_valid_specular_reflection(sd, N);
            bsdf_translucent_setup(sd, N, weight);
        }
        CLOSURE_BSDF_TRANSPARENT_ID => {
            svm_node_get::<SVMNodeSimpleBsdfData>(kg, &mut offset);
            let weight = closure_weight * mix_weight;
            bsdf_transparent_setup(sd, weight, path_flag);
        }
        CLOSURE_BSDF_PHYSICAL_CONDUCTOR | CLOSURE_BSDF_F82_CONDUCTOR => {
            let cdata: &SVMNodeMetallicBsdfData = svm_node_get(kg, &mut offset);
            if !caustics(kg, ray_visibility).0 {
                return offset;
            }
            svm_node_closure_metallic(kg, sd, stack, cdata, type_, mix_weight);
        }
        CLOSURE_BSDF_RAY_PORTAL_ID => {
            let bsdf_data: &SVMNodeRayPortalBsdfData = svm_node_get(kg, &mut offset);
            let weight = closure_weight * mix_weight;
            let position = stack_load_float3_default(stack, bsdf_data.position_offset, sd.P);
            let direction: Float3 = stack_load(stack, bsdf_data.direction);
            bsdf_ray_portal_setup(sd, weight, position, direction);
        }
        CLOSURE_BSDF_MICROFACET_GGX_ID
        | CLOSURE_BSDF_MICROFACET_BECKMANN_ID
        | CLOSURE_BSDF_ASHIKHMIN_SHIRLEY_ID
        | CLOSURE_BSDF_MICROFACET_MULTI_GGX_ID => {
            let bsdf_data: &SVMNodeGlossyBsdfData = svm_node_get(kg, &mut offset);
            if !caustics(kg, ray_visibility).0 {
                return offset;
            }
            svm_node_closure_glossy(kg, sd, stack, bsdf_data, type_, closure_weight * mix_weight);
        }
        CLOSURE_BSDF_MICROFACET_GGX_REFRACTION_ID | CLOSURE_BSDF_MICROFACET_BECKMANN_REFRACTION_ID => {
            let bsdf_data: &SVMNodeRefractionBsdfData = svm_node_get(kg, &mut offset);
            if !caustics(kg, ray_visibility).1 {
                return offset;
            }
            svm_node_closure_refraction(sd, stack, bsdf_data, type_, closure_weight * mix_weight);
        }
        CLOSURE_BSDF_MICROFACET_GGX_GLASS_ID
        | CLOSURE_BSDF_MICROFACET_BECKMANN_GLASS_ID
        | CLOSURE_BSDF_MICROFACET_MULTI_GGX_GLASS_ID => {
            let bsdf_data: &SVMNodeGlassBsdfData = svm_node_get(kg, &mut offset);
            let caustics = caustics(kg, ray_visibility);
            if !(caustics.0 || caustics.1) {
                return offset;
            }
            svm_node_closure_glass(kg, sd, stack, bsdf_data, type_, caustics, mix_weight);
        }
        CLOSURE_BSDF_ASHIKHMIN_VELVET_ID => {
            let bsdf_data: &SVMNodeSimpleBsdfData = svm_node_get(kg, &mut offset);
            let N = closure_normal(sd, stack, bsdf_data.normal_offset);
            let weight = closure_weight * mix_weight;
            if let Some(bsdf) = bsdf_alloc(sd, weight) {
                let sc = &mut sd.closure[bsdf];
                sc.N = N;
                sc.set(&VelvetBsdf { sigma: saturatef(stack_load(stack, bsdf_data.param1)), invsigma2: 0.0 });
                sd.runtime_flag |= bsdf_ashikhmin_velvet_setup(sc);
            }
        }
        CLOSURE_BSDF_SHEEN_ID => {
            let bsdf_data: &SVMNodeSimpleBsdfData = svm_node_get(kg, &mut offset);
            let N = closure_normal(sd, stack, bsdf_data.normal_offset);
            let roughness = saturatef(stack_load(stack, bsdf_data.param1));
            bsdf_sheen_setup(kg, sd, make_spectrum(mix_weight), closure_weight, N, roughness);
        }
        CLOSURE_BSDF_GLOSSY_TOON_ID | CLOSURE_BSDF_DIFFUSE_TOON_ID => {
            let bsdf_data: &SVMNodeToonBsdfData = svm_node_get(kg, &mut offset);
            if type_ == CLOSURE_BSDF_GLOSSY_TOON_ID && !caustics(kg, ray_visibility).0 {
                return offset;
            }
            let N = closure_normal(sd, stack, bsdf_data.normal_offset);
            let weight = closure_weight * mix_weight;
            if let Some(bsdf) = bsdf_alloc(sd, weight) {
                let sc = &mut sd.closure[bsdf];
                sc.N = N;
                sc.set(&ToonBsdf {
                    size: stack_load(stack, bsdf_data.size),
                    smooth: stack_load(stack, bsdf_data.smooth),
                });
                if type_ == CLOSURE_BSDF_DIFFUSE_TOON_ID {
                    sd.runtime_flag |= bsdf_diffuse_toon_setup(sc);
                } else {
                    sd.runtime_flag |= bsdf_glossy_toon_setup(sc);
                }
            }
        }
        CLOSURE_BSDF_HAIR_CHIANG_ID
        | CLOSURE_BSDF_HAIR_HUANG_ID
        | CLOSURE_BSDF_HAIR_REFLECTION_ID
        | CLOSURE_BSDF_HAIR_TRANSMISSION_ID => {
            panic!("hair shaders are not supported: support::unsupported() refuses this scene");
        }
        CLOSURE_BSSRDF_BURLEY_ID
        | CLOSURE_BSSRDF_RANDOM_WALK_ID
        | CLOSURE_BSSRDF_RANDOM_WALK_LEGACY_ID
        | CLOSURE_BSSRDF_RANDOM_WALK_SKIN_ID => {
            let bsdf_data: &SVMNodeBssrdfData = svm_node_get(kg, &mut offset);
            let N = closure_normal(sd, stack, bsdf_data.normal_offset);
            let weight = closure_weight * mix_weight;
            if let Some(bssrdf) = bssrdf_alloc(sd, weight) {
                let scale: f32 = stack_load(stack, bsdf_data.scale);
                let radius: Float3 = stack_load(stack, bsdf_data.radius);

                sd.closure[bssrdf].N = maybe_ensure_valid_specular_reflection(sd, N);
                sd.closure[bssrdf].set(&Bssrdf {
                    radius: max(rgb_to_spectrum(radius * scale), zero_spectrum()),
                    albedo: closure_weight,
                    ior: stack_load(stack, bsdf_data.ior),
                    alpha: saturatef(stack_load(stack, bsdf_data.roughness)),
                    anisotropy: stack_load(stack, bsdf_data.anisotropy),
                });

                sd.runtime_flag |= bssrdf_setup(sd, bssrdf, path_flag, type_);
            }
        }
        _ => {
            /* Unknown closure type, skip the minimum data payload. */
            svm_node_get::<SVMNodeSimpleBsdfData>(kg, &mut offset);
        }
    }

    offset
}

#[inline(always)]
fn svm_alloc_closure_volume_scatter(
    sd: &mut ShaderData,
    stack: &SVMStack,
    weight: Spectrum,
    type_: ClosureType,
    param1: SVMInputFloat,
    param_extra: SVMInputFloat,
) {
    match type_ {
        CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID => {
            if let Some(volume) = bsdf_alloc(sd, weight) {
                sd.closure[volume].set(&HenyeyGreensteinVolume { g: stack_load(stack, param1) });
                sd.runtime_flag |= volume_henyey_greenstein_setup(&mut sd.closure[volume]);
            }
        }
        CLOSURE_VOLUME_FOURNIER_FORAND_ID => {
            if let Some(volume) = bsdf_alloc(sd, weight) {
                let IOR = stack_load(stack, param1);
                let B = stack_load(stack, param_extra);
                sd.runtime_flag |= volume_fournier_forand_setup(&mut sd.closure[volume], B, IOR);
            }
        }
        CLOSURE_VOLUME_RAYLEIGH_ID => {
            if let Some(volume) = bsdf_alloc(sd, weight) {
                sd.runtime_flag |= volume_rayleigh_setup(&mut sd.closure[volume]);
            }
        }
        CLOSURE_VOLUME_DRAINE_ID => {
            if let Some(volume) = bsdf_alloc(sd, weight) {
                sd.closure[volume]
                    .set(&DraineVolume { g: stack_load(stack, param1), alpha: stack_load(stack, param_extra) });
                sd.runtime_flag |= volume_draine_setup(&mut sd.closure[volume]);
            }
        }
        CLOSURE_VOLUME_MIE_ID => {
            let d = stack_load(stack, param1);
            let (mut g_HG, mut g_D, mut alpha, mut mixture) = (0.0, 0.0, 0.0, 0.0);
            phase_mie_fitted_parameters(d, &mut g_HG, &mut g_D, &mut alpha, &mut mixture);
            if let Some(hg) = bsdf_alloc(sd, weight * (1.0 - mixture)) {
                sd.closure[hg].set(&HenyeyGreensteinVolume { g: g_HG });
                sd.runtime_flag |= volume_henyey_greenstein_setup(&mut sd.closure[hg]);
            }
            if let Some(draine) = bsdf_alloc(sd, weight * mixture) {
                sd.closure[draine].set(&DraineVolume { g: g_D, alpha });
                sd.runtime_flag |= volume_draine_setup(&mut sd.closure[draine]);
            }
        }
        _ => debug_assert!(false, "closure type {type_} is no volume"),
    }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_closure_volume<const TYPE: ShaderType>(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &SVMStack,
    closure_weight: Spectrum,
    node: &SVMNodeClosureVolume,
) {
    /* Only sum extinction for volumes, variable is shared with surface transparency. */
    if TYPE != SHADER_TYPE_VOLUME {
        return;
    }

    let mix_weight = stack_load_float_default(stack, node.mix_weight_offset, 1.0);
    if mix_weight == 0.0 {
        return;
    }

    let mut density: f32 = stack_load(stack, node.density);
    density = mix_weight * fmaxf(density, 0.0) * object_volume_density(kg, sd.object);

    /* Compute scattering coefficient. */
    let mut weight = closure_weight;

    if node.closure_type == CLOSURE_VOLUME_ABSORPTION_ID {
        weight = one_spectrum() - weight;
    }

    weight *= density;

    /* Add closure for volume scattering. */
    if CLOSURE_IS_VOLUME_SCATTER(node.closure_type) {
        svm_alloc_closure_volume_scatter(sd, stack, weight, node.closure_type, node.param1, node.param_extra);
    }

    /* Sum total extinction weight. */
    volume_extinction_setup(sd, weight);
}

#[allow(clippy::too_many_arguments)]
#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_volume_coefficients<const TYPE: ShaderType>(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &SVMStack,
    scatter_coeffs: Spectrum,
    node: &SVMNodeVolumeCoefficients,
    path_visibility: PathRayVisibility,
    path_flag: u32,
) {
    /* Only sum extinction for volumes, variable is shared with surface transparency. */
    if TYPE != SHADER_TYPE_VOLUME {
        return;
    }

    let mix_weight = stack_load_float_default(stack, node.mix_weight_offset, 1.0);
    if mix_weight == 0.0 {
        return;
    }

    /* Compute scattering coefficient. */
    let weight = mix_weight * object_volume_density(kg, sd.object);

    /* Add closure for volume scattering. */
    if !is_zero(scatter_coeffs) && CLOSURE_IS_VOLUME_SCATTER(node.closure_type) {
        svm_alloc_closure_volume_scatter(
            sd,
            stack,
            weight * scatter_coeffs,
            node.closure_type,
            node.param1,
            node.param_extra,
        );
    }

    let absorption_coeffs: Float3 = stack_load(stack, node.absorption_coeffs);
    volume_extinction_setup(sd, weight * (scatter_coeffs + absorption_coeffs));

    /* Compute emission. */
    if (path_visibility & PATH_RAY_VISIBILITY_SHADOW) != 0 || (path_flag & PATH_RAY_EXTINCTION) != 0 {
        /* Don't need emission for shadows and extinction. */
        return;
    }

    let emission_coeffs: Float3 = stack_load(stack, node.emission_coeffs);
    if is_zero(emission_coeffs) {
        return;
    }
    emission_setup(sd, weight * emission_coeffs);
}

#[allow(clippy::too_many_arguments)]
#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_principled_volume<const TYPE: ShaderType>(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &SVMStack,
    closure_weight: Spectrum,
    node: &SVMNodePrincipledVolume,
    path_visibility: PathRayVisibility,
    path_flag: u32,
) {
    /* Only sum extinction for volumes, variable is shared with surface transparency. */
    if TYPE != SHADER_TYPE_VOLUME {
        return;
    }

    let mix_weight = stack_load_float_default(stack, node.mix_weight_offset, 1.0);

    if mix_weight == 0.0 {
        return;
    }

    /* Compute density. */
    let weight = mix_weight * object_volume_density(kg, sd.object);
    let mut density: f32 = stack_load(stack, node.density);
    density = weight * fmaxf(density, 0.0);

    if density > 0.0 {
        /* Density and color attribute lookup if available. */
        let attr_density = find_attribute(kg, sd, node.attr_density as u64);
        if is_attribute_found(&attr_density) {
            let primitive_density: f32 = primitive_volume_attribute(kg, sd, attr_density, true);
            density = fmaxf(density * primitive_density, 0.0);
        }
    }

    if density > 0.0 {
        /* Compute scattering color. */
        let mut color = closure_weight;

        let attr_color = find_attribute(kg, sd, node.attr_color as u64);
        if is_attribute_found(&attr_color) {
            color *= rgb_to_spectrum(primitive_volume_attribute::<Float3>(kg, sd, attr_color, true));
        }

        /* Add closure for volume scattering. */
        if let Some(volume) = bsdf_alloc(sd, color * density) {
            let anisotropy = stack_load(stack, node.anisotropy);
            sd.closure[volume].set(&HenyeyGreensteinVolume { g: anisotropy });
            sd.runtime_flag |= volume_henyey_greenstein_setup(&mut sd.closure[volume]);
        }

        /* Add extinction weight. */
        let absorption_color: Float3 = stack_load(stack, node.absorption_color);
        let absorption_color = max(sqrt(absorption_color), zero_float3());

        let zero = zero_spectrum();
        let one = one_spectrum();
        let absorption = max(one - color, zero) * max(one - rgb_to_spectrum(absorption_color), zero);
        volume_extinction_setup(sd, (color + absorption) * density);
    }

    /* Compute emission. */
    if (path_visibility & PATH_RAY_VISIBILITY_SHADOW) != 0 || (path_flag & PATH_RAY_EXTINCTION) != 0 {
        /* Don't need emission for shadows and extinction. */
        return;
    }

    let emission: f32 = stack_load(stack, node.emission);
    let blackbody: f32 = stack_load(stack, node.blackbody);

    if emission > 0.0 {
        let emission_color: Float3 = stack_load(stack, node.emission_color);
        emission_setup(sd, rgb_to_spectrum(emission * emission_color * weight));
    }

    if blackbody > 0.0 {
        let mut T: f32 = stack_load(stack, node.temperature);

        /* Add flame temperature from attribute if available. */
        let attr_temperature = find_attribute(kg, sd, node.attr_temperature as u64);
        if is_attribute_found(&attr_temperature) {
            let temperature: f32 = primitive_volume_attribute(kg, sd, attr_temperature, true);
            T *= fmaxf(temperature, 0.0);
        }

        T = fmaxf(T, 0.0);

        /* Stefan-Boltzmann law. */
        let T4 = sqr(sqr(T));
        let sigma = 5.670373e-8 * 1e-6 / M_PI_F;
        let intensity = sigma * mix(1.0, T4, blackbody);

        if intensity > 0.0 {
            let blackbody_tint: Float3 = stack_load(stack, node.blackbody_tint);
            let bb = blackbody_tint * intensity * rec709_to_rgb(kg, svm_math_blackbody_color_rec709(T));
            emission_setup(sd, rgb_to_spectrum(bb * weight));
        }
    }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_closure_emission(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    stack: &SVMStack,
    closure_weight: Spectrum,
    node: &SVMNodeClosureEmission,
    path_visibility: PathRayVisibility,
    path_flag: u32,
) {
    let mut weight = closure_weight;

    if stack_valid(node.mix_weight_offset) {
        let mix_weight = stack_load_float(stack, node.mix_weight_offset);

        if mix_weight == 0.0 {
            return;
        }

        weight *= mix_weight;
    }

    if (sd.runtime_flag & SR_IS_VOLUME_SHADER_EVAL) != 0 {
        if (path_visibility & PATH_RAY_VISIBILITY_SHADOW) != 0 || (path_flag & PATH_RAY_EXTINCTION) != 0 {
            /* Don't need emission for shadows and extinction. */
            return;
        }
        weight *= object_volume_density(kg, sd.object);
    }

    emission_setup(sd, weight);
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_closure_background(
    sd: &mut ShaderData,
    stack: &SVMStack,
    closure_weight: Spectrum,
    node: &SVMNodeClosureBackground,
) {
    let mut weight = closure_weight;

    if stack_valid(node.mix_weight_offset) {
        let mix_weight = stack_load_float(stack, node.mix_weight_offset);

        if mix_weight == 0.0 {
            return;
        }

        weight *= mix_weight;
    }

    background_setup(sd, weight);
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_closure_holdout(
    sd: &mut ShaderData,
    stack: &SVMStack,
    closure_weight: Spectrum,
    node: &SVMNodeClosureHoldout,
) {
    if stack_valid(node.mix_weight_offset) {
        let mix_weight = stack_load_float(stack, node.mix_weight_offset);

        if mix_weight == 0.0 {
            return;
        }

        closure_alloc(sd, CLOSURE_HOLDOUT_ID, closure_weight * mix_weight);
    } else {
        closure_alloc(sd, CLOSURE_HOLDOUT_ID, closure_weight);
    }

    sd.runtime_flag |= SR_HOLDOUT;
}

/* Closure Nodes */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_closure_set_weight(closure_weight: &mut Spectrum, node: &SVMNodeClosureSetWeight) {
    *closure_weight = rgb_to_spectrum(node.rgb.into());
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_closure_weight(stack: &SVMStack, closure_weight: &mut Spectrum, node: &SVMNodeClosureWeight) {
    *closure_weight = rgb_to_spectrum(stack_load_float3(stack, node.weight_offset));
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_emission_weight(stack: &SVMStack, closure_weight: &mut Spectrum, node: &SVMNodeEmissionWeight) {
    let strength: f32 = stack_load(stack, node.strength);
    *closure_weight = rgb_to_spectrum(stack_load(stack, node.color)) * strength;
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_mix_closure(stack: &mut SVMStack, node: &SVMNodeMixClosure) {
    /* fetch weight from blend input, previous mix closures,
     * and write to stack to be used by closure nodes later */
    let mut weight: f32 = stack_load(stack, node.fac);
    weight = saturatef(weight);

    let in_weight = stack_load_float_default(stack, node.in_weight_offset, 1.0);

    if stack_valid(node.weight1_offset) {
        stack_store_float(stack, node.weight1_offset, in_weight * (1.0 - weight));
    }
    if stack_valid(node.weight2_offset) {
        stack_store_float(stack, node.weight2_offset, in_weight * weight);
    }
}

/* (Bump) normal */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_set_normal(sd: &mut ShaderData, stack: &mut SVMStack, node: &SVMNodeClosureSetNormal) {
    let normal = stack_load_float3(stack, node.direction_offset);
    sd.N = normal;
    stack_store_float3(stack, node.normal_offset, normal);
}
