//! Drafting letters, as they stand on the part, in a sketch, on the view cube and on paper.
use crate::kit::El;
use app_ui::el::draw;
use app_ui::geom::{Color, Pt, Rect, pt};
use app_ui::letters::Letters;
use app_ui::scene::Brush;
use std::rc::Rc;

/// How high a capital is in the window.
pub const HIGH: f32 = 12.5;
/// Space at both sides of a number.
const SIDE: f32 = 5.0;

thread_local! { static ALL: Rc<Letters> = Rc::new(Letters::parse(include_str!("../assets/letters.txt")).unwrap_or_default()); }

pub fn all() -> Rc<Letters> { ALL.with(|l| l.clone()) }
/// Width of a number with the space beside it.
pub fn wide(s: impl ecad_say::Say) -> f32 { let s = &app_ui::tongue::shown(&s); ALL.with(|l| l.width(s) * HIGH / 10.0 + 2.0 * SIDE).ceil() }
/// The lines of a text of any height. It begins at a point that is in the middle of its height, or ends there.
pub fn trace(s: &str, at: Pt, high: f32, ends: bool) -> Vec<Vec<Pt>> {
    let k = high / 10.0;
    let (rows, w) = ALL.with(|l| l.lines(s));
    let from = pt(if ends { at.x - w * k } else { at.x }, at.y - high / 2.0);
    rows.iter().map(|l| l.iter().map(|p| from + pt(p[0], p[1]) * k).collect()).collect()
}
/// Draws a text of drafting letters into a box, in its middle.
pub fn put(b: &mut Brush<'_>, r: Rect, s: &str, c: Color) {
    let k = HIGH / 10.0;
    let (rows, w) = ALL.with(|l| l.lines(s));
    let snap = |v: f32| (v * b.scale()).round() / b.scale();
    let at = pt(snap(r.mid().x - w * k / 2.0), snap(r.mid().y - HIGH / 2.0));
    for l in rows { let p: Vec<Pt> = l.iter().map(|p| at + pt(p[0], p[1]) * k).collect(); b.lines(&p, HIGH * 0.115, c); }
}
/// The same as a thing in the window, as large as it has to be.
pub fn write(s: String, c: Color) -> El { let w = wide(&s); draw(move |b, n| put(b, n.r, &s, c)).size(w, 22.0).through() }

#[cfg(test)]
mod tests {
    #[test]
    fn every_sign_of_a_number_is_there() {
        let l = super::all();
        for c in "0123456789.,-−+±×⌀°/()=RMABCxyz²³".chars() { assert!(l.has(c), "{c}"); }
        assert!(super::wide("⌀72") > super::wide("72"));
    }
}
