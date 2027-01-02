//! A round or a chamfer of which only some edges can be built here. Those are a step, and what is still missing comes as exact
//! pieces of the file: a few small corners do not turn the whole step, and with it all steps before, into a solid.
use super::*;

/// Of the area that a row of edges makes, so much has to be in the file as well.
const FITS: f64 = 0.6;
const ROWS: usize = 60;

fn loud(s: impl FnOnce() -> String) { if std::env::var_os("EXCHANGE_LOUD").is_some() { eprintln!("{}", s()); } }
fn picks(d: &Does) -> &[Pick] { match d { Does::Round(st::Round { at, .. }) | Does::Chamfer(st::Chamfer { at, .. }) => at, _ => &[] } }
fn with(d: &Does, on: Vec<Pick>) -> Does { let mut d = d.clone(); if let Does::Round(st::Round { at, .. }) | Does::Chamfer(st::Chamfer { at, .. }) = &mut d { *at = on; } d }
/// How much of what is new after `was` is the same in the solids of the file.
fn right(was: &Built, b: &Built, want: &[Solid]) -> f64 {
    let old: BTreeSet<u32> = was.bodies.iter().flat_map(|m| m.body.face_tags.iter().flat_map(|t| t.iter().copied())).collect();
    let there: Vec<_> = want.iter().filter_map(|w| w.body.faces().ok()).flatten().map(|f| (f.area, f.bounds)).collect();
    let (mut all, mut fit) = (0.0, 0.0);
    for m in &b.bodies {
        for (f, tags) in m.body.faces().into_iter().flatten().zip(&m.body.face_tags) {
            if tags.iter().all(|t| old.contains(t)) { continue; }
            let room = 0.01 + 0.02 * f.bounds.size().norm();
            all += f.area;
            if there.iter().any(|(a, x)| (a - f.area).abs() < 0.03 * f.area && x.min.dist(f.bounds.min) < room && x.max.dist(f.bounds.max) < room) { fit += f.area; }
        }
    }
    if all > 0.0 { fit / all } else { 0.0 }
}

impl Maker<'_> {
    /// The same for a step of the file, if it is one with edges.
    pub(super) fn some_edges(&mut self, name: &str, want: &[Solid]) -> Option<(usize, usize)> {
        let ways = std::mem::take(&mut self.edged);
        if !self.sure || self.missing > 0 || ways.is_empty() || self.vain > EACH { return None; }
        let begun = self.pace.now();
        let done = self.partly(name, &ways, want);
        if done.is_none() { self.vain += self.pace.since(begun); }
        done
    }
    /// Tries the rows of edges one by one, takes those that come out as in the file, and puts the rest in as pieces. How many of the
    /// edges are in the step, and of how many.
    fn partly(&mut self, name: &str, ways: &[Way], want: &[Solid]) -> Option<(usize, usize)> {
        let [does] = &ways.first()?[..] else { return None };
        let mut left: Vec<Pick> = if self.hurt.is_empty() { self.chained(picks(does)) } else { std::mem::take(&mut self.hurt) };
        let count = left.len();
        let mut rows: Vec<Way> = vec![];
        while let Some(e) = left.first().cloned() { let row = self.touching(&e, &left); left.retain(|e| !row.contains(e)); rows.push(vec![with(does, row)]); }
        if !(2..=ROWS).contains(&rows.len()) { return None; }
        let begun = self.pace.now();
        let good: Vec<Pick> = self.fitting(&rows, want, name, EACH * 2, usize::MAX).into_iter().flat_map(|t| t.1.iter().filter_map(|i| t.0.step(*i)).flat_map(|s| picks(&s.does).to_vec()).collect::<Vec<_>>()).collect();
        loud(|| format!("{name}: {} of {count} edges in {} rows can be built, {:.1} s", good.len(), rows.len(), self.pace.since(begun).as_secs_f64()));
        if good.is_empty() { return None; }
        let each: Way = rows.iter().map(|r| r[0].clone()).filter(|d| good.contains(&picks(d)[0])).collect();
        let (p, _, b) = self.fitting(&[vec![with(does, good.clone())], each], want, name, EACH * 2, 1).pop()?;
        let kept = (self.part.clone(), self.built.clone());
        self.take(p, b);
        if self.piece_by(name, want, true) { return Some((good.len(), count)); }
        self.take(kept.0, kept.1);
        None
    }
    /// The first ways, `most` at most, that can be built and make what is in the file.
    fn fitting(&self, ways: &[Way], want: &[Solid], name: &str, time: Duration, most: usize) -> Vec<Try> {
        let (pace, engine, part, own, ways) = (self.pace.clone(), self.engine.clone(), self.part.clone(), name.to_string(), ways.to_vec());
        let mut race = Race::new(&pace, ways.len(), time, move |i, say, cancel| {
            let (engine, part, w, name, how) = (engine.clone(), part.clone(), ways[i].clone(), own.clone(), Order { cancel, brief: true, ..Order::default() });
            let sorry = say.clone();
            if std::thread::Builder::new().stack_size(16 << 20).spawn(move || { let _ = say.send((i, tried(&engine, &part, &w, &name, &how))); }).is_err() { let _ = sorry.send((i, None)); }
        });
        // Where none of the first comes out right, the others hardly do.
        if most > 1 { race.most = time / 4; }
        let mut out = vec![];
        while out.len() < most && let Some(t) = race.next() {
            let fine = t.1.iter().all(|i| t.2.step(*i).is_some_and(|s| matches!(s.is, Is::Fine)));
            let fit = if fine { right(&self.built, &t.2, want) } else { 0.0 };
            loud(|| format!("{name}: a row of {} edges, fine {fine}, fits {fit:.2}", t.1.iter().filter_map(|i| t.0.step(*i)).map(|s| picks(&s.does).len()).sum::<usize>()));
            if fit > FITS { out.push(t); race.most = time; }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kern_script::kernel::{Ctx, EdgeKind};
    /// Three corners of a block are round in the file, and one of them more than the step says.
    #[test]
    fn what_can_be_built_stays_a_step() {
        let bytes = std::fs::read(format!("{}/tests/data/sldprt/plane_front_blind.SLDPRT", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let (_, d) = crate::decode(&bytes).unwrap();
        let ir = d.ir();
        let (scope, solids) = (crate::main_scope(ir).unwrap(), Solids::default());
        let mut m = maker(ir, scope, "partly", ALONE, &solids);
        m.run(scope, &|_, _, _| {});
        let body = m.built.bodies[0].body.clone();
        let (edges, s) = (body.edges().unwrap().to_vec(), body.bounds().unwrap().size());
        let r = 0.1 * s.x.min(s.y).min(s.z);
        let EdgeKind::Line { dir, .. } = edges[0].kind else { panic!("{:?}", edges[0].kind) };
        let beside: Vec<usize> = (0..edges.len()).filter(|i| matches!(edges[*i].kind, EdgeKind::Line { dir: d, .. } if d.cross(dir).norm() < 1e-9)).take(3).collect();
        let [a, b, c] = beside[..] else { panic!("no three edges beside each other") };
        let made = kern_occt::Occt.fillet(&Ctx::new(0, Default::default()), &body, &[(a, r), (b, r), (c, 2.0 * r)]).unwrap();
        let id = BodyId::from(cadmpeg_ir::ids::Identity::new("test:body:made#1").unwrap());
        let want = vec![Solid { id, name: None, hidden: false, body: made, lay: None, piece: None }];
        let round = Does::Round(st::Round { at: beside.iter().map(|i| m.edge(0, *i).unwrap()).collect(), r: r.into(), ..Default::default() });
        let steps = m.part.steps.len();
        assert_eq!(m.partly("Fillet", &[vec![round]], &want), Some((2, 3)));
        assert!(m.same(&m.built.clone(), &want));
        assert_eq!(picks(&m.part.steps[steps].does).len(), 2, "two edges of the step itself");
        assert!(m.part.steps[..=steps].iter().all(|s| !s.off) && m.part.steps.len() > steps + 1, "and pieces after it");
    }
}
