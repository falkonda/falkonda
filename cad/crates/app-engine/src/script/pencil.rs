//! Works out flat shapes from the words of the language, exactly and without a kernel.
use ecad_say::{Said, say};
use kern_math::{Aabb3, Frame, Point3, Transform, Vec3};
use kern_script::kernel::{BoolOp, By, Chamfer, Ctx, EdgeInfo, FaceInfo, Format, Join, KResult, Kernel, Law, Mass, Part, Path, Profile, Rail, Seam, Strip};
use kern_script::{Options, Recorder, Runner, Solid};
use std::sync::{Arc, Mutex};

/// Remembers every shape that is pulled up. Everything else is left to the stand-in kernel of the language.
#[derive(Default)]
struct Pencil { hand: Recorder, seen: Mutex<Vec<Profile>> }

impl Kernel for Pencil {
    type Body = Solid;
    fn extrude(&self, cx: &Ctx, p: &Profile, dir: Vec3) -> KResult<Solid> { if let Ok(mut l) = self.seen.lock() { l.push(p.clone()); } self.hand.extrude(cx, p, dir) }
    fn cuboid(&self, cx: &Ctx, f: &Frame, s: Vec3) -> KResult<Solid> { self.hand.cuboid(cx, f, s) }
    fn cylinder(&self, cx: &Ctx, f: &Frame, r: f64, h: f64) -> KResult<Solid> { self.hand.cylinder(cx, f, r, h) }
    fn cone(&self, cx: &Ctx, f: &Frame, r1: f64, r2: f64, h: f64) -> KResult<Solid> { self.hand.cone(cx, f, r1, r2, h) }
    fn sphere(&self, cx: &Ctx, f: &Frame, r: f64) -> KResult<Solid> { self.hand.sphere(cx, f, r) }
    fn torus(&self, cx: &Ctx, f: &Frame, a: f64, b: f64) -> KResult<Solid> { self.hand.torus(cx, f, a, b) }
    fn revolve(&self, cx: &Ctx, p: &Profile, o: Point3, axis: Vec3, angle: f64) -> KResult<Solid> { self.hand.revolve(cx, p, o, axis, angle) }
    fn sweep(&self, cx: &Ctx, p: &Profile, path: &Path) -> KResult<Solid> { self.hand.sweep(cx, p, path) }
    fn loft(&self, cx: &Ctx, p: &[Profile], ruled: bool) -> KResult<Solid> { self.hand.loft(cx, p, ruled) }
    fn boolean(&self, cx: &Ctx, op: BoolOp, a: &[&Solid], b: &[&Solid]) -> KResult<Vec<Solid>> { self.hand.boolean(cx, op, a, b) }
    fn section(&self, cx: &Ctx, b: &Solid, f: &Frame) -> KResult<Vec<Solid>> { self.hand.section(cx, b, f) }
    fn fillet(&self, cx: &Ctx, b: &Solid, e: &[(usize, f64)]) -> KResult<Solid> { self.hand.fillet(cx, b, e) }
    fn smooth(&self, cx: &Ctx, b: &Solid, e: &[(usize, f64)]) -> KResult<Solid> { self.hand.smooth(cx, b, e) }
    fn swell(&self, cx: &Ctx, b: &Solid, e: &[usize], l: &Law) -> KResult<Solid> { self.hand.swell(cx, b, e, l) }
    fn alone(&self, cx: &Ctx, b: &Solid, e: &[(usize, Strip)]) -> KResult<Solid> { self.hand.alone(cx, b, e) }
    fn chamfer(&self, cx: &Ctx, b: &Solid, e: &[(usize, Chamfer)]) -> KResult<Solid> { self.hand.chamfer(cx, b, e) }
    fn shell(&self, cx: &Ctx, b: &Solid, open: &[usize], t: f64) -> KResult<Solid> { self.hand.shell(cx, b, open, t) }
    fn offset(&self, cx: &Ctx, b: &Solid, d: f64) -> KResult<Solid> { self.hand.offset(cx, b, d) }
    fn split(&self, cx: &Ctx, b: &Solid, by: &By<'_, Solid>) -> KResult<[Vec<Solid>; 2]> { self.hand.split(cx, b, by) }
    fn extend(&self, cx: &Ctx, b: &Solid, e: &[usize], d: f64) -> KResult<Solid> { self.hand.extend(cx, b, e, d) }
    fn form(&self, cx: &Ctx, c: &kern_form::Cage) -> KResult<Vec<Solid>> { self.hand.form(cx, c) }
    fn patch(&self, cx: &Ctx, e: &[(&Solid, &[usize], Join)], l: &[Path], inner: &[Path], full: f64) -> KResult<Vec<Solid>> { self.hand.patch(cx, e, l, inner, full) }
    fn net(&self, cx: &Ctx, across: &[Rail<'_, Solid>], along: &[Rail<'_, Solid>]) -> KResult<Solid> { self.hand.net(cx, across, along) }
    fn fit(&self, cx: &Ctx, b: &Solid, e: &[usize], to: &Rail<'_, Solid>, reach: f64) -> KResult<Solid> { self.hand.fit(cx, b, e, to, reach) }
    fn untrim(&self, cx: &Ctx, b: &Solid, e: Option<&[usize]>) -> KResult<Solid> { self.hand.untrim(cx, b, e) }
    fn seam(&self, b: &Solid, e: usize) -> KResult<Seam> { self.hand.seam(b, e) }
    fn between(&self, a: &Solid, e: usize, b: &Solid, l: &[usize]) -> KResult<Seam> { self.hand.between(a, e, b, l) }
    fn ruled(&self, cx: &Ctx, b: &Solid, e: &[usize], along: Option<Vec3>, d: f64, angle: f64, other: bool) -> KResult<Vec<Solid>> { self.hand.ruled(cx, b, e, along, d, angle, other) }
    fn remove(&self, cx: &Ctx, b: &Solid, f: &[usize]) -> KResult<Vec<Solid>> { self.hand.remove(cx, b, f) }
    fn replace(&self, cx: &Ctx, b: &Solid, f: &[usize], by: &By<'_, Solid>) -> KResult<Vec<Solid>> { self.hand.replace(cx, b, f, by) }
    fn push(&self, cx: &Ctx, b: &Solid, f: &[usize], d: f64) -> KResult<Vec<Solid>> { self.hand.push(cx, b, f, d) }
    fn score(&self, cx: &Ctx, b: &Solid, f: &[usize], by: &[By<'_, Solid>]) -> KResult<Solid> { self.hand.score(cx, b, f, by) }
    fn scale(&self, cx: &Ctx, b: &Solid, at: Vec3, k: Vec3) -> KResult<Solid> { self.hand.scale(cx, b, at, k) }
    fn pull(&self, cx: &Ctx, l: &Path, d: Vec3) -> KResult<Solid> { self.hand.pull(cx, l, d) }
    fn spin(&self, cx: &Ctx, l: &Path, o: Point3, axis: Vec3, angle: f64) -> KResult<Solid> { self.hand.spin(cx, l, o, axis, angle) }
    fn carry(&self, cx: &Ctx, l: &Path, way: &Path) -> KResult<Solid> { self.hand.carry(cx, l, way) }
    fn stretch(&self, cx: &Ctx, l: &[Path], ruled: bool) -> KResult<Solid> { self.hand.stretch(cx, l, ruled) }
    fn flat(&self, cx: &Ctx, p: &Profile) -> KResult<Solid> { self.hand.flat(cx, p) }
    fn take(&self, cx: &Ctx, b: &Solid, f: &[usize]) -> KResult<Vec<Solid>> { self.hand.take(cx, b, f) }
    fn mesh(&self, cx: &Ctx, b: &Solid, op: &kern_script::kernel::MeshOp) -> KResult<Solid> { self.hand.mesh(cx, b, op) }
    fn thicken(&self, cx: &Ctx, b: &Solid, front: f64, back: f64) -> KResult<Solid> { self.hand.thicken(cx, b, front, back) }
    fn sew(&self, cx: &Ctx, b: &[&Solid], gap: f64) -> KResult<Vec<Solid>> { self.hand.sew(cx, b, gap) }
    fn draft(&self, cx: &Ctx, b: &Solid, f: &[usize], n: &Frame, angle: f64) -> KResult<Solid> { self.hand.draft(cx, b, f, n, angle) }
    fn transform(&self, cx: &Ctx, b: &Solid, t: &Transform, l: &[(u32, u32)]) -> KResult<Solid> { self.hand.transform(cx, b, t, l) }
    fn faces(&self, b: &Solid) -> KResult<Vec<FaceInfo>> { self.hand.faces(b) }
    fn edges(&self, b: &Solid) -> KResult<Vec<EdgeInfo>> { self.hand.edges(b) }
    fn mass(&self, b: &Solid) -> KResult<Mass> { self.hand.mass(b) }
    fn squares(&self, b: &Solid) -> KResult<[f64; 6]> { self.hand.squares(b) }
    fn bounds(&self, b: &Solid) -> KResult<Aabb3> { self.hand.bounds(b) }
    fn distance(&self, cx: &Ctx, a: &Solid, b: &Solid) -> KResult<f64> { self.hand.distance(cx, a, b) }
    fn contains(&self, b: &Solid, p: Point3) -> KResult<bool> { self.hand.contains(b, p) }
    fn check(&self, b: &Solid) -> KResult<Vec<String>> { self.hand.check(b) }
    fn write(&self, cx: &Ctx, f: Format, p: &[Part<'_, Solid>]) -> KResult<Vec<u8>> { self.hand.write(cx, f, p) }
    fn read(&self, cx: &Ctx, b: &[u8]) -> KResult<Vec<Solid>> { self.hand.read(cx, b) }
    fn size(&self, b: &Solid) -> usize { self.hand.size(b) }
}

/// The flat shapes that `words` stand for. `before` are lines that give the names in them a value. An error is a sentence.
pub fn shapes(before: &str, words: &str) -> Result<Vec<Profile>, ecad_say::Said> {
    let mut run = Runner::new(Pencil::default());
    let r = run.run(&format!("{before}\nshape__=({words}).extrude(1)\n"), &Options::default());
    if let Some(e) = r.errors.first() { return Err(super::told(&e.msg, e.fix.as_deref())); }
    drop(r);
    let mut l = run.kernel().seen.lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default();
    // they are worked out side by side, so their order says nothing
    let at = |p: &Profile| { let o = p.outer.first().map(|s| match s { kern_script::kernel::Seg2::Line { a, .. } | kern_script::kernel::Seg2::Arc { a, .. } | kern_script::kernel::Seg2::EllipseArc { a, .. } => *a, kern_script::kernel::Seg2::Nurbs(c) => c.poles[0], kern_script::kernel::Seg2::Circle { center, .. } | kern_script::kernel::Seg2::Ellipse { center, .. } => *center, kern_script::kernel::Seg2::Spline(p) => p[0] }).unwrap_or(kern_math::Vec2::new(0.0, 0.0)); p.frame.to_world(Vec3::new(o.x, o.y, 0.0)) };
    l.sort_by(|a, b| { let (a, b) = (at(a), at(b)); a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)).then(a.z.total_cmp(&b.z)) });
    Ok(l)
}

/// The cage of a soft form in the words of the language.
pub fn cage(before: &str, words: &str) -> Result<Arc<kern_form::Cage>, Said> {
    let mut run = Runner::new(Pencil::default());
    let r = run.run(&format!("{before}\nform__=({words})\n"), &Options::default());
    if let Some(e) = r.errors.first() { return Err(super::sentence(&e.msg, e.fix.as_deref()).into()); }
    r.forms.iter().find(|f| f.0 == "form__").map(|f| f.1.clone()).ok_or_else(|| say!("{words} is no soft form"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shapes_come_out_of_words() {
        let l = shapes("w=20", "rect(w,10,r=2)-circle(3)").unwrap();
        assert_eq!((l.len(), l[0].outer.len(), l[0].holes.len()), (1, 8, 1));
        assert_eq!(shapes("", "[circle(1).at(x,0) for x in [0,5,9]]").unwrap().len(), 3);
        assert_eq!(shapes("", "rekt(3,4)").unwrap_err(), "There is no function rekt. Did you mean rect?");
    }
}
