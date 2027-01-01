//! The copper of a coil: every turn in its place, holes between the layers, and the two pads.
//!
//! Gaps are the same everywhere. A round turn is two half circles around two middles; a turn with sides is made of
//! lines that lie one pitch further in each time, so any outline of a board will do.

use crate::{Coil, Form};
use std::f64::consts::PI;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Piece {
    Line { layer: usize, ends: [[f64; 2]; 2], width: f64 },
    /// From the first point through the second to the third.
    Arc { layer: usize, points: [[f64; 2]; 3], width: f64 },
}

impl Piece {
    pub fn layer(&self) -> usize {
        match *self {
            Piece::Line { layer, .. } | Piece::Arc { layer, .. } => layer,
        }
    }

    pub fn on(mut self, to: usize) -> Piece {
        match &mut self {
            Piece::Line { layer, .. } | Piece::Arc { layer, .. } => *layer = to,
        }
        self
    }

    pub fn width(&self) -> f64 {
        match *self {
            Piece::Line { width, .. } | Piece::Arc { width, .. } => width,
        }
    }

    pub fn ends(&self) -> [[f64; 2]; 2] {
        match *self {
            Piece::Line { ends, .. } => ends,
            Piece::Arc { points: [a, _, b], .. } => [a, b],
        }
    }

    pub fn length(&self) -> f64 {
        match *self {
            Piece::Line { ends: [a, b], .. } => far(a, b),
            Piece::Arc { points, .. } => {
                let (_, radius, [from, to]) = circle(points);
                radius * (to - from).abs()
            }
        }
    }

    /// Straight stretches that follow it.
    pub fn points(&self) -> Vec<[f64; 2]> {
        match *self {
            Piece::Line { ends, .. } => ends.to_vec(),
            Piece::Arc { points, .. } => {
                let (middle, radius, [from, to]) = circle(points);
                // No chord lies farther from the arc than half a micrometre.
                let step = 2.0 * (1.0 - 0.5e-3 / radius.max(0.01)).acos();
                let n = ((to - from).abs() / step).ceil().max(1.0) as usize;
                (0..=n).map(|i| polar(middle, radius, from + (to - from) * i as f64 / n as f64)).collect()
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hole {
    pub at: [f64; 2],
    /// Of the copper around it, and of the hole itself.
    pub size: f64,
    pub drill: f64,
    /// The pad with this number. A hole without one only joins two layers.
    pub pad: Option<u8>,
}

/// All of it lies around the middle of the coil, y upwards.
#[derive(Clone, Default, Debug)]
pub struct Drawing {
    pub pieces: Vec<Piece>,
    pub holes: Vec<Hole>,
    /// Track that is no turn, as lengths over widths: the way to a hole, and the way back out across the turns.
    pub extra: f64,
}

impl Drawing {
    /// Lowest and highest corner of all copper.
    pub fn bounds(&self) -> [[f64; 2]; 2] {
        let tracks = self.pieces.iter().flat_map(|p| p.points().into_iter().map(|at| (at, 0.5 * p.width())));
        let all = tracks.chain(self.holes.iter().map(|h| (h.at, 0.5 * h.size)));
        all.fold([[f64::MAX; 2], [f64::MIN; 2]], |[low, high], (p, r)| {
            [[low[0].min(p[0] - r), low[1].min(p[1] - r)], [high[0].max(p[0] + r), high[1].max(p[1] + r)]]
        })
    }

    pub fn size(&self) -> [f64; 2] {
        let [low, high] = self.bounds();
        [high[0] - low[0], high[1] - low[1]]
    }

    /// The closest that copper of one layer comes to other copper of it that it does not touch on purpose. Slow, for tests.
    pub fn closest(&self) -> f64 {
        let layers: std::collections::BTreeSet<usize> = self.pieces.iter().map(Piece::layer).collect();
        let mut best = f64::MAX;
        let touch = |p: &Piece, at: &[[f64; 2]]| p.ends().iter().any(|e| at.iter().any(|q| far(*e, *q) < 1e-6));
        for layer in layers {
            let on: Vec<&Piece> = self.pieces.iter().filter(|p| p.layer() == layer).collect();
            // What a short lead joins belongs together.
            let along = |at: Vec<[f64; 2]>, steps: usize, wide: f64| {
                (0..steps).fold(at, |at, _| on.iter().filter(|p| p.length() < 4.0 * wide && touch(p, &at)).flat_map(|p| p.ends()).chain(at.clone()).collect())
            };
            for (i, a) in on.iter().enumerate() {
                let near = along(a.ends().to_vec(), 3, a.width());
                for b in &on[i + 1..] {
                    if !touch(b, &near) {
                        best = best.min(apart(&a.points(), &b.points()) - 0.5 * (a.width() + b.width()));
                    }
                }
                for h in &self.holes {
                    if !touch(a, &along(vec![h.at], 2, a.width().max(h.size))) {
                        best = best.min(apart(&a.points(), &[h.at, h.at]) - 0.5 * (a.width() + h.size));
                    }
                }
            }
        }
        for (i, a) in self.holes.iter().enumerate() {
            for b in &self.holes[i + 1..] {
                best = best.min(far(a.at, b.at) - 0.5 * (a.size + b.size));
            }
        }
        best
    }
}

pub fn far(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Hole {
    /// From its copper to the copper of a track, whatever the layer.
    pub fn apart(&self, p: &Piece) -> f64 {
        apart(&p.points(), &[self.at, self.at]) - 0.5 * (p.width() + self.size)
    }
}

fn apart(a: &[[f64; 2]], b: &[[f64; 2]]) -> f64 {
    let to_line = |p: [f64; 2], [s, e]: [[f64; 2]; 2]| {
        let d = [e[0] - s[0], e[1] - s[1]];
        let long = d[0] * d[0] + d[1] * d[1];
        let t = if long > 0.0 { (((p[0] - s[0]) * d[0] + (p[1] - s[1]) * d[1]) / long).clamp(0.0, 1.0) } else { 0.0 };
        far(p, [s[0] + t * d[0], s[1] + t * d[1]])
    };
    let side = |[s, e]: [[f64; 2]; 2], p: [f64; 2]| (e[0] - s[0]) * (p[1] - s[1]) - (e[1] - s[1]) * (p[0] - s[0]);
    let mut best = f64::MAX;
    for x in a.windows(2).map(|w| [w[0], w[1]]) {
        for y in b.windows(2).map(|w| [w[0], w[1]]) {
            if side(x, y[0]) * side(x, y[1]) < 0.0 && side(y, x[0]) * side(y, x[1]) < 0.0 {
                return 0.0;
            }
            best = best.min(to_line(x[0], y)).min(to_line(x[1], y)).min(to_line(y[0], x)).min(to_line(y[1], x));
        }
    }
    best
}

fn polar(middle: [f64; 2], radius: f64, angle: f64) -> [f64; 2] {
    [middle[0] + radius * angle.cos(), middle[1] + radius * angle.sin()]
}

/// Middle, radius, and the angles at which an arc begins and ends.
fn circle([a, m, b]: [[f64; 2]; 3]) -> ([f64; 2], f64, [f64; 2]) {
    let (p, q) = ([m[0] - a[0], m[1] - a[1]], [b[0] - a[0], b[1] - a[1]]);
    let twice = 2.0 * (p[0] * q[1] - p[1] * q[0]);
    let (pp, qq) = (p[0] * p[0] + p[1] * p[1], q[0] * q[0] + q[1] * q[1]);
    let c = [(q[1] * pp - p[1] * qq) / twice, (p[0] * qq - q[0] * pp) / twice];
    let middle = [a[0] + c[0], a[1] + c[1]];
    let angle = |p: [f64; 2]| (p[1] - middle[1]).atan2(p[0] - middle[0]);
    let from = angle(a);
    let round = if twice > 0.0 { (angle(b) - from).rem_euclid(2.0 * PI) } else { -(from - angle(b)).rem_euclid(2.0 * PI) };
    (middle, c[0].hypot(c[1]), [from, from + round])
}

/// Where the first turn of a round coil begins: in a corner of the square around it, where there is room for pads.
const CORNER: f64 = -0.75 * PI;

/// An outline with sides, and its lines further in.
pub(crate) struct Sides {
    /// A point on each side, the way along it, and the way inwards.
    lines: Vec<[[f64; 2]; 3]>,
    /// Along the first side, from its beginning to where the coil begins.
    start: f64,
}

impl Sides {
    /// The middle of the outermost track lies `inset` within the outline, on the first side `more`. The longest side that looks downwards comes first.
    pub(crate) fn new(outline: &[[f64; 2]], inset: f64, more: f64) -> Sides {
        let n = outline.len();
        let long = |i: usize| {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            (b[0] - a[0]) * if b[0] - a[0] > 0.9 * far(a, b) { 2.0 } else { 0.0 } + 1e-3 * far(a, b)
        };
        let first = (0..n).max_by(|&a, &b| long(a).total_cmp(&long(b))).unwrap_or(0);
        let lines: Vec<[[f64; 2]; 3]> = (0..n)
            .map(|i| {
                let (a, b) = (outline[(first + i) % n], outline[(first + i + 1) % n]);
                let d = far(a, b);
                let way = [(b[0] - a[0]) / d, (b[1] - a[1]) / d];
                let inward = [-way[1], way[0]];
                let inset = inset + if i == 0 { more } else { 0.0 };
                [[a[0] + inset * inward[0], a[1] + inset * inward[1]], way, inward]
            })
            .collect();
        let start = 0.5 * far(outline[first], outline[(first + 1) % n]);
        Sides { lines, start }
    }

    /// How much of a turn already lies one pitch further in, on average.
    pub(crate) fn share(&self) -> f64 {
        let Some(points) = self.turn(0.0) else { return 0.0 };
        let n = points.len();
        self.start / (0..n).map(|i| far(points[i], points[(i + 1) % n])).sum::<f64>()
    }

    fn meet(&self, (i, a): (usize, f64), (j, b): (usize, f64)) -> Option<[f64; 2]> {
        let at = |k: usize, far: f64| [0, 1].map(|d| self.lines[k][0][d] + far * self.lines[k][2][d]);
        let (p, q, u, v) = (at(i, a), at(j, b), self.lines[i][1], self.lines[j][1]);
        let cross = u[0] * v[1] - u[1] * v[0];
        if cross.abs() < 1e-6 {
            return None;
        }
        let t = ((q[0] - p[0]) * v[1] - (q[1] - p[1]) * v[0]) / cross;
        Some([p[0] + t * u[0], p[1] + t * u[1]])
    }

    /// The sides that are still there this far inside. Short ones vanish. None once nothing is left.
    fn left(&self, far_in: f64) -> Option<Vec<usize>> {
        let ways = self.around([far_in; 3])?;
        Some(ways[..ways.len() - 1].iter().map(|w| w.0).collect())
    }

    /// Once around from the first side to itself, each side with how far in it lies: the first one may have moved in between.
    /// Sides that find no room vanish. None once nothing is left.
    fn around(&self, [from, others, to]: [f64; 3]) -> Option<Vec<(usize, f64)>> {
        let mut on: Vec<(usize, f64)> = vec![(0, from)];
        on.extend((1..self.lines.len()).map(|i| (i, others)));
        on.push((0, to));
        loop {
            let n = on.len();
            if n < 4 {
                return None;
            }
            let long = |k: usize| {
                let (Some(a), Some(b)) = (self.meet(on[k - 1], on[k]), self.meet(on[k], on[k + 1])) else { return -1.0 };
                let way = self.lines[on[k].0][1];
                (b[0] - a[0]) * way[0] + (b[1] - a[1]) * way[1]
            };
            let shortest = (1..n - 1).map(|k| (k, long(k))).min_by(|a, b| a.1.total_cmp(&b.1))?;
            if shortest.1 > 1e-6 {
                // Without its first side a coil has no place for its pads.
                let (a, b) = (self.meet(on[n - 2], on[n - 1])?, self.meet(on[0], on[1])?);
                let way = self.lines[0][1];
                return ((b[0] - a[0]) * way[0] + (b[1] - a[1]) * way[1] > 1e-6).then_some(on);
            }
            on.remove(shortest.0);
        }
    }

    /// A closed turn this far inside.
    pub(crate) fn turn(&self, far_in: f64) -> Option<Vec<[f64; 2]>> {
        let on = self.left(far_in)?;
        let n = on.len();
        let points: Option<Vec<[f64; 2]>> = (0..n).map(|k| self.meet((on[(k + n - 1) % n], far_in), (on[k], far_in))).collect();
        points.filter(|p| area(p) > 0.0)
    }

    fn on_first(&self, far_in: f64, along: f64) -> [f64; 2] {
        let [p, way, inward] = self.lines[0];
        [0, 1].map(|d| p[d] + (self.start + along) * way[d] + far_in * inward[d])
    }

    /// Against the clock from one place on the first side to another after so many turns.
    fn sweep(&self, pitch: f64, turns: usize, [from, to]: [f64; 2], out: bool) -> Option<Vec<[f64; 2]>> {
        let depth = |k: usize| pitch * if out { turns - k } else { k } as f64;
        let mut path = vec![self.on_first(depth(0), from)];
        for k in 0..turns {
            // Going out, the first side still belongs to the turn before.
            let around = depth(if out { k + 1 } else { k });
            let ways = self.around([depth(k), around, depth(k + 1)])?;
            for pair in ways.windows(2) {
                path.push(self.meet(pair[0], pair[1])?);
            }
        }
        path.push(self.on_first(depth(turns), to));
        Some(path)
    }
}

pub(crate) fn area(points: &[[f64; 2]]) -> f64 {
    let n = points.len();
    (0..n).map(|i| 0.5 * (points[i][0] * points[(i + 1) % n][1] - points[(i + 1) % n][0] * points[i][1])).sum()
}

/// Draws it, or `None` if so many turns find no room.
pub fn draw(coil: &Coil) -> Option<Drawing> {
    let (w, pitch, n) = (coil.width, coil.width + coil.gap, coil.turns);
    let hole = coil.hole;
    let all = n as f64 * pitch;
    let m = coil.layers.len();
    let mut beyond = coil.beyond();
    // A wide track ends earlier, as its end is round. A lead as wide as the hole goes on from there.
    let lead = coil.lead();
    let apart = hole[0] + coil.gap;
    let early = 0.5 * (w - lead);
    let mut drawing = Drawing::default();
    enum Shape {
        Ring(f64),
        Sides(Sides),
    }
    let shape = match &coil.form {
        Form::Round(wide) => {
            let middle_out = 0.5 * (wide - w);
            // The hole in the middle has to keep the inner holes apart.
            if middle_out - all - beyond < if m > 2 { 0.5 * apart * (m as f64 / 2.0).ceil().max(1.0) } else { 0.5 * hole[0].max(w) } {
                return None;
            }
            Shape::Ring(middle_out)
        }
        Form::Sides(_) => Shape::Sides(coil.sides()?),
    };
    // What one step along the turns is: an angle, or millimetres.
    let step_at = |beyond: f64| match &shape {
        Shape::Ring(r) => 2.0 * (0.5 * apart / (r - all - beyond).max(0.5 * apart)).min(1.0).asin(),
        Shape::Sides(_) => apart,
    };
    let mut step = step_at(beyond);
    if let Shape::Ring(_) = shape {
        // A round turn has come a little closer where the next hole stands.
        beyond += step * (m / 2 + 1) as f64 / (2.0 * PI) * pitch;
        step = step_at(beyond) * 1.01;
    }
    // Even places lie where the coil begins, odd ones at the other edge of the turns.
    let odd = m % 2 == 1;
    // All of them together stand in the middle of the first side.
    let shift = if matches!(shape, Shape::Ring(_)) { 0.0 } else { 0.5 * step * (m / 2 + usize::from(odd)) as f64 };
    let along = |i: usize| shift - step * (i / 2 + usize::from(odd && i == m)) as f64;
    let is_out = |i: usize| i.is_multiple_of(2) != coil.inside;
    let place = |i: usize, far_in: f64| match &shape {
        Shape::Ring(r) => polar([0.0; 2], r - far_in, CORNER + along(i)),
        Shape::Sides(s) => s.on_first(far_in, along(i)),
    };
    let hole_at = |i: usize, out: bool| place(i, if out { -beyond - coil.reach } else { all + beyond });
    if let Shape::Sides(s) = &shape {
        // The innermost turn has to leave room for its end, which comes one pitch further in on the first side, and for
        // all holes that stand there.
        let inner = s.turn(all - pitch + 0.5 * w)?;
        if far(inner[0], inner[1]) < apart * (m / 2 + usize::from(odd)) as f64 + hole[0] + 2.0 * coil.gap {
            return None;
        }
        let [_, _, inward] = s.lines[0];
        let high = inner.iter().map(|p| (p[0] - inner[0][0]) * inward[0] + (p[1] - inner[0][1]) * inward[1]).fold(0.0, f64::max);
        if high < pitch.max(pitch - 0.5 * w + beyond + 0.5 * hole[0]) + coil.gap {
            return None;
        }
    }
    let mut extra = 0.0;
    let deep = |j: usize, out: bool| if out { all - 0.5 * j as f64 * pitch } else { 0.5 * j as f64 * pitch };
    for (i, layers) in coil.layers.iter().enumerate() {
        let out = !is_out(i);
        let layer = *layers.first()?;
        let mut pieces: Vec<Piece> = match &shape {
            Shape::Ring(r) => {
                let [less, more] = [0, 2 * n].map(|j| early / (r - deep(j, out)));
                let sweep = 2.0 * PI * n as f64 + along(i + 1) - along(i) - less - more;
                let begin = CORNER + along(i) + less;
                (0..2 * n)
                    .map_while(|j| {
                        let from = PI * j as f64;
                        let left = (sweep - from).min(PI);
                        (left > 1e-9).then(|| {
                            let (a, b) = (r - deep(j, out), r - deep(j + 1, out));
                            let way = begin + from;
                            let middle = polar([0.0; 2], 0.5 * (a - b), way);
                            let radius = 0.5 * (a + b);
                            Piece::Arc { layer, points: [0.0, 0.5 * left, left].map(|t| polar(middle, radius, way + t)), width: w }
                        })
                    })
                    .collect()
            }
            Shape::Sides(s) => {
                let path = s.sweep(pitch, n, [along(i) + early, along(i + 1) - early], out)?;
                path.windows(2).map(|p| Piece::Line { layer, ends: [p[0], p[1]], width: w }).filter(|p| p.length() > 1e-6).collect()
            }
        };
        let (first, last) = (pieces.first()?.ends()[0], pieces.last()?.ends()[1]);
        for (end, k, far_in) in [(first, i, deep(0, out)), (last, i + 1, deep(2 * n, out))] {
            let corner = match shape {
                Shape::Ring(_) => polar([0.0; 2], end[0].hypot(end[1]), CORNER + along(k)),
                Shape::Sides(_) => place(k, far_in),
            };
            let corner = if far(end, corner) < 0.2 * lead { end } else { corner };
            for ends in [[end, corner], [corner, hole_at(k, is_out(k))]] {
                if far(ends[0], ends[1]) > 1e-6 {
                    extra += far(ends[0], ends[1]) / lead;
                    pieces.push(Piece::Line { layer, ends, width: lead });
                }
            }
        }
        for &layer in layers {
            drawing.pieces.extend(pieces.iter().map(|p| p.on(layer)));
        }
    }
    let hole = |at: [f64; 2], pad: Option<u8>| Hole { at, size: hole[0], drill: hole[1], pad };
    drawing.holes.push(hole(hole_at(0, is_out(0)), Some(1)));
    drawing.holes.extend((1..m).map(|i| hole(hole_at(i, is_out(i)), None)));
    if odd {
        // The far end comes back across the turns on another layer.
        let (from, to) = (hole_at(m, is_out(m)), hole_at(m, is_out(0)));
        drawing.holes.push(hole(from, None));
        drawing.holes.push(hole(to, Some(2)));
        drawing.pieces.push(Piece::Line { layer: coil.bridge?, ends: [from, to], width: lead });
        extra += far(from, to) / lead;
    } else {
        drawing.holes.push(hole(hole_at(m, is_out(m)), Some(2)));
    }
    drawing.extra = extra;
    if coil.turned {
        let half = |p: &mut [f64; 2]| *p = [-p[0], -p[1]];
        drawing.holes.iter_mut().for_each(|h| half(&mut h.at));
        for p in &mut drawing.pieces {
            match p {
                Piece::Line { ends, .. } => ends.iter_mut().for_each(half),
                Piece::Arc { points, .. } => points.iter_mut().for_each(half),
            }
        }
    }
    Some(drawing)
}
