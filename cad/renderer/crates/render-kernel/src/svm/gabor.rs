/* SPDX-FileCopyrightText: 2024 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/gabor.h`.

use render_math::*;

use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;

/* Implements Gabor noise based on the paper:
 *
 *   Lagae, Ares, et al. "Procedural noise using sparse Gabor convolution." ACM Transactions on
 *   Graphics (TOG) 28.3 (2009): 1-10.
 *
 * But with the improvements from the paper:
 *
 *   Tavernier, Vincent, et al. "Making gabor noise fast and normalized." Eurographics 2019-40th
 *   Annual Conference of the European Association for Computer Graphics. 2019.
 *
 * And compute the Phase and Intensity of the Gabor based on the paper:
 *
 *   Tricard, Thibault, et al. "Procedural phasor noise." ACM Transactions on Graphics (TOG) 38.4
 *   (2019): 1-13.
 */

/* The original Gabor noise paper specifies that the impulses count for each cell should be
 * computed by sampling a Poisson distribution whose mean is the impulse density. However,
 * Tavernier's paper showed that stratified Poisson point sampling is better assuming the weights
 * are sampled using a Bernoulli distribution, as shown in Figure (3). By stratified sampling, they
 * mean a constant number of impulses per cell, so the stratification is the grid itself in that
 * sense, as described in the supplementary material of the paper. */
const IMPULSES_COUNT: i32 = 8;

/* Computes a 2D Gabor kernel based on Equation (6) in the original Gabor noise paper. Where the
 * frequency argument is the F_0 parameter and the orientation argument is the w_0 parameter. We
 * assume the Gaussian envelope has a unit magnitude, that is, K = 1. That is because we will
 * eventually normalize the final noise value to the unit range, so the multiplication by the
 * magnitude will be canceled by the normalization. Further, we also assume a unit Gaussian width,
 * that is, a = 1. That is because it does not provide much artistic control. It follows that the
 * Gaussian will be truncated at pi.
 *
 * To avoid the discontinuities caused by the aforementioned truncation, the Gaussian is windowed
 * using a Hann window, that is because contrary to the claim made in the original Gabor paper,
 * truncating the Gaussian produces significant artifacts especially when differentiated for bump
 * mapping. The Hann window is C1 continuous and has limited effect on the shape of the Gaussian,
 * so it felt like an appropriate choice.
 *
 * Finally, instead of computing the Gabor value directly, we instead use the complex phasor
 * formulation described in section 3.1.1 in Tricard's paper. That's done to be able to compute the
 * phase and intensity of the Gabor noise after summation based on equations (8) and (9). The
 * return value of the Gabor kernel function is then a complex number whose real value is the
 * value computed in the original Gabor noise paper, and whose imaginary part is the sine
 * counterpart of the real part, which is the only extra computation in the new formulation.
 *
 * Note that while the original Gabor noise paper uses the cosine part of the phasor, that is, the
 * real part of the phasor, we use the sine part instead, that is, the imaginary part of the
 * phasor, as suggested by Tavernier's paper in "Section 3.3. Instance stationarity and
 * normalization", to ensure a zero mean, which should help with normalization. */
fn compute_2d_gabor_kernel(position: Float2, frequency: f32, orientation: f32) -> Float2 {
    let distance_squared = dot(position, position);
    let hann_window = 0.5 + 0.5 * cosf(M_PI_F * distance_squared);
    let gaussian_envelop = expf(-M_PI_F * distance_squared);
    let windowed_gaussian_envelope = gaussian_envelop * hann_window;

    let angle = 2.0 * M_PI_F * dot(position, polar_to_cartesian(frequency, orientation));

    polar_to_cartesian(windowed_gaussian_envelope, angle)
}

/* Computes the approximate standard deviation of the zero mean normal distribution representing
 * the amplitude distribution of the noise based on Equation (9) in the original Gabor noise paper.
 * For simplicity, the Hann window is ignored and the orientation is fixed since the variance is
 * orientation invariant. The integral of the squared kernel over the plane is
 *   (1 - e^(-2 pi f_0^2)) / 4,
 * the second moment of the weights is 0.5 since they are a fair Bernoulli distribution, and the
 * standard deviation is the square root of the integral times the impulse density times the second
 * moment. The integral is almost constant for frequencies larger than one, so its limit 0.25 for
 * large frequencies is used. */
fn compute_2d_gabor_standard_deviation() -> f32 {
    let integral_of_gabor_squared = 0.25;
    let second_moment = 0.5;
    sqrtf(IMPULSES_COUNT as f32 * second_moment * integral_of_gabor_squared)
}

/* Computes the Gabor noise value at the given position for the given cell. This is essentially the
 * sum in Equation (8) in the original Gabor noise paper, where we sum Gabor kernels sampled at a
 * random position with a random weight. The orientation of the kernel is constant for anisotropic
 * noise while it is random for isotropic noise. The original Gabor noise paper mentions that the
 * weights should be uniformly distributed in the [-1, 1] range, however, Tavernier's paper showed
 * that using a Bernoulli distribution yields better results, so that is what we do. */
fn compute_2d_gabor_noise_cell(
    cell: Float2,
    position: Float2,
    frequency: f32,
    isotropy: f32,
    base_orientation: f32,
) -> Float2 {
    let mut noise = make_float2(0.0, 0.0);
    for i in 0..IMPULSES_COUNT {
        /* Compute unique seeds for each of the needed random variables. */
        let seed_for_orientation = make_float3(cell.x, cell.y, (i * 3) as f32);
        let seed_for_kernel_center = make_float3(cell.x, cell.y, (i * 3 + 1) as f32);
        let seed_for_weight = make_float3(cell.x, cell.y, (i * 3 + 2) as f32);

        /* For isotropic noise, add a random orientation amount, while for anisotropic noise, use the
         * base orientation. Linearly interpolate between the two cases using the isotropy factor. Note
         * that the random orientation range spans pi as opposed to two pi, that's because the Gabor
         * kernel is symmetric around pi. */
        let random_orientation = (hash_float3_to_float(seed_for_orientation) - 0.5) * M_PI_F;
        let orientation = base_orientation + random_orientation * isotropy;

        let kernel_center = hash_float3_to_float2(seed_for_kernel_center);
        let position_in_kernel_space = position - kernel_center;

        /* The kernel is windowed beyond the unit distance, so early exit with a zero for points that
         * are further than a unit radius. */
        if dot(position_in_kernel_space, position_in_kernel_space) >= 1.0 {
            continue;
        }

        /* We either add or subtract the Gabor kernel based on a Bernoulli distribution of equal
         * probability. */
        let weight = if hash_float3_to_float(seed_for_weight) < 0.5 { -1.0 } else { 1.0 };

        noise += weight * compute_2d_gabor_kernel(position_in_kernel_space, frequency, orientation);
    }
    noise
}

/* Computes the Gabor noise value by dividing the space into a grid and evaluating the Gabor noise
 * in the space of each cell of the 3x3 cell neighborhood. */
fn compute_2d_gabor_noise(coordinates: Float2, frequency: f32, isotropy: f32, base_orientation: f32) -> Float2 {
    let cell_position = floor(coordinates);
    let local_position = coordinates - cell_position;

    let mut sum = make_float2(0.0, 0.0);
    for j in -1..=1 {
        for i in -1..=1 {
            let cell_offset = make_float2(i as f32, j as f32);

            let current_cell_position = cell_position + cell_offset;
            let position_in_cell_space = local_position - cell_offset;
            sum += compute_2d_gabor_noise_cell(
                current_cell_position,
                position_in_cell_space,
                frequency,
                isotropy,
                base_orientation,
            );
        }
    }

    sum
}

/* Identical to compute_2d_gabor_kernel, except it is evaluated in 3D space. Notice that Equation
 * (6) in the original Gabor noise paper computes the frequency vector using (cos(w_0), sin(w_0)),
 * which we also do in the 2D variant, however, for 3D, the orientation is already a unit frequency
 * vector, so we just need to scale it by the frequency value. */
fn compute_3d_gabor_kernel(position: Float3, frequency: f32, orientation: Float3) -> Float2 {
    let distance_squared = dot(position, position);
    let hann_window = 0.5 + 0.5 * cosf(M_PI_F * distance_squared);
    let gaussian_envelop = expf(-M_PI_F * distance_squared);
    let windowed_gaussian_envelope = gaussian_envelop * hann_window;

    let frequency_vector = frequency * orientation;
    let angle = 2.0 * M_PI_F * dot(position, frequency_vector);

    polar_to_cartesian(windowed_gaussian_envelope, angle)
}

/* Identical to compute_2d_gabor_standard_deviation except we do triple integration in 3D. The only
 * difference is the denominator in the integral expression, which is `2^{5 / 2}` for the 3D case
 * instead of 4 for the 2D case. Similarly, the limit evaluates to `1 / (4 * sqrt(2))`. */
fn compute_3d_gabor_standard_deviation() -> f32 {
    let integral_of_gabor_squared = 1.0 / (4.0 * M_SQRT2_F);
    let second_moment = 0.5;
    sqrtf(IMPULSES_COUNT as f32 * second_moment * integral_of_gabor_squared)
}

/* Computes the orientation of the Gabor kernel such that it is constant for anisotropic
 * noise while it is random for isotropic noise. We randomize in spherical coordinates for a
 * uniform distribution. */
fn compute_3d_orientation(orientation: Float3, isotropy: f32, seed: Float4) -> Float3 {
    /* Return the base orientation in case we are completely anisotropic. */
    if isotropy == 0.0 {
        return orientation;
    }

    /* Compute the orientation in spherical coordinates. */
    let mut inclination = acosf(orientation.z);
    let mut azimuth = (if orientation.y < 0.0 { -1.0 } else { 1.0 })
        * acosf(orientation.x / len(make_float2(orientation.x, orientation.y)));

    /* For isotropic noise, add a random orientation amount, while for anisotropic noise, use the
     * base orientation. Linearly interpolate between the two cases using the isotropy factor. Note
     * that the random orientation range is to pi as opposed to two pi, that's because the Gabor
     * kernel is symmetric around pi. */
    let random_angles = hash_float4_to_float2(seed) * M_PI_F;
    inclination += random_angles.x * isotropy;
    azimuth += random_angles.y * isotropy;

    /* Convert back to Cartesian coordinates. */
    spherical_to_direction(inclination, azimuth)
}

fn compute_3d_gabor_noise_cell(
    cell: Float3,
    position: Float3,
    frequency: f32,
    isotropy: f32,
    base_orientation: Float3,
) -> Float2 {
    let mut noise = make_float2(0.0, 0.0);
    for i in 0..IMPULSES_COUNT {
        /* Compute unique seeds for each of the needed random variables. */
        let seed_for_orientation = make_float4_3(cell, (i * 3) as f32);
        let seed_for_kernel_center = make_float4_3(cell, (i * 3 + 1) as f32);
        let seed_for_weight = make_float4_3(cell, (i * 3 + 2) as f32);

        let orientation = compute_3d_orientation(base_orientation, isotropy, seed_for_orientation);

        let kernel_center = hash_float4_to_float3(seed_for_kernel_center);
        let position_in_kernel_space = position - kernel_center;

        /* The kernel is windowed beyond the unit distance, so early exit with a zero for points that
         * are further than a unit radius. */
        if dot(position_in_kernel_space, position_in_kernel_space) >= 1.0 {
            continue;
        }

        /* We either add or subtract the Gabor kernel based on a Bernoulli distribution of equal
         * probability. */
        let weight = if hash_float4_to_float(seed_for_weight) < 0.5 { -1.0 } else { 1.0 };

        noise += weight * compute_3d_gabor_kernel(position_in_kernel_space, frequency, orientation);
    }
    noise
}

/* Identical to compute_2d_gabor_noise but works in the 3D neighborhood of the noise. */
fn compute_3d_gabor_noise(coordinates: Float3, frequency: f32, isotropy: f32, base_orientation: Float3) -> Float2 {
    let cell_position = floor(coordinates);
    let local_position = coordinates - cell_position;

    let mut sum = make_float2(0.0, 0.0);
    for k in -1..=1 {
        for j in -1..=1 {
            for i in -1..=1 {
                let cell_offset = make_float3(i as f32, j as f32, k as f32);

                let current_cell_position = cell_position + cell_offset;
                let position_in_cell_space = local_position - cell_offset;
                sum += compute_3d_gabor_noise_cell(
                    current_cell_position,
                    position_in_cell_space,
                    frequency,
                    isotropy,
                    base_orientation,
                );
            }
        }
    }

    sum
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_gabor(stack: &mut SVMStack, node: &SVMNodeTexGabor) {
    let coordinates = stack_load_float3(stack, node.coordinates);
    let scale: f32 = stack_load(stack, node.scale);
    let mut frequency: f32 = stack_load(stack, node.frequency);
    let anisotropy: f32 = stack_load(stack, node.anisotropy);
    let orientation_2d: f32 = stack_load(stack, node.orientation_2d);
    let orientation_3d: Float3 = stack_load(stack, node.orientation_3d);

    let scaled_coordinates = coordinates * scale;
    let isotropy = 1.0 - clamp(anisotropy, 0.0, 1.0);
    frequency = max(0.001, frequency);

    let mut phasor = make_float2(0.0, 0.0);
    let mut standard_deviation = 1.0;
    match node.gabor_type {
        NODE_GABOR_TYPE_2D => {
            phasor = compute_2d_gabor_noise(
                make_float2(scaled_coordinates.x, scaled_coordinates.y),
                frequency,
                isotropy,
                orientation_2d,
            );
            standard_deviation = compute_2d_gabor_standard_deviation();
        }
        NODE_GABOR_TYPE_3D => {
            let orientation = normalize(orientation_3d);
            phasor = compute_3d_gabor_noise(scaled_coordinates, frequency, isotropy, orientation);
            standard_deviation = compute_3d_gabor_standard_deviation();
        }
        _ => {}
    }

    /* Normalize the noise by dividing by six times the standard deviation, which was determined
     * empirically. */
    let normalization_factor = 6.0 * standard_deviation;

    /* As discussed in compute_2d_gabor_kernel, we use the imaginary part of the phasor as the Gabor
     * value. But remap to [0, 1] from [-1, 1]. */
    if stack_valid(node.value_offset) {
        stack_store_float(stack, node.value_offset, (phasor.y / normalization_factor) * 0.5 + 0.5);
    }

    /* Compute the phase based on equation (9) in Tricard's paper. But remap the phase into the
     * [0, 1] range. */
    if stack_valid(node.phase_offset) {
        let phase = (atan2f(phasor.y, phasor.x) + M_PI_F) / (2.0 * M_PI_F);
        stack_store_float(stack, node.phase_offset, phase);
    }

    /* Compute the intensity based on equation (8) in Tricard's paper. */
    if stack_valid(node.intensity_offset) {
        stack_store_float(stack, node.intensity_offset, len(phasor) / normalization_factor);
    }
}
