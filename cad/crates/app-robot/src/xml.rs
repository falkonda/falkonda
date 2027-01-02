//! Reading and writing XML in a few words.
use ecad_say::{Said, say};
use app_joint::Place;
use kern_math::{Frame, Vec3};
use std::fmt::Write;

pub type N<'a, 'b> = roxmltree::Node<'a, 'b>;

/// Real files begin with a mark, or have a line about XML that is not the first. Neither is a reason to refuse them.
pub fn clean(t: &str) -> &str { let t = t.trim_start_matches('\u{feff}').trim_start(); t }
pub fn open(t: &str) -> Result<roxmltree::Document<'_>, Said> {
    roxmltree::Document::parse_with_options(clean(t), roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() }).map_err(|e| say!("it is damaged: {e}"))
}
pub fn kids<'a, 'b>(n: N<'a, 'b>, name: &'static str) -> impl Iterator<Item = N<'a, 'b>> { n.children().filter(move |c| c.is_element() && c.tag_name().name() == name) }
pub fn kid<'a, 'b>(n: N<'a, 'b>, name: &'static str) -> Option<N<'a, 'b>> { kids(n, name).next() }
pub fn number(s: &str) -> Option<f64> { let s = s.trim(); s.parse::<f64>().ok().filter(|v| !v.is_nan()) }
/// The numbers in a text. None if a word in it is none.
pub fn numbers(s: &str) -> Option<Vec<f64>> { s.split_whitespace().map(number).collect() }
pub fn three(s: &str) -> Option<Vec3> { let v = numbers(s)?; if let [x, y, z] = v[..] { Some(Vec3::new(x, y, z)) } else { None } }
pub fn text<'a>(n: N<'a, '_>, name: &'static str) -> Option<&'a str> { kid(n, name)?.text().map(str::trim) }
pub fn real(n: N<'_, '_>, name: &'static str) -> Option<f64> { number(text(n, name)?) }
pub fn finite(v: f64) -> Option<f64> { (v.is_finite() && v.abs() < 1e15).then_some(v) }

/// Turned about the fixed axes: x first, then y, then z.
pub fn rpy(at: Vec3, a: Vec3) -> Place {
    let t = |v: Vec3, r: f64| Place::turned(Vec3::ZERO, v, r.to_degrees()).unwrap_or(Place::HOME);
    Place { at, ..t(Vec3::X, a.x).then(&t(Vec3::Y, a.y)).then(&t(Vec3::Z, a.z)) }
}
/// The three angles of a turn, for [`rpy`].
pub fn angles(p: &Place) -> Vec3 {
    let (x, y, z) = (p.dir(Vec3::X), p.dir(Vec3::Y), p.dir(Vec3::Z));
    let c = x.x.hypot(x.y);
    // looking straight up or down the first and the last turn are the same one
    // half a turn is the same to both sides, and only rounding would choose one
    let turn = |s: f64, c: f64| { let a = s.atan2(c); if a < 1e-11 - std::f64::consts::PI { -a } else { a } };
    if c < 1e-9 { return Vec3::new(turn(-z.y, y.y), (-x.z).atan2(c), 0.0); }
    Vec3::new(turn(y.z, z.z), (-x.z).atan2(c), turn(x.y, x.x))
}
/// A place with this z axis.
pub fn along(at: Vec3, z: Vec3) -> Place { if (z - Vec3::Z).norm() < 1e-15 { return Place { at, ..Place::HOME }; } z.any_perp().and_then(|x| Frame::new(at, z, x)).map_or(Place { at, ..Place::HOME }, |f| Place::from_frame(&f)) }

/// With twelve digits: more than any of these files has ever meant, and few enough that a turn comes out the same after it was read and
/// written again. Never `-0`.
pub fn num(v: f64) -> String {
    let v = if v.abs() < 1e-18 { 0.0 } else { format!("{v:.11e}").parse().unwrap_or(v) };
    if v != 0.0 && (v.abs() < 1e-5 || v.abs() >= 1e15) { format!("{v:e}") } else { format!("{v}") }
}
pub fn nums(v: &[f64]) -> String { v.iter().map(|v| num(*v)).collect::<Vec<_>>().join(" ") }
/// Lengths, directions and turns. What is smaller than any atom there is only a rounding.
pub fn near(v: &[f64]) -> String { v.iter().map(|v| num((v * 1e12).round() / 1e12)).collect::<Vec<_>>().join(" ") }
pub fn vec(v: Vec3) -> String { near(&[v.x, v.y, v.z]) }
pub fn safe(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() { match c { '&' => o.push_str("&amp;"), '<' => o.push_str("&lt;"), '>' => o.push_str("&gt;"), '"' => o.push_str("&quot;"), c if c.is_control() => o.push(' '), c => o.push(c) } }
    o
}

/// A text that grows line by line, each as deep as what is open.
#[derive(Default)]
pub struct Out { pub text: String, open: Vec<&'static str> }
impl Out {
    pub fn new() -> Self { Self { text: format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"), open: vec![] } }
    fn begin(&mut self, tag: &str, a: &[(&str, String)]) {
        for _ in 0..self.open.len() { self.text.push_str("  "); }
        let _ = write!(self.text, "<{tag}");
        for (k, v) in a { let _ = write!(self.text, " {k}=\"{}\"", safe(v)); }
    }
    pub fn one(&mut self, tag: &str, a: &[(&str, String)]) { self.begin(tag, a); self.text.push_str("/>\n"); }
    pub fn say(&mut self, tag: &str, a: &[(&str, String)], t: &str) { self.begin(tag, a); let _ = writeln!(self.text, ">{}</{tag}>", safe(t)); }
    pub fn nest(&mut self, tag: &'static str, a: &[(&str, String)]) { self.begin(tag, a); self.text.push_str(">\n"); self.open.push(tag); }
    pub fn end(&mut self) { if let Some(t) = self.open.pop() { for _ in 0..self.open.len() { self.text.push_str("  "); } let _ = writeln!(self.text, "</{t}>"); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn angles_come_back() {
        for a in [Vec3::new(0.3, -0.7, 2.9), Vec3::new(-3.1, 1.2, -1.0), Vec3::new(0.4, std::f64::consts::FRAC_PI_2, 1.1), Vec3::new(0.4, -std::f64::consts::FRAC_PI_2, 1.1), Vec3::ZERO] {
            let p = rpy(Vec3::X, a);
            assert!(rpy(Vec3::X, angles(&p)).angle_to(&p) < 1e-6, "{a:?}");
        }
        assert_eq!(rpy(Vec3::ZERO, Vec3::new(0.0, 0.0, std::f64::consts::FRAC_PI_2)).dir(Vec3::X).y, 1.0);
        assert_eq!((num(-0.0), num(0.1 + 0.2), num(1.5e-7)), ("0".into(), "0.3".into(), "1.5e-7".into()));
    }
}
