//! Rounds whose radius changes along the edge, at the desk: where they start and end, and the radii between.
use crate::app::App;
use crate::tools::whole;
use crate::work::Work;
use app_doc::steps::*;
use kern_occt::Course;
use std::cell::RefCell;
use std::rc::Rc;

/// What was worked out last, and for which edges of which bodies.
#[derive(Default)]
pub struct Known(RefCell<Option<(Vec<Pick>, Vec<app_engine::store::Key>, Rc<Vec<Course>>)>>);

/// The other way round: what was at the start is at the end.
pub fn turned(q: &mut Round) {
    let Some(v) = &mut q.vary else { return };
    std::mem::swap(&mut q.r, &mut v.to);
    v.by.reverse();
    for w in &mut v.by { w.at = match w.at.0.parse::<f64>() { Ok(x) => whole(100.0 - x), Err(_) => w.at.0.strip_prefix("100-(").and_then(|t| t.strip_suffix(')')).map_or_else(|| Num(format!("100-({})", w.at.0)), Num::from) }; }
}

impl Work {
    /// The runs of edges that are picked, as they were before the step in hand. The one picked last comes last.
    pub fn runs(&self, at: &[Pick]) -> Rc<Vec<Course>> {
        let keys: Vec<_> = self.before.iter().map(|b| b.solid.key).collect();
        if let Some((a, k, l)) = &*self.known.0.borrow() && a == at && *k == keys { return l.clone(); }
        let mut l: Vec<(usize, Course)> = vec![];
        for (i, s) in self.before.iter().enumerate() {
            let mine: Vec<usize> = self.picked_edges(at).into_iter().filter(|e| e.0 == i).map(|e| e.1).collect();
            if let Ok(c) = kern_occt::courses(&s.solid.body, &mine) { l.extend(c.into_iter().map(|c| (i, c))); }
        }
        if let Some(p) = at.last() { let last = self.picked_edges(std::slice::from_ref(p)); l.sort_by_key(|(i, c)| c.edges.iter().any(|e| last.contains(&(*i, *e)))); }
        let l = Rc::new(l.into_iter().map(|c| c.1).collect::<Vec<_>>());
        *self.known.0.borrow_mut() = Some((at.to_vec(), keys, l.clone()));
        l
    }
    /// Whether edges that were not picked go on smoothly from the picked ones.
    pub fn goes_on(&self, at: &[Pick]) -> bool { self.picked_edges(at).len() > self.chosen_edges(at, false).len() }
    /// Whether there is an end that has a radius of its own.
    pub fn has_end(&self, at: &[Pick]) -> bool { let l = self.runs(at); l.is_empty() || l.iter().any(|c| !c.closed) }
}

impl App {
    /// Lets the radius change along the edge. It starts with half of it at the other end, which fits wherever the whole one does.
    pub fn round_varies(&mut self) {
        let Some((half, end)) = self.work().zip(self.tool_step()).and_then(|(w, s)| if let Does::Round(q) = &s.does { Some((whole(w.vals.num(&q.r).unwrap_or(1.0) / 2.0), w.has_end(&q.at))) } else { None }) else { return };
        self.alter_tool(|d| if let Does::Round(q) = d && q.vary.is_none() {
            q.smooth = false;
            q.vary = Some(Vary { to: half.clone(), by: if end { vec![] } else { vec![Width { at: 50.0.into(), r: half.clone() }] }, soft: true });
        });
    }
    /// One more radius in the middle of the widest gap, as large as the round is there, so that nothing changes yet.
    pub fn round_more(&mut self) {
        let Some((at, r, i)) = self.work().zip(self.tool_step()).and_then(|(w, s)| {
            let Does::Round(q) = &s.does else { return None };
            let v = q.vary.as_ref()?;
            let n = |x: &Num| w.vals.num(x).ok();
            let first = n(&q.r)?;
            let mut l = vec![(0.0, first)];
            for b in &v.by { l.push((n(&b.at)?, n(&b.r)?)); }
            l.push((100.0, if w.has_end(&q.at) { n(&v.to)? } else { first }));
            l.sort_by(|a, b| a.0.total_cmp(&b.0));
            let g = l.windows(2).max_by(|a, b| (a[1].0 - a[0].0).total_cmp(&(b[1].0 - b[0].0)))?;
            Some(((g[0].0 + g[1].0) / 2.0, (g[0].1 + g[1].1) / 2.0, v.by.len()))
        }) else { return };
        self.alter_tool(|d| if let Does::Round(Round { vary: Some(v), .. }) = d { v.by.push(Width { at: whole(at), r: whole(r) }); });
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = Some(i); }
    }
}
