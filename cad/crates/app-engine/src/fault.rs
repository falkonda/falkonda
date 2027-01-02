//! What does not work: why, where, and what would help. Everything that would help can be done with one click.
use ecad_say::{Said, say};
use app_doc::names::Face;
use app_doc::steps::{Blend, Does, Region, To};
use app_doc::{At, Part};
use kern_math::Vec3;
use kern_script::kernel::{ErrorKind, KernelError};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fault {
    pub why: Said,
    pub at: Option<Vec3>,
    pub fixes: Vec<Fix>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Fix { pub say: Said, pub does: Mend }

/// A change that may help.
#[derive(Clone, Debug, PartialEq)]
pub enum Mend {
    Set(At, f64),
    Result(u32, Blend),
    To(u32, To),
    Flip(u32),
    /// The shape of a sweep is put at the beginning of its way.
    Put(u32),
    /// A wall stands on the other side of its lines, or on both.
    Stand(u32, app_doc::steps::Stands),
    /// A rib grows the other way of the two.
    Grow(u32, app_doc::steps::Grows),
    /// Another screw of the table.
    Size(u32, String),
    /// The thread is only drawn.
    Draw(u32),
    /// Holes at these points of their sketch, or at all.
    Dots(u32, Vec<(u32, u32)>),
    /// A tapered hole is measured at its narrow end.
    Small(u32),
    Shapes(u32, Vec<Region>),
    /// Takes these out of the edges and faces a step works on, by their place in the list.
    Drop(u32, Vec<usize>),
    /// Deletes all these faces, not only those that were picked.
    Erase(u32, Vec<Face>),
    Delete(u32),
    /// The planes of a flexed body lie at its ends.
    Whole(u32),
}

impl Fault {
    pub fn new(why: impl Into<Said>) -> Self { Self { why: why.into(), ..Self::default() } }
    pub fn at(self, p: Vec3) -> Self { Self { at: Some(p), ..self } }
    pub fn fix(mut self, say: impl Into<Said>, does: Mend) -> Self { self.fixes.push(Fix { say: say.into(), does }); self }
}

impl Fix {
    pub fn apply(&self, p: &mut Part) -> Result<(), Said> {
        let gone = || say!("This step is not there any more");
        match &self.does {
            Mend::Set(at, v) => p.set_value(at, *v).map(|_| ()).map_err(Said::from),
            Mend::Erase(id, v) => { if let Does::Erase(e) = &mut p.step_mut(*id).ok_or_else(gone)?.does { e.faces.clone_from(v); } Ok(()) }
            Mend::Delete(id) => { p.remove(&[*id]); Ok(()) }
            Mend::Whole(id) => { if let Does::Flex(q) = &mut p.step_mut(*id).ok_or_else(gone)?.does { (q.from, q.upto) = (0.0.into(), 0.0.into()); } Ok(()) }
            Mend::Result(id, b) => {
                if let Some(r) = p.step_mut(*id).ok_or_else(gone)?.does.blend_mut() { *r = b.clone(); }
                Ok(())
            }
            Mend::To(id, to) => { match &mut p.step_mut(*id).ok_or_else(gone)?.does { Does::Extrude(e) => e.to = to.clone(), Does::Simple(e) => e.to = to.clone(), Does::Hole(h) => h.h = None, _ => {} } Ok(()) }
            Mend::Size(id, name) => { match &mut p.step_mut(*id).ok_or_else(gone)?.does { Does::Thread(q) => { q.size.clone_from(name); q.pitch = None; } Does::Hole(h) => h.screw.clone_from(name), Does::Norm(n) => n.size.clone_from(name), Does::Frame(f) => f.size.clone_from(name), _ => {} } Ok(()) }
            Mend::Dots(id, l) => { if let Does::Hole(h) = &mut p.step_mut(*id).ok_or_else(gone)?.does { h.dots.clone_from(l); } Ok(()) }
            Mend::Small(id) => { if let Does::Hole(h) = &mut p.step_mut(*id).ok_or_else(gone)?.does { h.small = true; } Ok(()) }
            Mend::Draw(id) => { if let Does::Thread(q) = &mut p.step_mut(*id).ok_or_else(gone)?.does { q.real = false; } Ok(()) }
            Mend::Stand(id, side) => { match &mut p.step_mut(*id).ok_or_else(gone)?.does { Does::Extrude(e) => e.stands = side.clone(), Does::Revolve(e) => e.stands = side.clone(), Does::Rib(e) => e.stands = side.clone(), Does::Thicken(e) => e.stands = side.clone(), _ => {} } Ok(()) }
            Mend::Grow(id, how) => { if let Does::Rib(e) = &mut p.step_mut(*id).ok_or_else(gone)?.does { e.grows = how.clone(); } Ok(()) }
            Mend::Put(id) => { if let Does::Sweep(e) = &mut p.step_mut(*id).ok_or_else(gone)?.does { e.put = true; } Ok(()) }
            Mend::Flip(id) => { match &mut p.step_mut(*id).ok_or_else(gone)?.does { Does::Extrude(e) => e.flip = !e.flip, Does::Simple(e) => e.flip = !e.flip, Does::Revolve(e) => e.flip = !e.flip, Does::Project(e) => e.flip = !e.flip, Does::Rib(e) => e.flip = !e.flip, d => if let Some(f) = d.flip_mut() { *f = !*f; } } Ok(()) }
            Mend::Shapes(id, v) => { match &mut p.step_mut(*id).ok_or_else(gone)?.does { Does::Extrude(e) => e.shapes = v.clone(), Does::Revolve(e) => e.shapes = v.clone(), Does::Sweep(e) => e.shapes = v.clone(), Does::Sheet(e) => e.shapes = v.clone(), Does::Plate(e) => e.shapes = v.clone(), Does::Project(e) => e.shapes = v.clone(), _ => {} } Ok(()) }
            Mend::Drop(id, out) => {
                let mut i = 0..;
                let mut keep = || !out.contains(&i.next().unwrap_or(0));
                match &mut p.step_mut(*id).ok_or_else(gone)?.does { Does::Round(r) => r.at.retain(|_| keep()), Does::Chamfer(r) => r.at.retain(|_| keep()), Does::Shell(q) => q.open.retain(|_| keep()), Does::Frame(q) => q.edges.retain(|_| keep()), Does::Cap(q) => q.ends.retain(|_| keep()), Does::Gusset(q) => q.at.retain(|_| keep()), Does::Banding(q) => q.faces.retain(|_| keep()), Does::Joinery(q) => q.bodies.retain(|_| keep()), Does::Flange(q) => q.edges.retain(|_| keep()), Does::Hem(q) => q.edges.retain(|_| keep()), Does::Convert(q) => q.bends.retain(|_| keep()), Does::Draft(q) => q.faces.retain(|_| keep()), Does::Erase(q) => q.faces.retain(|_| keep()), Does::Sheet(q) => q.faces.retain(|_| keep()), Does::Extend(q) => q.edges.retain(|_| keep()), Does::Patch(q) => q.edges.retain(|_| keep()), Does::Ruled(q) => q.edges.retain(|_| keep()), Does::Swap(q) => q.faces.retain(|_| keep()), Does::Push(q) => q.faces.retain(|_| keep()), Does::Score(q) => q.faces.retain(|_| keep()), Does::Meet(q) => { q.a.faces.retain(|_| keep()); q.b.faces.retain(|_| keep()); } Does::Project(q) => q.onto.retain(|_| keep()), Does::Sketch(q) => q.ties.retain(|_| keep()), Does::Thread(q) => q.on.retain(|_| keep()), _ => {} }
                Ok(())
            }
        }
    }
}

/// Why a step ended early.
#[derive(Debug)]
pub enum Stop { Cancelled, Fault(Box<Fault>), /** It would have to be made anew, and there is no time for that now. */ New }
pub type Do<T> = Result<T, Stop>;

impl From<Fault> for Stop { fn from(f: Fault) -> Self { Stop::Fault(Box::new(f)) } }
impl From<KernelError> for Stop { fn from(e: KernelError) -> Self { if e.kind == ErrorKind::Cancelled { Stop::Cancelled } else {
    let s = Said::known(sentence(&e.message));
    let more = if s.ends_with("inside to work on") || s.ends_with("cut or be joined") { say!("Give it a thickness first") } else if s.contains("the mesh has holes") || s.starts_with("The mesh has holes") { say!("Use Repair mesh first") } else { return Fault::new(s).into() };
    Fault::new(s.sentence().then(more, " ")).into()
} } }

pub fn no<T>(why: impl Into<Said>) -> Do<T> { Err(Fault::new(why).into()) }

/// The kernel begins its messages small.
pub fn sentence(s: &str) -> String { let mut c = s.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()) }

/// The largest size that works, which the kernel found: `use a wall of at most 1.8` or `use 3 at most`.
pub fn most(e: &KernelError) -> Option<f64> {
    let h = e.hint.as_deref()?;
    let num = |s: &str| s.split_whitespace().next()?.trim_end_matches([',', '.', ';']).parse::<f64>().ok();
    h.split_once("at most ").and_then(|(_, r)| num(r)).or_else(|| h.strip_suffix(" at most").or_else(|| h.split_once(" at most").map(|p| p.0)).and_then(|l| num(l.rsplit(' ').next()?))).filter(|v| *v != 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kernels_advice_is_understood() {
        let e = |h: &str| KernelError::failed("a radius of 8 does not fit these 4 edges").hint(h);
        assert_eq!(most(&e("use r of at most 5.3")), Some(5.3));
        assert_eq!(most(&e("use at most 0.45, or round before the cut")), Some(0.45));
        assert_eq!(most(&e("use 3.2 at most")), Some(3.2));
        assert_eq!(most(&e("use -9.9 at most")), Some(-9.9));
        assert_eq!(most(&e("round them in several steps")), None);
        assert_eq!(sentence("a radius"), "A radius");
    }
}
