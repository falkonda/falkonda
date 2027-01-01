//! Notes: words that belong to a place of a design, for whoever looks at it in the window or on its page for the browser.
use app_joint::Vec3;

crate::record! { /// One note. Its place is counted in the component it is on, or in the part itself, so it goes along with it.
pub struct Remark {
    /** The number of the component. 0 in a part. */ pub on: u32 = 0,
    pub x: f64 = 0.0, pub y: f64 = 0.0, pub z: f64 = 0.0,
    /** The way out of the face it is on. */ pub u: f64 = 0.0, pub v: f64 = 0.0, pub w: f64 = 1.0,
    pub words: String = String::new(),
} }
impl Remark {
    /// Longer ones are cut: a note is no letter.
    pub const MOST: usize = 600;
    pub fn new(on: u32, at: Vec3, out: Vec3, words: &str) -> Self { Self { on, x: at.x, y: at.y, z: at.z, u: out.x, v: out.y, w: out.z, words: words.trim().chars().take(Self::MOST).collect() } }
    pub fn at(&self) -> Vec3 { Vec3::new(self.x, self.y, self.z) }
    pub fn out(&self) -> Vec3 { Vec3::new(self.u, self.v, self.w).normalized().unwrap_or(Vec3::Z) }
}
