/* SPDX-FileCopyrightText: 2026 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/openpbr_util.h`.

use render_math::*;

use crate::closure::bsdf_microfacet::{Coat, openpbr_anisotropic_roughness};
use crate::closure::bsdf_util::*;
use crate::constants::CLOSURE_EPS;
use crate::svm::node_types::SVMNodeOpenPBRBsdfData;
use crate::svm::types::CLOSURE_WEIGHT_CUTOFF;
use crate::svm::util::*;
use crate::types::*;
use crate::util::colorspace::rgb_to_spectrum;

/// Analytical approximation of the average directional albedo of the Fresnel factor.
/// "A Hitchhiker's Guide to Multiple Scattering" by Eugene d'Eon, v0.3.2 Eq (11.15),
/// <https://eugenedeon.com/hitchhikers>
#[inline(always)]
pub fn hemispherical_albedo(eta: f32) -> f32 {
    let eta_ = if eta < 1.0 { 1.0 / eta } else { eta };

    let nominator = (10893.0 * eta_) - 1438.2;
    let denominator = (-774.4 * sqr(eta_)) + (10212.0 * eta_) + 1.0;
    let mut albedo = logf(nominator / denominator);

    if eta < 1.0 {
        /* Eq (11.12). */
        albedo = 1.0 - sqr(eta) * (1.0 - albedo);
    }

    albedo
}

#[derive(Clone, Copy, Debug)]
pub struct Transmission {
    pub color: Spectrum,
    pub weight: f32,
}

/// Remove closures with low weight.
#[inline(always)]
pub fn closure_weight_cutoff(weight: f32) -> f32 {
    if weight > CLOSURE_WEIGHT_CUTOFF {
        return weight;
    }
    0.0
}

#[inline(always)]
pub fn openpbr_transmission(data: &SVMNodeOpenPBRBsdfData, stack: &SVMStack) -> Transmission {
    Transmission {
        weight: closure_weight_cutoff(saturatef(stack_load(stack, data.transmission_weight))),
        color: saturate(stack_load::<Float3, _>(stack, data.transmission_color)),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Subsurface {
    pub color: Spectrum,
    pub weight: f32,
    pub radius: Float3,
    pub anisotropy: f32,
}

#[inline(always)]
pub fn openpbr_subsurface(data: &SVMNodeOpenPBRBsdfData, stack: &SVMStack) -> Subsurface {
    let mut subsurface =
        Subsurface { color: zero_spectrum(), weight: 0.0, radius: zero_float3(), anisotropy: 0.0 };
    subsurface.weight = closure_weight_cutoff(saturatef(stack_load(stack, data.subsurface_weight)));
    if subsurface.weight == 0.0 {
        return subsurface;
    }

    subsurface.color = saturate(stack_load::<Float3, _>(stack, data.subsurface_color));
    subsurface.anisotropy = clamp(stack_load::<f32, _>(stack, data.subsurface_scatter_anisotropy), -1.0, 1.0);
    if stack_load::<i32, _>(stack, data.geometry_thin_walled) == 0 {
        let subsurface_radius = max(stack_load::<f32, _>(stack, data.subsurface_radius), 0.0);
        let subsurface_radius_scale = saturate(stack_load::<Float3, _>(stack, data.subsurface_radius_scale));
        subsurface.radius = subsurface_radius_scale * subsurface_radius;
    }
    subsurface
}

#[derive(Clone, Copy, Debug)]
pub struct Base {
    pub color: Spectrum,
    pub weight: f32,
    pub metalness: f32,
    pub roughness: f32,
}

#[inline(always)]
pub fn openpbr_base(data: &SVMNodeOpenPBRBsdfData, stack: &SVMStack) -> Base {
    let weight = closure_weight_cutoff(saturatef(stack_load(stack, data.base_weight)));
    Base {
        weight,
        color: saturate(stack_load::<Float3, _>(stack, data.base_color)) * weight,
        metalness: closure_weight_cutoff(saturatef(stack_load(stack, data.base_metalness))),
        roughness: saturatef(stack_load(stack, data.base_diffuse_roughness)),
    }
}

#[inline(always)]
pub fn openpbr_geometry_normal(sd: &ShaderData, data: &SVMNodeOpenPBRBsdfData, stack: &SVMStack) -> Float3 {
    let N = stack_load_float3_default(stack, data.geometry_normal_offset as u32, sd.N);
    safe_normalize_fallback(N, sd.N)
}

/// A coat without weight has no color, IOR and roughness: the original leaves them without a value, here they are 0.
#[inline(always)]
pub fn openpbr_coat(data: &SVMNodeOpenPBRBsdfData, stack: &SVMStack, N: Float3) -> Coat {
    let mut coat = Coat {
        tint: zero_spectrum(),
        ior: 0.0,
        N,
        roughness: 0.0,
        weight: 0.0,
        darkening: 0.0,
        T: zero_float3(),
        anisotropy: 0.0,
    };
    coat.weight = closure_weight_cutoff(saturatef(stack_load(stack, data.coat_weight)));
    if coat.weight == 0.0 {
        return coat;
    }

    coat.tint = saturate(stack_load::<Float3, _>(stack, data.coat_color));
    coat.ior = max(stack_load::<f32, _>(stack, data.coat_ior), CLOSURE_EPS);
    coat.N = safe_normalize_fallback(
        stack_load_float3_default(stack, data.geometry_coat_normal_offset as u32, N),
        N,
    );
    coat.roughness = saturatef(stack_load(stack, data.coat_roughness));
    coat.darkening = saturatef(stack_load(stack, data.coat_darkening));
    coat.anisotropy = saturatef(stack_load(stack, data.coat_roughness_anisotropy));

    let coat_tangent_offset = data.geometry_coat_tangent_offset as u32;
    if coat.anisotropy > 0.0 && stack_valid(coat_tangent_offset) {
        coat.T = stack_load_float3(stack, coat_tangent_offset);
    }

    /* FIXME(OpenPBR): simply invert ior is incorrect, probably should do the same as thin film?
     * Didn't find in the spec how to address backface. Principled BSDF uses original coat IOR
     * without modification. */
    /* coat.ior = backfacing ? 1.0f / coat.ior : coat.ior; */

    coat
}

#[derive(Clone, Copy, Debug)]
pub struct Specular {
    pub color: Spectrum,
    pub weight: f32,
    pub ior: f32,
    pub roughness: f32,
}

/// Modulate the IOR so that the reflectivity at normal incidence is scaled by `weight`.
/// OpenPBR Surface specification v1.1, Eq. (25,26).
#[inline(always)]
pub fn openpbr_modulate_ior(ior: f32, weight: f32) -> f32 {
    if weight == 1.0 {
        return ior;
    }

    let modulated_ior = ior_from_F0(weight * F0_from_ior(ior));
    if ior < 1.0 { 1.0 / modulated_ior } else { modulated_ior }
}

#[inline(always)]
pub fn openpbr_specular(data: &SVMNodeOpenPBRBsdfData, stack: &SVMStack, coat: &Coat) -> Specular {
    let mut specular = Specular {
        color: rgb_to_spectrum(saturate(stack_load::<Float3, _>(stack, data.specular_color))),
        weight: closure_weight_cutoff(stack_load(stack, data.specular_weight)),
        ior: max(stack_load::<f32, _>(stack, data.specular_ior), CLOSURE_EPS),
        roughness: saturatef(stack_load(stack, data.specular_roughness)),
    };

    /* We need to figure out what we should do with the coat_ior and specular_ior when coming from
     * the inside of the object. */
    if coat.weight > 0.0 {
        /* Fixing the ratio to compensate for total internal reflections (TIR).
         * OpenPBR Surface specification v1.1, Eq. (74) */
        let tir_fixed_ratio =
            if coat.ior > specular.ior { coat.ior / specular.ior } else { specular.ior / coat.ior };

        let ambient_ior = 1.0;
        /* OpenPBR Surface specification v1.1, Eq. (60) */
        specular.ior = mix(specular.ior / ambient_ior, tir_fixed_ratio, coat.weight);
    }

    specular.ior = openpbr_modulate_ior(specular.ior, specular.weight);

    specular
}

#[inline(always)]
pub fn openpbr_specular_roughness(
    data: &SVMNodeOpenPBRBsdfData,
    stack: &SVMStack,
    tangent: &mut Float3,
    mut specular_roughness: f32,
    coat: &Coat,
) -> Float2 {
    if (coat.weight > 0.0) && (coat.roughness > 0.0) {
        /* Coat roughening, OpenPBR Surface specification v1.1, Eq. (73). */
        let min_coated_roughness =
            min(1.0, powf(sqr(sqr(specular_roughness)) + 2.0 * sqr(sqr(coat.roughness)), 0.25));
        specular_roughness = mix(specular_roughness, min_coated_roughness, coat.weight);
    }

    let anisotropy = saturatef(stack_load(stack, data.specular_roughness_anisotropy));
    *tangent = zero_float3();
    if anisotropy > 0.0 {
        let offset = data.geometry_tangent_offset as u32;
        if stack_valid(offset) {
            *tangent = stack_load_float3(stack, offset);
        }
    }
    openpbr_anisotropic_roughness(specular_roughness, anisotropy, *tangent)
}

/// Due to internal reflections in the coat, the base is darkened; this is approximated by applying
/// the following coat darkening factor.
/// OpenPBR Surface specification v1.1, Eq. (64-70).
#[inline(always)]
pub fn openpbr_coat_darkening(
    data: &SVMNodeOpenPBRBsdfData,
    stack: &SVMStack,
    N: Float3,
    wi: Float3,
    base: &Base,
    coat: &Coat,
    transmission: &Transmission,
    specular: &Specular,
    subsurface: &Subsurface,
) -> Float3 {
    if coat.weight == 0.0 {
        return one_float3();
    }

    let coat_darkening = saturatef(stack_load(stack, data.coat_darkening));
    if coat_darkening == 0.0 {
        /* Coat darkening may not always be desirable artistically. When set to 0, the base albedo is
         * "boosted" so that the observed coated color matches the input base color. */
        return one_float3();
    }

    /* Normal-incidence albedo of the entire base beneath the coat. */
    let E_b = {
        let F0 = F0_from_ior(specular.ior);
        let E_glossy = F0 * specular.color;
        let E_glossy_diffuse = E_glossy + (1.0 - E_glossy) * base.color;
        let E_opaque = mix(E_glossy_diffuse, subsurface.color, subsurface.weight);

        let E_translucent = E_glossy + (1.0 - F0) * transmission.color;
        let E_dielectric = mix(E_opaque, E_translucent, transmission.weight);

        let E_metal = base.color;
        mix(E_dielectric, E_metal, base.metalness)
    };

    if isequal(E_b, one_float3()) {
        /* As E_b approaches 1, the darkening factor also approaches 1, as required since physically no
         * energy is lost if the base reflects all incident energy. */
        return one_float3();
    }

    /* Internal diffuse reflection coefficient. */
    let K = {
        /* Ambient IOR is 1. */
        let eta_c = coat.ior;

        /* Internal diffuse reflection coefficient. */
        let E_F = hemispherical_albedo(eta_c);
        let K_r = 1.0 - (1.0 - E_F) / sqr(eta_c);
        let coat_normal = safe_normalize_fallback(
            stack_load_float3_default(stack, data.geometry_coat_normal_offset as u32, N),
            N,
        );
        let cos_i = dot(coat_normal, wi);
        let K_s = fresnel_dielectric(cos_i, eta_c, None);

        /* Specular roughness. */
        let r = specular.roughness;
        /* Metal roughness. */
        let r_m = r;
        /* Base dielectric roughness. */
        let r_d = mix(1.0, r, F0_from_ior(specular.ior));
        /* Effective base roughness. */
        let r_b = mix(r_d, r_m, base.metalness);

        mix(K_s, K_r, r_b)
    };

    /* Darkening factor. */
    let Delta = (1.0 - K) / (1.0 - E_b * K);

    mix(one_float3(), Delta, coat.weight * coat_darkening)
}

#[inline(always)]
pub fn openpbr_thinfilm(data: &SVMNodeOpenPBRBsdfData, stack: &SVMStack) -> FresnelThinFilm {
    FresnelThinFilm {
        weight: closure_weight_cutoff(saturatef(stack_load(stack, data.thin_film_weight))),
        /* OpenPBR uses micrometers as unit for the thin film thickness and we need convert it to
         * nanometers. */
        thickness: stack_load::<f32, _>(stack, data.thin_film_thickness) * 1000.0,
        ior: max(stack_load::<f32, _>(stack, data.thin_film_ior), CLOSURE_EPS),
    }
}
