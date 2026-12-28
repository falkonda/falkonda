//! Points, rectangles and colours. All lengths are logical pixels, y points down.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pt { pub x: f32, pub y: f32 }

pub const fn pt(x: f32, y: f32) -> Pt { Pt { x, y } }

impl Pt {
    pub fn len(self) -> f32 { self.x.hypot(self.y) }
    pub fn dot(self, o: Pt) -> f32 { self.x * o.x + self.y * o.y }
    /// Turned a quarter: to the left of the direction on a screen with y down.
    pub fn side(self) -> Pt { pt(self.y, -self.x) }
    pub fn unit(self) -> Pt { let l = self.len(); if l > 1e-6 { self * (1.0 / l) } else { pt(1.0, 0.0) } }
    pub fn lerp(self, o: Pt, t: f32) -> Pt { self + (o - self) * t }
}
impl std::ops::Add for Pt { type Output = Pt; fn add(self, o: Pt) -> Pt { pt(self.x + o.x, self.y + o.y) } }
impl std::ops::Sub for Pt { type Output = Pt; fn sub(self, o: Pt) -> Pt { pt(self.x - o.x, self.y - o.y) } }
impl std::ops::Mul<f32> for Pt { type Output = Pt; fn mul(self, k: f32) -> Pt { pt(self.x * k, self.y * k) } }
impl std::ops::Neg for Pt { type Output = Pt; fn neg(self) -> Pt { pt(-self.x, -self.y) } }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect { Rect { x, y, w, h } }

impl Rect {
    /// Large enough to hold everything on a screen.
    pub const ALL: Rect = rect(-1e6, -1e6, 2e6, 2e6);
    pub fn right(self) -> f32 { self.x + self.w }
    pub fn bottom(self) -> f32 { self.y + self.h }
    pub fn mid(self) -> Pt { pt(self.x + self.w / 2.0, self.y + self.h / 2.0) }
    pub fn at(self) -> Pt { pt(self.x, self.y) }
    pub fn has(self, p: Pt) -> bool { p.x >= self.x && p.y >= self.y && p.x < self.right() && p.y < self.bottom() }
    pub fn grow(self, d: f32) -> Rect { rect(self.x - d, self.y - d, (self.w + 2.0 * d).max(0.0), (self.h + 2.0 * d).max(0.0)) }
    pub fn inset(self, p: Edges) -> Rect { rect(self.x + p.left, self.y + p.top, (self.w - p.left - p.right).max(0.0), (self.h - p.top - p.bottom).max(0.0)) }
    pub fn shift(self, d: Pt) -> Rect { rect(self.x + d.x, self.y + d.y, self.w, self.h) }
    pub fn is_empty(self) -> bool { self.w <= 0.0 || self.h <= 0.0 }
    pub fn meet(self, o: Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        rect(x, y, (self.right().min(o.right()) - x).max(0.0), (self.bottom().min(o.bottom()) - y).max(0.0))
    }
    pub fn around(p: impl IntoIterator<Item = Pt>) -> Rect {
        let (mut a, mut b) = (pt(f32::MAX, f32::MAX), pt(f32::MIN, f32::MIN));
        for q in p { a = pt(a.x.min(q.x), a.y.min(q.y)); b = pt(b.x.max(q.x), b.y.max(q.y)); }
        if b.x < a.x { Rect::default() } else { rect(a.x, a.y, b.x - a.x, b.y - a.y) }
    }
}

/// Space at the four sides, in the order of CSS.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges { pub top: f32, pub right: f32, pub bottom: f32, pub left: f32 }

impl Edges {
    pub const fn all(v: f32) -> Self { Self { top: v, right: v, bottom: v, left: v } }
    pub const fn xy(x: f32, y: f32) -> Self { Self { top: y, right: x, bottom: y, left: x } }
    pub const fn of(top: f32, right: f32, bottom: f32, left: f32) -> Self { Self { top, right, bottom, left } }
    pub fn wide(self) -> f32 { self.left + self.right }
    pub fn high(self) -> f32 { self.top + self.bottom }
}

/// Red, green, blue and cover, each 0 to 1, in the values a screen takes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color(pub [f32; 4]);

pub const fn rgb(hex: u32) -> Color { Color([((hex >> 16) & 255) as f32 / 255.0, ((hex >> 8) & 255) as f32 / 255.0, (hex & 255) as f32 / 255.0, 1.0]) }
pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color { Color([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a]) }

impl Color {
    pub const NONE: Color = Color([0.0; 4]);
    /// The same colour, `k` times as strong.
    pub fn fade(self, k: f32) -> Color { Color([self.0[0], self.0[1], self.0[2], self.0[3] * k]) }
    pub fn seen(self) -> bool { self.0[3] > 0.001 }
    pub fn mix(self, o: Color, t: f32) -> Color {
        let (a, b) = (self.0, o.0);
        if a[3] < 0.001 { return o.fade(t); }
        if b[3] < 0.001 { return self.fade(1.0 - t); }
        Color(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_meet_and_grow() {
        let a = rect(0.0, 0.0, 10.0, 10.0);
        assert_eq!(a.meet(rect(5.0, 5.0, 10.0, 10.0)), rect(5.0, 5.0, 5.0, 5.0));
        assert!(a.meet(rect(20.0, 0.0, 5.0, 5.0)).is_empty());
        assert_eq!(a.grow(-6.0).w, 0.0);
        assert!(a.has(pt(0.0, 0.0)) && !a.has(pt(10.0, 5.0)));
    }

    #[test]
    fn colours_mix_from_nothing() {
        let c = rgb(0x2B3BDB);
        assert_eq!(Color::NONE.mix(c, 0.5), c.fade(0.5));
        assert!((rgb(0xFFFFFF).mix(rgb(0), 0.5).0[0] - 0.5).abs() < 1e-6);
    }
}
