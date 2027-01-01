//! From where one looks.

use ecad_space::vector::{V, add, cross, dot, mul, normal, sub};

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

    /// From any side, close to what is there: turned to the left by `turn` degrees, from `tilt` degrees above it. 90 is
    /// straight from above and -90 from below. Also says how wide the picture should be for a height of 1.
    pub fn from(points: &[V], room: [V; 2], turn: f32, tilt: f32) -> (View, f32) {
        View::through(points, room, turn, tilt, 25.0)
    }

    /// The same through a lens that sees so many degrees. Few of them look from far away, so that all is seen flat.
    pub fn through(points: &[V], room: [V; 2], turn: f32, tilt: f32, lens: f32) -> (View, f32) {
        let (sin, cos) = turn.to_radians().sin_cos();
        let (down, level) = tilt.clamp(-90.0, 90.0).to_radians().sin_cos();
        let level = if level < 1e-4 { 0.0 } else { level };
        let ahead = normal([sin * level, cos * level, -down]);
        // Seen from straight above, what is far away lies at the top.
        let up = if level == 0.0 { [sin, cos, 0.0] } else { [0.0, 0.0, 1.0] };
        let middle: V = std::array::from_fn(|i| (room[0][i] + room[1][i]) / 2.0);
        let size = dot(sub(room[1], room[0]), sub(room[1], room[0])).sqrt().max(1.0);
        let mut v = View { name: String::new(), middle, ahead, up, distance: size * 3.0, angle: lens };
        let axes = v.axes();
        let reach = (lens.to_radians() / 2.0).tan();
        let mut wide = 1.0;
        // What is near looks larger, so the middle of what is seen is found step by step.
        for _ in 0..6 {
            let (mut least, mut most) = ([f32::MAX; 2], [f32::MIN; 2]);
            for p in points {
                let [x, y, z] = axes.map(|a| dot(a, sub(*p, v.eye())));
                let at = [x / z.max(1e-3), y / z.max(1e-3)];
                (least, most) = ([least[0].min(at[0]), least[1].min(at[1])], [most[0].max(at[0]), most[1].max(at[1])]);
            }
            let half: [f32; 2] = std::array::from_fn(|i| ((most[i] - least[i]) / 2.0).max(1e-4));
            wide = (half[0] / half[1]).clamp(0.4, 2.5);
            let [x, y] = std::array::from_fn(|i| (least[i] + most[i]) / 2.0 * v.distance);
            v.middle = add(v.middle, add(mul(axes[0], x), mul(axes[1], y)));
            let shape = if wide > 1.0 { [wide, 1.0] } else { [1.0, 1.0 / wide] };
            let need = (half[0] / shape[0]).max(half[1] / shape[1]) / reach * 1.05;
            v.distance = (v.distance * need).max(size * 0.6);
        }
        (v, wide)
    }

    /// The usual ones for something with these points and this box around it, on a picture of this shape.
    pub fn usual(points: &[V], room: [V; 2], [width, height]: [f32; 2]) -> Vec<View> {
        const ANGLE: f32 = 25.0;
        let middle: V = std::array::from_fn(|i| (room[0][i] + room[1][i]) / 2.0);
        let one = |name: &str, ahead: V, up: V| {
            let mut v = View { name: name.to_owned(), middle, ahead: normal(ahead), up, distance: 1.0, angle: ANGLE };
            let axes = v.axes();
            let reach = (ANGLE.to_radians() / 2.0).tan();
            let shape = [width / width.min(height), height / width.min(height)];
            // As near as every point allows.
            for p in points {
                let corner = sub(*p, middle);
                let [x, y, z] = axes.map(|a| dot(a, corner));
                let most = (x.abs() / shape[0]).max(y.abs() / shape[1]);
                v.distance = v.distance.max(most / reach * 1.06 - z);
            }
            v
        };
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
