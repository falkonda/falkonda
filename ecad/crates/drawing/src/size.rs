//! Sizes: lines with arrows and what lies between them, as ISO 129 has them.

use crate::changes::How;
use crate::facts::mm;
use crate::pen::Pen;
use crate::plate::View;
use crate::sheet::{HAIR, LARGE, P2, Sheet};
use ecad_geom::Pt;
use ecad_scene::Stand;

/// A size with less room than this between its arrows has them outside.
const NARROW: f64 = 7.0;

/// What is measured, on the board.
pub enum Measured {
    Between([Pt; 2]),
    /// Its middle, and its radius in nanometres.
    Round(Pt, f64),
    /// The second is the corner.
    Corner([Pt; 3]),
}

/// What is written, and how far it may be off.
#[derive(Default)]
pub struct Says<'a> {
    pub words: Option<&'a str>,
    pub tolerance: Option<[f64; 2]>,
}

impl Says<'_> {
    pub fn text(&self, value: &str) -> String {
        let text = self.words.map_or_else(|| value.to_owned(), |w| w.replace("<>", value));
        match self.tolerance {
            Some([more, less]) if more == less && more != 0.0 => format!("{text} ±{}", mm(more)),
            Some([more, less]) if more != less => format!("{text} +{} -{}", mm(more), mm(less)),
            _ => text,
        }
    }
}

/// What was measured, without words around it.
pub fn value(how: How, what: &Measured) -> Option<String> {
    Some(match (how, what) {
        (How::Straight, Measured::Between([a, b])) => mm(a.distance(*b) / 1e6),
        (How::Level, Measured::Between([a, b])) => mm(f64::from(a.x.abs_diff(b.x)) / 1e6),
        (How::Upright, Measured::Between([a, b])) => mm(f64::from(a.y.abs_diff(b.y)) / 1e6),
        (How::Diameter, Measured::Round(_, r)) => format!("Ø{}", mm(r * 2.0 / 1e6)),
        (How::Radius, Measured::Round(_, r)) => format!("R{}", mm(r / 1e6)),
        (How::Angle, Measured::Corner([a, m, b])) => {
            let (p, q) = (a.vec() - m.vec(), b.vec() - m.vec());
            let angle = p.cross(q).abs().atan2(p.dot(q)).to_degrees();
            format!("{}°", mm((angle * 100.0).round() / 100.0))
        }
        _ => return None,
    })
}

/// Draws a size `off` away from what it measures. Gives the way on the paper in which the first number of `off`
/// leads, or nothing if both are simply across and down.
pub fn draw(s: &mut Sheet, v: &View, how: How, what: &Measured, off: P2, says: &Says) -> Option<P2> {
    let text = says.text(&value(how, what)?);
    match what {
        Measured::Between([a, b]) => {
            let (a, b) = (v.at(a.vec()), v.at(b.vec()));
            Some(between(s, how, a, b, off[0], &text))
        }
        Measured::Round(at, r) => {
            leader(s, v.at(at.vec()), r * v.scale / 1e6, off, &text, how == How::Diameter);
            None
        }
        Measured::Corner(all) => Some(corner(s, all.map(|p| v.at(p.vec())), off[0], &text)),
    }
}

/// How a size between two places is meant, and how far away it stands, if its line goes through `through` on the paper:
/// above or below them it is level, beside them upright, and else straight from one to the other.
pub fn placing(a: P2, b: P2, through: P2) -> (How, f64) {
    let is_in = |i: usize| through[i] >= a[i].min(b[i]) && through[i] <= a[i].max(b[i]);
    let flat = |i: usize| (a[i] - b[i]).abs() < 1e-3;
    let how = match (is_in(0), is_in(1)) {
        _ if flat(1) => How::Level,
        _ if flat(0) => How::Upright,
        (true, false) => How::Level,
        (false, true) => How::Upright,
        _ => How::Straight,
    };
    (how, away(how, a, b, through))
}

/// How far away a size stands whose line goes through `through`.
pub fn away(how: How, a: P2, b: P2, through: P2) -> f64 {
    let [x, y] = through;
    match how {
        // Below both, or above both.
        How::Level => {
            let (low, high) = (a[1].min(b[1]), a[1].max(b[1]));
            if y >= (low + high) / 2.0 { (y - high).max(0.0) } else { (y - low).min(-0.01) }
        }
        How::Upright => {
            let (left, right) = (a[0].min(b[0]), a[0].max(b[0]));
            if x <= (left + right) / 2.0 { (left - x).max(0.0) } else { (right - x).min(-0.01) }
        }
        _ => {
            let n = across(a, b);
            (x - a[0]) * n[0] + (y - a[1]) * n[1]
        }
    }
}

/// Where the line of a straight size goes when it stands further away.
fn across(a: P2, b: P2) -> P2 {
    let mut d = unit([b[0] - a[0], b[1] - a[1]]);
    if d[0] < -1e-6 || (d[0].abs() <= 1e-6 && d[1] < 0.0) {
        d = d.map(|c| -c);
    }
    [-d[1], d[0]]
}

/// The line is below what lies beside each other, and to the left of what is one above the other, or on the
/// other side with an `off` below zero.
fn between(s: &mut Sheet, how: How, a: P2, b: P2, off: f64, text: &str) -> P2 {
    let beyond = |a: f64, b: f64, off: f64| if off >= 0.0 { a.max(b) + off } else { a.min(b) + off };
    let (p, q, way): (P2, P2, P2) = match how {
        How::Level => {
            let y = beyond(a[1], b[1], off);
            ([a[0], y], [b[0], y], [0.0, 1.0])
        }
        How::Upright => {
            let x = -beyond(-a[0], -b[0], off);
            ([x, a[1]], [x, b[1]], [-1.0, 0.0])
        }
        _ => {
            let n = across(a, b);
            let at = |p: P2| [p[0] + n[0] * off, p[1] + n[1] * off];
            (at(a), at(b), n)
        }
    };
    for (from, to) in [(a, p), (b, q)] {
        let d = [to[0] - from[0], to[1] - from[1]];
        let long = d[0].hypot(d[1]);
        // Right at the thing there is nothing to lead to.
        if long > 1.0 {
            let on = |k: f64| [from[0] + d[0] / long * k, from[1] + d[1] / long * k];
            s.canvas.line(&[on(1.0), on(long + 2.0)], HAIR);
        }
    }
    let mut along = unit([q[0] - p[0], q[1] - p[1]]);
    let (mut p, mut q) = (p, q);
    if along[0] < -1e-6 || (along[0].abs() <= 1e-6 && along[1] < 0.0) {
        (p, q, along) = (q, p, along.map(|c| -c));
    }
    let length = (q[0] - p[0]).hypot(q[1] - p[1]);
    let width = Pen::width(text, LARGE);
    let back = along.map(|c| -c);
    let on = |p: P2, s: f64| [p[0] + along[0] * s, p[1] + along[1] * s];
    let is_narrow = length <= NARROW;
    if is_narrow {
        s.canvas.line(&[on(p, -NARROW), on(q, NARROW)], HAIR);
        s.arrow(p, along);
        s.arrow(q, back);
    } else {
        s.canvas.line(&[p, q], HAIR);
        s.arrow(p, back);
        s.arrow(q, along);
    }
    let upright = along[0].abs() <= 1e-6;
    let middle = if is_narrow && width >= length && !upright { on(q, 8.0 + width / 2.0) } else { on(p, length / 2.0) };
    above(s, middle, if upright { [0.0, -1.0] } else { along }, text);
    way
}

/// A text that runs along a line, just above it.
fn above(s: &mut Sheet, at: P2, along: P2, text: &str) {
    let away = 0.8 + LARGE / 2.0;
    let angle = -along[1].atan2(along[0]).to_degrees();
    s.canvas.text(text, [at[0] + along[1] * away, at[1] - along[0] * away], Stand { angle, ..Stand::middle(LARGE) });
}

/// An arrow to a round thing, with its text at the other end.
fn leader(s: &mut Sheet, middle: P2, r: f64, off: P2, text: &str, is_whole: bool) {
    let d = unit(off);
    let knee = [middle[0] + off[0], middle[1] + off[1]];
    let is_inside = off[0].hypot(off[1]) < r;
    let on = |k: f64| [middle[0] + d[0] * k, middle[1] + d[1] * k];
    // From outside it points at the middle, from inside away from it.
    s.arrow(on(r), if is_inside { d } else { d.map(|c| -c) });
    if is_whole && r > 2.0 {
        s.arrow(on(-r), d.map(|c| -c));
        s.canvas.line(&[on(-r), on(r)], HAIR);
    }
    s.canvas.line(&[on(r), knee], HAIR);
    let width = Pen::width(text, LARGE) + 2.0;
    let side = if off[0] < 0.0 { -1.0 } else { 1.0 };
    let end = [knee[0] + side * width, knee[1]];
    s.canvas.line(&[knee, end], HAIR);
    above(s, [(knee[0] + end[0]) / 2.0, knee[1]], [1.0, 0.0], text);
}

fn corner(s: &mut Sheet, [a, m, b]: [P2; 3], off: f64, text: &str) -> P2 {
    let r = off.abs().max(3.0);
    let from = |p: P2| (p[1] - m[1]).atan2(p[0] - m[0]);
    let (start, end) = (from(a), from(b));
    let turn = std::f64::consts::TAU;
    let mut sweep = (end - start).rem_euclid(turn);
    if sweep > turn / 2.0 {
        sweep -= turn;
    }
    let at = |t: f64, r: f64| [m[0] + r * t.cos(), m[1] + r * t.sin()];
    for (p, t) in [(a, start), (b, end)] {
        let long = (p[0] - m[0]).hypot(p[1] - m[1]);
        if long + 1.0 < r {
            s.canvas.line(&[at(t, long + 1.0), at(t, r + 2.0)], HAIR);
        }
    }
    let steps = 32;
    let arc: Vec<P2> = (0..=steps).map(|i| at(start + sweep * f64::from(i) / f64::from(steps), r)).collect();
    s.canvas.line(&arc, HAIR);
    let along = |t: f64, k: f64| [-t.sin() * k, t.cos() * k];
    let sign = sweep.signum();
    let is_narrow = sweep.abs() * r <= NARROW;
    let (one, two) = if is_narrow { (sign, -sign) } else { (-sign, sign) };
    s.arrow(at(start, r), along(start, one));
    s.arrow(at(end, r), along(end, two));
    let middle = start + sweep / 2.0;
    let width = Pen::width(text, LARGE);
    // Beside the arc, so far that no letter touches it.
    let away = 1.0 + (middle.cos().abs() * width + middle.sin().abs() * LARGE) / 2.0;
    s.canvas.text(text, at(middle, r + away), Stand::middle(LARGE));
    [middle.cos(), middle.sin()]
}

fn unit(d: P2) -> P2 {
    let long = d[0].hypot(d[1]);
    if long < 1e-9 { [1.0, 0.0] } else { d.map(|c| c / long) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_geom::pt;

    #[test]
    fn stands_where_one_points() {
        let (a, b) = ([0.0, 0.0], [10.0, 5.0]);
        assert_eq!(placing(a, b, [5.0, 12.0]), (How::Level, 7.0));
        assert_eq!(placing(a, b, [5.0, -4.0]), (How::Level, -4.0));
        assert_eq!(placing(a, b, [-3.0, 2.0]), (How::Upright, 3.0));
        assert_eq!(placing(a, b, [14.0, 2.0]), (How::Upright, -4.0));
        assert_eq!(placing(a, b, [-1.0, 7.0]).0, How::Straight);
        // On one line there is only one way.
        assert_eq!(placing(a, [10.0, 0.0], [20.0, 3.0]), (How::Level, 3.0));
    }

    #[test]
    fn measures_in_every_way() {
        let mm = |x: i32, y: i32| pt(x * 1_000_000, y * 1_000_000);
        let two = Measured::Between([mm(0, 0), mm(3, -4)]);
        let of = |how| value(how, &two);
        assert_eq!([of(How::Straight), of(How::Level), of(How::Upright), of(How::Radius)], [Some("5".into()), Some("3".into()), Some("4".into()), None]);
        assert_eq!(value(How::Diameter, &Measured::Round(mm(0, 0), 1.6e6)).unwrap(), "Ø3.2");
        assert_eq!(value(How::Angle, &Measured::Corner([mm(5, 0), mm(0, 0), mm(-1, 1)])).unwrap(), "135°");
    }

    #[test]
    fn says_what_may_be_off() {
        let says = |words, tolerance| Says { words, tolerance }.text("Ø3.2");
        assert_eq!(says(Some("4 × <>"), Some([0.1, 0.1])), "4 × Ø3.2 ±0.1");
        assert_eq!(says(None, Some([0.2, 0.0])), "Ø3.2 +0.2 -0");
        assert_eq!(says(Some("max. 5"), None), "max. 5");
    }
}
