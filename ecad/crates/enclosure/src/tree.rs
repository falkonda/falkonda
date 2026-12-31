//! Triangles, sorted so that rays find theirs quickly.

pub type P = [f64; 3];

pub fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn mul(a: P, k: f64) -> P {
    a.map(|v| v * k)
}

pub fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: P, b: P) -> P {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn length(a: P) -> f64 {
    dot(a, a).sqrt()
}

pub fn unit(a: P) -> P {
    mul(a, 1.0 / length(a).max(1e-30))
}

/// `from`, so far along `way`.
pub fn along(from: P, way: P, far: f64) -> P {
    add(from, mul(way, far))
}

/// A box, by its smallest and its largest corner.
pub type Room = [P; 2];
pub const NOWHERE: Room = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];

pub fn with(r: Room, p: P) -> Room {
    [std::array::from_fn(|i| r[0][i].min(p[i])), std::array::from_fn(|i| r[1][i].max(p[i]))]
}

pub fn both(a: Room, b: Room) -> Room {
    with(with(a, b[0]), b[1])
}

pub fn grown(r: Room, by: f64) -> Room {
    [r[0].map(|v| v - by), r[1].map(|v| v + by)]
}

pub fn meet(a: Room, b: Room) -> bool {
    (0..3).all(|i| a[0][i] <= b[1][i] && b[0][i] <= a[1][i])
}

pub fn size(r: Room) -> P {
    sub(r[1], r[0])
}

pub fn middle(r: Room) -> P {
    mul(add(r[0], r[1]), 0.5)
}

#[derive(Clone, Copy, Debug)]
pub struct Triangle {
    pub corners: [P; 3],
    /// What it belongs to.
    pub of: u32,
}

impl Triangle {
    pub fn room(&self) -> Room {
        self.corners.iter().fold(NOWHERE, |r, p| with(r, *p))
    }

    /// Twice as long as its area is large.
    pub fn normal(&self) -> P {
        let [a, b, c] = self.corners;
        cross(sub(b, a), sub(c, a))
    }
}

/// Where a ray meets a triangle.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hit {
    pub far: f64,
    pub of: u32,
    /// Which triangle of the tree.
    pub on: u32,
    /// Whether it goes in there, by the way the triangle turns.
    pub is_in: bool,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    room: Room,
    /// The first triangle, or the second child; the first child is the next node.
    at: u32,
    /// How many triangles, or 0 if it has children.
    count: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Tree {
    pub triangles: Vec<Triangle>,
    nodes: Vec<Node>,
}

/// So many triangles stay together.
const FEW: usize = 4;

impl Tree {
    pub fn new(mut triangles: Vec<Triangle>) -> Tree {
        triangles.retain(|t| length(t.normal()) > 1e-12 && t.corners.iter().flatten().all(|v| v.is_finite()));
        let mut nodes = Vec::with_capacity(triangles.len());
        if !triangles.is_empty() {
            split(&mut triangles, 0, &mut nodes);
        }
        Tree { triangles, nodes }
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn room(&self) -> Room {
        self.nodes.first().map_or(NOWHERE, |n| n.room)
    }

    /// Calls `take` for each triangle that the ray meets less than `most` away. `take` gives the new `most`.
    fn walk(&self, from: P, way: P, mut most: f64, mut take: impl FnMut(Hit) -> f64) {
        if self.nodes.is_empty() {
            return;
        }
        let turned = way.map(|v| 1.0 / v);
        let mut open = [0u32; 64];
        let mut count = 1;
        while count > 0 {
            count -= 1;
            let i = open[count] as usize;
            let node = &self.nodes[i];
            let (mut near, mut far) = (0.0f64, most);
            for k in 0..3 {
                if way[k] == 0.0 {
                    if from[k] < node.room[0][k] || from[k] > node.room[1][k] {
                        far = -1.0;
                    }
                    continue;
                }
                let (a, b) = ((node.room[0][k] - from[k]) * turned[k], (node.room[1][k] - from[k]) * turned[k]);
                near = near.max(a.min(b));
                far = far.min(a.max(b));
            }
            if near > far + 1e-9 {
                continue;
            }
            if node.count == 0 {
                if count + 2 <= open.len() {
                    open[count] = node.at;
                    open[count + 1] = i as u32 + 1;
                    count += 2;
                }
                continue;
            }
            for on in node.at..node.at + node.count {
                let t = &self.triangles[on as usize];
                if let Some((far, is_in)) = meets(t, from, way)
                    && far < most
                {
                    most = take(Hit { far, of: t.of, on, is_in });
                }
            }
        }
    }

    /// The first triangle on the way.
    pub fn first(&self, from: P, way: P, most: f64) -> Option<Hit> {
        let mut out = None;
        self.walk(from, way, most, |h| {
            out = Some(h);
            h.far
        });
        out
    }

    /// All triangles on the way, the nearest first.
    pub fn all(&self, from: P, way: P, most: f64) -> Vec<Hit> {
        let mut out = Vec::new();
        self.walk(from, way, most, |h| {
            out.push(h);
            most
        });
        out.sort_by(|a, b| a.far.total_cmp(&b.far));
        out
    }

    /// Whether any triangle comes near a box.
    pub fn touches(&self, room: Room) -> bool {
        let mut open = vec![0u32];
        while let Some(i) = open.pop() {
            let Some(node) = self.nodes.get(i as usize).filter(|n| meet(n.room, room)) else { continue };
            if node.count == 0 {
                open.extend([node.at, i + 1]);
            } else if self.triangles[node.at as usize..(node.at + node.count) as usize].iter().any(|t| meet(t.room(), room)) {
                return true;
            }
        }
        false
    }

    /// The pieces of a ray that are inside of something, by its number: from where to where. Something whose surface
    /// is not closed gives wrong ones, so what goes in but never out counts for nothing.
    pub fn inside(&self, from: P, way: P, most: f64) -> Vec<(u32, f64, f64)> {
        let mut open: Vec<(u32, f64)> = Vec::new();
        let mut out: Vec<(u32, f64, f64)> = Vec::new();
        let mut last: Vec<(u32, f64, bool)> = Vec::new();
        for h in self.all(from, way, most) {
            // An edge between two triangles is met twice.
            if last.iter().any(|l| l.0 == h.of && l.2 == h.is_in && h.far - l.1 < 1e-6) {
                continue;
            }
            last.retain(|l| h.far - l.1 < 1e-6);
            last.push((h.of, h.far, h.is_in));
            match open.iter().position(|o| o.0 == h.of) {
                Some(i) => {
                    let (of, start) = open.swap_remove(i);
                    if h.far > start {
                        out.push((of, start, h.far));
                    }
                }
                None => open.push((h.of, h.far)),
            }
        }
        out.sort_by(|a, b| a.1.total_cmp(&b.1));
        out
    }
}

fn split(all: &mut [Triangle], first: u32, nodes: &mut Vec<Node>) {
    let room = all.iter().fold(NOWHERE, |r, t| both(r, t.room()));
    let own = nodes.len();
    nodes.push(Node { room, at: first, count: all.len() as u32 });
    if all.len() <= FEW {
        return;
    }
    let center = |t: &Triangle, k: usize| t.corners[0][k] + t.corners[1][k] + t.corners[2][k];
    let spread = all.iter().fold(NOWHERE, |r, t| with(r, std::array::from_fn(|k| center(t, k))));
    let wide = size(spread);
    let k = (0..3).max_by(|&a, &b| wide[a].total_cmp(&wide[b])).unwrap_or(0);
    let half = all.len() / 2;
    all.select_nth_unstable_by(half, |a, b| center(a, k).total_cmp(&center(b, k)));
    let (a, b) = all.split_at_mut(half);
    split(a, first, nodes);
    let second = nodes.len() as u32;
    split(b, first + half as u32, nodes);
    nodes[own].at = second;
    nodes[own].count = 0;
}

fn meets(t: &Triangle, from: P, way: P) -> Option<(f64, bool)> {
    let [a, b, c] = t.corners;
    let (u, v) = (sub(b, a), sub(c, a));
    let p = cross(way, v);
    let size = dot(u, p);
    if size.abs() < 1e-14 {
        return None;
    }
    let s = sub(from, a);
    let x = dot(s, p) / size;
    let q = cross(s, u);
    let y = dot(way, q) / size;
    let far = dot(v, q) / size;
    (x >= 0.0 && y >= 0.0 && x + y <= 1.0 && far >= 0.0).then_some((far, size > 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(at: P, side: f64, of: u32) -> Vec<Triangle> {
        let corner = |i: usize| -> P { std::array::from_fn(|k| at[k] + if i >> k & 1 == 1 { side } else { 0.0 }) };
        let faces = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let cut = |[a, b, c, d]: [usize; 4]| [[a, b, c], [a, c, d]].map(|t| Triangle { corners: t.map(corner), of });
        faces.into_iter().flat_map(cut).collect()
    }

    #[test]
    fn rays_go_through_boxes() {
        let mut all = cube([0.0; 3], 1.0, 0);
        all.extend(cube([3.0, 0.0, 0.0], 2.0, 1));
        let tree = Tree::new(all);
        // Right through an edge between two triangles as well.
        for (y, z) in [(0.5, 0.5), (0.3, 0.6), (0.25, 0.25)] {
            let inside = tree.inside([-1.0, y, z], [1.0, 0.0, 0.0], 100.0);
            assert_eq!(inside, [(0, 1.0, 2.0), (1, 4.0, 6.0)]);
        }
        let hit = tree.first([-1.0, 0.3, 0.6], [1.0, 0.0, 0.0], 100.0).unwrap();
        assert_eq!((hit.far, hit.of, hit.is_in), (1.0, 0, true));
        assert!(tree.first([-1.0, 1.5, 1.5], [1.0, 0.0, 0.0], 3.9).is_none());
        assert!(tree.touches([[2.9, 0.0, 0.0], [3.0, 1.0, 1.0]]) && !tree.touches([[1.1, 0.0, 0.0], [2.9, 1.0, 1.0]]));
    }
}
