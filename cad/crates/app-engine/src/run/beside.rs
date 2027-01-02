//! Another part, from which this one takes edges and faces. It is built like any other, put where it stands beside this one, and its faces
//! get the names they have here. It is no body of this part.
use super::{Made, Run};
use ecad_say::{say};
use crate::fault::{Do, Fault, Stop, no};
use crate::place::{pos, vec};
use crate::store::Mix;
use crate::{Order, Solid};
use app_doc::names::{Edge, Face};
use app_doc::steps::Step;
use app_doc::{Beside, Part};
use kern_math::{Transform, Vec3};
use kern_occt::Occt;
use kern_occt::show::features;
use kern_script::Kernel;
use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

/// Parts beside others as they were built last. A part that is only held here is forgotten.
pub type Known = Vec<(Weak<Part>, Option<usize>, Arc<Vec<Solid>>)>;

impl Run<'_> {
    pub(super) fn neighbour(&mut self, s: &Step, q: &Beside) -> Do<()> {
        self.near.insert(s.id, Arc::default());
        let Some(of) = self.part.others.parts.get(&q.of).cloned() else {
            // the lines that follow it say themselves that they stay where they are
            self.remark(Fault::new(say!("{} is not in this project any more, or it takes something from this part itself", s.name)));
            return Ok(());
        };
        let known = |l: &Known| l.iter().find(|k| k.1 == q.row && k.0.as_ptr() == Arc::as_ptr(&of)).map(|k| k.2.clone());
        let was = self.eng.besides.lock().ok().and_then(|mut l| { l.retain(|k| k.0.strong_count() > 0); known(&l) });
        let all = match was {
            Some(l) => l,
            None => {
                let part = q.row.and_then(|r| of.row_no(r));
                let how = Order { cancel: self.how.cancel.clone(), ..Order::default() };
                let l = Arc::new(Run::new(self.eng, part.as_ref().unwrap_or(&of), &how).all().ok_or(Stop::Cancelled)?.bodies);
                if let Ok(mut k) = self.eng.besides.lock() && known(&k).is_none() { k.push((Arc::downgrade(&of), q.row, l.clone())); }
                l
            }
        };
        let t = q.transform();
        let mut out = vec![];
        for b in all.iter().filter(|b| q.only.is_none_or(|o| o == b.id)) {
            let made = if t == Transform::IDENTITY { Made { body: b.body.clone(), key: b.key } } else {
                let key = Mix::new("beside").key(b.key).vec(t.point(Vec3::ZERO)).vec(t.vector(Vec3::X)).vec(t.vector(Vec3::Y)).vec(t.vector(Vec3::Z)).done();
                self.one(key, 0, |cx| Occt.transform(cx, &b.body, &t, &features(&b.body).into_iter().map(|f| (f, f)).collect::<Vec<_>>()))?
            };
            let faces = Arc::new(b.faces.iter().map(|f| f.beside(s.id, pos(t.point(vec(f.near))))).collect());
            out.push(Solid { id: b.id, body: made.body, key: made.key, faces });
        }
        self.near.insert(s.id, Arc::new(out));
        Ok(())
    }

    /// The bodies something with this name is on: those of this part, or of one beside it.
    pub(crate) fn place_of(&self, f: &Face) -> &[Solid] { if f.is_beside() { self.near.get(&f.step).map_or(&[], |l| &l[..]) } else { &self.bodies } }
    /// A face that is only looked at. It may belong to a part beside this one.
    pub fn any_face(&self, f: &Face) -> Do<(&Solid, usize)> {
        let of = self.place_of(f);
        match Self::face_in(of, f) { Some((b, i)) => { self.found(f, of[b].faces[i]); Ok((&of[b], i)) } None => no(if f.is_beside() { say!("The face it was on is gone from the other part") } else { say!("The face it was on is gone") }) }
    }
    pub fn any_edge(&self, e: &Edge) -> Do<(&Solid, usize)> {
        let of = self.place_of(&e.a);
        match Self::edge_in(of, e)? {
            Some((b, i)) => { let (s, q) = (&of[b], &of[b].body.edges()?[i]); self.found_edge(e, Edge::new(s.faces[q.faces[0]], s.faces[q.faces[1]], pos(q.mid))); Ok((s, i)) }
            None => no(if e.is_beside() { say!("This edge is gone from the other part") } else { say!("This edge is gone") }),
        }
    }
}
/// What a build found of the parts beside.
pub type Near = BTreeMap<u32, Arc<Vec<Solid>>>;
