//! A part that takes edges and faces of the parts beside it in an assembly, and follows them. Each of these is a step at the beginning of
//! the part. It makes nothing: it says which part is meant, and where that stood when something was taken from it. What is taken is called
//! by names as everything else is, with [`Face::beside`](crate::Face::beside).
use crate::file::{Project, What};
use crate::names::Body;
use crate::part::Part;
use crate::record;
use crate::steps::{Does, Step};
use app_joint::Place;
use kern_math::{Transform, Vec3};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Steps from this number on are parts beside this one. The number comes from which one it is, so the same part in the same place always
/// has the same.
pub const FROM: u32 = 1 << 31;

record! {
    pub struct Beside {
        /// The part, in which of its variants, and which body of it if not all.
        pub of: u32 = 0, pub row: Option<usize> = None, pub only: Option<Body> = None,
        /// The assembly both stand in, the component this part is there, and the one the other is, or is in.
        pub asm: u32 = 0, pub own: u32 = 0, pub comp: u32 = 0,
        /// Which one, where the same part stands several times in that component.
        pub nth: u32 = 0,
        /// Where it stands as seen from this part: a rotation as w, x, y, z, and a shift.
        pub place: [f64; 7] = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    }
}
impl Beside {
    /// The number of its step.
    pub fn number(&self) -> u32 {
        let of = [self.of, self.only.map_or(0, |b| b.step), self.only.map_or(0, |b| b.piece + 1), self.asm, self.own, self.comp, self.nth];
        let h = of.iter().flat_map(|n| n.to_le_bytes()).fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
        FROM | (h ^ h >> 15)
    }
    pub fn at(&self) -> Place { let [w, x, y, z, a, b, c] = self.place; Place { turn: [w, x, y, z], at: Vec3::new(a, b, c) } }
    pub fn transform(&self) -> Transform { self.at().transform() }
    pub fn set_at(&mut self, p: &Place) { let ([w, x, y, z], t) = (p.turn, p.at); self.place = [w, x, y, z, t.x, t.y, t.z]; }
    /// Both stand in the same place, as far as anybody could tell.
    pub fn stands(&self, p: &Place) -> bool { let q = self.at(); q.at.dist(p.at) < 1e-6 && q.angle_to(p) < 1e-6 }
}

/// The parts that a part takes something from, by their number in the project, each with those it takes from itself. Two are always
/// equal: a part is still the same part when one beside it changes.
#[derive(Clone, Default)]
pub struct Others { pub parts: Arc<BTreeMap<u32, Arc<Part>>>, /** Of which state they are, for who keeps them up to date. */ pub stamp: u64 }
impl PartialEq for Others { fn eq(&self, _: &Self) -> bool { true } }
impl std::fmt::Debug for Others { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_list().entries(self.parts.keys()).finish() } }

/// Whether `a` takes something from `b`, straight or by way of others.
pub fn rests_on<'a>(get: &dyn Fn(u32) -> Option<&'a Part>, a: u32, b: u32) -> bool {
    let (mut seen, mut left) = (BTreeSet::new(), vec![a]);
    while let Some(n) = left.pop() {
        for q in get(n).into_iter().flat_map(Part::besides) { if q.1.of == b { return true; } if seen.insert(q.1.of) { left.push(q.1.of); } }
    }
    false
}
/// Everything that part `id` takes from. In a damaged file two could wait for each other: such a one is left out.
pub fn others<'a>(get: &dyn Fn(u32) -> Option<&'a Part>, id: u32) -> Others {
    let mut parts = BTreeMap::new();
    for of in get(id).into_iter().flat_map(Part::besides).map(|q| q.1.of).collect::<BTreeSet<_>>() {
        if of == id || rests_on(get, of, id) { continue; }
        if let Some(p) = get(of) { let mut p = p.clone(); p.others = others(get, of); parts.insert(of, Arc::new(p)); }
    }
    Others { parts: Arc::new(parts), stamp: 0 }
}

impl Part {
    /// The parts beside it that it takes something from, each with its step.
    pub fn besides(&self) -> impl Iterator<Item = (u32, &Beside)> { self.steps.iter().filter_map(|s| if let Does::Beside(q) = &s.does { Some((s.id, q)) } else { None }) }
    pub fn beside(&self, id: u32) -> Option<&Beside> { if let Does::Beside(q) = &self.step(id)?.does { Some(q) } else { None } }
    /// Puts in the steps for parts beside it that something was just taken from, out of those it could take from, and leaves out those that
    /// nothing is taken from any more. They come first, so that everything can use them.
    pub fn tidy_besides(&mut self, all: &[(Beside, String)]) {
        let used: BTreeSet<u32> = self.steps.iter().filter(|s| s.id < FROM).flat_map(|s| s.uses()).filter(|u| *u >= FROM).collect();
        let had = self.steps[..self.now.min(self.steps.len())].iter().filter(|s| s.id >= FROM && !used.contains(&s.id)).count();
        if self.steps.iter().any(|s| s.id >= FROM && !used.contains(&s.id)) { self.steps.retain(|s| s.id < FROM || used.contains(&s.id)); self.now -= had; }
        for id in used {
            if self.step(id).is_some() { continue; }
            let Some((q, name)) = all.iter().find(|q| q.0.number() == id) else { continue };
            let at = self.steps.iter().take_while(|s| s.id >= FROM).count();
            self.steps.insert(at, Arc::new(Step { id, name: name.clone(), does: Does::Beside(q.clone()), ..Default::default() }));
            self.now += 1;
        }
    }
}
impl Project {
    /// Gives every part those it takes something from.
    pub fn link(&mut self) {
        if !self.items.iter().any(|i| i.part().is_some_and(|p| p.besides().next().is_some())) { return; }
        let all: Vec<_> = { let get = |id: u32| self.item(id).and_then(|i| i.part()); self.items.iter().map(|i| others(&get, i.id)).collect() };
        for (i, o) in self.items.iter_mut().zip(all) { if let What::Part(p) = &mut i.what { p.others = o; } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names::{Edge, Face, Side};
    use crate::steps::{On, Simple, Sketch, Source};

    fn wall(n: u32) -> Face { Face { step: 1, side: Side::Wall(n), copy: 0, comp: 0, near: [n as f64, 0.0, 0.0] } }
    fn cover(of: u32) -> (Part, Beside) {
        let mut b = Beside { of, asm: 3, own: 2, comp: 1, ..Default::default() };
        b.set_at(&Place::shift(1.0, 2.0, 0.1 + 0.2));
        let n = b.number();
        let mut p = Part::new("Cover");
        let e = Edge::new(wall(1).beside(n, [0.0; 3]), wall(2).beside(n, [1.0; 3]), [0.5; 3]);
        p.add(Does::Sketch(Sketch { on: On::Face(wall(9).beside(n, [0.0; 3])), ties: vec![(1, Source::Edge(e))], ..Default::default() }));
        p.tidy_besides(&[(b.clone(), "Housing".into())]);
        (p, b)
    }

    #[test]
    fn it_comes_first_and_goes_when_nothing_needs_it() {
        let (mut p, b) = cover(1);
        assert_eq!((p.steps.len(), p.now, p.steps[0].id, &p.steps[0].name[..], p.steps[1].id), (2, 2, b.number(), "Housing", 1));
        // the next step gets the next number, not one after that of the other part
        assert_eq!(p.add(Does::Simple(Simple::default())), 2);
        if let Some(Does::Sketch(k)) = p.step_mut(1).map(|s| &mut s.does) { k.ties.clear(); }
        p.tidy_besides(&[]);
        assert_eq!(p.steps.len(), 3, "it is still what the sketch lies on");
        if let Some(Does::Sketch(k)) = p.step_mut(1).map(|s| &mut s.does) { k.on = On::Top; }
        p.tidy_besides(&[]);
        assert_eq!((p.steps.len(), p.now, p.steps[0].id), (2, 2, 1));
    }

    #[test]
    fn it_is_kept_in_the_file_and_linked_when_that_is_read() {
        let mut q = Project::new("Box");
        let mut h = Part::new("Housing");
        h.add(Does::Simple(Simple::default()));
        q.add(What::Part(h));
        let (c, b) = cover(1);
        q.add(What::Part(c.clone()));
        let t = q.write();
        assert!(t.starts_with("(cad-project 59 "), "{t}");
        let r = Project::read(&t).unwrap();
        assert_eq!(r, q);
        let p = r.items[1].part().unwrap();
        assert_eq!((p.beside(b.number()), p.last), (Some(&b), 1));
        assert_eq!(p.others.parts[&1].name, "Housing");
        assert!(r.items[0].part().unwrap().others.parts.is_empty());
        // without it the file stays one that older versions can read
        let mut old = Project::new("Box");
        old.add(q.items[0].what.clone());
        assert!(!old.write().starts_with("(cad-project 59"));
    }

    #[test]
    fn a_circle_is_found_and_does_no_harm() {
        let all: BTreeMap<u32, Part> = [(1, cover(2).0), (2, cover(3).0), (3, cover(1).0), (4, cover(1).0)].into();
        let get = |id: u32| all.get(&id);
        assert!(rests_on(&get, 1, 3) && rests_on(&get, 3, 2) && rests_on(&get, 1, 1) && rests_on(&get, 4, 3) && !rests_on(&get, 1, 4));
        assert!(others(&get, 1).parts.is_empty());
        assert!(others(&get, 4).parts[&1].others.parts.is_empty());
    }

    #[test]
    fn numbers_tell_places_apart() {
        let mut all = BTreeSet::new();
        for of in 1..40 { for own in 1..12 { for comp in 1..60 { for nth in 0..3 { let n = Beside { of, asm: 2, own, comp, nth, ..Default::default() }.number(); assert!(n >= FROM); all.insert(n); } } } }
        // of one assembly only a few hundred stand beside one part
        assert!(all.len() > 39 * 11 * 59 * 3 - 12, "{}", all.len());
    }
}
