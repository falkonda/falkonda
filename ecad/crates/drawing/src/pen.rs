//! Puts lines, areas and texts on a sheet, can keep them inside of a window, and knows how much room they took.

use crate::sheet::{Area, P2};
use ecad_scene::{Canvas, Ink, Scene, Stand, Surface, TABLE, Word};

/// For copper, so that what is written over it can be read.
pub const PALE: Surface = Surface::Ink(Ink::BodyFill, None);

#[derive(Default)]
pub struct Pen {
    canvas: Canvas,
    /// Nothing is drawn outside of this.
    pub window: Option<Area>,
    /// Around all that was drawn since somebody emptied it.
    pub used: Option<Area>,
}

impl Pen {
    /// From here on in grey, or in black again.
    pub fn pale(&mut self, is_pale: bool) {
        self.canvas.ink = if is_pale { PALE } else { TABLE };
    }

    fn uses(&mut self, points: &[P2], beyond: f64) {
        for [x, y] in points {
            let own = Area { min: [x - beyond, y - beyond], max: [x + beyond, y + beyond] };
            self.used = Some(self.used.map_or(own, |u| u.and(own)));
        }
    }

    pub fn line(&mut self, points: &[P2], pen: f64) {
        let Some(window) = self.window else {
            self.uses(points, pen / 2.0);
            return self.canvas.line(points, pen);
        };
        let mut run: Vec<P2> = Vec::new();
        for pair in points.windows(2) {
            let Some((a, b)) = inside(window, pair[0], pair[1]) else {
                self.end(&mut run, pen);
                continue;
            };
            if run.last() != Some(&a) {
                self.end(&mut run, pen);
                run.push(a);
            }
            run.push(b);
        }
        self.end(&mut run, pen);
    }

    fn end(&mut self, run: &mut Vec<P2>, pen: f64) {
        if run.len() > 1 {
            self.uses(run, pen / 2.0);
            self.canvas.line(run, pen);
        }
        run.clear();
    }

    /// A closed line.
    pub fn ring(&mut self, points: &[P2], pen: f64) {
        let whole: Vec<P2> = points.iter().chain(points.first()).copied().collect();
        self.line(&whole, pen);
    }

    pub fn circle(&mut self, [x, y]: P2, radius: f64, pen: f64) {
        self.ring(&around([x, y], radius, 48), pen);
    }

    /// Filled.
    pub fn area(&mut self, points: &[P2]) {
        let cut = match self.window {
            Some(w) => cut(points, w),
            None => points.to_vec(),
        };
        if cut.len() > 2 {
            self.uses(&cut, 0.0);
            self.canvas.area(&cut);
        }
    }

    /// Left out if its place is outside of the window.
    pub fn text(&mut self, text: &str, at: P2, stand: Stand) {
        if text.is_empty() || self.window.is_some_and(|w| !w.has(at)) {
            return;
        }
        let long = Pen::width(text, stand.height);
        let start = match stand.across {
            ecad_board::HAlign::Left => 0.0,
            ecad_board::HAlign::Center => -long / 2.0,
            ecad_board::HAlign::Right => -long,
        };
        let (sin, cos) = stand.angle.to_radians().sin_cos();
        let half = stand.height * 0.7;
        let corner = |x: f64, y: f64| [at[0] + x * cos + y * sin, at[1] - x * sin + y * cos];
        self.uses(&[corner(start, -half), corner(start + long, -half), corner(start, half), corner(start + long, half)], 0.0);
        self.canvas.text(text, at, stand);
    }

    /// How long a text is.
    pub fn width(text: &str, height: f64) -> f64 {
        Canvas::width(text, height)
    }

    pub fn finish(self) -> (Scene, Vec<Word>) {
        self.canvas.finish()
    }
}

/// Points of a circle.
pub fn around([x, y]: P2, radius: f64, steps: i32) -> Vec<P2> {
    let on = |i: i32| {
        let (sin, cos) = (f64::from(i) * std::f64::consts::TAU / f64::from(steps)).sin_cos();
        [x + radius * cos, y + radius * sin]
    };
    (0..steps).map(on).collect()
}

/// What of a line lies inside.
fn inside(w: Area, a: P2, b: P2) -> Option<(P2, P2)> {
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for i in [0, 1] {
        let d = b[i] - a[i];
        if d == 0.0 {
            if a[i] < w.min[i] || a[i] > w.max[i] {
                return None;
            }
            continue;
        }
        let (s, t) = ((w.min[i] - a[i]) / d, (w.max[i] - a[i]) / d);
        (from, to) = (from.max(s.min(t)), to.min(s.max(t)));
    }
    let at = |k: f64| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
    // Ends that lie inside stay exactly what they were, so that the next line begins there.
    let ends = (if from == 0.0 { a } else { at(from) }, if to == 1.0 { b } else { at(to) });
    (from <= to).then_some(ends)
}

/// What of an area lies inside, cut at one side after the other.
fn cut(points: &[P2], w: Area) -> Vec<P2> {
    let mut now = points.to_vec();
    for (i, limit, sign) in [(0, w.min[0], 1.0), (0, w.max[0], -1.0), (1, w.min[1], 1.0), (1, w.max[1], -1.0)] {
        let deep = |p: &P2| (p[i] - limit) * sign;
        let mut next = Vec::with_capacity(now.len() + 2);
        for (k, b) in now.iter().enumerate() {
            let a = &now[(k + now.len() - 1) % now.len()];
            let (da, db) = (deep(a), deep(b));
            if (da < 0.0) != (db < 0.0) {
                let t = da / (da - db);
                next.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            }
            if db >= 0.0 {
                next.push(*b);
            }
        }
        now = next;
    }
    now
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: Area = Area { min: [0.0, 0.0], max: [10.0, 10.0] };

    #[test]
    fn cuts_lines_and_areas_at_the_window() {
        assert_eq!(inside(W, [-5.0, 5.0], [15.0, 5.0]), Some(([0.0, 5.0], [10.0, 5.0])));
        assert_eq!(inside(W, [1.0, 1.0], [2.0, 2.0]), Some(([1.0, 1.0], [2.0, 2.0])));
        assert_eq!(inside(W, [-5.0, 0.0], [0.0, 12.0]), None);
        assert_eq!(inside(W, [11.0, 1.0], [11.0, 2.0]), None);
        let r = cut(&[[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]], W);
        let area = r.iter().zip(r.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.0;
        assert!((area - 25.0).abs() < 1e-9, "{r:?}");
        assert!(cut(&[[11.0, 0.0], [12.0, 0.0], [12.0, 5.0]], W).is_empty());
    }

    #[test]
    fn knows_the_room_it_took() {
        let mut p = Pen { window: Some(W), ..Pen::default() };
        p.line(&[[5.0, 5.0], [20.0, 5.0]], 0.0);
        assert_eq!(p.used, Some(Area { min: [5.0, 5.0], max: [10.0, 5.0] }));
    }
}
