//! From where one looks.

use ecad_space::vector::{V, cross, mul, normal, sub};

#[derive(Clone, PartialEq, Debug)]
pub struct View {
    pub name: String,
    /// What it turns around.
    pub middle: V,
    /// From the camera to the middle, of length 1.
    pub ahead: V,
    pub up: V,
    pub distance: f32,
    /// How much it sees, in degrees across the shorter side.
    pub angle: f32,
}

impl View {
    pub fn eye(&self) -> V {
        sub(self.middle, mul(self.ahead, self.distance))
    }

    /// To the left, up and ahead. In this order they go into a PDF.
    pub fn axes(&self) -> [V; 3] {
        let left = normal(cross(self.up, self.ahead));
        [left, cross(self.ahead, left), self.ahead]
    }

    /// Looks at something with these points and this box around it, as near as a picture of this shape allows.
    pub fn looking(name: &str, points: &[V], room: [V; 2], [width, height]: [f32; 2], ahead: V, up: V) -> View {
        const ANGLE: f32 = 25.0;
        let middle: V = std::array::from_fn(|i| (room[0][i] + room[1][i]) / 2.0);
        let mut v = View { name: name.to_owned(), middle, ahead: normal(ahead), up, distance: 1.0, angle: ANGLE };
        let axes = v.axes();
        let reach = (ANGLE.to_radians() / 2.0).tan();
        let shape = [width / width.min(height), height / width.min(height)];
        for p in points {
            let corner = sub(*p, middle);
            let [x, y, z] = axes.map(|a| ecad_space::vector::dot(a, corner));
            let most = (x.abs() / shape[0]).max(y.abs() / shape[1]);
            v.distance = v.distance.max(most / reach * 1.06 - z);
        }
        v
    }

    /// The usual ones for something with these points and this box around it, on a picture of this shape.
    pub fn usual(points: &[V], room: [V; 2], size: [f32; 2]) -> Vec<View> {
        let one = |name: &str, ahead: V, up: V| View::looking(name, points, room, size, ahead, up);
        let high = [0.0, 0.0, 1.0];
        vec![
            one("Front, at an angle", [-0.35, 0.75, -0.85], high),
            one("Front", [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
            one("Back", [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
            one("Back, at an angle", [0.35, 0.75, 0.85], mul(high, -1.0)),
            one("From the side", [0.0, 1.0, 0.0], high),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_as_the_format_wants() {
        let room = [[-20.0, -10.0, -1.0], [20.0, 10.0, 3.0]];
        let all = View::usual(&room, room, [16.0, 9.0]);
        let near = |a: V, b: V| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5);
        // The published example for a look from above has left, up and ahead like this.
        let [left, up, ahead] = all[1].axes();
        assert!(near(left, [-1.0, 0.0, 0.0]) && near(up, [0.0, 1.0, 0.0]) && near(ahead, [0.0, 0.0, -1.0]));
        assert!(all[1].eye()[2] > 0.0);
        // From behind, right and left change places.
        assert!(near(all[2].axes()[0], [1.0, 0.0, 0.0]));
    }
}
