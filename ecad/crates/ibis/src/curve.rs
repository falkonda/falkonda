//! A curve through points, as tables of currents and voltages are.

/// Points with rising `x`, straight lines between them, and the last line goes on beyond them.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Curve {
    points: Vec<[f64; 2]>,
}

impl Curve {
    /// Puts them in order. Of points with the same `x` the first one counts.
    pub fn new(mut points: Vec<[f64; 2]>) -> Curve {
        points.retain(|p| p[0].is_finite() && p[1].is_finite());
        points.sort_by(|a, b| a[0].total_cmp(&b[0]));
        points.dedup_by(|b, a| b[0] == a[0]);
        Curve { points }
    }

    pub fn points(&self) -> &[[f64; 2]] {
        &self.points
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// The value and how steep it is there. Nothing at all for a curve without points.
    pub fn at(&self, x: f64) -> (f64, f64) {
        let p = &self.points;
        match p.len() {
            0 => return (0.0, 0.0),
            1 => return (p[0][1], 0.0),
            _ => {}
        }
        let i = p.partition_point(|q| q[0] <= x).clamp(1, p.len() - 1);
        let (a, b) = (p[i - 1], p[i]);
        let slope = (b[1] - a[1]) / (b[0] - a[0]);
        (a[1] + slope * (x - a[0]), slope)
    }

    /// The same, but it keeps its last value beyond its ends, as what a chip does over time.
    pub fn held(&self, x: f64) -> f64 {
        match self.points.as_slice() {
            [] => 0.0,
            [first, ..] if x <= first[0] => first[1],
            [.., last] if x >= last[0] => last[1],
            _ => self.at(x).0,
        }
    }

    pub fn first(&self) -> Option<[f64; 2]> {
        self.points.first().copied()
    }

    pub fn last(&self) -> Option<[f64; 2]> {
        self.points.last().copied()
    }
}
