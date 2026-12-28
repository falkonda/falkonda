/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/particles.h` and `scene/particles.cpp`: numbers of particles, for shaders.

use render_kernel::types::*;
use render_math::*;

use super::devicescene::DeviceScene;
use super::node_list::NodeList;
use crate::graph::node_define;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub index: i32,
    pub age: f32,
    pub lifetime: f32,
    pub location: Float3,
    pub rotation: Float4,
    pub size: f32,
    pub velocity: Float3,
    pub angular_velocity: Float3,
}

node_define! {
    /// Particle System
    pub struct ParticleSystem: "particle_system" {
    }
    fields {
        particles: Vec<Particle> = Vec::new(),
    }
}

/// ParticleSystem Manager
#[derive(Clone, Debug)]
pub struct ParticleSystemManager {
    need_update_: bool,
}

impl Default for ParticleSystemManager {
    fn default() -> Self {
        ParticleSystemManager { need_update_: true }
    }
}

impl ParticleSystemManager {
    pub fn device_update(&mut self, dscene: &mut DeviceScene, particle_systems: &NodeList<ParticleSystem>) {
        if !self.need_update() {
            return;
        }

        /* count particles.
         * adds one dummy particle at the beginning to avoid invalid lookups,
         * in case a shader uses particle info without actual particle data. */
        let num_particles = 1 + particle_systems.iter().map(|psys| psys.particles.len()).sum::<usize>();

        dscene.particles.free();
        let kparticles = dscene.particles.alloc(num_particles);

        /* dummy particle */
        kparticles[0] = KernelParticle::default();

        let particles = particle_systems.iter().flat_map(|psys| &psys.particles);
        for (kparticle, pa) in kparticles[1..].iter_mut().zip(particles) {
            *kparticle = KernelParticle {
                index: pa.index,
                age: pa.age,
                lifetime: pa.lifetime,
                size: pa.size,
                rotation: pa.rotation,
                location: make_float4_3(pa.location, 1.0),
                velocity: make_float4_3(pa.velocity, 1.0),
                angular_velocity: make_float4_3(pa.angular_velocity, 1.0),
            };
        }

        self.need_update_ = false;
    }

    pub fn tag_update(&mut self) {
        self.need_update_ = true;
    }

    pub fn need_update(&self) -> bool {
        self.need_update_
    }
}
