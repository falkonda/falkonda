//! A box as a body, for the tests.
use app_stage::mesh::{Mesh, corner};
use app_stage::touch::{Skin, Under};
use kern_math::Vec3;
use std::sync::Arc;

pub fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }
pub fn block(lo: [f64; 3], hi: [f64; 3]) -> Skin {
    let (mut c, mut t) = (vec![], vec![]);
    for (f, (n, up)) in [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0), (2, 1.0), (2, -1.0f64)].into_iter().enumerate() {
        let (i, j) = ((n + 1) % 3, (n + 2) % 3);
        let k = c.len() as u32;
        for (a, b) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
            let mut p = [0.0; 3];
            (p[n], p[i], p[j]) = (if up > 0.0 { hi[n] } else { lo[n] }, if a == 1 { hi[i] } else { lo[i] }, if b == 1 { hi[j] } else { lo[j] });
            let mut d = [0.0; 3];
            d[n] = up;
            c.push(corner(v(p[0], p[1], p[2]), v(d[0], d[1], d[2]), f as u32));
        }
        t.extend(if up > 0.0 { [[k, k + 1, k + 2], [k, k + 2, k + 3]] } else { [[k, k + 2, k + 1], [k, k + 3, k + 2]] });
    }
    Skin { mesh: Arc::new(Mesh::new(c, t, 6, vec![])), under: Arc::new(vec![(Under::Flat, false); 6]), chord: 0.0 }
}
