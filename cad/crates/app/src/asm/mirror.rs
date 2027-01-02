//! Parts in the mirror. What is its own mirror image is only turned, a standard part and a circuit board always are, and everything else is
//! made once more as its other hand. Threads stay right-hand ones.
use super::{Form, forms};
use crate::worker::whole;
use app_doc::many::flipped;
use app_doc::steps::Does;
use app_doc::{Body, Part, Wear};
use app_engine::twin::{Look, even, mirrored};
use app_engine::{Engine, Fine, fine_for_all};
use kern_math::{Aabb3, Transform, Vec3};
use kern_script::kernel::Cancel;
use rayon::prelude::*;
use std::hash::{DefaultHasher, Hash, Hasher};

/// The bodies of the other hand of a part and whether something of it failed. Where the part itself will do, its own bodies, with how they have to be turned.
pub type Hand = (bool, Vec<Form>, Vec<(Option<Body>, Transform)>);

/// Nobody mills a left-hand screw or etches a board from behind because an assembly was mirrored.
pub fn never(p: &Part) -> bool { p.is_norm().is_some() || p.circuits().next().is_some() }

pub fn other_hand(e: &Engine, part: &Part, stop: &Cancel) -> Option<Hand> {
    let (b, s) = whole(e, part, stop)?;
    let (bad, own) = (b.failed() > 0, forms(part, &b, s));
    if never(part) {
        // a screw is the same all round. A board is put where its middle would be
        let by = if part.is_norm().is_some() { Transform::IDENTITY } else {
            let mid = own.iter().fold(Aabb3::EMPTY, |b, f| b.union(f.shown.seen.mesh.bounds)).center();
            Transform::translation(Vec3::new(-2.0 * mid.x, 0.0, 0.0))
        };
        let mut turned = vec![(None, by)];
        turned.extend(own.iter().map(|f| (Some(f.shown.solid.id), by)));
        return Some((bad, own, turned));
    }
    let size = own.iter().fold(Aabb3::EMPTY, |b, f| b.union(f.shown.seen.mesh.bounds)).size();
    let fine = fine_for_all(size.x.max(size.y).max(size.z).max(1.0), own.iter().map(|f| f.shown.solid.faces.len()).sum());
    // the part mirrored, and that is what it looks like after it was mirrored at its own plane first: only a turn
    let turn = |l: &[&Form]| turn_of(l, fine);
    let mut turned: Vec<(Option<Body>, Transform)> = turn(&own.iter().filter(|f| !f.hide).collect::<Vec<_>>()).map(|t| (None, t)).into_iter().collect();
    if own.len() > 1 { turned.par_extend(own.par_iter().filter_map(|f| Some((Some(f.shown.solid.id), turn(&[f])?)))); }
    if own.is_empty() || (own.len() == 1 && !turned.is_empty()) || turned.len() == own.len() + 1 { if own.len() == 1 { turned.push((Some(own[0].shown.solid.id), turned[0].1)); } return Some((bad, own, turned)); }
    // a cut thread is made the other way round first, so that the mirror makes it right
    let mut other = part.clone();
    let mut cut = false;
    for s in &mut other.steps { if let Does::Thread(q) = &mut std::sync::Arc::make_mut(s).does && q.real { q.left = !q.left; cut = true; } }
    let b = if cut { whole(e, &other, stop)?.0 } else { b };
    let m = flipped();
    let list = mirrored(&b.bodies, &m).ok()?;
    let shown = crate::worker::ready(e, &list, stop)?;
    let mut out = forms(part, &b, shown);
    for f in &mut out { let mut l = f.threads.clone(); for w in &mut l { (w.o, w.d) = (m.point(w.o), m.direction(w.d)); } f.threads = l; }
    Some((bad || out.len() < own.len(), out, turned))
}
fn turn_of(l: &[&Form], fine: Fine) -> Option<Transform> {
    let mark = |v: &dyn Fn(&mut DefaultHasher)| { let mut h = DefaultHasher::new(); v(&mut h); h.finish() };
    let wear = |w: &Option<Wear>| mark(&|h| format!("{w:?}").hash(h));
    let faces: Vec<_> = l.iter().map(|f| move |i: usize| f.faces.iter().find(|q| q.0 as usize == i).map_or(0, |q| wear(&Some(q.1)))).collect();
    let looks: Vec<Look<'_>> = l.iter().zip(&faces).map(|(f, faces)| Look { solid: &f.shown.solid, seen: &f.shown.seen, fine, all: mark(&|h| (&f.material, wear(&f.wear)).hash(h)), faces }).collect();
    even(&looks).map(|t| t.then(&flipped()))
}
