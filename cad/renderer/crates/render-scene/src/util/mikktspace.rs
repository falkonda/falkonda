/* SPDX-FileCopyrightText: 2011 Morten S. Mikkelsen
 * SPDX-FileCopyrightText: 2012-2021 Meta Platforms, Inc. and affiliates.
 * SPDX-FileCopyrightText: 2020-2023 Blender Authors
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `third_party/mikktspace`: tangents in the way every program for normal maps computes them.
//!
//! Only for triangles; quads are never handed over. The original works on many threads for more than 10000 triangles and then
//! gives slightly different results in every run, as sums are added up in any order. Here they are always added in the order
//! of the triangles, as the original does with fewer.

use std::collections::HashMap;
use std::ops::{Add, AddAssign, Mul, Sub};

use super::task::parallel_map;

const UNSET_ENTRY: u32 = 0xffffffff;

/// `mikk::float3`
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct float3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn float3(x: f32, y: f32, z: f32) -> float3 {
    float3 { x, y, z }
}

impl Mul<f32> for float3 {
    type Output = float3;
    fn mul(self, b: f32) -> float3 {
        float3(self.x * b, self.y * b, self.z * b)
    }
}
impl Mul<float3> for f32 {
    type Output = float3;
    fn mul(self, a: float3) -> float3 {
        a * self
    }
}
impl Add for float3 {
    type Output = float3;
    fn add(self, b: float3) -> float3 {
        float3(self.x + b.x, self.y + b.y, self.z + b.z)
    }
}
impl AddAssign for float3 {
    fn add_assign(&mut self, b: float3) {
        *self = *self + b;
    }
}
impl Sub for float3 {
    type Output = float3;
    fn sub(self, b: float3) -> float3 {
        float3(self.x - b.x, self.y - b.y, self.z - b.z)
    }
}

impl float3 {
    fn length_squared(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    fn normalize(self) -> float3 {
        let len = self.length_squared().sqrt();
        if len != 0.0 { self * (1.0 / len) } else { self }
    }

    fn hash_fast(self) -> u32 {
        self.x.to_bits().wrapping_mul(73856093)
            ^ self.y.to_bits().wrapping_mul(19349663)
            ^ self.z.to_bits().wrapping_mul(83492791)
    }
}

fn dot(a: float3, b: float3) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

/// Projects v onto the surface with normal n.
fn project(n: float3, v: float3) -> float3 {
    (v - n * dot(n, v)).normalize()
}

fn not_zero(x: f32) -> bool {
    x.abs() > f32::MIN_POSITIVE
}

/// From intern/cycles/util/math_fast.h
fn fast_acosf(x: f32) -> f32 {
    let f = x.abs();
    /* clamp and crush denormals. */
    let m = if f < 1.0 { 1.0 - (1.0 - f) } else { 1.0 };
    let a = (1.0 - m).sqrt()
        * (std::f32::consts::FRAC_PI_2 + m * (-0.213300989 + m * (0.077980478 + m * -0.02164095)));
    if x < 0.0 { std::f32::consts::PI - a } else { a }
}

fn hash_uint3(kx: u32, ky: u32, kz: u32) -> u32 {
    let start = 0xdeadbeefu32.wrapping_add(2 << 2).wrapping_add(13);
    let mut c = start.wrapping_add(kz);
    let mut b = start.wrapping_add(ky);
    let mut a = start.wrapping_add(kx);

    c = (c ^ b).wrapping_sub(b.rotate_left(14));
    a = (a ^ c).wrapping_sub(c.rotate_left(11));
    b = (b ^ a).wrapping_sub(a.rotate_left(25));
    c = (c ^ b).wrapping_sub(b.rotate_left(16));

    c
}

/// Helper for packing a 2-bit vertex index and a 30-bit face index to one integer.
fn pack_index(face: u32, vert: u32) -> u32 {
    (face << 2) | (vert & 0x3)
}

fn unpack_index(index: u32) -> (usize, usize) {
    ((index >> 2) as usize, (index & 0x3) as usize)
}

/// The set of corners that differ, with the slots of `AtomicHashSet`.
struct HashSet {
    capacity: usize,
    anchor_mask: usize,
    cells: Vec<u32>,
}

impl HashSet {
    fn new(max_size: usize) -> Self {
        let capacity = (max_size as f64 / 0.8) as usize + 1;
        HashSet { capacity, anchor_mask: capacity.next_power_of_two() - 1, cells: vec![UNSET_ENTRY; capacity] }
    }

    /// The equal key that is in the set, which is `key` itself if there was none.
    fn emplace(&mut self, key: u32, hash: u32, equal: impl Fn(u32) -> bool) -> u32 {
        let hash = hash as usize;
        let probe = hash & self.anchor_mask;
        let mut idx = if probe < self.capacity { probe } else { hash % self.capacity };
        loop {
            let cell = &mut self.cells[idx];
            if *cell == UNSET_ENTRY {
                *cell = key;
                return key;
            }
            if equal(*cell) {
                return *cell;
            }
            /* Linear probing. There are always free cells. */
            idx = if idx + 1 < self.capacity { idx + 1 } else { 0 };
        }
    }
}

/// What is known of each corner of the mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub position: float3,
    pub normal: float3,
    /// The third is always 1.
    pub tex_coord: float3,
}

struct Triangle {
    /// Stores neighboring triangle for group assignment.
    neighbor: [u32; 3],
    /// Stores assigned group of each vertex.
    group: [u32; 3],
    /// Stores vertex indices that make up the triangle.
    vertices: [u32; 3],

    /// Computed face tangent, will be accumulated into group.
    tangent: float3,

    /// Index of the face that this triangle belongs to.
    face_idx: u32,

    // flags
    mark_degenerate: bool,
    group_with_any: bool,
    orient_preserving: bool,
}

struct Group {
    tangent: float3,
    vertex_representative: u32,
    orient_preserving: bool,
}

/// The tangent at a corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TSpace {
    pub tangent: float3,
    counter: u32,
    pub orient_preserving: bool,
}

impl Default for TSpace {
    fn default() -> Self {
        TSpace { tangent: float3(1.0, 0.0, 0.0), counter: 0, orient_preserving: false }
    }
}

impl TSpace {
    fn accumulate_group(&mut self, group: &Group) {
        debug_assert!(self.counter < 2);

        if self.counter == 0 {
            self.tangent = group.tangent;
        } else if self.tangent == group.tangent {
            // this if is important. Due to floating point precision
            // averaging when ts0==ts1 will cause a slight difference
            // which results in tangent space splits later on, so do nothing
        } else {
            self.tangent = (self.tangent + group.tangent).normalize();
        }

        self.counter += 1;
        self.orient_preserving = group.orient_preserving;
    }
}

struct Mikktspace<'a> {
    corners: &'a [Corner],
    triangles: Vec<Triangle>,
    t_spaces: Vec<TSpace>,
    groups: Vec<Group>,
    /// Those that are not degenerate. They come first.
    nr_triangles: usize,
}

/// `Mikktspace::genTangSpace`: tangents for the corners of triangles, three corners for each.
pub fn gen_tang_space(corners: &[Corner]) -> Vec<TSpace> {
    let nr_faces = corners.len() / 3;
    assert!(corners.len().is_multiple_of(3) && nr_faces < 1 << 30, "the mesh cannot have tangents");

    // make an initial triangle --> face index list
    let triangles = (0..nr_faces as u32).map(|f| Triangle {
        neighbor: [UNSET_ENTRY; 3],
        group: [UNSET_ENTRY; 3],
        vertices: [pack_index(f, 0), pack_index(f, 1), pack_index(f, 2)],
        tangent: float3(0.0, 0.0, 0.0),
        face_idx: f,
        mark_degenerate: false,
        group_with_any: true,
        orient_preserving: false,
    });
    let mut mikk = Mikktspace {
        corners,
        triangles: triangles.collect(),
        t_spaces: vec![TSpace::default(); corners.len()],
        groups: Vec::new(),
        nr_triangles: nr_faces,
    };

    // make a welded index list of identical positions and attributes (pos, norm, texc)
    mikk.generate_shared_vertices_index_list();

    // move all good triangles to the start of triangles[] without changing order and
    // put the degenerate triangles last.
    mikk.degen_prologue();

    if mikk.nr_triangles != 0 {
        // evaluate triangle level attributes and neighbor list
        mikk.init_triangle();

        // match up edge pairs
        mikk.build_neighbors();

        // based on the 4 rules, identify groups based on connectivity
        mikk.build_4_rule_groups();

        // make tspaces, each group is split up into subgroups.
        // Finally a tangent space is made for every resulting subgroup
        mikk.generate_t_spaces();

        // degenerate triangles will just copy a space from any good triangle
        // with the same welded index in vertices[].
        mikk.degen_epilogue();
    }

    mikk.t_spaces
}

impl Mikktspace<'_> {
    fn corner(&self, vertex_id: u32) -> &Corner {
        let (f, v) = unpack_index(vertex_id);
        &self.corners[f * 3 + v]
    }

    fn generate_shared_vertices_index_list(&mut self) {
        let mut set = HashSet::new(self.corners.len());
        for t in 0..self.triangles.len() {
            for i in 0..3 {
                let key = self.triangles[t].vertices[i];
                let corner = self.corner(key);
                let hash = hash_uint3(
                    corner.position.hash_fast(),
                    corner.normal.hash_fast(),
                    corner.tex_coord.hash_fast(),
                );
                let found = set.emplace(key, hash, |other| self.corner(other) == corner);
                self.triangles[t].vertices[i] = found;
            }
        }
    }

    fn degen_prologue(&mut self) {
        // Mark all degenerate triangles
        for t in 0..self.triangles.len() {
            let [p0, p1, p2] = self.triangles[t].vertices.map(|v| self.corner(v).position);
            if p0 == p1 || p0 == p2 || p1 == p2
            // degenerate
            {
                self.triangles[t].mark_degenerate = true;
                self.nr_triangles -= 1;
            }
        }
        if self.nr_triangles != self.triangles.len() {
            /* The sort is stable. */
            self.triangles.sort_by_key(|tri| tri.mark_degenerate);
        }
    }

    fn degen_epilogue(&mut self) {
        if self.nr_triangles == self.triangles.len() {
            return;
        }

        let (good, degenerate) = self.triangles.split_at(self.nr_triangles);
        let mut good_triangle_map = HashMap::new();
        for triangle in good {
            for (i, vertex) in triangle.vertices.iter().enumerate() {
                good_triangle_map.entry(*vertex).or_insert(triangle.face_idx as usize * 3 + i);
            }
        }

        // deal with degenerate triangles
        // punishment for degenerate triangles is O(nrTriangles) extra memory.
        for triangle in degenerate {
            for (i, vertex) in triangle.vertices.iter().enumerate() {
                if let Some(src) = good_triangle_map.get(vertex) {
                    // copy tspace
                    self.t_spaces[triangle.face_idx as usize * 3 + i] = self.t_spaces[*src];
                }
            }
        }
    }

    // evaluate first order derivatives
    fn init_triangle(&mut self) {
        for t in 0..self.nr_triangles {
            let [c1, c2, c3] = self.triangles[t].vertices.map(|v| *self.corner(v));
            let triangle = &mut self.triangles[t];

            // initial values
            let (v1, v2, v3) = (c1.position, c2.position, c3.position);
            let (t1, t2, t3) = (c1.tex_coord, c2.tex_coord, c3.tex_coord);

            let t21x = t2.x - t1.x;
            let t21y = t2.y - t1.y;
            let t31x = t3.x - t1.x;
            let t31y = t3.y - t1.y;
            let d1 = v2 - v1;
            let d2 = v3 - v1;

            let signed_area_s_tx2 = t21x * t31y - t21y * t31x;
            let v_os = (t31y * d1) - (t21y * d2); // eq 18
            let v_ot = (-t31x * d1) + (t21x * d2); // eq 19

            triangle.orient_preserving = signed_area_s_tx2 > 0.0;

            if not_zero(signed_area_s_tx2) {
                let len_os2 = v_os.length_squared();
                let len_ot2 = v_ot.length_squared();
                let f_s = if triangle.orient_preserving { 1.0 } else { -1.0 };
                if not_zero(len_os2) {
                    triangle.tangent = v_os * (f_s / len_os2.sqrt());
                }

                // if this is a good triangle
                if not_zero(len_os2) && not_zero(len_ot2) {
                    triangle.group_with_any = false;
                }
            }
        }
    }

    fn build_neighbors(&mut self) {
        let triangles = &mut self.triangles;

        /* Entries are added by iterating over t, so by using a stable sort,
         * we don't have to compare based on t as well. */
        let mut entries = Vec::with_capacity(3 * self.nr_triangles);
        for (t, triangle) in triangles[..self.nr_triangles].iter().enumerate() {
            for i in 0..3 {
                let i0 = triangle.vertices[i];
                let i1 = triangle.vertices[if i != 2 { i + 1 } else { 0 }];
                entries.push((hash_uint3(i0.max(i1), i0.min(i1), 0), pack_index(t as u32, i as u32)));
            }
        }
        entries.sort_by_key(|entry| entry.0);

        for i in 0..entries.len() {
            let (key, data) = entries[i];
            let (tA, iA) = unpack_index(data);
            if triangles[tA].neighbor[iA] != UNSET_ENTRY {
                continue;
            }

            let i0A = triangles[tA].vertices[iA];
            let i1A = triangles[tA].vertices[if iA != 2 { iA + 1 } else { 0 }];
            for (_, data) in entries[i + 1..].iter().take_while(|entry| entry.0 == key) {
                let (tB, iB) = unpack_index(*data);
                if triangles[tB].neighbor[iB] != UNSET_ENTRY {
                    continue;
                }

                let i1B = triangles[tB].vertices[iB];
                let i0B = triangles[tB].vertices[if iB != 2 { iB + 1 } else { 0 }];
                if i0A == i0B && i1A == i1B {
                    triangles[tA].neighbor[iA] = tB as u32;
                    triangles[tB].neighbor[iB] = tA as u32;
                    break;
                }
            }
        }
    }

    /// `assignRecur` for the two neighbors, with a list of its own in place of recursion.
    fn assign(&mut self, t_L: u32, t_R: u32, group_id: u32) {
        let mut todo = vec![t_R, t_L];
        while let Some(t) = todo.pop() {
            if t == UNSET_ENTRY {
                continue;
            }

            let triangle = &mut self.triangles[t as usize];
            let group = &self.groups[group_id as usize];

            // track down vertex
            let vert_rep = group.vertex_representative;
            let i = triangle.vertices.iter().position(|v| *v == vert_rep).expect("neighbors share the vertex");

            // early out
            if triangle.group[i] != UNSET_ENTRY {
                continue;
            }

            if triangle.group_with_any {
                // first to group with a group-with-anything triangle
                // determines its orientation.
                // This is the only existing order dependency in the code!!
                if triangle.group == [UNSET_ENTRY; 3] {
                    triangle.orient_preserving = group.orient_preserving;
                }
            }

            if triangle.orient_preserving != group.orient_preserving {
                continue;
            }

            triangle.group[i] = group_id;

            todo.push(triangle.neighbor[if i > 0 { i - 1 } else { 2 }]);
            todo.push(triangle.neighbor[i]);
        }
    }

    fn build_4_rule_groups(&mut self) {
        for t in 0..self.nr_triangles {
            for i in 0..3 {
                // if not assigned to a group
                let triangle = &mut self.triangles[t];
                if triangle.group_with_any || triangle.group[i] != UNSET_ENTRY {
                    continue;
                }

                let new_group_id = self.groups.len() as u32;
                triangle.group[i] = new_group_id;

                self.groups.push(Group {
                    tangent: float3(0.0, 0.0, 0.0),
                    vertex_representative: triangle.vertices[i],
                    orient_preserving: triangle.orient_preserving,
                });

                let t_L = triangle.neighbor[i];
                let t_R = triangle.neighbor[if i > 0 { i - 1 } else { 2 }];
                self.assign(t_L, t_R, new_group_id);
            }
        }
    }

    /// `accumulateTSpaces`: what the triangle adds to the groups of its corners.
    fn t_spaces_of_triangle(&self, t: usize) -> [float3; 3] {
        let triangle = &self.triangles[t];
        // only valid triangles get to add their contribution
        if triangle.group_with_any {
            return [float3::default(); 3];
        }

        let n = triangle.vertices.map(|v| self.corner(v).normal);
        let p = triangle.vertices.map(|v| self.corner(v).position);

        let f_cos = [
            dot(project(n[0], p[1] - p[0]), project(n[0], p[2] - p[0])),
            dot(project(n[1], p[2] - p[1]), project(n[1], p[0] - p[1])),
            dot(project(n[2], p[0] - p[2]), project(n[2], p[1] - p[2])),
        ];
        [0, 1, 2].map(|i| project(n[i], triangle.tangent) * fast_acosf(f_cos[i].clamp(-1.0, 1.0)))
    }

    fn generate_t_spaces(&mut self) {
        const TRIANGLES_PER_TASK: usize = 4096;
        let tasks = self.nr_triangles.div_ceil(TRIANGLES_PER_TASK);
        let tangents = parallel_map(tasks, |task| {
            let start = task * TRIANGLES_PER_TASK;
            let end = self.nr_triangles.min(start + TRIANGLES_PER_TASK);
            (start..end).map(|t| self.t_spaces_of_triangle(t)).collect::<Vec<_>>()
        });
        for (triangle, tangents) in self.triangles.iter().zip(tangents.iter().flatten()) {
            if triangle.group_with_any {
                continue;
            }
            for (group_id, tangent) in triangle.group.iter().zip(tangents) {
                if *group_id != UNSET_ENTRY {
                    self.groups[*group_id as usize].tangent += *tangent;
                }
            }
        }

        for group in &mut self.groups {
            group.tangent = group.tangent.normalize();
        }

        for triangle in &self.triangles[..self.nr_triangles] {
            for (i, group_id) in triangle.group.iter().enumerate() {
                if *group_id == UNSET_ENTRY {
                    continue;
                }
                let group = &self.groups[*group_id as usize];
                debug_assert!(triangle.orient_preserving == group.orient_preserving);

                // output tspace
                self.t_spaces[triangle.face_idx as usize * 3 + i].accumulate_group(group);
            }
        }
    }
}
