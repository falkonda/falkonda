//! An order that somebody changed: new parts find a step in it, and a step that is in the way finds a better place.
use crate::plan::{Chapter, Put, Step, Way, World};
use std::collections::BTreeSet;

fn blocked(ways: &[Vec<Way>]) -> usize { ways.iter().flatten().map(|w| w.through.len()).sum() }

impl World {
    /// Puts whatever is not in the order yet into it, as late as it goes, so that nothing that was there before has to change.
    pub fn complete(&self, mut l: Vec<Chapter>, name: &str) -> Vec<Chapter> {
        let Some(last) = l.len().checked_sub(1) else { return self.plan(name, &[]) };
        let have: BTreeSet<usize> = l.iter().flat_map(|c| &c.steps).flat_map(|s| &s.puts).filter_map(|p| if let Put::Unit(u) = p { Some(*u) } else { None }).collect();
        let mut new: Vec<usize> = (0..self.units.len()).filter(|u| !have.contains(u)).collect();
        // a part before the screws that hold it
        new.sort_by_key(|u| self.units[*u].fix);
        for u in new {
            let steps = &l[last].steps;
            let puts: Vec<Vec<usize>> = steps.iter().map(|s| s.puts.iter().flat_map(|p| Self::units_of(&l, *p)).collect()).collect();
            let ways = self.follow_one(&l, last);
            // from the end on: whatever comes after it must still get past it
            let mut at = None;
            for k in (1..=steps.len()).rev() {
                let there: Vec<usize> = puts[..k].iter().flatten().copied().collect();
                if self.straight(&[u], &there) { at = Some(k); break; }
                let past = ways[k - 1].iter().zip(&steps[k - 1].puts).all(|(w, p)| w.legs.len() > 1 || w.last().normalized().is_none_or(|d| Self::units_of(&l, *p).iter().all(|q| !self.blockers(*q, d).contains(&u))));
                if !past { break; }
            }
            let at = at.unwrap_or(l[last].steps.len());
            let s = &mut l[last].steps;
            // a screw goes with what was put in just before, and equal ones stay together
            let joins = at > 0 && s[at - 1].puts.iter().any(|p| matches!(p, Put::Unit(o) if self.units[*o].key == self.units[u].key || (self.units[u].fix && self.near[u].contains(o))));
            if joins { s[at - 1].puts.push(Put::Unit(u)); } else { s.insert(at, Step { puts: vec![Put::Unit(u)] }); }
        }
        l
    }
    /// The nearest place in its chapter where a step is in nobody's way, and nobody in its. None if it is fine where it is, or nowhere.
    pub fn better(&self, l: &[Chapter], c: usize, s: usize) -> Option<usize> {
        let n = l.get(c)?.steps.len();
        let now = blocked(&self.follow_one(l, c));
        if now == 0 || s >= n { return None; }
        let mut best = None;
        let mut to: Vec<usize> = (0..n).filter(|k| *k != s).collect();
        to.sort_by_key(|k| k.abs_diff(s));
        for k in to {
            if self.stopped() { return None; }
            let mut m = l.to_vec();
            let q = m[c].steps.remove(s);
            m[c].steps.insert(k, q);
            let b = blocked(&self.follow_one(&m, c));
            if b == 0 { return Some(k); }
            if b < best.map_or(now, |b: (usize, usize)| b.0) { best = Some((b, k)); }
        }
        best.map(|b| b.1)
    }
}
