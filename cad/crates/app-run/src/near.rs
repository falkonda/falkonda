//! Where two surfaces of triangles are nearest to each other, holes and thin walls included, and how far apart they are there.
//!
//! Every such place is found from their corners, sides and faces, before they touch. It is the same as in Motion, our engine for physics.

use std::collections::HashMap;

type V = [f64; 3];

/// Faces that meet at less than this are one flat face, as the sine of the angle.
const FLAT: f64 = 1e-4;
/// How far a surface may reach over the plane of a contact, as a sine: about 7 degrees. A contact that is nearly one can become one
/// within the step, in which both may turn by 3 degrees.
const OVER: f64 = 0.12;
/// How deep things may stand in each other and still be put apart, as a part of the smaller one. More than a step leaves.
const DEEP: f64 = 1e-2;
/// Deeper than this they do not only touch.
const IN: f64 = 2e-3;
/// What counts as the same place, as a part of the smaller one.
const SAME: f64 = 1e-7;
/// No more places than this are looked at for two things.
const MOST: usize = 4096;

/// One box of the tree over the faces of a [`Shape`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Node {
    /// Its middle, and how far it reaches from there.
    pub middle: [f64; 3],
    /// Half of its size.
    pub half: [f64; 3],
    /// The two boxes in it. The same field holds the face instead where `leaf` is set.
    pub child: [u32; 2],
    /// It holds one face and no more boxes.
    pub leaf: bool,
}

/// A surface of triangles, a line or a point, with a thickness around it.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    /// Its corners, each only once, as seen from the thing itself.
    pub vert: Vec<[f64; 3]>,
    /// How thick everything is around that.
    pub radius: f64,
    /// Corners of the faces, seen the same way round from outside. A line has its end twice, a point all three the same.
    pub face: Vec<[u32; 3]>,
    /// Which way each face looks. Zero for lines and points.
    pub normal: Vec<[f64; 3]>,
    /// For each side of a face the far corner of the face behind it, or -1.
    pub across: Vec<[i32; 3]>,
    /// Where the neighbours of a corner begin in `near`. One longer than `vert`.
    pub near_adr: Vec<u32>,
    /// The corners that are joined to a corner by a side.
    pub near: Vec<u32>,
    /// Bits 0 to 2: this face speaks for that corner. Bits 3 to 5: it speaks for that side. Flat ones nobody speaks for.
    pub speaks: Vec<u8>,
    /// The tree of boxes, the whole first.
    pub node: Vec<Node>,
    /// The size of the box around all of it.
    pub size: f64,
}

#[inline]
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
fn mul(a: V, f: f64) -> V {
    [a[0] * f, a[1] * f, a[2] * f]
}
#[inline]
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
#[inline]
fn len(a: V) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: V) -> V {
    let l = len(a);
    if l > 0.0 { mul(a, 1.0 / l) } else { [0.0; 3] }
}

/// A shape from triangles that are seen the same way round from outside. Corners at the very same place become one. `None` if nothing
/// is left.
#[must_use]
pub fn surface(corners: &[[f64; 3]], faces: &[[u32; 3]]) -> Option<Shape> {
    let mut known: HashMap<[u64; 3], u32> = HashMap::with_capacity(corners.len());
    let mut vert: Vec<V> = Vec::with_capacity(corners.len());
    let of: Vec<u32> = corners
        .iter()
        .map(|c| {
            *known.entry(c.map(|x| (x + 0.0).to_bits())).or_insert_with(|| {
                vert.push(*c);
                (vert.len() - 1) as u32
            })
        })
        .collect();
    let (mut face, mut normal) = (Vec::with_capacity(faces.len()), Vec::with_capacity(faces.len()));
    for f in faces {
        let f = f.map(|v| of[v as usize]);
        let [a, b, c] = f.map(|v| vert[v as usize]);
        let n = cross(sub(b, a), sub(c, a));
        let longest = dot(sub(b, a), sub(b, a)).max(dot(sub(c, a), sub(c, a))).max(dot(sub(c, b), sub(c, b)));
        // a sliver without a direction of its own holds nothing: its neighbours do
        if len(n) > 1e-12 * longest && longest > 0.0 {
            face.push(f);
            normal.push(unit(n));
        }
    }
    (!face.is_empty()).then(|| finish(vert, face, normal, 0.0))
}

/// A ball, or with two places a rod with round ends.
#[must_use]
pub fn round(from: [f64; 3], to: [f64; 3], radius: f64) -> Shape {
    if len(sub(to, from)) > 0.0 {
        finish(vec![from, to], vec![[0, 1, 1]], vec![[0.0; 3]], radius)
    } else {
        finish(vec![from], vec![[0; 3]], vec![[0.0; 3]], radius)
    }
}

/// A box around the origin.
///
/// # Panics
/// Never: a box has a surface.
#[must_use]
pub fn block(half: [f64; 3]) -> Shape {
    let vert: Vec<V> = (0..8)
        .map(|i| {
            let s = |k: usize| if i >> k & 1 == 1 { half[k] } else { -half[k] };
            [s(0), s(1), s(2)]
        })
        .collect();
    let quads = [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]];
    let faces: Vec<[u32; 3]> = quads.iter().flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]).collect();
    surface(&vert, &faces).expect("a box has a surface")
}

fn finish(vert: Vec<V>, face: Vec<[u32; 3]>, normal: Vec<V>, radius: f64) -> Shape {
    // the sides, and which faces they join
    let mut sides: HashMap<(u32, u32), Vec<(u32, u8)>> = HashMap::with_capacity(face.len() * 2);
    for (i, f) in face.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (f[k], f[(k + 1) % 3]);
            if a != b {
                sides.entry((a.min(b), a.max(b))).or_default().push((i as u32, k as u8));
            }
        }
    }
    let mut across = vec![[-1_i32; 3]; face.len()];
    let mut speaks = vec![0_u8; face.len()];
    let mut near: Vec<Vec<u32>> = vec![vec![]; vert.len()];
    let mut keys: Vec<_> = sides.keys().copied().collect();
    keys.sort_unstable();
    for key in keys {
        let at = &sides[&key];
        near[key.0 as usize].push(key.1);
        near[key.1 as usize].push(key.0);
        let far = |(f, k): (u32, u8)| face[f as usize][(k as usize + 2) % 3];
        for (i, s) in at.iter().enumerate() {
            if at.len() > 1 {
                across[s.0 as usize][s.1 as usize] = far(at[(i + 1) % at.len()]) as i32;
            }
        }
        // inner corners and flat sides touch nothing that others would not touch as well
        let speaking = if at.len() == 2 && normal[at[0].0 as usize] != [0.0; 3] {
            let (f, g) = (at[0], at[1]);
            let (n, m) = (normal[f.0 as usize], normal[g.0 as usize]);
            let up = dot(n, sub(vert[far(g) as usize], vert[key.0 as usize]));
            len(cross(n, m)) > FLAT && up < 0.0 || dot(n, m) < 0.0 && up <= 0.0
        } else {
            true
        };
        if speaking {
            speaks[at[0].0 as usize] |= 8 << at[0].1;
        }
    }
    // a corner is one where three different ways meet, not a point on a flat face or on a straight side
    let mut ways: Vec<Vec<V>> = vec![vec![]; vert.len()];
    let mut first: Vec<Option<(u32, u8)>> = vec![None; vert.len()];
    for (i, f) in face.iter().enumerate() {
        for k in 0..3 {
            let v = f[k] as usize;
            first[v].get_or_insert((i as u32, k as u8));
            let n = normal[i];
            if ways[v].len() < 3 && !ways[v].iter().any(|w| dot(*w, n) > 0.0 && len(cross(*w, n)) < FLAT) {
                ways[v].push(n);
            }
        }
    }
    let mut open = vec![false; vert.len()];
    for (key, at) in &sides {
        if at.len() != 2 {
            open[key.0 as usize] = true;
            open[key.1 as usize] = true;
        }
    }
    for v in 0..vert.len() {
        if let Some((f, k)) = first[v]
            && (ways[v].len() > 2 || open[v] || normal[f as usize] == [0.0; 3])
        {
            speaks[f as usize] |= 1 << k;
        }
    }
    let mut near_adr = vec![0_u32];
    let mut flat = vec![];
    for n in near {
        flat.extend(n);
        near_adr.push(flat.len() as u32);
    }
    let mut out = Shape {
        vert,
        radius,
        face,
        normal,
        across,
        near_adr,
        near: flat,
        speaks,
        node: vec![],
        size: 0.0,
    };
    let mut order: Vec<u32> = (0..out.face.len() as u32).collect();
    let mut node = Vec::with_capacity(2 * order.len());
    grow(&out, &mut order, &mut node);
    out.size = 2.0 * len(node[0].half);
    out.size = if out.size > 0.0 { out.size } else { 2.0 * radius };
    out.node = node;
    out
}

fn grow(s: &Shape, order: &mut [u32], node: &mut Vec<Node>) -> u32 {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for f in order.iter() {
        for v in s.face[*f as usize] {
            let p = s.vert[v as usize];
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    let at = node.len();
    node.push(Node {
        middle: mul(add(lo, hi), 0.5),
        half: mul(sub(hi, lo), 0.5),
        child: [order[0]; 2],
        leaf: order.len() == 1,
    });
    if order.len() > 1 {
        let size = sub(hi, lo);
        let k = if size[0] >= size[1] && size[0] >= size[2] {
            0
        } else if size[1] >= size[2] {
            1
        } else {
            2
        };
        let mid = |f: &u32| {
            let t = s.face[*f as usize];
            s.vert[t[0] as usize][k] + s.vert[t[1] as usize][k] + s.vert[t[2] as usize][k]
        };
        let half = order.len() / 2;
        order.select_nth_unstable_by(half, |a, b| mid(a).total_cmp(&mid(b)).then(a.cmp(b)));
        let (a, b) = order.split_at_mut(half);
        let one = grow(s, a, node);
        let two = grow(s, b, node);
        node[at].child = [one, two];
    }
    at as u32
}

/// Where a shape stands, or how the one stands to the other.
#[derive(Clone, Copy)]
struct Stand {
    r: [f64; 9],
    t: V,
}
impl Stand {
    #[inline]
    fn dir(&self, v: V) -> V {
        let r = &self.r;
        [
            r[0] * v[0] + r[1] * v[1] + r[2] * v[2],
            r[3] * v[0] + r[4] * v[1] + r[5] * v[2],
            r[6] * v[0] + r[7] * v[1] + r[8] * v[2],
        ]
    }
    #[inline]
    fn point(&self, v: V) -> V {
        add(self.dir(v), self.t)
    }
    fn back(&self, v: V) -> V {
        let r = &self.r;
        [
            r[0] * v[0] + r[3] * v[1] + r[6] * v[2],
            r[1] * v[0] + r[4] * v[1] + r[7] * v[2],
            r[2] * v[0] + r[5] * v[1] + r[8] * v[2],
        ]
    }
    /// `other` as seen from here.
    fn see(&self, other: &Self) -> Self {
        let col = |k: usize| self.back([other.r[k], other.r[3 + k], other.r[6 + k]]);
        let (x, y, z) = (col(0), col(1), col(2));
        Self {
            r: [x[0], y[0], z[0], x[1], y[1], z[1], x[2], y[2], z[2]],
            t: self.back(sub(other.t, self.t)),
        }
    }
}

/// A place where they are near: seen from the first shape, the normal from the first to the second.
#[derive(Clone, Copy, Debug, Default)]
pub struct Near {
    /// The middle between both surfaces.
    pub at: [f64; 3],
    /// From the first shape to the second.
    pub normal: [f64; 3],
    /// How far there is to go. Below zero they stand in each other.
    pub dist: f64,
    /// What of each it is: a face, a side along some way, or a corner.
    pub what: [What; 2],
}

/// The piece of a surface that is nearest.
#[derive(Clone, Copy, Debug, Default)]
pub enum What { #[default] Corner, Side(V), Face }

/// Room for looking, so that nothing has to be made new in each step.
#[derive(Default)]
pub(crate) struct Room {
    found: Vec<Near>,
    stack: Vec<(u32, u32)>,
    kept: Vec<Near>,
    far: Vec<f64>,
}

/// The nearest point of a triangle, and which corner or side it is on: 0 to 2 a corner, 3 to 5 a side, 6 the inside.
fn nearest(p: V, a: V, b: V, c: V) -> (V, usize) {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, 0);
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return (b, 1);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return (add(a, mul(ab, d1 / (d1 - d3))), 3);
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return (c, 2);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return (add(a, mul(ac, d2 / (d2 - d6))), 5);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return (add(b, mul(sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)))), 4);
    }
    let k = 1.0 / (va + vb + vc);
    (add(a, add(mul(ab, vb * k), mul(ac, vc * k))), 6)
}

/// Both shapes, the second one as seen from the first.
struct Two<'a> {
    a: &'a Shape,
    b: &'a Shape,
    /// Where the second one stands, seen from the first, and the other way round.
    ab: Stand,
    ba: Stand,
    reach: f64,
    deep: f64,
    same: f64,
}

/// Nothing of a corner's surroundings reaches over the plane there. `up` looks away from the other shape.
#[inline]
fn stays(s: &Shape, v: usize, up: V) -> bool {
    let p = s.vert[v];
    s.near[s.near_adr[v] as usize..s.near_adr[v + 1] as usize].iter().all(|n| {
        let w = sub(s.vert[*n as usize], p);
        dot(w, up) >= -OVER * len(w)
    })
}

impl Two<'_> {
    /// A corner of `s` over a face of `o`. `to` brings it there, `back` brings directions home. Gives what is seen from `o`: the place
    /// on `o`, the way from there to the corner, and how far that is.
    fn corner(&self, s: &Shape, v: usize, o: &Shape, f: usize, to: &Stand, back: &Stand) -> Option<(V, V, f64, What)> {
        let p = to.point(s.vert[v]);
        let face = o.face[f];
        let [a, b, c] = face.map(|v| o.vert[v as usize]);
        let (q, part) = nearest(p, a, b, c);
        let way = sub(p, q);
        let thick = s.radius + o.radius;
        let l = len(way);
        if l > self.reach + thick {
            return None;
        }
        let n = o.normal[f];
        if n != [0.0; 3] {
            let up = dot(way, n);
            if part == 6 || len(sub(way, mul(n, up))) <= self.same {
                return (up >= -self.deep && stays(s, v, back.dir(n))).then_some((q, n, up - thick, What::Face));
            }
        }
        if l <= self.same {
            return None;
        }
        let d = mul(way, 1.0 / l);
        if dot(d, n) < -OVER {
            return None;
        }
        // nothing of `o` may reach over the plane at its side or corner either
        let under = |x: u32| {
            let w = sub(o.vert[x as usize], q);
            dot(w, d) <= OVER * len(w)
        };
        let holds = match part {
            0..=2 => {
                let v = face[part] as usize;
                o.near[o.near_adr[v] as usize..o.near_adr[v + 1] as usize].iter().all(|x| under(*x))
            }
            _ => {
                let k = part - 3;
                let far = o.across[f][k];
                under(face[(k + 2) % 3]) && (far < 0 || under(far as u32))
            }
        };
        let what = if part < 3 { What::Corner } else { What::Side(unit(sub(o.vert[face[(part - 2) % 3] as usize], o.vert[face[part - 3] as usize]))) };
        (holds && stays(s, v, back.dir(d))).then_some((q, d, l - thick, what))
    }

    /// A side of the first over a side of the second.
    fn side(&self, f: usize, i: usize, g: usize, j: usize) -> Option<Near> {
        let (fa, fb) = (self.a.face[f], self.b.face[g]);
        let at = |v: u32| self.ab.point(self.b.vert[v as usize]);
        let (p, p2) = (self.a.vert[fa[i] as usize], self.a.vert[fa[(i + 1) % 3] as usize]);
        let (q, q2) = (at(fb[j]), at(fb[(j + 1) % 3]));
        let (u, v, w) = (sub(p2, p), sub(q2, q), sub(p, q));
        let (uu, uv, vv, uw, vw) = (dot(u, u), dot(u, v), dot(v, v), dot(u, w), dot(v, w));
        let den = uu * vv - uv * uv;
        if den <= 1e-8 * uu * vv {
            return None;
        }
        let (s, t) = ((uv * vw - vv * uw) / den, (uu * vw - uv * uw) / den);
        if s <= 0.0 || s >= 1.0 || t <= 0.0 || t >= 1.0 {
            return None;
        }
        let (x, y) = (add(p, mul(u, s)), add(q, mul(v, t)));
        let gap = sub(y, x);
        let thick = self.a.radius + self.b.radius;
        if len(gap) > self.reach + thick {
            return None;
        }
        // which way is out: where the faces at both sides look
        let (na, nb) = (self.a.normal[f], self.ab.dir(self.b.normal[g]));
        let mut n = unit(cross(u, v));
        let out = |s: &Shape, f: usize, k: usize| {
            let far = s.across[f][k];
            if far < 0 { return [0.0; 3]; }
            // the face behind the side: from its far corner to the side, square to it
            let (a, b, c) = (s.vert[s.face[f][k] as usize], s.vert[s.face[f][(k + 1) % 3] as usize], s.vert[far as usize]);
            unit(cross(sub(a, b), sub(c, b)))
        };
        let (ma, mb) = (add(na, out(self.a, f, i)), add(nb, self.ab.dir(out(self.b, g, j))));
        let way = dot(n, sub(ma, mb));
        let turned = if way.abs() > 1e-9 { way < 0.0 } else { dot(n, gap) < 0.0 };
        if turned {
            n = mul(n, -1.0);
        }
        let d = dot(gap, n);
        if d < -self.deep || d > self.reach + thick {
            return None;
        }
        // neither reaches over the plane between them
        let under = |c: V, from: V, up: f64| {
            let w = sub(c, from);
            dot(w, n) * up <= OVER * len(w)
        };
        let own = |k: i32| k < 0 || under(self.a.vert[k as usize], x, 1.0);
        let others = |k: i32| k < 0 || under(at(k as u32), y, -1.0);
        let far = |f: [u32; 3], k: usize| f[(k + 2) % 3] as i32;
        if !(own(far(fa, i)) && own(self.a.across[f][i]) && others(far(fb, j)) && others(self.b.across[g][j])) {
            return None;
        }
        let (x, y) = (add(x, mul(n, self.a.radius)), sub(y, mul(n, self.b.radius)));
        Some(Near { at: mul(add(x, y), 0.5), normal: n, dist: d - thick, what: [What::Side(unit(u)), What::Side(unit(v))] })
    }

    fn faces(&self, f: usize, g: usize, found: &mut Vec<Near>) {
        let (sa, sb) = (self.a.speaks[f], self.b.speaks[g]);
        for k in 0..3 {
            if sb >> k & 1 == 1 {
                // a corner of the second over the first
                if let Some((q, up, d, what)) = self.corner(self.b, self.b.face[g][k] as usize, self.a, f, &self.ab, &self.ba) {
                    found.push(Near { at: add(q, mul(up, self.a.radius + 0.5 * d)), normal: up, dist: d, what: [what, What::Corner] });
                }
            }
            if sa >> k & 1 == 1
                && let Some((q, up, d, what)) = self.corner(self.a, self.a.face[f][k] as usize, self.b, g, &self.ba, &self.ab)
            {
                let at = add(q, mul(up, self.b.radius + 0.5 * d));
                found.push(Near { at: self.ab.point(at), normal: mul(self.ab.dir(up), -1.0), dist: d, what: [What::Corner, if let What::Side(e) = what { What::Side(self.ab.dir(e)) } else { what }] });
            }
        }
        if sa >> 3 != 0 && sb >> 3 != 0 {
            for i in 0..3 {
                for j in 0..3 {
                    if sa >> (3 + i) & 1 == 1 && sb >> (3 + j) & 1 == 1 {
                        found.extend(self.side(f, i, g, j));
                    }
                }
            }
        }
    }

    /// Two boxes are too far from each other.
    #[inline]
    fn apart(&self, a: &Node, b: &Node, reach: f64) -> bool {
        let c = sub(self.ab.point(b.middle), a.middle);
        let r = &self.ab.r;
        for k in 0..3 {
            let h = r[3 * k].abs() * b.half[0] + r[3 * k + 1].abs() * b.half[1] + r[3 * k + 2].abs() * b.half[2];
            if c[k].abs() > a.half[k] + h + reach {
                return true;
            }
        }
        for k in 0..3 {
            let h = r[k].abs() * a.half[0] + r[3 + k].abs() * a.half[1] + r[6 + k].abs() * a.half[2];
            let d = r[k] * c[0] + r[3 + k] * c[1] + r[6 + k] * c[2];
            if d.abs() > b.half[k] + h + reach {
                return true;
            }
        }
        false
    }

    fn look(&self, room: &mut Room) {
        let reach = self.reach + self.a.radius + self.b.radius;
        room.found.clear();
        room.stack.clear();
        room.stack.push((0, 0));
        while let Some((i, j)) = room.stack.pop() {
            let (a, b) = (&self.a.node[i as usize], &self.b.node[j as usize]);
            if self.apart(a, b, reach) {
                continue;
            }
            if a.leaf && b.leaf {
                self.faces(a.child[0] as usize, b.child[0] as usize, &mut room.found);
                if room.found.len() >= MOST {
                    return;
                }
            } else if b.leaf || !a.leaf && dot(a.half, a.half) >= dot(b.half, b.half) {
                room.stack.push((a.child[1], j));
                room.stack.push((a.child[0], j));
            } else {
                room.stack.push((i, b.child[1]));
                room.stack.push((i, b.child[0]));
            }
        }
    }
}

/// Keeps the places that matter most, no more than `most` of them: the nearest first, then those that say something new by where they
/// are or by where they push.
fn choose(room: &mut Room, most: usize, reach: f64, size: f64, same: f64) {
    let Room { found, kept, far, .. } = room;
    kept.clear();
    found.sort_unstable_by(|a, b| {
        a.dist
            .total_cmp(&b.dist)
            .then(a.at[0].total_cmp(&b.at[0]))
            .then(a.at[1].total_cmp(&b.at[1]))
            .then(a.at[2].total_cmp(&b.at[2]))
    });
    if found.is_empty() {
        return;
    }
    let mut spread = 0.0_f64;
    for f in &*found {
        spread = spread.max(len(sub(f.at, found[0].at)));
    }
    let scale = 1.0 / spread.max(1e-3 * size).max(same);
    far.clear();
    far.resize(found.len(), f64::INFINITY);
    let mut next = 0;
    while kept.len() < most {
        let k = found[next];
        kept.push(k);
        far[next] = -1.0;
        let mut best = (0.0, usize::MAX);
        for (i, f) in found.iter().enumerate() {
            if far[i] < 0.0 {
                continue;
            }
            let d = sub(f.at, k.at);
            let m = sub(f.normal, k.normal);
            let (d2, m2) = (dot(d, d), dot(m, m));
            if d2 <= same * same * 100.0 && m2 < 1e-6 {
                far[i] = -1.0;
                continue;
            }
            far[i] = far[i].min(d2 * scale * scale + 0.25 * m2);
            // what is still far away can wait
            let worth = far[i] * (1.0 - 0.9 * (f.dist.max(0.0) / reach).min(1.0));
            if worth > best.0 {
                best = (worth, i);
            }
        }
        if best.1 == usize::MAX {
            break;
        }
        next = best.1;
    }
}

/// All places where two shapes are nearer to each other than `reach`, seen from where the first one stands. Slow: it makes room each
/// time.
#[must_use]
pub fn near(a: &Shape, a_at: ([f64; 9], [f64; 3]), b: &Shape, b_at: ([f64; 9], [f64; 3]), reach: f64, most: usize) -> Vec<Near> {
    places(a, a_at, b, b_at, reach, most, &mut Room::default())
}
/// The same without making room each time.
pub(crate) fn places(a: &Shape, a_at: ([f64; 9], [f64; 3]), b: &Shape, b_at: ([f64; 9], [f64; 3]), reach: f64, most: usize, room: &mut Room) -> Vec<Near> {
    let (sa, sb) = (Stand { r: a_at.0, t: a_at.1 }, Stand { r: b_at.0, t: b_at.1 });
    run(a, &sa, b, &sb, reach, most, room);
    room.kept.iter().map(|k| Near { at: sa.point(k.at), normal: sa.dir(k.normal), dist: k.dist, what: k.what.map(|w| if let What::Side(e) = w { What::Side(sa.dir(e)) } else { w }) }).collect()
}

fn run(a: &Shape, sa: &Stand, b: &Shape, sb: &Stand, reach: f64, most: usize, room: &mut Room) {
    let size = a.size.min(b.size);
    let two = Two { a, b, ab: sa.see(sb), ba: sb.see(sa), reach, deep: DEEP * size, same: SAME * size };
    two.look(room);
    choose(room, most, reach.max(two.same), size, two.same);
}

/// Whether two shapes stand in each other already, deeper than what counts as touching: a screw drawn without its hole, a press fit.
#[must_use]
pub fn stands_in(a: &Shape, a_at: ([f64; 9], [f64; 3]), b: &Shape, b_at: ([f64; 9], [f64; 3])) -> bool {
    let (sa, sb) = (Stand { r: a_at.0, t: a_at.1 }, Stand { r: b_at.0, t: b_at.1 });
    let size = a.size.min(b.size);
    let deep = IN * size;
    let two = Two { a, b, ab: sa.see(&sb), ba: sb.see(&sa), reach: 0.0, deep, same: SAME * size };
    let mut stack = vec![(0_u32, 0_u32)];
    let tri = |s: &Shape, f: usize| s.face[f].map(|v| s.vert[v as usize]);
    // a side of the one that goes well through a face of the other
    let through = |x: [V; 3], y: [V; 3], n: V, o: &Shape, g: usize| {
        (0..3).any(|k| {
            let (p, q) = (x[k], x[(k + 1) % 3]);
            let (u, v) = (dot(sub(p, y[0]), n), dot(sub(q, y[0]), n));
            if u.min(v) > -deep || u.max(v) < deep {
                return false;
            }
            let at = add(p, mul(sub(q, p), u / (u - v)));
            if len(sub(at, nearest(at, y[0], y[1], y[2]).0)) > SAME * size {
                return false;
            }
            // right beside an edge it is only that edge that it presses into
            (0..3).all(|k| {
                let (a, b) = (y[k], y[(k + 1) % 3]);
                let far = o.across[g][k];
                let flat = far >= 0 && dot(sub(o.vert[far as usize], o.vert[o.face[g][k] as usize]), o.normal[g]).abs() < SAME * size;
                let w = cross(sub(q, p), sub(b, a));
                flat || dot(sub(a, p), unit(w)).abs() > deep
            })
        })
    };
    while let Some((i, j)) = stack.pop() {
        let (na, nb) = (&a.node[i as usize], &b.node[j as usize]);
        if two.apart(na, nb, a.radius + b.radius) {
            continue;
        }
        if na.leaf && nb.leaf {
            let (f, g) = (na.child[0] as usize, nb.child[0] as usize);
            let (x, y) = (tri(a, f), tri(b, g).map(|v| two.ab.point(v)));
            if a.radius + b.radius > 0.0 {
                let l = (0..3).map(|k| len(sub(y[k], nearest(y[k], x[0], x[1], x[2]).0)).min(len(sub(x[k], nearest(x[k], y[0], y[1], y[2]).0)))).fold(f64::INFINITY, f64::min);
                if l < a.radius + b.radius - deep {
                    return true;
                }
            }
            let (n, m) = (a.normal[f], two.ab.dir(b.normal[g]));
            // each has to reach well to both sides of the other, or they only touch along an edge
            let crosses = |x: [V; 3], y: [V; 3], n: V| {
                let d = x.map(|v| dot(sub(v, y[0]), n));
                d.iter().any(|d| *d < -deep) && d.iter().any(|d| *d > deep)
            };
            if crosses(x, y, m) && crosses(y, x, n) && (through(x, y, m, b, g) || through(y, x, n, a, f)) {
                return true;
            }
        } else if nb.leaf || !na.leaf && dot(na.half, na.half) >= dot(nb.half, nb.half) {
            stack.extend([(na.child[0], j), (na.child[1], j)]);
        } else {
            stack.extend([(i, nb.child[0]), (i, nb.child[1])]);
        }
    }
    // no surface cuts the other, but the one can be all inside of the other
    inside(b, two.ba.point(a.vert[0])) > deep || inside(a, two.ab.point(b.vert[0])) > deep
}

/// How deep a point is inside of a closed surface, 0 outside of it.
fn inside(s: &Shape, p: V) -> f64 {
    let (mut turns, mut near) = (0.0, f64::INFINITY);
    let n = &s.node[0];
    if (0..3).any(|k| (p[k] - n.middle[k]).abs() > n.half[k]) {
        return 0.0;
    }
    for f in &s.face {
        let v = f.map(|v| s.vert[v as usize]);
        near = near.min(len(sub(p, nearest(p, v[0], v[1], v[2]).0)));
        // how much of the sky around the point this face covers
        let [a, b, c] = v.map(|v| sub(v, p));
        let (la, lb, lc) = (len(a), len(b), len(c));
        turns += 2.0 * dot(a, cross(b, c)).atan2(la * lb * lc + dot(a, b) * lc + dot(b, c) * la + dot(c, a) * lb);
    }
    if turns.abs() > std::f64::consts::TAU { near } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

    fn turned(axis: V, angle: f64) -> [f64; 9] {
        let [x, y, z] = unit(axis);
        let (s, c) = angle.sin_cos();
        let k = 1.0 - c;
        [
            c + x * x * k, x * y * k - z * s, x * z * k + y * s,
            y * x * k + z * s, c + y * y * k, y * z * k - x * s,
            z * x * k - y * s, z * y * k + x * s, c + z * z * k,
        ]
    }
    /// A tube along z with `n` sides.
    fn tube(inner: f64, outer: f64, half: f64, n: u32) -> Shape {
        let mut v = vec![];
        for i in 0..n {
            let (s, c) = (std::f64::consts::TAU * f64::from(i) / f64::from(n)).sin_cos();
            for (r, z) in [(inner, -half), (outer, -half), (outer, half), (inner, half)] {
                v.push([r * c, r * s, z]);
            }
        }
        let mut f = vec![];
        for i in 0..n {
            let j = (i + 1) % n;
            for k in 0..4 {
                let (a, b) = (4 * i + k, 4 * i + (k + 1) % 4);
                let (c, d) = (4 * j + k, 4 * j + (k + 1) % 4);
                f.extend([[a, c, b], [b, c, d]]);
            }
        }
        surface(&v, &f).unwrap()
    }

    #[test]
    fn a_box_on_a_box_stands_on_four_corners() {
        let (small, big) = (block([0.1, 0.2, 0.05]), block([1.0, 1.0, 0.5]));
        let c = near(&big, (HOME, [0.0; 3]), &small, (turned([0.0, 0.0, 1.0], 0.3), [0.1, 0.0, 0.551]), 0.01, 50);
        assert_eq!(c.len(), 4, "{c:?}");
        for k in &c {
            assert!((k.dist - 0.001).abs() < 1e-12 && (k.normal[2] - 1.0).abs() < 1e-12 && (k.at[2] - 0.5005).abs() < 1e-12);
        }
    }

    #[test]
    fn a_box_over_the_edge_stands_on_the_piece_they_share() {
        let (small, big) = (block([0.2, 0.1, 0.05]), block([1.0, 1.0, 0.5]));
        // half of it sticks out: two of its corners, and two places where its sides cross the edge
        let c = near(&big, (HOME, [0.0; 3]), &small, (HOME, [1.0, 0.0, 0.55]), 0.001, 50);
        assert_eq!(c.len(), 4, "{c:?}");
        for x in [0.8, 1.0] {
            for y in [-0.1, 0.1] {
                assert!(c.iter().any(|k| len(sub(k.at, [x, y, 0.5])) < 1e-9 && k.normal[2] > 0.999_999), "{x} {y}: {c:?}");
            }
        }
        // the very same box on top of itself, side on side
        let c = near(&big, (HOME, [0.0; 3]), &big, (HOME, [0.0, 0.0, 1.0]), 0.001, 50);
        assert_eq!(c.len(), 4, "{c:?}");
        assert!(c.iter().all(|k| k.normal[2] > 0.999_999));
    }

    #[test]
    fn what_stands_in_each_other_is_found() {
        let (big, small, ring, pin) = (block([1.0; 3]), block([0.1; 3]), tube(0.010, 0.020, 0.005, 48), tube(0.001, 0.009, 0.03, 48));
        let at = |x: f64, y: f64, z: f64| (HOME, [x, y, z]);
        let is = |a: &Shape, b: &Shape, p: ([f64; 9], V)| stands_in(a, at(0.0, 0.0, 0.0), b, p) && stands_in(b, p, a, at(0.0, 0.0, 0.0));
        assert!(is(&big, &small, at(0.3, 0.2, 0.0)), "all inside");
        assert!(is(&big, &small, at(1.0, 0.0, 0.0)) && is(&big, &small, at(1.09, 0.95, 0.0)), "half inside");
        assert!(is(&ring, &pin, at(0.004, 0.0, 0.0)), "a pin beside its hole");
        for p in [at(1.1, 0.0, 0.0), at(1.1, 1.1, 0.2), at(1.0999, 0.0, 0.0), at(1.2, 0.0, 0.0)] {
            assert!(!stands_in(&big, at(0.0, 0.0, 0.0), &small, p) && !stands_in(&small, p, &big, at(0.0, 0.0, 0.0)), "{p:?}");
        }
        assert!(!stands_in(&big, at(0.0, 0.0, 0.0), &big, at(0.0, 0.0, 2.0)));
        assert!(!stands_in(&ring, at(0.0, 0.0, 0.0), &pin, at(0.0005, 0.0, 0.0)), "a pin in its hole");
        assert!(is(&big, &round([0.0; 3], [0.0; 3], 0.1), at(1.05, 0.0, 0.0)) && !is(&big, &round([0.0; 3], [0.0; 3], 0.1), at(1.1, 0.0, 0.0)));
    }

    #[test]
    fn a_hole_stays_open() {
        let (ring, pin) = (tube(0.010, 0.020, 0.005, 48), tube(0.001, 0.009, 0.03, 48));
        assert!(near(&ring, (HOME, [0.0; 3]), &pin, (HOME, [0.0; 3]), 5e-4, 50).is_empty());
        // moved to one side it is stopped there, and only there
        let c = near(&ring, (HOME, [0.0; 3]), &pin, (HOME, [9e-4, 0.0, 0.0]), 2e-4, 50);
        assert!(!c.is_empty());
        for k in &c {
            assert!(k.normal[0] < -0.8 && k.at[0] > 0.008 && k.at[2].abs() < 0.005 + 1e-9, "{k:?}");
        }
        // the flat sides of the hole are a little nearer than its corners
        assert!((c[0].dist - 1e-4).abs() < 1e-6, "{c:?}");
        // a ball falls through it, a larger one lies on its rim
        let ball = |r| round([0.0; 3], [0.0; 3], r);
        assert!(near(&ring, (HOME, [0.0; 3]), &ball(0.009), (HOME, [0.0; 3]), 5e-4, 50).is_empty());
        let z = 0.005 + (0.012_f64.powi(2) - 0.01 * 0.01).sqrt();
        let c = near(&ring, (HOME, [0.0; 3]), &ball(0.012), (HOME, [0.0, 0.0, z]), 1e-3, 50);
        assert!(c.len() >= 8 && c.iter().all(|k| k.dist.abs() < 3e-5 && k.normal[2] > 0.3), "{c:?}");
    }

    #[test]
    fn round_things_are_as_far_as_they_are() {
        let ball = round([0.0; 3], [0.0; 3], 0.1);
        let rod = round([-1.0, 0.0, 0.0], [1.0, 0.0, 0.0], 0.05);
        let c = near(&ball, (HOME, [0.0; 3]), &ball, (HOME, [0.0, 0.0, 0.21]), 0.02, 50);
        assert!(c.len() == 1 && (c[0].dist - 0.01).abs() < 1e-12 && c[0].normal[2] > 0.999 && (c[0].at[2] - 0.105).abs() < 1e-12, "{c:?}");
        let c = near(&rod, (HOME, [0.0; 3]), &rod, (turned([0.0, 0.0, 1.0], 1.0), [0.0, 0.0, 0.101]), 0.02, 50);
        assert!(c.len() == 1 && (c[0].dist - 0.001).abs() < 1e-12 && c[0].normal[2] > 0.999, "{c:?}");
        let c = near(&rod, (HOME, [0.0; 3]), &ball, (HOME, [0.5, 0.16, 0.0]), 0.02, 50);
        assert!(c.len() == 1 && (c[0].dist - 0.01).abs() < 1e-12 && c[0].normal[1] > 0.999, "{c:?}");
    }

    /// The nearest of all places is as far as every point of the one is from the other, for bodies that stand anyhow.
    #[test]
    fn the_nearest_place_is_the_nearest() {
        let mut seed = 7_u64;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f64 / (1_u64 << 53) as f64
        };
        let shapes = [block([0.1, 0.2, 0.3]), tube(0.1, 0.2, 0.1, 12), tube(0.05, 0.3, 0.02, 9), block([0.3, 0.3, 0.02])];
        let least = |a: &Shape, sa: &Stand, b: &Shape, sb: &Stand| {
            // every pair of sides, and every corner over every face
            let mut m = f64::INFINITY;
            let t = |s: &Shape, p: &Stand, f: usize| s.face[f].map(|v| p.point(s.vert[v as usize]));
            for f in 0..a.face.len() {
                for g in 0..b.face.len() {
                    let (x, y) = (t(a, sa, f), t(b, sb, g));
                    // a side of the one through a face of the other: they cut each other
                    let through = |x: &[V; 3], y: &[V; 3]| {
                        let n = cross(sub(y[1], y[0]), sub(y[2], y[0]));
                        (0..3).any(|k| {
                            let (p, u) = (x[k], sub(x[(k + 1) % 3], x[k]));
                            let r = dot(sub(y[0], p), n) / dot(u, n);
                            let q = add(p, mul(u, r));
                            r > 0.0 && r < 1.0 && len(sub(q, nearest(q, y[0], y[1], y[2]).0)) < 1e-9
                        })
                    };
                    if through(&x, &y) || through(&y, &x) {
                        return 0.0;
                    }
                    for k in 0..3 {
                        m = m.min(len(sub(x[k], nearest(x[k], y[0], y[1], y[2]).0))).min(len(sub(y[k], nearest(y[k], x[0], x[1], x[2]).0)));
                        for l in 0..3 {
                            let (p, u, q, v) = (x[k], sub(x[(k + 1) % 3], x[k]), y[l], sub(y[(l + 1) % 3], y[l]));
                            let w = sub(p, q);
                            let den = dot(u, u) * dot(v, v) - dot(u, v).powi(2);
                            if den > 1e-14 {
                                let s = ((dot(u, v) * dot(v, w) - dot(v, v) * dot(u, w)) / den).clamp(0.0, 1.0);
                                let r = (dot(v, add(w, mul(u, s))) / dot(v, v)).clamp(0.0, 1.0);
                                m = m.min(len(sub(add(p, mul(u, s)), add(q, mul(v, r)))));
                            }
                        }
                    }
                }
            }
            m
        };
        let mut seen = 0;
        for i in 0..400 {
            let (a, b) = (&shapes[i % 4], &shapes[(i / 4) % 4]);
            let at = |r: &mut dyn FnMut() -> f64, d: f64| Stand { r: turned([r() - 0.5, r() - 0.5, r() - 0.5], 6.0 * r()), t: [d * (r() - 0.5), d * (r() - 0.5), d * (r() - 0.5)] };
            let (sa, sb) = (at(&mut rnd, 0.0), at(&mut rnd, 1.4));
            // those that cut each other are no question for this
            let true_one = least(a, &sa, b, &sb);
            if true_one < 0.004 {
                continue;
            }
            let c = near(a, (sa.r, sa.t), b, (sb.r, sb.t), 0.2, 4096);
            if true_one > 0.19 {
                continue;
            }
            seen += 1;
            assert!(!c.is_empty(), "{i}: {true_one}");
            assert!((c[0].dist - true_one).abs() < 1e-9, "{i}: {} is not {true_one}", c[0].dist);
        }
        assert!(seen > 80, "{seen}");
    }
}
