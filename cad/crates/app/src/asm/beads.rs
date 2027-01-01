//! Cables that move in a film. The renderer moves bodies that keep their shape, so such a cable is made of many short round pieces there, all of
//! the same length since it never gets longer. Everywhere else it is one smooth body.
use super::{Asm, cables};
use app_cable::plan::Run;
use app_cable::tube;
use app_doc::Body as Name;
use app_doc::app_joint::{CompId, Place};
use app_doc::cables::{Cable, Sort};
use app_picture::motion::LINK;
use app_stage::{Mesh, Surface};
use kern_math::{Frame, Transform, Vec3};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

/// One round piece for each thickness and length, so that the renderer has every shape only once.
#[derive(Default)]
pub struct Links(RefCell<HashMap<[u64; 2], Arc<Mesh>>>);

/// The round lines a cable is made of, each with its radius and colour.
struct Strand { line: Vec<Vec3>, r: f64, look: Surface }

fn strands(c: &Cable, run: &Run, line: &[Vec3], at: &[Transform]) -> Vec<Strand> {
    let plain = |c: [u8; 3], rough| Surface { color: c.map(|v| f32::from(v) / 255.0), metal: 0.0, rough };
    match cables::lay_of(c, run) {
        Some(l) => run.strands(line, at, &l.iter().map(|q| (q.0, q.1)).collect::<Vec<_>>(), cables::LAY * run.d).into_iter().zip(&l).zip(&c.wires).map(|((line, q), w)| Strand { line, r: q.2, look: plain(app_doc::cables::looks(&w.color), 0.5) }).collect(),
        None => vec![Strand { line: line.to_vec(), r: run.d / 2.0, look: plain(cables::color(c), if c.sort == Sort::Hose { 0.35 } else { 0.5 }) }],
    }
}
/// How many pieces a line of this thickness needs so that its bends look round.
fn many(run: &Run, r: f64) -> usize { ((run.length / (0.6 * r)).ceil() as usize).clamp(8, 500) }
/// Points at equal distances.
fn even(line: &[Vec3], n: usize) -> Vec<Vec3> {
    let mut gone = vec![0.0];
    for w in line.windows(2) { gone.push(gone[gone.len() - 1] + w[0].dist(w[1])); }
    let all = gone[gone.len() - 1];
    let mut i = 0;
    (0..=n).map(|k| {
        let s = all * k as f64 / n as f64;
        while i + 2 < gone.len() && gone[i + 1] < s { i += 1; }
        line[i].lerp(line[i + 1], ((s - gone[i]) / (gone[i + 1] - gone[i]).max(1e-12)).clamp(0.0, 1.0))
    }).collect()
}
/// Where each piece stands. `base` is where the cable begins, so that its pieces do not turn about themselves when that moves.
fn places(line: &[Vec3], n: usize, base: &Transform) -> Vec<Place> {
    let back = base.inverse();
    let p: Vec<Vec3> = even(line, n).iter().map(|p| back.point(*p)).collect();
    let f = tube::across(&p);
    p.windows(2).zip(&f).map(|(w, (u, _))| Frame::new(w[0].lerp(w[1], 0.5), w[1] - w[0], *u).and_then(|f| Place::from_transform(&Transform::from_frame(&f).then(base))).unwrap_or(Place { at: base.point(w[0]), ..Place::HOME })).collect()
}
impl Asm {
    /// Cables whose ends move against each other, and that show.
    fn loose(&self) -> impl Iterator<Item = (u32, &Cable, &Arc<Run>)> { self.doc.cables.iter().filter(|c| !c.1.hide).filter_map(|(k, c)| Some((*k, c, self.cables.runs.get(k)?))).filter(|c| c.2.moves() && c.1.sort != Sort::Pipe) }
    fn bead(&self, r: f64, long: f64) -> Arc<Mesh> {
        self.cables.links.0.borrow_mut().entry([r.to_bits(), long.to_bits()]).or_insert_with(|| {
            // round at both ends, so that no gap opens where it bends
            let mut line = vec![];
            let mut wide = vec![];
            for k in 0..=4 { let a = f64::from(k) * std::f64::consts::FRAC_PI_8; line.push(-long / 2.0 - r * a.cos()); wide.push(r * a.sin()); }
            for k in (0..=4).rev() { let a = f64::from(k) * std::f64::consts::FRAC_PI_8; line.push(long / 2.0 + r * a.cos()); wide.push(r * a.sin()); }
            let (n, m) = (16u32, line.len() as u32);
            let (mut v, mut tri) = (vec![], vec![]);
            for (i, (z, w)) in line.iter().zip(&wide).enumerate() {
                let up = if i < 5 { (z + long / 2.0) / r } else { (z - long / 2.0) / r };
                for k in 0..n { let (s, c) = (std::f64::consts::TAU * f64::from(k) / f64::from(n)).sin_cos(); v.push(app_stage::mesh::corner(Vec3::new(w * c, w * s, *z), Vec3::new(c * w / r, s * w / r, up), 0)); }
            }
            for i in 0..m - 1 { for k in 0..n { let (a, b, c, d) = (i * n + k, i * n + (k + 1) % n, (i + 1) * n + (k + 1) % n, (i + 1) * n + k); if i > 0 { tri.push([a, b, c]); } if i + 2 < m { tri.push([a, c, d]); } } }
            Arc::new(Mesh::bare(v, tri, 1, vec![]))
        }).clone()
    }
    /// The pieces of all cables that move, as they stand now.
    pub fn links(&self) -> Vec<(Arc<Mesh>, Transform, Surface, Option<Name>)> {
        let mut out = vec![];
        let at = app_cable::travel::groups(&self.doc.mech);
        for (k, c, run) in self.loose() {
            let (line, base) = (run.line(&at), self.begins(c, &at));
            let mut no = 0;
            for s in strands(c, run, &line, &at) {
                let n = many(run, s.r);
                let mesh = self.bead(s.r, run.length / n as f64);
                for p in places(&s.line, n, &base) { out.push((mesh.clone(), p.transform(), s.look, Some(Name { step: LINK + k, piece: no }))); no += 1; }
            }
        }
        out
    }
    fn begins(&self, c: &Cable, at: &[Transform]) -> Transform { c.stops.first().and_then(|s| app_cable::travel::group(&self.doc.mech, CompId::new(s.on))).and_then(|g| at.get(g).copied()).unwrap_or(Transform::IDENTITY) }
    /// The same where the components stand somewhere else.
    pub fn links_at(&self, stands: &dyn Fn(CompId) -> Place) -> Vec<(Name, Place)> {
        let at: Vec<Transform> = self.doc.mech.components().iter().map(|c| stands(c.id).transform()).collect();
        self.loose().flat_map(|(k, c, run)| {
            let (line, base) = (run.line(&at), self.begins(c, &at));
            strands(c, run, &line, &at).into_iter().flat_map(move |s| places(&s.line, many(run, s.r), &base)).enumerate().map(move |(i, p)| (Name { step: LINK + k, piece: i as u32 }, p)).collect::<Vec<_>>()
        }).collect()
    }
}
